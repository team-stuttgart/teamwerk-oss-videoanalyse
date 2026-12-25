//! Corner suggestions of the goals (corners.json): where the ball entered the goal, from ball
//! sightings around each goal. SAM 3.1 looks frame by frame at a short window per goal (the
//! run's ball search sees every 5th frame and misses most shots), until the answer is settled;
//! ball.csv adds its sightings. Each sighting's viewing ray meets the attacked goal plane at (b, h); the
//! suggestion is where the ball stays inside the goal over a few frames in a row (it arrived
//! and lies in the net), as a corner 1–9 like `hb shots` gives for a click.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use anyhow::{Result, anyhow};
use hb_la::V3;
use serde::{Deserialize, Serialize};

pub const FORMAT_VERSION: i64 = 1;
pub const CORNERS_JSON: &str = "corners.json";

/// Ball diameter (size 2 and 3 balls: 17.5–19 cm).
pub const BALL_DIAMETER_M: f64 = 0.185;
/// SAM detections below this score are no sighting.
pub const MIN_SCORE: f64 = 0.2;
/// A SAM box this much smaller or larger than a ball in the goal plane is something else
/// (a ball at the bench, a head); blur stretches a flying ball.
pub const SIZE_RATIO: [f64; 2] = [0.4, 2.5];
/// Frames in a row (gaps up to RUN_GAP_S) the ball must stay within RUN_SPREAD_M.
pub const RUN_MIN: usize = 3;
pub const RUN_GAP_S: f64 = 0.15;
pub const RUN_SPREAD_M: f64 = 0.4;
/// Window around the shot: from shortly before the report scorer's shot moment until the
/// ball is surely in the goal; wider when only the goal moment is known.
pub const BEFORE_SHOT_S: f64 = 0.3;
pub const AFTER_SHOT_S: f64 = 2.0;
pub const AROUND_GOAL_S: [f64; 2] = [1.5, 2.5];
/// A sighting this near (px) to where ball.csv sees the ball held is in a player's hand.
pub const HELD_PX: f64 = 25.0;
/// A sighting inside the box of a person standing this far (m) in front of the goal line is
/// in a hand (shooter, referee), its ray only passes the goal; the goalkeeper on the line
/// does not count.
pub const IN_FRONT_M: f64 = 1.5;
/// Something seen in the goal before the shot is no ball of this shot (a ball stuck in the
/// net, a lamp behind it): later sightings within FIXTURE_M of it are dropped.
pub const FIXTURE_M: f64 = 0.3;
/// Seen before the shot: earlier than this before the shot moment (its time is a guess).
pub const BEFORE_SHOT_MARGIN_S: f64 = 0.1;
/// With a known shot moment the ball is in the goal within this time (a 9 m shot takes
/// about 0.5 s); later it rolls out again or the goalkeeper fetches it.
pub const MAX_FLIGHT_S: f64 = 1.2;

/// A ball sighting in the window of a goal.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sighting {
    pub frame: i64,
    pub time_s: f64,
    pub u: f64,
    pub v: f64,
    /// box size (px), 0 unknown (ball.csv)
    pub size: f64,
    pub score: f64,
    /// "sam" or "ball"
    pub source: String,
}

/// Where the ball entered the goal.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Suggestion {
    pub frame: i64,
    pub time_s: f64,
    /// width from the shooter's left post (0–3 m) and height (0–2 m)
    pub b: f64,
    pub h: f64,
    /// 1–9 like a numeric keypad
    pub corner: i64,
    /// frames of the run and the largest distance of one from (b, h)
    pub frames: usize,
    pub spread_m: f64,
    /// the ball in the image at `frame`
    pub u: f64,
    pub v: f64,
}

/// The corner search of one goal.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GoalCorner {
    pub seq: i64,
    /// "links" or "rechts"
    pub goal: String,
    pub from_frame: i64,
    pub to_frame: i64,
    /// SAM 3.1 looked at the window, as far as the answer needed it
    pub sam: bool,
    /// the frames SAM looked at, as ranges [first, last]; none in files from before 0.3.2,
    /// where `sam` means the whole window
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub looked: Vec<[i64; 2]>,
    /// shot moment (report scorer) or goal moment the window is built around
    pub shot_s: f64,
    pub sightings: Vec<Sighting>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suggestion: Option<Suggestion>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct File {
    pub format_version: i64,
    pub goals: Vec<GoalCorner>,
}

/// read loads corners.json of a run; an empty file when there is none.
pub fn read(run_dir: impl AsRef<Path>) -> Result<File> {
    let p = run_dir.as_ref().join(CORNERS_JSON);
    match fs::read(&p) {
        Ok(b) => serde_json::from_slice(&b).map_err(|e| anyhow!("{}: {e}", p.display())),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(File::default()),
        Err(e) => Err(e.into()),
    }
}

/// suggestions are the corners by report seq.
pub fn suggestions(f: &File) -> BTreeMap<i64, Suggestion> {
    f.goals.iter().filter_map(|g| g.suggestion.clone().map(|s| (g.seq, s))).collect()
}

/// A sighting in the goal plane.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Hit {
    pub frame: i64,
    pub time_s: f64,
    pub b: f64,
    pub h: f64,
    /// image point and SAM score (0: ball.csv)
    pub u: f64,
    pub v: f64,
    pub score: f64,
}

fn median(mut xs: Vec<f64>) -> f64 {
    xs.sort_by(f64::total_cmp);
    let n = xs.len();
    if n % 2 == 1 { xs[n / 2] } else { (xs[n / 2 - 1] + xs[n / 2]) / 2.0 }
}

/// suggest finds the first run of RUN_MIN frames in a row (gaps up to RUN_GAP_S) whose
/// sightings inside the goal stay within RUN_SPREAD_M of each other, and returns the median
/// of its first frames. Hits must lie inside the goal frame; several per frame are fine
/// (the one nearest to the run is taken).
pub fn suggest(hits: &[Hit]) -> Option<Suggestion> {
    let mut frames: BTreeMap<i64, Vec<Hit>> = BTreeMap::new();
    for h in hits {
        frames.entry(h.frame).or_default().push(*h);
    }
    let fs: Vec<(i64, Vec<Hit>)> = frames.into_iter().collect();
    for i in 0..fs.len() {
        for start in &fs[i].1 {
            let mut run = vec![*start];
            let (mut sb, mut sh) = (start.b, start.h);
            for (_, hs) in &fs[i + 1..] {
                let last = run.last().unwrap();
                if hs[0].time_s - last.time_s > RUN_GAP_S {
                    break;
                }
                let (cb, ch) = (sb / run.len() as f64, sh / run.len() as f64);
                let d = |x: &Hit| (x.b - cb).hypot(x.h - ch);
                let near = hs.iter().min_by(|a, b| d(a).total_cmp(&d(b))).unwrap();
                if d(near) > RUN_SPREAD_M {
                    break;
                }
                run.push(*near);
                sb += near.b;
                sh += near.h;
            }
            if run.len() < RUN_MIN {
                continue;
            }
            let head = &run[..run.len().min(HEAD)];
            let b = median(head.iter().map(|x| x.b).collect());
            let h = median(head.iter().map(|x| x.h).collect());
            let spread = run.iter().map(|x| (x.b - b).hypot(x.h - h)).fold(0.0, f64::max);
            return Some(Suggestion {
                frame: run[0].frame,
                time_s: run[0].time_s,
                b: (b * 100.0).round() / 100.0,
                h: (h * 100.0).round() / 100.0,
                corner: hb_shotgeo::corner_from_goal(b.clamp(0.0, 2.99), h.clamp(0.0, 1.99)),
                frames: run.len(),
                spread_m: (spread * 100.0).round() / 100.0,
                u: run[0].u,
                v: run[0].v,
            });
        }
    }
    None
}

/// Frames the median of a suggestion is taken over.
const HEAD: usize = 5;

/// settled tells whether later frames can still change what `suggest` finds in `hits`, the
/// hits up to `now`: the first steady run has all the frames its place is taken from, or no
/// run is open any more and a new one would start after `latest`. (Only the length and spread
/// of a run may still grow.)
pub fn settled(hits: &[Hit], now: f64, latest: f64) -> bool {
    // a run goes on only over gaps up to RUN_GAP_S
    let closed = !hits.iter().any(|h| now - h.time_s <= RUN_GAP_S);
    match suggest(hits) {
        // an earlier start has failed by now, it would have at least as many frames
        Some(s) => s.frames >= HEAD || s.time_s > latest || closed,
        None => now > latest && closed,
    }
}

/// Options of `hb corners`.
#[derive(Debug, Clone)]
pub struct Options {
    /// look with SAM 3.1 (Apple-Silicon build); false: ball.csv only
    pub sam: bool,
    /// detect again even where corners.json has the window already
    pub fresh: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options { sam: true, fresh: false }
    }
}

/// latest moment the ball may enter the goal: MAX_FLIGHT_S after a known shot moment.
fn latest_entry(g: &hb_goals::Goal) -> f64 {
    if g.report_plausible && g.report_shot_s >= 0.0 { g.report_shot_s + MAX_FLIGHT_S } else { f64::INFINITY }
}

/// window of a goal in video seconds and the moment it is built around, None without a time.
fn window(g: &hb_goals::Goal) -> Option<(f64, f64, f64)> {
    if g.report_plausible && g.report_shot_s >= 0.0 {
        return Some((g.report_shot_s - BEFORE_SHOT_S, g.report_shot_s + AFTER_SHOT_S, g.report_shot_s));
    }
    (g.goal_s >= 0.0).then(|| (g.goal_s - AROUND_GOAL_S[0], g.goal_s + AROUND_GOAL_S[1], g.goal_s))
}

/// without_fixtures drops sightings at a spot of the goal where something was seen before
/// the shot (only_after: the earliest time a ball of this shot can be in the goal).
pub fn without_fixtures(hits: &[Hit], only_after: f64) -> Vec<Hit> {
    let before: Vec<&Hit> = hits.iter().filter(|h| h.time_s < only_after).collect();
    hits.iter()
        .filter(|h| h.time_s >= only_after && !before.iter().any(|f| (f.b - h.b).hypot(f.h - h.h) < FIXTURE_M))
        .copied()
        .collect()
}

/// A person box with the floor x of the feet.
#[derive(Debug, Clone, Copy)]
struct Box {
    x1: f64,
    y1: f64,
    x2: f64,
    y2: f64,
    x: f64,
}

/// A ball.csv row.
struct BallRow {
    time_s: f64,
    u: f64,
    v: f64,
    score: f64,
    held: bool,
}

fn read_ball(path: &Path) -> Result<BTreeMap<i64, BallRow>> {
    let mut out = BTreeMap::new();
    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(out),
        Err(e) => return Err(e.into()),
    };
    let mut lines = text.lines();
    let head: Vec<&str> = lines.next().unwrap_or_default().split(',').collect();
    let col = |n: &str| head.iter().position(|h| *h == n).ok_or_else(|| anyhow!("ball.csv: Spalte {n} fehlt"));
    let (cf, ct, cu, cv, cs, ch) =
        (col("frame")?, col("time_s")?, col("u")?, col("v")?, col("score")?, col("holder_track")?);
    for l in lines {
        let f: Vec<&str> = l.split(',').collect();
        let num = |i: usize| f.get(i).and_then(|s| s.parse::<f64>().ok()).unwrap_or(f64::NAN);
        let Ok(frame) = f.get(cf).unwrap_or(&"").parse::<i64>() else { continue };
        let held = f.get(ch).is_some_and(|s| !s.is_empty());
        out.insert(frame, BallRow { time_s: num(ct), u: num(cu), v: num(cv), score: num(cs), held });
    }
    Ok(out)
}

/// hits_of puts the sightings of a goal into its plane: inside the goal frame (up to the
/// plausible margin), SAM boxes of a ball's size there, not where ball.csv sees it held.
fn hits_of(
    gc: &GoalCorner,
    geo: &hb_geometry::CourtGeometry,
    held: &HashMap<i64, (f64, f64)>,
    people: &HashMap<i64, Vec<Box>>,
) -> Vec<Hit> {
    let gx = hb_court::goal_x(&gc.goal);
    let mut out = Vec::new();
    for s in &gc.sightings {
        if held.get(&s.frame).is_some_and(|&(u, v)| (u - s.u).hypot(v - s.v) < HELD_PX) {
            continue;
        }
        let in_hand =
            |p: &&Box| (gx - p.x).abs() > IN_FRONT_M && s.u >= p.x1 && s.u <= p.x2 && s.v >= p.y1 && s.v <= p.y2;
        if people.get(&s.frame).is_some_and(|ps| ps.iter().any(|p| in_hand(&p))) {
            continue;
        }
        let Some(r) = geo.rotation(s.frame) else { continue };
        let (intr, c) = (geo.intr_at(s.frame), geo.c_at(s.frame));
        let d = hb_camera::pixel_to_world_ray(&intr, &r, [s.u, s.v]);
        if d[0].abs() < 1e-12 {
            continue;
        }
        let k = (gx - c[0]) / d[0];
        if k <= 0.0 {
            continue;
        }
        let p = c.add(d.scale(k));
        let (b, h) = hb_shotgeo::goal_coords(&gc.goal, p[1], p[2]);
        if hb_shotgeo::outside_distance(b, h) > hb_shotgeo::PLAUSIBLE_OUTSIDE_M {
            continue;
        }
        if s.size > 0.0 {
            let want = intr.f * BALL_DIAMETER_M / p.sub(c).norm();
            let ratio = s.size / want;
            if ratio < SIZE_RATIO[0] || ratio > SIZE_RATIO[1] {
                continue;
            }
        }
        out.push(Hit { frame: s.frame, time_s: s.time_s, b, h, u: s.u, v: s.v, score: s.score });
    }
    out
}

/// run is `hb corners`: a corner suggestion per goal of goals.json into corners.json.
pub fn run(run_dir: &str, opt: &Options) -> Result<File> {
    let run = hb_rundir::load(run_dir)?;
    let geo = hb_geometry::load_calibration(run_dir)?;
    let dir = Path::new(run_dir);
    #[derive(Deserialize, Default)]
    #[serde(default)]
    struct GoalsFile {
        goals: Vec<hb_goals::Goal>,
    }
    let gp = dir.join("goals.json");
    let gf: GoalsFile = match fs::read(&gp) {
        Ok(b) => serde_json::from_slice(&b).map_err(|e| anyhow!("{}: {e}", gp.display()))?,
        Err(e) if e.kind() == ErrorKind::NotFound => {
            return Err(hb_usererr::user_err!("goals.json fehlt (zuerst `hb goals`)"));
        }
        Err(e) => return Err(e.into()),
    };
    let old: HashMap<i64, GoalCorner> = read(dir)?.goals.into_iter().map(|g| (g.seq, g)).collect();
    let ball = read_ball(&dir.join("ball.csv"))?;
    let held: HashMap<i64, (f64, f64)> = ball.iter().filter(|(_, b)| b.held).map(|(&f, b)| (f, (b.u, b.v))).collect();
    let mut by_time: Vec<(f64, i64)> = geo.poses.values().map(|p| (p.time_s, p.frame)).collect();
    by_time.sort_by(|a, b| a.0.total_cmp(&b.0));
    let frame_at = |t: f64| by_time.partition_point(|x| x.0 < t);

    // person boxes of the goal windows
    let windows: Vec<(f64, f64, f64)> = gf.goals.iter().filter_map(window).collect();
    let mut people: HashMap<i64, Vec<Box>> = HashMap::new();
    let dp = dir.join("detections.csv");
    if dp.is_file() {
        for p in hb_detections::read_people(&dp)? {
            if p.x.is_finite() && windows.iter().any(|w| p.time_s >= w.0 - 0.1 && p.time_s <= w.1 + 0.1) {
                people.entry(p.frame).or_default().push(Box { x1: p.x1, y1: p.y1, x2: p.x2, y2: p.y2, x: p.x });
            }
        }
    }
    let mut out = File { format_version: FORMAT_VERSION, goals: Vec::new() };
    let mut sam_ok = opt.sam;
    let mut sam_note = String::new();
    let mut sam: Option<hb_sam3::Session> = None;
    for g in &gf.goals {
        let Some((t0, t1, shot_s)) = window(g) else { continue };
        if g.attack_goal_x == 0.0 {
            continue;
        }
        let (i0, i1) = (frame_at(t0), frame_at(t1));
        if i0 >= by_time.len() || i1 <= i0 {
            continue;
        }
        let (from_frame, to_frame) = (by_time[i0].1, by_time[i1 - 1].1);
        let mut gc = GoalCorner {
            seq: g.seq,
            goal: if g.attack_goal_x < 0.0 { "links" } else { "rechts" }.into(),
            from_frame,
            to_frame,
            shot_s,
            ..Default::default()
        };
        for (&f, b) in ball.range(from_frame..=to_frame) {
            if !b.held && b.u.is_finite() && b.v.is_finite() {
                gc.sightings.push(Sighting {
                    frame: f,
                    time_s: b.time_s,
                    u: b.u,
                    v: b.v,
                    size: 0.0,
                    score: b.score,
                    source: "ball".into(),
                });
            }
        }
        // frames SAM looked at in an earlier run are not looked at again
        let mut looked: BTreeSet<i64> = BTreeSet::new();
        if let Some(o) = old.get(&g.seq).filter(|o| !opt.fresh && o.sam) {
            let whole = [[o.from_frame, o.to_frame]];
            let ranges = if o.looked.is_empty() { &whole[..] } else { &o.looked[..] };
            looked = ranges.iter().flat_map(|r| r[0]..=r[1]).filter(|f| (from_frame..=to_frame).contains(f)).collect();
            gc.sightings.extend(o.sightings.iter().filter(|s| s.source == "sam" && looked.contains(&s.frame)).cloned());
        }
        let had = looked.len();
        let only_after = shot_s - BEFORE_SHOT_MARGIN_S;
        let latest = latest_entry(g);
        let frames: Vec<(f64, i64)> = by_time[i0..i1].to_vec();
        let split = frames.partition_point(|x| x.0 < only_after);
        let (before, after) = frames.split_at(split);
        let hits = |gc: &GoalCorner, until: f64| -> Vec<Hit> {
            let all: Vec<Hit> = hits_of(gc, &geo, &held, &people).into_iter().filter(|h| h.time_s <= until).collect();
            without_fixtures(&all, only_after)
        };
        // From the shot on until the answer is settled. The frames before the shot only show
        // fixtures: they are looked at once there is something to drop, and may unsettle it.
        let mut before_done = false;
        let mut i = 0;
        while sam_ok {
            let now = if i == 0 { f64::NEG_INFINITY } else { after[i - 1].0 };
            let done = i == after.len() || i > 0 && settled(&hits(&gc, now), now, latest);
            let next: &[(f64, i64)] = if !done {
                i += 1;
                &after[i - 1..i]
            } else if !before_done {
                before_done = true;
                let seen: BTreeSet<i64> = hits(&gc, now).iter().map(|h| h.frame).collect();
                if seen.len() >= RUN_MIN { before } else { &[] }
            } else {
                break;
            };
            for &(t, f) in next {
                if looked.contains(&f) {
                    continue;
                }
                match look(&mut sam, &run.video.path, f, t) {
                    Ok(found) => {
                        gc.sightings.extend(found);
                        looked.insert(f);
                    }
                    Err(e) => {
                        // no SAM here (not the Apple-Silicon build, no weights): ball.csv only
                        sam_ok = false;
                        sam_note = e.to_string();
                        break;
                    }
                }
            }
        }
        gc.sam = !looked.is_empty();
        gc.looked = ranges_of(&looked);
        gc.sightings.sort_by(|a, b| a.frame.cmp(&b.frame).then(b.score.total_cmp(&a.score)));
        gc.suggestion = suggest(&hits(&gc, f64::INFINITY)).filter(|s| s.time_s <= latest);
        print_goal(g, &gc);
        out.goals.push(gc);
        if looked.len() > had {
            // SAM takes long: keep what is found so far (a rerun reuses it)
            let mut part = out.clone();
            let rest: Vec<GoalCorner> =
                old.values().filter(|o| !out.goals.iter().any(|g| g.seq == o.seq)).cloned().collect();
            part.goals.extend(rest);
            hb_rundir::write_json(&dir.join(CORNERS_JSON), &part)?;
        }
    }
    if !sam_note.is_empty() {
        println!("Hinweis: ohne SAM 3.1 ({sam_note}), nur Ballfunde aus ball.csv");
    }
    let n = out.goals.iter().filter(|g| g.suggestion.is_some()).count();
    println!("Ecken vorgeschlagen: {n} von {} Toren -> {}", out.goals.len(), dir.join(CORNERS_JSON).display());
    hb_rundir::write_json(&dir.join(CORNERS_JSON), &out)?;
    Ok(out)
}

/// look asks SAM for the balls in a frame; the first call starts the helper.
fn look(sam: &mut Option<hb_sam3::Session>, video: &str, frame: i64, time_s: f64) -> Result<Vec<Sighting>> {
    let s = match sam {
        Some(s) => s,
        None => sam.insert(hb_sam3::Session::start(video, "ball", MIN_SCORE)?),
    };
    let sighting = |d: hb_sam3::Det| {
        let (u, v) = d.center();
        Sighting {
            frame,
            time_s,
            u: round1(u),
            v: round1(v),
            size: round1((d.x2 - d.x1).max(d.y2 - d.y1)),
            score: (d.score * 1000.0).round() / 1000.0,
            source: "sam".into(),
        }
    };
    Ok(s.frame(frame, time_s)?.into_iter().map(sighting).collect())
}

/// ranges_of joins neighbouring frames to ranges [first, last].
fn ranges_of(frames: &BTreeSet<i64>) -> Vec<[i64; 2]> {
    let mut out: Vec<[i64; 2]> = Vec::new();
    for &f in frames {
        match out.last_mut() {
            Some(r) if r[1] + 1 == f => r[1] = f,
            _ => out.push([f, f]),
        }
    }
    out
}

fn round1(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

fn print_goal(g: &hb_goals::Goal, gc: &GoalCorner) {
    let head = format!("  {:>3} {:>5} {:<4} {:<6}", g.seq, g.game_time, g.side, gc.goal);
    match &gc.suggestion {
        Some(s) => println!(
            "{head} Ecke {}  (b {:.2} m, h {:.2} m, {} Bilder ab {:.2} s, Streuung {:.2} m)",
            s.corner, s.b, s.h, s.frames, s.time_s, s.spread_m
        ),
        None => println!("{head} kein Vorschlag ({} Ballfunde im Fenster)", gc.sightings.len()),
    }
}

#[cfg(test)]
mod tests;
