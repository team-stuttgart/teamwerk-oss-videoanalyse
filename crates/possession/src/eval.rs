//! Resolving the labels to the current tracks and scoring. Port of
//! internal/possession/eval.go.

use std::collections::{BTreeMap, HashMap};

use crate::gt::{FREE, HOLDER, Label, PAUSE, Person, UNCLEAR, holder_at, key, pt};

/// Truth is a labelled second resolved to the court: holder track and its floor position,
/// or the floor point under the clicked free ball. An unresolved holder has Track -1 and
/// NaN position, so no estimate matches it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Truth {
    pub time_s: f64,
    pub state: String,
    pub track: i64,
    pub x: f64,
    pub y: f64,
}

/// ResolveFrames is how far (frames) ResolveTruth looks for the clicked player when the
/// labelled frame has only a predicted position.
pub const RESOLVE_FRAMES: i64 = 2;

/// ResolveTruth maps the labels to the current tracks. A holder is the track at the click
/// (HolderAt, as in the labelling tool), not the stored track id: ids change with every
/// `hb players` run. people gives the persons of a frame, pos a track's floor position,
/// court the floor point of a pixel. It returns the truth and the number of holder labels
/// without a track at the click.
pub fn resolve_truth(
    labels: &BTreeMap<i64, Label>,
    people: &dyn Fn(i64) -> Vec<Person>,
    pos: &dyn Fn(i64, f64) -> Option<(f64, f64)>,
    court: &dyn Fn(i64, f64, f64) -> Option<(f64, f64)>,
) -> (Vec<Truth>, i64) {
    let mut out = Vec::new();
    let mut unresolved = 0;
    for l in labels.values() {
        let mut tr = Truth { time_s: l.time_s, state: l.state.clone(), ..Default::default() };
        if l.state == HOLDER {
            tr.track = -1;
            tr.x = f64::NAN;
            tr.y = f64::NAN;
            let click = pt(l.u.round() as i64, l.v.round() as i64);
            for i in 0..=2 * RESOLVE_FRAMES {
                let d = (i + 1) / 2 * (1 - 2 * (i % 2)); // 0, -1, 1, -2, 2 ...
                if let Some(track) = holder_at(&people(l.frame + d), click) {
                    tr.track = track;
                    if let Some((x, y)) = pos(track, l.time_s) {
                        tr.x = x;
                        tr.y = y;
                    }
                    break;
                }
            }
            if tr.track < 0 {
                unresolved += 1;
            }
        } else if l.state == FREE {
            if let Some((x, y)) = court(l.frame, l.u, l.v) {
                tr.x = x;
                tr.y = y;
            }
        }
        out.push(tr);
    }
    (out, unresolved)
}

/// Estimate is a variant's answer for one second.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Estimate {
    pub time_s: f64,
    /// Holder, Free or Pause
    pub state: String,
    pub track: i64,
    /// holder's or ball's floor position
    pub x: f64,
    pub y: f64,
}

/// Score of a variant against the ground truth.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Score {
    /// seconds of play (not pause/unclear)
    pub play: i64,
    /// of these answered right
    pub right: i64,
    /// seconds labelled pause
    pub pause_truth: i64,
    /// of these answered pause
    pub pause_found: i64,
    /// seconds of play answered pause
    pub false_pause: i64,
}

impl Score {
    /// Share of right seconds of play.
    pub fn share(&self) -> f64 {
        if self.play == 0 {
            return 0.0;
        }
        self.right as f64 / self.play as f64
    }
}

/// HolderTol and FreeTol: an answer is right if it names the labelled holder (same track
/// or within HolderTol of the holder's position, since tracks may be split) or, for a free
/// ball, lies within FreeTol of it.
pub const HOLDER_TOL: f64 = 1.5;
pub const FREE_TOL: f64 = 2.0;

/// Evaluate scores estimates (keyed by Key(time)) against the truth.
pub fn evaluate(truth: &[Truth], est: &HashMap<i64, Estimate>) -> Score {
    let mut s = Score::default();
    for t in truth {
        let e = est.get(&key(t.time_s));
        if t.state == UNCLEAR {
            continue;
        }
        if t.state == PAUSE {
            s.pause_truth += 1;
            if e.is_some_and(|e| e.state == PAUSE) {
                s.pause_found += 1;
            }
            continue;
        }
        s.play += 1;
        let Some(e) = e else { continue };
        if e.state == PAUSE {
            s.false_pause += 1;
            continue;
        }
        let d = (e.x - t.x).hypot(e.y - t.y);
        if t.state == HOLDER {
            if (e.state == HOLDER && e.track == t.track) || d <= HOLDER_TOL {
                s.right += 1;
            }
        } else if t.state == FREE && d <= FREE_TOL {
            s.right += 1;
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gt::rect;

    fn tr(time_s: f64, state: &str, track: i64, x: f64, y: f64) -> Truth {
        Truth { time_s, state: state.into(), track, x, y }
    }
    fn es(state: &str, track: i64, x: f64, y: f64) -> Estimate {
        Estimate { time_s: 0.0, state: state.into(), track, x, y }
    }

    #[test]
    fn evaluate_cases() {
        let truth = vec![
            tr(1.0, HOLDER, 7, 0.0, 0.0),  // right: same track
            tr(2.0, HOLDER, 7, 0.0, 0.0),  // right: other track id, same place
            tr(3.0, HOLDER, 7, 0.0, 0.0),  // wrong: other player 5 m away
            tr(4.0, FREE, 0, 10.0, 0.0),   // right: 1 m off
            tr(5.0, FREE, 0, 10.0, 0.0),   // wrong: 3 m off
            tr(6.0, UNCLEAR, 0, 0.0, 0.0), // not counted
            tr(7.0, PAUSE, 0, 0.0, 0.0),   // pause found
            tr(8.0, PAUSE, 0, 0.0, 0.0),   // pause missed
            tr(9.0, HOLDER, 3, 2.0, 2.0),  // answered pause: wrong
            tr(10.0, HOLDER, 3, 2.0, 2.0), // no answer: wrong
        ];
        let est: HashMap<i64, Estimate> = [
            (1, es(HOLDER, 7, 0.5, 0.0)),
            (2, es(HOLDER, 21, 1.0, 0.0)),
            (3, es(HOLDER, 9, 5.0, 0.0)),
            (4, es(FREE, 0, 11.0, 0.0)),
            (5, es(FREE, 0, 13.0, 0.0)),
            (6, es(HOLDER, 1, 0.0, 0.0)),
            (7, es(PAUSE, 0, 0.0, 0.0)),
            (8, es(HOLDER, 1, 0.0, 0.0)),
            (9, es(PAUSE, 0, 0.0, 0.0)),
        ]
        .into_iter()
        .collect();
        let got = evaluate(&truth, &est);
        let want = Score { play: 7, right: 3, pause_truth: 2, pause_found: 1, false_pause: 1 };
        assert_eq!(got, want);
        let s = got.share();
        assert!((0.428..=0.429).contains(&s), "share {s:.3}, want 3/7");
    }

    // The labelling stored track 7 at the click; a later `hb players` run renumbered the
    // player to 40 and gave 7 to someone 6 m away.
    #[test]
    fn resolve_truth_renumbered_tracks() {
        let people = |frame: i64| -> Vec<Person> {
            match frame {
                100 => vec![Person { track: 40, bbox: rect(100, 100, 130, 200) }, Person { track: 7, bbox: rect(400, 100, 430, 200) }],
                // labelled frame 200 has only predicted positions
                201 => vec![Person { track: 41, bbox: rect(100, 100, 130, 200) }],
                _ => vec![],
            }
        };
        let pos = |track: i64, _t: f64| -> Option<(f64, f64)> {
            Some((match track { 40 => 0.0, 7 => 6.0, 41 => 1.0, _ => 0.0 }, 0.0))
        };
        let court = |_f: i64, u: f64, _v: f64| -> Option<(f64, f64)> { Some((u / 100.0, 0.0)) };
        let lb = |time_s: f64, frame: i64, state: &str, track: i64, u: f64, v: f64| Label { time_s, frame, state: state.into(), track, u, v };
        let labels: BTreeMap<i64, Label> = [
            (1, lb(1.0, 100, HOLDER, 7, 115.0, 150.0)),
            (2, lb(2.0, 200, HOLDER, 7, 115.0, 150.0)),
            (3, lb(3.0, 300, HOLDER, 7, 115.0, 150.0)), // nobody there
            (4, lb(4.0, 100, FREE, 0, 900.0, 300.0)),
        ]
        .into_iter()
        .collect();
        let (truth, unresolved) = resolve_truth(&labels, &people, &pos, &court);
        let got: HashMap<i64, Truth> = truth.iter().map(|t| (t.time_s as i64, t.clone())).collect();
        assert!(
            got[&1].track == 40 && got[&1].x == 0.0 && got[&2].track == 41 && got[&2].x == 1.0 && got[&3].track == -1 && got[&4].x == 9.0,
            "truth {got:?}"
        );
        assert_eq!(unresolved, 1);
        let est: HashMap<i64, Estimate> = [
            (1, es(HOLDER, 40, 0.0, 0.0)),
            (2, es(HOLDER, 7, 6.0, 0.0)), // the stored id, now someone else
            (3, es(HOLDER, 7, 6.0, 0.0)),
            (4, es(FREE, 0, 9.5, 0.0)),
        ]
        .into_iter()
        .collect();
        let s = evaluate(&truth, &est);
        assert!(s.play == 4 && s.right == 2, "score {s:?}, want 2 of 4");
    }
}
