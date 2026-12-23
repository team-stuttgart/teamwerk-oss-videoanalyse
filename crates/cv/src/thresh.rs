//! `cv::threshold` for 8-bit images.

use crate::mat::MatU8;
use crate::sat;

/// Threshold type (the subset hb uses).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThreshType {
    /// `dst = src > thresh ? maxval : 0`
    Binary,
    /// `dst = src > thresh ? 0 : maxval`
    BinaryInv,
}

/// `cv::threshold(src, dst, thresh, maxval, typ [| THRESH_OTSU])` for 8-bit images.
/// With `otsu` the threshold is computed (1-channel only). Returns the image and the
/// threshold used.
pub fn threshold(
    src: &MatU8,
    thresh: f64,
    maxval: f64,
    typ: ThreshType,
    otsu: bool,
) -> (MatU8, f64) {
    let mut thresh = thresh;
    if otsu {
        assert_eq!(src.channels(), 1, "THRESH_OTSU needs a 1-channel image");
        thresh = otsu_threshold(src.data());
    }
    let ithresh = sat::floor_f64(thresh);
    let thresh = ithresh as f64;
    let imaxval = sat::u8_from_i32(sat::round_f64(maxval));
    let mut out = MatU8::new(src.rows(), src.cols(), src.channels());
    if !(0..255).contains(&ithresh) {
        let v = match typ {
            ThreshType::Binary => {
                if ithresh >= 255 {
                    0
                } else {
                    imaxval
                }
            }
            ThreshType::BinaryInv => {
                if ithresh >= 255 {
                    imaxval
                } else {
                    0
                }
            }
        };
        out.data_mut().iter_mut().for_each(|d| *d = v);
        return (out, thresh);
    }
    let t = ithresh as u8;
    for (d, &s) in out.data_mut().iter_mut().zip(src.data()) {
        let above = s > t;
        *d = match typ {
            ThreshType::Binary => {
                if above {
                    imaxval
                } else {
                    0
                }
            }
            ThreshType::BinaryInv => {
                if above {
                    0
                } else {
                    imaxval
                }
            }
        };
    }
    (out, thresh)
}

/// `getThreshVal_Otsu_8u` (with the multiply-adds contracted like clang does).
pub fn otsu_threshold(px: &[u8]) -> f64 {
    let mut h = [0i64; 256];
    for &v in px {
        h[v as usize] += 1;
    }
    let scale = 1.0 / px.len() as f64;
    let mut mu = 0f64;
    for (i, &c) in h.iter().enumerate() {
        mu = (i as f64).mul_add(c as f64, mu);
    }
    mu *= scale;
    let (mut mu1, mut q1) = (0f64, 0f64);
    let (mut max_sigma, mut max_val) = (0f64, 0f64);
    let eps = f32::EPSILON as f64;
    for (i, &c) in h.iter().enumerate() {
        let p_i = c as f64 * scale;
        mu1 *= q1;
        q1 += p_i;
        let q2 = 1.0 - q1;
        if q1.min(q2) < eps || q1.max(q2) > 1.0 - eps {
            continue;
        }
        mu1 = (i as f64).mul_add(p_i, mu1) / q1;
        let mu2 = (-q1).mul_add(mu1, mu) / q2;
        let sigma = q1 * q2 * (mu1 - mu2) * (mu1 - mu2);
        if sigma > max_sigma {
            max_sigma = sigma;
            max_val = i as f64;
        }
    }
    max_val
}
