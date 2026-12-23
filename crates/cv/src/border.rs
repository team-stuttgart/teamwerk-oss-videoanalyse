//! `copyMakeBorder` (BORDER_CONSTANT), `hconcat`, `vconcat`.

use crate::mat::{Elem, Mat};

/// `cv::copyMakeBorder(src, dst, top, bottom, left, right, BORDER_CONSTANT, value)`.
/// `value` is the border colour per channel (BGR order, gocv passes `color.RGBA` as
/// `Scalar(B, G, R, A)`).
pub fn copy_make_border_constant<T: Elem>(
    src: &Mat<T>,
    top: usize,
    bottom: usize,
    left: usize,
    right: usize,
    value: [f64; 4],
) -> Mat<T> {
    let cn = src.channels();
    let mut out = Mat::<T>::filled(
        src.rows() + top + bottom,
        src.cols() + left + right,
        cn,
        value,
    );
    out.paste(src, left, top);
    out
}

/// `cv::hconcat(a, b)`: same rows and type.
pub fn hconcat<T: Elem>(a: &Mat<T>, b: &Mat<T>) -> Mat<T> {
    assert!(
        a.rows() == b.rows() && a.channels() == b.channels(),
        "hconcat: rows or channels differ"
    );
    let mut out = Mat::<T>::new(a.rows(), a.cols() + b.cols(), a.channels());
    out.paste(a, 0, 0);
    out.paste(b, a.cols(), 0);
    out
}

/// `cv::vconcat(a, b)`: same cols and type.
pub fn vconcat<T: Elem>(a: &Mat<T>, b: &Mat<T>) -> Mat<T> {
    assert!(
        a.cols() == b.cols() && a.channels() == b.channels(),
        "vconcat: cols or channels differ"
    );
    let mut data = a.data().to_vec();
    data.extend_from_slice(b.data());
    Mat::from_vec(a.rows() + b.rows(), a.cols(), a.channels(), data)
}
