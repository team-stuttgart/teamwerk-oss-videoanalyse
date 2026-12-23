//! The handball court model (IHF dimensions) in the court coordinate system.
//! Port of internal/court.
//!
//! Coordinate system (metres):
//!   - origin in the centre of the 40 x 20 m court,
//!   - x along the side lines, from -20 (left goal, as seen by the camera) to +20,
//!   - y along the centre line, positive away from the camera (-10 = near side line),
//!   - z up, court floor at z = 0.
//!
//! Lines are modelled by their centre line; the 5 cm line width is ignored.

use std::collections::HashMap;
use std::sync::LazyLock;

use hb_la::{V2, Vec2, Vec3};

pub const LENGTH: f64 = 40.0;
pub const WIDTH: f64 = 20.0;
pub const HALF_X: f64 = LENGTH / 2.0;
pub const HALF_Y: f64 = WIDTH / 2.0;
pub const GOAL_WIDTH: f64 = 3.0;
pub const GOAL_HEIGHT: f64 = 2.0;
pub const POST_Y: f64 = GOAL_WIDTH / 2.0;
pub const GOAL_AREA_RADIUS: f64 = 6.0;
pub const FREE_THROW_RADIUS: f64 = 9.0;
pub const SEVEN_M_DIST: f64 = 7.0;
pub const SEVEN_M_LENGTH: f64 = 1.0;
pub const FOUR_M_DIST: f64 = 4.0;
pub const SHORT_MARK_LENGTH: f64 = 0.15;
pub const SUBSTITUTION_DST: f64 = 4.5;
pub const DASH_LENGTH: f64 = 0.15;

/// Bench sides: the side line with the substitution zone (team benches), as seen by the
/// camera. It differs from game to game (match.json "bench_side"); the court markings and
/// catalogue points of the substitution lines exist at both side lines.
pub const BENCH_NEAR: &str = "nah";
pub const BENCH_FAR: &str = "fern";

/// The y of the side line on the bench side.
pub fn bench_y(side: &str) -> f64 {
    if side == BENCH_NEAR { -HALF_Y } else { HALF_Y }
}

/// Within margin of the substitution zone (side line between the two substitution lines,
/// 4.5 m either side of the centre line) on the given bench side.
pub fn in_substitution_zone(side: &str, x: f64, y: f64, margin: f64) -> bool {
    x.abs() < SUBSTITUTION_DST + margin && (y - bench_y(side)).abs() < margin
}

/// Distance of (x, y) to the substitution zone segment.
pub fn dist_to_substitution_zone(side: &str, x: f64, y: f64) -> f64 {
    let dx = (x.abs() - SUBSTITUTION_DST).max(0.0);
    dx.hypot(y - bench_y(side))
}

/// Side of the court as seen by the camera.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Side {
    pub name: &'static str,
    pub sign: f64,
}

/// Sides in a fixed order: left goal (x = -20), right goal (x = +20).
pub const SIDES: [Side; 2] = [Side { name: "links", sign: -1.0 }, Side { name: "rechts", sign: 1.0 }];

pub type Polyline = Vec<Vec3>;

/// A named group of court markings.
#[derive(Debug, Clone, PartialEq)]
pub struct LineGroup {
    pub name: &'static str,
    pub lines: Vec<Polyline>,
}

fn arc(cx: f64, cy: f64, r: f64, a0: f64, a1: f64) -> Vec<Vec2> {
    const STEP: f64 = 0.05;
    let n = 2i64.max(((a1 - a0).abs() * r / STEP).ceil() as i64 + 1) as usize;
    (0..n)
        .map(|i| {
            let a = a0 + (a1 - a0) * i as f64 / (n - 1) as f64;
            [cx + r * a.cos(), cy + r * a.sin()]
        })
        .collect()
}

/// The goal-area-shaped line (6 m / 9 m) for the goal at x = sx * 20: two quarter circles
/// around the posts joined by a straight 3 m segment. For radius 9 the arcs are clipped
/// at the side lines.
fn goal_area_line(sx: f64, radius: f64) -> Vec<Vec2> {
    let gx = sx * HALF_X;
    let mut a_lim = std::f64::consts::PI / 2.0;
    if radius > HALF_Y - POST_Y {
        a_lim = ((HALF_Y - POST_Y) / radius).asin();
    }
    // near ends at (r, -1.5) and far starts at (r, +1.5): appending them adds the
    // straight 3 m segment in between.
    let mut local = arc(0.0, -POST_Y, radius, -a_lim, 0.0);
    local.extend(arc(0.0, POST_Y, radius, 0.0, a_lim));
    local.iter().map(|p| [gx - sx * p[0], p[1]]).collect()
}

/// Splits a polyline into dashes of equal length with equal gaps.
fn dashed(poly: &[Vec2], dash: f64) -> Vec<Vec<Vec2>> {
    let mut s = vec![0.0; poly.len()];
    for i in 1..poly.len() {
        s[i] = s[i - 1] + poly[i].sub(poly[i - 1]).norm();
    }
    let total = s[s.len() - 1];
    let at = |t: f64| -> Vec2 {
        for i in 1..s.len() {
            if t <= s[i] {
                let mut f = 0.0;
                if s[i] > s[i - 1] {
                    f = (t - s[i - 1]) / (s[i] - s[i - 1]);
                }
                return poly[i - 1].add(poly[i].sub(poly[i - 1]).scale(f));
            }
        }
        poly[poly.len() - 1]
    };
    let mut out = Vec::new();
    let mut t = 0.0;
    while t < total - 1e-9 {
        let t1 = (t + dash).min(total);
        let mut d = vec![at(t)];
        for (i, &si) in s.iter().enumerate() {
            if si > t && si < t1 {
                d.push(poly[i]);
            }
        }
        d.push(at(t1));
        out.push(d);
        t += 2.0 * dash;
    }
    out
}

fn to3d(p: &[Vec2], z: f64) -> Polyline {
    p.iter().map(|q| [q[0], q[1], z]).collect()
}

fn seg(x0: f64, y0: f64, x1: f64, y1: f64) -> Polyline {
    vec![[x0, y0, 0.0], [x1, y1, 0.0]]
}

/// All court markings and goal frames as 3D polylines, grouped by name (in a fixed order).
pub fn lines() -> Vec<LineGroup> {
    let mut g = Vec::new();
    let mut add = |name: &'static str, lines: Vec<Polyline>| g.push(LineGroup { name, lines });
    add("seitenlinien", vec![seg(-HALF_X, -HALF_Y, HALF_X, -HALF_Y), seg(-HALF_X, HALF_Y, HALF_X, HALF_Y)]);
    let (mut goal_lines, mut area, mut free, mut seven, mut four, mut subst, mut frames) =
        (vec![], vec![], vec![], vec![], vec![], vec![], vec![]);
    for s in SIDES {
        let sx = s.sign;
        goal_lines.push(seg(sx * HALF_X, -HALF_Y, sx * HALF_X, HALF_Y));
        area.push(to3d(&goal_area_line(sx, GOAL_AREA_RADIUS), 0.0));
        for d in dashed(&goal_area_line(sx, FREE_THROW_RADIUS), DASH_LENGTH) {
            free.push(to3d(&d, 0.0));
        }
        let x7 = sx * (HALF_X - SEVEN_M_DIST);
        seven.push(seg(x7, -SEVEN_M_LENGTH / 2.0, x7, SEVEN_M_LENGTH / 2.0));
        let x4 = sx * (HALF_X - FOUR_M_DIST);
        four.push(seg(x4, -SHORT_MARK_LENGTH / 2.0, x4, SHORT_MARK_LENGTH / 2.0));
        for by in [-HALF_Y, HALF_Y] {
            // both side lines: the bench side varies
            subst.push(seg(sx * SUBSTITUTION_DST, by, sx * SUBSTITUTION_DST, by - SHORT_MARK_LENGTH.copysign(by)));
        }
        frames.push(goal_frame(s.name));
    }
    add("torlinien", goal_lines);
    add("mittellinie", vec![seg(0.0, -HALF_Y, 0.0, HALF_Y)]);
    add("torraumlinien", area);
    add("freiwurflinien", free);
    add("7m_linien", seven);
    add("4m_linien", four);
    add("auswechsellinien", subst);
    add("torrahmen", frames);
    g
}

/// One group of lines() (empty if unknown).
pub fn lines_by_name(name: &str) -> Vec<Polyline> {
    lines().into_iter().find(|g| g.name == name).map(|g| g.lines).unwrap_or_default()
}

/// The x coordinate of the goal line of "links" or "rechts".
pub fn goal_x(goal: &str) -> f64 {
    if goal == "links" { -HALF_X } else { HALF_X }
}

/// The goal frame (post, crossbar, post) of "links" or "rechts".
pub fn goal_frame(goal: &str) -> Polyline {
    let gx = goal_x(goal);
    vec![[gx, -POST_Y, 0.0], [gx, -POST_Y, GOAL_HEIGHT], [gx, POST_Y, GOAL_HEIGHT], [gx, POST_Y, 0.0]]
}

/// A court point of the catalogue.
#[derive(Debug, Clone, PartialEq)]
pub struct Point {
    pub name: String,
    pub label: String,
    pub xyz: Vec3,
}

impl Point {
    /// The court half: "links" (x < 0), "rechts" (x > 0) or "mitte" (on the centre line).
    pub fn half(&self) -> &'static str {
        let x = self.xyz[0];
        if x.abs() < 1e-9 {
            "mitte"
        } else if x < 0.0 {
            "links"
        } else {
            "rechts"
        }
    }
}

fn build_catalog() -> Vec<Point> {
    let mut pts = Vec::new();
    let near_far = [Side { name: "nah", sign: -1.0 }, Side { name: "fern", sign: 1.0 }];
    let mut add = |name: String, label: String, x: f64, y: f64, z: f64| pts.push(Point { name, label, xyz: [x, y, z] });
    for s in SIDES {
        for nf in near_far {
            add(
                format!("ecke_{}_{}", s.name, nf.name),
                format!("Ecke {} {}", s.name, nf.name),
                s.sign * HALF_X,
                nf.sign * HALF_Y,
                0.0,
            );
        }
    }
    for nf in near_far {
        add(
            format!("mitte_seitenlinie_{}", nf.name),
            format!("Mittellinie/Seitenlinie {}", nf.name),
            0.0,
            nf.sign * HALF_Y,
            0.0,
        );
    }
    // the centre of the court, on the centre line (marked in many halls)
    add("mittelpunkt".into(), "Spielfeldmittelpunkt".into(), 0.0, 0.0, 0.0);
    for s in SIDES {
        let gx = s.sign * HALF_X;
        for nf in near_far {
            for (ud, z) in [("unten", 0.0), ("oben", GOAL_HEIGHT)] {
                add(
                    format!("pfosten_{}_{}_{}", s.name, nf.name, ud),
                    format!("Torpfosten {} {} {}", s.name, nf.name, ud),
                    gx,
                    nf.sign * POST_Y,
                    z,
                );
            }
        }
        for nf in near_far {
            add(
                format!("torraum_{}_torlinie_{}", s.name, nf.name),
                format!("6m-Linie/Torlinie {} {}", s.name, nf.name),
                gx,
                nf.sign * (POST_Y + GOAL_AREA_RADIUS),
                0.0,
            );
        }
        let x7 = s.sign * (HALF_X - SEVEN_M_DIST);
        add(format!("7m_{}", s.name), format!("7m-Linie {} Mitte", s.name), x7, 0.0, 0.0);
        for nf in near_far {
            add(
                format!("7m_{}_{}", s.name, nf.name),
                format!("7m-Linie {} Ende {}", s.name, nf.name),
                x7,
                nf.sign * SEVEN_M_LENGTH / 2.0,
                0.0,
            );
        }
        add(format!("4m_{}", s.name), format!("4m-Linie {}", s.name), s.sign * (HALF_X - FOUR_M_DIST), 0.0, 0.0);
        // "auswechsel_links" (without side) is the far side: the name of older annotations
        add(
            format!("auswechsel_{}", s.name),
            format!("Auswechsellinie {} (an Seitenlinie fern)", s.name),
            s.sign * SUBSTITUTION_DST,
            HALF_Y,
            0.0,
        );
        add(
            format!("auswechsel_{}_nah", s.name),
            format!("Auswechsellinie {} (an Seitenlinie nah)", s.name),
            s.sign * SUBSTITUTION_DST,
            -HALF_Y,
            0.0,
        );
    }
    pts
}

/// All court points that can be assigned in `hb annotate`.
pub static CATALOG: LazyLock<Vec<Point>> = LazyLock::new(build_catalog);

/// CATALOG indexed by point name.
pub static CATALOG_BY_NAME: LazyLock<HashMap<String, Point>> =
    LazyLock::new(|| CATALOG.iter().map(|p| (p.name.clone(), p.clone())).collect());

/// Maps a point name to its position in CATALOG.
pub static CATALOG_INDEX: LazyLock<HashMap<String, usize>> =
    LazyLock::new(|| CATALOG.iter().enumerate().map(|(i, p)| (p.name.clone(), i)).collect());

/// Looks up a catalogue point by name.
pub fn by_name(name: &str) -> Option<&'static Point> {
    CATALOG_BY_NAME.get(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hb_la::V3;

    fn segment_dist(p: Vec2, a: Vec2, b: Vec2) -> f64 {
        let ab = b.sub(a);
        let t = 0f64.max(1f64.min(((p[0] - a[0]) * ab[0] + (p[1] - a[1]) * ab[1]) / (ab[0] * ab[0] + ab[1] * ab[1])));
        p.sub(a.add(ab.scale(t))).norm()
    }

    #[test]
    fn corners_posts_and_seven_m() {
        let want: [(&str, Vec3); 8] = [
            ("ecke_links_nah", [-20.0, -10.0, 0.0]),
            ("ecke_links_fern", [-20.0, 10.0, 0.0]),
            ("ecke_rechts_nah", [20.0, -10.0, 0.0]),
            ("ecke_rechts_fern", [20.0, 10.0, 0.0]),
            ("pfosten_links_nah_unten", [-20.0, -1.5, 0.0]),
            ("pfosten_links_fern_unten", [-20.0, 1.5, 0.0]),
            ("pfosten_rechts_nah_unten", [20.0, -1.5, 0.0]),
            ("pfosten_rechts_fern_unten", [20.0, 1.5, 0.0]),
        ];
        for (name, xyz) in want {
            assert_eq!(CATALOG_BY_NAME[name].xyz, xyz, "{name}");
        }
        let lines = lines_by_name("7m_linien");
        for (i, x) in [-13.0, 13.0].into_iter().enumerate() {
            let mid = lines[i][0].add(lines[i][1]).scale(0.5);
            assert!((mid[0] - x).abs() <= 1e-9 && mid[1].abs() <= 1e-9, "7m line {i} centre {mid:?}");
        }
    }

    #[test]
    fn goal_area_line_is_6m_from_goal() {
        for (i, line) in lines_by_name("torraumlinien").iter().enumerate() {
            let sx = SIDES[i].sign;
            for p in line {
                let d = segment_dist(p.xy(), [sx * 20.0, -1.5], [sx * 20.0, 1.5]);
                assert!((d - 6.0).abs() <= 1e-9, "distance {d}");
            }
            for p in [line[0], line[line.len() - 1]] {
                assert!((p[0].abs() - 20.0).abs() <= 1e-9 && (p[1].abs() - 7.5).abs() <= 1e-9, "end {p:?}");
            }
        }
    }

    #[test]
    fn free_throw_line_dashed_9m() {
        let dashes = lines_by_name("freiwurflinien");
        assert!(dashes.len() > 40, "{} dashes", dashes.len());
        for d in &dashes {
            let sx = 1f64.copysign(d[0][0]);
            for p in d {
                let dist = segment_dist(p.xy(), [sx * 20.0, -1.5], [sx * 20.0, 1.5]);
                assert!((dist - 9.0).abs() <= 1e-4 && p[1].abs() <= 10.0 + 1e-9, "point {p:?} at {dist} m");
            }
        }
    }

    #[test]
    fn goal_frames_3d() {
        for f in lines_by_name("torrahmen") {
            let (mut zmax, mut ymin, mut ymax) = (0f64, f64::INFINITY, f64::NEG_INFINITY);
            for p in &f {
                zmax = zmax.max(p[2]);
                ymin = ymin.min(p[1]);
                ymax = ymax.max(p[1]);
            }
            assert!(zmax == 2.0 && ymax - ymin == 3.0, "frame {f:?}");
        }
    }

    #[test]
    fn catalog_names_unique_and_inside_court() {
        assert_eq!(CATALOG_BY_NAME.len(), CATALOG.len(), "duplicate names");
        for p in CATALOG.iter() {
            let [x, y, z] = p.xyz;
            assert!(!(x < -20.0 || x > 20.0 || y < -10.0 || y > 10.0 || z < 0.0 || z > 2.0), "{} outside", p.name);
        }
        assert!(
            CATALOG_BY_NAME["pfosten_rechts_fern_oben"].xyz[2] == 2.0
                && CATALOG_BY_NAME["7m_links"].half() == "links"
                && CATALOG_BY_NAME["mitte_seitenlinie_nah"].half() == "mitte"
        );
        // 28 as in the Python version, plus the centre and the substitution lines at the
        // near side line
        assert_eq!(CATALOG.len(), 31, "catalogue points");
        assert!(
            CATALOG_BY_NAME["auswechsel_links"].xyz[1] == HALF_Y
                && CATALOG_BY_NAME["auswechsel_links_nah"].xyz[1] == -HALF_Y,
            "substitution lines: far keeps the old name, near is new"
        );
    }

    #[test]
    fn substitution_zone() {
        assert!(in_substitution_zone(BENCH_FAR, 3.0, HALF_Y - 0.5, 1.5));
        assert!(!in_substitution_zone(BENCH_NEAR, 3.0, HALF_Y - 0.5, 1.5));
        assert!(in_substitution_zone(BENCH_NEAR, -4.0, -HALF_Y + 1.0, 1.5));
        assert!(!in_substitution_zone(BENCH_NEAR, 8.0, -HALF_Y, 1.5));
        assert!((dist_to_substitution_zone(BENCH_NEAR, 7.5, -HALF_Y + 4.0) - 5.0).abs() < 1e-9);
    }
}
