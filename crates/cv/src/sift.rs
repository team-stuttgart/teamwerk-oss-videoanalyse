//! `cv::SIFT::create(nfeatures)->detectAndCompute(gray, noArray(), kps, desc)` as hb's
//! `SIFTFeatures` calls it (3 octave layers, contrast threshold 0.04, edge threshold 10,
//! sigma 1.6, float descriptors, `enable_precise_upscale = false`), ported from OpenCV 4.13
//! `features2d/src/sift.dispatch.cpp` / `sift.simd.hpp` for the arm64 build:
//!
//! - Gaussian kernels from OpenCV's softfloat (`getGaussianKernelBitExact`, softfloat `exp`),
//!   separable float filtering with the fused multiply-adds of `RowVec_32f` /
//!   `SymmColumnVec_32f`;
//! - `cv::hal::exp32f` = KleidiCV `exp_f32` (NEON polynomial, `expf` for the tail),
//!   `cv::hal::fastAtan2` / `magnitude32f` = carotene (`vrecpeq`/`vrsqrteq` estimates with
//!   Newton steps, emulated bit-exactly in [`crate::neon`]);
//! - the NEON / scalar split of the histogram loops and clang's FMA contraction of the
//!   scalar expressions (`-ffp-contract=on`);
//! - keypoint order from libc++ `std::sort` / `std::nth_element` / `std::partition`.

// Index loops and negated float comparisons mirror the C++ code (NaN semantics).
#![allow(clippy::needless_range_loop, clippy::neg_cmp_op_on_partial_ord)]

use crate::libcxx;
use crate::mat::{MatF32, MatU8};
use crate::neon::{carotene_recip, carotene_sqrt};
use crate::resize::{Interp, resize_f32};
use crate::sat::{floor_f64, round_f32, round_f64};
use crate::stats::reflect101;

const SIFT_DESCR_WIDTH: i32 = 4;
const SIFT_DESCR_HIST_BINS: i32 = 8;
const SIFT_INIT_SIGMA: f32 = 0.5;
const SIFT_IMG_BORDER: i32 = 5;
const SIFT_MAX_INTERP_STEPS: i32 = 5;
const SIFT_ORI_HIST_BINS: usize = 36;
const SIFT_ORI_SIG_FCTR: f32 = 1.5;
const SIFT_ORI_RADIUS: f32 = 4.5;
const SIFT_ORI_PEAK_RATIO: f32 = 0.8;
const SIFT_DESCR_SCL_FCTR: f32 = 3.0;
const SIFT_DESCR_MAG_THR: f32 = 0.2;
const SIFT_INT_DESCR_FCTR: f32 = 512.0;

/// A `cv::KeyPoint` as SIFT fills it (`class_id` is always -1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KeyPoint {
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub angle: f32,
    pub response: f32,
    pub octave: i32,
}

/// SIFT parameters (`cv::SIFT::create` arguments).
#[derive(Clone, Copy, Debug)]
pub struct SiftParams {
    pub nfeatures: i32,
    pub n_octave_layers: i32,
    pub contrast_threshold: f64,
    pub edge_threshold: f64,
    pub sigma: f64,
}

impl Default for SiftParams {
    fn default() -> Self {
        SiftParams {
            nfeatures: 0,
            n_octave_layers: 3,
            contrast_threshold: 0.04,
            edge_threshold: 10.0,
            sigma: 1.6,
        }
    }
}

// ---------------------------------------------------------------------------------------
// HAL functions (KleidiCV exp, carotene atan2 / magnitude)
// ---------------------------------------------------------------------------------------

/// `cv::hal::exp32f` = KleidiCV `exp_f32`: 4-lane NEON polynomial, `expf` for the tail.
pub fn hal_exp32f(v: &mut [f32]) {
    const K_SHIFT: f32 = f32::from_bits(0x4b40_0000); // 0x1.8p23
    const K_INV_LN2: f32 = f32::from_bits(0x3fb8_aa3b); // 0x1.715476p+0
    const K_LN2_HI: f32 = f32::from_bits(0x3f31_7200); // 0x1.62e4p-1
    const K_LN2_LO: f32 = f32::from_bits(0x35bf_be8e); // 0x1.7f7d1cp-20
    const K_POLY: [f32; 5] = [
        f32::from_bits(0x3ab5_3000), // 0x1.6a6000p-10
        f32::from_bits(0x3c09_38c7), // 0x1.12718ep-7
        f32::from_bits(0x3d2a_ad78), // 0x1.555af0p-5
        f32::from_bits(0x3e2a_aa18), // 0x1.555430p-3
        f32::from_bits(0x3eff_fffa), // 0x1.fffff4p-2
    ];
    let n = v.len();
    let nv = n - n % 4;
    for chunk in v[..nv].chunks_exact_mut(4) {
        let mut nn = [0f32; 4];
        let mut poly = [0f32; 4];
        let mut e = [0u32; 4];
        let mut special = false;
        for l in 0..4 {
            let src = chunk[l];
            let z = src.mul_add(K_INV_LN2, K_SHIFT);
            let nl = z - K_SHIFT;
            let mut r = nl.mul_add(-K_LN2_HI, src);
            r = nl.mul_add(-K_LN2_LO, r);
            e[l] = z.to_bits() << 23;
            special |= nl.abs() > 126.0;
            let mut p = K_POLY[0].mul_add(r, K_POLY[1]);
            p = p.mul_add(r, K_POLY[2]);
            p = p.mul_add(r, K_POLY[3]);
            p = p.mul_add(r, K_POLY[4]);
            p = p.mul_add(r, 1.0);
            p = p.mul_add(r, 1.0);
            nn[l] = nl;
            poly[l] = p;
        }
        for l in 0..4 {
            chunk[l] = if special {
                let b: u32 = if nn[l] <= 0.0 { 0x8300_0000 } else { 0 };
                let s1 = f32::from_bits(0x7f00_0000u32.wrapping_add(b));
                let s2 = f32::from_bits(e[l].wrapping_sub(b));
                if nn[l].abs() > 192.0 {
                    s1 * s1
                } else {
                    (poly[l] * s1) * s2
                }
            } else {
                f32::from_bits(e[l].wrapping_add(0x3f80_0000)) * poly[l]
            };
        }
    }
    for x in &mut v[nv..] {
        *x = x.exp();
    }
}

/// carotene `FASTATAN2CONST(scale)` polynomial constants.
struct AtanConst {
    p1: f32,
    p3: f32,
    p5: f32,
    p7: f32,
    a90: f32,
    a180: f32,
    a360: f32,
}

impl AtanConst {
    fn new(scale: f32) -> Self {
        let k = 180.0 / std::f64::consts::PI;
        let sc = scale as f64;
        AtanConst {
            p1: (0.9997878412794807 * k * sc) as f32,
            p3: (-0.3258083974640975 * k * sc) as f32,
            p5: (0.1555786518463281 * k * sc) as f32,
            p7: (-0.04432655554792128 * k * sc) as f32,
            a90: 90.0 * scale,
            a180: 180.0 * scale,
            a360: 360.0 * scale,
        }
    }
}

/// `cv::hal::fastAtan2(y, x, dst, len, true)` = carotene `phase` (degrees): 4-lane NEON
/// for the first `len - len % 4` elements, scalar for the rest.
pub fn hal_fast_atan2_deg(y: &[f32], x: &[f32], dst: &mut [f32]) {
    let k = AtanConst::new(1.0);
    let eps = f64::EPSILON as f32;
    let n = x.len();
    let nv = n - n % 4;
    for j in 0..n {
        let (xv, yv) = (x[j], y[j]);
        let ax = xv.abs();
        let ay = yv.abs();
        let mut a;
        if j < nv {
            let tmin = ax.min(ay);
            let tmax = ax.max(ay);
            let c = tmin * carotene_recip(tmax + eps);
            let c2 = c * c;
            a = c2 * k.p7;
            a = (a + k.p5) * c2;
            a = (a + k.p3) * c2;
            a = (a + k.p1) * c;
            if !(ax >= ay) {
                a = k.a90 - a;
            }
        } else if ax >= ay {
            let c = ay / (ax + eps);
            let c2 = c * c;
            a = k.p7.mul_add(c2, k.p5).mul_add(c2, k.p3).mul_add(c2, k.p1) * c;
        } else {
            let c = ax / (ay + eps);
            let c2 = c * c;
            let poly = k.p7.mul_add(c2, k.p5).mul_add(c2, k.p3).mul_add(c2, k.p1);
            a = (-poly).mul_add(c, k.a90);
        }
        if xv < 0.0 {
            a = k.a180 - a;
        }
        if yv < 0.0 {
            a = k.a360 - a;
        }
        dst[j] = a;
    }
}

/// `cv::hal::magnitude32f(x, y, dst, len)` = carotene `magnitude`: NEON (estimate-based
/// square root) for all but a trailing odd element, which uses `sqrtf`.
pub fn hal_magnitude(x: &[f32], y: &[f32], dst: &mut [f32]) {
    let n = x.len();
    let nv = n - (n & 1);
    for j in 0..n {
        dst[j] = if j < nv {
            carotene_sqrt(x[j] * x[j] + y[j] * y[j])
        } else {
            x[j].mul_add(x[j], y[j] * y[j]).sqrt()
        };
    }
}

// ---------------------------------------------------------------------------------------
// Gaussian blur (float)
// ---------------------------------------------------------------------------------------

static EXP_TAB: [u64; 64] = [
    0x3ff0000000000000,
    0x3ff02c9a3e778061,
    0x3ff059b0d3158574,
    0x3ff0874518759bc8,
    0x3ff0b5586cf9890f,
    0x3ff0e3ec32d3d1a2,
    0x3ff11301d0125b51,
    0x3ff1429aaea92de0,
    0x3ff172b83c7d517b,
    0x3ff1a35beb6fcb75,
    0x3ff1d4873168b9aa,
    0x3ff2063b88628cd6,
    0x3ff2387a6e756238,
    0x3ff26b4565e27cdd,
    0x3ff29e9df51fdee1,
    0x3ff2d285a6e4030b,
    0x3ff306fe0a31b715,
    0x3ff33c08b26416ff,
    0x3ff371a7373aa9cb,
    0x3ff3a7db34e59ff7,
    0x3ff3dea64c123422,
    0x3ff4160a21f72e2a,
    0x3ff44e086061892d,
    0x3ff486a2b5c13cd0,
    0x3ff4bfdad5362a27,
    0x3ff4f9b2769d2ca7,
    0x3ff5342b569d4f82,
    0x3ff56f4736b527da,
    0x3ff5ab07dd485429,
    0x3ff5e76f15ad2148,
    0x3ff6247eb03a5585,
    0x3ff6623882552225,
    0x3ff6a09e667f3bcd,
    0x3ff6dfb23c651a2f,
    0x3ff71f75e8ec5f74,
    0x3ff75feb564267c9,
    0x3ff7a11473eb0187,
    0x3ff7e2f336cf4e62,
    0x3ff82589994cce13,
    0x3ff868d99b4492ed,
    0x3ff8ace5422aa0db,
    0x3ff8f1ae99157736,
    0x3ff93737b0cdc5e5,
    0x3ff97d829fde4e50,
    0x3ff9c49182a3f090,
    0x3ffa0c667b5de565,
    0x3ffa5503b23e255d,
    0x3ffa9e6b5579fdbf,
    0x3ffae89f995ad3ad,
    0x3ffb33a2b84f15fb,
    0x3ffb7f76f2fb5e47,
    0x3ffbcc1e904bc1d2,
    0x3ffc199bdd85529c,
    0x3ffc67f12e57d14b,
    0x3ffcb720dcef9069,
    0x3ffd072d4a07897c,
    0x3ffd5818dcfba487,
    0x3ffda9e603db3285,
    0x3ffdfc97337b9b5f,
    0x3ffe502ee78b3ff6,
    0x3ffea4afa2a490da,
    0x3ffefa1bee615a27,
    0x3fff50765b6e4540,
    0x3fffa7c1819e90d8,
];

/// OpenCV softfloat `exp(softdouble)` (table + polynomial, IEEE double operations).
fn softdouble_exp(x: f64) -> f64 {
    if x.is_nan() {
        return f64::NAN;
    }
    if x.is_infinite() {
        return if x > 0.0 { x } else { 0.0 };
    }
    let a0 = f64::from_bits(0x3f83ce0f3e46f431);
    let pa5 = 1.0 / a0;
    let pa4 = f64::from_bits(0x3fe62e42fefa39f1) / a0;
    let pa3 = f64::from_bits(0x3fcebfbdff82a45a) / a0;
    let pa2 = f64::from_bits(0x3fac6b08d81fec75) / a0;
    let pa1 = f64::from_bits(0x3f83b2a72b4f3cd3) / a0;
    let pa0 = f64::from_bits(0x3f55e7aa1566c2a4) / a0;
    let prescale = f64::from_bits(0x3ff71547652b82fe) * 64.0;
    let postscale = 1.0 / 64.0;
    let max_val = (3000 * 64) as f64;
    let ex = ((x.to_bits() >> 52) & 0x7ff) as i32;
    let mut x0 = if ex > 1023 + 10 {
        if x < 0.0 { -max_val } else { max_val }
    } else {
        x * prescale
    };
    let val0 = round_f64(x0);
    let t = ((val0 >> 6) + 1023).clamp(0, 2047);
    let buf = f64::from_bits((t as u64) << 52);
    x0 = (x0 - x0.round_ties_even()) * postscale;
    let poly = ((((pa0 * x0 + pa1) * x0 + pa2) * x0 + pa3) * x0 + pa4) * x0 + pa5;
    buf * a0 * f64::from_bits(EXP_TAB[(val0 & 63) as usize]) * poly
}

/// `getGaussianKernel(n, sigma, CV_32F)` (bit-exact softdouble computation).
pub fn gaussian_kernel(n: usize, sigma: f64) -> Vec<f32> {
    assert!(sigma > 0.0 && n % 2 == 1);
    let scale2x = -0.125 / (sigma * sigma);
    let n2 = (n - 1) / 2;
    let mut values = vec![0f64; n2];
    let mut sum = 0f64;
    let mut x = 1 - n as i64;
    for v in values.iter_mut() {
        let t = softdouble_exp(((x * x) as f64) * scale2x);
        *v = t;
        sum += t;
        x += 2;
    }
    sum *= 2.0;
    sum += 1.0;
    let mul1 = 1.0 / sum;
    let mut res = vec![0f32; n];
    for i in 0..n2 {
        let t = values[i] * mul1;
        res[i] = t as f32;
        res[n - 1 - i] = t as f32;
    }
    res[n2] = mul1 as f32;
    res
}

/// `GaussianBlur(src, dst, Size(), sigma, sigma, BORDER_REFLECT_101)` for a 1-channel
/// float image.
pub fn gaussian_blur_f32(src: &MatF32, sigma: f64) -> MatF32 {
    let n = (round_f64(sigma.mul_add(4.0 * 2.0, 1.0)) | 1) as usize;
    let k = gaussian_kernel(n, sigma);
    let (h, w) = (src.rows(), src.cols());
    let r = n / 2;
    // row filter: s = x[0]*k[0]; s = fma(x[i], k[i], s)
    let mut rows = vec![0f32; w * h];
    crate::par::rows(&mut rows, w, |y0, block| {
        let mut ext = vec![0f32; w + 2 * r];
        for (dy, d) in block.chunks_mut(w).enumerate() {
            let s = src.row(y0 + dy);
            for (i, e) in ext.iter_mut().enumerate() {
                *e = s[reflect101(i as isize - r as isize, w)];
            }
            // tap by tap over the whole row: per pixel the same operations in the same
            // order as one chain per pixel, but the inner loop vectorises
            for x in 0..w {
                d[x] = ext[x] * k[0];
            }
            for (i, &kv) in k.iter().enumerate().skip(1) {
                let e = &ext[i..i + w];
                for x in 0..w {
                    d[x] = e[x].mul_add(kv, d[x]);
                }
            }
        }
    });
    // symmetric column filter: s = fma(S0, k0, 0); s = fma(S[k] + S[-k], ky[k], s)
    let ky = &k[r..];
    let mut dst = MatF32::new(h, w, 1);
    let rows = &rows;
    crate::par::rows(dst.data_mut(), w, |y0, block| {
        for (dy, d) in block.chunks_mut(w).enumerate() {
            let y = y0 + dy;
            let idx = |i: usize| reflect101(y as isize + i as isize - r as isize, h);
            let s0 = &rows[idx(r) * w..idx(r) * w + w];
            for x in 0..w {
                d[x] = s0[x].mul_add(ky[0], 0.0);
            }
            for kk in 1..=r {
                let (ip, im) = (idx(r + kk), idx(r - kk));
                let sp = &rows[ip * w..ip * w + w];
                let sm = &rows[im * w..im * w + w];
                let kv = ky[kk];
                for x in 0..w {
                    d[x] = (sp[x] + sm[x]).mul_add(kv, d[x]);
                }
            }
        }
    });
    dst
}

// ---------------------------------------------------------------------------------------
// Pyramids
// ---------------------------------------------------------------------------------------

/// The 2x upscale of `createInitialImage` with `enable_precise_upscale = false` (the default
/// of `SIFT::create`, which gocv uses): `resize(gray_f32, 2x, INTER_LINEAR)` (KleidiCV
/// `resize_linear_f32` on arm64).
#[doc(hidden)]
pub fn upscale2x(img: &MatU8) -> MatF32 {
    let f: MatF32 = img.convert();
    resize_f32(&f, 2 * img.cols(), 2 * img.rows(), Interp::Linear)
}

/// `createInitialImage(img, doubleImageSize = true, sigma, enable_precise_upscale = false)`.
#[doc(hidden)]
pub fn create_initial_image(img: &MatU8, sigma: f32) -> MatF32 {
    let dbl = upscale2x(img);
    let i = SIFT_INIT_SIGMA;
    let sig_diff = sigma.mul_add(sigma, -(i * i * 4.0)).max(0.01).sqrt();
    gaussian_blur_f32(&dbl, sig_diff as f64)
}

#[doc(hidden)]
pub fn build_gaussian_pyramid(
    base: MatF32,
    n_octaves: usize,
    layers: usize,
    sigma: f64,
) -> Vec<MatF32> {
    let mut sig = vec![0f64; layers + 3];
    sig[0] = sigma;
    let k = 2f64.powf(1.0 / layers as f64);
    for (i, s) in sig.iter_mut().enumerate().skip(1) {
        let sig_prev = k.powf((i - 1) as f64) * sigma;
        let sig_total = sig_prev * k;
        *s = sig_total.mul_add(sig_total, -(sig_prev * sig_prev)).sqrt();
    }
    let mut pyr: Vec<MatF32> = Vec::with_capacity(n_octaves * (layers + 3));
    for o in 0..n_octaves {
        for i in 0..layers + 3 {
            let m = if o == 0 && i == 0 {
                base.clone()
            } else if i == 0 {
                let src = &pyr[(o - 1) * (layers + 3) + layers];
                resize_f32(src, src.cols() / 2, src.rows() / 2, Interp::Nearest)
            } else {
                gaussian_blur_f32(&pyr[o * (layers + 3) + i - 1], sig[i])
            };
            pyr.push(m);
        }
    }
    pyr
}

fn build_dog_pyramid(gpyr: &[MatF32], layers: usize) -> Vec<MatF32> {
    let n_octaves = gpyr.len() / (layers + 3);
    let mut dog = Vec::with_capacity(n_octaves * (layers + 2));
    for o in 0..n_octaves {
        for i in 0..layers + 2 {
            let a = &gpyr[o * (layers + 3) + i];
            let b = &gpyr[o * (layers + 3) + i + 1];
            let mut d = MatF32::new(a.rows(), a.cols(), 1);
            for ((dv, &bv), &av) in d.data_mut().iter_mut().zip(b.data()).zip(a.data()) {
                *dv = bv - av;
            }
            dog.push(d);
        }
    }
    dog
}

// ---------------------------------------------------------------------------------------
// Detection
// ---------------------------------------------------------------------------------------

#[inline]
fn at(m: &MatF32, r: i32, c: i32) -> f32 {
    m.data()[r as usize * m.cols() + c as usize]
}

/// `P*Q - R*S` contracted by clang: `fma(P, Q, -(R*S))`.
#[inline]
fn dms(p: f32, q: f32, r: f32, s: f32) -> f32 {
    p.mul_add(q, -(r * s))
}

/// `A*P - B*Q + C*R` contracted by clang: `fma(C, R, fma(A, P, -(B*Q)))`.
#[inline]
fn det_terms(a: f32, p: f32, b: f32, q: f32, c: f32, r: f32) -> f32 {
    c.mul_add(r, a.mul_add(p, -(b * q)))
}

/// `Matx33f::solve(Vec3f, DECOMP_LU)` = `Matx_FastSolveOp<float, 3, 3, 1>` (Cramer's rule).
fn solve3(a: [[f32; 3]; 3], b: [f32; 3]) -> [f32; 3] {
    let det = det_terms(
        a[0][0],
        dms(a[1][1], a[2][2], a[2][1], a[1][2]),
        a[0][1],
        dms(a[1][0], a[2][2], a[2][0], a[1][2]),
        a[0][2],
        dms(a[1][0], a[2][1], a[2][0], a[1][1]),
    );
    if det == 0.0 {
        return [0.0; 3];
    }
    let d = 1.0 / det;
    let x0 = d * det_terms(
        b[0],
        dms(a[1][1], a[2][2], a[1][2], a[2][1]),
        a[0][1],
        dms(b[1], a[2][2], a[1][2], b[2]),
        a[0][2],
        dms(b[1], a[2][1], a[1][1], b[2]),
    );
    let x1 = d * det_terms(
        a[0][0],
        dms(b[1], a[2][2], a[1][2], b[2]),
        b[0],
        dms(a[1][0], a[2][2], a[1][2], a[2][0]),
        a[0][2],
        dms(a[1][0], b[2], b[1], a[2][0]),
    );
    let x2 = d * det_terms(
        a[0][0],
        dms(a[1][1], b[2], b[1], a[2][1]),
        a[0][1],
        dms(a[1][0], b[2], b[1], a[2][0]),
        b[0],
        dms(a[1][0], a[2][1], a[1][1], a[2][0]),
    );
    [x0, x1, x2]
}

/// `adjustLocalExtrema`.
#[allow(clippy::too_many_arguments)]
fn adjust_local_extrema(
    dog: &[MatF32],
    octv: i32,
    layer: &mut i32,
    r: &mut i32,
    c: &mut i32,
    layers: i32,
    contrast_threshold: f32,
    edge_threshold: f32,
    sigma: f32,
) -> Option<KeyPoint> {
    let img_scale = 1.0f32 / 255.0;
    let deriv_scale = img_scale * 0.5;
    let second_deriv_scale = img_scale;
    let cross_deriv_scale = img_scale * 0.25;
    let (mut xi, mut xr, mut xc) = (0f32, 0f32, 0f32);
    let mut i = 0;
    while i < SIFT_MAX_INTERP_STEPS {
        let idx = (octv * (layers + 2) + *layer) as usize;
        let (img, prev, next) = (&dog[idx], &dog[idx - 1], &dog[idx + 1]);
        let (rr, cc) = (*r, *c);
        let d_d = [
            (at(img, rr, cc + 1) - at(img, rr, cc - 1)) * deriv_scale,
            (at(img, rr + 1, cc) - at(img, rr - 1, cc)) * deriv_scale,
            (at(next, rr, cc) - at(prev, rr, cc)) * deriv_scale,
        ];
        let v2 = at(img, rr, cc) * 2.0;
        let dxx = (at(img, rr, cc + 1) + at(img, rr, cc - 1) - v2) * second_deriv_scale;
        let dyy = (at(img, rr + 1, cc) + at(img, rr - 1, cc) - v2) * second_deriv_scale;
        let dss = (at(next, rr, cc) + at(prev, rr, cc) - v2) * second_deriv_scale;
        let dxy = (at(img, rr + 1, cc + 1) - at(img, rr + 1, cc - 1) - at(img, rr - 1, cc + 1)
            + at(img, rr - 1, cc - 1))
            * cross_deriv_scale;
        let dxs = (at(next, rr, cc + 1) - at(next, rr, cc - 1) - at(prev, rr, cc + 1)
            + at(prev, rr, cc - 1))
            * cross_deriv_scale;
        let dys = (at(next, rr + 1, cc) - at(next, rr - 1, cc) - at(prev, rr + 1, cc)
            + at(prev, rr - 1, cc))
            * cross_deriv_scale;
        let h = [[dxx, dxy, dxs], [dxy, dyy, dys], [dxs, dys, dss]];
        let x = solve3(h, d_d);
        xi = -x[2];
        xr = -x[1];
        xc = -x[0];
        if xi.abs() < 0.5 && xr.abs() < 0.5 && xc.abs() < 0.5 {
            break;
        }
        let lim = (i32::MAX / 3) as f32;
        if xi.abs() > lim || xr.abs() > lim || xc.abs() > lim {
            return None;
        }
        *c += round_f32(xc);
        *r += round_f32(xr);
        *layer += round_f32(xi);
        if *layer < 1
            || *layer > layers
            || *c < SIFT_IMG_BORDER
            || *c >= img.cols() as i32 - SIFT_IMG_BORDER
            || *r < SIFT_IMG_BORDER
            || *r >= img.rows() as i32 - SIFT_IMG_BORDER
        {
            return None;
        }
        i += 1;
    }
    if i >= SIFT_MAX_INTERP_STEPS {
        return None;
    }
    let idx = (octv * (layers + 2) + *layer) as usize;
    let (img, prev, next) = (&dog[idx], &dog[idx - 1], &dog[idx + 1]);
    let (rr, cc) = (*r, *c);
    let d_d = [
        (at(img, rr, cc + 1) - at(img, rr, cc - 1)) * deriv_scale,
        (at(img, rr + 1, cc) - at(img, rr - 1, cc)) * deriv_scale,
        (at(next, rr, cc) - at(prev, rr, cc)) * deriv_scale,
    ];
    let mut t = d_d[0].mul_add(xc, 0.0);
    t = d_d[1].mul_add(xr, t);
    t = d_d[2].mul_add(xi, t);
    let contr = at(img, rr, cc).mul_add(img_scale, t * 0.5);
    if contr.abs() * (layers as f32) < contrast_threshold {
        return None;
    }
    let v2 = at(img, rr, cc) * 2.0;
    let dxx = (at(img, rr, cc + 1) + at(img, rr, cc - 1) - v2) * second_deriv_scale;
    let dyy = (at(img, rr + 1, cc) + at(img, rr - 1, cc) - v2) * second_deriv_scale;
    let dxy = (at(img, rr + 1, cc + 1) - at(img, rr + 1, cc - 1) - at(img, rr - 1, cc + 1)
        + at(img, rr - 1, cc - 1))
        * cross_deriv_scale;
    let tr = dxx + dyy;
    let det = dxx.mul_add(dyy, -(dxy * dxy));
    let e = edge_threshold;
    if det <= 0.0 || tr * tr * e >= (e + 1.0) * (e + 1.0) * det {
        return None;
    }
    let s = (1 << octv) as f32;
    Some(KeyPoint {
        x: (cc as f32 + xc) * s,
        y: (rr as f32 + xr) * s,
        octave: octv + (*layer << 8) + (round_f64((xi as f64 + 0.5) * 255.0) << 16),
        size: sigma * ((*layer as f32 + xi) / layers as f32).exp2() * s * 2.0,
        response: contr.abs(),
        angle: 0.0,
    })
}

/// `calcOrientationHist`; returns the smoothed histogram's maximum.
fn calc_orientation_hist(
    img: &MatF32,
    pt: (i32, i32),
    radius: i32,
    sigma: f32,
    hist: &mut [f32; 36],
) -> f32 {
    let n = SIFT_ORI_HIST_BINS;
    let len = ((radius * 2 + 1) * (radius * 2 + 1)) as usize;
    let expf_scale = -1.0f32 / (2.0 * sigma * sigma);
    let (mut xs, mut ys, mut ws) = (
        Vec::with_capacity(len),
        Vec::with_capacity(len),
        Vec::with_capacity(len),
    );
    let (rows, cols) = (img.rows() as i32, img.cols() as i32);
    for i in -radius..=radius {
        let y = pt.1 + i;
        if y <= 0 || y >= rows - 1 {
            continue;
        }
        for j in -radius..=radius {
            let x = pt.0 + j;
            if x <= 0 || x >= cols - 1 {
                continue;
            }
            xs.push(at(img, y, x + 1) - at(img, y, x - 1));
            ys.push(at(img, y - 1, x) - at(img, y + 1, x));
            ws.push((i * i + j * j) as f32 * expf_scale);
        }
    }
    let len = xs.len();
    hal_exp32f(&mut ws);
    let mut ori = vec![0f32; len];
    hal_fast_atan2_deg(&ys, &xs, &mut ori);
    let mut mag = vec![0f32; len];
    hal_magnitude(&xs, &ys, &mut mag);
    let mut temp = [0f32; 40]; // temphist[-2..n+2] at offset 2
    let nv = len - len % 4;
    let nd360 = n as f32 / 360.0;
    for k in 0..len {
        let mut bin = round_f32(nd360 * ori[k]);
        if bin >= n as i32 {
            bin -= n as i32;
        }
        if bin < 0 {
            bin += n as i32;
        }
        let b = bin as usize + 2;
        if k < nv {
            temp[b] += ws[k] * mag[k];
        } else {
            temp[b] = ws[k].mul_add(mag[k], temp[b]);
        }
    }
    temp[1] = temp[n + 1];
    temp[0] = temp[n];
    temp[n + 2] = temp[2];
    temp[n + 3] = temp[3];
    for i in 0..n {
        let t = |k: isize| temp[(i as isize + 2 + k) as usize];
        hist[i] = (t(-2) + t(2)).mul_add(
            1.0 / 16.0,
            (t(-1) + t(1)).mul_add(4.0 / 16.0, t(0) * (6.0 / 16.0)),
        );
    }
    hist.iter().skip(1).fold(hist[0], |m, &v| m.max(v))
}

/// `findScaleSpaceExtrema` (any order; the caller sorts).
fn find_scale_space_extrema(gpyr: &[MatF32], dog: &[MatF32], p: &SiftParams) -> Vec<KeyPoint> {
    let layers = p.n_octave_layers;
    let n_octaves = gpyr.len() as i32 / (layers + 3);
    let threshold = floor_f64(0.5 * p.contrast_threshold / layers as f64 * 255.0) as f32;
    let n = SIFT_ORI_HIST_BINS;
    // Bands of rows of every DoG layer, scanned in parallel; their key points are joined
    // in band order, i.e. in the order of one loop over octaves, layers and rows.
    let mut bands: Vec<(i32, i32, i32, i32)> = Vec::new();
    for o in 0..n_octaves {
        for i in 1..=layers {
            let rows = dog[(o * (layers + 2) + i) as usize].rows() as i32;
            let mut r = SIFT_IMG_BORDER;
            while r < rows - SIFT_IMG_BORDER {
                let r_end = (r + EXTREMA_BAND_ROWS).min(rows - SIFT_IMG_BORDER);
                bands.push((o, i, r, r_end));
                r = r_end;
            }
        }
    }
    let scan = |&(o, i, r0, r1): &(i32, i32, i32, i32)| -> Vec<KeyPoint> {
        let mut kpts = Vec::new();
        let mut hist = [0f32; 36];
        {
            let idx = (o * (layers + 2) + i) as usize;
            let (img, prev, next) = (&dog[idx], &dog[idx - 1], &dog[idx + 1]);
            let cols = img.cols() as i32;
            for r in r0..r1 {
                for c in SIFT_IMG_BORDER..cols - SIFT_IMG_BORDER {
                    let val = at(img, r, c);
                    if val.abs() <= threshold {
                        continue;
                    }
                    let nb = |m: &MatF32| {
                        [
                            at(m, r - 1, c - 1),
                            at(m, r - 1, c),
                            at(m, r - 1, c + 1),
                            at(m, r, c - 1),
                            at(m, r, c + 1),
                            at(m, r + 1, c - 1),
                            at(m, r + 1, c),
                            at(m, r + 1, c + 1),
                        ]
                    };
                    let calculate = if val > 0.0 {
                        let mx = |a: [f32; 8]| a.iter().fold(f32::MIN, |m, &v| m.max(v));
                        val >= mx(nb(img))
                            && val >= mx(nb(prev))
                            && val >= mx(nb(next))
                            && val >= at(prev, r, c).max(at(next, r, c))
                    } else {
                        let mn = |a: [f32; 8]| a.iter().fold(f32::MAX, |m, &v| m.min(v));
                        val <= mn(nb(img))
                            && val <= mn(nb(prev))
                            && val <= mn(nb(next))
                            && val <= at(prev, r, c).min(at(next, r, c))
                    };
                    if !calculate {
                        continue;
                    }
                    let (mut r1, mut c1, mut layer) = (r, c, i);
                    let Some(mut kpt) = adjust_local_extrema(
                        dog,
                        o,
                        &mut layer,
                        &mut r1,
                        &mut c1,
                        layers,
                        p.contrast_threshold as f32,
                        p.edge_threshold as f32,
                        p.sigma as f32,
                    ) else {
                        continue;
                    };
                    let scl_octv = kpt.size * 0.5 / (1 << o) as f32;
                    let omax = calc_orientation_hist(
                        &gpyr[(o * (layers + 3) + layer) as usize],
                        (c1, r1),
                        round_f32(SIFT_ORI_RADIUS * scl_octv),
                        SIFT_ORI_SIG_FCTR * scl_octv,
                        &mut hist,
                    );
                    let mag_thr = omax * SIFT_ORI_PEAK_RATIO;
                    for j in 0..n {
                        let l = if j > 0 { j - 1 } else { n - 1 };
                        let r2 = if j < n - 1 { j + 1 } else { 0 };
                        if hist[j] > hist[l] && hist[j] > hist[r2] && hist[j] >= mag_thr {
                            let den = (-2.0f32).mul_add(hist[j], hist[l]) + hist[r2];
                            let mut bin = j as f32 + 0.5 * (hist[l] - hist[r2]) / den;
                            bin = if bin < 0.0 {
                                n as f32 + bin
                            } else if bin >= n as f32 {
                                bin - n as f32
                            } else {
                                bin
                            };
                            kpt.angle = (-(360.0f32 / n as f32)).mul_add(bin, 360.0);
                            if (kpt.angle - 360.0).abs() < f32::EPSILON {
                                kpt.angle = 0.0;
                            }
                            kpts.push(kpt);
                        }
                    }
                }
            }
        }
        kpts
    };
    let next = std::sync::atomic::AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(bands.len());
    let mut found: Vec<(usize, Vec<KeyPoint>)> = std::thread::scope(|sc| {
        let hs: Vec<_> = (0..threads)
            .map(|_| {
                let (next, bands, scan) = (&next, &bands, &scan);
                sc.spawn(move || {
                    let mut got = Vec::new();
                    loop {
                        let b = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        if b >= bands.len() {
                            return got;
                        }
                        got.push((b, scan(&bands[b])));
                    }
                })
            })
            .collect();
        hs.into_iter().flat_map(|h| h.join().expect("sift extrema")).collect()
    });
    found.sort_by_key(|(b, _)| *b);
    found.into_iter().flat_map(|(_, k)| k).collect()
}

/// Rows per band of the parallel extrema search.
const EXTREMA_BAND_ROWS: i32 = 32;

/// `KeyPoint12_LessThan`.
fn kp_less(a: &KeyPoint, b: &KeyPoint) -> std::cmp::Ordering {
    use std::cmp::Ordering::*;
    let f = |x: f32, y: f32| x.partial_cmp(&y).unwrap();
    if a.x != b.x {
        return f(a.x, b.x);
    }
    if a.y != b.y {
        return f(a.y, b.y);
    }
    if a.size != b.size {
        return f(b.size, a.size);
    }
    if a.angle != b.angle {
        return f(a.angle, b.angle);
    }
    if a.response != b.response {
        return f(b.response, a.response);
    }
    if a.octave != b.octave {
        return b.octave.cmp(&a.octave);
    }
    Equal
}

// ---------------------------------------------------------------------------------------
// Descriptors
// ---------------------------------------------------------------------------------------

/// `calcSIFTDescriptor` (d = 4, n = 8, float output).
fn calc_sift_descriptor(img: &MatF32, ptf: (f32, f32), ori: f32, scl: f32, dst: &mut [f32]) {
    let d = SIFT_DESCR_WIDTH;
    let n = SIFT_DESCR_HIST_BINS;
    let pt = (round_f32(ptf.0), round_f32(ptf.1));
    let a = ori * (std::f64::consts::PI / 180.0) as f32;
    let mut cos_t = a.cos();
    let mut sin_t = a.sin();
    let bins_per_rad = n as f32 / 360.0;
    let exp_scale = -1.0f32 / (d as f32 * d as f32 * 0.5);
    let hist_width = SIFT_DESCR_SCL_FCTR * scl;
    let mut radius = round_f32(hist_width * std::f32::consts::SQRT_2 * (d + 1) as f32 * 0.5);
    let (rows, cols) = (img.rows() as i32, img.cols() as i32);
    let diag = (cols as f64)
        .mul_add(cols as f64, rows as f64 * rows as f64)
        .sqrt() as i32;
    radius = radius.min(diag);
    cos_t /= hist_width;
    sin_t /= hist_width;
    let len_hist = ((d + 2) * (d + 2) * (n + 2)) as usize;
    let mut hist = vec![0f32; len_hist];
    let (mut xs, mut ys, mut rb, mut cb, mut ws) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for i in -radius..=radius {
        for j in -radius..=radius {
            let (jf, if_) = (j as f32, i as f32);
            let c_rot = jf.mul_add(cos_t, -(if_ * sin_t));
            let r_rot = jf.mul_add(sin_t, if_ * cos_t);
            let rbin = r_rot + (d / 2) as f32 - 0.5;
            let cbin = c_rot + (d / 2) as f32 - 0.5;
            let (r, c) = (pt.1 + i, pt.0 + j);
            if rbin > -1.0
                && rbin < d as f32
                && cbin > -1.0
                && cbin < d as f32
                && r > 0
                && r < rows - 1
                && c > 0
                && c < cols - 1
            {
                xs.push(at(img, r, c + 1) - at(img, r, c - 1));
                ys.push(at(img, r - 1, c) - at(img, r + 1, c));
                rb.push(rbin);
                cb.push(cbin);
                ws.push(c_rot.mul_add(c_rot, r_rot * r_rot) * exp_scale);
            }
        }
    }
    let len = xs.len();
    let mut orient = vec![0f32; len];
    hal_fast_atan2_deg(&ys, &xs, &mut orient);
    let mut mag = vec![0f32; len];
    hal_magnitude(&xs, &ys, &mut mag);
    hal_exp32f(&mut ws);
    let (d2, n2) = ((d + 2) as usize, (n + 2) as usize);
    for k in 0..len {
        let (mut rbin, mut cbin) = (rb[k], cb[k]);
        let mut obin = (orient[k] - ori) * bins_per_rad;
        let m = mag[k] * ws[k];
        let r0 = rbin.floor() as i32;
        let c0 = cbin.floor() as i32;
        let mut o0 = obin.floor() as i32;
        rbin -= r0 as f32;
        cbin -= c0 as f32;
        obin -= o0 as f32;
        if o0 < 0 {
            o0 += n;
        }
        if o0 >= n {
            o0 -= n;
        }
        let v_r1 = m * rbin;
        let v_r0 = m - v_r1;
        let v_rc11 = v_r1 * cbin;
        let v_rc10 = v_r1 - v_rc11;
        let v_rc01 = v_r0 * cbin;
        let v_rc00 = v_r0 - v_rc01;
        let v_rco111 = v_rc11 * obin;
        let v_rco110 = v_rc11 - v_rco111;
        let v_rco101 = v_rc10 * obin;
        let v_rco100 = v_rc10 - v_rco101;
        let v_rco011 = v_rc01 * obin;
        let v_rco010 = v_rc01 - v_rco011;
        let v_rco001 = v_rc00 * obin;
        let v_rco000 = v_rc00 - v_rco001;
        let idx = (((r0 + 1) * (d + 2) + c0 + 1) * (n + 2) + o0) as usize;
        hist[idx] += v_rco000;
        hist[idx + 1] += v_rco001;
        hist[idx + n2] += v_rco010;
        hist[idx + n2 + 1] += v_rco011;
        hist[idx + d2 * n2] += v_rco100;
        hist[idx + d2 * n2 + 1] += v_rco101;
        hist[idx + (d2 + 1) * n2] += v_rco110;
        hist[idx + (d2 + 1) * n2 + 1] += v_rco111;
    }
    let len_ddn = (d * d * n) as usize;
    let mut raw = vec![0f32; len_ddn];
    for i in 0..d as usize {
        for j in 0..d as usize {
            let idx = ((i + 1) * d2 + (j + 1)) * n2;
            hist[idx] += hist[idx + n as usize];
            hist[idx + 1] += hist[idx + n as usize + 1];
            for k in 0..n as usize {
                raw[(i * d as usize + j) * n as usize + k] = hist[idx + k];
            }
        }
    }
    // norm: 4 NEON lanes with fused multiply-add, horizontal sum (a0 + a1) + (a2 + a3)
    let mut lanes = [0f32; 4];
    for (k, &v) in raw.iter().enumerate() {
        lanes[k % 4] = v.mul_add(v, lanes[k % 4]);
    }
    let nrm2 = (lanes[0] + lanes[1]) + (lanes[2] + lanes[3]);
    let thr = nrm2.sqrt() * SIFT_DESCR_MAG_THR;
    let mut nrm2 = 0f32;
    for v in raw.iter_mut() {
        let val = if thr < *v { thr } else { *v };
        *v = val;
        nrm2 = val.mul_add(val, nrm2);
    }
    let nrm2 = SIFT_INT_DESCR_FCTR / nrm2.sqrt().max(f32::EPSILON);
    for (o, &v) in dst.iter_mut().zip(&raw) {
        *o = (((v * nrm2).round_ties_even() as i32) as f32)
            .max(0.0)
            .min(255.0);
    }
}

/// `SIFT::detectAndCompute(gray, noArray(), keypoints, descriptors)`: keypoints in OpenCV's
/// order and the descriptors (N x 128, row-major).
pub fn sift_detect_and_compute(img: &MatU8, p: &SiftParams) -> (Vec<KeyPoint>, MatF32) {
    assert_eq!(img.channels(), 1, "SIFT: grey image expected");
    let first_octave = -1i32;
    let layers = p.n_octave_layers as usize;
    let base = create_initial_image(img, p.sigma as f32);
    let n_octaves = (round_f64((base.cols().min(base.rows()) as f64).ln() / 2f64.ln() - 2.0)
        - first_octave) as usize;
    let gpyr = build_gaussian_pyramid(base, n_octaves, layers, p.sigma);
    let dog = build_dog_pyramid(&gpyr, layers);
    let mut kpts = find_scale_space_extrema(&gpyr, &dog, p);
    // removeDuplicatedSorted
    kpts.sort_by(kp_less);
    if kpts.len() >= 2 {
        let mut i = 0;
        for j in 1..kpts.len() {
            let (a, b) = (kpts[i], kpts[j]);
            if a.x != b.x || a.y != b.y || a.size != b.size || a.angle != b.angle {
                i += 1;
                kpts[i] = b;
            }
        }
        kpts.truncate(i + 1);
    }
    // retainBest
    let nf = p.nfeatures;
    if nf > 0 && kpts.len() > nf as usize {
        let n = nf as usize;
        libcxx::nth_element(&mut kpts, n - 1, |a, b| a.response > b.response);
        let amb = kpts[n - 1].response;
        let end = libcxx::partition(&mut kpts, n, |k| k.response >= amb);
        kpts.truncate(end);
    }
    let scale = 1.0f32 / (1 << -first_octave) as f32;
    for k in kpts.iter_mut() {
        k.octave = (k.octave & !255) | ((k.octave + first_octave) & 255);
        k.x *= scale;
        k.y *= scale;
        k.size *= scale;
    }
    let mut desc = MatF32::new(kpts.len(), 128, 1);
    let kp = &kpts;
    let gp = &gpyr;
    crate::par::rows_min(desc.data_mut(), 128, DESC_PER_THREAD * 128, |i0, block| {
    for (di, d) in block.chunks_mut(128).enumerate() {
        let k = &kp[i0 + di];
        let mut octave = k.octave & 255;
        let layer = (k.octave >> 8) & 255;
        octave = if octave < 128 { octave } else { -128 | octave };
        let s = if octave >= 0 {
            1.0 / (1 << octave) as f32
        } else {
            (1 << -octave) as f32
        };
        let size = k.size * s;
        let ptf = (k.x * s, k.y * s);
        let img = &gp[((octave - first_octave) as usize) * (layers + 3) + layer as usize];
        let mut angle = 360.0 - k.angle;
        if (angle - 360.0).abs() < f32::EPSILON {
            angle = 0.0;
        }
        calc_sift_descriptor(img, ptf, angle, size * 0.5, d);
    }
    });
    (kpts, desc)
}

/// Key points per thread of the parallel descriptor computation.
const DESC_PER_THREAD: usize = 64;

/// hb's `SIFTFeatures(gray, nfeatures)`: keypoint positions and descriptors.
pub fn sift_features(gray: &MatU8, nfeatures: i32) -> (Vec<[f64; 2]>, MatF32) {
    let p = SiftParams {
        nfeatures,
        ..Default::default()
    };
    let (k, d) = sift_detect_and_compute(gray, &p);
    (k.iter().map(|k| [k.x as f64, k.y as f64]).collect(), d)
}
