//! Attack phases per team and game pauses: attacks from the line-up of the field players
//! (the defence stands closer to its goal than the attackers), pauses from jumps of the
//! offset video − game clock. Written to phases.json by `hb phases`. Port of
//! internal/phases.
//!
//! Go sums the field players of a sample in map order (random, last-bit differences in the
//! means); here in track order.

use std::collections::BTreeMap;

use hb_boardtime::ClockAnchor;
use hb_patterns::Loss;
use hb_tracks::Set;
use serde::{Deserialize, Serialize};

mod run;
pub use run::*;

// Labels of a sample.
pub const HOME: &str = "heim";
pub const GUEST: &str = "gast";
pub const MIDDLE: &str = "mitte";
/// too few players tracked
pub const NONE: &str = "";

/// x of the goals (court coordinates in metres, goals at ±20).
pub const GOAL_X: f64 = 20.0;

/// Config of the detection.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Config {
    /// sample spacing
    pub step_s: f64,
    /// centroid closer to the centre line than this: no attack side
    pub mid_m: f64,
    /// a new attacker counts after this long
    pub hold_s: f64,
    /// shorter attacks are dropped
    pub min_attack_s: f64,
    /// stretches without enough players longer than this end an attack
    pub max_gap_s: f64,
    /// field players per team needed for a label
    pub min_players: usize,
    /// attacks below this confidence are to be reviewed
    pub review_below: f64,
    /// longer attacks are to be reviewed (likely a missed change)
    pub max_attack_s: f64,
    /// offset growth between clock anchors that counts as a pause
    pub pause_jump_s: f64,
}

/// DefaultConfig as measured on the Leonberg run.
pub fn default_config() -> Config {
    Config {
        step_s: 0.5,
        mid_m: 4.0,
        hold_s: 3.0,
        min_attack_s: 4.0,
        max_gap_s: 10.0,
        min_players: 4,
        review_below: 0.75,
        max_attack_s: 90.0,
        pause_jump_s: 5.0,
    }
}

/// Sample is the state of play in [time_s, time_s+step).
#[derive(Debug, Clone, PartialEq)]
pub struct Sample {
    pub time_s: f64,
    /// heim | gast (attacker) | mitte | ""
    pub label: String,
    /// +1 keepers confirm the attacker, -1 contradict, 0 unknown
    pub keeper: i64,
    /// enough field players of both teams
    pub covered: bool,
    /// mean speed of the field players in m/s, NaN if unknown
    pub speed: f64,
}

/// Attack of one team.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Attack {
    pub seq: i64,
    pub side: String,
    pub start_s: f64,
    pub end_s: f64,
    pub confidence: f64,
    pub needs_review: bool,
    /// what ends the attack: "tor" / "7m_tor" (goal moment), "wechsel" (turnaround of all
    /// field players), "" (line-up of the players, as detected).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub end_source: String,
}

/// an attack end moves to a ball loss at most this much earlier.
pub const MAX_LOSS_SHIFT_S: f64 = 8.0;

/// AtLosses moves the change between two attacks of different teams back to the ball loss
/// of the first team (change ball-possession: the line-up reacts seconds after the ball is
/// lost) when the loss lies inside the attack, at most MAX_LOSS_SHIFT_S before its end.
/// Returns the number of attack ends moved.
pub fn at_losses(as_: &mut [Attack], losses: &[Loss]) -> i64 {
    let mut moved = 0;
    for i in 0..as_.len().saturating_sub(1) {
        let (a, n) = (&as_[i], &as_[i + 1]);
        if a.side == n.side || n.start_s != a.end_s {
            continue;
        }
        let mut best = None;
        for l in losses {
            if l.side == a.side && l.at_s > a.start_s && l.at_s < a.end_s && l.at_s >= a.end_s - MAX_LOSS_SHIFT_S {
                best = Some(l);
            }
        }
        let Some(best) = best else { continue };
        as_[i].end_s = round2(best.at_s);
        as_[i + 1].start_s = round2(best.at_s);
        as_[i].end_source = best.trigger.clone();
        moved += 1;
    }
    moved
}

/// Pause without play.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pause {
    pub start_s: f64,
    pub end_s: f64,
    /// anpfiff | uhr | teil (a part boundary, change video-parts: no length, but no
    /// attack runs across it)
    pub source: String,
    pub confidence: f64,
}

struct Acc {
    n: i64,
    sx: f64,
    t0: f64,
    x0: f64,
    y0: f64,
    t1: f64,
    x1: f64,
    y1: f64,
}

#[derive(Default)]
struct Bucket {
    /// field players by track
    players: BTreeMap<i64, Acc>,
    role: BTreeMap<i64, String>,
    keeper: BTreeMap<String, Vec<f64>>,
}

/// Samples aggregates the tracks into samples of step_s over [from_s, to_s).
pub fn samples(ts: &Set, from_s: f64, to_s: f64, cfg: &Config) -> Vec<Sample> {
    let n = ((to_s - from_s) / cfg.step_s).ceil() as i64;
    if n <= 0 {
        return Vec::new();
    }
    let n = n as usize;
    let mut bs: Vec<Bucket> = (0..n).map(|_| Bucket::default()).collect();
    for r in &ts.rows {
        let i = ((r.time_s - from_s) / cfg.step_s) as i64;
        if r.time_s < from_s || i >= n as i64 {
            continue;
        }
        let b = &mut bs[i as usize];
        match r.role.as_str() {
            HOME | GUEST => {
                let a = b.players.entry(r.track).or_insert_with(|| Acc {
                    n: 0,
                    sx: 0.0,
                    t0: r.time_s,
                    x0: r.xs,
                    y0: r.ys,
                    t1: 0.0,
                    x1: 0.0,
                    y1: 0.0,
                });
                b.role.entry(r.track).or_insert_with(|| r.role.clone());
                a.n += 1;
                a.sx += r.xs;
                a.t1 = r.time_s;
                a.x1 = r.xs;
                a.y1 = r.ys;
            }
            "tw_heim" | "tw_gast" => {
                b.keeper.entry(r.role[3..].to_string()).or_default().push(r.xs);
            }
            _ => {}
        }
    }
    let mut out = Vec::with_capacity(n);
    for (i, b) in bs.iter().enumerate() {
        let mut s = Sample { time_s: from_s + i as f64 * cfg.step_s, label: String::new(), keeper: 0, covered: false, speed: f64::NAN };
        let mut xs: BTreeMap<&str, Vec<f64>> = BTreeMap::new();
        let mut speed = Vec::new();
        for (tr, a) in &b.players {
            xs.entry(b.role[tr].as_str()).or_default().push(a.sx / a.n as f64);
            let dt = a.t1 - a.t0;
            if dt > 0.1 {
                speed.push(hb_gocompat::hypot(a.x1 - a.x0, a.y1 - a.y0) / dt);
            }
        }
        if !speed.is_empty() {
            s.speed = mean(&speed);
        }
        let empty = Vec::new();
        let (h, g) = (xs.get(HOME).unwrap_or(&empty), xs.get(GUEST).unwrap_or(&empty));
        s.covered = h.len() >= cfg.min_players && g.len() >= cfg.min_players;
        if s.covered {
            let (l, k) = label(h, g, &keeper_x(&b.keeper), cfg);
            s.label = l.into();
            s.keeper = k;
        }
        out.push(s);
    }
    out
}

fn keeper_x(k: &BTreeMap<String, Vec<f64>>) -> BTreeMap<String, f64> {
    k.iter().map(|(t, xs)| (t.clone(), mean(xs))).collect()
}

fn signbit(x: f64) -> bool {
    x.is_sign_negative()
}

/// label decides the attacker from the field players' x and checks it against the keepers.
fn label(home: &[f64], guest: &[f64], keepers: &BTreeMap<String, f64>, cfg: &Config) -> (&'static str, i64) {
    let all: Vec<f64> = home.iter().chain(guest).copied().collect();
    let m = mean(&all);
    if m.abs() < cfg.mid_m {
        return (MIDDLE, 0);
    }
    let gx = GOAL_X.copysign(m);
    let dist = |xs: &[f64]| {
        let mut d = 0.0;
        for x in xs {
            d += (gx - x).abs();
        }
        d / xs.len() as f64
    };
    // home defends this goal
    let attacker = if dist(home) < dist(guest) { GUEST } else { HOME };
    // Keeper check: the keeper standing at this goal belongs to the defence.
    let defender = match (keepers.get(HOME), keepers.get(GUEST)) {
        (Some(&kh), Some(&kg)) => {
            if (gx - kg).abs() < (gx - kh).abs() {
                GUEST
            } else {
                HOME
            }
        }
        (Some(&kh), None) => {
            if signbit(kh) == signbit(gx) {
                HOME
            } else {
                GUEST
            }
        }
        (None, Some(&kg)) => {
            if signbit(kg) == signbit(gx) {
                GUEST
            } else {
                HOME
            }
        }
        (None, None) => "",
    };
    if defender.is_empty() {
        (attacker, 0)
    } else if defender != attacker {
        (attacker, 1)
    } else {
        (attacker, -1)
    }
}

fn mean(xs: &[f64]) -> f64 {
    if xs.is_empty() {
        return f64::NAN;
    }
    let mut s = 0.0;
    for x in xs {
        s += x;
    }
    s / xs.len() as f64
}

/// run of equal labels over samples [a, b).
struct Run {
    label: String,
    a: usize,
    b: usize,
}

fn runs(labels: &[String]) -> Vec<Run> {
    let mut out: Vec<Run> = Vec::new();
    for (i, l) in labels.iter().enumerate() {
        if let Some(last) = out.last_mut()
            && last.label == *l
        {
            last.b = i + 1;
            continue;
        }
        out.push(Run { label: l.clone(), a: i, b: i + 1 });
    }
    out
}

const PAUSE_LABEL: &str = "pause";

/// Attacks turns the samples into attacks; samples inside pauses never belong to one.
pub fn attacks(ss: &[Sample], pauses: &[Pause], cfg: &Config) -> Vec<Attack> {
    if ss.is_empty() {
        return Vec::new();
    }
    let hold = (cfg.hold_s / cfg.step_s).round() as usize;
    let max_gap = (cfg.max_gap_s / cfg.step_s).round() as usize;
    let mut labels: Vec<String> = Vec::with_capacity(ss.len());
    for s in ss {
        let mut l = if s.label == NONE { MIDDLE.to_string() } else { s.label.clone() }; // a short tracking loss is like the middle
        for p in pauses {
            // a pause without length (part boundary) takes the sample whose step holds it, so no
            // sliver of an attack is left between that sample and the boundary
            let inside = if p.end_s > p.start_s {
                s.time_s >= p.start_s && s.time_s < p.end_s
            } else {
                s.time_s > p.start_s - cfg.step_s && s.time_s <= p.start_s
            };
            if inside {
                l = PAUSE_LABEL.into();
            }
        }
        labels.push(l);
    }
    // Long stretches without players end attacks like a pause.
    for r in runs(&raw_none(ss)) {
        if r.label == "x" && r.b - r.a > max_gap {
            for l in &mut labels[r.a..r.b] {
                *l = PAUSE_LABEL.into();
            }
        }
    }
    // Short excursions of one side are noise.
    for r in runs(&labels) {
        if (r.label == HOME || r.label == GUEST) && r.b - r.a < hold {
            for l in &mut labels[r.a..r.b] {
                *l = MIDDLE.into();
            }
        }
    }
    let end = |i: usize| if i >= ss.len() { ss[ss.len() - 1].time_s + cfg.step_s } else { ss[i].time_s };
    let mut out: Vec<Attack> = Vec::new();
    let rs = runs(&labels);
    let mut cur: Option<usize> = None; // index into out of the open attack
    for (k, r) in rs.iter().enumerate() {
        match r.label.as_str() {
            PAUSE_LABEL => cur = None,
            HOME | GUEST => {
                if let Some(c) = cur
                    && out[c].side == r.label
                {
                    out[c].end_s = end(r.b);
                    continue;
                }
                let mut start = end(r.a);
                if k > 0 && rs[k - 1].label == MIDDLE {
                    let gap = &rs[k - 1];
                    if let Some(c) = cur {
                        // split the middle stretch between the two attacks
                        start = (end(gap.a) + end(gap.b)) / 2.0;
                        out[c].end_s = start;
                    } else {
                        start = end(gap.a); // first attack after a pause starts at the kick-off
                    }
                }
                out.push(Attack { side: r.label.clone(), start_s: start, end_s: end(r.b), ..Default::default() });
                cur = Some(out.len() - 1);
            }
            MIDDLE => {
                if let Some(c) = cur {
                    // the middle belongs to the open attack until someone else attacks
                    let next = rs.get(k + 1).map(|r| r.label.as_str()).unwrap_or("");
                    if next == PAUSE_LABEL || next.is_empty() {
                        out[c].end_s = end(r.b);
                    }
                }
            }
            _ => {}
        }
    }
    let mut kept = Vec::new();
    for mut a in out {
        if a.end_s - a.start_s < cfg.min_attack_s {
            continue;
        }
        a.seq = kept.len() as i64 + 1;
        a.confidence = confidence(ss, &a);
        a.needs_review = a.confidence < cfg.review_below || a.end_s - a.start_s > cfg.max_attack_s;
        kept.push(a);
    }
    kept
}

fn raw_none(ss: &[Sample]) -> Vec<String> {
    ss.iter().map(|s| if s.label == NONE { "x".to_string() } else { String::new() }).collect()
}

/// confidence = keeper agreement × coverage over the samples of the attack.
fn confidence(ss: &[Sample], a: &Attack) -> f64 {
    let (mut n, mut covered, mut known, mut agree) = (0i64, 0i64, 0i64, 0i64);
    for s in ss {
        if s.time_s < a.start_s || s.time_s >= a.end_s {
            continue;
        }
        n += 1;
        if s.covered {
            covered += 1;
        }
        if s.label == a.side && s.keeper != 0 {
            known += 1;
            if s.keeper > 0 {
                agree += 1;
            }
        }
    }
    if n == 0 {
        return 0.0;
    }
    let k = if known > 0 { agree as f64 / known as f64 } else { 1.0 };
    round2(k * covered as f64 / n as f64)
}

pub(crate) fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// Pauses from consistent clock anchors: the time before the kick-off and stretches where
/// the offset video − game clock grows by more than pause_jump_s, placed where the players
/// move least (speed of the samples). Sorts `anchors` by video time like Go.
pub fn pauses(anchors: &mut [ClockAnchor], ss: &[Sample], from_s: f64, to_s: f64, cfg: &Config) -> Vec<Pause> {
    if anchors.is_empty() {
        return Vec::new();
    }
    hb_gocompat::sort::slice(anchors, |a, b| a.video_s < b.video_s);
    let mut out = Vec::new();
    let off = |a: &ClockAnchor| a.video_s - a.game_s as f64;
    let k = off(&anchors[0]);
    if k > from_s + cfg.step_s {
        out.push(Pause { start_s: from_s, end_s: k.min(to_s), source: "anpfiff".into(), confidence: 0.9 });
    }
    // Compare offsets of anchors at least 10 s apart (single anchors jitter by ±1 s).
    let mut last = anchors[0];
    for a in &anchors[1..] {
        if a.video_s - last.video_s < 10.0 {
            continue;
        }
        let d = off(a) - off(&last);
        if d > cfg.pause_jump_s {
            let s = quietest(ss, last.video_s, a.video_s, d, cfg.step_s);
            out.push(Pause { start_s: round2(s), end_s: round2(s + d), source: "uhr".into(), confidence: 0.6 });
        }
        last = *a;
    }
    out
}

/// quietest returns the start of the window of length d in [a, b] with the lowest mean speed.
fn quietest(ss: &[Sample], a: f64, b: f64, d: f64, step: f64) -> f64 {
    let (mut best, mut best_v) = (a, f64::INFINITY);
    let mut s = a;
    while s + d <= b + 1e-9 {
        let (mut sum, mut n) = (0.0, 0i64);
        for x in ss {
            if x.time_s >= s && x.time_s < s + d && !x.speed.is_nan() {
                sum += x.speed;
                n += 1;
            }
        }
        let v = if n > 0 { sum / n as f64 } else { f64::INFINITY };
        if v < best_v {
            best = s;
            best_v = v;
        }
        s += step;
    }
    best
}

/// Net is the length of [from_s, to_s) without the pauses.
pub fn net(pauses: &[Pause], from_s: f64, to_s: f64) -> f64 {
    let mut net = to_s - from_s;
    for p in pauses {
        net -= 0f64.max(p.end_s.min(to_s) - p.start_s.max(from_s));
    }
    net
}

#[cfg(test)]
mod tests;
