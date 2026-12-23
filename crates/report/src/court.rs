use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde::{Deserialize, Serialize};

use hb_stats::gomath;
use hb_tracks::Set;

use crate::scenes::Scene;
use crate::{atof, atoi, hypot, most};

/// Positions on the court for the scene view: per scene the tracked people CourtFPS times
/// a second, numbers only. The page draws them as dots and moves them with the video (or on
/// its own clock on the page to pass on, which shows no picture of anybody).
pub const COURT_FPS: f64 = 10.0;

/// Roles on the court view, in this order: the page colours by index.
pub(crate) fn court_role(role: &str) -> Option<i64> {
    match role {
        "heim" => Some(0),
        "tw_heim" => Some(1),
        "gast" => Some(2),
        "tw_gast" => Some(3),
        "schiri" => Some(4),
        _ => None,
    }
}

/// CourtFrame is one moment: P holds per person an id, x and y in decimetres (court
/// coordinates, x along the court), role index, number (0 unknown) and flags: 1 the scorer,
/// 2 a goalkeeper out of the picture, 4 the player with the ball.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct CourtFrame {
    pub t: f64,
    pub p: Vec<i64>,
    /// the ball's floor point in decimetres, if known
    #[serde(skip_serializing_if = "Option::is_none")]
    pub b: Option<Vec<i64>>,
}

// The ball from ball_sam3.csv (`hb ball-sam3`, SAM 3.1): sightings from BallScore on, with
// gaps up to BallGapS bridged (a pass); who has it from possession.csv (`hb possession`).
pub const BALL_SCORE: f64 = 0.5;
pub const BALL_GAP_S: f64 = 0.5;
/// a holder estimate this close in time to a sample counts for it
pub const HOLDER_S: f64 = 0.15;
/// BallMaxMS: a thrown ball flies at most this fast (a youth shot: about 20 m/s). A
/// sighting no neighbour within BallGapS reaches at this speed is another ball or
/// something round: SAM finds spare balls and heads too.
pub const BALL_MAX_MS: f64 = 25.0;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct BallRow {
    pub t: f64,
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct HolderRow {
    pub t: f64,
    pub track: i64,
}

/// ballInfo is the ball and who holds it over the run, sorted by time.
#[derive(Debug, Clone, Default)]
pub(crate) struct BallInfo {
    pub balls: Vec<BallRow>,
    pub holders: Vec<HolderRow>,
    /// per scene the sightings on the ball's path; then modelBall draws it
    pub paths: Option<Vec<Vec<BallRow>>>,
    /// the camera's place (court metres, height) from calibration.json
    pub cam: Option<[f64; 3]>,
}

fn samples(s: &Scene) -> usize {
    // Go fuses (EndS-StartS)*CourtFPS + 1e-9.
    ((s.end_s - s.start_s).mul_add(COURT_FPS, 1e-9)).floor() as i64 as usize + 1
}

/// readBallInfo: the ball on its path over time (package balltrack) through each scene's
/// samples when ball_sam3_all.csv is there, else the strongest sighting per frame
/// (ball_sam3.csv).
pub(crate) fn read_ball_info(run_dir: &str, scenes: &[Scene]) -> BallInfo {
    let mut bi = BallInfo::default();
    let all = hb_balltrack::read_all(hb_gocompat::join_path(run_dir, hb_possession::BALL_SAM3_ALL));
    match all {
        Ok(all) if !all.is_empty() => {
            let mut paths = vec![Vec::new(); scenes.len()];
            #[derive(Deserialize, Default)]
            #[serde(default)]
            struct Cam {
                #[serde(rename = "C", deserialize_with = "hb_gocompat::null_as_empty")]
                c: Vec<f64>,
            }
            #[derive(Deserialize, Default)]
            #[serde(default)]
            struct Cal {
                camera: Cam,
            }
            if let Ok(b) = std::fs::read(hb_gocompat::join_path(run_dir, "calibration.json")) {
                if let Ok(cal) = serde_json::from_slice::<Cal>(&b) {
                    if cal.camera.c.len() == 3 {
                        bi.cam = Some([cal.camera.c[0], cal.camera.c[1], cal.camera.c[2]]);
                    }
                }
            }
            for (i, s) in scenes.iter().enumerate() {
                let n = samples(s);
                let times: Vec<f64> = (0..n).map(|k| s.start_s + k as f64 / COURT_FPS).collect();
                for (k, c) in hb_balltrack::path(&all, &times, hb_balltrack::default_params()).iter().enumerate() {
                    if let Some(c) = c {
                        if !c.x.is_nan() && !c.y.is_nan() {
                            paths[i].push(BallRow { t: times[k], x: c.x, y: c.y });
                        }
                    }
                }
            }
            bi.paths = Some(paths);
        }
        _ => {
            let rows = crate::read_csv(&hb_gocompat::join_path(run_dir, hb_possession::BALL_SAM3_CSV)).unwrap_or_default();
            for r in &rows {
                let g = |k: &str| atof(r.get(k).map(|s| s.as_str()).unwrap_or(""));
                let (x, y) = (g("x"), g("y"));
                if g("score") >= BALL_SCORE && !x.is_nan() && !y.is_nan() {
                    bi.balls.push(BallRow { t: g("time_s"), x, y });
                }
            }
        }
    }
    let rows = crate::read_csv(&hb_gocompat::join_path(run_dir, hb_possession::POSSESSION_CSV)).unwrap_or_default();
    for r in &rows {
        if r.get("state").map(|s| s.as_str()) == Some("halter") {
            bi.holders.push(HolderRow {
                t: atof(r.get("time_s").map(|s| s.as_str()).unwrap_or("")),
                track: atoi(r.get("track").map(|s| s.as_str()).unwrap_or("")),
            });
        }
    }
    hb_gocompat::sort::slice(&mut bi.balls, |a, b| a.t < b.t);
    hb_gocompat::sort::slice(&mut bi.holders, |a, b| a.t < b.t);
    bi.balls = plausible_balls(&bi.balls);
    bi
}

/// plausibleBalls keeps the sightings that another within BallGapS reaches at BallMaxMS.
pub(crate) fn plausible_balls(bs: &[BallRow]) -> Vec<BallRow> {
    let reach = |a: &BallRow, b: &BallRow| {
        let dt = (b.t - a.t).abs();
        dt > 0.0 && dt <= BALL_GAP_S && hypot(b.x - a.x, b.y - a.y) <= BALL_MAX_MS * dt
    };
    const W: usize = 5 * 2; // int(BallGapS*CourtFPS)*2
    let mut out = Vec::new();
    for (i, b) in bs.iter().enumerate() {
        for j in i.saturating_sub(W)..bs.len().min(i + W + 1) {
            if j != i && reach(&bs[i.min(j)], &bs[i.max(j)]) {
                out.push(*b);
                break;
            }
        }
    }
    out
}

impl BallInfo {
    /// ballAt is the ball at t: a sighting within half a sample, else between two sightings
    /// at most BallGapS apart that one ball can join.
    fn ball_at(&self, t: f64) -> Option<(f64, f64)> {
        let i = self.balls.partition_point(|b| b.t < t) as i64;
        let half = 0.5 / COURT_FPS;
        for j in [i - 1, i] {
            if j >= 0 && (j as usize) < self.balls.len() && (self.balls[j as usize].t - t).abs() <= half {
                return Some((self.balls[j as usize].x, self.balls[j as usize].y));
            }
        }
        if i > 0 && (i as usize) < self.balls.len() {
            let (a, b) = (self.balls[i as usize - 1], self.balls[i as usize]);
            if b.t - a.t <= BALL_GAP_S && hypot(b.x - a.x, b.y - a.y) <= BALL_MAX_MS * (b.t - a.t) {
                let w = (t - a.t) / (b.t - a.t);
                return Some(((b.x - a.x).mul_add(w, a.x), (b.y - a.y).mul_add(w, a.y)));
            }
        }
        None
    }

    /// holderAt is the track holding the ball at t, -1 none.
    fn holder_at(&self, t: f64) -> i64 {
        let i = self.holders.partition_point(|h| h.t < t) as i64;
        let (mut best, mut bd) = (-1, HOLDER_S);
        for j in [i - 1, i] {
            if j >= 0 && (j as usize) < self.holders.len() && (self.holders[j as usize].t - t).abs() <= bd {
                best = self.holders[j as usize].track;
                bd = (self.holders[j as usize].t - t).abs();
            }
        }
        best
    }
}

// The tracker reports only some of the people in each frame, carries one player on two
// tracks in turn (never both in one frame) and hands him to a new track when it loses him.
// Drawn frame by frame, dots vanish and reappear several times a second. Per scene each
// track is therefore sampled on its own, and tracks are joined into people: tracks of one
// role that run together, and a track that starts where another ended shortly before.
/// a track is interpolated over gaps between its rows up to this
pub const TRACK_GAP_S: f64 = 0.6;
/// tracks closer than this on average while both run are one person ...
pub const SAME_M: f64 = 1.0;
/// ... this, when both read the same number (one per team) ...
pub const SAME_NUMBER_M: f64 = 3.0;
/// ... at least this often each
pub const MIN_READS: i64 = 2;
/// a track may continue another that ended at most this long before ...
pub const MAX_GAP_S: f64 = 1.0;
/// ... and at most this far away ...
pub const REACH_M: f64 = 1.0;
/// ... plus this per second in between (a sprint)
pub const REACH_PER_S: f64 = 8.0;
/// people seen shorter are tracker noise
#[allow(dead_code)]
pub const MIN_SEEN_S: f64 = 0.3;
/// samples each side of the moving average
pub const SMOOTH_WINDOW: usize = 2;

/// int(MaxGapS*CourtFPS) (Go constant arithmetic: exact)
const MAX_GAP_SAMPLES: i64 = (MAX_GAP_S * COURT_FPS) as i64;
/// MinSeenS*CourtFPS (exact 3, not 0.3*10 in floating point)
const MIN_SEEN_SAMPLES: f64 = 3.0;

/// tracklet is one track inside a scene, sampled.
#[derive(Debug, Clone)]
pub(crate) struct Tracklet {
    track: i64,
    role: i64,
    /// per sample, NaN where the track does not run
    x: Vec<f64>,
    y: Vec<f64>,
    first: i64,
    last: i64,
    votes: BTreeMap<i64, i64>,
}

/// courtFrames samples the tracks inside each scene's clip every 1/CourtFPS seconds, joins
/// them into people, smooths their paths and puts them on the places the rules allow.
pub(crate) fn court_frames(ts: &Set, scenes: &[Scene], bi: &BallInfo) -> Vec<Vec<CourtFrame>> {
    let mut out = Vec::with_capacity(scenes.len());
    for (i, s) in scenes.iter().enumerate() {
        let n = samples(s);
        let tls = tracklets(ts, s.start_s, n);
        let mut scorer = BTreeSet::new();
        for f in s.tracks.split_whitespace() {
            if let Ok(tr) = hb_events::atoi(f) {
                scorer.insert(tr);
            }
        }
        let holder: Vec<i64> = (0..n).map(|k| bi.holder_at(s.start_s + k as f64 / COURT_FPS)).collect();
        let mut fr = slots(
            paths(&join(&tls), &tls, n, &scorer),
            n,
            s.start_s,
            s.caps,
            &s.side,
            s.number,
            guess_keepers(ts, s),
            &holder,
        );
        if let Some(paths) = &bi.paths {
            crate::ballmodel::model_ball(&mut fr, &paths[i], s, bi.cam.as_ref());
            out.push(fr);
            continue;
        }
        for f in fr.iter_mut() {
            if let Some((x, y)) = bi.ball_at(f.t) {
                f.b = Some(vec![(x * 10.0).round() as i64, (y * 10.0).round() as i64]);
            }
        }
        out.push(fr);
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Obs {
    t: f64,
    x: f64,
    y: f64,
}

/// tracklets samples every track with a role on the court view that runs in the n samples
/// from startS.
fn tracklets(ts: &Set, start_s: f64, n: usize) -> Vec<Tracklet> {
    let end_s = start_s + (n - 1) as f64 / COURT_FPS;
    let mut rows: BTreeMap<i64, Vec<Obs>> = BTreeMap::new();
    let mut roles: HashMap<i64, BTreeMap<i64, i64>> = HashMap::new();
    let mut votes: HashMap<i64, BTreeMap<i64, i64>> = HashMap::new();
    for r in &ts.rows {
        let Some(role) = court_role(&r.role) else { continue };
        if r.time_s < start_s - TRACK_GAP_S || r.time_s > end_s + TRACK_GAP_S {
            continue;
        }
        rows.entry(r.track).or_default().push(Obs { t: r.time_s, x: r.xs, y: r.ys });
        *roles.entry(r.track).or_default().entry(role).or_insert(0) += 1;
        let v = votes.entry(r.track).or_default();
        if r.number > 0 && r.time_s >= start_s && r.time_s <= end_s {
            *v.entry(r.number).or_insert(0) += 1;
        }
    }
    let half = 0.5 / COURT_FPS;
    let mut out = Vec::new();
    for (&tr, os) in rows.iter_mut() {
        hb_gocompat::sort::slice(os, |a, b| a.t < b.t);
        let mut tl = Tracklet {
            track: tr,
            role: most(&roles[&tr]),
            x: nans(n),
            y: nans(n),
            first: -1,
            last: 0,
            votes: votes[&tr].clone(),
        };
        let mut j = 0;
        for k in 0..n {
            let t = start_s + k as f64 / COURT_FPS;
            while j + 1 < os.len() && os[j + 1].t <= t {
                j += 1;
            }
            let (a, b) = (os[j], os[(j + 1).min(os.len() - 1)]);
            if (a.t - t).abs() < half && (b.t > t + half || a == b) {
                tl.x[k] = a.x;
                tl.y[k] = a.y;
            } else if a.t <= t && b.t > t && b.t - a.t <= TRACK_GAP_S {
                let w = (t - a.t) / (b.t - a.t);
                // Go fuses a.x+(b.x-a.x)*w (FMADD).
                tl.x[k] = (b.x - a.x).mul_add(w, a.x);
                tl.y[k] = (b.y - a.y).mul_add(w, a.y);
            } else if (b.t - t).abs() < half {
                tl.x[k] = b.x;
                tl.y[k] = b.y;
            } else {
                continue;
            }
            if tl.first < 0 {
                tl.first = k as i64;
            }
            tl.last = k as i64;
        }
        if tl.first >= 0 {
            out.push(tl);
        }
    }
    out
}

/// join groups tracklets into people (union-find), cheapest pairs first, as long as every
/// two tracklets of a group that run at the same time run together.
fn join(tls: &[Tracklet]) -> Vec<Vec<usize>> {
    struct Edge {
        a: usize,
        b: usize,
        cost: f64,
    }
    let mut edges = Vec::new();
    for a in 0..tls.len() {
        for b in a + 1..tls.len() {
            if tls[a].role != tls[b].role {
                continue;
            }
            if let Some(d) = together(&tls[a], &tls[b]) {
                edges.push(Edge { a, b, cost: d });
            } else if let Some(d) = continues(&tls[a], &tls[b]) {
                edges.push(Edge { a, b, cost: d });
            }
        }
    }
    // sort.SliceStable by cost
    edges.sort_by(|x, y| {
        if x.cost < y.cost {
            std::cmp::Ordering::Less
        } else if y.cost < x.cost {
            std::cmp::Ordering::Greater
        } else {
            std::cmp::Ordering::Equal
        }
    });
    let mut group: Vec<usize> = (0..tls.len()).collect();
    let mut members: BTreeMap<usize, Vec<usize>> = (0..tls.len()).map(|i| (i, vec![i])).collect();
    for e in &edges {
        let (ga, gb) = (group[e.a], group[e.b]);
        if ga == gb || !compatible(tls, &members[&ga], &members[&gb]) {
            continue;
        }
        let mb = members.remove(&gb).unwrap();
        for &m in &mb {
            group[m] = ga;
        }
        members.get_mut(&ga).unwrap().extend(mb);
    }
    let mut out: Vec<Vec<usize>> = members
        .into_values()
        .map(|mut ms| {
            ms.sort_unstable();
            ms
        })
        .collect();
    out.sort_by_key(|ms| ms[0]);
    out
}

/// together: a and b run at the same time and on average within SameM, or SameNumberM
/// when they read the same number.
fn together(a: &Tracklet, b: &Tracklet) -> Option<f64> {
    let mut limit = SAME_M;
    let (na, nb) = (most(&a.votes), most(&b.votes));
    if na > 0
        && na == nb
        && a.votes.get(&na).copied().unwrap_or(0) >= MIN_READS
        && b.votes.get(&nb).copied().unwrap_or(0) >= MIN_READS
    {
        limit = SAME_NUMBER_M;
    }
    let (mut sum, mut n) = (0.0, 0);
    let mut k = a.first.max(b.first);
    while k <= a.last.min(b.last) {
        let ku = k as usize;
        if !a.x[ku].is_nan() && !b.x[ku].is_nan() {
            sum += hypot(a.x[ku] - b.x[ku], a.y[ku] - b.y[ku]);
            n += 1;
        }
        k += 1;
    }
    if n == 0 || sum / n as f64 > limit {
        return None;
    }
    Some(sum / n as f64)
}

/// continues: one starts within MaxGapS after the other ended, within reach.
fn continues<'a>(mut a: &'a Tracklet, mut b: &'a Tracklet) -> Option<f64> {
    if b.first < a.first {
        std::mem::swap(&mut a, &mut b);
    }
    let gap = b.first - a.last;
    if gap <= 0 || gap > MAX_GAP_SAMPLES {
        return None;
    }
    let d = hypot(a.x[a.last as usize] - b.x[b.first as usize], a.y[a.last as usize] - b.y[b.first as usize]);
    if d > REACH_M + REACH_PER_S * gap as f64 / COURT_FPS {
        return None;
    }
    Some(SAME_M + d) // after every pair that runs together
}

/// compatible: no two tracklets of the joined group run at the same time apart, nor follow
/// each other out of reach.
fn compatible(tls: &[Tracklet], ga: &[usize], gb: &[usize]) -> bool {
    for &a in ga {
        for &b in gb {
            let (ta, tb) = (&tls[a], &tls[b]);
            let overlap = ta.first.max(tb.first) <= ta.last.min(tb.last);
            if overlap {
                if together(ta, tb).is_none() {
                    return false;
                }
            } else if continues(ta, tb).is_none() {
                // Apart in time: fine if far apart in time (another tracklet bridges them).
                let (first, second) = if tb.first < ta.first { (tb, ta) } else { (ta, tb) };
                let gap = second.first - first.last;
                let d = hypot(
                    first.x[first.last as usize] - second.x[second.first as usize],
                    first.y[first.last as usize] - second.y[second.first as usize],
                );
                if d > REACH_M + REACH_PER_S * gap as f64 / COURT_FPS {
                    return false;
                }
            }
        }
    }
    true
}

/// path is one person of a scene: his tracklets averaged per sample, gaps up to MaxGapS
/// filled, smoothed; NaN where he is not known.
#[derive(Debug, Clone, Default)]
pub(crate) struct Path {
    pub role: i64,
    pub number: i64,
    pub seen: i64,
    pub x: Vec<f64>,
    pub y: Vec<f64>,
    /// carries a scorer track of the scene
    pub scorer: bool,
    pub tracks: BTreeSet<i64>,
    /// numbers read on its tracks
    pub votes: BTreeMap<i64, i64>,
}

/// paths builds the people's paths, dropping the briefly seen.
fn paths(people: &[Vec<usize>], tls: &[Tracklet], n: usize, scorer_tracks: &BTreeSet<i64>) -> Vec<Path> {
    let mut out = Vec::new();
    for ms in people {
        let (mut x, mut y) = (nans(n), nans(n));
        let mut votes = BTreeMap::new();
        let mut p = Path { role: tls[ms[0]].role, ..Default::default() };
        for &m in ms {
            p.tracks.insert(tls[m].track);
            for (&num, &c) in &tls[m].votes {
                *votes.entry(num).or_insert(0) += c;
            }
            p.scorer = p.scorer || scorer_tracks.contains(&tls[m].track);
        }
        p.number = most(&votes);
        p.votes = votes;
        for k in 0..n {
            let (mut sx, mut sy, mut c) = (0.0, 0.0, 0);
            for &m in ms {
                if !tls[m].x[k].is_nan() {
                    sx += tls[m].x[k];
                    sy += tls[m].y[k];
                    c += 1;
                }
            }
            if c > 0 {
                x[k] = sx / c as f64;
                y[k] = sy / c as f64;
                p.seen += 1;
            }
        }
        if (p.seen as f64) < MIN_SEEN_SAMPLES {
            continue;
        }
        p.x = nans(n);
        p.y = nans(n);
        for run in runs(&x) {
            fill(&mut x, run[0], run[1]);
            fill(&mut y, run[0], run[1]);
            let (xs, ys) = (smooth(&x, run[0], run[1]), smooth(&y, run[0], run[1]));
            p.x[run[0]..=run[1]].copy_from_slice(&xs[run[0]..=run[1]]);
            p.y[run[0]..=run[1]].copy_from_slice(&ys[run[0]..=run[1]]);
        }
        out.push(p);
    }
    out
}

// Who may be on the court at once (IHF rule 4:1): per team seven players, at most one of
// them in goal (a team may swap its goalkeeper for a seventh field player); a suspension
// or disqualification takes one off for two minutes (16:3, 16:8). And the two referees.
pub const PLAYERS_ON_COURT: i64 = 7;
pub const REFEREES: usize = 2;
pub const SUSPENSION_S: i64 = 120;
/// a slot whose person is gone this long goes off when someone new comes on
pub const RELEASE_S: f64 = 1.5;
/// a goalkeeper out of the picture stands where he was seen this close in time
pub const KEEPER_LOOK_S: f64 = 60.0;
/// ... averaged over this many rows nearest in time
pub const KEEPER_ROWS: usize = 15;
/// a goalkeeper further from the centre line than this is at his goal
pub const KEEPER_AT_GOAL_X: f64 = 12.0;

/// keeperGuess is where a team's goalkeeper stands while the camera does not show his goal:
/// where he was seen just before or after the scene.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct KeeperGuess {
    x: f64,
    y: f64,
    number: i64,
    ok: bool,
}

/// guessKeepers finds per team (home, away) the goalkeeper rows nearest in time to the
/// scene, within KeeperLookS.
fn guess_keepers(ts: &Set, s: &Scene) -> [KeeperGuess; 2] {
    let mut rows: [Vec<(f64, usize)>; 2] = [Vec::new(), Vec::new()];
    for (i, r) in ts.rows.iter().enumerate() {
        let t = match r.role.as_str() {
            "tw_heim" => 0,
            "tw_gast" => 1,
            _ => continue,
        };
        let d = gomath::max(gomath::max(0.0, s.start_s - r.time_s), r.time_s - s.end_s);
        if d <= KEEPER_LOOK_S {
            rows[t].push((d, i));
        }
    }
    let mut out = [KeeperGuess::default(); 2];
    for t in 0..2 {
        let rs = &mut rows[t];
        if rs.is_empty() {
            continue;
        }
        // sort.SliceStable by d
        rs.sort_by(|a, b| {
            if a.0 < b.0 {
                std::cmp::Ordering::Less
            } else if b.0 < a.0 {
                std::cmp::Ordering::Greater
            } else {
                std::cmp::Ordering::Equal
            }
        });
        rs.truncate(KEEPER_ROWS);
        let nr = rs.len() as f64;
        let mut votes = BTreeMap::new();
        for &(_, i) in rs.iter() {
            let r = &ts.rows[i];
            out[t].x += r.xs / nr;
            out[t].y += r.ys / nr;
            if r.number > 0 {
                *votes.entry(r.number).or_insert(0) += 1;
            }
        }
        out[t].number = most(&votes);
        out[t].ok = true;
    }
    out
}

/// slot is one place on the court: a team's player (field or goal) or a referee. Each
/// sample it takes the path it had or, when that is gone, the nearest within reach of where
/// it was; unassigned it glides from its last place to its next. The slots a scene starts
/// with stand from its beginning, and all stand to its end, unless a slot whose person is
/// gone is released for a newcomer nobody can reach (a substitution, the goalkeeper swapped
/// for a field player): it goes off, and a new slot comes on there.
#[derive(Debug, Clone)]
struct Slot {
    x: Vec<f64>,
    y: Vec<f64>,
    role: Vec<i64>,
    number: Vec<i64>,
    scorer: Vec<bool>,
    /// assigned a path in this sample
    taken: Vec<bool>,
    /// the path it carries (held over unassigned samples), -1 none
    path_at: Vec<i64>,
    /// samples drawn
    start: usize,
    end: usize,
    last_path: i64,
    last_k: usize,
    ever_taken: bool,
    /// until taken: the team's goalkeeper is in the scene, this place waits for him
    keeper_only: bool,
    /// a goalkeeper out of the picture, where he was seen shortly before or after
    assumed: bool,
}

impl Slot {
    fn new(n: usize, start: usize) -> Slot {
        Slot {
            x: nans(n),
            y: nans(n),
            role: vec![0; n],
            number: vec![0; n],
            scorer: vec![false; n],
            taken: vec![false; n],
            path_at: vec![-1; n],
            start,
            end: n - 1,
            last_path: -1,
            last_k: 0,
            ever_taken: false,
            keeper_only: false,
            assumed: false,
        }
    }

    fn take(&mut self, k: usize, c: usize, p: &Path) {
        // A goalkeeper is on the court all along; anyone else first seen late comes on then.
        if !self.ever_taken && k as i64 > MAX_GAP_SAMPLES && p.role != 1 && p.role != 3 {
            self.start = k; // comes on later: not drawn before (missed briefly at the start: drawn)
        }
        self.x[k] = p.x[k];
        self.y[k] = p.y[k];
        self.role[k] = p.role;
        self.number[k] = p.number;
        self.scorer[k] = p.scorer;
        self.last_path = c as i64;
        self.last_k = k;
        self.ever_taken = true;
        self.taken[k] = true;
        self.path_at[k] = c as i64;
    }

    /// keeperAtGoal: the slot's person was last a goalkeeper at his goal.
    fn keeper_at_goal(&self) -> bool {
        let r = self.role[self.last_k];
        self.ever_taken && (r == 1 || r == 3) && self.x[self.last_k].abs() > KEEPER_AT_GOAL_X
    }

    /// near: the slot has its person within MaxGapS of sample k.
    fn near(&self, k: usize) -> bool {
        let gap = MAX_GAP_SAMPLES as usize;
        let lo = k.saturating_sub(gap);
        let hi = (self.taken.len() - 1).min(k + gap);
        (lo..=hi).any(|j| self.taken[j])
    }

    /// hold gives each unassigned sample the role, number and scorer mark of the last
    /// assigned one before it (the first after it at the start).
    fn hold(&mut self) {
        let mut src: Option<usize> = self.taken.iter().position(|&t| t);
        for k in 0..self.taken.len() {
            if self.taken[k] {
                src = Some(k);
            } else if let Some(s) = src {
                self.number[k] = self.number[s];
                self.scorer[k] = self.scorer[s];
                self.role[k] = self.role[s];
                self.path_at[k] = self.path_at[s];
            }
        }
    }
}

/// uniqueNumbers gives each number of a team to one person at a time: misread numbers made
/// two players #11 at once. The most reads win; a path left without one of its numbers
/// shows none.
pub(crate) fn unique_numbers(ps: &mut [Path]) {
    struct Claim {
        p: usize,
        num: i64,
        reads: i64,
    }
    let mut cs = Vec::new();
    for (i, p) in ps.iter_mut().enumerate() {
        p.number = 0;
        for (&num, &c) in &p.votes {
            cs.push(Claim { p: i, num, reads: c });
        }
    }
    // a total order: (reads desc, path, number)
    cs.sort_by(|a, b| b.reads.cmp(&a.reads).then(a.p.cmp(&b.p)).then(a.num.cmp(&b.num)));
    let team = |p: &Path| (p.role / 2).min(2); // heim, gast; referees apart
    let overlap = |a: &Path, b: &Path| (0..a.x.len()).any(|k| !a.x[k].is_nan() && !b.x[k].is_nan());
    let mut done = vec![false; ps.len()];
    for c in &cs {
        if done[c.p] {
            continue;
        }
        let mut free = true;
        for j in 0..ps.len() {
            if j != c.p && done[j] && ps[j].number == c.num && team(&ps[j]) == team(&ps[c.p]) && overlap(&ps[j], &ps[c.p]) {
                free = false;
                break;
            }
        }
        if free {
            ps[c.p].number = c.num;
            done[c.p] = true;
        }
    }
}

/// slots draws the paths of a scene into the frames, at most caps[team] players per team
/// and Referees referees. A team whose goalkeeper is not in the scene but was seen close to
/// it in time (keepers) has him there, drawn as assumed, on one of its places.
#[allow(clippy::too_many_arguments)]
fn slots(
    mut ps: Vec<Path>,
    n: usize,
    start_s: f64,
    caps: [i64; 2],
    scorer_side: &str,
    scorer_number: i64,
    keepers: [KeeperGuess; 2],
    holder: &[i64],
) -> Vec<CourtFrame> {
    unique_numbers(&mut ps);
    let mut all: Vec<Slot> = Vec::new();
    for (team, roles) in [[0i64, 1], [2, 3]].iter().enumerate() {
        let mut places = caps[team];
        if !any_role(&ps, roles[1]) && keepers[team].ok && places > 0 {
            let g = keepers[team];
            let mut sl = Slot::new(n, 0);
            for k in 0..n {
                sl.x[k] = g.x;
                sl.y[k] = g.y;
                sl.role[k] = roles[1];
                sl.number[k] = g.number;
                sl.taken[k] = true;
            }
            sl.ever_taken = true;
            sl.assumed = true;
            all.push(sl);
            places -= 1;
        }
        all.extend(assign(&ps, roles, places.max(0) as usize, n));
    }
    all.extend(assign(&ps, &[4], REFEREES, n));
    let mut frames: Vec<CourtFrame> = (0..n)
        .map(|k| CourtFrame { t: ((start_s + k as f64 / COURT_FPS) * 100.0).round() / 100.0, ..Default::default() })
        .collect();
    let any_scorer = ps.iter().any(|p| p.scorer);
    // One scorer: when the tracker carries him on two paths at once, the slot that carries
    // him longest.
    let (mut best, mut best_n) = (-1i64, 0);
    for (i, sl) in all.iter().enumerate() {
        let n = (0..sl.scorer.len()).filter(|&k| sl.scorer[k] && sl.taken[k]).count();
        if n > best_n {
            best = i as i64;
            best_n = n;
        }
    }
    let mut next_id = all.len() as i64 + 1;
    let mut held: Vec<Vec<usize>> = vec![Vec::new(); n]; // per sample the entries of places held for somebody gone
    for (id, sl) in all.iter_mut().enumerate() {
        if !sl.ever_taken {
            continue;
        }
        let mut dot = id as i64 + 1; // a new dot when the place goes to somebody with another number
        if !sl.assumed {
            glide(&mut sl.x);
            glide(&mut sl.y);
            limit_speed(&mut sl.x, &mut sl.y);
            sl.hold();
        }
        for k in sl.start..=sl.end {
            let mut flag = 0;
            let role = sl.role[k];
            let team = if role == 2 || role == 3 { "gast" } else { "heim" };
            // Without the scorer's track in the scene: his number in his team.
            if (sl.scorer[k] && id as i64 == best)
                || (!any_scorer && role < 4 && team == scorer_side && sl.number[k] == scorer_number && scorer_number > 0)
            {
                flag = 1;
            }
            if sl.assumed || (role == 1 || role == 3) && !sl.near(k) {
                flag |= 2; // a goalkeeper out of the picture
            }
            let h = holder[k];
            if h >= 0 && !sl.assumed && sl.path_at[k] >= 0 && ps[sl.path_at[k] as usize].tracks.contains(&h) {
                flag |= 4; // has the ball
            }
            if k > sl.start && sl.number[k] != sl.number[k - 1] && sl.number[k] > 0 && sl.number[k - 1] > 0 {
                dot = next_id;
                next_id += 1;
            }
            if !sl.taken[k] {
                held[k].push(frames[k].p.len());
            }
            frames[k].p.extend_from_slice(&[
                dot,
                (sl.x[k] * 10.0).round() as i64,
                (sl.y[k] * 10.0).round() as i64,
                role,
                sl.number[k],
                flag,
            ]);
        }
    }
    // A place held for somebody gone shows no number another one carries.
    for (k, f) in frames.iter_mut().enumerate() {
        for &e in &held[k] {
            let mut j = 0;
            while j + 5 < f.p.len() {
                if j != e && f.p[j + 4] == f.p[e + 4] && f.p[j + 3] / 2 == f.p[e + 3] / 2 {
                    f.p[e + 4] = 0;
                    break;
                }
                j += 6;
            }
        }
    }
    frames.into_iter().filter(|f| !f.p.is_empty()).collect()
}

fn any_role(ps: &[Path], role: i64) -> bool {
    ps.iter().any(|p| p.role == role)
}

/// assign runs nSlots slots over the paths of the given roles (a team's field players and
/// goalkeeper share them). A slot not yet taken takes the longest seen free path, a
/// goalkeeper first; a taken one its path again, and only when that is gone the nearest
/// within reach of where it was.
fn assign(ps: &[Path], roles: &[i64], n_slots: usize, n: usize) -> Vec<Slot> {
    let mut cand: Vec<usize> = (0..ps.len()).filter(|&i| roles.contains(&ps[i].role)).collect();
    let keeper = |c: usize| ps[c].role == 1 || ps[c].role == 3;
    // sort.SliceStable by seen desc
    cand.sort_by(|a, b| ps[*b].seen.cmp(&ps[*a].seen));
    let mut sls: Vec<Slot> = (0..n_slots).map(|_| Slot::new(n, 0)).collect();
    // A goalkeeper seen in the scene has a place even if he shows up after the others.
    if n_slots > 0 && cand.iter().any(|&c| keeper(c)) {
        sls[0].keeper_only = true;
    }
    struct Pair {
        s: usize,
        c: usize,
        cost: f64,
    }
    let release = (RELEASE_S * COURT_FPS) as i64; // 15
    for k in 0..n {
        let mut pairs: Vec<Pair> = Vec::new();
        for (si, sl) in sls.iter().enumerate() {
            if sl.end < k {
                continue;
            }
            for &c in &cand {
                let p = &ps[c];
                if p.x[k].is_nan() {
                    continue;
                }
                if !sl.ever_taken && sl.keeper_only && !keeper(c) {
                    // Waits for the goalkeeper.
                } else if !sl.ever_taken {
                    let mut cost = 2e6 - p.seen as f64; // after every taken slot, the longest seen first
                    if keeper(c) {
                        cost -= 1e6;
                    }
                    pairs.push(Pair { s: si, c, cost });
                } else if sl.last_path == c as i64 {
                    pairs.push(Pair { s: si, c, cost: 0.0 });
                } else if !ps[sl.last_path as usize].x[k].is_nan() {
                    // Its own person is still there: it does not change to another.
                } else if sl.keeper_at_goal() && !keeper(c) {
                    // A goalkeeper out of the picture at his goal does not become a field player.
                } else {
                    // Only to whom it could have run to since.
                    let gap = (k - sl.last_k) as f64 / COURT_FPS;
                    let d = hypot(p.x[k] - sl.x[sl.last_k], p.y[k] - sl.y[sl.last_k]);
                    // Go fuses ReachM+ReachPerS*gap (FMADD).
                    if d <= REACH_PER_S.mul_add(gap, REACH_M) {
                        pairs.push(Pair { s: si, c, cost: d });
                    }
                }
            }
        }
        // sort.SliceStable by cost
        pairs.sort_by(|a, b| {
            if a.cost < b.cost {
                std::cmp::Ordering::Less
            } else if b.cost < a.cost {
                std::cmp::Ordering::Greater
            } else {
                std::cmp::Ordering::Equal
            }
        });
        let mut used_s: BTreeSet<usize> = BTreeSet::new();
        let mut used_c: BTreeSet<usize> = BTreeSet::new();
        for pr in &pairs {
            if used_s.contains(&pr.s) || used_c.contains(&pr.c) {
                continue;
            }
            used_s.insert(pr.s);
            used_c.insert(pr.c);
            sls[pr.s].take(k, pr.c, &ps[pr.c]);
        }
        // Someone new nobody could take: he comes on for the slot gone longest, if gone
        // longer than ReleaseS.
        for &c in &cand {
            if used_c.contains(&c) || ps[c].x[k].is_nan() {
                continue;
            }
            let (mut gone, mut idle) = (-1i64, release);
            for (si, sl) in sls.iter().enumerate() {
                // A goalkeeper last seen at his goal is out of the picture, not off the court:
                // he leaves through the substitution area by the centre line.
                if sl.end >= k
                    && sl.ever_taken
                    && !used_s.contains(&si)
                    && !sl.keeper_at_goal()
                    && ps[sl.last_path as usize].x[k].is_nan()
                    && (k - sl.last_k) as i64 > idle
                {
                    gone = si as i64;
                    idle = (k - sl.last_k) as i64;
                }
            }
            if gone < 0 {
                break;
            }
            sls[gone as usize].end = k - 1;
            let mut ns = Slot::new(n, k);
            ns.take(k, c, &ps[c]);
            sls.push(ns);
            used_s.insert(sls.len() - 1);
            used_c.insert(c);
        }
    }
    sls
}

/// glide fills the unknown samples: linear between known ones, the nearest known before
/// the first and after the last.
fn glide(v: &mut [f64]) {
    let (mut first, mut last) = (None, 0);
    for k in 0..v.len() {
        if !v[k].is_nan() {
            if first.is_none() {
                first = Some(k);
            }
            last = k;
        }
    }
    let Some(first) = first else { return };
    fill(v, first, last);
    for k in 0..first {
        v[k] = v[first];
    }
    for k in last + 1..v.len() {
        v[k] = v[last];
    }
}

/// limitSpeed lets a path move at most ReachPerS: where the averaged tracks or a change of
/// person would jump, the dot runs after instead.
fn limit_speed(x: &mut [f64], y: &mut [f64]) {
    let step = REACH_PER_S / COURT_FPS;
    for k in 1..x.len() {
        let (dx, dy) = (x[k] - x[k - 1], y[k] - y[k - 1]);
        let d = hypot(dx, dy);
        if d > step {
            x[k] = x[k - 1] + dx * step / d;
            y[k] = y[k - 1] + dy * step / d;
        }
    }
}

/// runs are the stretches of v that are known, joined over gaps up to MaxGapS.
fn runs(v: &[f64]) -> Vec<[usize; 2]> {
    let mut out: Vec<[usize; 2]> = Vec::new();
    for k in 0..v.len() {
        if v[k].is_nan() {
            continue;
        }
        match out.last_mut() {
            Some(l) if (k - l[1]) as i64 <= MAX_GAP_SAMPLES => l[1] = k,
            _ => out.push([k, k]),
        }
    }
    out
}

/// fill interpolates linearly over the unknown samples between first and last.
fn fill(v: &mut [f64], first: usize, last: usize) {
    let mut prev = first;
    for k in first + 1..=last {
        if v[k].is_nan() {
            continue;
        }
        for j in prev + 1..k {
            v[j] = v[prev] + (v[k] - v[prev]) * (j - prev) as f64 / (k - prev) as f64;
        }
        prev = k;
    }
}

/// smooth is a centred moving average over first..last, shorter at the ends.
fn smooth(v: &[f64], first: usize, last: usize) -> Vec<f64> {
    let mut out = vec![0.0; v.len()];
    for k in first..=last {
        let (a, b) = (first.max(k.saturating_sub(SMOOTH_WINDOW)), last.min(k + SMOOTH_WINDOW));
        let mut sum = 0.0;
        for &x in &v[a..=b] {
            sum += x;
        }
        out[k] = sum / (b - a + 1) as f64;
    }
    out
}

pub(crate) fn nans(n: usize) -> Vec<f64> {
    vec![f64::NAN; n]
}

#[cfg(test)]
pub(crate) mod testing {
    pub(crate) use super::{BallInfo, BallRow, HolderRow, Path, court_frames, plausible_balls, unique_numbers};
}
