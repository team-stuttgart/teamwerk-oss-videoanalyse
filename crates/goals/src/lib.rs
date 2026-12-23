//! Finds the goals of a match in the video and identifies the scorers: the scoreboard
//! (score changes, game clock) locates each goal of the match report in video time, the
//! player tracks and ball flights give the goal moment and the scorer. No OpenCV. Port of
//! internal/goals.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use hb_boardtime::{ClockAnchor, State};
use hb_court as court;
use hb_events::Match;
use hb_teams::team_of;
use hb_tracks::Set;
use serde::Serialize;

mod run;

pub use run::*;

/// BoardLagS: the scoreboard (and the report time) changes up to this long after the
/// shot.
pub const BOARD_LAG_S: f64 = 8.0;

/// Flight is the part of a ball flight the goal search needs.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Flight {
    pub from_s: f64,
    pub to_s: f64,
    pub from_track: i64,
    pub end: [f64; 3],
    pub determined: bool,
    /// last image position
    pub end_u: f64,
    pub end_v: f64,
    pub end_frame: i64,
}

/// Goal is one goal of the report with what the video shows.
#[derive(Debug, Clone, Default, PartialEq, Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Goal {
    pub seq: i64,
    pub game_time: String,
    pub score: String,
    pub side: String,
    pub kind: String,
    pub report_number: i64,
    /// last reading of the old score (-1 unknown)
    pub board_after_s: f64,
    /// first reading of the new score
    pub board_before_s: f64,
    #[serde(rename = "window_from_s")]
    pub window_from: f64,
    #[serde(rename = "window_to_s")]
    pub window_to: f64,
    /// estimated moment of the shot (-1 unknown)
    pub goal_s: f64,
    /// the last moment the scoring team stood deep in the attacked half before all of it ran
    /// back for the throw-off (see retreat_moment; -1 or 0 unknown)
    pub retreat_s: f64,
    /// how the moment and scorer were found
    pub method: String,
    pub attack_goal_x: f64,
    /// -1 unknown
    pub scorer_track: i64,
    /// 0 unknown
    pub scorer_number: i64,
    /// distance to the goal at the shot
    pub scorer_dist_m: f64,
    /// detected scorer number == report
    #[serde(rename = "match")]
    pub is_match: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// The scorer of the report located in the video: the track carrying the report
    /// number in the window and where it was at the shot (-1 / zero when not found).
    pub report_track: i64,
    pub report_shot_s: f64,
    /// court metres
    #[serde(rename = "report_shot_xy")]
    pub report_shot: [f64; 2],
    pub report_dist_m: f64,
    /// Plausible shot position: within MaxShotDistM of the goal, for 7m within 2 m of the
    /// mark.
    pub report_plausible: bool,
}

/// MaxShotDistM: a goal from further out is rare in youth handball; a report scorer found
/// further away is more likely a wrong number on his track or the wrong moment.
pub const MAX_SHOT_DIST_M: f64 = 12.0;

/// Number of a track around a time, among the given squad numbers (None = any; 0 unknown).
pub type NumberOf<'a> = &'a dyn Fn(i64, f64, Option<&BTreeSet<i64>>) -> i64;

/// Input of Find.
pub struct Input<'a> {
    pub match_: &'a Match,
    pub states: &'a [State],
    pub changes: &'a [hb_boardtime::Change],
    pub clock: &'a [ClockAnchor],
    pub tracks: &'a Set,
    pub flights: &'a [Flight],
    pub start_s: f64,
    pub end_s: f64,
    /// Number of a track around a time, among the given squad numbers (0 unknown).
    pub number_of: Option<NumberOf<'a>>,
    /// Squad numbers per side ("heim", "gast"); a missing side = any.
    pub rosters: &'a hb_identity::Rosters,
    /// Shot moments set by hand in the viewer per report line (goal_edits.json).
    pub hand: &'a BTreeMap<i64, f64>,
}

/// method of a goal whose moment was set by hand.
pub const METHOD_HAND: &str = "hand";
/// The report scorer of a goal set by hand is searched this far around its moment.
pub const HAND_SHOOTER_S: f64 = 2.0;

/// sort.Float64s order (NaN first).
fn sort_float64s(xs: &mut [f64]) {
    xs.sort_unstable_by(|a, b| match (a.is_nan(), b.is_nan()) {
        (true, true) => std::cmp::Ordering::Equal,
        (true, false) => std::cmp::Ordering::Less,
        (false, true) => std::cmp::Ordering::Greater,
        _ => a.partial_cmp(b).unwrap(),
    });
}

/// AttackGoalX returns the x of the goal a side attacks, from where the goalkeepers
/// stand: the goalkeeper role whose median x is closest to a goal line is the most
/// reliable one (a colour group may also catch referees); fallback +20 for home.
pub fn attack_goal_x(ts: &Set, side: &str, t0: f64, t1: f64) -> f64 {
    // The field players first: the goalkeeper roles come from kit colours, and keepers of
    // both teams in the same colour (Mössingen: both orange) keep their side over half time.
    if let Some(dir) = field_attack_dir(ts, side, t0, t1) {
        return court::HALF_X * dir;
    }
    let med = |role: &str| -> Option<f64> {
        let mut xs: Vec<f64> = ts
            .rows
            .iter()
            .filter(|r| r.role == role && r.time_s >= t0 && r.time_s <= t1 && r.status == "gemessen")
            .map(|r| r.xs)
            .collect();
        if xs.len() < 30 {
            return None;
        }
        sort_float64s(&mut xs);
        Some(xs[xs.len() / 2])
    };
    let (mut own, mut other) = (hb_teams::GK_HOME, hb_teams::GK_GUEST);
    if side == "gast" {
        std::mem::swap(&mut own, &mut other);
    }
    let mo = med(own);
    let mt = med(other);
    if let Some(mo) = mo {
        if mt.is_none_or(|mt| mo.abs() >= mt.abs()) {
            return -court::HALF_X.copysign(mo); // own goalkeeper defends sign(mo)
        }
    }
    if let Some(mt) = mt {
        return court::HALF_X.copysign(mt); // attack the other goalkeeper's goal
    }
    if side == "heim" { court::HALF_X } else { -court::HALF_X }
}

/// MIN_SCORE_STATES: confirmed score states needed before the board limits the goals in
/// the video (Leonberg: 22 states for 21 goals; Mössingen: 1 misread state).
pub const MIN_SCORE_STATES: usize = 3;

/// field_attack_dir: the direction (+1/-1, sign of the goal's x) `side` attacks in
/// [t0, t1], from the field players: per second, where both teams are, the team nearer to
/// that end defends it. None without a clear majority (fewer than 10 seconds or 70 %).
fn field_attack_dir(ts: &Set, side: &str, t0: f64, t1: f64) -> Option<f64> {
    let flip = if side == "heim" { 1.0 } else { -1.0 };
    let (mut plus, mut minus) = (0, 0);
    for (_, dir) in home_votes(ts, t0, t1) {
        if dir * flip > 0.0 {
            plus += 1;
        } else {
            minus += 1;
        }
    }
    let n = plus + minus;
    if n < 10 {
        return None;
    }
    if plus as f64 >= 0.7 * n as f64 {
        Some(1.0)
    } else if minus as f64 >= 0.7 * n as f64 {
        Some(-1.0)
    } else {
        None
    }
}

/// home_votes: per second in [t0, t1] where both teams are on court and apart, the
/// direction home attacks (+1/-1): the team nearer to the end both stand at defends it.
/// Sorted by time.
fn home_votes(ts: &Set, t0: f64, t1: f64) -> Vec<(f64, f64)> {
    // per second: sum and count of x for home and guest
    let mut bins: BTreeMap<i64, [f64; 4]> = BTreeMap::new();
    for r in &ts.rows {
        if r.time_s < t0 || r.time_s > t1 || r.status != "gemessen" {
            continue;
        }
        let k = match r.role.as_str() {
            "heim" => 0,
            "gast" => 2,
            _ => continue,
        };
        let b = bins.entry(r.time_s.floor() as i64).or_default();
        b[k] += r.xs;
        b[k + 1] += 1.0;
    }
    let mut votes = Vec::new();
    for (sec, b) in &bins {
        if b[1] < 3.0 || b[3] < 3.0 {
            continue;
        }
        let (mh, mg) = (b[0] / b[1], b[2] / b[3]);
        if (mh - mg).abs() < 1.0 {
            continue;
        }
        let end = if mh + mg > 0.0 { 1.0 } else { -1.0 };
        let home_defends = mh * end > mg * end;
        let home_attacks = if home_defends { -end } else { end };
        votes.push((*sec as f64, home_attacks));
    }
    votes
}

/// A stretch of the run in which the teams keep their ends (a half).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Half {
    pub from_s: f64,
    pub to_s: f64,
    /// the goal each side attacks (±20)
    pub goal_x: BTreeMap<String, f64>,
}

/// MIN_HALF_VOTES: seconds of play with a clear direction each half needs before a side
/// change counts (5 minutes; fewer is a misread stretch, not a half).
pub const MIN_HALF_VOTES: usize = 300;

/// halves splits [t0, t1] where the teams change ends (half time, found from the field
/// players, so a cut-out or untimed break does not matter) and gives the goal each side
/// attacks per half. One half without a clear change (a clip of one half).
pub fn halves(ts: &Set, t0: f64, t1: f64) -> Vec<Half> {
    let half = |from_s: f64, to_s: f64| Half {
        from_s,
        to_s,
        goal_x: BTreeMap::from([
            ("heim".to_string(), attack_goal_x(ts, "heim", from_s, to_s)),
            ("gast".to_string(), attack_goal_x(ts, "gast", from_s, to_s)),
        ]),
    };
    match side_change(&home_votes(ts, t0, t1)) {
        Some(at) => vec![half(t0, at), half(at, t1)],
        None => vec![half(t0, t1)],
    }
}

/// side_change: the time between two votes that best splits them into one direction before
/// and the other after; None unless both parts have MIN_HALF_VOTES and a 70 % majority.
fn side_change(votes: &[(f64, f64)]) -> Option<f64> {
    let n = votes.len();
    if n < 2 * MIN_HALF_VOTES {
        return None;
    }
    // plus[k]: votes for +1 among the first k
    let mut plus = vec![0usize; n + 1];
    for (i, v) in votes.iter().enumerate() {
        plus[i + 1] = plus[i] + usize::from(v.1 > 0.0);
    }
    let mut best: Option<(usize, usize, f64)> = None; // k, agreeing votes, direction before
    for k in MIN_HALF_VOTES..=n - MIN_HALF_VOTES {
        let (before_plus, after_plus) = (plus[k], plus[n] - plus[k]);
        let up = before_plus + (n - k - after_plus); // +1 before, -1 after
        let down = (k - before_plus) + after_plus;
        let (agree, dir) = if up >= down { (up, 1.0) } else { (down, -1.0) };
        if best.is_none_or(|b| agree > b.1) {
            best = Some((k, agree, dir));
        }
    }
    let (k, _, dir) = best?;
    let share = |part: &[(f64, f64)], d: f64| part.iter().filter(|v| v.1 == d).count() as f64 / part.len() as f64;
    if share(&votes[..k], dir) < 0.7 || share(&votes[k..], -dir) < 0.7 {
        return None;
    }
    Some((votes[k - 1].0 + 1.0 + votes[k].0) / 2.0)
}

/// half_at: the half containing t (before the first: the first, after the last: the last).
pub fn half_at(hs: &[Half], t: f64) -> Option<&Half> {
    hs.iter().rev().find(|h| t >= h.from_s).or(hs.first())
}

/// goal_x_at: the goal side attacks at t (0 unknown).
pub fn goal_x_at(hs: &[Half], side: &str, t: f64) -> f64 {
    half_at(hs, t).and_then(|h| h.goal_x.get(side).copied()).unwrap_or(0.0)
}

/// Find locates every report goal inside [StartS, EndS] and identifies the scorer.
pub fn find(inp: &Input) -> Vec<Goal> {
    // Goals beyond what the board shows (plus one) are outside the video range; misread
    // clock values must not pull them in. Only with a score read as a sequence: a single
    // confirmed state may be a misreading (a board whose score digits are too small or
    // flicker) and would cut off all later goals.
    let mut max_goals = -1;
    if inp.states.len() >= MIN_SCORE_STATES {
        for st in inp.states {
            max_goals = max_goals.max(st.home + st.guest);
        }
    }
    let mut out = Vec::new();
    for e in inp.match_.goals() {
        let (sh, sg) = (e.score_home.unwrap_or(0), e.score_guest.unwrap_or(0));
        let hand = inp.hand.get(&e.seq).copied();
        if max_goals >= 0 && sh + sg > max_goals + 1 && hand.is_none() {
            continue;
        }
        let mut g = Goal {
            seq: e.seq,
            game_time: e.game_time(),
            score: e.score(),
            side: e.side.clone(),
            kind: e.kind.clone(),
            board_after_s: -1.0,
            board_before_s: -1.0,
            goal_s: -1.0,
            retreat_s: -1.0,
            scorer_track: -1,
            report_track: -1,
            report_shot_s: -1.0,
            ..Default::default()
        };
        if let Some(n) = e.number {
            g.report_number = n;
        }
        if let Some(t) = hand {
            hand_goal(&mut g, inp, t, e.kind == "7m_tor");
            out.push(g);
            continue;
        }
        // Report time -> video via the game clock (the report lags the scoreboard by a
        // few seconds).
        // As a range: a stoppage between the anchors around the goal (timeout, penalty)
        // leaves open on which side of it the goal lies.
        let vr = hb_boardtime::to_video_range(inp.clock, e.game_second as f64);
        let vt = vr.map(|(e, _)| e);
        let mut ch: Option<&hb_boardtime::Change> = None;
        for c in inp.changes {
            if c.home == sh && c.guest == sg {
                ch = Some(c);
            }
        }
        if vt.is_none() && ch.is_none() {
            continue;
        }
        if let Some((e, l)) = vr
            && (l < inp.start_s - 10.0 || e > inp.end_s + 10.0)
            && ch.is_none()
        {
            continue;
        }
        let (mut lo, mut hi) = (inp.start_s, inp.end_s);
        if let Some(ch) = ch {
            g.board_after_s = ch.after_s;
            g.board_before_s = ch.before_s;
            // The board changes a few seconds after the goal (observed up to ~6 s).
            lo = lo.max(ch.after_s - BOARD_LAG_S);
            hi = hi.min(ch.before_s);
        }
        if let Some((vt, vl)) = vr {
            // Report game time: up to ~8 s after the shot on the clock; the clock may
            // stop after the goal, so allow some slack.
            lo = lo.max(vt - 12.0);
            hi = hi.min(vl + 4.0);
            if lo > hi {
                // inconsistent: trust the board
                lo = inp.start_s.max(vt - 12.0);
                hi = inp.end_s.min(vl + 4.0);
                if let Some(ch) = ch {
                    lo = inp.start_s.max(ch.after_s - BOARD_LAG_S);
                    hi = inp.end_s.min(ch.before_s);
                }
            }
        }
        if hi < inp.start_s || lo > inp.end_s {
            continue;
        }
        g.window_from = lo;
        g.window_to = hi;
        g.attack_goal_x = attack_goal_x(inp.tracks, &e.side, lo - 60.0, hi + 60.0);
        if let Some(t) = retreat_moment(inp.tracks, &e.side, g.attack_goal_x, lo, hi) {
            g.retreat_s = t;
        }
        find_scorer(&mut g, inp, e.kind == "7m_tor");
        if g.scorer_track >= 0 {
            if let Some(nf) = inp.number_of {
                g.scorer_number = nf(g.scorer_track, g.goal_s, inp.rosters.get(&e.side));
            }
        }
        g.is_match = g.scorer_number != 0 && g.scorer_number == g.report_number;
        if g.report_number > 0 && inp.number_of.is_some() {
            locate_reported(&mut g, inp, e.kind == "7m_tor");
        }
        out.push(g);
    }
    out
}

/// hand_goal: a goal whose moment was set by hand in the viewer: that moment, the report
/// scorer searched within HAND_SHOOTER_S of it, no board or clock.
fn hand_goal(g: &mut Goal, inp: &Input, t: f64, seven_m: bool) {
    g.goal_s = t;
    g.method = METHOD_HAND.into();
    g.window_from = t - HAND_SHOOTER_S;
    g.window_to = t + HAND_SHOOTER_S;
    g.attack_goal_x = attack_goal_x(inp.tracks, &g.side, t - 60.0, t + 60.0);
    if g.report_number > 0 && inp.number_of.is_some() {
        locate_reported(g, inp, seven_m);
    }
    if g.report_track >= 0 {
        g.scorer_track = g.report_track;
        g.scorer_number = g.report_number;
        g.scorer_dist_m = g.report_dist_m;
    }
    g.is_match = g.scorer_number != 0 && g.scorer_number == g.report_number;
}

/// Settings of retreat_moment.
/// the team counts as deep in the attacked half from this mean depth (metres from the
/// centre line)
pub const RETREAT_DEEP_M: f64 = 5.0;
/// the team stands this much further back after a goal (Mössingen: 15–27 m)
pub const RETREAT_MIN_DROP_M: f64 = 10.0;
/// when after the moment the team is measured again (throw-off)
pub const RETREAT_AFTER_S: [f64; 5] = [6.0, 7.0, 8.0, 9.0, 10.0];
/// moments whose drop is this close to the largest count as equal; the latest wins
pub const RETREAT_TIE_M: f64 = 0.5;
/// the nearest attacker counts this long before the retreat moment (the shot)
pub const SHOT_BEFORE_RETREAT_S: f64 = 4.0;

/// retreat_moment: when in [lo - 4 s, hi] the scoring team, standing deep in the attacked
/// half, last turned back into its own half for the throw-off, which every goal forces. Per
/// half second the mean x of its measured field players; the moment with the largest drop
/// of that depth 6–10 s later (the latest of near-equal ones). None without a drop of
/// RETREAT_MIN_DROP_M. Mössingen: within 2 s of the goal where the nearest attacker
/// agreed; where it did not (25:18, a foul 15 s before the goal) the retreat was right.
pub fn retreat_moment(ts: &Set, side: &str, gx: f64, lo: f64, hi: f64) -> Option<f64> {
    if gx == 0.0 {
        return None;
    }
    let (t0, t1) = (lo - 4.0, hi + RETREAT_AFTER_S[RETREAT_AFTER_S.len() - 1] + 0.5);
    let mut bins: BTreeMap<i64, (f64, usize)> = BTreeMap::new();
    for r in &ts.rows {
        if r.time_s < t0 || r.time_s > t1 || r.role != side || r.status != "gemessen" {
            continue;
        }
        let b = bins.entry((r.time_s * 2.0).floor() as i64).or_default();
        b.0 += r.xs * gx.signum();
        b.1 += 1;
    }
    let depth = |k: i64| bins.get(&k).filter(|b| b.1 >= 3).map(|b| b.0 / b.1 as f64);
    let mut best: Option<(f64, f64)> = None; // moment, drop
    let mut k = (t0 * 2.0).floor() as i64;
    while (k as f64) / 2.0 <= hi {
        if let Some(d0) = depth(k).filter(|d| *d >= RETREAT_DEEP_M) {
            let later =
                RETREAT_AFTER_S.iter().filter_map(|dt| depth(k + (dt * 2.0) as i64)).fold(f64::INFINITY, f64::min);
            let drop = d0 - later;
            if drop.is_finite() {
                match best {
                    Some((_, bd)) if drop < bd - RETREAT_TIE_M => {}
                    Some((_, bd)) => best = Some((k as f64 / 2.0, drop.max(bd))),
                    None => best = Some((k as f64 / 2.0, drop)),
                }
            }
        }
        k += 1;
    }
    best.filter(|b| b.1 >= RETREAT_MIN_DROP_M).map(|b| b.0)
}

/// find_scorer: (1) a ball flight that ends at the attacked goal inside the window, its
/// thrower is the scorer; (2) otherwise the moment the attacking team is deepest in front
/// of the goal before it turns back (all players run to the throw-off after a goal) and
/// the attacker nearest to the goal then; for 7m goals the attacker standing on the
/// 7m line.
fn find_scorer(g: &mut Goal, inp: &Input, seven_m: bool) {
    let gx = g.attack_goal_x;
    let team = g.side.clone();
    // (1) Ball flights ending near the goal line.
    let mut best: Option<&Flight> = None;
    for f in inp.flights {
        if f.to_s < g.window_from || f.from_s > g.window_to || f.from_track < 0 {
            continue;
        }
        if team_of(inp.tracks.role(f.from_track)) != team {
            continue;
        }
        if f.determined && (f.end[0] - gx).abs() < 3.0 && f.end[1].abs() < 4.0 && best.is_none_or(|b| f.to_s > b.to_s) {
            best = Some(f);
        }
    }
    if let Some(best) = best {
        g.goal_s = best.to_s;
        g.scorer_track = best.from_track;
        g.method = "ballflug".into();
        if let Some(p) = inp.tracks.position_at(best.from_track, best.end_frame) {
            g.scorer_dist_m = round1((p[0] - gx).hypot(p[1]));
        }
        return;
    }
    // (2) Tracks: per time step the attackers' distances to the goal.
    let mut ss: Vec<(f64, i64, f64)> = Vec::new();
    for r in &inp.tracks.rows {
        // Field players, measured positions only (predictions run on past the player).
        if r.time_s < g.window_from - 4.0 || r.time_s > g.window_to || r.role != team || r.status != "gemessen" {
            continue;
        }
        ss.push((r.time_s, r.track, (r.xs - gx).hypot(r.ys)));
    }
    if ss.is_empty() {
        g.note = "keine Feldspieler der werfenden Mannschaft im Zeitfenster gemessen".into();
        return;
    }
    if seven_m {
        // Thrower: attacker standing still near the 7m mark for >= 1 s.
        let mut cnt: HashMap<i64, i64> = HashMap::new();
        for r in &inp.tracks.rows {
            if r.time_s < g.window_from - 10.0 || r.time_s > g.window_to || r.role != team {
                continue;
            }
            if (r.xs - (gx - court::SEVEN_M_DIST.copysign(gx))).hypot(r.ys) < 1.5 {
                *cnt.entry(r.track).or_insert(0) += 1;
            }
        }
        let (mut bt, mut bc) = (-1, 0);
        for (&t, &c) in &cnt {
            if c > bc || (c == bc && t < bt) {
                bt = t;
                bc = c;
            }
        }
        if bc >= 15 {
            g.scorer_track = bt;
            g.method = "7m-position".into();
            g.scorer_dist_m = court::SEVEN_M_DIST;
            for s in &ss {
                if s.1 == bt {
                    g.goal_s = s.0;
                }
            }
            return;
        }
    }
    // Nearest attacker per 0.2 s bin; the goal moment is the last minimum before the
    // attackers turn back (distance grows by > 3 m afterwards).
    let mut bins: BTreeMap<i64, (f64, i64, f64)> = BTreeMap::new();
    for s in &ss {
        let k = (s.0 / 0.2).floor() as i64;
        match bins.get(&k) {
            Some(b) if !(s.2 < b.2) => {}
            _ => {
                bins.insert(k, *s);
            }
        }
    }
    let keys: Vec<i64> = bins.keys().copied().collect();
    let mut best_k: Option<i64> = None;
    let mut best_score = f64::INFINITY;
    for (i, k) in keys.iter().enumerate() {
        let b = bins[k];
        if b.0 < g.window_from || b.2 > 11.0 {
            continue;
        }
        if g.retreat_s > 0.0 && (b.0 < g.retreat_s - SHOT_BEFORE_RETREAT_S || b.0 > g.retreat_s + 1.0) {
            continue;
        }
        // Retreat: the nearest attacker 2-4 s later is clearly further away.
        let mut later = f64::NEG_INFINITY;
        for k2 in &keys[i + 1..] {
            let b2 = bins[k2];
            if b2.0 - b.0 > 4.0 {
                break;
            }
            if b2.0 - b.0 >= 1.5 {
                later = later.max(b2.2);
            }
        }
        let retreat = later - b.2;
        let score = b.2 - retreat.min(8.0);
        if score < best_score {
            best_score = score;
            best_k = Some(*k);
        }
    }
    let Some(best_k) = best_k else {
        g.note = "kein Angreifer näher als 11 m am Tor im Zeitfenster".into();
        return;
    };
    let b = bins[&best_k];
    g.goal_s = b.0;
    g.scorer_track = b.1;
    g.scorer_dist_m = round1(b.2);
    g.method = "naechster-angreifer".into();
}

/// SHOT_TIME_SLACK_S: around the estimated shot moment (find_scorer) a position of the
/// report scorer counts fully; further away each second costs SHOT_TIME_COST metres. Without
/// it the closest point of the whole window won, often a run at its start (Mössingen 0:1:
/// #14 at the line 10 s before the goal).
pub const SHOT_TIME_SLACK_S: f64 = 3.0;
pub const SHOT_TIME_COST: f64 = 1.5;

/// JUMP_S: a jump shot is in the air about this long; the take-off lies this far before the
/// landing (the closest point to the goal).
pub const JUMP_S: f64 = 0.5;

/// MAX_JUMP_M: a jump shot covers at most about this much ground; a scorer still running
/// fast before the landing took off this far from it, not JUMP_S earlier.
pub const MAX_JUMP_M: f64 = 1.5;

/// TAKE_OFF_BACK_S: how far before the landing the take-off is searched.
pub const TAKE_OFF_BACK_S: f64 = 4.0;

/// locate_reported finds the report's scorer in the window instead of guessing him: the
/// scoring side's field-player tracks that carry the report number, and the measured
/// position closest to the attacked goal near the shot moment (7m: closest to the 7m mark).
/// The shot position is the take-off, outside the goal area (see take_off).
fn locate_reported(g: &mut Goal, inp: &Input, seven_m: bool) {
    let gx = g.attack_goal_x;
    let mut target = [gx, 0.0];
    let mut from = g.window_from;
    if seven_m {
        // The thrower stands at the mark well before the shot (as in find_scorer).
        target[0] = gx - court::SEVEN_M_DIST.copysign(gx);
        from -= 10.0;
    }
    // The moment of the shot as the video shows it (the team running back, else the ball
    // flight or the nearest attacker turning back); a 7m thrower waits at the mark, his
    // time says nothing.
    let shot_s = match (seven_m, g.retreat_s > 0.0, g.goal_s >= 0.0) {
        (true, _, _) => None,
        (false, true, _) => Some(g.retreat_s),
        (false, false, true) => Some(g.goal_s),
        _ => None,
    };
    let roster = inp.rosters.get(&g.side);
    let number_of = inp.number_of.expect("number_of");
    let mut num: HashMap<(i64, i64), i64> = HashMap::new(); // number per track and second: NumberOf is not cheap
    let mut best = f64::INFINITY;
    let mut best_d = f64::INFINITY;
    for (i, r) in inp.tracks.rows.iter().enumerate() {
        if r.time_s < from || r.time_s > g.window_to || r.role != g.side || r.status != "gemessen" {
            continue;
        }
        let k = (r.track, r.time_s as i64);
        let n = *num.entry(k).or_insert_with(|| number_of(r.track, r.time_s, roster));
        if n != g.report_number || isolated(inp.tracks, r.track, i) {
            continue;
        }
        let d = (r.xs - target[0]).hypot(r.ys - target[1]);
        let late = shot_s.map_or(0.0, |t| ((r.time_s - t).abs() - SHOT_TIME_SLACK_S).max(0.0));
        let cost = d + SHOT_TIME_COST * late;
        if cost < best {
            best = cost;
            best_d = d;
            g.report_track = r.track;
            g.report_shot_s = r.time_s;
            g.report_shot = [r.xs, r.ys];
        }
    }
    if g.report_track < 0 {
        return;
    }
    if !seven_m {
        let (t, p) = take_off(inp.tracks, g.report_track, g.report_shot_s, g.report_shot, gx);
        g.report_shot_s = t;
        g.report_shot = p;
    }
    g.report_shot = [round1(g.report_shot[0]), round1(g.report_shot[1])];
    g.report_dist_m = round1((g.report_shot[0] - gx).hypot(g.report_shot[1]));
    g.report_plausible = (!seven_m && g.report_dist_m <= MAX_SHOT_DIST_M) || (seven_m && best_d <= 2.0);
}

/// ISOLATED_S: a measured position without another one of its track this close in time is
/// a stray detection the track picked up (Mössingen 0:1: one frame 8 m to the side).
pub const ISOLATED_S: f64 = 0.3;

/// isolated: row i of track has no other measured position of the track within ISOLATED_S.
fn isolated(ts: &Set, track: i64, i: usize) -> bool {
    let idx = ts.of_idx(track);
    let t = ts.rows[i].time_s;
    let from = idx.partition_point(|&j| ts.rows[j].time_s < t - ISOLATED_S);
    !idx[from..]
        .iter()
        .take_while(|&&j| ts.rows[j].time_s <= t + ISOLATED_S)
        .any(|&j| j != i && ts.rows[j].status == "gemessen")
}

/// TAKE_OFF_GAP_S: a longer gap in the track hides where exactly the scorer jumped off.
pub const TAKE_OFF_GAP_S: f64 = 0.6;

/// take_off: where a scorer landing at `land` (time t) jumped off, outside the goal area.
/// Landing outside (back court): the position JUMP_S (at most MAX_JUMP_M) before the landing, unless a gap in
/// the track hides it (then the landing). Landing inside (a player running in takes off
/// at the line): the last position outside before he entered the area; behind a gap in the
/// track the point where his way crosses the 6 m line. Inside all along (track starts
/// inside, fast break): the landing moved out onto the 6 m line.
pub fn take_off(ts: &Set, track: i64, t: f64, land: [f64; 2], gx: f64) -> (f64, [f64; 2]) {
    let outside = |p: [f64; 2]| goal_area_dist(gx, p[0], p[1]) >= court::GOAL_AREA_RADIUS;
    let before = ts
        .of_idx(track)
        .iter()
        .rev()
        .map(|&i| &ts.rows[i])
        .filter(|r| r.status == "gemessen" && r.time_s < t)
        .take_while(|r| r.time_s >= t - TAKE_OFF_BACK_S);
    let mut next = (t, land); // the position after r (in time)
    for r in before {
        let p = [r.xs, r.ys];
        let gap = next.0 - r.time_s > TAKE_OFF_GAP_S;
        if outside(land) {
            if gap {
                break;
            }
            if r.time_s <= t - JUMP_S || (p[0] - land[0]).hypot(p[1] - land[1]) >= MAX_JUMP_M {
                return (r.time_s, p);
            }
        } else if outside(p) {
            if !gap {
                return (r.time_s, p);
            }
            return crossing(gx, (r.time_s, p), next);
        }
        next = (r.time_s, p);
    }
    if outside(land) {
        return (t, land);
    }
    (t, onto_area_line(gx, land[0], land[1]))
}

/// crossing: where the straight way from a (outside the goal area) to b (inside) crosses
/// the 6 m line, and when.
fn crossing(gx: f64, a: (f64, [f64; 2]), b: (f64, [f64; 2])) -> (f64, [f64; 2]) {
    let at = |f: f64| [a.1[0] + f * (b.1[0] - a.1[0]), a.1[1] + f * (b.1[1] - a.1[1])];
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..30 {
        let mid = (lo + hi) / 2.0;
        let p = at(mid);
        if goal_area_dist(gx, p[0], p[1]) >= court::GOAL_AREA_RADIUS {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    (a.0 + lo * (b.0 - a.0), at(lo))
}

/// onto_area_line moves a point inside the goal area of the goal at gx straight out onto
/// its 6 m line.
fn onto_area_line(gx: f64, x: f64, y: f64) -> [f64; 2] {
    let base = [gx, y.clamp(-court::POST_Y, court::POST_Y)];
    let (mut dx, mut dy) = (x - base[0], y - base[1]);
    // towards the court
    if dx * gx > 0.0 {
        dx = 0.0;
    }
    let n = dx.hypot(dy);
    if n < 1e-6 {
        (dx, dy) = (-1f64.copysign(gx), 0.0);
    } else {
        (dx, dy) = (dx / n, dy / n);
    }
    [base[0] + court::GOAL_AREA_RADIUS * dx, base[1] + court::GOAL_AREA_RADIUS * dy]
}

/// goal_area_dist is the distance of a point to the goal line between the posts of the
/// goal at x = gx; the goal area is everything closer than 6 m.
fn goal_area_dist(gx: f64, x: f64, y: f64) -> f64 {
    let dy = f64::max(0.0, y.abs() - court::POST_Y);
    (x - gx).hypot(dy)
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

#[cfg(test)]
mod tests;
