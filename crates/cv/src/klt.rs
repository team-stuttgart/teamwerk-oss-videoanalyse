//! `goodFeaturesToTrack` (minimum eigenvalue corners) and `calcOpticalFlowPyrLK` as hb's
//! `kltBridge` calls them, ported from OpenCV 4.13 (`imgproc/src/featureselect.cpp`,
//! `corner.cpp`, `filter.simd.hpp`, `box_filter.simd.hpp`, `video/src/lkpyramid.cpp`).
//!
//! Float operations follow the arm64 build exactly: the separable Sobel filter of
//! `cornerMinEigenVal` (fused multiply-adds as in `RowVec_8u32f` / `SymmColumnSmallVec_32f`),
//! the double running sums of the unnormalised box filter, the 4-lane NEON
//! `calcMinEigenVal` with its scalar tail, and the NEON variant of `LKTrackerInvoker`
//! (lane-wise float accumulators of the integer products, summed at the end).
//! Pyramids (`pyrDown`, reflect-101 padding by the window size) and the Scharr
//! derivatives are integer and therefore exact by construction.

// Index loops and negated float comparisons mirror the C++ code (NaN semantics).
#![allow(clippy::needless_range_loop, clippy::neg_cmp_op_on_partial_ord)]

use crate::mat::{MatF32, MatU8};
use crate::sat::{round_f32, round_f64};
use crate::stats::reflect101;

// ---------------------------------------------------------------------------------------
// goodFeaturesToTrack
// ---------------------------------------------------------------------------------------

/// `Sobel(src, dst, CV_32F, dx, dy, 3, scale, 0, BORDER_REFLECT_101)` for an 8-bit
/// 1-channel image with (dx, dy) = (1, 0) or (0, 1).
fn sobel3_f32(src: &MatU8, dx: bool, scale: f64) -> MatF32 {
    let (h, w) = (src.rows(), src.cols());
    let fs = scale as f32;
    // kernels as getDerivKernels + scaling of the smoothing part
    let (kx, ky): ([f32; 3], [f32; 3]) = if dx {
        ([-1.0, 0.0, 1.0], [fs, 2.0 * fs, fs])
    } else {
        ([fs, 2.0 * fs, fs], [-1.0, 0.0, 1.0])
    };
    // row filter (RowFilter<uchar, float> / RowVec_8u32f): s = fma(src[k], kx[k], s)
    let mut rows: Vec<Vec<f32>> = Vec::with_capacity(h);
    let mut ext = vec![0u8; w + 2];
    for y in 0..h {
        let r = src.row(y);
        ext[1..=w].copy_from_slice(r);
        ext[0] = r[reflect101(-1, w)];
        ext[w + 1] = r[reflect101(w as isize, w)];
        let mut out = vec![0f32; w];
        for x in 0..w {
            let mut s = ext[x] as f32 * kx[0];
            s = (ext[x + 1] as f32).mul_add(kx[1], s);
            s = (ext[x + 2] as f32).mul_add(kx[2], s);
            out[x] = s;
        }
        rows.push(out);
    }
    // column filter (SymmColumnSmallFilter, ksize 3)
    let mut dst = MatF32::new(h, w, 1);
    for y in 0..h {
        let s0 = &rows[reflect101(y as isize - 1, h)];
        let s1 = &rows[y];
        let s2 = &rows[reflect101(y as isize + 1, h)];
        let d = dst.row_mut(y);
        if dx {
            // symmetric [fs, 2fs, fs]: fma(S0 + S2, k1, fma(S1, k0, 0))
            let (k0, k1) = (ky[1], ky[0]);
            for x in 0..w {
                d[x] = (s0[x] + s2[x]).mul_add(k1, s1[x] * k0) + 0.0;
            }
        } else {
            // asymmetric [-1, 0, 1]: S2 - S0
            for x in 0..w {
                d[x] = (s2[x] - s0[x]) + 0.0;
            }
        }
    }
    dst
}

/// `boxFilter(src, dst, CV_32F, Size(k, k), Point(-1, -1), normalize = false,
/// BORDER_REFLECT_101)` for a 3-channel float image (sums in double, `RowSum<float,
/// double>` + `ColumnSum<double, float>`).
fn box_filter_f32c3_sum(src: &[f32], w: usize, h: usize, k: usize) -> Vec<f32> {
    let a = (k / 2) as isize;
    let cn = 3;
    // row sums (double) per source row, on the row extended by reflect-101
    let row_sum = |y: usize| -> Vec<f64> {
        let r = &src[y * w * cn..(y + 1) * w * cn];
        let ext: Vec<f32> = (0..w + k - 1)
            .flat_map(|i| {
                let x = reflect101(i as isize - a, w);
                [r[x * 3], r[x * 3 + 1], r[x * 3 + 2]]
            })
            .collect();
        let mut d = vec![0f64; w * cn];
        if k == 3 || k == 5 {
            // RowSum special cases: direct sums
            for i in 0..w * cn {
                let mut s = ext[i] as f64;
                for j in 1..k {
                    s += ext[i + j * cn] as f64;
                }
                d[i] = s;
            }
            return d;
        }
        let ksz = k * cn;
        let mut s = [0f64; 3];
        for i in (0..ksz).step_by(3) {
            for c in 0..3 {
                s[c] += ext[i + c] as f64;
            }
        }
        d[..3].copy_from_slice(&s);
        let width = (w - 1) * cn;
        for i in (0..width).step_by(3) {
            for c in 0..3 {
                s[c] += ext[i + ksz + c] as f64 - ext[i + c] as f64;
                d[i + 3 + c] = s[c];
            }
        }
        d
    };
    let rs: Vec<Vec<f64>> = (0..h).map(row_sum).collect();
    let src_row = |yy: isize| -> &Vec<f64> { &rs[reflect101(yy, h)] };
    let n = w * cn;
    let mut sum = vec![0f64; n];
    for r in 0..k - 1 {
        let sp = src_row(r as isize - a);
        for i in 0..n {
            sum[i] += sp[i];
        }
    }
    let mut out = vec![0f32; n * h];
    for y in 0..h {
        let sp = src_row(y as isize + a);
        let sm = src_row(y as isize - a);
        let d = &mut out[y * n..(y + 1) * n];
        for i in 0..n {
            let s0 = sum[i] + sp[i];
            d[i] = s0 as f32;
            sum[i] = s0 - sm[i];
        }
    }
    out
}

/// `cornerMinEigenVal(src, dst, blockSize, ksize = 3, BORDER_DEFAULT)` for an 8-bit
/// 1-channel image.
pub fn corner_min_eigen_val(src: &MatU8, block_size: usize) -> MatF32 {
    assert_eq!(
        src.channels(),
        1,
        "cornerMinEigenVal: 1-channel image expected"
    );
    let scale = 1.0 / (((1 << 2) * block_size) as f64 * 255.0);
    let dxm = sobel3_f32(src, true, scale);
    let dym = sobel3_f32(src, false, scale);
    min_eigen_from_sobel(&dxm, &dym, block_size)
}

/// `cornerMinEigenVal` on an ROI `(x, y, w, h)` of `parent`: like OpenCV with a
/// non-isolated border, the Sobel filter reads the parent's pixels just outside the ROI
/// (reflect-101 only at the parent's own border). The box filter runs on the fresh
/// covariance image as usual.
pub fn corner_min_eigen_val_roi(parent: &MatU8, x: usize, y: usize, w: usize, h: usize, block_size: usize) -> MatF32 {
    assert_eq!(parent.channels(), 1, "cornerMinEigenVal: 1-channel image expected");
    let (ph, pw) = (parent.rows(), parent.cols());
    // ROI extended by one pixel on each side, filled from the parent
    let mut ext = MatU8::new(h + 2, w + 2, 1);
    for ey in 0..h + 2 {
        let sy = reflect101(y as isize + ey as isize - 1, ph);
        for ex in 0..w + 2 {
            let sx = reflect101(x as isize + ex as isize - 1, pw);
            ext.set(ey, ex, 0, parent.at(sy, sx, 0));
        }
    }
    let scale = 1.0 / (((1 << 2) * block_size) as f64 * 255.0);
    let dxm = sobel3_f32(&ext, true, scale).roi(1, 1, w, h);
    let dym = sobel3_f32(&ext, false, scale).roi(1, 1, w, h);
    min_eigen_from_sobel(&dxm, &dym, block_size)
}

fn min_eigen_from_sobel(dxm: &MatF32, dym: &MatF32, block_size: usize) -> MatF32 {
    let (h, w) = (dxm.rows(), dxm.cols());
    let mut cov = vec![0f32; w * h * 3];
    for (i, (&dx, &dy)) in dxm.data().iter().zip(dym.data()).enumerate() {
        cov[i * 3] = dx * dx;
        cov[i * 3 + 1] = dx * dy;
        cov[i * 3 + 2] = dy * dy;
    }
    let cov = box_filter_f32c3_sum(&cov, w, h, block_size);
    // calcMinEigenVal on the continuous buffer: 4 NEON lanes, scalar tail
    let n = w * h;
    let nv = n - n % 4;
    let mut out = MatF32::new(h, w, 1);
    let d = out.data_mut();
    for j in 0..n {
        let a = cov[j * 3] * 0.5;
        let b = cov[j * 3 + 1];
        let c = cov[j * 3 + 2] * 0.5;
        d[j] = if j < nv {
            let t = a - c;
            (a + c) - b.mul_add(b, t * t).sqrt()
        } else {
            (a + c) - (a - c).mul_add(a - c, b * b).sqrt()
        };
    }
    out
}

/// `goodFeaturesToTrack(image, corners, maxCorners, qualityLevel, minDistance, noArray(),
/// blockSize)` (minimum eigenvalue, gradient size 3, no mask) for an 8-bit grey image.
pub fn good_features_to_track(
    image: &MatU8,
    max_corners: usize,
    quality_level: f64,
    min_distance: f64,
    block_size: usize,
) -> Vec<[f32; 2]> {
    assert!(quality_level > 0.0 && min_distance >= 0.0);
    if image.rows() == 0 || image.cols() == 0 {
        return Vec::new();
    }
    gftt_from_eig(corner_min_eigen_val(image, block_size), max_corners, quality_level, min_distance)
}

/// `goodFeaturesToTrack` on the ROI `(x, y, w, h)` of `parent` (gocv `Region`): corners
/// relative to the ROI; the Sobel filter sees the parent's pixels around the ROI.
pub fn good_features_to_track_roi(
    parent: &MatU8,
    roi: (usize, usize, usize, usize),
    max_corners: usize,
    quality_level: f64,
    min_distance: f64,
    block_size: usize,
) -> Vec<[f32; 2]> {
    assert!(quality_level > 0.0 && min_distance >= 0.0);
    let (x, y, w, h) = roi;
    if h == 0 || w == 0 {
        return Vec::new();
    }
    gftt_from_eig(corner_min_eigen_val_roi(parent, x, y, w, h, block_size), max_corners, quality_level, min_distance)
}

fn gftt_from_eig(mut eig: MatF32, max_corners: usize, quality_level: f64, min_distance: f64) -> Vec<[f32; 2]> {
    let (h, w) = (eig.rows(), eig.cols());
    let max_val = eig.data().iter().fold(f32::MIN, |m, &v| m.max(v)) as f64;
    let thresh = (max_val * quality_level) as f32;
    for v in eig.data_mut() {
        if !(*v > thresh) {
            *v = 0.0;
        }
    }
    // dilate with a 3x3 rectangle (border = -inf)
    let e = eig.data();
    let mut tmp = vec![0f32; w * h];
    for y in 0..h {
        for x in 0..w {
            let mut m = f32::NEG_INFINITY;
            for yy in y.saturating_sub(1)..(y + 2).min(h) {
                for xx in x.saturating_sub(1)..(x + 2).min(w) {
                    m = m.max(e[yy * w + xx]);
                }
            }
            tmp[y * w + x] = m;
        }
    }
    let mut cand: Vec<usize> = Vec::new();
    for y in 1..h.saturating_sub(1) {
        for x in 1..w - 1 {
            let i = y * w + x;
            let v = e[i];
            if v != 0.0 && v == tmp[i] {
                cand.push(i);
            }
        }
    }
    // greaterThanPtr: value descending, ties by address descending
    cand.sort_by(|&a, &b| e[b].partial_cmp(&e[a]).unwrap().then(b.cmp(&a)));
    let mut corners = Vec::new();
    if min_distance >= 1.0 {
        let cell = round_f64(min_distance) as usize;
        let gw = w.div_ceil(cell);
        let gh = h.div_ceil(cell);
        let mut grid: Vec<Vec<[f32; 2]>> = vec![Vec::new(); gw * gh];
        let md2 = min_distance * min_distance;
        for &i in &cand {
            let (y, x) = (i / w, i % w);
            let (xc, yc) = (x / cell, y / cell);
            let x1 = xc.saturating_sub(1);
            let y1 = yc.saturating_sub(1);
            let x2 = (xc + 1).min(gw - 1);
            let y2 = (yc + 1).min(gh - 1);
            let mut good = true;
            'outer: for yy in y1..=y2 {
                for xx in x1..=x2 {
                    for m in &grid[yy * gw + xx] {
                        let dx = x as f32 - m[0];
                        let dy = y as f32 - m[1];
                        if (dx.mul_add(dx, dy * dy) as f64) < md2 {
                            good = false;
                            break 'outer;
                        }
                    }
                }
            }
            if good {
                grid[yc * gw + xc].push([x as f32, y as f32]);
                corners.push([x as f32, y as f32]);
                if max_corners > 0 && corners.len() == max_corners {
                    break;
                }
            }
        }
    } else {
        for &i in &cand {
            corners.push([(i % w) as f32, (i / w) as f32]);
            if max_corners > 0 && corners.len() == max_corners {
                break;
            }
        }
    }
    corners
}

// ---------------------------------------------------------------------------------------
// Pyramids
// ---------------------------------------------------------------------------------------

/// An image with a border of `b` pixels on every side (like a pyramid level of
/// `buildOpticalFlowPyramid`, which is an ROI of a padded buffer).
#[derive(Clone)]
struct Padded<T: Copy + Default> {
    w: usize,
    h: usize,
    b: usize,
    cn: usize,
    stride: usize, // elements per padded row
    data: Vec<T>,
}

impl<T: Copy + Default> Padded<T> {
    fn new(w: usize, h: usize, b: usize, cn: usize) -> Self {
        let stride = (w + 2 * b) * cn;
        Padded {
            w,
            h,
            b,
            cn,
            stride,
            data: vec![T::default(); stride * (h + 2 * b)],
        }
    }
    /// Offset of pixel (x, y) of the ROI (may be negative down to -b).
    #[inline]
    fn off(&self, x: isize, y: isize) -> usize {
        ((y + self.b as isize) as usize) * self.stride + ((x + self.b as isize) as usize) * self.cn
    }
}

/// `copyMakeBorder(roi, padded, b, b, b, b, BORDER_REFLECT_101 | BORDER_ISOLATED)`.
fn pad_reflect101(src: &MatU8, b: usize) -> Padded<u8> {
    let (w, h) = (src.cols(), src.rows());
    let mut p = Padded::new(w, h, b, 1);
    for yy in -(b as isize)..(h + b) as isize {
        let sy = reflect101(yy, h);
        let r = src.row(sy);
        let o = p.off(-(b as isize), yy);
        for (k, xx) in (-(b as isize)..(w + b) as isize).enumerate() {
            p.data[o + k] = r[reflect101(xx, w)];
        }
    }
    p
}

/// `pyrDown(src, dst, Size((w + 1) / 2, (h + 1) / 2))` for an 8-bit 1-channel image
/// (5x5 binomial kernel, BORDER_REFLECT_101 inside the image, rounding `(s + 128) >> 8`).
pub fn pyr_down(src: &MatU8) -> MatU8 {
    assert_eq!(src.channels(), 1, "pyrDown: 1-channel image expected");
    let (w, h) = (src.cols(), src.rows());
    let (dw, dh) = (w.div_ceil(2), h.div_ceil(2));
    // horizontal pass for every source row
    let hrow = |y: usize| -> Vec<i32> {
        let r = src.row(y);
        let px = |x: isize| r[reflect101(x, w)] as i32;
        (0..dw)
            .map(|x| {
                let c = 2 * x as isize;
                px(c) * 6 + (px(c - 1) + px(c + 1)) * 4 + px(c - 2) + px(c + 2)
            })
            .collect()
    };
    let hr: Vec<Vec<i32>> = (0..h).map(hrow).collect();
    let mut dst = MatU8::new(dh, dw, 1);
    for y in 0..dh {
        let c = 2 * y as isize;
        let r = |k: isize| &hr[reflect101(c + k, h)];
        let (r0, r1, r2, r3, r4) = (r(-2), r(-1), r(0), r(1), r(2));
        let d = dst.row_mut(y);
        for x in 0..dw {
            let s = r2[x] * 6 + (r1[x] + r3[x]) * 4 + r0[x] + r4[x];
            d[x] = ((s + 128) >> 8) as u8;
        }
    }
    dst
}

/// `buildOpticalFlowPyramid(img, pyr, Size(win, win), maxLevel, false)`: the padded levels
/// and the effective maximum level.
fn build_pyramid(
    img: &MatU8,
    win: usize,
    max_level: usize,
) -> (Vec<Padded<u8>>, Vec<MatU8>, usize) {
    let mut padded = vec![pad_reflect101(img, win)];
    let mut levels = vec![img.clone()];
    let (mut sw, mut sh) = (img.cols(), img.rows());
    for level in 0..=max_level {
        if level != 0 {
            let l = pyr_down(&levels[level - 1]);
            padded.push(pad_reflect101(&l, win));
            levels.push(l);
        }
        sw = sw.div_ceil(2);
        sh = sh.div_ceil(2);
        if sw <= win || sh <= win {
            return (padded, levels, level);
        }
    }
    (padded, levels, max_level)
}

/// `calcScharrDeriv`: interleaved (Ix, Iy) 16-bit derivatives (3, 10, 3 Scharr kernels,
/// reflect-101 border), padded with zeros by `win` (`copyMakeBorder(..., BORDER_CONSTANT)`).
fn scharr_deriv(src: &MatU8, win: usize) -> Padded<i16> {
    let (w, h) = (src.cols(), src.rows());
    let mut d = Padded::new(w, h, win, 2);
    let px = |x: isize, y: isize| src.at(reflect101(y, h), reflect101(x, w), 0) as i32;
    for y in 0..h as isize {
        // vertical pass on columns -1..=w
        let t0: Vec<i32> = (-1..=w as isize)
            .map(|x| (px(x, y - 1) + px(x, y + 1)) * 3 + px(x, y) * 10)
            .collect();
        let t1: Vec<i32> = (-1..=w as isize)
            .map(|x| px(x, y + 1) - px(x, y - 1))
            .collect();
        let o = d.off(0, y);
        for x in 0..w {
            let ix = t0[x + 2] - t0[x];
            let iy = (t1[x + 2] + t1[x]) * 3 + t1[x + 1] * 10;
            d.data[o + 2 * x] = ix as i16;
            d.data[o + 2 * x + 1] = iy as i16;
        }
    }
    d
}

// ---------------------------------------------------------------------------------------
// calcOpticalFlowPyrLK
// ---------------------------------------------------------------------------------------

/// Parameters of [`calc_optical_flow_pyr_lk`] (flags = 0: no initial flow, no min
/// eigenvalue error).
#[derive(Clone, Copy, Debug)]
pub struct LkParams {
    /// Square window size (`Size(win, win)`).
    pub win: usize,
    /// Maximal pyramid level.
    pub max_level: usize,
    /// Termination: maximal iterations (`TermCriteria::COUNT`).
    pub max_count: i32,
    /// Termination: epsilon (`TermCriteria::EPS`).
    pub epsilon: f64,
    /// `minEigThreshold`.
    pub min_eig_threshold: f64,
}

impl Default for LkParams {
    fn default() -> Self {
        LkParams {
            win: 21,
            max_level: 3,
            max_count: 30,
            epsilon: 0.01,
            min_eig_threshold: 1e-4,
        }
    }
}

const W_BITS: i32 = 14;
const FLT_SCALE: f32 = 1.0 / (1 << 20) as f32;

#[inline]
fn descale(x: i32, n: i32) -> i32 {
    (x + (1 << (n - 1))) >> n
}

#[inline]
fn floor_i(v: f32) -> i32 {
    v.floor() as i32
}

/// Bilinear weights of `LKTrackerInvoker`.
#[inline]
fn weights(a: f32, b: f32) -> [i32; 4] {
    let one = (1 << W_BITS) as f32;
    let iw00 = round_f32((1.0 - a) * (1.0 - b) * one);
    let iw01 = round_f32(a * (1.0 - b) * one);
    let iw10 = round_f32((1.0 - a) * b * one);
    let iw11 = (1 << W_BITS) - iw00 - iw01 - iw10;
    [iw00, iw01, iw10, iw11]
}

/// One pyramid level of `LKTrackerInvoker` (1 channel, NEON code path).
#[allow(clippy::too_many_arguments)]
fn lk_level(
    ii: &Padded<u8>,
    di: &Padded<i16>,
    jj: &Padded<u8>,
    prev_pts: &[[f32; 2]],
    next_pts: &mut [[f32; 2]],
    status: &mut [u8],
    err: &mut [f32],
    p: &LkParams,
    epsilon2: f64,
    max_count: i32,
    level: usize,
    max_level: usize,
) {
    let win = p.win;
    let ws = win as i32;
    let half = (win as i32 - 1) as f32 * 0.5;
    let n = win; // width * cn
    let scale = (1.0 / (1u64 << level) as f64) as f32;
    let mut iwin = vec![0i16; win * win];
    let mut dwin = vec![0i16; win * win * 2];
    let (icols, irows) = (ii.w as i32, ii.h as i32);
    let (jcols, jrows) = (jj.w as i32, jj.h as i32);
    let min_eig_thr = p.min_eig_threshold as f32;
    for pi in 0..prev_pts.len() {
        let prev_pt = [prev_pts[pi][0] * scale, prev_pts[pi][1] * scale];
        let mut next_pt0 = if level == max_level {
            prev_pt
        } else {
            [next_pts[pi][0] * 2.0, next_pts[pi][1] * 2.0]
        };
        next_pts[pi] = next_pt0;

        let pp = [prev_pt[0] - half, prev_pt[1] - half];
        let ipx = floor_i(pp[0]);
        let ipy = floor_i(pp[1]);
        if ipx < -ws || ipx >= icols || ipy < -ws || ipy >= irows {
            if level == 0 {
                status[pi] = 0;
                err[pi] = 0.0;
            }
            continue;
        }
        let a = pp[0] - ipx as f32;
        let b = pp[1] - ipy as f32;
        let [iw00, iw01, iw10, iw11] = weights(a, b);
        let mut ia11 = 0f32;
        let mut ia12 = 0f32;
        let mut ia22 = 0f32;
        let mut na11 = [0f32; 4];
        let mut na12 = [0f32; 4];
        let mut na22 = [0f32; 4];
        let istep = ii.stride as isize;
        let dstep = di.stride as isize;
        for y in 0..win {
            let so = ii.off(ipx as isize, ipy as isize + y as isize) as isize;
            let dso = di.off(ipx as isize, ipy as isize + y as isize) as isize;
            let src = |k: isize| ii.data[(so + k) as usize] as i32;
            let ds = |k: isize| di.data[(dso + k) as usize] as i32;
            let mut x = 0usize;
            let lane_body = |x: usize| -> (i32, i32, i32) {
                let xi = x as isize;
                let ival = descale(
                    src(xi) * iw00
                        + src(xi + 1) * iw01
                        + (src(xi + istep) * iw10 + src(xi + istep + 1) * iw11),
                    W_BITS - 5,
                );
                let d = 2 * xi;
                let ix = descale(
                    ds(d) * iw00
                        + ds(d + 2) * iw01
                        + (ds(d + dstep) * iw10 + ds(d + dstep + 2) * iw11),
                    W_BITS,
                );
                let iy = descale(
                    ds(d + 1) * iw00
                        + ds(d + 3) * iw01
                        + (ds(d + dstep + 1) * iw10 + ds(d + dstep + 3) * iw11),
                    W_BITS,
                );
                (ival, ix, iy)
            };
            while x + 4 <= n {
                for l in 0..4 {
                    let (ival, ix, iy) = lane_body(x + l);
                    iwin[y * win + x + l] = ival as i16;
                    dwin[(y * win + x + l) * 2] = ix as i16;
                    dwin[(y * win + x + l) * 2 + 1] = iy as i16;
                    na11[l] += (ix.wrapping_mul(ix)) as f32;
                    na12[l] += (ix.wrapping_mul(iy)) as f32;
                    na22[l] += (iy.wrapping_mul(iy)) as f32;
                }
                x += 4;
            }
            while x < n {
                let (ival, ix, iy) = lane_body(x);
                iwin[y * win + x] = ival as i16;
                dwin[(y * win + x) * 2] = ix as i16;
                dwin[(y * win + x) * 2 + 1] = iy as i16;
                ia11 += (ix * ix) as f32;
                ia12 += (ix * iy) as f32;
                ia22 += (iy * iy) as f32;
                x += 1;
            }
        }
        ia11 += na11[0] + na11[1] + na11[2] + na11[3];
        ia12 += na12[0] + na12[1] + na12[2] + na12[3];
        ia22 += na22[0] + na22[1] + na22[2] + na22[3];
        let a11 = ia11 * FLT_SCALE;
        let a12 = ia12 * FLT_SCALE;
        let a22 = ia22 * FLT_SCALE;
        let mut dd = a11.mul_add(a22, -(a12 * a12));
        let d_ = a11 - a22;
        let min_eig =
            ((a22 + a11) - d_.mul_add(d_, (4.0 * a12) * a12).sqrt()) / (2 * win * win) as f32;
        if min_eig < min_eig_thr || dd < f32::EPSILON {
            if level == 0 {
                status[pi] = 0;
            }
            continue;
        }
        dd = 1.0 / dd;
        let mut next_pt = [next_pt0[0] - half, next_pt0[1] - half];
        let mut prev_delta = [0f32; 2];
        let jstep = jj.stride as isize;
        for j in 0..max_count {
            let inx = floor_i(next_pt[0]);
            let iny = floor_i(next_pt[1]);
            if inx < -ws || inx >= jcols || iny < -ws || iny >= jrows {
                if level == 0 {
                    status[pi] = 0;
                }
                break;
            }
            let a = next_pt[0] - inx as f32;
            let b = next_pt[1] - iny as f32;
            let [w00, w01, w10, w11] = weights(a, b);
            let mut ib1 = 0f32;
            let mut ib2 = 0f32;
            let mut nb1 = [0f32; 4];
            let mut nb2 = [0f32; 4];
            for y in 0..win {
                let jo = jj.off(inx as isize, iny as isize + y as isize) as isize;
                let jp = |k: isize| jj.data[(jo + k) as usize] as i32;
                let diff = |x: usize| -> i32 {
                    let xi = x as isize;
                    descale(
                        jp(xi) * w00
                            + jp(xi + 1) * w01
                            + (jp(xi + jstep) * w10 + jp(xi + jstep + 1) * w11),
                        W_BITS - 5,
                    ) - iwin[y * win + x] as i32
                };
                let mut x = 0usize;
                while x + 8 <= n {
                    for l in 0..4 {
                        let (x0, x1) = (x + l, x + 4 + l);
                        let (d0, d1) = (diff(x0), diff(x1));
                        let ix0 = dwin[(y * win + x0) * 2] as i32;
                        let ix1 = dwin[(y * win + x1) * 2] as i32;
                        let iy0 = dwin[(y * win + x0) * 2 + 1] as i32;
                        let iy1 = dwin[(y * win + x1) * 2 + 1] as i32;
                        nb1[l] += (d0.wrapping_mul(ix0)).wrapping_add(d1.wrapping_mul(ix1)) as f32;
                        nb2[l] += (d0.wrapping_mul(iy0)).wrapping_add(d1.wrapping_mul(iy1)) as f32;
                    }
                    x += 8;
                }
                while x < n {
                    let d0 = diff(x);
                    ib1 += (d0 * dwin[(y * win + x) * 2] as i32) as f32;
                    ib2 += (d0 * dwin[(y * win + x) * 2 + 1] as i32) as f32;
                    x += 1;
                }
            }
            ib1 += nb1[0] + nb1[1] + nb1[2] + nb1[3];
            ib2 += nb2[0] + nb2[1] + nb2[2] + nb2[3];
            let b1 = ib1 * FLT_SCALE;
            let b2 = ib2 * FLT_SCALE;
            let delta = [
                a12.mul_add(b2, -(a22 * b1)) * dd,
                a12.mul_add(b1, -(a11 * b2)) * dd,
            ];
            next_pt = [next_pt[0] + delta[0], next_pt[1] + delta[1]];
            next_pts[pi] = [next_pt[0] + half, next_pt[1] + half];
            let dd2 = (delta[0] as f64).mul_add(delta[0] as f64, delta[1] as f64 * delta[1] as f64);
            if dd2 <= epsilon2 {
                break;
            }
            if j > 0
                && ((delta[0] + prev_delta[0]).abs() as f64) < 0.01
                && ((delta[1] + prev_delta[1]).abs() as f64) < 0.01
            {
                next_pts[pi] = [
                    next_pts[pi][0] - delta[0] * 0.5,
                    next_pts[pi][1] - delta[1] * 0.5,
                ];
                break;
            }
            prev_delta = delta;
        }
        next_pt0 = next_pts[pi];
        if status[pi] != 0 && level == 0 {
            let np = [next_pt0[0] - half, next_pt0[1] - half];
            let inx = floor_i(np[0]);
            let iny = floor_i(np[1]);
            if inx < -ws || inx >= jcols || iny < -ws || iny >= jrows {
                status[pi] = 0;
                continue;
            }
            let [w00, w01, w10, w11] = weights(np[0] - inx as f32, np[1] - iny as f32);
            let mut errval = 0f32;
            for y in 0..win {
                let jo = jj.off(inx as isize, iny as isize + y as isize) as isize;
                let jp = |k: isize| jj.data[(jo + k) as usize] as i32;
                for x in 0..n {
                    let xi = x as isize;
                    let diff = descale(
                        jp(xi) * w00
                            + jp(xi + 1) * w01
                            + jp(xi + jstep) * w10
                            + jp(xi + jstep + 1) * w11,
                        W_BITS - 5,
                    ) - iwin[y * win + x] as i32;
                    errval += (diff as f32).abs();
                }
            }
            err[pi] = errval * 1.0 / (32 * win * win) as f32;
        }
    }
}

/// `calcOpticalFlowPyrLK(prev, next, prevPts, nextPts, status, err, Size(win, win),
/// maxLevel, TermCriteria(COUNT | EPS, maxCount, epsilon), flags = 0, minEigThreshold)`
/// for 8-bit grey images. Returns `(nextPts, status, err)`.
pub fn calc_optical_flow_pyr_lk(
    prev: &MatU8,
    next: &MatU8,
    prev_pts: &[[f32; 2]],
    p: &LkParams,
) -> (Vec<[f32; 2]>, Vec<u8>, Vec<f32>) {
    assert!(
        prev.channels() == 1 && next.channels() == 1,
        "LK: grey images expected"
    );
    let npts = prev_pts.len();
    if npts == 0 {
        return (Vec::new(), Vec::new(), Vec::new());
    }
    let (ppyr, plevels, ml) = build_pyramid(prev, p.win, p.max_level);
    let (npyr, _, ml) = build_pyramid(next, p.win, ml);
    lk_pyramids(&ppyr, &plevels, &npyr, ml, prev_pts, p)
}

/// The image pyramid of [`calc_optical_flow_pyr_lk`]: padded levels, plain levels and the
/// effective maximum level.
type Pyramid = (Vec<Padded<u8>>, Vec<MatU8>, usize);

/// [`calc_optical_flow_pyr_lk`] on pyramids built before (both of the same image size).
fn lk_pyramids(
    ppyr: &[Padded<u8>],
    plevels: &[MatU8],
    npyr: &[Padded<u8>],
    ml: usize,
    prev_pts: &[[f32; 2]],
    p: &LkParams,
) -> (Vec<[f32; 2]>, Vec<u8>, Vec<f32>) {
    let npts = prev_pts.len();
    let mut next_pts = vec![[0f32; 2]; npts];
    let mut status = vec![1u8; npts];
    let mut err = vec![0f32; npts];
    let max_count = p.max_count.clamp(0, 100);
    let eps = p.epsilon.clamp(0.0, 10.0);
    let eps2 = eps * eps;
    let derivs: Vec<Padded<i16>> = std::thread::scope(|sc| {
        let hs: Vec<_> = plevels[..=ml].iter().map(|l| sc.spawn(move || scharr_deriv(l, p.win))).collect();
        hs.into_iter().map(|h| h.join().expect("scharr")).collect()
    });
    // Each point is tracked on its own (from the coarsest level down, using only its own
    // result of the level above), so blocks of points run in parallel with the same
    // result as one loop over all points.
    let track = |pts: &[[f32; 2]], next: &mut [[f32; 2]], st: &mut [u8], er: &mut [f32]| {
        for level in (0..=ml).rev() {
            lk_level(&ppyr[level], &derivs[level], &npyr[level], pts, next, st, er, p, eps2, max_count, level, ml);
        }
    };
    let (block, workers) = crate::par::blocks(npts, crate::par::threads(), LK_MIN_BLOCK);
    if workers <= 1 {
        track(prev_pts, &mut next_pts, &mut status, &mut err);
    } else {
        let parts = prev_pts
            .chunks(block)
            .zip(next_pts.chunks_mut(block))
            .zip(status.chunks_mut(block))
            .zip(err.chunks_mut(block));
        crate::par::each(parts, workers, |(((pts, next), st), er)| track(pts, next, st, er));
    }
    (next_pts, status, err)
}

/// Fewest points per thread of [`calc_optical_flow_pyr_lk`].
const LK_MIN_BLOCK: usize = 16;

/// hb's `kltBridge` (`hb_klt` in `internal/vision/cvbridge.cpp`): corners of `prev`
/// tracked forward to `cur` and back; returns the pairs `(p0, p1)` whose forward-backward
/// error is below `fb_thresh`, at most `max_corners`.
#[allow(clippy::too_many_arguments)]
pub fn klt_pairs(
    prev: &MatU8,
    cur: &MatU8,
    max_corners: usize,
    quality: f64,
    min_dist: f64,
    block_size: usize,
    win: usize,
    max_level: usize,
    fb_thresh: f64,
) -> (Vec<[f32; 2]>, Vec<[f32; 2]>) {
    let p0 = good_features_to_track(prev, max_corners, quality, min_dist, block_size);
    if p0.len() < 2 {
        return (Vec::new(), Vec::new());
    }
    let lp = LkParams {
        win,
        max_level,
        max_count: 30,
        epsilon: 0.01,
        min_eig_threshold: 1e-4,
    };
    // Both directions use the same two pyramids (the images have the same size, so the
    // effective maximum level is the same in both orders).
    let (pa, pb): (Pyramid, Pyramid) = if prev.cols() == cur.cols() && prev.rows() == cur.rows() {
        let pa = build_pyramid(prev, lp.win, lp.max_level);
        let pb = build_pyramid(cur, lp.win, pa.2);
        (pa, pb)
    } else {
        let (p1, st, _) = calc_optical_flow_pyr_lk(prev, cur, &p0, &lp);
        let (p0r, st2, _) = calc_optical_flow_pyr_lk(cur, prev, &p1, &lp);
        return fb_pairs(&p0, &p1, &st, &p0r, &st2, max_corners, fb_thresh);
    };
    let (p1, st, _) = lk_pyramids(&pa.0, &pa.1, &pb.0, pa.2, &p0, &lp);
    let (p0r, st2, _) = lk_pyramids(&pb.0, &pb.1, &pa.0, pa.2, &p1, &lp);
    fb_pairs(&p0, &p1, &st, &p0r, &st2, max_corners, fb_thresh)
}

/// One image prepared for [`klt_pairs_frames`]: its pyramid and its corners
/// (`goodFeaturesToTrack`). In a sequence every frame is prepared once and serves first as
/// the current and then as the previous frame; the preparation can run ahead in another
/// thread.
pub struct KltFrame {
    pyr: Pyramid,
    corners: Vec<[f32; 2]>,
}

/// Prepares `img` for [`klt_pairs_frames`] (the parameters as in [`klt_pairs`]).
pub fn klt_frame(
    img: &MatU8,
    max_corners: usize,
    quality: f64,
    min_dist: f64,
    block_size: usize,
    win: usize,
    max_level: usize,
) -> KltFrame {
    let (pyr, corners) = std::thread::scope(|sc| {
        let c = sc.spawn(|| good_features_to_track(img, max_corners, quality, min_dist, block_size));
        let pyr = build_pyramid(img, win, max_level);
        (pyr, c.join().expect("corners"))
    });
    KltFrame { pyr, corners }
}

/// [`klt_pairs`] on prepared frames (same parameters): the same pairs.
pub fn klt_pairs_frames(
    prev: &KltFrame,
    cur: &KltFrame,
    max_corners: usize,
    win: usize,
    max_level: usize,
    fb_thresh: f64,
) -> (Vec<[f32; 2]>, Vec<[f32; 2]>) {
    let p0 = &prev.corners;
    if p0.len() < 2 {
        return (Vec::new(), Vec::new());
    }
    let lp = LkParams {
        win,
        max_level,
        max_count: 30,
        epsilon: 0.01,
        min_eig_threshold: 1e-4,
    };
    let (pa, pb) = (&prev.pyr, &cur.pyr);
    let (a, b) = (&pa.1[0], &pb.1[0]);
    if a.cols() != b.cols() || a.rows() != b.rows() {
        let (p1, st, _) = calc_optical_flow_pyr_lk(a, b, p0, &lp);
        let (p0r, st2, _) = calc_optical_flow_pyr_lk(b, a, &p1, &lp);
        return fb_pairs(p0, &p1, &st, &p0r, &st2, max_corners, fb_thresh);
    }
    // Same size: both pyramids end at the same level (it depends on the size only).
    let (p1, st, _) = lk_pyramids(&pa.0, &pa.1, &pb.0, pa.2, p0, &lp);
    let (p0r, st2, _) = lk_pyramids(&pb.0, &pb.1, &pa.0, pa.2, &p1, &lp);
    fb_pairs(p0, &p1, &st, &p0r, &st2, max_corners, fb_thresh)
}

/// The pairs of `klt_pairs` whose forward-backward error is below `fb_thresh`.
fn fb_pairs(
    p0: &[[f32; 2]],
    p1: &[[f32; 2]],
    st: &[u8],
    p0r: &[[f32; 2]],
    st2: &[u8],
    max_corners: usize,
    fb_thresh: f64,
) -> (Vec<[f32; 2]>, Vec<[f32; 2]>) {
    let (mut a, mut b) = (Vec::new(), Vec::new());
    for i in 0..p0.len() {
        if a.len() >= max_corners {
            break;
        }
        if st[i] == 0 || st2[i] == 0 {
            continue;
        }
        let dx = (p0[i][0] - p0r[i][0]) as f64;
        let dy = (p0[i][1] - p0r[i][1]) as f64;
        if dx.mul_add(dx, dy * dy).sqrt() >= fb_thresh {
            continue;
        }
        a.push(p0[i]);
        b.push(p1[i]);
    }
    (a, b)
}
