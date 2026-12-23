//! Assigns back numbers to players over time. Tracks are first cut into tracklets at the
//! places where they may switch persons (gaps, close contact with a team mate); confident
//! number readings anchor tracklets; identities then spread from the anchors to
//! neighbouring tracklets over plausible links (reachable at running speed, same team),
//! never giving one number to two simultaneous tracklets. No OpenCV. Port of
//! internal/identity.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use hb_teams::team_of;
use hb_tracks::Set;

mod anchors;
mod continuity;
mod global;
mod numbers;

pub use anchors::{
    ANCHOR_COVERAGE, ANCHOR_P, ANCHOR_STEP_S, ANCHOR_UNKNOWN, ANCHOR_WINDOW_S, Anchor, apply_anchors, goal_anchor,
};
pub use continuity::{CConfig, continuity};
pub use global::{GConfig, HAND_MAX_GAP_S, assign_global};
pub use numbers::{NPoint, NReading, NResult, NTrack};

/// Squad numbers per side ("heim", "gast"); a missing side means any number (Go: nil map).
pub type Rosters = BTreeMap<String, BTreeSet<i64>>;

/// Config of the assignment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Config {
    /// a pause longer than this ends a tracklet
    pub max_gap_s: f64,
    /// team mates closer than this: possible switch
    pub contact_m: f64,
    /// readings from this probability are anchors
    pub min_anchor_p: f64,
    /// m/s for links between tracklets
    pub max_speed: f64,
    /// links over at most this time
    pub max_link_gap_s: f64,
    pub min_tracklet_s: f64,
}

impl Default for Config {
    fn default() -> Self {
        Config { max_gap_s: 0.5, contact_m: 1.0, min_anchor_p: 0.9, max_speed: 7.0, max_link_gap_s: 12.0, min_tracklet_s: 0.3 }
    }
}

/// DefaultConfig of the assignment.
pub fn default_config() -> Config {
    Config::default()
}

/// Reading is one number reading of a track.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Reading {
    pub track: i64,
    pub time_s: f64,
    pub number: i64,
    pub p: f64,
}

/// Tracklet is a piece of a track that shows one person.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Tracklet {
    pub id: i64,
    pub track: i64,
    pub team: String,
    pub from: f64,
    pub to: f64,
    pub first: [f64; 2],
    pub last: [f64; 2],
    pub votes: BTreeMap<i64, f64>,
    /// assigned (0 unknown)
    pub number: i64,
    /// "anker" or "verknuepft"
    pub source: String,
}

/// Result maps (track, time) to tracklets.
#[derive(Debug, Clone, Default)]
pub struct AssignResult {
    pub tracklets: Vec<Tracklet>,
    by_track: HashMap<i64, Vec<usize>>,
}

impl AssignResult {
    /// NumberAt returns the number of a track at a time (0 unknown).
    pub fn number_at(&self, track: i64, t: f64) -> i64 {
        if let Some(idx) = self.by_track.get(&track) {
            for &i in idx {
                let tl = &self.tracklets[i];
                if t >= tl.from - 0.05 && t <= tl.to + 0.05 {
                    return tl.number;
                }
            }
        }
        0
    }
}

/// Assign runs the tracklet split and the identity propagation. rosters per team side
/// restrict the numbers.
///
/// Go iterates maps where exactly equal vote weights or link costs could make the order
/// random; here votes are visited by ascending number and teams in sorted order.
pub fn assign(ts: &Set, readings: &[Reading], rosters: &Rosters, cfg: Config) -> AssignResult {
    // Contacts: per frame, measured team mates closer than ContactM.
    let mut contact: HashSet<(i64, i64)> = HashSet::new(); // (track, frame)
    let mut by_frame: HashMap<i64, Vec<usize>> = HashMap::new();
    for (i, r) in ts.rows.iter().enumerate() {
        if r.status == "gemessen" && !team_of(&r.role).is_empty() {
            by_frame.entry(r.frame).or_default().push(i);
        }
    }
    for (&f, rows) in &by_frame {
        for i in 0..rows.len() {
            for j in i + 1..rows.len() {
                let (a, b) = (&ts.rows[rows[i]], &ts.rows[rows[j]]);
                if team_of(&a.role) != team_of(&b.role) {
                    continue;
                }
                if (a.x - b.x).hypot(a.y - b.y) < cfg.contact_m {
                    contact.insert((a.track, f));
                    contact.insert((b.track, f));
                }
            }
        }
    }
    let mut res = AssignResult::default();
    for id in ts.tracks() {
        let idx = ts.of_idx(id);
        let first = &ts.rows[idx[0]];
        let team = team_of(&first.role);
        if team.is_empty() || first.role != team {
            // field players only
            continue;
        }
        let mut cur: Option<Tracklet> = None;
        let mut last_t = -1e9;
        let flush = |cur: &mut Option<Tracklet>, res: &mut AssignResult| {
            if let Some(mut c) = cur.take() {
                if c.to - c.from >= cfg.min_tracklet_s {
                    c.id = res.tracklets.len() as i64 + 1;
                    res.by_track.entry(id).or_default().push(res.tracklets.len());
                    res.tracklets.push(c);
                }
            }
        };
        for &ri in idx {
            let r = &ts.rows[ri];
            if r.status != "gemessen" {
                continue;
            }
            let in_contact = contact.contains(&(id, r.frame));
            if cur.is_some() && (r.time_s - last_t > cfg.max_gap_s || in_contact) {
                flush(&mut cur, &mut res);
            }
            if in_contact {
                last_t = r.time_s;
                continue; // contact frames belong to no tracklet
            }
            let c = cur.get_or_insert_with(|| Tracklet {
                track: id,
                team: team.to_string(),
                from: r.time_s,
                first: [r.xs, r.ys],
                ..Default::default()
            });
            c.to = r.time_s;
            c.last = [r.xs, r.ys];
            last_t = r.time_s;
        }
        flush(&mut cur, &mut res);
    }
    // Anchors.
    for rd in readings {
        if rd.p < cfg.min_anchor_p {
            continue;
        }
        if let Some(idx) = res.by_track.get(&rd.track) {
            for &i in idx {
                let tl = &mut res.tracklets[i];
                if rd.time_s >= tl.from - 0.05 && rd.time_s <= tl.to + 0.05 {
                    let ok = match rosters.get(&tl.team) {
                        None => true,
                        Some(r) => r.contains(&rd.number),
                    };
                    if ok {
                        *tl.votes.entry(rd.number).or_insert(0.0) += rd.p;
                    }
                }
            }
        }
    }
    // Assign anchors, strongest first, without simultaneous duplicates.
    let mut cs: Vec<(usize, i64, f64)> = Vec::new();
    for (i, tl) in res.tracklets.iter().enumerate() {
        for (&n, &w) in &tl.votes {
            cs.push((i, n, w));
        }
    }
    hb_gocompat::sort::slice(&mut cs, |a, b| a.2 > b.2);
    let mut owned: HashMap<(String, i64), Vec<usize>> = HashMap::new();
    let overlaps = |a: &Tracklet, b: &Tracklet| a.from < b.to && b.from < a.to;
    let free = |tls: &[Tracklet], owned: &HashMap<(String, i64), Vec<usize>>, t: usize, n: i64| -> bool {
        if let Some(os) = owned.get(&(tls[t].team.clone(), n)) {
            for &o in os {
                if o != t && overlaps(&tls[o], &tls[t]) {
                    return false;
                }
            }
        }
        true
    };
    for &(t, n, _) in &cs {
        if res.tracklets[t].number != 0 || !free(&res.tracklets, &owned, t, n) {
            continue;
        }
        res.tracklets[t].number = n;
        res.tracklets[t].source = "anker".into();
        owned.entry((res.tracklets[t].team.clone(), n)).or_default().push(t);
    }
    // Propagate: repeatedly take the best plausible link between a numbered tracklet and
    // an unnumbered one of the same team (forward or backward in time).
    let cost = |a: &Tracklet, b: &Tracklet| -> f64 {
        // a before b
        let dt = b.from - a.to;
        if dt < 0.0 || dt > cfg.max_link_gap_s {
            return f64::INFINITY;
        }
        let d = (b.first[0] - a.last[0]).hypot(b.first[1] - a.last[1]);
        if d > cfg.max_speed * dt + 1.0 {
            return f64::INFINITY;
        }
        d / (cfg.max_speed * dt + 1.0) + dt / cfg.max_link_gap_s
    };
    let mut links: Vec<(usize, usize, f64)> = Vec::new();
    let mut by_team: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, tl) in res.tracklets.iter().enumerate() {
        by_team.entry(tl.team.clone()).or_default().push(i);
    }
    let tls = &res.tracklets;
    for v in by_team.values_mut() {
        hb_gocompat::sort::slice(v, |&i, &j| tls[i].from < tls[j].from);
        for (k, &a) in v.iter().enumerate() {
            for &b in &v[k + 1..] {
                let (ta, tb) = (&tls[a], &tls[b]);
                if tb.from - ta.to > cfg.max_link_gap_s && tb.from > ta.to {
                    // sorted by From; later ones may still start before a ends
                    if tb.from - ta.to > cfg.max_link_gap_s + 60.0 {
                        break;
                    }
                    continue;
                }
                let c = cost(ta, tb).min(cost(tb, ta));
                if c <= 1.2 {
                    links.push((a, b, c));
                }
            }
        }
    }
    hb_gocompat::sort::slice(&mut links, |x, y| x.2 < y.2);
    let mut changed = true;
    while changed {
        changed = false;
        for &(a0, b0, _) in &links {
            let (mut a, mut b) = (a0, b0);
            if (res.tracklets[a].number == 0) == (res.tracklets[b].number == 0) {
                continue;
            }
            if res.tracklets[a].number == 0 {
                std::mem::swap(&mut a, &mut b);
            }
            let n = res.tracklets[a].number;
            if !free(&res.tracklets, &owned, b, n) {
                continue;
            }
            res.tracklets[b].number = n;
            res.tracklets[b].source = "verknuepft".into();
            owned.entry((res.tracklets[b].team.clone(), n)).or_default().push(b);
            changed = true;
        }
    }
    res
}

#[cfg(test)]
mod golden_tests;
#[cfg(test)]
mod test_helpers;
