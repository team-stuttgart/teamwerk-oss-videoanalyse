//! Retreat after a ball loss (change retreat): how fast the team that lost the ball gets back
//! into its own half, and which numbered players are still seen in the opponent half long
//! after. The camera follows the ball, so only what is seen counts: a player out of the
//! picture is never called late.

use std::collections::{BTreeMap, HashMap};

use hb_tracks::Set;

use super::{Attack, Sample, round1, samples};

pub const KIND_RETREAT: &str = "rueckzug";
/// Triggers of a ball loss.
pub const TRIGGER_GOAL: &str = "tor";
pub const TRIGGER_SEVEN: &str = "7m_tor";
pub const TRIGGER_CHANGE: &str = "wechsel";

/// measured this long after the loss
pub const RETREAT_WINDOW_S: f64 = 12.0;
/// the turnaround starts at most this long before the phase change
pub const TURN_SEARCH_S: f64 = 12.0;
/// ... or this long after it
pub const TURN_AFTER_S: f64 = 2.0;
/// m/s of the centroid of all field players towards the losing team's half
pub const TURN_SPEED: f64 = 1.2;
/// a turnaround run ends below this
pub const TURN_STOP_SPEED: f64 = 0.3;
/// the run must still go on this long before the phase change
pub const TURN_HOLD_S: f64 = 1.0;
/// the speed is measured over this time, centred
pub const TURN_SPEED_OVER_S: f64 = 1.0;
/// a goal up to this long after the attack ends is its end
pub const GOAL_NEAR_PHASE_S: f64 = 3.0;
/// fewer players in the opponent half at the loss: nothing to measure
pub const RETREAT_MIN_AHEAD: i64 = 2;
/// the team time needs at least this many visible players ...
pub const RETREAT_TEAM_MIN: i64 = 4;
/// ... of whom at most this many in the opponent half
pub const RETREAT_TEAM_MAX: i64 = 1;
/// a player still seen in the opponent half this long after is late
pub const RETREAT_LATE_S: f64 = 6.0;
/// fewer than RETREAT_TEAM_MIN visible this long before: team time not measurable
pub const RETREAT_BLIND_S: f64 = 2.0;

/// Loss is a ball loss of team side at at_s.
#[derive(Debug, Clone, PartialEq)]
pub struct Loss {
    pub side: String,
    pub at_s: f64,
    pub trigger: String,
}

/// LatePlayer is a numbered player last seen in the opponent half seen_s after the loss.
#[derive(Debug, Clone, PartialEq)]
pub struct LatePlayer {
    pub number: i64,
    pub seen_s: f64,
}

/// Retreat is the measurement of one ball loss.
#[derive(Debug, Clone, PartialEq)]
pub struct Retreat {
    pub loss: Loss,
    /// until at most one visible player is in the opponent half; -1 not measured
    pub team_s: f64,
    /// the team time is not measurable, too few players in the picture (else team_s = -1
    /// means not back within RETREAT_WINDOW_S).
    pub unseen: bool,
    /// Numbered players in the opponent half at the loss, by seen_s descending.
    pub players: Vec<LatePlayer>,
}

impl std::ops::Deref for Retreat {
    type Target = Loss;
    fn deref(&self) -> &Loss {
        &self.loss
    }
}

impl Retreat {
    /// Late returns the players whose retreat is late (seen_s ≥ RETREAT_LATE_S).
    pub fn late(&self) -> Vec<LatePlayer> {
        self.players.iter().filter(|p| p.seen_s >= RETREAT_LATE_S).cloned().collect()
    }
}

fn own_sign(goal_x: &BTreeMap<String, f64>, side: &str) -> f64 {
    -1f64.copysign(goal_x.get(side).copied().unwrap_or(0.0))
}

/// Retreats measures the retreat after each ball loss: the goals in `goals` (side = scoring
/// team) and the changes of attack without goal, at the turnaround of all field players.
/// goal_x is the goal each team attacks (±20).
pub fn retreats(ts: &Set, attacks: &[Attack], goals: &[Loss], goal_x: &BTreeMap<String, f64>) -> Vec<Retreat> {
    let ss = samples(ts);
    let mut out = Vec::new();
    for l in loss_moments_ss(&ss, attacks, goals, goal_x) {
        let own = own_sign(goal_x, &l.side);
        if let Some(r) = measure(&ss, l, own) {
            out.push(r);
        }
    }
    out
}

/// LossMoments returns the ball losses, sorted by time: the goals in `goals` and, at every
/// change of attack without a goal, the turnaround of all field players (see retreats).
pub fn loss_moments(ts: &Set, attacks: &[Attack], goals: &[Loss], goal_x: &BTreeMap<String, f64>) -> Vec<Loss> {
    loss_moments_ss(&samples(ts), attacks, goals, goal_x)
}

fn loss_moments_ss(ss: &[Sample], attacks: &[Attack], goals: &[Loss], goal_x: &BTreeMap<String, f64>) -> Vec<Loss> {
    if ss.is_empty() {
        return Vec::new();
    }
    let mut losses: Vec<Loss> = goals.to_vec();
    for i in 0..attacks.len().saturating_sub(1) {
        let (a, next) = (&attacks[i], &attacks[i + 1]);
        if next.side == a.side {
            continue;
        }
        let scored = goals.iter().any(|g| g.side == a.side && g.at_s >= a.start_s && g.at_s <= a.end_s + GOAL_NEAR_PHASE_S);
        if scored {
            continue;
        }
        let Some(t) = turnaround(ss, a.end_s, own_sign(goal_x, &a.side)) else { continue };
        // the team scores soon after: it did not lose the ball (e.g. a 7m)
        let kept = goals.iter().any(|g| g.side == a.side && g.at_s > t && g.at_s <= t + RETREAT_WINDOW_S);
        if !kept {
            losses.push(Loss { side: a.side.clone(), at_s: t, trigger: TRIGGER_CHANGE.into() });
        }
    }
    hb_gocompat::sort::slice(&mut losses, |a, b| a.at_s < b.at_s);
    losses
}

/// centroid x of all field players of a sample; None without any.
fn centroid(s: &Sample) -> Option<f64> {
    let (mut sum, mut n) = (0.0, 0i64);
    for p in s.pos.values() {
        sum += p.x;
        n += 1;
    }
    for ps in s.other.values() {
        for p in ps {
            sum += p.x;
            n += 1;
        }
    }
    if n > 0 { Some(sum / n as f64) } else { None }
}

fn search(ss: &[Sample], t: f64) -> usize {
    ss.partition_point(|s| s.t < t)
}

/// turnaround finds the start of the run of the centroid towards the half with sign `own`
/// that still goes on at phase_end − TURN_HOLD_S (see the constants).
fn turnaround(ss: &[Sample], phase_end: f64, own: f64) -> Option<f64> {
    let mut start = f64::NAN;
    for (i, s) in ss.iter().enumerate() {
        if s.t < phase_end - TURN_SEARCH_S {
            continue;
        }
        if s.t > phase_end + TURN_AFTER_S {
            break;
        }
        let h = TURN_SPEED_OVER_S / 2.0;
        let i0 = search(ss, s.t - h - 1e-6);
        let i1 = search(ss, s.t + h - 1e-6);
        if i1 >= ss.len() || i0 > i || ss[i1].t - ss[i0].t < h || ss[i1].t - ss[i0].t > 2.0 * TURN_SPEED_OVER_S {
            continue;
        }
        let (Some(c0), Some(c1)) = (centroid(&ss[i0]), centroid(&ss[i1])) else { continue };
        let v = (c1 - c0) / (ss[i1].t - ss[i0].t) * own;
        if v > TURN_SPEED && start.is_nan() {
            start = s.t;
        }
        if v <= TURN_STOP_SPEED && s.t < phase_end - TURN_HOLD_S {
            start = f64::NAN;
        }
    }
    if start.is_nan() { None } else { Some(start) }
}

/// measure the retreat after loss l; None when fewer than RETREAT_MIN_AHEAD players of the
/// team are seen in the opponent half at the loss.
fn measure(ss: &[Sample], l: Loss, own: f64) -> Option<Retreat> {
    let i0 = search(ss, l.at_s - 1e-6);
    if i0 >= ss.len() || ss[i0].t - l.at_s > 0.5 {
        return None;
    }
    let ahead = |x: f64| x * own < 0.0;
    struct State {
        /// last moment seen ahead
        last: f64,
        /// seen in the own half
        back: bool,
    }
    let mut players: HashMap<i64, State> = HashMap::new();
    let mut n_ahead = 0;
    for (k, p) in &ss[i0].pos {
        if k.team == l.side && ahead(p.x) {
            players.insert(k.n, State { last: ss[i0].t, back: false });
            n_ahead += 1;
        }
    }
    for p in ss[i0].other.get(&l.side).map(|v| v.as_slice()).unwrap_or(&[]) {
        if ahead(p.x) {
            n_ahead += 1;
        }
    }
    if n_ahead < RETREAT_MIN_AHEAD {
        return None;
    }
    let mut r = Retreat { loss: l, team_s: -1.0, unseen: false, players: Vec::new() };
    let (mut blind, mut prev_t) = (0.0, ss[i0].t);
    for s in &ss[i0..] {
        if s.t > r.loss.at_s + RETREAT_WINDOW_S {
            break;
        }
        let dt = s.t - prev_t;
        prev_t = s.t;
        let (mut vis, mut ah) = (0i64, 0i64);
        for (k, p) in &s.pos {
            if k.team != r.loss.side {
                continue;
            }
            vis += 1;
            if ahead(p.x) {
                ah += 1;
            }
            if let Some(st) = players.get_mut(&k.n)
                && !st.back
            {
                if ahead(p.x) {
                    st.last = s.t;
                } else {
                    st.back = true;
                }
            }
        }
        for p in s.other.get(&r.loss.side).map(|v| v.as_slice()).unwrap_or(&[]) {
            vis += 1;
            if ahead(p.x) {
                ah += 1;
            }
        }
        if r.team_s >= 0.0 || r.unseen {
            continue;
        }
        if vis < RETREAT_TEAM_MIN {
            blind += dt;
            if blind > RETREAT_BLIND_S {
                r.unseen = true;
            }
        } else if ah <= RETREAT_TEAM_MAX {
            r.team_s = round1(s.t - r.loss.at_s);
        }
    }
    for (n, st) in &players {
        r.players.push(LatePlayer { number: *n, seen_s: round1(st.last - r.loss.at_s) });
    }
    r.players.sort_by(|a, b| b.seen_s.partial_cmp(&a.seen_s).unwrap().then(a.number.cmp(&b.number)));
    Some(r)
}
