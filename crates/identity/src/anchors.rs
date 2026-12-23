//! Report anchors: a back number that the camera never sees (a wing on the far side shows
//! the front) can still be known from the match report. When the report names the scorer
//! of a goal and, in the seconds before the shot, that number is on no track while exactly
//! one field player of the team has no number, that player is the scorer: their track gets
//! confident readings of the number there, and the global assignment carries it on by
//! appearance.

use crate::Rosters;
use crate::numbers::{NReading, NResult, NTrack};

/// Anchor is a report event: team, back number and the time window in which the player
/// was on the court (e.g. the seconds before a goal).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Anchor {
    pub team: String,
    pub number: i64,
    pub from_s: f64,
    pub to_s: f64,
    /// for the report line, e.g. "Tor 00:59"
    pub what: String,
}

/// seconds before the shot
pub const ANCHOR_WINDOW_S: f64 = 3.0;
/// a candidate is on the court at least this share of the window
pub const ANCHOR_COVERAGE: f64 = 0.5;
/// ... and without number at least this share of its points there
pub const ANCHOR_UNKNOWN: f64 = 0.8;
/// one anchor reading per this many seconds
pub const ANCHOR_STEP_S: f64 = 0.5;
/// probability of an anchor reading
pub const ANCHOR_P: f64 = 0.99;

/// goal_anchor is the anchor of a goal by `number` of `team` shot at `shot_s`.
pub fn goal_anchor(team: &str, number: i64, shot_s: f64, what: &str) -> Anchor {
    Anchor { team: team.to_string(), number, from_s: shot_s - ANCHOR_WINDOW_S, to_s: shot_s, what: what.to_string() }
}

/// apply_anchors adds anchor readings to the tracks (see above), given the numbers of a
/// first assignment `res`. Returns one line per anchor saying what happened, and the number
/// of anchors applied.
pub fn apply_anchors(tracks: &mut [NTrack], res: &NResult, rosters: &Rosters, anchors: &[Anchor]) -> (Vec<String>, i64) {
    let mut notes = Vec::new();
    let mut applied = 0;
    for a in anchors {
        let mut note = |s: String| notes.push(format!("{} {} #{}: {}", a.what, a.team, a.number, s));
        if a.number <= 0 || rosters.get(&a.team).is_some_and(|r| !r.contains(&a.number)) {
            note("nicht im Kader".to_string());
            continue;
        }
        let mut seen = false;
        let mut cands: Vec<usize> = Vec::new(); // track indices
        let empty: Vec<i64> = Vec::new();
        for (ti, t) in tracks.iter().enumerate() {
            if t.team != a.team {
                continue;
            }
            let nums = res.point_number.get(&t.id).unwrap_or(&empty);
            let (mut inside, mut unknown) = (0i64, 0i64);
            let (mut first, mut last) = (f64::INFINITY, f64::NEG_INFINITY);
            for (i, p) in t.points.iter().enumerate() {
                if p.time_s < a.from_s || p.time_s > a.to_s {
                    continue;
                }
                inside += 1;
                first = go_min(first, p.time_s);
                last = go_max(last, p.time_s);
                if i < nums.len() && nums[i] == a.number {
                    seen = true;
                } else if i >= nums.len() || nums[i] == 0 {
                    unknown += 1;
                }
            }
            if inside > 0 && last - first >= ANCHOR_COVERAGE * (a.to_s - a.from_s) && unknown as f64 >= ANCHOR_UNKNOWN * inside as f64 {
                cands.push(ti);
            }
        }
        if seen {
            note("Nummer schon erkannt".to_string());
        } else if cands.len() != 1 {
            note(format!("{} Spieler ohne Nummer, kein Anker", cands.len()));
        } else {
            let t = &mut tracks[cands[0]];
            let (mut n, mut next) = (0, f64::NEG_INFINITY);
            let mut add = Vec::new();
            for p in &t.points {
                if p.time_s < a.from_s || p.time_s > a.to_s || p.time_s < next {
                    continue;
                }
                add.push(NReading { time_s: p.time_s, number: a.number, p: ANCHOR_P, anchor: true, hand: false });
                next = p.time_s + ANCHOR_STEP_S;
                n += 1;
            }
            t.readings.extend(add);
            applied += 1;
            note(format!("Weg {}, {} Anker-Lesungen", t.id, n));
        }
    }
    (notes, applied)
}

// math.Min / math.Max (no NaN in the times here; kept for symmetry with Go).
fn go_min(a: f64, b: f64) -> f64 {
    if a < b { a } else { b }
}

fn go_max(a: f64, b: f64) -> f64 {
    if a > b { a } else { b }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::numbers::NPoint;
    use crate::{GConfig, assign_global};
    use std::collections::{BTreeMap, BTreeSet, HashMap};

    /// still: a track of `team` standing at (x, y) from t0 to t1, 10 points per second.
    pub(crate) fn still(id: i64, team: &str, t0: f64, t1: f64, x: f64, y: f64) -> NTrack {
        let mut t = NTrack { id, team: team.to_string(), ..Default::default() };
        let mut k = 0;
        while t0 + k as f64 / 10.0 <= t1 + 1e-9 {
            t.points.push(NPoint { time_s: t0 + k as f64 / 10.0, x, y, emb: None });
            k += 1;
        }
        t
    }

    /// numbered: result with the same number on all points of each track (0 = none).
    fn numbered(ts: &[NTrack], nums: &HashMap<i64, i64>) -> NResult {
        let mut r = NResult::default();
        for t in ts {
            r.point_number.insert(t.id, vec![nums.get(&t.id).copied().unwrap_or(0); t.points.len()]);
        }
        r
    }

    fn roster() -> Rosters {
        BTreeMap::from([("gast".to_string(), BTreeSet::from([73, 38, 54]))])
    }

    #[test]
    fn apply_anchors_cases() {
        let base = || {
            vec![
                still(1, "gast", 0.0, 10.0, -15.0, 5.0),  // no number: the scorer
                still(2, "gast", 0.0, 10.0, -10.0, 0.0),  // #38
                still(3, "gast", 0.0, 10.0, -12.0, -3.0), // #54
                still(4, "heim", 0.0, 10.0, -16.0, 4.0),  // other team, no number
                still(5, "gast", 9.5, 10.0, 0.0, 0.0),    // no number, but only 0.5 s in the window
            ]
        };
        let nums = HashMap::from([(2, 38), (3, 54)]);
        let anchor = goal_anchor("gast", 73, 8.0, "Tor 00:59");

        let mut ts = base();
        let r = numbered(&ts, &nums);
        let (notes, n) = apply_anchors(&mut ts, &r, &roster(), std::slice::from_ref(&anchor));
        assert!(
            n == 1 && ts[0].readings.len() == 7 && ts[0].readings[0].number == 73 && notes[0].contains("Weg 1"),
            "applied {n}, readings {:?}, notes {notes:?}",
            ts[0].readings
        );
        for r in &ts[0].readings {
            assert!(r.time_s >= 5.0 - 1e-9 && r.time_s <= 8.0 + 1e-9, "reading at {:.2} outside the window", r.time_s);
        }

        // two players without number: no anchor
        let mut ts = base();
        let r = numbered(&ts, &HashMap::from([(2, 38)]));
        let (_, n) = apply_anchors(&mut ts, &r, &roster(), std::slice::from_ref(&anchor));
        assert!(n == 0 && ts[0].readings.len() + ts[2].readings.len() == 0, "anchored with two candidates");

        // number already on a track: no anchor
        let mut ts = base();
        let r = numbered(&ts, &HashMap::from([(2, 38), (3, 73)]));
        let (notes, n) = apply_anchors(&mut ts, &r, &roster(), std::slice::from_ref(&anchor));
        assert!(n == 0 && notes[0].contains("schon erkannt"), "anchored although seen: {notes:?}");

        // not in the squad
        let mut ts = base();
        let r = numbered(&ts, &nums);
        let (notes, n) = apply_anchors(&mut ts, &r, &roster(), &[goal_anchor("gast", 7, 8.0, "Tor")]);
        assert!(n == 0 && notes[0].contains("Kader"), "anchored a number outside the squad: {notes:?}");
    }

    #[test]
    fn anchor_spreads_by_appearance() {
        // Track 1 (anchored) and track 9 later look alike; track 9 has no reading. After
        // the anchor the global assignment gives 73 to both.
        let mk = |id: i64, t0: f64, t1: f64, x: f64, e: Vec<f32>| {
            let mut tr = still(id, "gast", t0, t1, x, 0.0);
            for p in tr.points.iter_mut() {
                p.emb = Some(e.clone());
            }
            tr
        };
        let mut ts = vec![
            mk(1, 0.0, 10.0, -15.0, vec![1.0, 0.0, 0.0]),
            mk(2, 0.0, 30.0, -5.0, vec![0.0, 1.0, 0.0]),
            mk(9, 20.0, 30.0, -12.0, vec![1.0, 0.05, 0.0]),
            mk(3, 0.0, 30.0, 5.0, vec![0.0, 0.0, 1.0]),
            mk(10, 12.0, 30.0, -18.0, vec![0.3, 0.6, 0.6]), // unlike anyone: must not become 73
        ];
        for (id, n) in [(2, 38), (3, 54)] {
            for t in ts.iter_mut() {
                if t.id == id {
                    let mut s = 1.0;
                    while s < 30.0 {
                        t.readings.push(NReading { time_s: s, number: n, p: 0.95, ..Default::default() });
                        s += 2.0;
                    }
                }
            }
        }
        let cfg = GConfig::default();
        let ir = assign_global(&ts, &roster(), &cfg);
        assert!(
            ir.point_number[&1][0] == 0 && ir.point_number[&9][0] == 0,
            "number without anchor: {} {}",
            ir.point_number[&1][0],
            ir.point_number[&9][0]
        );
        let (_, n) = apply_anchors(&mut ts, &ir, &roster(), &[goal_anchor("gast", 73, 8.0, "Tor")]);
        assert_eq!(n, 1, "no anchor");
        let ir = assign_global(&ts, &roster(), &cfg);
        assert!(
            ir.point_number[&1][50] == 73 && ir.point_number[&9][50] == 73,
            "after anchor: track 1 #{}, track 9 #{}",
            ir.point_number[&1][50],
            ir.point_number[&9][50]
        );
        assert_ne!(ir.point_number[&10][100], 73, "anchor number given to an unlike track");
    }
}
