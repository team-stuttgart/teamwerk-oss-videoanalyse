//! The board seen from another camera position (change video-parts): a game from several
//! video parts may have camera segments with a camera moved in the break. The corners are set
//! in one frame, i.e. only their directions from that camera are known, not the distance. Both
//! cameras are calibrated in the same court coordinates, so each distance along those
//! directions puts the board somewhere in the other segment's frames; the distance at which
//! the board rectified from such a frame looks like the board rectified from the reference
//! frame (normalised cross-correlation) is its place in the hall. Triangulating matched points
//! does not work for a camera moved by a metre or two: the rays are nearly parallel (19.12./15.11.:
//! 1.2 m at 20 m, one pixel ≈ 0.3 m in distance), while the image search directly optimises
//! what reading needs, the board's position in the image.

use anyhow::Result;
use hb_geometry::{CourtGeometry, STATUS_OK};
use hb_la::{M3, Mat3, Vec3};
use hb_vision::MatU8;

/// Distances (m) a board can have from the camera, searched in steps of STEP (relative).
pub const DEPTH_MIN: f64 = 3.0;
pub const DEPTH_MAX: f64 = 80.0;
pub const STEP: f64 = 0.01;
/// Margin rectified around the board, share of its size (the frame around the digits and the
/// wall add texture).
pub const MARGIN: f64 = 0.3;
/// Correlation a frame must reach to count.
pub const MIN_NCC: f64 = 0.3;
/// Frames of the other segment looked at (those with the board nearest the image centre).
pub const TRIES: usize = 6;
/// Frames that must agree on the distance (within 10 %).
pub const MIN_AGREE: usize = 2;

fn add(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn scale(a: Vec3, s: f64) -> Vec3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn unit(a: Vec3) -> Vec3 {
    scale(a, 1.0 / (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt().max(1e-12))
}

/// The board's corners in the hall, found from one other segment.
#[derive(Debug, Clone, Copy)]
pub struct Placed {
    pub points: [Vec3; 4],
    /// distance of the board from the camera of the reference frame, m
    pub depth_m: f64,
    /// correlation of the best frame
    pub ncc: f64,
    /// frames that agreed
    pub n: usize,
}

/// Corners of the board and its margin in the hall for distance `d` along the corner
/// directions from `c0`: the board plane extended by MARGIN on every side.
fn quad_at(c0: Vec3, dirs: &[Vec3; 4], d: f64) -> [Vec3; 4] {
    let p = dirs.map(|x| add(c0, scale(x, d)));
    let (u, v) = (sub(p[1], p[0]), sub(p[3], p[0]));
    let at = |a: f64, b: f64| add(p[0], add(scale(u, a), scale(v, b)));
    let (lo, hi) = (-MARGIN, 1.0 + MARGIN);
    [at(lo, lo), at(hi, lo), at(hi, hi), at(lo, hi)]
}

/// Where the camera of `frame` (rotation `r`) sees the world point `x`; None outside the image.
fn project(geo: &CourtGeometry, frame: i64, r: &Mat3, x: Vec3, w: f64, h: f64) -> Option<[f64; 2]> {
    let (uv, ok) = geo.intr_at(frame).ray_to_pixel(r.mul_vec(sub(x, geo.c_at(frame))));
    (ok && uv[0] >= 1.0 && uv[1] >= 1.0 && uv[0] < w - 2.0 && uv[1] < h - 2.0).then_some(uv)
}

/// The image inside a quad warped to a frontal ww×hh gray image (as f64, mean 0, norm 1).
fn rectified(img: &MatU8, q: &[[f64; 2]; 4], ww: usize, hh: usize) -> Option<Vec<f64>> {
    let src = q.map(|p| [p[0] as f32, p[1] as f32]);
    let (w, h) = (ww as f32, hh as f32);
    let m = hb_cv::get_perspective_transform(&src, &[[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]]);
    let out = hb_cv::warp_perspective(img, &m, ww, hh);
    let ch = out.channels();
    let mut v: Vec<f64> =
        out.data().chunks(ch).map(|p| p.iter().map(|&x| x as f64).sum::<f64>() / ch as f64).collect();
    let mean = v.iter().sum::<f64>() / v.len() as f64;
    v.iter_mut().for_each(|x| *x -= mean);
    let norm = v.iter().map(|x| x * x).sum::<f64>().sqrt();
    if norm < 1e-6 {
        return None;
    }
    v.iter_mut().for_each(|x| *x /= norm);
    Some(v)
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// Places the board clicked at `corners` in `ref_frame` (rotation `r0`) with the frames
/// `others` of another camera segment; None if it is not found there.
pub fn place(
    geo: &CourtGeometry,
    reader: &mut hb_vision::Reader,
    ref_frame: i64,
    r0: &Mat3,
    corners: &[[f64; 2]; 4],
    others: &[i64],
) -> Result<Option<Placed>> {
    let (intr0, c0) = (geo.intr_at(ref_frame), geo.c_at(ref_frame));
    let dirs = corners.map(|c| unit(hb_camera::pixel_to_world_ray(&intr0, r0, c)));
    let centre = unit(dirs.iter().fold([0.0; 3], |a, d| add(a, *d)));
    let (_, img0) = reader.read_at(ref_frame)?;
    let (iw, ih) = (img0.cols() as f64, img0.rows() as f64);
    // the rectified size: the board's size in the reference frame, with its margin
    let bw = (corners[1][0] - corners[0][0]).abs().max(8.0);
    let bh = (corners[3][1] - corners[0][1]).abs().max(8.0);
    let (ww, hh) = (((1.0 + 2.0 * MARGIN) * bw) as usize, ((1.0 + 2.0 * MARGIN) * bh) as usize);
    // the margin's corners in the reference frame do not depend on the distance (same rays)
    let mut q0 = [[0.0; 2]; 4];
    for (q, x) in q0.iter_mut().zip(quad_at(c0, &dirs, 20.0)) {
        let (uv, ok) = intr0.ray_to_pixel(r0.mul_vec(sub(x, c0)));
        if !ok {
            return Ok(None);
        }
        *q = uv;
    }
    let Some(t0) = rectified(&img0, &q0, ww, hh) else { return Ok(None) };
    // frames of the other segment that show the board's ray near their centre
    let mut cand: Vec<(f64, i64)> = others
        .iter()
        .filter(|&&f| geo.status(f) == STATUS_OK)
        .filter_map(|&f| {
            let r = geo.rotation(f)?;
            let mut worst: f64 = 0.0;
            for depth in [6.0, 12.0, 25.0, 50.0] {
                let uv = project(geo, f, &r, add(c0, scale(centre, depth)), iw, ih)?;
                worst = worst.max((uv[0] - iw / 2.0).abs() / iw + (uv[1] - ih / 2.0).abs() / ih);
            }
            Some((worst, f))
        })
        .collect();
    cand.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut chosen: Vec<i64> = Vec::new();
    for &(_, f) in &cand {
        // spread over the segment, not six neighbouring frames
        if chosen.iter().all(|&g| (g - f).abs() > 250) {
            chosen.push(f);
        }
        if chosen.len() == TRIES {
            break;
        }
    }
    let debug = std::env::var_os("HB_PLACE_DEBUG").is_some();
    let mut best: Vec<(f64, f64)> = Vec::new(); // (ncc, depth) per frame
    for &f in &chosen {
        let Some(r) = geo.rotation(f) else { continue };
        let (_, img) = reader.read_at(f)?;
        let mut top = (f64::MIN, 0.0);
        let mut d = DEPTH_MIN;
        while d < DEPTH_MAX {
            let w = quad_at(c0, &dirs, d);
            let q: Option<Vec<[f64; 2]>> = w.iter().map(|x| project(geo, f, &r, *x, iw, ih)).collect();
            if let Some(q) = q
                && let Some(t) = rectified(&img, &[q[0], q[1], q[2], q[3]], ww, hh)
            {
                let ncc = dot(&t0, &t);
                if ncc > top.0 {
                    top = (ncc, d);
                }
            }
            d *= 1.0 + STEP;
        }
        if debug {
            println!("  Bild {f}: beste Übereinstimmung {:.2} bei {:.1} m", top.0, top.1);
        }
        if top.0 >= MIN_NCC {
            best.push(top);
        }
    }
    // the distance most frames agree on (within 10 %), the best correlation among them
    let mut pick: Option<(usize, f64, f64)> = None;
    for &(_, d) in &best {
        let agree: Vec<&(f64, f64)> = best.iter().filter(|b| (b.1 - d).abs() < 0.1 * d).collect();
        let mut ds: Vec<f64> = agree.iter().map(|b| b.1).collect();
        ds.sort_by(|a, b| a.total_cmp(b));
        let ncc = agree.iter().map(|b| b.0).fold(f64::MIN, f64::max);
        if pick.is_none_or(|p| agree.len() > p.0 || (agree.len() == p.0 && ncc > p.2)) {
            pick = Some((agree.len(), ds[ds.len() / 2], ncc));
        }
    }
    let Some((n, depth, ncc)) = pick.filter(|p| p.0 >= MIN_AGREE.min(chosen.len())) else { return Ok(None) };
    let points = dirs.map(|x| add(c0, scale(x, depth)));
    Ok(Some(Placed { points, depth_m: depth, ncc, n }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quad_with_margin() {
        // a 2 m × 1 m board 10 m in front of the camera: the margin adds 30 % on every side
        let c0 = [0.0, 0.0, 0.0];
        let p = [[-1.0, 10.0, 0.5], [1.0, 10.0, 0.5], [1.0, 10.0, -0.5], [-1.0, 10.0, -0.5]];
        let dirs = p.map(unit);
        let d = (1.0f64 + 100.0 + 0.25).sqrt();
        let q = quad_at(c0, &dirs, d);
        assert!((q[0][0] + 1.6).abs() < 1e-9 && (q[0][2] - 0.8).abs() < 1e-9, "{:?}", q[0]);
        assert!((q[2][0] - 1.6).abs() < 1e-9 && (q[2][2] + 0.8).abs() < 1e-9, "{:?}", q[2]);
    }
}
