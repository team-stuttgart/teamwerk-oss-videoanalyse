//! Counterparts of the helpers in hb's Go package `internal/vision` (`draw.go`,
//! `features.go`, `bridge.go`), with the same parameters and OpenCV calls, built on the
//! pixel-exact primitives of this crate. Colours are BGR byte triples.
//!
//! Go `image.Point` / `image.Rectangle` arguments become `(i32, i32)` tuples; `la.Vec2`
//! becomes `[f64; 2]`.

use crate::arith::add_weighted_roi;
use crate::color::bgr2gray;
use crate::draw::{self, LINE_8, LINE_AA};
use crate::flann::match_flann;
use crate::klt::{KltFrame, klt_frame, klt_pairs, klt_pairs_frames};
use crate::mat::{MatF32, MatU8};
use crate::remap::remap_linear;
use crate::resize::{Interp, resize};
use crate::sift::sift_features;
use crate::stats::{laplacian_k1_f64, mean_std_dev};

/// Work resolution of the frame-to-frame tracking (`vision.TrackW` / `TrackH`).
pub const TRACK_W: usize = 640;
/// See [`TRACK_W`].
pub const TRACK_H: usize = 360;

/// `MarkerCross` of `cv::drawMarker`.
pub const MARKER_CROSS: i32 = draw::MARKER_CROSS;
/// `MarkerTiltedCross` of `cv::drawMarker`.
pub const MARKER_TILTED_CROSS: i32 = draw::MARKER_TILTED_CROSS;

/// Sub-pixel bits of `PolylinesAA`.
const SHIFT_BITS: i32 = 4;

/// `vision.BGR(b, g, r)` as a raw pixel.
pub fn bgr(b: u8, g: u8, r: u8) -> [u8; 4] {
    [b, g, r, 0]
}

const BLACK: [u8; 4] = [0, 0, 0, 0];

/// `vision.Pt`: rounds a pixel position (Go `math.Round`, half away from zero).
pub fn pt(p: [f64; 2]) -> (i32, i32) {
    (p[0].round() as i32, p[1].round() as i32)
}

/// `PolylinesAA`: antialiased polylines with 4 sub-pixel bits (empty polylines skipped).
pub fn polylines_aa(
    img: &mut MatU8,
    polys: &[Vec<[f64; 2]>],
    closed: bool,
    c: [u8; 4],
    thickness: i32,
) {
    let s = (1 << SHIFT_BITS) as f64;
    let v: Vec<Vec<(i32, i32)>> = polys
        .iter()
        .filter(|p| !p.is_empty())
        .map(|p| {
            p.iter()
                .map(|q| ((q[0] * s).round() as i32, (q[1] * s).round() as i32))
                .collect()
        })
        .collect();
    if v.is_empty() {
        return;
    }
    draw::polylines(img, &v, closed, c, thickness, LINE_AA, SHIFT_BITS);
}

/// `PolylinesInt`: antialiased polylines through integer points (no sub-pixel shift).
pub fn polylines_int(
    img: &mut MatU8,
    polys: &[Vec<(i32, i32)>],
    closed: bool,
    c: [u8; 4],
    thickness: i32,
) {
    let v: Vec<Vec<(i32, i32)>> = polys.iter().filter(|p| !p.is_empty()).cloned().collect();
    if v.is_empty() {
        return;
    }
    draw::polylines(img, &v, closed, c, thickness, LINE_AA, 0);
}

/// `LineAA`.
pub fn line_aa(img: &mut MatU8, a: (i32, i32), b: (i32, i32), c: [u8; 4], thickness: i32) {
    draw::line(img, a, b, c, thickness, LINE_AA);
}

/// `Line` (LINE_8, also what `gocv.Line` draws).
pub fn line(img: &mut MatU8, a: (i32, i32), b: (i32, i32), c: [u8; 4], thickness: i32) {
    draw::line(img, a, b, c, thickness, LINE_8);
}

/// `CircleAA`; thickness -1 fills.
pub fn circle_aa(img: &mut MatU8, center: (i32, i32), r: i32, c: [u8; 4], thickness: i32) {
    draw::circle(img, center, r, c, thickness, LINE_AA);
}

/// `corners`: inclusive corners to the `image.Rectangle` gocv expects (canonical, max + 1).
fn corners(p1: (i32, i32), p2: (i32, i32)) -> (i32, i32, i32, i32) {
    let (x0, x1) = (p1.0.min(p2.0), p1.0.max(p2.0));
    let (y0, y1) = (p1.1.min(p2.1), p1.1.max(p2.1));
    (x0, y0, x1 + 1, y1 + 1)
}

/// `RectangleAA` between two inclusive corners; thickness -1 fills.
pub fn rectangle_aa(img: &mut MatU8, p1: (i32, i32), p2: (i32, i32), c: [u8; 4], thickness: i32) {
    let (x0, y0, x1, y1) = corners(p1, p2);
    draw::rectangle_rect(img, x0, y0, x1, y1, c, thickness, LINE_AA);
}

/// `Rectangle` (LINE_8) between two inclusive corners; thickness -1 fills.
pub fn rectangle(img: &mut MatU8, p1: (i32, i32), p2: (i32, i32), c: [u8; 4], thickness: i32) {
    let (x0, y0, x1, y1) = corners(p1, p2);
    draw::rectangle_rect(img, x0, y0, x1, y1, c, thickness, LINE_8);
}

/// `DrawMarker` (LINE_8).
pub fn draw_marker(
    img: &mut MatU8,
    p: (i32, i32),
    c: [u8; 4],
    marker_type: i32,
    size: i32,
    thickness: i32,
) {
    draw::draw_marker(img, p, c, marker_type, size, thickness, LINE_8);
}

/// `Text`: antialiased Hershey simplex text with the baseline at (x, y). Non-ASCII bytes
/// are drawn as `'?'` (one per UTF-8 byte), like OpenCV.
pub fn text(img: &mut MatU8, s: &str, x: i32, y: i32, c: [u8; 4], scale: f64, thickness: i32) {
    draw::put_text(img, s, (x, y), scale, c, thickness, LINE_AA);
}

/// `TextOutlined`: black text `thickness + 2`, then the coloured text.
pub fn text_outlined(
    img: &mut MatU8,
    s: &str,
    x: i32,
    y: i32,
    c: [u8; 4],
    scale: f64,
    thickness: i32,
) {
    text(img, s, x, y, BLACK, scale, thickness + 2);
    text(img, s, x, y, c, scale, thickness);
}

/// `TextSize`: width, height and baseline.
pub fn text_size(s: &str, scale: f64, thickness: i32) -> (i32, i32, i32) {
    draw::get_text_size(s, scale, thickness)
}

/// `clip`: intersection with the image as `(x0, y0, x1, y1)` (max exclusive), None if empty.
fn clip(r: (i32, i32, i32, i32), img: &MatU8) -> Option<(usize, usize, usize, usize)> {
    let x0 = r.0.max(0);
    let y0 = r.1.max(0);
    let x1 = r.2.min(img.cols() as i32);
    let y1 = r.3.min(img.rows() as i32);
    if x0 >= x1 || y0 >= y1 {
        None
    } else {
        Some((x0 as usize, y0 as usize, x1 as usize, y1 as usize))
    }
}

/// `FillRectBlend`: `img = alpha * colour + (1 - alpha) * img` on a rectangle (inclusive
/// corners), clipped to the image.
pub fn fill_rect_blend(img: &mut MatU8, p1: (i32, i32), p2: (i32, i32), c: [u8; 4], alpha: f64) {
    let Some((x0, y0, x1, y1)) = clip(corners(p1, p2), img) else {
        return;
    };
    let fill = MatU8::filled(
        y1 - y0,
        x1 - x0,
        img.channels(),
        [c[0] as f64, c[1] as f64, c[2] as f64, 0.0],
    );
    add_weighted_roi(img, x0, y0, &fill, alpha, 1.0 - alpha, 0.0, true);
}

/// `PasteBlend`: `roi = alpha * inset + (1 - alpha) * roi` at (x, y); nothing if the inset
/// does not lie completely inside the image.
pub fn paste_blend(img: &mut MatU8, inset: &MatU8, x: i32, y: i32, alpha: f64) {
    if x < 0
        || y < 0
        || x as usize + inset.cols() > img.cols()
        || y as usize + inset.rows() > img.rows()
    {
        return;
    }
    add_weighted_roi(
        img,
        x as usize,
        y as usize,
        inset,
        alpha,
        1.0 - alpha,
        0.0,
        true,
    );
}

/// `CopyInto`: copies `src` into `img` at (x, y), clipped to the image.
pub fn copy_into(img: &mut MatU8, src: &MatU8, x: i32, y: i32) {
    let r = (x, y, x + src.cols() as i32, y + src.rows() as i32);
    let Some((x0, y0, x1, y1)) = clip(r, img) else {
        return;
    };
    let part = src.roi(
        (x0 as i32 - x) as usize,
        (y0 as i32 - y) as usize,
        x1 - x0,
        y1 - y0,
    );
    img.paste(&part, x0, y0);
}

/// `ToGray`: grey copy (a 1-channel image is cloned).
pub fn to_gray(img: &MatU8) -> MatU8 {
    if img.channels() == 1 {
        img.clone()
    } else {
        bgr2gray(img)
    }
}

/// `ResizeArea`.
pub fn resize_area(img: &MatU8, w: usize, h: usize) -> MatU8 {
    resize(img, w, h, Interp::Area)
}

/// `Sharpness`: variance of the Laplacian (ksize 1, CV_64F).
pub fn sharpness(gray: &MatU8) -> f64 {
    let lap = laplacian_k1_f64(gray);
    let (_, sd) = mean_std_dev(&lap);
    sd[0] * sd[0]
}

/// `KLTPairs`: corners tracked from `prev` to `cur` with a forward-backward check (500
/// corners, quality 0.01, distance 10, block 7, window 21, 4 levels, threshold 1 px).
pub fn klt_pairs_vision(prev: &MatU8, cur: &MatU8) -> (Vec<[f64; 2]>, Vec<[f64; 2]>) {
    let (a, b) = klt_pairs(prev, cur, 500, 0.01, 10.0, 7, 21, 4, 1.0);
    let f = |v: Vec<[f32; 2]>| v.into_iter().map(|p| [p[0] as f64, p[1] as f64]).collect();
    (f(a), f(b))
}

/// A frame prepared for [`klt_pairs_frames_vision`] (parameters of `KLTPairs`).
pub fn klt_frame_vision(gray: &MatU8) -> KltFrame {
    klt_frame(gray, 500, 0.01, 10.0, 7, 21, 4)
}

/// [`klt_pairs_vision`] on prepared frames: the same pairs.
pub fn klt_pairs_frames_vision(prev: &KltFrame, cur: &KltFrame) -> (Vec<[f64; 2]>, Vec<[f64; 2]>) {
    let (a, b) = klt_pairs_frames(prev, cur, 500, 21, 4, 1.0);
    let f = |v: Vec<[f32; 2]>| v.into_iter().map(|p| [p[0] as f64, p[1] as f64]).collect();
    (f(a), f(b))
}

/// `Features`: SIFT keypoint positions and descriptors (N x 128).
pub struct Features {
    pub pts: Vec<[f64; 2]>,
    pub desc: MatF32,
}

/// `SIFTFeatures(gray, nfeatures)`.
pub fn sift_features_vision(gray: &MatU8, nfeatures: i32) -> Features {
    let (pts, desc) = sift_features(gray, nfeatures);
    Features { pts, desc }
}

/// `MatchSIFT`: FLANN (5 trees, 64 checks) + ratio test; the matched pixel pairs. FLANN's
/// random state is per thread like OpenCV's `cv::theRNG()` (see [`crate::flann`]).
pub fn match_sift(a: &Features, b: &Features, ratio: f64) -> (Vec<[f64; 2]>, Vec<[f64; 2]>) {
    if a.pts.len() < 2 || b.pts.len() < 2 {
        return (Vec::new(), Vec::new());
    }
    let (ia, ib) = match_flann(&a.desc, &b.desc, 5, 64, ratio, a.pts.len());
    let pa = ia.iter().map(|&i| a.pts[i as usize]).collect();
    let pb = ib.iter().map(|&i| b.pts[i as usize]).collect();
    (pa, pb)
}

/// `Remap`: bilinear sampling at (mapX, mapY) (w x h, row-major), outside = black.
pub fn remap(img: &MatU8, map_x: &[f32], map_y: &[f32], w: usize, h: usize) -> MatU8 {
    let mx = MatF32::from_slice(h, w, 1, map_x);
    let my = MatF32::from_slice(h, w, 1, map_y);
    remap_linear(img, &mx, &my, [0.0; 4])
}
