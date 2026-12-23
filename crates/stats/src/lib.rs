//! Package stats derives match statistics from tracks, ball and goals: distance and
//! speed per player, heatmaps, defensive formations, possession and passes. No OpenCV
//! (images are drawn with the standard library). Port of internal/stats.

use std::collections::{BTreeMap, HashMap};
use std::fmt;

use hb_court as court;
use hb_teams as teams;
use hb_tracks::Set;

pub mod gomath;
mod goflate;
pub mod gopng;
mod images;
mod possession;
mod run;
mod shots;

pub use images::*;
pub use possession::*;
pub use run::*;
pub use shots::*;

use gomath::hypot;

// Speed bands (m/s).
pub const WALK_MAX: f64 = 2.0;
pub const TROT_MAX: f64 = 4.0;
pub const RUN_MAX: f64 = 5.5;
/// below: measurement noise, counts as standing
pub const STILL_MAX: f64 = 0.3;
/// seconds above RunMax
pub const SPRINT_MIN: f64 = 1.0;
/// no distance over gaps
pub const MAX_GAP_S: f64 = 0.5;

/// PlayerKey identifies a player: team side and number, or the track id if unknown.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PlayerKey {
    pub team: String,
    /// 0 = unknown, then Track identifies
    pub number: i64,
    pub track: i64,
    pub role: String,
}

impl fmt::Display for PlayerKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.number > 0 {
            write!(f, "{} #{}", self.team, self.number)
        } else {
            write!(f, "{} Weg {}", self.role, self.track)
        }
    }
}

/// KeyOf returns the player key of a track.
pub fn key_of(role: &str, number: i64, track: i64) -> PlayerKey {
    let mut t = teams::team_of(role).to_string();
    if number > 0 && !t.is_empty() {
        return PlayerKey { team: t, number, track: 0, role: role.into() };
    }
    if t.is_empty() {
        t = role.into();
    }
    PlayerKey { team: t, number: 0, track, role: role.into() }
}

/// Running is the distance statistics of one player.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Running {
    pub key: PlayerKey,
    pub measured_s: f64,
    pub distance_m: f64,
    pub max_speed: f64,
    /// walk, trot, run, sprint (seconds)
    pub band_s: [f64; 4],
    pub sprints: i64,
}

impl Running {
    /// MeanSpeed in m/s over the measured time.
    pub fn mean_speed(&self) -> f64 {
        if self.measured_s == 0.0 {
            return 0.0;
        }
        self.distance_m / self.measured_s
    }
}

/// RunningStats computes the distance statistics per player from the smoothed tracks.
pub fn running_stats(ts: &Set) -> Vec<Running> {
    // Go collects from a map (random order) before sorting; here in order of first
    // appearance (track id), which only matters for exact ties.
    let mut order: Vec<PlayerKey> = Vec::new();
    let mut acc: HashMap<PlayerKey, Running> = HashMap::new();
    for id in ts.tracks() {
        let idx = ts.of_idx(id);
        if idx.len() < 2 {
            continue;
        }
        let rows: Vec<&hb_tracks::Row> = idx.iter().map(|&i| &ts.rows[i]).collect();
        let k = key_of(&rows[0].role, rows[0].number, id);
        if k.role == teams::REFEREE || k.role == teams::UNKNOWN {
            continue;
        }
        if !acc.contains_key(&k) {
            order.push(k.clone());
            acc.insert(k.clone(), Running { key: k.clone(), ..Default::default() });
        }
        let r = acc.get_mut(&k).unwrap();
        let mut fast = 0.0;
        let mut a = rows[0];
        for i in 1..rows.len() {
            let b = rows[i];
            let dt = b.time_s - a.time_s;
            if b.time_s - rows[i - 1].time_s > MAX_GAP_S {
                a = b;
                fast = 0.0;
                continue;
            }
            // Speeds over at least 0.2 s: frame-to-frame differences are mostly noise.
            if dt < 0.2 {
                continue;
            }
            let mut d = hypot(b.xs - a.xs, b.ys - a.ys);
            a = b;
            let mut v = d / dt;
            if v < STILL_MAX {
                d = 0.0;
                v = 0.0;
            }
            if v > 10.0 {
                // implausible jump (identity switch): skip
                continue;
            }
            r.measured_s += dt;
            r.distance_m += d;
            r.max_speed = gomath::max(r.max_speed, v);
            if v < WALK_MAX {
                r.band_s[0] += dt;
            } else if v < TROT_MAX {
                r.band_s[1] += dt;
            } else if v < RUN_MAX {
                r.band_s[2] += dt;
            } else {
                r.band_s[3] += dt;
            }
            if v >= RUN_MAX {
                fast += dt;
                if fast >= SPRINT_MIN && fast - dt < SPRINT_MIN {
                    r.sprints += 1;
                }
            } else {
                fast = 0.0;
            }
        }
    }
    let mut out: Vec<Running> = order.iter().map(|k| acc[k].clone()).collect();
    hb_gocompat::sort::slice(&mut out, |a, b| {
        if a.key.team != b.key.team {
            return a.key.team < b.key.team;
        }
        a.distance_m > b.distance_m
    });
    out
}

/// Formation of a defending team during one defensive phase.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Formation {
    /// defending side
    pub team: String,
    pub from_s: f64,
    pub to_s: f64,
    pub goal_x: f64,
    /// 6:0, 5:1, 4:2, 3:3, 3:2:1, 1:5, andere, unbekannt
    pub name: String,
    pub defenders: i64,
    /// median distance in front of the 6 m line per defender
    pub depths: Vec<f64>,
    /// share of the moments with this shape (0 when named from depths)
    pub share: f64,
    /// median depth of the front-most defender: > ~1 m is a pushed-up defence
    pub front_m: f64,
    /// back number of the forward player of 5:1 / 3:2:1 (0 unknown)
    pub tip: i64,
}

// Shape of a defence per moment (change guest-formation): the six defenders sorted by depth
// in front of the 6 m line form lines wherever two neighbours are more than LINE_GAP_M apart;
// the counts per line from the goal outwards name the shape. A phase gets the most frequent
// shape if it holds in at least SHAPE_MIN_SHARE of the moments with six defenders.
pub const LINE_GAP_M: f64 = 1.3;
pub const SHAPE_MIN_SHARE: f64 = 0.3;
pub const SHAPE_MIN_FRAMES: i64 = 30;
/// defenders further out are not counted
pub const SHAPE_MAX_DEPTH_M: f64 = 10.0;

fn shape_name(key: &str) -> &'static str {
    match key {
        "6" => "6:0",
        "5-1" => "5:1",
        "4-2" => "4:2",
        "3-3" => "3:3",
        "3-2-1" => "3:2:1",
        "1-5" => "1:5",
        _ => "",
    }
}

/// shape_of names the shape of six depths (any order) and returns the index of the single
/// forward player of 5:1 and 3:2:1 (-1 otherwise).
pub(crate) fn shape_of(depths: &[f64]) -> (&'static str, i64) {
    let mut idx: Vec<usize> = (0..depths.len()).collect();
    hb_gocompat::sort::slice(&mut idx, |a, b| depths[*a] < depths[*b]);
    let mut lines = vec![1];
    for k in 1..idx.len() {
        if depths[idx[k]] - depths[idx[k - 1]] > LINE_GAP_M {
            lines.push(1);
        } else {
            *lines.last_mut().unwrap() += 1;
        }
    }
    let parts: Vec<String> = lines.iter().map(|n| n.to_string()).collect();
    let name = shape_name(&parts.join("-"));
    let mut tip = -1;
    if name == "5:1" || name == "3:2:1" {
        tip = idx[idx.len() - 1] as i64;
    }
    (name, tip)
}

/// a team defends with at most six field players.
pub const MAX_DEFENDERS: usize = 6;

/// separates identities by back number from track ids in the defender map.
const NUMBER_KEY: i64 = 1 << 20;

fn sort_float64s(v: &mut [f64]) {
    // sort.Float64s: NaN first, else ascending (values here are never NaN).
    v.sort_by(|a, b| match (a.is_nan(), b.is_nan()) {
        (true, true) => std::cmp::Ordering::Equal,
        (true, false) => std::cmp::Ordering::Less,
        (false, true) => std::cmp::Ordering::Greater,
        _ => a.partial_cmp(b).unwrap(),
    });
}

/// Formations finds defensive phases (at least 5 field players of a team within 11 m
/// of their own goal for >= 3 s) and classifies the formation from the defenders' depth
/// in front of the 6 m line.
/// Per-phase accumulators of formations. Go keeps them in maps (random iteration: ties
/// between equally long pieces and equally frequent tips are random there); sorted here.
#[derive(Default)]
struct PhaseState {
    depths: BTreeMap<i64, Vec<f64>>,
    shape_n: BTreeMap<&'static str, i64>,
    tips: BTreeMap<i64, i64>,
    fronts: Vec<f64>,
    moments: i64,
}

pub fn formations(ts: &Set, goal_x: &HashMap<String, f64>) -> Vec<Formation> {
    formations_by(ts, |team, _| goal_x.get(team).copied())
}

/// formations_by is formations with the defended goal per team and time (it changes at
/// half time).
pub fn formations_by(ts: &Set, goal_x: impl Fn(&str, f64) -> Option<f64>) -> Vec<Formation> {
    // Per frame: field players per team and their distance to the own goal.
    struct Obs {
        t: f64,
        tracks: Vec<(i64, f64)>, // map track -> distance (insertion order; last write wins)
    }
    impl Obs {
        fn set(&mut self, track: i64, d: f64) {
            if let Some(e) = self.tracks.iter_mut().find(|e| e.0 == track) {
                e.1 = d;
            } else {
                self.tracks.push((track, d));
            }
        }
    }
    let mut frames: HashMap<i64, HashMap<String, Obs>> = HashMap::new();
    let mut fnums: Vec<i64> = Vec::new();
    for r in &ts.rows {
        let team = teams::team_of(&r.role);
        if team.is_empty() || r.role != team {
            continue; // field players only
        }
        let Some(gx) = goal_x(team, r.time_s) else { continue };
        let d = hypot(r.xs - gx, gomath::max(0.0, r.ys.abs() - court::POST_Y)) - court::GOAL_AREA_RADIUS;
        let f = frames.entry(r.frame).or_insert_with(|| {
            fnums.push(r.frame);
            HashMap::new()
        });
        let o = f.entry(team.to_string()).or_insert_with(|| Obs { t: r.time_s, tracks: Vec::new() });
        // One player per identity: the back number joins the pieces of a player, without a
        // number the track stands for him.
        let key = if r.number != 0 { NUMBER_KEY + r.number } else { r.track };
        o.set(key, d);
    }
    fnums.sort_unstable();
    let mut out = Vec::new();
    for team in [teams::HOME, teams::GUEST] {
        let mut cur: Option<Formation> = None;
        let mut st = PhaseState::default();
        let flush = |cur: &mut Option<Formation>, st: &mut PhaseState, out: &mut Vec<Formation>| {
            if let Some(c) = cur.as_mut()
                && c.to_s - c.from_s >= 3.0
            {
                // The MAX_DEFENDERS players seen longest in the phase; short pieces, spectators
                // and referees counted as field players drop out.
                let mut all: Vec<&mut Vec<f64>> = st.depths.values_mut().filter(|ds| ds.len() >= 10).collect();
                hb_gocompat::sort::slice(&mut all, |a, b| a.len() > b.len());
                let mut med = Vec::new();
                for ds in all.into_iter().take(MAX_DEFENDERS) {
                    sort_float64s(ds);
                    med.push(ds[ds.len() / 2]);
                }
                sort_float64s(&mut med);
                c.defenders = med.len() as i64;
                c.name = classify(&med).into();
                c.depths = med;
                let (mut best, mut bn) = ("", 0i64);
                for (n, &cnt) in &st.shape_n {
                    if cnt > bn || cnt == bn && *n < best {
                        best = n;
                        bn = cnt;
                    }
                }
                if st.moments >= SHAPE_MIN_FRAMES {
                    c.share = (bn as f64 / st.moments as f64 * 100.0).round() / 100.0;
                    if !best.is_empty() && bn as f64 >= SHAPE_MIN_SHARE * st.moments as f64 {
                        c.name = best.into();
                    } else {
                        c.name = "andere".into();
                    }
                    sort_float64s(&mut st.fronts);
                    c.front_m = (st.fronts[st.fronts.len() / 2] * 10.0).round() / 10.0;
                    let mut tn = 0;
                    for (&k, &cnt) in &st.tips {
                        if cnt > tn && k >= NUMBER_KEY {
                            c.tip = k - NUMBER_KEY;
                            tn = cnt;
                        }
                    }
                    if c.name != "5:1" && c.name != "3:2:1" {
                        c.tip = 0;
                    }
                }
                out.push(c.clone());
            }
            *cur = None;
            *st = PhaseState::default();
        };
        for f in &fnums {
            let o = frames.get(f).and_then(|m| m.get(team));
            let mut n = 0;
            if let Some(o) = o {
                n = o.tracks.iter().filter(|e| e.1 < 5.0).count();
            }
            if n >= 5 {
                let o = o.unwrap();
                let gx = goal_x(team, o.t).unwrap_or(0.0);
                if cur.as_ref().is_some_and(|c| c.goal_x != gx) {
                    flush(&mut cur, &mut st, &mut out); // the teams changed ends
                }
                let c = cur.get_or_insert_with(|| Formation {
                    team: team.into(),
                    from_s: o.t,
                    goal_x: gx,
                    ..Default::default()
                });
                c.to_s = o.t;
                let mut ids = Vec::new();
                let mut ds = Vec::new();
                for &(id, d) in &o.tracks {
                    if d < 6.0 {
                        st.depths.entry(id).or_default().push(d);
                    }
                    if d < SHAPE_MAX_DEPTH_M {
                        ids.push(id);
                        ds.push(d);
                    }
                }
                if ds.len() == MAX_DEFENDERS {
                    st.moments += 1;
                    let (name, tip) = shape_of(&ds);
                    if !name.is_empty() {
                        *st.shape_n.entry(name).or_default() += 1;
                    }
                    if tip >= 0 {
                        *st.tips.entry(ids[tip as usize]).or_default() += 1;
                    }
                    st.fronts.push(ds.iter().copied().fold(f64::INFINITY, f64::min));
                }
            } else if let (Some(c), Some(o)) = (cur.as_ref(), o)
                && o.t - c.to_s > 1.0
            {
                flush(&mut cur, &mut st, &mut out);
            }
        }
        flush(&mut cur, &mut st, &mut out);
    }
    hb_gocompat::sort::slice(&mut out, |a, b| a.from_s < b.from_s);
    out
}

/// classify names a formation from the defenders' depths (m in front of the 6 m line).
fn classify(depths: &[f64]) -> &'static str {
    if depths.len() < 5 {
        return "unbekannt";
    }
    let (mut front, mut far) = (0, 0);
    for &d in depths {
        if d > 2.5 {
            front += 1;
        }
        if d > 5.0 {
            far += 1;
        }
    }
    match (front, far) {
        (0, _) => "6:0",
        (1, 0) => "5:1",
        (2, 0) => "4:2",
        (3, 1) => "3:2:1",
        _ => "andere",
    }
}

#[cfg(test)]
mod tests;
