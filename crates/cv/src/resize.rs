//! `cv::resize` for 8-bit and 32-bit float images.
//!
//! OpenCV 4.13 on arm64 (as linked by the Go tool) dispatches through two HALs before its
//! generic code: KleidiCV (first) and carotene (second). Which implementation runs depends
//! on depth, channel count, interpolation and scale, and they round differently. This
//! module reproduces that cascade:
//!
//! - KleidiCV: 1-channel 8-bit, exact 2x downscale with INTER_LINEAR/INTER_AREA of an image
//!   with >= 150000 pixels (`resize_to_quarter`); 1-channel INTER_LINEAR exact 2x/4x
//!   upscale (8-bit) and 2x/4x/8x (float).
//! - carotene: 1-channel 8-bit INTER_LINEAR (7-bit weights, or the 11-bit "downsample"
//!   variant for scales in (1, 2]); 8-bit INTER_AREA with scale exactly 2, 4 or 0.5.
//! - OpenCV generic: everything else (fixed point INTER_RESIZE_COEF_BITS = 11 for 8-bit,
//!   float for 32F, integer fast path and float generic path for INTER_AREA).

use crate::mat::{Elem, Mat, MatF32, MatU8};
use crate::sat;

/// Interpolation flags used with resize.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interp {
    Nearest,
    Linear,
    Cubic,
    Area,
}

const COEF_BITS: i32 = 11;
const COEF_SCALE: i32 = 1 << COEF_BITS;

/// `cv::resize(src, dst, Size(dw, dh), 0, 0, interp)` for 8-bit images (1 or 3 channels).
pub fn resize(src: &MatU8, dw: usize, dh: usize, interp: Interp) -> MatU8 {
    assert!(dw > 0 && dh > 0 && !src.is_empty(), "resize: empty size");
    if dw == src.cols() && dh == src.rows() {
        return src.clone();
    }
    let inv_x = dw as f64 / src.cols() as f64;
    let inv_y = dh as f64 / src.rows() as f64;
    resize_u8_hal(src, dw, dh, inv_x, inv_y, interp)
}

/// `cv::resize(src, dst, Size(), fx, fy, interp)`: the size is `round(cols*fx)` x
/// `round(rows*fy)` and the given factors are used as scale.
pub fn resize_scale(src: &MatU8, fx: f64, fy: f64, interp: Interp) -> MatU8 {
    let dw = sat::round_f64(src.cols() as f64 * fx) as usize;
    let dh = sat::round_f64(src.rows() as f64 * fy) as usize;
    assert!(dw > 0 && dh > 0, "resize: empty size");
    if dw == src.cols() && dh == src.rows() {
        return src.clone();
    }
    resize_u8_hal(src, dw, dh, fx, fy, interp)
}

/// `cv::resize` for 32-bit float images.
pub fn resize_f32(src: &MatF32, dw: usize, dh: usize, interp: Interp) -> MatF32 {
    assert!(dw > 0 && dh > 0 && !src.is_empty(), "resize: empty size");
    if dw == src.cols() && dh == src.rows() {
        return src.clone();
    }
    let inv_x = dw as f64 / src.cols() as f64;
    let inv_y = dh as f64 / src.rows() as f64;
    // KleidiCV: 1 channel, INTER_LINEAR, integer upscale 2/4/8.
    if src.channels() == 1
        && interp == Interp::Linear
        && exact_scale(src.cols(), dw, inv_x)
        && exact_scale(src.rows(), dh, inv_y)
    {
        for r in [2usize, 4, 8] {
            if dw == src.cols() * r && dh == src.rows() * r {
                return kleidi_linear_f32(src, r);
            }
        }
    }
    generic::<F32Ops>(src, dw, dh, inv_x, inv_y, interp)
}

fn exact_scale(s: usize, d: usize, inv: f64) -> bool {
    (inv * s as f64 - d as f64).abs() <= f32::EPSILON as f64
}

fn resize_u8_hal(
    src: &MatU8,
    dw: usize,
    dh: usize,
    inv_x: f64,
    inv_y: f64,
    interp: Interp,
) -> MatU8 {
    let (sw, sh, cn) = (src.cols(), src.rows(), src.channels());
    // ---- KleidiCV ----
    if cn == 1 {
        if inv_x == 0.5
            && inv_y == 0.5
            && matches!(interp, Interp::Linear | Interp::Area)
            && sw * sh >= 150_000
        {
            return kleidi_quarter(src, dw, dh);
        }
        if interp == Interp::Linear && exact_scale(sw, dw, inv_x) && exact_scale(sh, dh, inv_y) {
            for r in [2usize, 4] {
                if dw == sw * r && dh == sh * r {
                    return kleidi_linear_u8(src, r);
                }
            }
        }
    }
    // ---- carotene ----
    match interp {
        Interp::Linear => {
            let (dwf, dhf, swf, shf) = (dw as f64, dh as f64, sw as f64, sh as f64);
            if cn == 1
                && sw >= 8
                && dw >= 8
                && dh >= 8
                && inv_x > 0.0
                && inv_y > 0.0
                && (dwf - 0.5) / inv_x - 0.5 < swf
                && (dhf - 0.5) / inv_y - 0.5 < shf
                && (dwf + 0.5) / inv_x + 0.5 >= swf
                && (dhf + 0.5) / inv_y + 0.5 >= shf
                && (dwf / inv_x - swf).abs() < 0.1
                && (dhf / inv_y - shf).abs() < 0.1
            {
                let wr = (1.0 / inv_x) as f32;
                let hr = (1.0 / inv_y) as f32;
                return carotene::resize_linear_c1(src, dw, dh, wr, hr);
            }
        }
        Interp::Area => {
            let wr = (1.0 / inv_x) as f32;
            let hr = (1.0 / inv_y) as f32;
            let ratio_ok = hr == wr && (wr == 2.0 || wr == 4.0 || wr == 0.5);
            if (cn == 1 || cn == 3 || cn == 4)
                && ratio_ok
                && (dw as f64 / inv_x - sw as f64).abs() < 0.1
                && (dh as f64 / inv_y - sh as f64).abs() < 0.1
            {
                return carotene::resize_area(src, dw, dh, wr);
            }
        }
        _ => {}
    }
    generic::<U8Ops>(src, dw, dh, inv_x, inv_y, interp)
}

// ---------------------------------------------------------------------------------------
// KleidiCV
// ---------------------------------------------------------------------------------------

/// KleidiCV `resize_to_quarter_u8`: 2x2 average with rounding.
fn kleidi_quarter(src: &MatU8, dw: usize, dh: usize) -> MatU8 {
    let (sw, sh) = (src.cols(), src.rows());
    let mut out = MatU8::new(dh, dw, 1);
    let s = src.data();
    for dy in 0..dh {
        let y0 = dy * 2;
        for dx in 0..dw {
            let x0 = dx * 2;
            let two_rows = y0 + 1 < sh;
            let two_cols = x0 + 1 < sw;
            let v = match (two_rows, two_cols) {
                (true, true) => {
                    let sum = s[y0 * sw + x0] as u32
                        + s[y0 * sw + x0 + 1] as u32
                        + s[(y0 + 1) * sw + x0] as u32
                        + s[(y0 + 1) * sw + x0 + 1] as u32;
                    (sum + 2) >> 2
                }
                (true, false) => (s[y0 * sw + x0] as u32 + s[(y0 + 1) * sw + x0] as u32 + 1) >> 1,
                (false, true) => (s[y0 * sw + x0] as u32 + s[y0 * sw + x0 + 1] as u32 + 1) >> 1,
                (false, false) => s[y0 * sw + x0] as u32,
            };
            out.data_mut()[dy * dw + dx] = v as u8;
        }
    }
    out
}

/// Sample positions of KleidiCV's integer upscale: (i0, i1, w0, w1) with w0 + w1 = r * 2.
fn kleidi_taps(src_len: usize, r: usize) -> Vec<(usize, usize, u32, u32)> {
    let k = (2 * r) as u32; // weight sum (4 for 2x, 8 for 4x)
    let dst_len = src_len * r;
    let half = r / 2; // edge pixels on each side
    (0..dst_len)
        .map(|d| {
            if d < half {
                (0, 0, k, 0)
            } else if d >= dst_len - half {
                (src_len - 1, src_len - 1, k, 0)
            } else {
                let i = (d - half) / r;
                let j = ((d - half) % r) as u32; // 0..r-1
                let w1 = 2 * j + 1;
                (i, i + 1, k - w1, w1)
            }
        })
        .collect()
}

/// KleidiCV `resize_linear_u8` (exact 2x / 4x upscale, 1 channel).
fn kleidi_linear_u8(src: &MatU8, r: usize) -> MatU8 {
    let (sw, sh) = (src.cols(), src.rows());
    let tx = kleidi_taps(sw, r);
    let ty = kleidi_taps(sh, r);
    let k = (2 * r) as u32;
    let shift = 2 * k.trailing_zeros();
    let bias = (k * k) / 2;
    let mut out = MatU8::new(sh * r, sw * r, 1);
    let s = src.data();
    let dw = sw * r;
    for (dy, &(y0, y1, wy0, wy1)) in ty.iter().enumerate() {
        for (dx, &(x0, x1, wx0, wx1)) in tx.iter().enumerate() {
            let v = wy0 * wx0 * s[y0 * sw + x0] as u32
                + wy0 * wx1 * s[y0 * sw + x1] as u32
                + wy1 * wx0 * s[y1 * sw + x0] as u32
                + wy1 * wx1 * s[y1 * sw + x1] as u32;
            out.data_mut()[dy * dw + dx] = ((v + bias) >> shift) as u8;
        }
    }
    out
}

/// KleidiCV `resize_linear_f32` (exact 2x / 4x / 8x upscale, 1 channel). Not bit-exact:
/// computed as separable float bilinear interpolation.
fn kleidi_linear_f32(src: &MatF32, r: usize) -> MatF32 {
    let (sw, sh) = (src.cols(), src.rows());
    let tx = kleidi_taps(sw, r);
    let ty = kleidi_taps(sh, r);
    let k = (2 * r) as f32;
    let mut out = MatF32::new(sh * r, sw * r, 1);
    let s = src.data();
    let dw = sw * r;
    for (dy, &(y0, y1, wy0, wy1)) in ty.iter().enumerate() {
        let (fy0, fy1) = (wy0 as f32 / k, wy1 as f32 / k);
        for (dx, &(x0, x1, wx0, wx1)) in tx.iter().enumerate() {
            let (fx0, fx1) = (wx0 as f32 / k, wx1 as f32 / k);
            let top = s[y0 * sw + x0] * fx0 + s[y0 * sw + x1] * fx1;
            let bot = s[y1 * sw + x0] * fx0 + s[y1 * sw + x1] * fx1;
            out.data_mut()[dy * dw + dx] = top * fy0 + bot * fy1;
        }
    }
    out
}

// ---------------------------------------------------------------------------------------
// carotene
// ---------------------------------------------------------------------------------------

mod carotene {
    use crate::mat::MatU8;

    /// `resizeAreaOpenCV`: ratio 2 (2x2 mean, rounded), 4 (4x4 mean, ties to even) or
    /// 0.5 (pixel doubling).
    pub fn resize_area(src: &MatU8, dw: usize, dh: usize, wr: f32) -> MatU8 {
        let cn = src.channels();
        let mut out = MatU8::new(dh, dw, cn);
        if wr == 0.5 {
            for dy in 0..dh {
                let sy = dy / 2;
                for dx in 0..dw {
                    let sx = dx / 2;
                    for c in 0..cn {
                        out.set(dy, dx, c, src.at(sy, sx, c));
                    }
                }
            }
            return out;
        }
        let r = wr as usize;
        for dy in 0..dh {
            for dx in 0..dw {
                for c in 0..cn {
                    let mut sum = 0u32;
                    for yy in 0..r {
                        for xx in 0..r {
                            sum += src.at(dy * r + yy, dx * r + xx, c) as u32;
                        }
                    }
                    let v = if r == 2 {
                        (sum + 2) >> 2
                    } else {
                        ((sum as i32 - (((1 << 4) & !(sum as i32)) >> 4) + 8) >> 4) as u32
                    };
                    out.set(dy, dx, c, v as u8);
                }
            }
        }
        out
    }

    /// `resizeLinearOpenCV` for one channel.
    pub fn resize_linear_c1(src: &MatU8, dw: usize, dh: usize, wr: f32, hr: f32) -> MatU8 {
        if wr <= 1.0 && hr <= 1.0 {
            chan(src, dw, dh, wr, hr)
        } else if wr <= 2.0 && hr <= 2.0 && src.cols() >= 16 {
            downsample(src, dw, dh, wr, hr)
        } else {
            chan(src, dw, dh, wr, hr)
        }
    }

    /// `resizeLinearOpenCVchan<1>` + `resize_bilinear_rows`: 7-bit weights, vertical pass
    /// first, both passes rounded.
    fn chan(src: &MatU8, dw: usize, dh: usize, wr: f32, hr: f32) -> MatU8 {
        let (sw, sh) = (src.cols() as i64, src.rows() as i64);
        let off_x = 0.5f32 * wr - 0.5;
        // columns: (srcl, srch, weight of srcl)
        let cols: Vec<(usize, usize, u16)> = (0..dw)
            .map(|j| {
                let w = (j as f32).mul_add(wr, off_x);
                let wi = w as i32; // truncation
                let srch = if (wi as f32) < w { wi + 1 } else { wi };
                let w2 = (srch as f32 - w) * 128.0;
                let cw = if w2 <= 0.0 { 0 } else { w2 as u32 } as u16 & 0xff;
                let srch_c = (srch as i64).min(sw - 1);
                let srcl_c = ((srch - 1) as i64).max(0).min(sw - 1);
                (srcl_c as usize, srch_c as usize, cw)
            })
            .collect();
        let off_y = 0.5f32 * hr - 0.5;
        let mut out = MatU8::new(dh, dw, 1);
        let s = src.data();
        let swu = src.cols();
        let mut vert = vec![0u8; swu];
        for i in 0..dh {
            let w = (i as f32).mul_add(hr, off_y);
            let src_row = w.floor() as i64;
            let src_row2 = src_row + 1;
            let rw = ((src_row2 as f32 - w) * 128.0) as u32 as u8 as u16;
            let r0 = src_row.max(0) as usize;
            let r1 = src_row2.min(sh - 1) as usize;
            for c in 0..swu {
                let v = s[r0 * swu + c] as u16 * rw + s[r1 * swu + c] as u16 * (128 - rw);
                vert[c] = ((v + 64) >> 7) as u8;
            }
            let orow = out.row_mut(i);
            for (j, &(l, h, cw)) in cols.iter().enumerate() {
                let v = vert[l] as u16 * cw + vert[h] as u16 * (128 - cw);
                orow[j] = ((v + 64) >> 7) as u8;
            }
        }
        out
    }

    /// `downsample_bilinear_8uc1` (scale in (1, 2]): 11-bit weights, "ugly version
    /// matching OpenCV's SSE optimization".
    fn downsample(src: &MatU8, dw: usize, dh: usize, wr: f32, hr: f32) -> MatU8 {
        const SHIFT: i32 = 11;
        let (sw, sh) = (src.cols() as i64, src.rows() as i64);
        let off_x = 0.5f32 * wr - 0.5;
        let off_y = 0.5f32 * hr - 0.5;
        let cols: Vec<(usize, usize, i32)> = (0..dw)
            .map(|k| {
                let c = (k as f32).mul_add(wr, off_x);
                let c1 = c as i64;
                let c2 = c1 + 1;
                let cw = ((c2 as f32 - c).mul_add((1 << SHIFT) as f32, 0.5)).floor() as i32 as i16
                    as i32;
                (c1.max(0) as usize, c2.min(sw - 1) as usize, cw)
            })
            .collect();
        let mut out = MatU8::new(dh, dw, 1);
        let s = src.data();
        let swu = src.cols();
        for row in 0..dh {
            let r = (row as f32).mul_add(hr, off_y);
            let src_row = r.floor() as i64;
            let src_row2 = src_row + 1;
            let rweight = src_row2 as f32 - r;
            let b2 = rweight.mul_add((1 << SHIFT) as f32, 0.5).floor() as i32;
            let r1 = src_row.max(0) as usize;
            let r2 = src_row2.min(sh - 1) as usize;
            let vrw = b2 as i16 as i32;
            let vrw2 = ((1 << SHIFT) - b2) as i16 as i32;
            let row1 = &s[r1 * swu..(r1 + 1) * swu];
            let row2 = &s[r2 * swu..(r2 + 1) * swu];
            let orow = out.row_mut(row);
            for (j, &(c1, c2, cw)) in cols.iter().enumerate() {
                let h = |rr: &[u8]| -> i32 {
                    let hi = rr[c2] as i32;
                    let lo = rr[c1] as i32;
                    (hi << SHIFT) + (lo - hi) * cw
                };
                let v1 = ((h(row1) >> 4) as i16) as i32;
                let v2 = ((h(row2) >> 4) as i16) as i32;
                let v1s = qdmulh(v1, vrw);
                let v2s = qdmulh(v2, vrw2);
                let sum = ((v1s >> 1) + (v2s >> 1)) as i16 as i32;
                orow[j] = ((sum + 2) >> 2).clamp(0, 255) as u8;
            }
        }
        out
    }

    /// NEON `vqdmulh_s16`: saturate((2 * a * b) >> 16).
    fn qdmulh(a: i32, b: i32) -> i32 {
        ((2 * a as i64 * b as i64) >> 16).clamp(i16::MIN as i64, i16::MAX as i64) as i32
    }
}

// ---------------------------------------------------------------------------------------
// OpenCV generic implementation
// ---------------------------------------------------------------------------------------

/// Depth specific parts of the generic resize.
trait ResizeOps {
    type T: Elem;
    /// Fixed-point coefficients (8-bit) or float.
    const FIXPT: bool;
    /// Horizontal linear pass into the work buffer (ints as i64 for 8-bit, f32 as f64 bits).
    fn hlinear(
        row: &[Self::T],
        xofs: &[usize],
        alpha: &[f32],
        ialpha: &[i32],
        xmax: usize,
        cn: usize,
        out: &mut [f64],
    );
    fn hcubic(
        row: &[Self::T],
        xofs: &[isize],
        alpha: &[f32],
        ialpha: &[i32],
        xmin: usize,
        xmax: usize,
        cn: usize,
        out: &mut [f64],
    );
    fn vlinear(r0: &[f64], r1: &[f64], beta: [f32; 2], ibeta: [i32; 2], out: &mut [Self::T]);
    fn vcubic(rows: [&[f64]; 4], beta: [f32; 4], ibeta: [i32; 4], out: &mut [Self::T]);
    fn area_fast(src: &Mat<Self::T>, dw: usize, dh: usize, sx: usize, sy: usize) -> Mat<Self::T>;
    fn store_area(sum: &[f32], out: &mut [Self::T]);
}

struct U8Ops;
struct F32Ops;

impl ResizeOps for U8Ops {
    type T = u8;
    const FIXPT: bool = true;

    fn hlinear(
        row: &[u8],
        xofs: &[usize],
        _a: &[f32],
        ia: &[i32],
        xmax: usize,
        cn: usize,
        out: &mut [f64],
    ) {
        for dx in 0..out.len() {
            let sx = xofs[dx];
            out[dx] = if dx < xmax {
                (row[sx] as i32 * ia[dx * 2] + row[sx + cn] as i32 * ia[dx * 2 + 1]) as f64
            } else {
                (row[sx] as i32 * COEF_SCALE) as f64
            };
        }
    }

    fn hcubic(
        row: &[u8],
        xofs: &[isize],
        _a: &[f32],
        ia: &[i32],
        xmin: usize,
        xmax: usize,
        cn: usize,
        out: &mut [f64],
    ) {
        let sw = row.len() as isize;
        let cnn = cn as isize;
        for dx in 0..out.len() {
            let sx = xofs[dx];
            let a = &ia[dx * 4..dx * 4 + 4];
            let v: i32 = if dx < xmin || dx >= xmax {
                let mut v = 0i32;
                for j in 0..4 {
                    let mut sxj = sx - cnn + j as isize * cnn;
                    if sxj < 0 || sxj >= sw {
                        while sxj < 0 {
                            sxj += cnn;
                        }
                        while sxj >= sw {
                            sxj -= cnn;
                        }
                    }
                    v = v.wrapping_add(row[sxj as usize] as i32 * a[j]);
                }
                v
            } else {
                let s = |o: isize| row[(sx + o) as usize] as i32;
                (s(-cnn) * a[0])
                    .wrapping_add(s(0) * a[1])
                    .wrapping_add(s(cnn) * a[2])
                    .wrapping_add(s(2 * cnn) * a[3])
            };
            out[dx] = v as f64;
        }
    }

    fn vlinear(r0: &[f64], r1: &[f64], _b: [f32; 2], ib: [i32; 2], out: &mut [u8]) {
        for x in 0..out.len() {
            let s0 = r0[x] as i32;
            let s1 = r1[x] as i32;
            let v = (((ib[0] * (s0 >> 4)) >> 16) + ((ib[1] * (s1 >> 4)) >> 16) + 2) >> 2;
            out[x] = v as u8;
        }
    }

    fn vcubic(rows: [&[f64]; 4], _b: [f32; 4], ib: [i32; 4], out: &mut [u8]) {
        let width = out.len();
        let vec_end = width - width % 8;
        let scale = 1.0f32 / (COEF_SCALE * COEF_SCALE) as f32;
        let fb = [
            ib[0] as f32 * scale,
            ib[1] as f32 * scale,
            ib[2] as f32 * scale,
            ib[3] as f32 * scale,
        ];
        for x in 0..vec_end {
            let s = |k: usize| rows[k][x] as i32 as f32;
            let v = s(0).mul_add(
                fb[0],
                s(1).mul_add(fb[1], s(2).mul_add(fb[2], s(3) * fb[3])),
            );
            out[x] = sat::u8_from_i32(sat::i16_from_i32(sat::round_f32(v)) as i32);
        }
        for x in vec_end..width {
            let s = |k: usize| rows[k][x] as i32;
            let v = (s(0).wrapping_mul(ib[0]))
                .wrapping_add(s(1).wrapping_mul(ib[1]))
                .wrapping_add(s(2).wrapping_mul(ib[2]))
                .wrapping_add(s(3).wrapping_mul(ib[3]));
            out[x] = sat::u8_from_i32(v.wrapping_add(1 << 21) >> 22);
        }
    }

    fn area_fast(src: &MatU8, dw: usize, dh: usize, scx: usize, scy: usize) -> MatU8 {
        let cn = src.channels();
        let (sw, sh) = (src.cols(), src.rows());
        let area = (scx * scy) as f32;
        let scale = 1.0f32 / area;
        let mut out = MatU8::new(dh, dw, cn);
        let dwidth1 = (sw / scx) * cn;
        for dy in 0..dh {
            let sy0 = dy * scy;
            let w = if sy0 + scy <= sh { dwidth1 } else { 0 };
            if sy0 >= sh {
                continue;
            }
            for dxc in 0..dw * cn {
                let dx = dxc / cn;
                let c = dxc % cn;
                let sx0 = dx * scx;
                let v = if dxc < w {
                    if scx == 2 && scy == 2 && (cn == 1 || cn == 3 || cn == 4) {
                        let sum = src.at(sy0, sx0, c) as i32
                            + src.at(sy0, sx0 + 1, c) as i32
                            + src.at(sy0 + 1, sx0, c) as i32
                            + src.at(sy0 + 1, sx0 + 1, c) as i32;
                        ((sum + 2) >> 2) as u8
                    } else {
                        let mut sum = 0i32;
                        for yy in 0..scy {
                            for xx in 0..scx {
                                sum += src.at(sy0 + yy, sx0 + xx, c) as i32;
                            }
                        }
                        sat::u8_from_f32(sum as f32 * scale)
                    }
                } else {
                    let (mut sum, mut count) = (0i32, 0i32);
                    for yy in 0..scy {
                        if sy0 + yy >= sh {
                            break;
                        }
                        for xx in 0..scx {
                            if sx0 + xx >= sw {
                                break;
                            }
                            sum += src.at(sy0 + yy, sx0 + xx, c) as i32;
                            count += 1;
                        }
                    }
                    sat::u8_from_f32(sum as f32 / count as f32)
                };
                out.set(dy, dx, c, v);
            }
        }
        out
    }

    fn store_area(sum: &[f32], out: &mut [u8]) {
        for (o, &s) in out.iter_mut().zip(sum) {
            *o = sat::u8_from_f32(s);
        }
    }
}

impl ResizeOps for F32Ops {
    type T = f32;
    const FIXPT: bool = false;

    fn hlinear(
        row: &[f32],
        xofs: &[usize],
        a: &[f32],
        _ia: &[i32],
        xmax: usize,
        cn: usize,
        out: &mut [f64],
    ) {
        let len0 = xmax & !3;
        for dx in 0..out.len() {
            let sx = xofs[dx];
            let v = if dx < len0 {
                row[sx] * a[dx * 2] + row[sx + cn] * a[dx * 2 + 1]
            } else if dx < xmax {
                row[sx].mul_add(a[dx * 2], row[sx + cn] * a[dx * 2 + 1])
            } else {
                row[sx]
            };
            out[dx] = v as f64;
        }
    }

    fn hcubic(
        row: &[f32],
        xofs: &[isize],
        a: &[f32],
        _ia: &[i32],
        xmin: usize,
        xmax: usize,
        cn: usize,
        out: &mut [f64],
    ) {
        let sw = row.len() as isize;
        let cnn = cn as isize;
        for dx in 0..out.len() {
            let sx = xofs[dx];
            let al = &a[dx * 4..dx * 4 + 4];
            let v: f32 = if dx < xmin || dx >= xmax {
                let mut v = 0f32;
                for j in 0..4 {
                    let mut sxj = sx - cnn + j as isize * cnn;
                    while sxj < 0 {
                        sxj += cnn;
                    }
                    while sxj >= sw {
                        sxj -= cnn;
                    }
                    v = row[sxj as usize].mul_add(al[j], v);
                }
                v
            } else {
                let s = |o: isize| row[(sx + o) as usize];
                let v = s(-cnn).mul_add(al[0], s(0) * al[1]);
                let v = s(cnn).mul_add(al[2], v);
                s(2 * cnn).mul_add(al[3], v)
            };
            out[dx] = v as f64;
        }
    }

    fn vlinear(r0: &[f64], r1: &[f64], b: [f32; 2], _ib: [i32; 2], out: &mut [f32]) {
        for x in 0..out.len() {
            out[x] = (r0[x] as f32).mul_add(b[0], r1[x] as f32 * b[1]);
        }
    }

    fn vcubic(rows: [&[f64]; 4], b: [f32; 4], _ib: [i32; 4], out: &mut [f32]) {
        let width = out.len();
        let vec_end = width - width % 4;
        for x in 0..width {
            let s = |k: usize| rows[k][x] as f32;
            out[x] = if x < vec_end {
                s(0).mul_add(b[0], s(1).mul_add(b[1], s(2).mul_add(b[2], s(3) * b[3])))
            } else {
                s(3).mul_add(b[3], s(2).mul_add(b[2], s(0).mul_add(b[0], s(1) * b[1])))
            };
        }
    }

    fn area_fast(src: &MatF32, dw: usize, dh: usize, scx: usize, scy: usize) -> MatF32 {
        let cn = src.channels();
        let (sw, sh) = (src.cols(), src.rows());
        let scale = 1.0f32 / (scx * scy) as f32;
        let mut out = MatF32::new(dh, dw, cn);
        let dwidth1 = (sw / scx) * cn;
        let simd = scx == 2 && scy == 2 && (cn == 1 || cn == 4);
        for dy in 0..dh {
            let sy0 = dy * scy;
            if sy0 >= sh {
                continue;
            }
            let w = if sy0 + scy <= sh { dwidth1 } else { 0 };
            let vec_end = if simd { w - w % 4 } else { 0 };
            for dxc in 0..dw * cn {
                let dx = dxc / cn;
                let c = dxc % cn;
                let sx0 = dx * scx;
                let v = if dxc < vec_end {
                    let a = src.at(sy0, sx0, c) + src.at(sy0, sx0 + 1, c);
                    let b = src.at(sy0 + 1, sx0, c) + src.at(sy0 + 1, sx0 + 1, c);
                    (a + b) * 0.25
                } else if dxc < w {
                    let mut vals = Vec::with_capacity(scx * scy);
                    for yy in 0..scy {
                        for xx in 0..scx {
                            vals.push(src.at(sy0 + yy, sx0 + xx, c));
                        }
                    }
                    let mut sum = 0f32;
                    let mut k = 0;
                    while k + 4 <= vals.len() {
                        sum += vals[k] + vals[k + 1] + vals[k + 2] + vals[k + 3];
                        k += 4;
                    }
                    while k < vals.len() {
                        sum += vals[k];
                        k += 1;
                    }
                    sum * scale
                } else {
                    let (mut sum, mut count) = (0f32, 0i32);
                    for yy in 0..scy {
                        if sy0 + yy >= sh {
                            break;
                        }
                        for xx in 0..scx {
                            if sx0 + xx >= sw {
                                break;
                            }
                            sum += src.at(sy0 + yy, sx0 + xx, c);
                            count += 1;
                        }
                    }
                    sum / count as f32
                };
                out.set(dy, dx, c, v);
            }
        }
        out
    }

    fn store_area(sum: &[f32], out: &mut [f32]) {
        out.copy_from_slice(sum);
    }
}

/// `interpolateCubic` (A = -0.75).
fn interpolate_cubic(x: f32) -> [f32; 4] {
    const A: f32 = -0.75;
    let c0 = ((A * (x + 1.0) - 5.0 * A) * (x + 1.0) + 8.0 * A) * (x + 1.0) - 4.0 * A;
    let c1 = ((A + 2.0) * x - (A + 3.0)) * x * x + 1.0;
    let c2 = ((A + 2.0) * (1.0 - x) - (A + 3.0)) * (1.0 - x) * (1.0 - x) + 1.0;
    let c3 = 1.0 - c0 - c1 - c2;
    [c0, c1, c2, c3]
}

/// Same as `interpolate_cubic`, but with the multiply-adds fused the way clang contracts
/// the C++ expressions (`-ffp-contract=on`).
fn interpolate_cubic_fused(x: f32) -> [f32; 4] {
    const A: f32 = -0.75;
    let x1 = x + 1.0;
    // ((A*x1 - 5A)*x1 + 8A)*x1 - 4A
    let t = A.mul_add(x1, -(5.0 * A));
    let t = t.mul_add(x1, 8.0 * A);
    let c0 = t.mul_add(x1, -(4.0 * A));
    // ((A+2)*x - (A+3))*x*x + 1
    let t = (A + 2.0).mul_add(x, -(A + 3.0));
    let c1 = (t * x).mul_add(x, 1.0);
    let y = 1.0 - x;
    let t = (A + 2.0).mul_add(y, -(A + 3.0));
    let c2 = (t * y).mul_add(y, 1.0);
    let c3 = 1.0 - c0 - c1 - c2;
    [c0, c1, c2, c3]
}

/// Whether OpenCV's scalar float expressions are contracted to FMA (clang default).
const CONTRACT: bool = true;

fn cubic_coeffs(x: f32) -> [f32; 4] {
    if CONTRACT {
        interpolate_cubic_fused(x)
    } else {
        interpolate_cubic(x)
    }
}

/// `(a + 0.5) * s - 0.5` style double expression, optionally contracted.
#[inline]
fn madd64(a: f64, b: f64, c: f64) -> f64 {
    if CONTRACT { a.mul_add(b, c) } else { a * b + c }
}

fn generic<O: ResizeOps>(
    src: &Mat<O::T>,
    dw: usize,
    dh: usize,
    inv_x: f64,
    inv_y: f64,
    mut interp: Interp,
) -> Mat<O::T> {
    let (sw, sh, cn) = (src.cols(), src.rows(), src.channels());
    if interp == Interp::Nearest {
        return resize_nn(src, dw, dh, inv_x, inv_y);
    }
    let scale_x = 1.0 / inv_x;
    let scale_y = 1.0 / inv_y;
    let iscale_x = sat::round_f64(scale_x);
    let iscale_y = sat::round_f64(scale_y);
    let is_area_fast = (scale_x - iscale_x as f64).abs() < f64::EPSILON
        && (scale_y - iscale_y as f64).abs() < f64::EPSILON;
    if interp == Interp::Linear && is_area_fast && iscale_x == 2 && iscale_y == 2 {
        interp = Interp::Area;
    }
    if interp == Interp::Area && scale_x >= 1.0 && scale_y >= 1.0 {
        if is_area_fast {
            return O::area_fast(src, dw, dh, iscale_x as usize, iscale_y as usize);
        }
        return resize_area_generic::<O>(src, dw, dh, scale_x, scale_y);
    }

    let area_mode = interp == Interp::Area;
    let ksize: usize = if interp == Interp::Cubic { 4 } else { 2 };
    let ksize2 = (ksize / 2) as i32;
    let width = dw * cn;
    let mut xmin = 0usize;
    let mut xmax = dw;
    let mut xofs = vec![0isize; width];
    let mut alpha = vec![0f32; width * ksize];
    let mut ialpha = vec![0i32; width * ksize];
    for dx in 0..dw {
        let (mut sx, mut fx);
        if !area_mode {
            fx = madd64(dx as f64 + 0.5, scale_x, -0.5) as f32;
            sx = (fx as f64).floor() as i32;
            fx -= sx as f32;
        } else {
            sx = sat::floor_f64(dx as f64 * scale_x);
            fx = madd64(-((sx + 1) as f64), inv_x, (dx + 1) as f64) as f32;
            fx = if fx <= 0.0 {
                0.0
            } else {
                fx - (fx as f64).floor() as f32
            };
        }
        if sx < ksize2 - 1 {
            xmin = dx + 1;
            if sx < 0 && interp != Interp::Cubic {
                fx = 0.0;
                sx = 0;
            }
        }
        if sx + ksize2 >= sw as i32 {
            xmax = xmax.min(dx);
            if sx >= sw as i32 - 1 && interp != Interp::Cubic {
                fx = 0.0;
                sx = sw as i32 - 1;
            }
        }
        for k in 0..cn {
            xofs[dx * cn + k] = sx as isize * cn as isize + k as isize;
        }
        let cbuf: Vec<f32> = if interp == Interp::Cubic {
            cubic_coeffs(fx).to_vec()
        } else {
            vec![1.0 - fx, fx]
        };
        for k in 0..cn * ksize {
            let v = cbuf[k % ksize];
            alpha[dx * cn * ksize + k] = v;
            ialpha[dx * cn * ksize + k] = sat::i16_from_f32(v * COEF_SCALE as f32) as i32;
        }
    }
    let mut yofs = vec![0i32; dh];
    let mut beta = vec![0f32; dh * ksize];
    let mut ibeta = vec![0i32; dh * ksize];
    for dy in 0..dh {
        let (sy, mut fy);
        if !area_mode {
            fy = madd64(dy as f64 + 0.5, scale_y, -0.5) as f32;
            sy = (fy as f64).floor() as i32;
            fy -= sy as f32;
        } else {
            sy = sat::floor_f64(dy as f64 * scale_y);
            fy = madd64(-((sy + 1) as f64), inv_y, (dy + 1) as f64) as f32;
            fy = if fy <= 0.0 {
                0.0
            } else {
                fy - (fy as f64).floor() as f32
            };
        }
        yofs[dy] = sy;
        let cbuf: Vec<f32> = if interp == Interp::Cubic {
            cubic_coeffs(fy).to_vec()
        } else {
            vec![1.0 - fy, fy]
        };
        for k in 0..ksize {
            beta[dy * ksize + k] = cbuf[k];
            ibeta[dy * ksize + k] = sat::i16_from_f32(cbuf[k] * COEF_SCALE as f32) as i32;
        }
    }
    let _ = O::FIXPT;

    let (xmin_c, xmax_c) = (xmin * cn, xmax * cn);
    let xofs_u: Vec<usize> = xofs.iter().map(|&v| v as usize).collect();
    let mut out = Mat::<O::T>::new(dh, dw, cn);
    let mut rows: Vec<Vec<f64>> = (0..ksize).map(|_| vec![0f64; width]).collect();
    let mut row_sy: Vec<i64> = vec![-1; ksize];
    for dy in 0..dh {
        let sy0 = yofs[dy];
        for k in 0..ksize {
            let sy = (sy0 - ksize2 + 1 + k as i32).clamp(0, sh as i32 - 1) as i64;
            if row_sy[k] != sy {
                // (OpenCV reuses already computed rows; the values are identical.)
                let srow = src.row(sy as usize);
                if ksize == 2 {
                    O::hlinear(srow, &xofs_u, &alpha, &ialpha, xmax_c, cn, &mut rows[k]);
                } else {
                    O::hcubic(
                        srow,
                        &xofs,
                        &alpha,
                        &ialpha,
                        xmin_c,
                        xmax_c,
                        cn,
                        &mut rows[k],
                    );
                }
                row_sy[k] = sy;
            }
        }
        let orow = out.row_mut(dy);
        if ksize == 2 {
            O::vlinear(
                &rows[0],
                &rows[1],
                [beta[dy * 2], beta[dy * 2 + 1]],
                [ibeta[dy * 2], ibeta[dy * 2 + 1]],
                orow,
            );
        } else {
            let b = [
                beta[dy * 4],
                beta[dy * 4 + 1],
                beta[dy * 4 + 2],
                beta[dy * 4 + 3],
            ];
            let ib = [
                ibeta[dy * 4],
                ibeta[dy * 4 + 1],
                ibeta[dy * 4 + 2],
                ibeta[dy * 4 + 3],
            ];
            O::vcubic([&rows[0], &rows[1], &rows[2], &rows[3]], b, ib, orow);
        }
    }
    out
}

/// `resizeNN`.
fn resize_nn<T: Elem>(src: &Mat<T>, dw: usize, dh: usize, fx: f64, fy: f64) -> Mat<T> {
    let (sw, sh, cn) = (src.cols(), src.rows(), src.channels());
    let ifx = 1.0 / fx;
    let ify = 1.0 / fy;
    let xofs: Vec<usize> = (0..dw)
        .map(|x| (sat::floor_f64(x as f64 * ifx).max(0) as usize).min(sw - 1))
        .collect();
    let mut out = Mat::<T>::new(dh, dw, cn);
    for y in 0..dh {
        let sy = (sat::floor_f64(y as f64 * ify).max(0) as usize).min(sh - 1);
        let srow = src.row(sy);
        let orow = out.row_mut(y);
        for (x, &sx) in xofs.iter().enumerate() {
            orow[x * cn..(x + 1) * cn].copy_from_slice(&srow[sx * cn..(sx + 1) * cn]);
        }
    }
    out
}

struct Decimate {
    si: usize,
    di: usize,
    alpha: f32,
}

fn compute_area_tab(ssize: usize, dsize: usize, cn: usize, scale: f64) -> Vec<Decimate> {
    let mut tab = Vec::new();
    for dx in 0..dsize {
        let fsx1 = dx as f64 * scale;
        let fsx2 = fsx1 + scale;
        let cell_width = scale.min(ssize as f64 - fsx1);
        let mut sx1 = sat::ceil_f64(fsx1);
        let mut sx2 = sat::floor_f64(fsx2);
        sx2 = sx2.min(ssize as i32 - 1);
        sx1 = sx1.min(sx2);
        if sx1 as f64 - fsx1 > 1e-3 {
            tab.push(Decimate {
                di: dx * cn,
                si: (sx1 as usize - 1) * cn,
                alpha: ((sx1 as f64 - fsx1) / cell_width) as f32,
            });
        }
        for sx in sx1..sx2 {
            tab.push(Decimate {
                di: dx * cn,
                si: sx as usize * cn,
                alpha: (1.0 / cell_width) as f32,
            });
        }
        if fsx2 - sx2 as f64 > 1e-3 {
            tab.push(Decimate {
                di: dx * cn,
                si: sx2 as usize * cn,
                alpha: ((fsx2 - sx2 as f64).min(1.0).min(cell_width) / cell_width) as f32,
            });
        }
    }
    tab
}

/// `ResizeArea_Invoker` (non-integer downscale).
fn resize_area_generic<O: ResizeOps>(
    src: &Mat<O::T>,
    dw: usize,
    dh: usize,
    scale_x: f64,
    scale_y: f64,
) -> Mat<O::T> {
    let cn = src.channels();
    let xtab = compute_area_tab(src.cols(), dw, cn, scale_x);
    let ytab = compute_area_tab(src.rows(), dh, 1, scale_y);
    let width = dw * cn;
    let mut out = Mat::<O::T>::new(dh, dw, cn);
    let mut buf = vec![0f32; width];
    let mut sum = vec![0f32; width];
    // number of leading elements handled by 4-lane SIMD in mul/muladd (dx + 4 < width)
    let vec_end = if width > 4 { ((width - 1) / 4) * 4 } else { 0 };
    let mut prev_dy = ytab[0].di;
    for (j, yt) in ytab.iter().enumerate() {
        let beta = yt.alpha;
        let dy = yt.di;
        let srow = src.row(yt.si);
        buf.iter_mut().for_each(|v| *v = 0.0);
        for xt in &xtab {
            for c in 0..cn {
                let s = srow[xt.si + c].to_f64() as f32;
                buf[xt.di + c] = if CONTRACT {
                    s.mul_add(xt.alpha, buf[xt.di + c])
                } else {
                    buf[xt.di + c] + s * xt.alpha
                };
            }
        }
        if dy != prev_dy || j == 0 {
            if j != 0 {
                O::store_area(&sum, out.row_mut(prev_dy));
            }
            for dx in 0..width {
                sum[dx] = beta * buf[dx];
            }
            prev_dy = dy;
        } else {
            for dx in 0..width {
                sum[dx] = if dx < vec_end || !CONTRACT {
                    sum[dx] + beta * buf[dx]
                } else {
                    beta.mul_add(buf[dx], sum[dx])
                };
            }
        }
    }
    O::store_area(&sum, out.row_mut(prev_dy));
    out
}
