//! The geometry of a shot: release position on the floor and the point in the goal.
//! Port of internal/shotgeo.

use hb_camera::Intrinsics;
use hb_court::{GOAL_HEIGHT, HALF_X, POST_Y};
use hb_la::{Mat3, V3, Vec3};

pub const PLAUSIBLE_OUTSIDE_M: f64 = 0.3;

/// The point where the ball crosses a goal plane.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GoalHit {
    /// "links" (x = -20) or "rechts" (x = +20)
    pub goal: String,
    /// width from the shooter's left post, 0..3 m
    pub b: f64,
    /// height above the floor, 0..2 m
    pub h: f64,
    /// distance outside the goal frame (0 inside)
    pub outside_m: f64,
}

impl GoalHit {
    pub fn plausible(&self) -> bool {
        self.outside_m <= PLAUSIBLE_OUTSIDE_M
    }

    /// The point in court coordinates (inverse of the width convention).
    pub fn court_point(&self) -> Vec3 {
        if self.goal == "links" {
            return [-HALF_X, POST_Y - self.b, self.h];
        }
        [HALF_X, self.b - POST_Y, self.h]
    }
}

/// Maps court (y, z) in a goal plane to (b, h) as seen by the shooter.
///
/// Left goal: the shooter looks along -x, his left post is at y = +1.5.
/// Right goal: he looks along +x, his left post is at y = -1.5.
pub fn goal_coords(goal: &str, y: f64, z: f64) -> (f64, f64) {
    if goal == "links" {
        return (POST_Y - y, z);
    }
    (y + POST_Y, z)
}

/// The distance of (b, h) outside the goal frame.
pub fn outside_distance(b: f64, h: f64) -> f64 {
    let db = 0f64.max((-b).max(b - 2.0 * POST_Y));
    let dh = 0f64.max((-h).max(h - GOAL_HEIGHT));
    db.hypot(dh)
}

/// CornerFromGoal maps a point in the goal (b from the shooter's left post 0–3 m, h 0–2 m) to
/// 1–9 like a numeric keypad: 7 8 9 top, 4 5 6 middle, 1 2 3 bottom.
pub fn corner_from_goal(b: f64, h: f64) -> i64 {
    // Go int() truncates toward zero
    let third = |v: f64, size: f64| ((v / (size / 3.0)) as i64).clamp(0, 2);
    1 + third(b, 2.0 * POST_Y) + 3 * third(h, GOAL_HEIGHT)
}

/// Intersects the viewing ray of a ball click with both goal planes and takes the goal
/// whose intersection lies in front of the camera and closest to the goal frame.
pub fn goal_hit_for(intr: &Intrinsics, c: Vec3, r: &Mat3, u: f64, v: f64) -> Option<GoalHit> {
    let d = hb_camera::pixel_to_world_ray(intr, r, [u, v]);
    let mut best: Option<GoalHit> = None;
    for goal in ["links", "rechts"] {
        let gx = hb_court::goal_x(goal);
        if d[0].abs() < 1e-12 {
            continue;
        }
        let t = (gx - c[0]) / d[0];
        if t <= 0.0 {
            continue;
        }
        let p = c.add(d.scale(t));
        let (b, h) = goal_coords(goal, p[1], p[2]);
        let hit = GoalHit { goal: goal.to_string(), b, h, outside_m: outside_distance(b, h) };
        if best.as_ref().is_none_or(|bst| hit.outside_m < bst.outside_m) {
            best = Some(hit);
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    use hb_la::{M3, V3};

    const INTR: Intrinsics = Intrinsics { f: 900.0, cx: 640.0, cy: 360.0, k1: -0.12, k2: 0.03, width: 1280, height: 720 };
    const CAM_C: Vec3 = [1.5, -17.0, 6.0];

    fn look_at(c: Vec3, target: Vec3) -> Mat3 {
        let d = target.sub(c);
        let pan = d[0].atan2(d[1]) * 180.0 / std::f64::consts::PI;
        let tilt = d[2].atan2(d[0].hypot(d[1])) * 180.0 / std::f64::consts::PI;
        hb_camera::matrix_from_pan_tilt_roll(pan, tilt, 0.0)
    }

    fn click(r: &Mat3, x: Vec3) -> (f64, f64) {
        let (uv, ok) = hb_camera::project(&INTR, CAM_C, r, x);
        assert!(ok, "{x:?} not visible");
        (uv[0], uv[1])
    }

    #[test]
    fn goal_points_roundtrip() {
        for (goal, gx) in [("links", -20.0), ("rechts", 20.0)] {
            let r = look_at(CAM_C, [gx * 0.9, 0.0, 1.0]);
            let sgn = if goal == "links" { -1.0 } else { 1.0 };
            for (b, h) in [(0.0, 0.0), (3.0, 0.0), (0.0, 2.0), (3.0, 2.0), (1.5, 1.0), (2.8, 1.9)] {
                let y = -sgn * 1.5 + sgn * b;
                let (u, v) = click(&r, [gx, y, h]);
                let hit = goal_hit_for(&INTR, CAM_C, &r, u, v);
                let ok = hit.as_ref().is_some_and(|hit| {
                    hit.goal == goal && (hit.b - b).abs() <= 0.01 && (hit.h - h).abs() <= 0.01 && hit.plausible()
                });
                assert!(ok, "{goal} b={b} h={h}: {hit:?}");
                let hit = hit.unwrap();
                assert!(hit.court_point().sub([gx, y, h]).norm() <= 0.02, "court point {:?}", hit.court_point());
            }
        }
    }

    #[test]
    fn top_right_corner_from_shooter_view_left_goal() {
        // Left goal: shooter looks towards -x; his right is -y (near post), top right corner = (-20, -1.5, 2).
        let r = look_at(CAM_C, [-18.0, 0.0, 1.0]);
        let (u, v) = click(&r, [-20.0, -1.45, 1.95]);
        let hit = goal_hit_for(&INTR, CAM_C, &r, u, v).unwrap_or_default();
        assert!(hit.b > 2.9 && hit.h > 1.9, "{hit:?}");
    }

    #[test]
    fn point_beside_post_is_implausible() {
        let r = look_at(CAM_C, [18.0, 0.0, 1.0]);
        let (u, v) = click(&r, [20.0, 2.0, 1.0]);
        let hit = goal_hit_for(&INTR, CAM_C, &r, u, v).unwrap_or_default();
        assert!(hit.goal == "rechts" && (hit.outside_m - 0.5).abs() <= 0.01 && !hit.plausible(), "{hit:?}");
    }

    #[test]
    fn release_position_and_failed_frame() {
        use hb_geometry::{Calibration, CourtGeometry, Pose, STATUS_FAILED, STATUS_OK};
        let r = look_at(CAM_C, [-13.0, 0.0, 0.0]);
        let geo = CourtGeometry {
            calibration: Calibration {
                intr: INTR,
                c: CAM_C,
                pano_to_court: hb_la::identity(),
                median_residual_px: 0.5,
                ..Default::default()
            },
            poses: [
                (10, Pose { frame: 10, time_s: 1.0, r: Some(r), status: STATUS_OK.into(), inliers: 100 }),
                (11, Pose { frame: 11, time_s: 1.03, r: None, status: STATUS_FAILED.into(), inliers: 0 }),
            ]
            .into_iter()
            .collect(),
            segments: Vec::new(),
        };
        let (u, v) = click(&r, [-13.0, 0.0, 0.0]);
        let (xy, ok) = geo.pixel_to_court(10, u, v);
        assert!(ok && (xy[0] + 13.0).abs() <= 1e-3 && xy[1].abs() <= 1e-3, "{xy:?} {ok}");
        assert!(!geo.pixel_to_court(11, u, v).1, "failed frame has a position");
        let _ = r.t();
    }
}
