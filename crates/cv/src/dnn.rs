//! `dnn::NMSBoxes` and `dnn::blobFromImage`.

use crate::mat::MatU8;
use crate::resize::{Interp, resize};

/// Integer rectangle (OpenCV `cv::Rect`): origin and size.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Rect {
    pub fn new(x: i32, y: i32, width: i32, height: i32) -> Self {
        Rect {
            x,
            y,
            width,
            height,
        }
    }
    /// From corners like Go's `image.Rect(x0, y0, x1, y1)` (gocv passes `Min` and `Dx/Dy`).
    pub fn from_corners(x0: i32, y0: i32, x1: i32, y1: i32) -> Self {
        let (x0, x1) = if x0 > x1 { (x1, x0) } else { (x0, x1) };
        let (y0, y1) = if y0 > y1 { (y1, y0) } else { (y0, y1) };
        Rect {
            x: x0,
            y: y0,
            width: x1 - x0,
            height: y1 - y0,
        }
    }
    fn empty(&self) -> bool {
        self.width <= 0 || self.height <= 0
    }
    fn area(&self) -> i32 {
        self.width * self.height
    }
    fn intersect_area(&self, o: &Rect) -> i32 {
        if self.empty() || o.empty() {
            return 0;
        }
        let x1 = self.x.max(o.x);
        let y1 = self.y.max(o.y);
        let x2 = (self.x + self.width).min(o.x + o.width);
        let y2 = (self.y + self.height).min(o.y + o.height);
        if x2 <= x1 || y2 <= y1 {
            0
        } else {
            (x2 - x1) * (y2 - y1)
        }
    }
}

/// `1 - jaccardDistance(a, b)` as float (OpenCV `rectOverlap`).
fn rect_overlap(a: &Rect, b: &Rect) -> f32 {
    let aa = a.area();
    let ab = b.area();
    let dist = if aa + ab <= 0 {
        0.0
    } else {
        let aab = a.intersect_area(b) as f64;
        1.0 - aab / ((aa + ab) as f64 - aab)
    };
    1.0 - dist as f32
}

/// `cv::dnn::NMSBoxes(bboxes, scores, score_threshold, nms_threshold, indices)` with
/// eta = 1, top_k = 0 (gocv's `NMSBoxes`). Returns the kept indices, highest score first
/// (ties keep input order).
pub fn nms_boxes(
    bboxes: &[Rect],
    scores: &[f32],
    score_threshold: f32,
    nms_threshold: f32,
) -> Vec<usize> {
    assert_eq!(
        bboxes.len(),
        scores.len(),
        "NMSBoxes: boxes and scores differ in length"
    );
    let mut order: Vec<(f32, usize)> = scores
        .iter()
        .enumerate()
        .filter(|(_, s)| **s > score_threshold)
        .map(|(i, s)| (*s, i))
        .collect();
    // std::stable_sort with pair1.first > pair2.first
    order.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut keep: Vec<usize> = Vec::new();
    for &(_, idx) in &order {
        let ok = keep
            .iter()
            .all(|&k| rect_overlap(&bboxes[idx], &bboxes[k]) <= nms_threshold);
        if ok {
            keep.push(idx);
        }
    }
    keep
}

/// `cv::dnn::blobFromImage(img, scalefactor, size, mean, swapRB, crop=false)` with CV_32F
/// output: resizes with INTER_LINEAR when the size differs, then lays out NCHW with
/// `(pixel - mean[c]) * scalefactor` in f32. Returns the blob data (1 x C x H x W).
pub fn blob_from_image(
    img: &MatU8,
    scalefactor: f64,
    size: (usize, usize),
    mean: [f64; 4],
    swap_rb: bool,
) -> Vec<f32> {
    let (w, h) = size;
    let resized;
    let img = if (w == 0 && h == 0) || (img.cols() == w && img.rows() == h) {
        img
    } else {
        resized = resize(img, w, h, Interp::Linear);
        &resized
    };
    let (w, h, nch) = (img.cols(), img.rows(), img.channels());
    assert!(
        nch == 1 || nch == 3 || nch == 4,
        "blobFromImage: 1, 3 or 4 channels"
    );
    let wh = w * h;
    let mut blob = vec![0f32; nch * wh];
    for (i, p) in img.data().chunks_exact(nch).enumerate() {
        for c in 0..nch {
            let plane = if swap_rb && nch >= 3 && (c == 0 || c == 2) {
                2 - c
            } else {
                c
            };
            blob[plane * wh + i] = p[c] as f32;
        }
    }
    let scale_is_one = scalefactor == 1.0;
    let mean_is_zero = mean.iter().all(|&m| m == 0.0);
    if !(scale_is_one && mean_is_zero) {
        for ch in 0..nch {
            let cur_mean = mean[ch.min(3)] as f32;
            let cur_scale = scalefactor as f32;
            for v in &mut blob[ch * wh..(ch + 1) * wh] {
                *v = (*v - cur_mean) * cur_scale;
            }
        }
    }
    blob
}
