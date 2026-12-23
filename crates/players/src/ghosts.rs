//! Ghosts: tracks that are no player on the court (ghosts.go).
//!
//!   - A person does not appear for a fraction of a second: a track shorter than
//!     GHOST_MAX_S is dropped unless it bridges two other tracks (a player briefly hidden
//!     at a crossing, whose track broke there). It is dropped even then when it lies on
//!     another person (a second box on the same person).
//!   - Officials at the sideline: a track that stands at or beyond the sideline nearly all
//!     the time and hardly moves is no field player (coaches wear dark shirts like a team).
//!     Next to the benches (|x| up to BENCH_MAX_X, where no wing stands) this already
//!     holds from BENCH_Y and BENCH_MIN_S: coaches stand right at the line, partly on it.
//!   - Estimated positions (filled gaps) on empty floor, or on another player: in a
//!     frame where the detector found people, a position whose image point lies in no
//!     person box is nobody (a hidden player hides behind someone), and one on another
//!     player's measured position is a second path of that player.

use std::collections::HashMap;

use hb_mot::Point;
use hb_teams as teams;

use crate::{Track, go_hypot, go_min};

/// shorter tracks are checked
pub const GHOST_MAX_S: f64 = 1.5;
/// median distance to another person below this: duplicate
pub const GHOST_DUP_M: f64 = 0.8;
/// a bridge starts/ends this close to another track's end/start
pub const BRIDGE_MAX_GAP_S: f64 = 1.5;
/// ... and reachable at this speed (m/s) ...
pub const BRIDGE_SPEED: f64 = 9.0;
/// ... plus this slack
pub const BRIDGE_SLACK_M: f64 = 1.5;
/// |y| from here on: at or beyond the sideline (court half width 10 m)
pub const SIDELINE_Y: f64 = 9.3;
pub const SIDELINE_SHARE: f64 = 0.9;
pub const SIDELINE_MIN_S: f64 = 5.0;
/// p10–p90 extent along the sideline
pub const SIDELINE_SPAN_XM: f64 = 4.0;
/// p10–p90 extent across
pub const SIDELINE_SPAN_YM: f64 = 1.0;
/// next to the benches: |y| from here on counts as standing at the line ...
pub const BENCH_Y: f64 = 8.5;
/// ... for tracks whose median |x| is at most this (coaching zone, not the wings) ...
pub const BENCH_MAX_X: f64 = 9.0;
/// ... and at least this long
pub const BENCH_MIN_S: f64 = 3.0;
/// estimated foot points further than this (pixels) from every person box are ghosts ...
pub const GHOST_PX: f64 = 12.0;
/// ... in frames with at least this many detections (not in motion blur of camera pans)
pub const GHOST_MIN_DETS: usize = 6;
/// estimated positions in gaps shorter than this (seconds) are kept as they are
pub const GHOST_MIN_GAP_S: f64 = 0.5;
/// estimated positions this close to another track's measured one are a second path
pub const INTERP_DUP_M: f64 = 0.6;
/// a number missing shorter than this between equal numbers is held
pub const NUMBER_GAP_S: f64 = 1.0;

/// GhostCounts says how many tracks were dropped for which reason.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GhostCounts {
    pub short: i64,
    pub duplicate: i64,
    pub sideline: i64,
}

fn span(t: &Track) -> f64 {
    if t.points.is_empty() {
        return 0.0;
    }
    t.points[t.points.len() - 1].time_s - t.points[0].time_s
}

/// drop_ghosts removes ghost tracks (see above) from ts.
pub(crate) fn drop_ghosts(ts: Vec<Track>) -> (Vec<Track>, GhostCounts) {
    let mut c = GhostCounts::default();
    let mut by_frame: HashMap<i64, Vec<usize>> = HashMap::new();
    let mut pos: Vec<HashMap<i64, [f64; 2]>> = Vec::with_capacity(ts.len());
    for (ti, t) in ts.iter().enumerate() {
        let mut m = HashMap::new();
        for p in &t.points {
            by_frame.entry(p.frame).or_default().push(ti);
            m.insert(p.frame, [p.x, p.y]);
        }
        pos.push(m);
    }
    let mut keep = vec![false; ts.len()];
    for (ti, t) in ts.iter().enumerate() {
        if span(t) < GHOST_MAX_S && duplicate(ti, &ts, &by_frame, &pos) {
            c.duplicate += 1;
        } else if span(t) < GHOST_MAX_S && !bridges(ti, &ts) {
            c.short += 1;
        } else if sideline(t) {
            c.sideline += 1;
        } else {
            keep[ti] = true;
        }
    }
    let kept = ts.into_iter().zip(keep).filter(|(_, k)| *k).map(|(t, _)| t).collect();
    (kept, c)
}

/// duplicate: the median distance to the nearest other person over the track is below
/// GHOST_DUP_M.
fn duplicate(ti: usize, ts: &[Track], by_frame: &HashMap<i64, Vec<usize>>, pos: &[HashMap<i64, [f64; 2]>]) -> bool {
    let mut d: Vec<f64> = Vec::new();
    for p in &ts[ti].points {
        let mut best = f64::INFINITY;
        for &o in by_frame.get(&p.frame).map(|v| v.as_slice()).unwrap_or(&[]) {
            if o != ti {
                let q = pos[o][&p.frame];
                best = go_min(best, go_hypot(q[0] - p.x, q[1] - p.y));
            }
        }
        d.push(best);
    }
    if d.is_empty() {
        return false;
    }
    sort_float64s(&mut d);
    d[d.len() / 2] < GHOST_DUP_M
}

/// sort.Float64s (no NaN here).
fn sort_float64s(v: &mut [f64]) {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
}

/// reach: whether b can follow a (time gap 0..BRIDGE_MAX_GAP_S, distance reachable).
fn reach(a: &Point, b: &Point) -> bool {
    let dt = b.time_s - a.time_s;
    // Go on arm64 fuses BridgeSpeed*dt+BridgeSlackM.
    dt >= 0.0 && dt <= BRIDGE_MAX_GAP_S && go_hypot(b.x - a.x, b.y - a.y) <= BRIDGE_SPEED.mul_add(dt, BRIDGE_SLACK_M)
}

/// bridges: another track ends just before t starts and another starts just after t ends.
fn bridges(ti: usize, ts: &[Track]) -> bool {
    let t = &ts[ti];
    let (first, last) = (&t.points[0], &t.points[t.points.len() - 1]);
    let (mut before, mut after) = (false, false);
    for (oi, o) in ts.iter().enumerate() {
        if oi == ti || o.points.is_empty() {
            continue;
        }
        before = before || reach(&o.points[o.points.len() - 1], first);
        after = after || reach(last, &o.points[0]);
    }
    before && after
}

fn quantile(v: &[f64], q: f64) -> f64 {
    let mut s = v.to_vec();
    sort_float64s(&mut s);
    s[(q * (s.len() - 1) as f64) as usize]
}

/// sideline: a field player or unknown person, at least SIDELINE_MIN_S long, nearly always
/// at or beyond the sideline, standing (referees run along the sideline, keepers stay in
/// goal).
fn sideline(t: &Track) -> bool {
    if t.role == teams::REFEREE || t.role == teams::GK_HOME || t.role == teams::GK_GUEST || span(t) < SIDELINE_MIN_S {
        return false;
    }
    let (mut xs, mut ys) = (Vec::new(), Vec::new());
    let mut out = 0;
    for p in &t.points {
        xs.push(p.x);
        ys.push(p.y);
        if p.y.abs() >= SIDELINE_Y {
            out += 1;
        }
    }
    let standing = quantile(&xs, 0.9) - quantile(&xs, 0.1) < SIDELINE_SPAN_XM
        && quantile(&ys, 0.9) - quantile(&ys, 0.1) < SIDELINE_SPAN_YM;
    if out as f64 >= SIDELINE_SHARE * t.points.len() as f64 && standing {
        return true;
    }
    // Next to the benches: from BENCH_Y on.
    let near = t.points.iter().filter(|p| p.y.abs() >= BENCH_Y).count();
    let ax: Vec<f64> = xs.iter().map(|x| x.abs()).collect();
    standing && near as f64 >= SIDELINE_SHARE * t.points.len() as f64 && quantile(&ax, 0.5) <= BENCH_MAX_X
}

/// drop_ghost_points removes estimated (interpolated) points that lie on empty floor or
/// on another track's measured position (see the module doc). Returns the counts.
pub(crate) fn drop_ghost_points(
    ts: &mut [Track],
    geo: &hb_geometry::CourtGeometry,
    people: &HashMap<i64, Vec<hb_detections::Person>>,
) -> (i64, i64) {
    // Measured positions per frame: (track index, x, y).
    let mut meas: HashMap<i64, Vec<(usize, f64, f64)>> = HashMap::new();
    for (ti, t) in ts.iter().enumerate() {
        for p in &t.points {
            if p.status == hb_mot::MEASURED {
                meas.entry(p.frame).or_default().push((ti, p.x, p.y));
            }
        }
    }
    let (mut ghosts, mut dups) = (0, 0);
    let empty = Vec::new();
    // Verdict of one estimated point: 1 on another player, 2 on empty floor, 0 fine,
    // None not judgeable (too few detections in the frame, e.g. a camera pan).
    let judge = |ti: usize, p: &Point| -> Option<u8> {
        let on_other = meas
            .get(&p.frame)
            .is_some_and(|ms| ms.iter().any(|&(o, x, y)| o != ti && (x - p.x).hypot(y - p.y) < INTERP_DUP_M));
        if on_other {
            return Some(1);
        }
        let dets = people.get(&p.frame).unwrap_or(&empty);
        if dets.len() < GHOST_MIN_DETS {
            return None;
        }
        let (uv, ok) = geo.court_to_pixel(p.frame, p.x, p.y, 0.0);
        Some(if ok && hb_detections::box_distance(dets, uv[0], uv[1]) > GHOST_PX { 2 } else { 0 })
    };
    for (ti, t) in ts.iter_mut().enumerate() {
        // Each gap (run of estimated points between measured ones) is kept or dropped as
        // a whole: dropping single points of it would make the player blink. Short gaps
        // (the detector missed a visible player for a moment) are filled reliably and
        // always kept; longer ones go when most of their judged points lie on empty floor
        // or on another player.
        let n = t.points.len();
        let mut keep = vec![true; n];
        let mut i = 0;
        while i < n {
            if t.points[i].status == hb_mot::MEASURED {
                i += 1;
                continue;
            }
            let mut j = i;
            while j < n && t.points[j].status != hb_mot::MEASURED {
                j += 1;
            }
            let a = if i > 0 { t.points[i - 1].time_s } else { t.points[i].time_s };
            let b = if j < n { t.points[j].time_s } else { t.points[j - 1].time_s };
            if b - a >= GHOST_MIN_GAP_S {
                let (mut judged, mut on_other, mut empty_floor) = (0, 0, 0);
                for p in &t.points[i..j] {
                    match judge(ti, p) {
                        Some(1) => on_other += 1,
                        Some(2) => empty_floor += 1,
                        Some(_) => {}
                        None => continue,
                    }
                    judged += 1;
                }
                if judged > 0 && 2 * (on_other + empty_floor) > judged {
                    keep[i..j].fill(false);
                    if on_other >= empty_floor {
                        dups += (j - i) as i64;
                    } else {
                        ghosts += (j - i) as i64;
                    }
                }
            }
            i = j;
        }
        let mut k = keep.iter();
        t.points.retain(|_| *k.next().unwrap());
    }
    (ghosts, dups)
}

/// fill_number_gaps gives points without number inside a track the number of both
/// neighbours when it is the same and the gap is shorter than max_s: a number does not
/// vanish and come back on the same person. Returns the number of points filled.
pub(crate) fn fill_number_gaps(t: &mut Track, max_s: f64) -> i64 {
    let mut n = 0;
    let pn = &mut t.point_number;
    let mut i = 0;
    while i < pn.len() {
        if pn[i] != 0 {
            i += 1;
            continue;
        }
        let mut j = i;
        while j < pn.len() && pn[j] == 0 {
            j += 1;
        }
        if i > 0 && j < pn.len() && pn[i - 1] == pn[j] && t.points[j].time_s - t.points[i - 1].time_s < max_s {
            for k in i..j {
                pn[k] = pn[j];
                n += 1;
            }
        }
        i = j;
    }
    n
}

/// An estimated piece without a number shorter than this (seconds) is dropped after the
/// cap: a ring that appears for a moment where nobody was seen.
pub const SHORT_ESTIMATE_S: f64 = 0.5;

/// drop_short_estimates removes runs of consecutive frames of a track that are shorter
/// than min_s, only estimated and without a number; returns the positions removed.
pub(crate) fn drop_short_estimates(ts: &mut [Track], min_s: f64) -> i64 {
    let mut n = 0;
    for t in ts.iter_mut() {
        let len = t.points.len();
        let mut keep = vec![true; len];
        let mut a = 0;
        for i in 1..=len {
            if i < len && t.points[i].frame == t.points[i - 1].frame + 1 {
                continue;
            }
            let piece = a..i;
            a = i;
            let short = t.points[piece.end - 1].time_s - t.points[piece.start].time_s < min_s - 1e-9;
            let estimated = t.points[piece.clone()].iter().all(|p| p.status != hb_mot::MEASURED);
            let anonymous = piece.clone().all(|k| t.point_number.get(k).copied().unwrap_or(0) == 0);
            if short && estimated && anonymous {
                for k in piece {
                    keep[k] = false;
                    n += 1;
                }
            }
        }
        if keep.iter().all(|&k| k) {
            continue;
        }
        let mut k = keep.iter();
        t.points.retain(|_| *k.next().unwrap());
        if !t.point_number.is_empty() {
            let mut k = keep.iter();
            t.point_number.retain(|_| *k.next().unwrap());
        }
        if !t.smooth.is_empty() {
            let mut k = keep.iter();
            t.smooth.retain(|_| *k.next().unwrap());
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    /// track builds a track at 30 fps from t0 for dur seconds, moving from (x0,y0) by
    /// (vx,vy) m/s.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn track(id: i64, role: &str, t0: f64, dur: f64, x0: f64, y0: f64, vx: f64, vy: f64) -> Track {
        let mut t = Track { id, role: role.to_string(), ..Default::default() };
        let mut i = 0;
        while i as f64 / 30.0 <= dur + 1e-9 {
            let dt = i as f64 / 30.0;
            let f = ((t0 + dt) * 30.0 + 0.5) as i64;
            t.points.push(Point {
                frame: f,
                time_s: t0 + dt,
                x: x0 + vx * dt,
                y: y0 + vy * dt,
                status: hb_mot::MEASURED,
                obs_idx: 0,
            });
            i += 1;
        }
        t
    }

    #[test]
    fn drop_ghosts_cases() {
        let ts = vec![
            track(1, "heim", 0.0, 10.0, 0.0, 0.0, 1.0, 0.0),      // a player
            track(2, "heim", 3.0, 0.5, 3.3, 0.2, 1.0, 0.0),       // second box on player 1
            track(3, "gast", 5.0, 0.4, -8.0, -5.0, 0.0, 0.0),     // flash, nobody before or after
            track(4, "gast", 0.0, 4.0, -5.0, 2.0, 1.0, 0.0),      // player, track breaks at 4 s ...
            track(5, "gast", 4.5, 0.8, -0.5, 2.0, 1.0, 0.0),      // ... hidden piece: bridge, kept
            track(6, "gast", 5.8, 4.0, 0.8, 2.0, 1.0, 0.0),       // ... continues
            track(7, "gast", 0.0, 20.0, 3.0, 10.4, 0.05, 0.0),    // coach at the sideline
            track(8, "schiri", 0.0, 20.0, -3.0, 10.2, 0.05, 0.0), // referee standing at the sideline
            track(9, "heim", 0.0, 20.0, 5.0, 9.6, 0.8, 0.0),      // wing running along the sideline
            track(10, "gast", 30.0, 15.0, 3.8, -9.0, 0.05, 0.0),  // coach just inside the line by the bench
            track(11, "heim", 30.0, 15.0, 15.0, -9.0, 0.05, 0.0), // wing waiting in the corner
        ];
        let (kept, c) = drop_ghosts(ts);
        let got: Vec<i64> = kept.iter().map(|t| t.id).collect();
        assert_eq!(got, vec![1, 4, 5, 6, 8, 9, 11]);
        assert_eq!(c, GhostCounts { short: 1, duplicate: 1, sideline: 2 });
    }

    #[test]
    fn drop_ghost_points_cases() {
        use hb_geometry::{Calibration, CourtGeometry, Pose, STATUS_OK};
        let c: [f64; 3] = [-2.0, -15.8, 4.4];
        let intr =
            hb_camera::Intrinsics { f: 1763.0, cx: 960.0, cy: 540.0, k1: 0.0, k2: 0.0, width: 1920, height: 1080 };
        let d: [f64; 3] = [2.0 - c[0], 2.0 - c[1], -c[2]];
        let r = hb_camera::matrix_from_pan_tilt_roll(
            d[0].atan2(d[1]).to_degrees(),
            d[2].atan2(d[0].hypot(d[1])).to_degrees(),
            0.0,
        );
        let mut poses = HashMap::new();
        poses.insert(10, Pose { frame: 10, time_s: 1.0, r: Some(r), status: STATUS_OK.into(), inliers: 100 });
        let geo = CourtGeometry { calibration: Calibration { intr, c, ..Default::default() }, poses, ..Default::default() };
        // Person boxes around court points (x, y) in frame 10.
        let boxed = |x: f64, y: f64| {
            let (b, _) = geo.court_to_pixel(10, x, y, 0.0);
            hb_detections::Person {
                frame: 10,
                x1: b[0] - 20.0,
                y1: b[1] - 150.0,
                x2: b[0] + 20.0,
                y2: b[1],
                x,
                y,
                ..Default::default()
            }
        };
        let mut people = HashMap::new();
        people.insert(10, (0..6).map(|i| boxed(-8.0 + 2.0 * i as f64, 5.0)).collect::<Vec<_>>());
        let pt = |x: f64, y: f64, status: &'static str| Point { frame: 10, time_s: 1.0, x, y, status, obs_idx: -1 };
        // An estimated point in frame 10 inside a gap from t0 to t1 (measured ends elsewhere).
        let gap = |x: f64, y: f64, t0: f64, t1: f64| {
            vec![
                Point { frame: 1, time_s: t0, ..pt(x, y, hb_mot::MEASURED) },
                pt(x, y, hb_mot::INTERPOLATED),
                Point { frame: 99, time_s: t1, ..pt(x, y, hb_mot::MEASURED) },
            ]
        };
        let mut ts = vec![
            Track { id: 1, points: vec![pt(-8.0, 5.0, hb_mot::MEASURED)], ..Default::default() },
            Track { id: 2, points: gap(-8.2, 5.1, 0.0, 2.0), ..Default::default() }, // on player 1
            Track { id: 3, points: gap(0.0, -3.0, 0.0, 2.0), ..Default::default() }, // empty floor
            Track { id: 4, points: gap(-2.0, 5.3, 0.0, 2.0), ..Default::default() }, // hidden at a box
            Track { id: 5, points: gap(0.0, -3.0, 0.9, 1.1), ..Default::default() }, // empty floor, short gap: kept
        ];
        assert_eq!(drop_ghost_points(&mut ts, &geo, &people), (1, 1));
        let left: Vec<usize> = ts.iter().map(|t| t.points.len()).collect();
        assert_eq!(left, vec![1, 2, 2, 3, 3]);
        // Too few detections (camera pan): nothing is judged as empty floor.
        people.get_mut(&10).unwrap().truncate(3);
        let mut ts = vec![Track { id: 3, points: gap(0.0, -3.0, 0.0, 2.0), ..Default::default() }];
        assert_eq!(drop_ghost_points(&mut ts, &geo, &people), (0, 0));
    }

    #[test]
    fn drop_short_estimates_cases() {
        let mut tr = track(1, "gast", 0.0, 2.0, 0.0, 0.0, 1.0, 0.0);
        // frames 0..=60 at 30 fps; 20..=25 estimated with a gap before and after
        tr.points.retain(|p| p.frame < 19 || (20..=25).contains(&p.frame) || p.frame > 27);
        for p in tr.points.iter_mut().filter(|p| (20..=25).contains(&p.frame)) {
            p.status = hb_mot::INTERPOLATED;
        }
        tr.point_number = vec![0; tr.points.len()];
        let mut ts = vec![tr.clone()];
        assert_eq!(drop_short_estimates(&mut ts, SHORT_ESTIMATE_S), 6);
        assert!(ts[0].points.iter().all(|p| p.status == hb_mot::MEASURED));
        // with a number it stays
        let mut tr2 = tr;
        let i = tr2.points.iter().position(|p| p.frame == 22).unwrap();
        tr2.point_number[i] = 8;
        let mut ts = vec![tr2];
        assert_eq!(drop_short_estimates(&mut ts, SHORT_ESTIMATE_S), 0);
    }

    #[test]
    fn fill_number_gaps_cases() {
        let mut tr = track(1, "heim", 0.0, 3.0, 0.0, 0.0, 1.0, 0.0);
        tr.point_number = vec![0; tr.points.len()];
        let set = |tr: &mut Track, a: f64, b: f64, n: i64| {
            for i in 0..tr.points.len() {
                let t = tr.points[i].time_s;
                if t >= a - 1e-9 && t < b - 1e-9 {
                    tr.point_number[i] = n;
                }
            }
        };
        set(&mut tr, 0.0, 1.0, 8);
        set(&mut tr, 1.5, 2.0, 8); // gap 1.0–1.5 s between 8 and 8: held
        set(&mut tr, 2.5, 3.1, 7); // gap 2.0–2.5 s between 8 and 7: stays empty
        assert_eq!(fill_number_gaps(&mut tr, 1.0), 15);
        for (i, p) in tr.points.iter().enumerate() {
            let want = if p.time_s >= 2.0 - 1e-9 && p.time_s < 2.5 - 1e-9 {
                0
            } else if p.time_s >= 2.5 - 1e-9 {
                7
            } else {
                8
            };
            assert_eq!(tr.point_number[i], want, "t={:.2}", p.time_s);
        }
    }
}
