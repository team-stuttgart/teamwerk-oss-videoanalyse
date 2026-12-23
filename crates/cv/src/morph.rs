//! `getStructuringElement(MORPH_RECT)` + `morphologyEx(MORPH_OPEN)` for 8-bit images.

use crate::mat::MatU8;

/// Rectangular structuring element: all-ones kernel of `w` x `h` with the default anchor
/// (`w/2`, `h/2`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RectKernel {
    pub w: usize,
    pub h: usize,
}

/// `getStructuringElement(MORPH_RECT, Size(w, h))`.
pub fn structuring_rect(w: usize, h: usize) -> RectKernel {
    assert!(w >= 1 && h >= 1);
    RectKernel { w, h }
}

/// Erosion/dilation with a rectangular kernel, anchor at (w/2, h/2), BORDER_CONSTANT with
/// `morphologyDefaultBorderValue` (border pixels never win).
fn morph(src: &MatU8, k: RectKernel, dilate: bool) -> MatU8 {
    let (rows, cols, cn) = (src.rows() as isize, src.cols() as isize, src.channels());
    let (ax, ay) = ((k.w / 2) as isize, (k.h / 2) as isize);
    let mut out = MatU8::new(src.rows(), src.cols(), cn);
    for y in 0..rows {
        for x in 0..cols {
            for c in 0..cn {
                let mut v: u8 = if dilate { 0 } else { 255 };
                for i in 0..k.h as isize {
                    let yy = y + i - ay;
                    if yy < 0 || yy >= rows {
                        continue;
                    }
                    for j in 0..k.w as isize {
                        let xx = x + j - ax;
                        if xx < 0 || xx >= cols {
                            continue;
                        }
                        let s = src.at(yy as usize, xx as usize, c);
                        v = if dilate { v.max(s) } else { v.min(s) };
                    }
                }
                out.set(y as usize, x as usize, c, v);
            }
        }
    }
    out
}

/// `cv::erode(src, dst, kernel)` (anchor default, 1 iteration).
pub fn erode(src: &MatU8, k: RectKernel) -> MatU8 {
    morph(src, k, false)
}

/// `cv::dilate(src, dst, kernel)` (anchor default, 1 iteration).
pub fn dilate(src: &MatU8, k: RectKernel) -> MatU8 {
    morph(src, k, true)
}

/// `cv::morphologyEx(src, dst, MORPH_OPEN, kernel)`.
pub fn morphology_open(src: &MatU8, k: RectKernel) -> MatU8 {
    dilate(&erode(src, k), k)
}
