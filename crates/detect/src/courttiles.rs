//! Court-aware tiles: the detector must see everyone who can stand on the court, head
//! included. The bottom row of square tiles ([`tiles`]) starts `side` pixels above the
//! bottom border; where the court (plus margin, up to [`HEAD_Z`]) reaches above that row,
//! a second row covers it. Without it, players at the far sideline are cut at the top
//! of the bottom row (only their legs are seen: wrong team colour, missed people).

use hb_geometry::CourtGeometry;
use hb_jersey::Rectangle;

use crate::tiles;

/// Height the tiles must cover above the floor (tall player with raised arms).
pub const HEAD_Z: f64 = 2.4;
/// Court margin the tiles must cover (as the people kept: OFF_COURT_MARGIN).
pub const MARGIN_M: f64 = hb_detections::OFF_COURT_MARGIN;
/// Extra pixels above the projected region (lens distortion between sample points).
const SLACK_PX: f64 = 16.0;
/// Sample step along the court box edges.
const STEP_M: f64 = 1.0;

/// The image region of the court box (court plus margin, floor up to HEAD_Z): sampled
/// points of its edges, projected with the camera rotation r. None without rotation (frame
/// failed) or if a point is behind the camera.
fn region_points(geo: &CourtGeometry, frame: i64, r: Option<&hb_la::Mat3>) -> Option<Vec<[f64; 2]>> {
    let r = r?;
    let hx = hb_court::HALF_X + MARGIN_M;
    let hy = hb_court::HALF_Y + MARGIN_M;
    let mut out = Vec::new();
    for z in [0.0, HEAD_Z] {
        let nx = (2.0 * hx / STEP_M).ceil() as i64;
        let ny = (2.0 * hy / STEP_M).ceil() as i64;
        let mut pts: Vec<[f64; 2]> = Vec::new();
        for i in 0..=nx {
            let x = -hx + 2.0 * hx * i as f64 / nx as f64;
            pts.push([x, -hy]);
            pts.push([x, hy]);
        }
        for j in 0..=ny {
            let y = -hy + 2.0 * hy * j as f64 / ny as f64;
            pts.push([-hx, y]);
            pts.push([hx, y]);
        }
        for [x, y] in pts {
            let (uv, ok) = geo.court_to_pixel_r(frame, r, x, y, z);
            if !ok {
                return None;
            }
            out.push(uv);
        }
    }
    Some(out)
}

/// court_tiles: the bottom row of [`tiles`] plus, where the court region reaches above
/// it, a row starting at the region's top. Frames without a pose get both rows across
/// the full width.
pub fn court_tiles(geo: &CourtGeometry, frame: i64, w: i64, h: i64, side: i64) -> Vec<Rectangle> {
    court_tiles_r(geo, frame, geo.rotation(frame).as_ref(), w, h, side)
}

/// [`court_tiles`] with the camera rotation r of the frame given (None: no pose).
pub fn court_tiles_r(geo: &CourtGeometry, frame: i64, r: Option<&hb_la::Mat3>, w: i64, h: i64, side: i64) -> Vec<Rectangle> {
    let mut out = tiles(w, h, 0, side);
    let row_top = (h - side.min(h)) as f64;
    if row_top <= 0.0 {
        return out;
    }
    // Columns of the region that lie above the bottom row.
    let (mut top, mut u0, mut u1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY);
    match region_points(geo, frame, r) {
        Some(pts) => {
            // The region is convex (projection of a box); its part above row_top is
            // bounded by the sampled points above row_top and the crossings of the edges
            // with that line, which the dense samples approximate.
            for p in &pts {
                if p[1] < row_top && p[0] > -SLACK_PX && p[0] < w as f64 + SLACK_PX && p[1] > -(h as f64) {
                    top = top.min(p[1]);
                    u0 = u0.min(p[0]);
                    u1 = u1.max(p[0]);
                }
            }
        }
        None => {
            (top, u0, u1) = (0.0, 0.0, w as f64);
        }
    }
    if !top.is_finite() {
        return out;
    }
    let s = side.min(h) as f64;
    let y = (top - SLACK_PX).max(0.0).min(row_top).round() as i64;
    if y as f64 >= row_top {
        return out;
    }
    // Even for a narrow strip (720p, side 704: 16 px) a second row of tiles of the same
    // side, not one taller row: the net input has a fixed size, so taller tiles shrink the
    // people in it (Leonberg 0-300 s on an M6: 2 % fewer boxes, back numbers 101 -> 96
    // right).
    let u0 = (u0 - s / 4.0).max(0.0);
    let u1 = (u1 + s / 4.0).min(w as f64);
    let span = u1 - u0;
    let side_i = side.min(h).min(w);
    let n = if span <= s { 1 } else { ((span - s) / s * 1.15).ceil() as i64 + 1 };
    for i in 0..n {
        let x = if n == 1 {
            ((u0 + u1) / 2.0 - s / 2.0).clamp(0.0, (w - side_i) as f64)
        } else {
            u0 + i as f64 * (span - s) / (n - 1) as f64
        };
        let x = x.round() as i64;
        out.push(Rectangle::new(x, y, x + side_i, y + side_i));
    }
    out
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use hb_geometry::{Calibration, Pose, STATUS_OK};
    use hb_la::{V3, Vec3};

    use super::*;

    const C: Vec3 = [-2.0, -15.8, 4.4];

    /// The test game's camera (1080p) looking at `target`.
    fn geo(target: Vec3) -> CourtGeometry {
        let intr =
            hb_camera::Intrinsics { f: 1763.0, cx: 960.0, cy: 540.0, k1: -0.3, k2: 0.09, width: 1920, height: 1080 };
        let d = target.sub(C);
        let r = hb_camera::matrix_from_pan_tilt_roll(
            d[0].atan2(d[1]).to_degrees(),
            d[2].atan2(d[0].hypot(d[1])).to_degrees(),
            0.0,
        );
        let mut poses = HashMap::new();
        poses.insert(1, Pose { frame: 1, time_s: 0.0, r: Some(r), status: STATUS_OK.into(), inliers: 100 });
        CourtGeometry { calibration: Calibration { intr, c: C, ..Default::default() }, poses, ..Default::default() }
    }

    fn covered(ts: &[Rectangle], u: f64, v: f64) -> bool {
        ts.iter().any(|t| u >= t.min_x as f64 && u < t.max_x as f64 && v >= t.min_y as f64 && v < t.max_y as f64)
    }

    #[test]
    fn far_sideline_heads_are_covered() {
        // Looking at the far half: heads at the far sideline lie above the bottom row.
        let g = geo([0.0, 6.0, 0.0]);
        let ts = court_tiles(&g, 1, 1920, 1080, 704);
        assert!(ts.len() > 3, "upper row expected: {ts:?}");
        let mut checked = 0;
        for i in -20..=20 {
            for y in [9.0, 10.0, 11.0] {
                let (top, ok) = g.court_to_pixel(1, i as f64, y, 2.0);
                let (foot, _) = g.court_to_pixel(1, i as f64, y, 0.0);
                if !ok || top[0] < 0.0 || top[0] >= 1920.0 || top[1] < 0.0 || foot[1] >= 1080.0 {
                    continue;
                }
                assert!(covered(&ts, top[0], top[1]), "head at x {i} y {y} ({top:?}) not covered");
                assert!(top[1] < (1080 - 704) as f64 || covered(&ts, foot[0], foot[1]));
                checked += 1;
            }
        }
        assert!(checked > 20, "only {checked} points in view");
    }

    #[test]
    fn steep_view_keeps_bottom_row() {
        // Camera tilted up over the court (towards the far wall): the court, heads
        // included, lies below row 376.
        let g = geo([0.0, 30.0, 8.0]);
        let ts = court_tiles(&g, 1, 1920, 1080, 704);
        assert_eq!(ts, tiles(1920, 1080, 0, 704));
    }

    #[test]
    fn unknown_pose_covers_everything() {
        let g = geo([0.0, 6.0, 0.0]);
        let ts = court_tiles(&g, 99, 1920, 1080, 704);
        assert!(ts.iter().any(|t| t.min_y == 0 && t.min_x == 0));
        assert!(ts.iter().any(|t| t.max_x == 1920 && t.min_y == 0));
    }
}
