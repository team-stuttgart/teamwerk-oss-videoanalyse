//! `Laplacian` (as used by hb's sharpness measure) and `meanStdDev`.

use crate::mat::{Elem, Mat, MatF64, MatU8};

/// `BORDER_REFLECT_101` index mapping (`gfedcb|abcdefgh|gfedcba`).
pub(crate) fn reflect101(i: isize, n: usize) -> usize {
    let n = n as isize;
    if n == 1 {
        return 0;
    }
    let mut i = i;
    while i < 0 || i >= n {
        if i < 0 {
            i = -i;
        }
        if i >= n {
            i = 2 * n - 2 - i;
        }
    }
    i as usize
}

/// `cv::Laplacian(src, dst, CV_64F, ksize=1, scale=1, delta=0, BORDER_DEFAULT)` for an 8-bit
/// 1-channel image: kernel [0 1 0; 1 -4 1; 0 1 0] with BORDER_REFLECT_101. The sums are
/// integers, so the result is exact.
pub fn laplacian_k1_f64(src: &MatU8) -> MatF64 {
    assert_eq!(src.channels(), 1, "laplacian: 1-channel image expected");
    let (h, w) = (src.rows(), src.cols());
    let mut out = MatF64::new(h, w, 1);
    for y in 0..h {
        let ym = reflect101(y as isize - 1, h);
        let yp = reflect101(y as isize + 1, h);
        for x in 0..w {
            let xm = reflect101(x as isize - 1, w);
            let xp = reflect101(x as isize + 1, w);
            let c = src.at(y, x, 0) as i32;
            let v = src.at(ym, x, 0) as i32
                + src.at(yp, x, 0) as i32
                + src.at(y, xm, 0) as i32
                + src.at(y, xp, 0) as i32
                - 4 * c;
            out.set(y, x, 0, v as f64);
        }
    }
    out
}

/// `cv::meanStdDev` for a 64-bit float matrix: per-channel mean and standard deviation
/// (population, like OpenCV).
pub fn mean_std_dev<T: Elem>(src: &Mat<T>) -> (Vec<f64>, Vec<f64>) {
    let cn = src.channels();
    let mut s = vec![0f64; cn];
    let mut sq = vec![0f64; cn];
    for p in src.data().chunks_exact(cn) {
        for c in 0..cn {
            let v = p[c].to_f64();
            s[c] += v;
            sq[c] = v.mul_add(v, sq[c]);
        }
    }
    let n = src.rows() * src.cols();
    let scale = if n > 0 { 1.0 / n as f64 } else { 0.0 };
    let mut mean = vec![0f64; cn];
    let mut sd = vec![0f64; cn];
    for c in 0..cn {
        mean[c] = s[c] * scale;
        sd[c] = (sq[c].mul_add(scale, -(mean[c] * mean[c]))).max(0.0).sqrt();
    }
    (mean, sd)
}
