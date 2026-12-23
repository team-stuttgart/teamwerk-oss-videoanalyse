//! Finds the ball's path over time among all SAM 3.1 detections of each frame
//! (ball_sam3_all.csv from `hb ball-sam3`). SAM alone takes the strongest detection per
//! frame, and that is a spare ball, a head or a light as often as the ball: in three
//! hand-labelled Leonberg scenes the ball was among the detections in 169 of 238 frames but
//! the strongest in 84. A Viterbi search over the detections of every sample plus "not
//! visible" picks the path that is likely detection by detection and moves like a ball:
//! near the last place, without abrupt turns, not lying still for seconds (a spare ball).
//! Measured on those scenes: 89 of 238 right with 23 wrong picks, against 69 with 35 for the
//! strongest detection from 0.5 on. No OpenCV. Port of internal/balltrack.

use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;

use anyhow::Result;

/// Cand is one detection.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Cand {
    pub frame: i64,
    pub t: f64,
    pub u: f64,
    pub v: f64,
    pub score: f64,
    /// floor point below it, NaN unknown
    pub x: f64,
    pub y: f64,
    cost: f64,
}

impl Cand {
    pub fn new(frame: i64, t: f64, u: f64, v: f64, score: f64, x: f64, y: f64) -> Cand {
        Cand { frame, t, u, v, score, x, y, cost: 0.0 }
    }
}

/// Params of the search, tuned coarsely on the labelled scenes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Params {
    /// strongest detections of a sample taken into account
    pub top: usize,
    /// a sample without the ball
    pub none_cost: f64,
    /// the ball found again after none
    pub reacquire: f64,
    /// the ball lost
    pub lose: f64,
    /// movement between samples costs (d/SigmaPx)²/2
    pub sigma_px: f64,
    /// no move further than this per 0.1 s
    pub gate_px: f64,
    /// second order: departure from the straight continuation
    pub sigma_acc_px: f64,
    pub acc_weight: f64,
    // A detection at the same floor spot (StillM) over StillSpanS within ±StillWinS (from
    // StillScore on) lies still: a spare ball or a bag; it costs StillCost more.
    pub still_m: f64,
    pub still_span_s: f64,
    pub still_win_s: f64,
    pub still_score: f64,
    pub still_cost: f64,
    /// a detection this close in time belongs to a sample
    pub match_s: f64,
}

impl Default for Params {
    fn default() -> Self {
        Params {
            top: 12,
            none_cost: 2.0,
            reacquire: 1.0,
            lose: 1.0,
            sigma_px: 40.0,
            gate_px: 140.0,
            sigma_acc_px: 30.0,
            acc_weight: 1.0,
            still_m: 0.6,
            still_span_s: 3.0,
            still_win_s: 6.0,
            still_score: 0.15,
            still_cost: 3.0,
            match_s: 0.07,
        }
    }
}

pub fn default_params() -> Params {
    Params::default()
}

/// ReadAll reads ball_sam3_all.csv, sorted by time.
pub fn read_all(path: impl AsRef<Path>) -> Result<Vec<Cand>> {
    let f = fs::File::open(path)?;
    let recs = hb_gocompat::csv::Reader::new(std::io::BufReader::new(f)).read_all()?;
    if recs.is_empty() {
        return Ok(Vec::new());
    }
    let mut col: HashMap<&str, usize> = HashMap::new();
    for (i, h) in recs[0].iter().enumerate() {
        col.insert(h.as_str(), i);
    }
    // Go: a missing column maps to index 0
    let idx = |k: &str| col.get(k).copied().unwrap_or(0);
    let num = |r: &Vec<String>, k: &str| r[idx(k)].parse::<f64>().unwrap_or(f64::NAN);
    let mut out: Vec<Cand> = Vec::new();
    for r in &recs[1..] {
        let fr = r[idx("frame")].parse::<i64>().unwrap_or(0);
        out.push(Cand::new(fr, num(r, "time_s"), num(r, "u"), num(r, "v"), num(r, "score"), num(r, "x"), num(r, "y")));
    }
    out.sort_by(|a, b| if a.t < b.t { Ordering::Less } else if b.t < a.t { Ordering::Greater } else { Ordering::Equal });
    Ok(out)
}

/// Path returns per sample time the detection on the ball's path, or None where the ball
/// is not visible. all: the detections sorted by time (read_all).
pub fn path(all: &[Cand], times: &[f64], p: Params) -> Vec<Option<Cand>> {
    if times.is_empty() {
        return Vec::new();
    }
    // The detections of each sample: those of the nearest checked frame within MatchS.
    let lo = all.partition_point(|c| !(c.t >= times[0] - p.still_win_s));
    let hi = all.partition_point(|c| !(c.t > times[times.len() - 1] + p.still_win_s));
    let window = &all[lo..hi.max(lo)];
    let mut states: Vec<Vec<Cand>> = vec![Vec::new(); times.len()];
    for (k, &t) in times.iter().enumerate() {
        let i = window.partition_point(|c| !(c.t >= t - p.match_s));
        let mut best: Option<usize> = None;
        let mut j = i;
        while j < window.len() && window[j].t <= t + p.match_s {
            if best.is_none_or(|b| (window[j].t - t).abs() < (window[b].t - t).abs()) {
                best = Some(j);
            }
            j += 1;
        }
        let Some(best) = best else { continue };
        let mut cs: Vec<Cand> = Vec::new();
        let mut j = i;
        while j < window.len() && window[j].t <= t + p.match_s {
            if window[j].frame == window[best].frame {
                cs.push(window[j]);
            }
            j += 1;
        }
        cs.sort_by(|a, b| if a.score > b.score { Ordering::Less } else if b.score > a.score { Ordering::Greater } else { Ordering::Equal });
        cs.truncate(p.top);
        for c in cs.iter_mut() {
            c.cost = -(c.score.max(1e-3)).ln();
            if lying_still(c, window, &p) {
                c.cost += p.still_cost;
            }
        }
        states[k] = cs;
    }
    viterbi(&states, &p)
}

fn lying_still(c: &Cand, window: &[Cand], p: &Params) -> bool {
    if c.x.is_nan() {
        return false;
    }
    let (mut first, mut last) = (f64::INFINITY, f64::NEG_INFINITY);
    for o in window {
        if (o.t - c.t).abs() > p.still_win_s || o.score < p.still_score || o.x.is_nan() || (o.x - c.x).hypot(o.y - c.y) > p.still_m {
            continue;
        }
        first = first.min(o.t);
        last = last.max(o.t);
    }
    last - first >= p.still_span_s
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Key {
    i: i64,
    j: i64,
}

#[derive(Clone, Copy)]
struct Entry {
    cost: f64,
    from: Key,
}

/// viterbi: second order, the state of a sample is (detection now, detection before), -1
/// for "not visible". Go iterates the previous layer as a map (random order), so exact
/// cost ties are resolved arbitrarily there; here the lowest key wins.
fn viterbi(states: &[Vec<Cand>], p: &Params) -> Vec<Option<Cand>> {
    let n = states.len();
    let emit = |k: usize, i: i64| -> f64 { if i < 0 { p.none_cost } else { states[k][i as usize].cost } };
    let step = |a: &Cand, b: &Cand| -> f64 {
        let d = (a.u - b.u).hypot(a.v - b.v);
        if d > p.gate_px {
            return f64::INFINITY;
        }
        (d / p.sigma_px) * (d / p.sigma_px) / 2.0
    };
    let idx = |k: usize| -> Vec<i64> {
        let mut out = vec![-1];
        out.extend(0..states[k].len() as i64);
        out
    };
    let mut layers: Vec<BTreeMap<Key, Entry>> = vec![BTreeMap::new(); n];
    for i in idx(0) {
        layers[0].insert(Key { i, j: -1 }, Entry { cost: emit(0, i), from: Key { i: -1, j: -1 } });
    }
    for k in 1..n {
        let (before, rest) = layers.split_at_mut(k);
        let prev_layer = &before[k - 1];
        let cur_layer = &mut rest[0];
        for i in idx(k) {
            let e = emit(k, i);
            for (&prev, pe) in prev_layer {
                let (j, h) = (prev.i, prev.j);
                let t = if i < 0 && j < 0 {
                    0.0
                } else if i < 0 {
                    p.lose
                } else if j < 0 {
                    p.reacquire
                } else {
                    let a = &states[k - 1][j as usize];
                    let b = &states[k][i as usize];
                    let mut t = step(a, b);
                    if !(t.is_infinite() && t > 0.0) && h >= 0 && k >= 2 && p.acc_weight > 0.0 {
                        let o = &states[k - 2][h as usize];
                        let (pu, pv) = (2.0 * a.u - o.u, 2.0 * a.v - o.v);
                        let acc = (b.u - pu).hypot(b.v - pv);
                        t = p.acc_weight * ((acc / p.sigma_acc_px) * (acc / p.sigma_acc_px) / 2.0).min(3.0) + 0.3 * t;
                    }
                    t
                };
                let tot = pe.cost + t + e;
                let key = Key { i, j };
                match cur_layer.get(&key) {
                    Some(cur) if !(tot < cur.cost) => {}
                    _ => {
                        cur_layer.insert(key, Entry { cost: tot, from: prev });
                    }
                }
            }
        }
    }
    let mut best = Key { i: 0, j: 0 };
    let mut bc = f64::INFINITY;
    for (st, e) in &layers[n - 1] {
        if e.cost < bc || e.cost == bc && (st.i < best.i || st.i == best.i && st.j < best.j) {
            best = *st;
            bc = e.cost;
        }
    }
    let mut out = vec![None; n];
    for k in (0..n).rev() {
        if best.i >= 0 {
            out[k] = Some(states[k][best.i as usize]);
        }
        // Go: a missing key yields the zero entry (from = {0, 0})
        best = layers[k].get(&best).map(|e| e.from).unwrap_or(Key { i: 0, j: 0 });
    }
    out
}

#[cfg(test)]
mod tests;
