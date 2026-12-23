//! `cvtColor` for the conversions hb uses.

use crate::mat::MatU8;

/// `cvtColor(src, dst, COLOR_BGR2GRAY)` for 8-bit BGR.
///
/// OpenCV on arm64 runs carotene's `bgr2gray` here (15-bit BT.601 coefficients
/// 3735/19235/9798, rounding shift); a 1-channel input is returned as a copy.
pub fn bgr2gray(src: &MatU8) -> MatU8 {
    if src.channels() == 1 {
        return src.clone();
    }
    assert!(
        src.channels() == 3 || src.channels() == 4,
        "bgr2gray: need 3 or 4 channels"
    );
    let cn = src.channels();
    let mut out = MatU8::new(src.rows(), src.cols(), 1);
    for (d, p) in out.data_mut().iter_mut().zip(src.data().chunks_exact(cn)) {
        let v = p[0] as u32 * 3735 + p[1] as u32 * 19235 + p[2] as u32 * 9798;
        *d = ((v + (1 << 14)) >> 15).min(255) as u8;
    }
    out
}

/// `cvtColor(src, dst, COLOR_BGR2RGB)` (swaps channel 0 and 2).
pub fn bgr2rgb(src: &MatU8) -> MatU8 {
    assert_eq!(src.channels(), 3, "bgr2rgb: need 3 channels");
    let mut out = src.clone();
    for p in out.data_mut().chunks_exact_mut(3) {
        p.swap(0, 2);
    }
    out
}

/// Tables of OpenCV's integer `RGB2Lab_b` (sRGB gamma, cube root) and its coefficients.
struct LabTabs {
    gamma: [u16; 256],
    cbrt: Vec<u16>,
    coeffs: [i32; 9],
}

const LAB_SHIFT: i32 = 12;
const GAMMA_SHIFT: i32 = 3;
const LAB_SHIFT2: i32 = LAB_SHIFT + GAMMA_SHIFT;

fn lab_tabs() -> &'static LabTabs {
    use std::sync::OnceLock;
    static T: OnceLock<LabTabs> = OnceLock::new();
    T.get_or_init(|| {
        // sRGBGammaTab_b: x = i/255 (float), applyGamma in double, result as float,
        // times 255*8 (float), cvRound.
        let mut gamma = [0u16; 256];
        let thr = 809.0f64 / 20000.0;
        let low = 323.0f64 / 25.0;
        let pw = 12.0f64 / 5.0;
        let xs = 11.0f64 / 200.0;
        for (i, g) in gamma.iter_mut().enumerate() {
            let x = i as f32 / 255.0f32;
            let xd = x as f64;
            let v = if xd <= thr {
                xd / low
            } else {
                ((xd + xs) / (1.0 + xs)).powf(pw)
            } as f32;
            *g = crate::sat::round_f32((255 * (1 << GAMMA_SHIFT)) as f32 * v) as u16;
        }
        // LabCbrtTab_b
        let n = 256 * 3 / 2 * (1 << GAMMA_SHIFT);
        let cb_scale = 1.0f32 / (255.0f32 * (1 << GAMMA_SHIFT) as f32);
        let lthresh = 216.0f32 / 24389.0;
        let lscale = 841.0f32 / 108.0;
        let lbias = 16.0f32 / 116.0;
        let lshift2 = (1 << LAB_SHIFT2) as f32;
        let cbrt: Vec<u16> = (0..n)
            .map(|i| {
                let x = cb_scale * i as f32;
                let v = if x < lthresh {
                    x.mul_add(lscale, lbias)
                } else {
                    cbrt_softfloat(x)
                };
                crate::sat::round_f32(lshift2 * v) as u16
            })
            .collect();
        // coefficients (BGR order: blue coefficient first)
        let m: [f64; 9] = [
            f64::from_bits(0x3fda65a14488c60d),
            f64::from_bits(0x3fd6e297396d0918),
            f64::from_bits(0x3fc71819d2391d58),
            f64::from_bits(0x3fcb38cda6e75ff6),
            f64::from_bits(0x3fe6e297396d0918),
            f64::from_bits(0x3fb279aae6c8f755),
            f64::from_bits(0x3f93cc4ac6cdaf4b),
            f64::from_bits(0x3fbe836eb4e98138),
            f64::from_bits(0x3fee68427418d691),
        ];
        let white = [
            f64::from_bits(0x3fee6a22b3892ee8),
            1.0,
            f64::from_bits(0x3ff16b8950763a19),
        ];
        let lshift = (1 << LAB_SHIFT) as f64;
        let mut coeffs = [0i32; 9];
        for i in 0..3 {
            coeffs[i * 3 + 2] = crate::sat::round_f64(lshift * m[i * 3] / white[i]);
            coeffs[i * 3 + 1] = crate::sat::round_f64(lshift * m[i * 3 + 1] / white[i]);
            coeffs[i * 3] = crate::sat::round_f64(lshift * m[i * 3 + 2] / white[i]);
        }
        LabTabs {
            gamma,
            cbrt,
            coeffs,
        }
    })
}

/// OpenCV's softfloat `f32_cbrt`: quartic rational approximation in double, mantissa
/// truncated to float (not correctly rounded; libm's `cbrtf` differs in a few table
/// entries).
fn cbrt_softfloat(x: f32) -> f32 {
    if x.is_nan() || x.is_infinite() {
        return x;
    }
    let v = x.to_bits();
    if v & 0x7fff_ffff == 0 {
        return 0.0;
    }
    let s = v >> 31;
    let mut ex = ((v >> 23) & 0xff) as i32 - 127;
    let mut shx = ex % 3;
    if shx >= 0 {
        shx -= 3;
    }
    ex = (ex - shx) / 3 - 1;
    let fr = f64::from_bits((((shx + 1023) as u64) << 52) | (((v & 0x7f_ffff) as u64) << 29));
    let a = |b: u64| f64::from_bits(b);
    let (a1, a2, a3, a4, a5) = (
        a(0x4046a09e6653ba70),
        a(0x406808f46c6116e0),
        a(0x405dca97439cae14),
        a(0x402add70d2827500),
        a(0x3fc4f15f83f55d2d),
    );
    let (a6, a7, a8, a9) = (
        a(0x402d9e20660edb21),
        a(0x4062ff15c0285815),
        a(0x406510d06a8112ce),
        a(0x4040fecbc9e2c375),
    );
    let num = (((a1 * fr + a2) * fr + a3) * fr + a4) * fr + a5;
    let den = (((a6 * fr + a7) * fr + a8) * fr + a9) * fr + 1.0;
    let fr = num / den;
    let mant = ((fr.to_bits() & 0x000f_ffff_ffff_ffff) >> 29) as u32;
    f32::from_bits(
        (s << 31)
            .wrapping_add(((ex + 127) as u32) << 23)
            .wrapping_add(mant),
    )
}

/// `cvtColor(src, dst, COLOR_BGR2Lab)` for 8-bit BGR (OpenCV's integer `RGB2Lab_b`).
pub fn bgr2lab(src: &MatU8) -> MatU8 {
    assert!(
        src.channels() == 3 || src.channels() == 4,
        "bgr2lab: need 3 or 4 channels"
    );
    let t = lab_tabs();
    let c = &t.coeffs;
    let cn = src.channels();
    let descale = |x: i32, n: i32| (x + (1 << (n - 1))) >> n;
    let lscale = (116 * 255 + 50) / 100;
    let lshift = -((16 * 255 * (1 << LAB_SHIFT2) + 50) / 100);
    let mut out = MatU8::new(src.rows(), src.cols(), 3);
    for (d, p) in out
        .data_mut()
        .chunks_exact_mut(3)
        .zip(src.data().chunks_exact(cn))
    {
        let (r, g, b) = (
            t.gamma[p[0] as usize] as i32,
            t.gamma[p[1] as usize] as i32,
            t.gamma[p[2] as usize] as i32,
        );
        let fx = t.cbrt[descale(r * c[0] + g * c[1] + b * c[2], LAB_SHIFT) as usize] as i32;
        let fy = t.cbrt[descale(r * c[3] + g * c[4] + b * c[5], LAB_SHIFT) as usize] as i32;
        let fz = t.cbrt[descale(r * c[6] + g * c[7] + b * c[8], LAB_SHIFT) as usize] as i32;
        let l = descale(lscale * fy + lshift, LAB_SHIFT2);
        let a = descale(500 * (fx - fy) + 128 * (1 << LAB_SHIFT2), LAB_SHIFT2);
        let bb = descale(200 * (fy - fz) + 128 * (1 << LAB_SHIFT2), LAB_SHIFT2);
        d[0] = crate::sat::u8_from_i32(l);
        d[1] = crate::sat::u8_from_i32(a);
        d[2] = crate::sat::u8_from_i32(bb);
    }
    out
}
