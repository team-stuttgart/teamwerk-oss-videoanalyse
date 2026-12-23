//! Alternating tracks: the tracker sometimes follows one person with two tracks that take
//! turns (a player half hidden behind a team mate gets one box, then two, then one). Under
//! the per-frame cap the two then take each other's place frame by frame, and the viewer
//! shows rings that appear and vanish. Two tracks of a role are one person when
//!
//!   - they hand over to each other at least once within ALT_GAP_S,
//!   - every handover is reachable at ALT_SPEED plus ALT_SLACK_M,
//!   - where both are measured in one frame they stand within ALT_SAME_M (a double box),
//!   - their numbers do not contradict each other.
//!
//! The longer track takes over the points of the shorter one (a measured point wins over
//! an estimated one in the same frame), its readings and numbers. Repeated until nothing
//! is left to merge, so chains of three tracks become one.

use std::collections::{BTreeSet, HashMap, HashSet};

use hb_mot::Point;

use crate::Track;

/// A handover: the next measured point of the other track within this time.
pub const ALT_GAP_S: f64 = 0.5;
/// Fastest run of a player (m/s) and slack (m) for a handover.
pub const ALT_SPEED: f64 = 9.0;
pub const ALT_SLACK_M: f64 = 1.0;
/// Both measured in one frame: the same person only this close.
pub const ALT_SAME_M: f64 = 1.0;
/// At most this many merge passes (chains).
const MAX_PASSES: usize = 8;

fn measured(p: &Point) -> bool {
    p.status == hb_mot::MEASURED
}

/// Pairs (a, b), a < b, of track indices that hand over to each other somewhere: a
/// measured run of one starts within ALT_GAP_S after the other's measured run ended.
fn candidates(ts: &[Track]) -> BTreeSet<(usize, usize)> {
    // measured points per frame: (track, time, x, y)
    let mut by_frame: HashMap<i64, Vec<(usize, f64, f64, f64)>> = HashMap::new();
    let mut present: HashSet<(usize, i64)> = HashSet::new();
    for (ti, t) in ts.iter().enumerate() {
        for p in t.points.iter().filter(|p| measured(p)) {
            by_frame.entry(p.frame).or_default().push((ti, p.time_s, p.x, p.y));
            present.insert((ti, p.frame));
        }
    }
    let mut out = BTreeSet::new();
    for (ti, t) in ts.iter().enumerate() {
        let mut last: Option<i64> = None;
        for p in t.points.iter().filter(|p| measured(p)) {
            let starts = last != Some(p.frame - 1);
            last = Some(p.frame);
            if !starts {
                continue;
            }
            // look back for a measured run of another track that ended just before
            let mut f = p.frame - 1;
            loop {
                let Some(ps) = by_frame.get(&f) else {
                    f -= 1;
                    if p.frame - f > 60 {
                        break;
                    }
                    continue;
                };
                if p.time_s - ps[0].1 > ALT_GAP_S + 1e-9 {
                    break;
                }
                for &(tj, tt, x, y) in ps {
                    if tj == ti || ts[tj].role != t.role || present.contains(&(tj, f + 1)) {
                        continue;
                    }
                    let dt = p.time_s - tt;
                    if (p.x - x).hypot(p.y - y) <= ALT_SPEED * dt + ALT_SLACK_M {
                        out.insert((ti.min(tj), ti.max(tj)));
                    }
                }
                f -= 1;
            }
        }
    }
    out
}

fn numbers(t: &Track) -> BTreeSet<i64> {
    t.point_number.iter().copied().filter(|&n| n > 0).collect()
}

/// Handovers within ALT_GAP_S between a and b, or None when they cannot be one person.
fn handovers(a: &Track, b: &Track) -> Option<usize> {
    let (na, nb) = (numbers(a), numbers(b));
    if !na.is_empty() && !nb.is_empty() && !na.is_subset(&nb) && !nb.is_subset(&na) {
        return None;
    }
    let span = |t: &Track| (t.points[0].time_s, t.points[t.points.len() - 1].time_s);
    let ((a0, a1), (b0, b1)) = (span(a), span(b));
    let (w0, w1) = (a0.max(b0) - ALT_GAP_S, a1.min(b1) + ALT_GAP_S);
    // measured points of both in the common window, by frame
    let mut pts: Vec<(i64, bool, &Point)> = a
        .points
        .iter()
        .map(|p| (p, false))
        .chain(b.points.iter().map(|p| (p, true)))
        .filter(|(p, _)| measured(p) && p.time_s >= w0 && p.time_s <= w1)
        .map(|(p, w)| (p.frame, w, p))
        .collect();
    pts.sort_by_key(|q| (q.0, q.1));
    let mut turns = 0;
    for q in pts.windows(2) {
        let ((f0, w0, p0), (f1, w1, p1)) = (q[0], q[1]);
        if w0 == w1 {
            continue;
        }
        let d = (p1.x - p0.x).hypot(p1.y - p0.y);
        if f0 == f1 {
            if d > ALT_SAME_M {
                return None;
            }
            continue;
        }
        let dt = p1.time_s - p0.time_s;
        if d > ALT_SPEED * dt + ALT_SLACK_M {
            return None;
        }
        turns += (dt <= ALT_GAP_S + 1e-9) as usize;
    }
    (turns > 0).then_some(turns)
}

/// Moves the points, numbers and readings of `b` into `a`.
fn absorb(a: &mut Track, b: Track) {
    let num = |t: &Track, i: usize| t.point_number.get(i).copied().unwrap_or(0);
    let mut by_frame: HashMap<i64, (Point, i64)> =
        a.points.iter().enumerate().map(|(i, p)| (p.frame, (*p, num(a, i)))).collect();
    for (i, p) in b.points.iter().enumerate() {
        let nb = num(&b, i);
        match by_frame.get_mut(&p.frame) {
            None => {
                by_frame.insert(p.frame, (*p, nb));
            }
            Some((q, n)) => {
                if measured(p) && !measured(q) {
                    *q = *p;
                }
                if *n == 0 {
                    *n = nb;
                }
            }
        }
    }
    let mut all: Vec<(Point, i64)> = by_frame.into_values().collect();
    all.sort_by_key(|(p, _)| p.frame);
    a.points = all.iter().map(|q| q.0).collect();
    a.point_number = all.iter().map(|q| q.1).collect();
    a.readings.extend(b.readings);
    a.readings.sort_by(|x, y| x.time_s.total_cmp(&y.time_s));
}

/// merge_alternating merges the tracks of one person that take turns (see the module);
/// returns the number of tracks merged away. `cuts` are the first frames of the video parts
/// after the first (change video-parts): tracks of different parts are never merged.
pub(crate) fn merge_alternating(ts: &mut Vec<Track>, cuts: &[i64]) -> usize {
    let part = |t: &Track| t.points.first().map_or(0, |p| cuts.iter().filter(|&&c| c <= p.frame).count());
    let mut merged = 0;
    for _ in 0..MAX_PASSES {
        for t in ts.iter_mut() {
            if t.point_number.len() != t.points.len() {
                t.point_number.resize(t.points.len(), 0);
            }
        }
        let mut pairs: Vec<(usize, usize, usize)> = candidates(ts)
            .into_iter()
            .filter(|&(i, j)| part(&ts[i]) == part(&ts[j]))
            .filter_map(|(i, j)| handovers(&ts[i], &ts[j]).map(|n| (n, i, j)))
            .collect();
        // most handovers first; each track once per pass
        pairs.sort_by(|x, y| y.0.cmp(&x.0).then((x.1, x.2).cmp(&(y.1, y.2))));
        let mut used: HashSet<usize> = HashSet::new();
        let mut gone: Vec<usize> = Vec::new();
        for (_, i, j) in pairs {
            if used.contains(&i) || used.contains(&j) {
                continue;
            }
            used.insert(i);
            used.insert(j);
            let (keep, drop) = if ts[i].points.len() >= ts[j].points.len() { (i, j) } else { (j, i) };
            let b = std::mem::take(&mut ts[drop]);
            absorb(&mut ts[keep], b);
            gone.push(drop);
        }
        if gone.is_empty() {
            break;
        }
        merged += gone.len();
        let gone: HashSet<usize> = gone.into_iter().collect();
        let mut k = 0;
        ts.retain(|_| {
            k += 1;
            !gone.contains(&(k - 1))
        });
    }
    merged
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A track of `role` with measured points at the given frames (25 fps) at x = x0 + 0.04·f.
    fn track(id: i64, role: &str, frames: &[i64], x0: f64, number: i64) -> Track {
        let points: Vec<Point> = frames
            .iter()
            .map(|&f| Point {
                frame: f,
                time_s: f as f64 / 25.0,
                x: x0 + 0.04 * f as f64,
                y: 0.0,
                status: hb_mot::MEASURED,
                obs_idx: 0,
            })
            .collect();
        Track { id, role: role.into(), point_number: vec![number; points.len()], points, ..Default::default() }
    }

    fn range(a: i64, b: i64) -> Vec<i64> {
        (a..b).collect()
    }

    #[test]
    fn alternating_tracks_become_one() {
        // tracks 1 and 2 take turns on one person: 1 in 0–9, 2 in 10–14, 1 in 15–29, 2 in 30–34
        let mut f1 = range(0, 10);
        f1.extend(range(15, 30));
        let mut f2 = range(10, 15);
        f2.extend(range(30, 35));
        // track 3: a chain partner of 1 later on (2 to 3 takes over at frame 35)
        let mut ts = vec![
            track(1, "gast", &f1, 0.0, 15),
            track(2, "gast", &f2, 0.0, 0),
            track(3, "gast", &range(35, 60), 0.0, 0),
            // a team mate 5 m away all the time: stays
            track(4, "gast", &range(0, 60), 5.0, 0),
            // the other team at the same spot: never merged
            track(5, "heim", &range(10, 15), 0.0, 0),
        ];
        assert_eq!(merge_alternating(&mut ts, &[]), 2);
        let ids: Vec<i64> = ts.iter().map(|t| t.id).collect();
        assert_eq!(ids, vec![1, 4, 5]);
        let t = &ts[0];
        assert_eq!(t.points.iter().map(|p| p.frame).collect::<Vec<_>>(), range(0, 60));
        // the merged points keep their own numbers (0), the rest of 1 keeps 15
        assert_eq!(t.point_number[0], 15);
        assert_eq!(t.point_number[12], 0);
    }

    #[test]
    fn different_numbers_or_far_handovers_stay_apart() {
        let mut ts = vec![track(1, "gast", &range(0, 10), 0.0, 7), track(2, "gast", &range(10, 20), 0.0, 9)];
        assert_eq!(merge_alternating(&mut ts, &[]), 0);
        // 6 m in 0.04 s is no handover
        let mut ts = vec![track(1, "gast", &range(0, 10), 0.0, 0), track(2, "gast", &range(10, 20), 6.0, 0)];
        assert_eq!(merge_alternating(&mut ts, &[]), 0);
        // both measured in the same frames 2 m apart: two persons
        let mut ts = vec![track(1, "gast", &range(0, 20), 0.0, 0), track(2, "gast", &range(5, 25), 2.0, 0)];
        assert_eq!(merge_alternating(&mut ts, &[]), 0);
    }

    #[test]
    fn no_merge_across_parts() {
        // the same alternation as above, but a new video part starts at frame 10
        let mut f1 = range(0, 10);
        f1.extend(range(15, 30));
        let mut f2 = range(10, 15);
        f2.extend(range(30, 35));
        let mut ts = vec![track(1, "heim", &range(0, 10), 0.0, 7), track(2, "heim", &range(10, 15), 0.0, 7)];
        assert_eq!(merge_alternating(&mut ts, &[10]), 0);
        let mut ts = vec![track(1, "heim", &range(0, 10), 0.0, 7), track(2, "heim", &range(10, 15), 0.0, 7)];
        assert_eq!(merge_alternating(&mut ts, &[]), 1);
        let _ = (f1, f2);
    }
}
