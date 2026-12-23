//! Per-element arithmetic: `absdiff`, `min`, `bitwise_and`, `bitwise_not`, `addWeighted`.

use crate::mat::MatU8;

fn binary(a: &MatU8, b: &MatU8, f: impl Fn(u8, u8) -> u8) -> MatU8 {
    assert!(a.same_shape(b), "operands differ in size or channel count");
    let mut out = MatU8::new(a.rows(), a.cols(), a.channels());
    for ((d, &x), &y) in out.data_mut().iter_mut().zip(a.data()).zip(b.data()) {
        *d = f(x, y);
    }
    out
}

/// `cv::absdiff` (8-bit).
pub fn absdiff(a: &MatU8, b: &MatU8) -> MatU8 {
    binary(a, b, |x, y| x.abs_diff(y))
}

/// `cv::min` (8-bit, element-wise).
pub fn min(a: &MatU8, b: &MatU8) -> MatU8 {
    binary(a, b, |x, y| x.min(y))
}

/// `cv::bitwise_and` (8-bit).
pub fn bitwise_and(a: &MatU8, b: &MatU8) -> MatU8 {
    binary(a, b, |x, y| x & y)
}

/// `cv::bitwise_not` (8-bit).
pub fn bitwise_not(a: &MatU8) -> MatU8 {
    let mut out = a.clone();
    out.data_mut().iter_mut().for_each(|v| *v = !*v);
    out
}

/// `cv::addWeighted(a, alpha, b, beta, gamma, dst)` for 8-bit images of the same shape
/// (both continuous, as every [`MatU8`] is).
///
/// OpenCV on arm64 runs carotene's `addWeighted` (f32 arithmetic): it processes each
/// contiguous segment in vectors of 16 and 8 elements and the remaining `len % 8`
/// elements with a scalar formula that rounds slightly differently, so the result depends
/// on how the data is segmented. For two continuous matrices the whole buffer is one
/// segment. Use [`add_weighted_roi`] to reproduce a call on a sub-region of a larger image.
pub fn add_weighted(a: &MatU8, alpha: f64, b: &MatU8, beta: f64, gamma: f64) -> MatU8 {
    assert!(a.same_shape(b), "operands differ in size or channel count");
    let mut out = MatU8::new(a.rows(), a.cols(), a.channels());
    let n = a.data().len();
    carotene_add_weighted(
        a.data(),
        b.data(),
        out.data_mut(),
        n,
        alpha as f32,
        beta as f32,
        gamma as f32,
    );
    out
}

/// `AddWeighted(src, alpha, roi, beta, gamma, &roi)` where `roi = img.Region(x, y, w, h)`
/// and `src` is a separate w x h matrix (`PasteBlend`, `FillRectBlend` in hb's vision
/// package): blends `src` into the region of `img` in place. The region is one segment
/// when it spans whole rows of `img` (or a single row), otherwise every row is a segment.
///
/// `src_first` selects the operand order: true = `AddWeighted(src, alpha, roi, beta, ...)`,
/// false = `AddWeighted(roi, alpha, src, beta, ...)` (trackviz minimap).
pub fn add_weighted_roi(
    img: &mut MatU8,
    x: usize,
    y: usize,
    src: &MatU8,
    alpha: f64,
    beta: f64,
    gamma: f64,
    src_first: bool,
) {
    assert_eq!(img.channels(), src.channels(), "channel count differs");
    let (w, h, cn) = (src.cols(), src.rows(), src.channels());
    assert!(
        x + w <= img.cols() && y + h <= img.rows(),
        "region outside the image"
    );
    let roi = img.roi(x, y, w, h);
    let mut out = MatU8::new(h, w, cn);
    let continuous = w == img.cols() || h == 1;
    let (p, q) = if src_first { (src, &roi) } else { (&roi, src) };
    let seg = if continuous { w * h * cn } else { w * cn };
    carotene_add_weighted(
        p.data(),
        q.data(),
        out.data_mut(),
        seg,
        alpha as f32,
        beta as f32,
        gamma as f32,
    );
    img.paste(&out, x, y);
}

/// carotene `addWeighted<u8>` over consecutive segments of `seg` elements.
fn carotene_add_weighted(
    a: &[u8],
    b: &[u8],
    d: &mut [u8],
    seg: usize,
    alpha: f32,
    beta: f32,
    gamma: f32,
) {
    let n = a.len();
    let mut start = 0;
    while start < n {
        let len = seg.min(n - start);
        let vec_end = if len >= 8 { len - len % 8 } else { 0 };
        for i in 0..len {
            let (x, y) = (a[start + i] as f32, b[start + i] as f32);
            d[start + i] = if i < vec_end {
                // wAdd<u32>: vmlaq_f32(gamma, x, alpha), vmlaq_f32(., y, beta), round to even
                let v = x.mul_add(alpha, gamma);
                let v = y.mul_add(beta, v);
                let r = v.round_ties_even();
                if r <= 0.0 { 0 } else { r.min(255.0) as u8 }
            } else {
                // scalar: saturate_cast<u8>(alpha*x + beta*y + gamma), contracted by clang
                let v = alpha.mul_add(x, beta * y) + gamma;
                let r = v.round_ties_even();
                r.clamp(0.0, 255.0) as u8
            };
        }
        start += len;
    }
}
