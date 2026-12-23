//! Tactical patterns in the player paths (change pattern-suggestions): crossing of two
//! attackers and 1:1 duels. They are suggestions: rules on speed, direction and distances,
//! without a ground truth yet; every pattern scene starts as "to review", and the decisions
//! in the viewer are the measure for the next version of the rules. No OpenCV. Port of
//! internal/patterns.
//!
//! Go iterates maps of players in random order (nondeterministic for exact ties and in the
//! last bit of centroid sums); here players iterate sorted by (team, number).

use std::collections::{BTreeMap, HashMap};

use hb_tracks::Set;

mod retreat;
pub use retreat::*;

/// Kinds of patterns.
pub const KIND_CROSS: &str = "kreuzen";
pub const KIND_DUEL: &str = "eins_gegen_eins";

/// sampling of the paths
pub const STEP_S: f64 = 0.2;

// Crossing: two attackers within CROSS_NEAR_GOAL_M of the attacked goal swap their lateral
// order within CROSS_WINDOW_S (more than CROSS_SIDE_M apart before and after) and come
// closer than CROSS_MAX_DIST_M on the way.
pub const CROSS_NEAR_GOAL_M: f64 = 12.0;
pub const CROSS_WINDOW_S: f64 = 1.4;
pub const CROSS_SIDE_M: f64 = 1.0;
pub const CROSS_MAX_DIST_M: f64 = 2.0;

// 1:1: an attacker between DUEL_FROM_M and DUEL_TO_M from the goal runs towards it faster
// than DUEL_SPEED (over DUEL_WINDOW_S) with a defender closer than DUEL_DEF_M.
pub const DUEL_FROM_M: f64 = 6.0;
pub const DUEL_TO_M: f64 = 10.0;
pub const DUEL_SPEED: f64 = 3.0;
pub const DUEL_WINDOW_S: f64 = 0.6;
pub const DUEL_DEF_M: f64 = 1.2;

/// findings of the same players closer in time are one pattern.
pub const MERGE_S: f64 = 2.0;

/// Attack is an attack phase (from phases.json): side and time.
#[derive(Debug, Clone, PartialEq)]
pub struct Attack {
    pub side: String,
    pub start_s: f64,
    pub end_s: f64,
}

/// Player of a pattern.
#[derive(Debug, Clone, PartialEq)]
pub struct Player {
    pub number: i64,
    /// kreuzer | angreifer | verteidiger
    pub role: String,
}

/// Pattern is one finding.
#[derive(Debug, Clone, PartialEq)]
pub struct Pattern {
    pub kind: String,
    /// attacking team
    pub side: String,
    /// moment of the crossing / start of the duel
    pub at_s: f64,
    pub players: Vec<Player>,
    /// closest distance of the two players
    pub dist_m: f64,
}

/// a player: team and back number (paths are joined by the number).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Id {
    pub team: String,
    pub n: i64,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Pos {
    pub x: f64,
    pub y: f64,
}

/// the positions of all numbered field players at one time.
#[derive(Debug, Clone)]
pub(crate) struct Sample {
    pub t: f64,
    pub pos: BTreeMap<Id, Pos>,
    /// unnumbered field players per team (for the nearest defender)
    pub other: BTreeMap<String, Vec<Pos>>,
}

pub(crate) fn samples(ts: &Set) -> Vec<Sample> {
    let mut by_frame: HashMap<i64, Sample> = HashMap::new();
    let mut frames = Vec::new();
    for r in &ts.rows {
        if r.role != "heim" && r.role != "gast" {
            continue;
        }
        let s = by_frame.entry(r.frame).or_insert_with(|| {
            frames.push(r.frame);
            Sample { t: r.time_s, pos: BTreeMap::new(), other: BTreeMap::new() }
        });
        let p = Pos { x: r.xs, y: r.ys };
        if r.number != 0 {
            s.pos.insert(Id { team: r.role.clone(), n: r.number }, p);
        } else {
            s.other.entry(r.role.clone()).or_default().push(p);
        }
    }
    frames.sort();
    let mut out = Vec::new();
    let mut next = f64::NEG_INFINITY;
    for f in frames {
        let s = by_frame.remove(&f).unwrap();
        if s.t >= next {
            next = s.t + STEP_S - 1e-6;
            out.push(s);
        }
    }
    out
}

fn attack_at(as_: &[Attack], t: f64) -> Option<&Attack> {
    as_.iter().find(|a| t >= a.start_s && t <= a.end_s)
}

pub(crate) fn other(side: &str) -> &'static str {
    if side == "heim" { "gast" } else { "heim" }
}

/// Find returns the patterns, sorted by time. goal_x is the goal each team attacks (±20).
pub fn find(ts: &Set, attacks: &[Attack], goal_x: &BTreeMap<String, f64>) -> Vec<Pattern> {
    let ss = samples(ts);
    let mut out = crossings(&ss, attacks, goal_x);
    out.extend(duels(&ss, attacks, goal_x));
    out.sort_by(|a, b| a.at_s.partial_cmp(&b.at_s).unwrap());
    out
}

fn gx(goal_x: &BTreeMap<String, f64>, side: &str) -> f64 {
    goal_x.get(side).copied().unwrap_or(0.0)
}

fn crossings(ss: &[Sample], attacks: &[Attack], goal_x: &BTreeMap<String, f64>) -> Vec<Pattern> {
    let w = (CROSS_WINDOW_S / STEP_S).round() as usize;
    let mut found = Vec::new();
    let mut i = 0;
    while i + w < ss.len() {
        let Some(a) = attack_at(attacks, ss[i].t) else {
            i += 1;
            continue;
        };
        let g = gx(goal_x, &a.side);
        let (p, q) = (&ss[i].pos, &ss[i + w].pos);
        let mut ids: Vec<&Id> = p
            .iter()
            .filter(|(k, v)| q.contains_key(*k) && k.team == a.side && hb_gocompat::hypot(v.x - g, v.y) < CROSS_NEAR_GOAL_M)
            .map(|(k, _)| k)
            .collect();
        ids.sort_by_key(|k| k.n);
        for x in 0..ids.len() {
            for y in x + 1..ids.len() {
                let (a1, b1) = (p[ids[x]], p[ids[y]]);
                let (a2, b2) = (q[ids[x]], q[ids[y]]);
                let (d1, d2) = (a1.y - b1.y, a2.y - b2.y);
                if d1 * d2 >= 0.0 || d1.abs() <= CROSS_SIDE_M || d2.abs() <= CROSS_SIDE_M {
                    continue;
                }
                let (mut min_d, mut at) = (f64::INFINITY, ss[i].t);
                for s in &ss[i..=i + w] {
                    if let (Some(u), Some(v)) = (s.pos.get(ids[x]), s.pos.get(ids[y])) {
                        let d = hb_gocompat::hypot(u.x - v.x, u.y - v.y);
                        if d < min_d {
                            min_d = d;
                            at = s.t;
                        }
                    }
                }
                if min_d < CROSS_MAX_DIST_M {
                    found.push(Pattern {
                        kind: KIND_CROSS.into(),
                        side: a.side.clone(),
                        at_s: at,
                        dist_m: round1(min_d),
                        players: vec![
                            Player { number: ids[x].n, role: "kreuzer".into() },
                            Player { number: ids[y].n, role: "kreuzer".into() },
                        ],
                    });
                }
            }
        }
        i += 1;
    }
    merge(found)
}

fn duels(ss: &[Sample], attacks: &[Attack], goal_x: &BTreeMap<String, f64>) -> Vec<Pattern> {
    let w = (DUEL_WINDOW_S / STEP_S).round() as usize;
    let mut found = Vec::new();
    let mut i = 0;
    while i + w < ss.len() {
        let Some(a) = attack_at(attacks, ss[i].t) else {
            i += 1;
            continue;
        };
        let g = gx(goal_x, &a.side);
        let dt = ss[i + w].t - ss[i].t;
        if dt <= 0.0 {
            i += 1;
            continue;
        }
        let def = other(&a.side);
        for (k, v) in &ss[i].pos {
            let Some(v2) = ss[i + w].pos.get(k) else { continue };
            if k.team != a.side {
                continue;
            }
            let (d, d2) = (hb_gocompat::hypot(v.x - g, v.y), hb_gocompat::hypot(v2.x - g, v2.y));
            if d < DUEL_FROM_M || d > DUEL_TO_M || (d - d2) / dt <= DUEL_SPEED {
                continue;
            }
            let (mut best, mut best_n) = (f64::INFINITY, 0);
            for (o, u) in &ss[i].pos {
                if o.team == def {
                    let dd = hb_gocompat::hypot(u.x - v.x, u.y - v.y);
                    if dd < best {
                        best = dd;
                        best_n = o.n;
                    }
                }
            }
            for u in ss[i].other.get(def).map(|v| v.as_slice()).unwrap_or(&[]) {
                let dd = hb_gocompat::hypot(u.x - v.x, u.y - v.y);
                if dd < best {
                    best = dd;
                    best_n = 0;
                }
            }
            if best >= DUEL_DEF_M {
                continue;
            }
            let mut ps = vec![Player { number: k.n, role: "angreifer".into() }];
            if best_n > 0 {
                ps.push(Player { number: best_n, role: "verteidiger".into() });
            }
            found.push(Pattern { kind: KIND_DUEL.into(), side: a.side.clone(), at_s: ss[i].t, dist_m: round1(best), players: ps });
        }
        i += 1;
    }
    merge(found)
}

/// merge joins findings of the same kind and first two players within MERGE_S (keeps the
/// first, with the smallest distance).
fn merge(mut ps: Vec<Pattern>) -> Vec<Pattern> {
    ps.sort_by(|a, b| a.at_s.partial_cmp(&b.at_s).unwrap());
    let mut out: Vec<Pattern> = Vec::new();
    let mut last: HashMap<String, usize> = HashMap::new();
    for p in ps {
        let mut k = p.kind.clone() + &p.side;
        k += &format!("/{}", p.players[0].number);
        if p.kind == KIND_CROSS {
            k += &format!("/{}", p.players[1].number);
        }
        if let Some(&j) = last.get(&k)
            && p.at_s - out[j].at_s <= MERGE_S
        {
            if p.dist_m < out[j].dist_m {
                out[j].dist_m = p.dist_m;
            }
            continue;
        }
        last.insert(k, out.len());
        out.push(p);
    }
    out
}

pub(crate) fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

#[cfg(test)]
mod tests;
