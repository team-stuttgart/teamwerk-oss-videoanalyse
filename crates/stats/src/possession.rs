use std::collections::HashMap;

use hb_teams as teams;
use hb_tracks::Set;

use crate::{PlayerKey, key_of};

/// BallAt is the ball holder of a frame (from ball.csv).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct BallAt {
    /// -1 if unknown (possession.csv)
    pub frame: i64,
    pub time_s: f64,
    /// track, -1 none
    pub holder: i64,
}

/// PassFlight is a ball flight between two tracks.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PassFlight {
    pub from_s: f64,
    pub to_s: f64,
    pub from_track: i64,
    pub to_trk: i64,
}

/// MinHolderS: a holder kept the ball at least this long to count for a ball change
/// (shorter ones are jumps between players standing close together).
pub const MIN_HOLDER_S: f64 = 0.4;

/// HolderChanges derives ball changes from the holder per step (sorted by time) when no
/// ball flights are known: consecutive holders of at least minS on different tracks.
pub fn holder_changes(ball: &[BallAt], min_s: f64) -> Vec<PassFlight> {
    struct Seg {
        track: i64,
        from: f64,
        last: f64,
    }
    let mut segs: Vec<Seg> = Vec::new();
    for b in ball {
        if b.holder < 0 {
            continue;
        }
        if let Some(s) = segs.last_mut() {
            if s.track == b.holder {
                s.last = b.time_s;
                continue;
            }
        }
        segs.push(Seg { track: b.holder, from: b.time_s, last: b.time_s });
    }
    // the duration of a segment includes its last step
    let mut step = 0.0;
    if ball.len() > 1 {
        step = (ball[ball.len() - 1].time_s - ball[0].time_s) / (ball.len() - 1) as f64;
    }
    let mut out = Vec::new();
    let mut prev: Option<usize> = None;
    for (i, s) in segs.iter().enumerate() {
        if s.last - s.from + step < min_s - 1e-9 {
            continue;
        }
        if let Some(p) = prev {
            if segs[p].track != s.track {
                out.push(PassFlight { from_s: segs[p].last, to_s: s.from, from_track: segs[p].track, to_trk: s.track });
            }
        }
        prev = Some(i);
    }
    out
}

/// Possession sums the time per team and player.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Possession {
    pub team_s: HashMap<String, f64>,
    pub player_s: HashMap<PlayerKey, f64>,
    pub contacts: HashMap<PlayerKey, i64>,
    pub changes: i64,
}

/// PossessionStats: a team has the ball from the frame its player holds it until the
/// other team's player holds it (hysteresis: at least minHoldS), at most maxGapS after
/// the last sighting.
pub fn possession_stats(ts: &Set, ball: &mut [BallAt], min_hold_s: f64, max_gap_s: f64) -> Possession {
    let mut p = Possession::default();
    // sort.SliceStable by time
    ball.sort_by(|a, b| {
        if a.time_s < b.time_s {
            std::cmp::Ordering::Less
        } else if b.time_s < a.time_s {
            std::cmp::Ordering::Greater
        } else {
            std::cmp::Ordering::Equal
        }
    });
    let mut cur_team = String::new();
    let mut cur_key = PlayerKey::default();
    let mut last_seen = -1e9;
    let (mut cand_team, mut cand_from) = (String::new(), 0.0);
    let mut prev_t = -1.0;
    let mut last_holder = -2;
    for b in ball.iter() {
        if prev_t >= 0.0 && !cur_team.is_empty() && b.time_s - last_seen <= max_gap_s {
            let dt = b.time_s - prev_t;
            *p.team_s.entry(cur_team.clone()).or_insert(0.0) += dt;
            *p.player_s.entry(cur_key.clone()).or_insert(0.0) += dt;
        }
        prev_t = b.time_s;
        if b.holder < 0 {
            continue;
        }
        let (role, num) = ts.info(b.holder);
        let team = teams::team_of(&role);
        if team.is_empty() {
            continue;
        }
        let key = key_of(&role, num, b.holder);
        if b.holder != last_holder {
            *p.contacts.entry(key.clone()).or_insert(0) += 1;
            last_holder = b.holder;
        }
        if team == cur_team {
            cur_key = key;
            last_seen = b.time_s;
            cand_team.clear();
            continue;
        }
        if cand_team != team {
            cand_team = team.into();
            cand_from = b.time_s;
        }
        if b.time_s - cand_from >= min_hold_s || cur_team.is_empty() {
            if !cur_team.is_empty() {
                p.changes += 1;
            }
            cur_team = team.into();
            cur_key = key;
            last_seen = b.time_s;
            cand_team.clear();
        }
    }
    p
}

/// Pass between two players of one team; a flight to the other team is a turnover.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Pass {
    pub from: PlayerKey,
    pub to: PlayerKey,
    pub from_s: f64,
}

/// Passes classifies flights between two tracks; returns (passes, turnovers).
pub fn passes(ts: &Set, flights: &[PassFlight]) -> (Vec<Pass>, i64) {
    let mut passes = Vec::new();
    let mut turnovers = 0;
    for f in flights {
        if f.from_track < 0 || f.to_trk < 0 || f.from_track == f.to_trk {
            continue;
        }
        let (r1, n1) = ts.info(f.from_track);
        let (r2, n2) = ts.info(f.to_trk);
        let (t1, t2) = (teams::team_of(&r1), teams::team_of(&r2));
        if t1.is_empty() || t2.is_empty() {
            continue;
        }
        if t1 != t2 {
            turnovers += 1;
            continue;
        }
        passes.push(Pass { from: key_of(&r1, n1, f.from_track), to: key_of(&r2, n2, f.to_trk), from_s: f.from_s });
    }
    (passes, turnovers)
}

/// PhaseTeamS is the possession time per team from the attack phases, clipped to [t0, t1].
pub fn phase_team_s(attacks: &[hb_phases::Attack], t0: f64, t1: f64) -> std::collections::BTreeMap<String, f64> {
    let mut out = std::collections::BTreeMap::new();
    for a in attacks {
        let d = crate::gomath::min(a.end_s, t1) - crate::gomath::max(a.start_s, t0);
        if d > 0.0 {
            *out.entry(a.side.clone()).or_insert(0.0) += d;
        }
    }
    out
}
