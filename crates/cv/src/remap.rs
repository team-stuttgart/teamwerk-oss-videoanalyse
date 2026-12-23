//! `cv::remap` with INTER_LINEAR, BORDER_CONSTANT and float maps (8-bit images), and the
//! fixed-point bilinear sampler shared with `warpPerspective`.

use crate::mat::{MatF32, MatU8};
use crate::sat;

pub(crate) const INTER_BITS: i32 = 5;
pub(crate) const INTER_TAB_SIZE: i32 = 1 << INTER_BITS;
const REMAP_COEF_BITS: i32 = 15;

/// `BilinearTab_i`: for every fractional offset (fy * 32 + fx) the 4 weights in units of
/// 1/32768 (top-left, top-right, bottom-left, bottom-right).
fn bilinear_tab() -> &'static [[i32; 4]; 1024] {
    use std::sync::OnceLock;
    static TAB: OnceLock<[[i32; 4]; 1024]> = OnceLock::new();
    TAB.get_or_init(|| {
        let scale = 1.0f32 / INTER_TAB_SIZE as f32;
        let one_d: Vec<[f32; 2]> = (0..INTER_TAB_SIZE)
            .map(|i| {
                let x = i as f32 * scale;
                [1.0 - x, x]
            })
            .collect();
        let mut tab = [[0i32; 4]; 1024];
        for i in 0..INTER_TAB_SIZE as usize {
            for j in 0..INTER_TAB_SIZE as usize {
                let e = &mut tab[i * INTER_TAB_SIZE as usize + j];
                for k1 in 0..2 {
                    let vy = one_d[i][k1];
                    for k2 in 0..2 {
                        let v = vy * one_d[j][k2];
                        e[k1 * 2 + k2] =
                            sat::i16_from_f32(v * (1 << REMAP_COEF_BITS) as f32) as i32;
                    }
                }
                // (the products are exact here, so the weights always sum to 32768 and
                // OpenCV's correction step never applies)
            }
        }
        tab
    })
}

/// Samples `src` at integer position (sx, sy) with fractional index `a` (fy * 32 + fx) like
/// OpenCV's `remapBilinear` with BORDER_CONSTANT: corners outside the image take `cval`.
#[inline]
pub(crate) fn sample_fixed(src: &MatU8, sx: i32, sy: i32, a: usize, cval: &[u8], out: &mut [u8]) {
    let w = &bilinear_tab()[a];
    let (cols, rows, cn) = (src.cols() as i32, src.rows() as i32, src.channels());
    let inside = |x: i32, y: i32| x >= 0 && x < cols && y >= 0 && y < rows;
    let data = src.data();
    for c in 0..cn {
        let px = |x: i32, y: i32| -> i32 {
            if inside(x, y) {
                data[((y * cols + x) as usize) * cn + c] as i32
            } else {
                cval[c] as i32
            }
        };
        let v = px(sx, sy) * w[0]
            + px(sx + 1, sy) * w[1]
            + px(sx, sy + 1) * w[2]
            + px(sx + 1, sy + 1) * w[3];
        out[c] = sat::u8_from_i32((v + (1 << (REMAP_COEF_BITS - 1))) >> REMAP_COEF_BITS);
    }
}

/// `cv::remap(src, dst, mapx, mapy, INTER_LINEAR, BORDER_CONSTANT, border)` with
/// CV_32FC1 maps. `border` per channel (BGR; gocv passes `color.RGBA` as B, G, R, A).
///
/// 1- and 2-channel images with a destination at least 4 pixels wide go through
/// KleidiCV's float bilinear interpolation (rounded to nearest, ties away from zero);
/// everything else through OpenCV's fixed point path (coordinates quantised to 1/32 pixel,
/// 15-bit weights).
pub fn remap_linear(src: &MatU8, mapx: &MatF32, mapy: &MatF32, border: [f64; 4]) -> MatU8 {
    assert!(
        mapx.same_shape(mapy) && mapx.channels() == 1,
        "remap: maps must be CV_32FC1 of the same size"
    );
    let (dh, dw, cn) = (mapx.rows(), mapx.cols(), src.channels());
    let cval: Vec<u8> = (0..cn)
        .map(|c| sat::u8_from_i32(sat::round_f64(border[c & 3])))
        .collect();
    let mut out = MatU8::new(dh, dw, cn);
    if (cn == 1 || cn == 2) && dw >= 4 && src.cols() > 0 && src.rows() > 0 {
        remap_kleidi(src, mapx, mapy, &cval, &mut out);
        return out;
    }
    let mx = mapx.data();
    let my = mapy.data();
    for i in 0..dh * dw {
        let x = sat::round_f32(mx[i] * INTER_TAB_SIZE as f32);
        let y = sat::round_f32(my[i] * INTER_TAB_SIZE as f32);
        let a = ((y & (INTER_TAB_SIZE - 1)) * INTER_TAB_SIZE + (x & (INTER_TAB_SIZE - 1))) as usize;
        let sx = sat::i16_from_i32(x >> INTER_BITS) as i32;
        let sy = sat::i16_from_i32(y >> INTER_BITS) as i32;
        sample_fixed(
            src,
            sx,
            sy,
            a,
            &cval,
            &mut out.data_mut()[i * cn..(i + 1) * cn],
        );
    }
    out
}

/// KleidiCV `remap_f32_u8` (linear, constant border): float bilinear interpolation with
/// `vmlaq_f32` (fused by clang, as verified for carotene), `vcvtaq_u32_f32` rounding.
fn remap_kleidi(src: &MatU8, mapx: &MatF32, mapy: &MatF32, cval: &[u8], out: &mut MatU8) {
    let (cols, rows, cn) = (src.cols() as i64, src.rows() as i64, src.channels());
    let data = src.data();
    let mx = mapx.data();
    let my = mapy.data();
    for i in 0..mx.len() {
        let (xf, yf) = (mx[i], my[i]);
        let x0 = cvtm_s32(xf) as i64;
        let y0 = cvtm_s32(yf) as i64;
        let xfrac = xf - xf.floor();
        let yfrac = yf - yf.floor();
        for c in 0..cn {
            let px = |x: i64, y: i64| -> f32 {
                // indices compare as u32 in KleidiCV: negative values are out of range
                let xu = x as i32 as u32 as i64;
                let yu = y as i32 as u32 as i64;
                if xu < cols && yu < rows {
                    data[((yu * cols + xu) as usize) * cn + c] as f32
                } else {
                    cval[c] as f32
                }
            };
            let a = px(x0, y0);
            let b = px(x0 + 1, y0);
            let cc = px(x0, y0 + 1);
            let d = px(x0 + 1, y0 + 1);
            let line0 = (b - a).mul_add(xfrac, a);
            let line1 = (d - cc).mul_add(xfrac, cc);
            let r = (line1 - line0).mul_add(yfrac, line0);
            out.data_mut()[i * cn + c] = cvta_u8(r);
        }
    }
}

/// `vcvtmq_s32_f32`: floor, saturating, NaN -> 0.
fn cvtm_s32(v: f32) -> i32 {
    if v.is_nan() {
        0
    } else {
        v.floor().clamp(i32::MIN as f32, i32::MAX as f32) as i32
    }
}

/// `vcvtaq_u32_f32` then narrowing to u8 (values are within 0..=255).
fn cvta_u8(v: f32) -> u8 {
    if v.is_nan() || v <= 0.0 {
        0
    } else {
        (v.round() as u32).min(255) as u8
    }
}
