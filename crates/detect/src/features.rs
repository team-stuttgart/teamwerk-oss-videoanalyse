//! Colour features and motion-based ball candidates (port of features.go).
//!
//! FMA: Go fuses `a + b*c` / `a - b*c` / `b*c - a` into one instruction on arm64; those
//! sites are mirrored with `mul_add`.

use hb_camera::Intrinsics;
use hb_cv::{Interp, MatF32, MatU8, ThreshType};
use hb_jersey::Rectangle;
use hb_la::{M3, Mat3, Vec3};

use crate::Box;

pub(crate) const COLOR_BLACK: [u8; 4] = [0, 0, 0, 0];
// Go color.RGBA{R, G, B, A} reaches OpenCV as the scalar (B, G, R, A).
pub(crate) const COLOR_GREEN: [u8; 4] = [0, 255, 0, 0];
pub(crate) const COLOR_RED: [u8; 4] = [255, 0, 0, 0]; // color.RGBA{0, 0, 255, 0}
pub(crate) const COLOR_BLUE: [u8; 4] = [0, 0, 255, 0]; // color.RGBA{255, 0, 0, 0}

/// `Mat.Mean()` (cv::mean) of an 8-bit 3-channel image: exact integer sums times 1/n.
fn mean_u8c3(m: &MatU8) -> [f64; 3] {
    let mut s = [0u64; 3];
    for p in m.data().chunks_exact(3) {
        for c in 0..3 {
            s[c] += p[c] as u64;
        }
    }
    let n = m.rows() * m.cols();
    let k = if n != 0 { 1.0 / n as f64 } else { 0.0 };
    [s[0] as f64 * k, s[1] as f64 * k, s[2] as f64 * k]
}

/// Colors returns the mean Lab colour of the torso (centre third of the box width,
/// 20–45 % of its height) and the shorts (50–62 %). img is the frame in BGR; only the two
/// regions are converted to Lab (the conversion works per pixel: same values as
/// converting the whole frame, which took half of the detector's writer stage).
pub fn colors(img: &MatU8, b: &Box) -> ([f64; 3], [f64; 3]) {
    let (w, h) = (b.x2 - b.x1, b.y2 - b.y1);
    let mean = |y0: f64, y1: f64| -> [f64; 3] {
        let r = Rectangle::new(
            (b.x1 + w / 3.0) as i64,
            h.mul_add(y0, b.y1) as i64,
            (b.x2 - w / 3.0) as i64,
            h.mul_add(y1, b.y1) as i64,
        )
        .intersect(&Rectangle::new(0, 0, img.cols() as i64, img.rows() as i64));
        if r.dx() < 1 || r.dy() < 1 {
            return [0.0; 3];
        }
        let reg = img.roi(r.min_x as usize, r.min_y as usize, r.dx() as usize, r.dy() as usize);
        mean_u8c3(&hb_cv::bgr2lab(&reg))
    };
    (mean(0.2, 0.45), mean(0.5, 0.62))
}

/// Motion finds small moving blobs (ball candidates) by comparing a frame with the two
/// previous frames warped into its view. The camera only rotates, so the warp is exact
/// up to the lens model: for every pixel of the current frame the viewing ray is
/// projected into the previous camera.
pub struct Motion {
    intr: Intrinsics,
    scale: f64, // processing scale (e.g. 0.5)
    w: usize,
    h: usize,
    rays: Vec<Vec3>, // per processed pixel: ray in camera coordinates (current frame)
    prev: Vec<(MatU8, Mat3)>,
    pub c: Vec3,
    max_cands: usize,
    min_area: i64,
    max_area: i64,
}

/// Candidate is a moving blob in full-resolution pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Candidate {
    pub u: f64,
    pub v: f64,
    pub r: f64,
    pub score: f64,
}

impl Motion {
    /// NewMotion prepares the ray table for frames of size w x h at the given scale.
    pub fn new(intr: Intrinsics, c: Vec3, w: i64, h: i64, scale: f64) -> Motion {
        let mw = (w as f64 * scale) as usize;
        let mh = (h as f64 * scale) as usize;
        let mut rays = Vec::with_capacity(mw * mh);
        for y in 0..mh {
            for x in 0..mw {
                let u = (x as f64 + 0.5) / scale - 0.5;
                let v = (y as f64 + 0.5) / scale - 0.5;
                rays.push(intr.pixel_to_ray([u, v]));
            }
        }
        Motion { intr, scale, w: mw, h: mh, rays, prev: Vec::new(), c, max_cands: 25, min_area: 2, max_area: 120 }
    }

    /// Reset forgets the previous frames (after a frame without camera pose).
    pub fn reset(&mut self) {
        self.prev.clear();
    }

    /// warp maps a previous frame into the current view.
    fn warp(&self, p: &(MatU8, Mat3), rcur: &Mat3) -> MatU8 {
        // Ray in current camera -> world -> previous camera: d_prev = Rprev Rcur^T d_cur.
        let t = p.1.mul(&rcur.t());
        let mut mapx = MatF32::new(self.h, self.w, 1);
        let mut mapy = MatF32::new(self.h, self.w, 1);
        let max_r = self.intr.max_radius();
        {
            // every pixel on its own: chunks in parallel (same result as one loop)
            let xs = mapx.data_mut();
            let ys = mapy.data_mut();
            let (chunk, workers) = hb_cv::par::blocks(self.rays.len(), hb_cv::par::threads(), 4096);
            let parts = self.rays.chunks(chunk).zip(xs.chunks_mut(chunk)).zip(ys.chunks_mut(chunk));
            hb_cv::par::each(parts, workers, |((rays, xs), ys)| {
                for (i, d) in rays.iter().enumerate() {
                    let (uv, ok) = self.intr.ray_to_pixel_fast(t.mul_vec(*d), max_r);
                    if !ok {
                        xs[i] = -1.0;
                        ys[i] = -1.0;
                        continue;
                    }
                    xs[i] = (uv[0] + 0.5).mul_add(self.scale, -0.5) as f32;
                    ys[i] = (uv[1] + 0.5).mul_add(self.scale, -0.5) as f32;
                }
            });
        }
        let black = COLOR_BLACK.map(|v| v as f64);
        hb_cv::remap_linear(&p.0, &mapx, &mapy, black)
    }

    /// Step processes one frame (BGR, full size) with its camera rotation and returns the
    /// moving blobs. people are excluded areas (boxes of detected people, full resolution):
    /// blobs inside a person box are body parts, except at its border where a ball in the
    /// hand may be.
    pub fn step(&mut self, img: &MatU8, r: &Mat3, people: &[Box]) -> Vec<Candidate> {
        let small = hb_cv::resize(img, self.w, self.h, Interp::Area);
        let gray = hb_cv::bgr2gray(&small);
        drop(small);
        let mut cands = Vec::new();
        if self.prev.len() == 2 {
            let w1 = self.warp(&self.prev[1], r);
            let w2 = self.warp(&self.prev[0], r);
            let d1 = hb_cv::absdiff(&gray, &w1);
            let d2 = hb_cv::absdiff(&gray, &w2);
            // Pixels outside the previous view (map -1) are black in the warp: mask them out.
            let valid = hb_cv::min(&w1, &w2);
            let (valid, _) = hb_cv::threshold(&valid, 0.0, 255.0, ThreshType::Binary, false);
            let diff = hb_cv::min(&d1, &d2);
            let (diff, _) = hb_cv::threshold(&diff, 30.0, 255.0, ThreshType::Binary, false);
            let diff = hb_cv::bitwise_and(&diff, &valid);
            let cc = hb_cv::connected_components_with_stats(&diff);
            for i in 1..cc.n {
                let st = cc.stats[i];
                let area = st[4] as i64;
                let (bw, bh) = (st[2] as i64, st[3] as i64);
                if area < self.min_area || area > self.max_area || bw > 4 * bh || bh > 4 * bw {
                    continue;
                }
                let fill = area as f64 / (bw * bh) as f64;
                if fill < 0.35 {
                    continue;
                }
                let cu = (cc.centroids[i][0] + 0.5) / self.scale - 0.5;
                let cv = (cc.centroids[i][1] + 0.5) / self.scale - 0.5;
                let rr = (area as f64 / std::f64::consts::PI).sqrt() / self.scale;
                if inside_person(cu, cv, people) || !self.over_court(r, cu, cv) {
                    continue;
                }
                cands.push(Candidate { u: cu, v: cv, r: rr, score: fill });
            }
        }
        // Keep the most compact blobs.
        hb_gocompat::sort::slice(&mut cands, |a, b| a.score > b.score);
        cands.truncate(self.max_cands);
        self.prev.push((gray, *r));
        if self.prev.len() > 2 {
            self.prev.remove(0);
        }
        cands
    }

    /// overCourt: the line of sight through (u, v) passes over the court (plus 2 m) below
    /// 8 m height before it hits the floor. Excludes stands, railings, walls and ceiling.
    fn over_court(&self, r: &Mat3, u: f64, v: f64) -> bool {
        let d = r.t_mul_vec(self.intr.pixel_to_ray([u, v]));
        let c = self.c;
        // Segment of the ray between camera and floor (or 8 m height when looking up).
        let s_end = if d[2] < -1e-6 {
            -c[2] / d[2]
        } else if d[2] > 1e-6 {
            (8.0 - c[2]) / d[2]
        } else {
            60.0
        };
        const MARGIN: f64 = 2.0;
        for k in 0..=40 {
            let s = s_end * k as f64 / 40.0;
            // C.Add(d.Scale(s)) inlined and fused in Go
            let p = [d[0].mul_add(s, c[0]), d[1].mul_add(s, c[1]), d[2].mul_add(s, c[2])];
            if p[2] <= 8.0 && p[0].abs() <= hb_court::HALF_X + MARGIN && p[1].abs() <= hb_court::HALF_Y + MARGIN {
                return true;
            }
        }
        false
    }
}

/// insidePerson: well inside a person box (not in its outer 20 % margin).
fn inside_person(u: f64, v: f64, people: &[Box]) -> bool {
    for b in people {
        let (w, h) = (b.x2 - b.x1, b.y2 - b.y1);
        if u > 0.2f64.mul_add(w, b.x1)
            && u < (-0.2f64).mul_add(w, b.x2)
            && v > 0.15f64.mul_add(h, b.y1)
            && v < (-0.05f64).mul_add(h, b.y2)
        {
            return true;
        }
    }
    false
}
