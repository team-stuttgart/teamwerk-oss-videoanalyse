//! Presence: is a detected person someone standing on the court, or a spectator, a
//! substitute on the bench, a coach or the timekeeper?
//!
//! Two checks, both from the court geometry of the frame:
//! - The foot point lies outside the court plus [`OFF_COURT_MARGIN`]: stands, benches,
//!   the officials' table.
//! - The apparent standing height is too small: someone seated on the bench or behind the
//!   table has their feet hidden; the box ends above the floor, so its foot point
//!   projects too far into the court. The ray through the box top then passes the
//!   vertical through that point far below a standing person's head
//!   ([`hb_geometry::CourtGeometry::apparent_height`]).
//!
//! Boxes whose top or bottom touches the image border are not judged by height (head or
//! feet cut off). For boxes cut at the bottom the position follows from the head instead
//! (box top at [`HEAD_M`]): beyond the court margin means outside (the timekeeper at the
//! table when the near sideline is below the image).

use hb_geometry::CourtGeometry;

use crate::{OFF_COURT_MARGIN, Person, on_court};

/// Apparent height below this: seated or hidden behind something (players on the court
/// stand 1.5–2.0 m; bent over in defence about 1.3 m).
pub const MIN_STANDING_M: f64 = 1.15;

/// Head height of a standing person, for boxes whose feet are cut off.
pub const HEAD_M: f64 = 1.75;

/// Boxes reaching this close to the top/bottom image border are not judged by height.
const BORDER_PX: f64 = 3.0;

/// Detections from before the court tiles (hb detect up to 2026-12) saw nothing above
/// the bottom tile row (this many pixels above the bottom border): boxes ending there at
/// the top are cut, so their height says nothing.
const LEGACY_TILE_SIDE: f64 = 704.0;

/// Goal areas plus this: goalkeepers crouch and kneel there.
const GOAL_AREA_SLACK_M: f64 = 1.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Presence {
    /// standing on the court (or not judgeable)
    Court,
    /// foot point beyond the court margin
    Outside,
    /// too small for a standing person at that spot: seated, behind the table
    Seated,
}

impl Presence {
    pub fn label(self) -> &'static str {
        match self {
            Presence::Court => "Feld",
            Presence::Outside => "außerhalb",
            Presence::Seated => "sitzt/verdeckt",
        }
    }
}

/// In a goal area (plus slack), where goalkeepers crouch.
fn in_goal_area(x: f64, y: f64) -> bool {
    let dx = x.abs() - hb_court::HALF_X;
    let dy = f64::max(0.0, y.abs() - hb_court::POST_Y);
    dx.hypot(dy) < hb_court::GOAL_AREA_RADIUS + GOAL_AREA_SLACK_M
}

/// presence judges one person; `image_h` is the frame height in pixels. Returns the
/// verdict and the apparent height (None if not measurable).
pub fn presence(geo: &CourtGeometry, p: &Person, image_h: f64) -> (Presence, Option<f64>) {
    if !on_court(p.x, p.y, OFF_COURT_MARGIN) {
        return (Presence::Outside, None);
    }
    if p.y1 <= BORDER_PX || (p.y1 - (image_h - LEGACY_TILE_SIDE)).abs() < 1.5 {
        return (Presence::Court, None);
    }
    if p.y2 >= image_h - BORDER_PX || p.edge {
        // Feet below the image: the box bottom is no foot point. Where would a standing
        // person whose head is at the box top stand? For someone seated (head lower) that
        // estimate lies even nearer the camera than the truth, so a seated person at the
        // near sideline is judged outside; a standing player is placed about right.
        let (xy, ok) = geo.pixel_to_court_at(p.frame, (p.x1 + p.x2) / 2.0, p.y1, HEAD_M);
        if ok && !on_court(xy[0], xy[1], OFF_COURT_MARGIN) {
            return (Presence::Outside, None);
        }
        return (Presence::Court, None);
    }
    let h = geo.apparent_height(p.frame, p.x, p.y, (p.x1 + p.x2) / 2.0, p.y1);
    match h {
        Some(h) if h < MIN_STANDING_M && !in_goal_area(p.x, p.y) => (Presence::Seated, Some(h)),
        _ => (Presence::Court, h),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use hb_geometry::{Calibration, CourtGeometry, Pose, STATUS_OK};
    use hb_la::{V3, Vec3};

    use super::*;

    const C: Vec3 = [-2.0, -15.8, 4.4];

    /// A camera like the one at the test game: 1080p on the stands, looking at the court.
    fn geo() -> CourtGeometry {
        let intr =
            hb_camera::Intrinsics { f: 1763.0, cx: 960.0, cy: 540.0, k1: -0.3, k2: 0.09, width: 1920, height: 1080 };
        let d = [0.0, -2.0, 0.0].sub(C);
        let pan = d[0].atan2(d[1]).to_degrees();
        let tilt = d[2].atan2(d[0].hypot(d[1])).to_degrees();
        let r = hb_camera::matrix_from_pan_tilt_roll(pan, tilt, 0.0);
        let mut poses = HashMap::new();
        poses.insert(1, Pose { frame: 1, time_s: 0.0, r: Some(r), status: STATUS_OK.into(), inliers: 100 });
        CourtGeometry { calibration: Calibration { intr, c: C, ..Default::default() }, poses, ..Default::default() }
    }

    /// A person whose box runs from the image point of (x, y, z_low) up to (x, y, z_top),
    /// 0.5 m wide; its floor position is where the box bottom projects.
    fn person(g: &CourtGeometry, x: f64, y: f64, z_low: f64, z_top: f64) -> Person {
        let (b, ok1) = g.court_to_pixel(1, x, y, z_low);
        let (t, ok2) = g.court_to_pixel(1, x, y, z_top);
        assert!(ok1 && ok2);
        let half_w = (b[1] - t[1]) / 8.0;
        let y2 = b[1].min(1080.0);
        let (xy, ok) = g.pixel_to_court(1, b[0], y2);
        assert!(ok);
        Person {
            frame: 1,
            score: 0.9,
            x1: b[0] - half_w,
            y1: t[1],
            x2: b[0] + half_w,
            y2,
            x: xy[0],
            y: xy[1],
            edge: y2 >= 1077.0,
            ..Default::default()
        }
    }

    #[test]
    fn standing_player_is_on_court_with_body_height() {
        let g = geo();
        let (v, h) = presence(&g, &person(&g, 3.0, -4.0, 0.0, 1.8), 1080.0);
        assert_eq!(v, Presence::Court);
        assert!((h.unwrap() - 1.8).abs() < 0.05, "{h:?}");
    }

    #[test]
    fn seated_behind_table_is_rejected() {
        // Feet hidden by a table (box bottom at its edge, 0.75 m high) just outside the
        // near sideline: the foot point projects into the court.
        let g = geo();
        let p = person(&g, 1.0, -10.6, 0.75, 1.3);
        assert!(on_court(p.x, p.y, OFF_COURT_MARGIN), "projects into the court: y {}", p.y);
        assert_eq!(presence(&g, &p, 1080.0).0, Presence::Seated);
    }

    #[test]
    fn beyond_margin_is_outside() {
        let g = geo();
        assert_eq!(presence(&g, &person(&g, 0.0, 12.5, 0.0, 1.8), 1080.0).0, Presence::Outside);
    }

    #[test]
    fn goalkeeper_crouching_in_goal_area_stays() {
        let g = geo();
        assert_eq!(presence(&g, &person(&g, -18.5, 0.5, 0.0, 0.9), 1080.0).0, Presence::Court);
    }

    #[test]
    fn feet_below_image_judged_from_head() {
        // Person seated at the table with the image ending at the table: the box bottom
        // is the image border.
        let g = geo();
        let mut p = person(&g, 0.0, -11.5, 0.0, 1.3);
        if p.y2 < 1077.0 {
            // camera sees the floor there: cut the box at the image bottom artificially
            p.y2 = 1079.0;
            p.edge = true;
        }
        let (xy, _) = g.pixel_to_court(1, (p.x1 + p.x2) / 2.0, p.y2);
        (p.x, p.y) = (xy[0], xy[1]);
        assert_eq!(presence(&g, &p, 1080.0).0, Presence::Outside);
        // A standing player cut at the bottom stays.
        let mut q = person(&g, 0.0, -8.0, 0.0, 1.8);
        q.edge = true;
        assert_eq!(presence(&g, &q, 1080.0).0, Presence::Court);
    }
}
