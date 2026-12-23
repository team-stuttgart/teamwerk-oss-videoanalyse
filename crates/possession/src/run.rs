//! `hb ball-sam3` and `hb possession`. Port of internal/possession/run.go.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::fs::File;
use std::io::{BufReader, BufWriter, Write};
use std::path::Path;

use anyhow::{Result, anyhow};
use hb_detections::Person as Detection;
use hb_geometry::CourtGeometry;
use hb_rundir::Run;
use hb_sam3::{Det, Query};
use hb_tracks::Set;
use hb_usererr::user_err;

use crate::eval::{Estimate, evaluate, resolve_truth};
use crate::gt::{GT, HOLDER, Person, atof0, atoi0, holder_at, key, load_gt, pt, rect};
use crate::timeline::{Obs, TimelineConfig, coverage, timeline};

/// Files in the run directory.
pub const BALL_SAM3_CSV: &str = "ball_sam3.csv"; // SAM 3.1 ball sightings
pub const BALL_SAM3_ALL: &str = "ball_sam3_all.csv"; // every SAM 3.1 detection from AllScore on, for a ball path over time
pub const POSSESSION_CSV: &str = "possession.csv"; // ball location per step
pub const GT_FILE: &str = "possession_gt.csv";

/// A detector: runs a query and calls the callback for every detection (the hb-sam3
/// helper, or e.g. an ai-connector's SAM 3.1, package detectapi).
pub type DetectFn = Box<dyn Fn(&Query, &mut dyn FnMut(Det) -> Result<()>) -> Result<()>>;

/// BallConfig of `hb ball-sam3`.
pub struct BallConfig {
    /// every Step-th frame
    pub step: i64,
    /// SAM detection score of a sighting
    pub threshold: f64,
    pub text: String,
    /// A ball that SAM keeps finding at the same floor spot (StillCell, the cell and its 8
    /// neighbours) over at least StillSpanS within ±StillWinS, with at least StillHits
    /// detections from StillScore on, is not in play: a spare ball at the bench or a bag.
    /// In play a player holds the ball 3 s at most. At Leonberg 0–300 s such balls often
    /// outscored the ball in play; dropping them: 56 → 61 of 114 labelled seconds right.
    pub still_score: f64,
    pub still_cell: f64,
    pub still_win_s: f64,
    pub still_span_s: f64,
    pub still_hits: i64,
    /// Detect finds the ball; None: the hb-sam3 helper (sam3::detect), else e.g. an
    /// ai-connector's SAM 3.1 (package detectapi).
    pub detect: Option<DetectFn>,
    /// Spans: only these video time spans (seconds) instead of the run's range, every
    /// Step-th frame in each; needs Detect (the hb-sam3 helper takes one range).
    pub spans: Vec<[f64; 2]>,
}

impl Default for BallConfig {
    fn default() -> Self {
        BallConfig {
            step: 5,
            threshold: 0.5,
            text: "ball".into(),
            still_score: 0.15,
            still_cell: 0.5,
            still_win_s: 20.0,
            still_span_s: 8.0,
            still_hits: 10,
            detect: None,
            spans: Vec::new(),
        }
    }
}

/// DefaultBallConfig of `hb ball-sam3`.
pub fn default_ball_config() -> BallConfig {
    BallConfig::default()
}

/// floorDet is a SAM detection with the floor point below it.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct FloorDet {
    pub det: Det,
    pub x: f64,
    pub y: f64,
    /// x, y known
    pub floor: bool,
}

/// pick_balls chooses the sighting per frame: the strongest detection from Threshold on
/// that does not lie still (BallConfig).
pub(crate) fn pick_balls(dets: &[FloorDet], cfg: &BallConfig) -> HashMap<i64, FloorDet> {
    let cell_of = |d: &FloorDet| ((d.x / cfg.still_cell).floor() as i64, (d.y / cfg.still_cell).floor() as i64);
    let mut seen: HashMap<(i64, i64), Vec<f64>> = HashMap::new();
    for d in dets {
        if d.floor && d.det.score >= cfg.still_score {
            seen.entry(cell_of(d)).or_default().push(d.det.time_s);
        }
    }
    let still = |d: &FloorDet| -> bool {
        if !d.floor {
            return false;
        }
        let c = cell_of(d);
        let (mut n, mut lo, mut hi) = (0, f64::INFINITY, f64::NEG_INFINITY);
        for dx in -1..=1 {
            for dy in -1..=1 {
                if let Some(ts) = seen.get(&(c.0 + dx, c.1 + dy)) {
                    for &t in ts {
                        if (t - d.det.time_s).abs() <= cfg.still_win_s {
                            n += 1;
                            lo = f64::min(lo, t);
                            hi = f64::max(hi, t);
                        }
                    }
                }
            }
        }
        n >= cfg.still_hits && hi - lo >= cfg.still_span_s
    };
    let mut best: HashMap<i64, FloorDet> = HashMap::new();
    for d in dets {
        if d.det.score < cfg.threshold || still(d) {
            continue;
        }
        match best.get(&d.det.frame) {
            Some(b) if !(d.det.score > b.det.score) => {}
            _ => {
                best.insert(d.det.frame, *d);
            }
        }
    }
    best
}

/// frame_range returns the first and last frame of the run's range (poses.csv).
fn frame_range(geo: &CourtGeometry, run: &Run) -> (i64, i64) {
    let (mut from, mut to) = (i64::MAX, -1);
    for (&f, p) in &geo.poses {
        if run.start_s.is_some_and(|s| p.time_s < s) || run.end_s.is_some_and(|e| p.time_s >= e) {
            continue;
        }
        from = from.min(f);
        to = to.max(f);
    }
    (from, to)
}

/// span_frames are the frames whose time lies in one of the spans, every step-th of each.
fn span_frames(geo: &CourtGeometry, spans: &[[f64; 2]], step: i64) -> BTreeSet<i64> {
    let mut frames: Vec<i64> = geo.poses.keys().copied().collect();
    frames.sort_unstable();
    let mut out = BTreeSet::new();
    for s in spans {
        let mut i = 0;
        for &f in &frames {
            let t = geo.poses[&f].time_s;
            if t >= s[0] && t <= s[1] {
                if i % step.max(1) == 0 {
                    out.insert(f);
                }
                i += 1;
            }
        }
    }
    out
}

/// AllScore: weaker detections are asked for too (no extra cost): a path over time may
/// need the ball where SAM is unsure of it.
pub const ALL_SCORE: f64 = 0.05;

fn create(path: &Path) -> Result<BufWriter<File>> {
    let f = File::create(path).map_err(|e| anyhow!("open {}: {}", path.display(), crate::go_io_msg(&e)))?;
    Ok(BufWriter::new(f))
}

fn det_row(frame: i64, d: &FloorDet) -> Vec<String> {
    let (u, v) = d.det.center();
    let (x, y) = if d.floor { (d.x, d.y) } else { (f64::NAN, f64::NAN) };
    vec![
        frame.to_string(),
        format!("{:.4}", d.det.time_s),
        format!("{u:.1}"),
        format!("{v:.1}"),
        format!("{:.1}", d.det.x2 - d.det.x1),
        format!("{:.1}", d.det.y2 - d.det.y1),
        format!("{:.3}", d.det.score),
        format!("{x:.2}"),
        format!("{y:.2}"),
    ]
}

const DET_COLS: [&str; 9] = ["frame", "time_s", "u", "v", "w", "h", "score", "x", "y"];

/// write_all_dets writes every detection, the strongest of a frame first.
fn write_all_dets(path: &Path, dets: &[FloorDet]) -> Result<()> {
    let mut sorted = dets.to_vec();
    sorted.sort_by(|a, b| {
        if a.det.frame != b.det.frame {
            return a.det.frame.cmp(&b.det.frame);
        }
        if a.det.score > b.det.score {
            std::cmp::Ordering::Less
        } else if b.det.score > a.det.score {
            std::cmp::Ordering::Greater
        } else {
            std::cmp::Ordering::Equal
        }
    });
    let mut w = hb_gocompat::csv::Writer::new(create(path)?);
    w.write(&DET_COLS)?;
    for d in &sorted {
        w.write(&det_row(d.det.frame, d))?;
    }
    w.into_inner().flush()?;
    Ok(())
}

/// RunBall is `hb ball-sam3`: SAM 3.1 on every Step-th frame of the run's range; the
/// strongest detection per frame goes to ball_sam3.csv (frame, time, image point, box
/// size, score, floor point below it).
pub fn run_ball(run_dir: &str, cfg: &BallConfig) -> Result<()> {
    let run = hb_rundir::load(run_dir)?;
    let geo = hb_geometry::load_calibration(run_dir)?;
    let (from, to) = frame_range(&geo, &run);
    if to < 0 {
        return Err(user_err!("keine Frames im Bereich des Runs"));
    }
    let mut q = Query {
        video: run.video.path.clone(),
        from,
        to,
        step: cfg.step,
        text: cfg.text.clone(),
        threshold: cfg.threshold.min(cfg.still_score).min(ALL_SCORE),
        only: None,
    };
    let mut nf = (to - from) / cfg.step.max(1) + 1;
    if !cfg.spans.is_empty() {
        if cfg.detect.is_none() {
            return Err(user_err!("nur Szenen: braucht SAM über einen ai-connector (--detect-url)"));
        }
        let only = span_frames(&geo, &cfg.spans, cfg.step);
        q.from = i64::MAX;
        q.to = -1;
        for &f in &only {
            q.from = q.from.min(f);
            q.to = q.to.max(f);
        }
        nf = only.len() as i64;
        q.only = Some(only);
        println!("Ball (SAM 3.1): {} Frames in {} Zeitspannen", nf, cfg.spans.len());
    }
    let mut dets: Vec<FloorDet> = Vec::new();
    let mut n = 0;
    let mut cb = |d: Det| -> Result<()> {
        let mut fd = FloorDet { det: d, ..Default::default() };
        if let Some(p) = geo.poses.get(&d.frame) {
            fd.det.time_s = p.time_s;
        }
        let (u, _) = d.center();
        let (xy, ok) = geo.pixel_to_court(d.frame, u, d.y2); // floor point below the ball
        if ok {
            fd.x = xy[0];
            fd.y = xy[1];
            fd.floor = true;
        }
        if d.score >= cfg.threshold {
            n += 1;
        }
        dets.push(fd);
        Ok(())
    };
    match &cfg.detect {
        Some(detect) => detect(&q, &mut cb)?,
        None => hb_sam3::detect(&q, &mut cb)?,
    }
    let dir = Path::new(run_dir);
    write_all_dets(&dir.join(BALL_SAM3_ALL), &dets)?;
    let best = pick_balls(&dets, cfg);
    let mut frames: Vec<i64> = best.keys().copied().collect();
    frames.sort_unstable();
    let out = dir.join(BALL_SAM3_CSV);
    let mut w = hb_gocompat::csv::Writer::new(create(&out)?);
    w.write(&DET_COLS)?;
    for fr in &frames {
        w.write(&det_row(*fr, &best[fr]))?;
    }
    w.into_inner().flush()?;
    println!(
        "Ball (SAM 3.1): {} Funde in {} von {} geprüften Frames ({} %) -> {}",
        n,
        best.len(),
        nf,
        go_f0(100.0 * best.len() as f64 / nf as f64),
        out.display()
    );
    Ok(())
}

/// `%.0f` with Go's spelling of infinities.
fn go_f0(x: f64) -> String {
    if x.is_infinite() {
        return if x > 0.0 { "+Inf".into() } else { "-Inf".into() };
    }
    format!("{x:.0}")
}

/// Sighting is one row of ball_sam3.csv.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Sighting {
    pub frame: i64,
    pub time_s: f64,
    pub u: f64,
    pub v: f64,
    pub score: f64,
    pub x: f64,
    pub y: f64,
}

/// ReadBall reads ball_sam3.csv.
pub fn read_ball(path: impl AsRef<Path>) -> Result<Vec<Sighting>> {
    let path = path.as_ref();
    let f = File::open(path).map_err(|e| anyhow!("open {}: {}", path.display(), crate::go_io_msg(&e)))?;
    let recs = hb_gocompat::csv::Reader::new(BufReader::new(f)).read_all()?;
    Ok(recs
        .iter()
        .skip(1)
        .map(|r| Sighting {
            frame: atoi0(&r[0]),
            time_s: atof0(&r[1]),
            u: atof0(&r[2]),
            v: atof0(&r[3]),
            score: atof0(&r[6]),
            x: atof0(&r[7]),
            y: atof0(&r[8]),
        })
        .collect())
}

/// PeopleAt returns the boxes of the persons of a frame (tracks.csv rows matched to
/// detections by the foot point); field_only keeps only field players and goalkeepers.
pub fn people_at(ts: &Set, by_frame: &HashMap<i64, Vec<Detection>>, frame: i64, field_only: bool) -> Vec<Person> {
    let mut out = Vec::new();
    let empty = Vec::new();
    let dets = by_frame.get(&frame).unwrap_or(&empty);
    for &i in ts.at_idx(frame) {
        let r = &ts.rows[i];
        if r.u.is_nan() || field_only && (r.role == "schiri" || r.role == "unbekannt" || r.role.is_empty()) {
            continue;
        }
        for p in dets {
            let (fu, fv) = p.foot();
            if (fu - r.u).abs() < 1.0 && (fv - r.v).abs() < 1.0 {
                out.push(Person { track: r.track, bbox: rect(p.x1 as i64, p.y1 as i64, p.x2 as i64, p.y2 as i64) });
                break;
            }
        }
    }
    out
}

/// RunPossession is `hb possession`: ball location per StepS from the SAM sightings and
/// the player tracks; writes possession.csv and, with a hand labelling, reports the share
/// of right seconds.
pub fn run_possession(run_dir: &str, step_s: f64) -> Result<()> {
    let run = hb_rundir::load(run_dir)?;
    let ts = hb_tracks::read(run.tracks_csv())
        .map_err(|e| user_err!("{} fehlt (zuerst hb players): {:#}", run.tracks_csv().display(), e))?;
    let people = hb_detections::read_people(run.detections_csv())?;
    let by_frame = hb_detections::by_frame(&people);
    let dir = Path::new(run_dir);
    let balls = read_ball(dir.join(BALL_SAM3_CSV))
        .map_err(|e| user_err!("{} fehlt (zuerst hb ball-sam3): {:#}", BALL_SAM3_CSV, e))?;
    let geo = hb_geometry::load_calibration(run_dir)?;
    let mut obs = Vec::new();
    let mut holders = 0;
    for b in &balls {
        if let Some(tr) = holder_at(&people_at(&ts, &by_frame, b.frame, true), pt(b.u as i64, b.v as i64)) {
            obs.push(Obs { time_s: b.time_s, state: HOLDER.into(), track: tr, x: 0.0, y: 0.0 });
            holders += 1;
        } else if !b.x.is_nan() {
            obs.push(Obs { time_s: b.time_s, state: crate::gt::FREE.into(), track: 0, x: b.x, y: b.y });
        }
    }
    let from = run.start();
    let mut to = 0.0f64;
    for p in geo.poses.values() {
        to = to.max(p.time_s);
    }
    if let Some(e) = run.end_s {
        to = to.min(e);
    }
    let pp = PlayerPositions::new(&ts);
    let pos = |track: i64, t: f64| pp.at(track, t);
    let cfg = TimelineConfig { max_gap_s: 4.0, near_s: 0.3, step_s, from_s: from.ceil(), to_s: to, player_at: Some(&pos) };
    let est = timeline(&mut obs, &cfg);
    let out = dir.join(POSSESSION_CSV);
    write_estimates(&out, &est, &ts)?;
    println!(
        "Ballbesitz: {} Ballfunde ({} beim Spieler), Ballort für {} % der Zeitpunkte -> {}",
        balls.len(),
        holders,
        go_f0(100.0 * coverage(&est, &cfg)),
        out.display()
    );
    // evaluation against the hand labelling, per second
    let gt: GT = load_gt(dir.join(GT_FILE))?;
    if gt.labels.is_empty() {
        return Ok(());
    }
    let mut per_sec: HashMap<i64, Estimate> = HashMap::new();
    if step_s == 1.0 {
        for e in &est {
            per_sec.insert(key(e.time_s), e.clone());
        }
    } else {
        let sec = timeline(&mut obs, &TimelineConfig { step_s: 1.0, ..cfg });
        for e in sec {
            per_sec.insert(key(e.time_s), e);
        }
    }
    let persons = |frame: i64| people_at(&ts, &by_frame, frame, false);
    let court = |frame: i64, u: f64, v: f64| -> Option<(f64, f64)> {
        let (xy, ok) = geo.pixel_to_court(frame, u, v);
        ok.then_some((xy[0], xy[1]))
    };
    let (truth, unresolved) = resolve_truth(&gt.labels, &persons, &pos, &court);
    let s = evaluate(&truth, &per_sec);
    println!(
        "Handbeschriftung ({}): {} von {} Spielsekunden richtig ({} %)",
        GT_FILE,
        s.right,
        s.play,
        go_f0(100.0 * s.share())
    );
    if unresolved > 0 {
        println!("  {unresolved} Ballhalter-Sekunden ohne Weg am Klick (zählen als falsch)");
    }
    Ok(())
}

/// The smoothed floor position of a track at a time (nearest row within 0.5 s), with the
/// rows per track cached.
struct PlayerPositions<'a> {
    ts: &'a Set,
    cache: RefCell<HashMap<i64, Vec<(f64, f64, f64)>>>,
}

impl<'a> PlayerPositions<'a> {
    fn new(ts: &'a Set) -> Self {
        PlayerPositions { ts, cache: RefCell::new(HashMap::new()) }
    }

    fn at(&self, track: i64, t: f64) -> Option<(f64, f64)> {
        let mut cache = self.cache.borrow_mut();
        let rows = cache.entry(track).or_insert_with(|| {
            self.ts.of_idx(track).iter().map(|&i| (self.ts.rows[i].time_s, self.ts.rows[i].xs, self.ts.rows[i].ys)).collect()
        });
        let i = rows.partition_point(|r| !(r.0 >= t)) as i64;
        let (mut best, mut bd) = (-1i64, 0.5);
        for k in [i - 1, i] {
            if k >= 0 && (k as usize) < rows.len() {
                let d = (rows[k as usize].0 - t).abs();
                if d <= bd {
                    best = k;
                    bd = d;
                }
            }
        }
        if best < 0 {
            return None;
        }
        let r = rows[best as usize];
        Some((r.1, r.2))
    }
}

fn write_estimates(path: &Path, est: &[Estimate], ts: &Set) -> Result<()> {
    let mut w = hb_gocompat::csv::Writer::new(create(path)?);
    w.write(&["time_s", "state", "track", "role", "number", "x", "y"])?;
    for e in est {
        let (mut role, mut num) = (String::new(), String::new());
        if e.state == HOLDER {
            role = ts.role(e.track).to_string();
            let n = ts.number_at(e.track, e.time_s);
            if n > 0 {
                num = n.to_string();
            }
        }
        w.write(&[
            format!("{:.2}", e.time_s),
            e.state.clone(),
            e.track.to_string(),
            role,
            num,
            format!("{:.2}", e.x),
            format!("{:.2}", e.y),
        ])?;
    }
    w.into_inner().flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fd(frame: i64, ts: f64, score: f64, x: f64, y: f64) -> FloorDet {
        FloorDet { det: Det { frame, time_s: ts, score, ..Default::default() }, x, y, floor: true }
    }

    // A spare ball lies at the bench and scores higher than the ball in play, which moves.
    // The ball in play is the sighting; where it is the only detection, too.
    #[test]
    fn pick_balls_drops_still_ball() {
        let mut dets = Vec::new();
        for f in (0..600).step_by(5) {
            // 20 s at 30 fps
            let ts = f as f64 / 30.0;
            dets.push(fd(f, ts, 0.8, -10.0, -11.0));
            dets.push(fd(f, ts, 0.6, -8.0 + ts, 2.0));
        }
        let got = pick_balls(&dets, &BallConfig::default());
        for (f, d) in &got {
            assert!(d.x != -10.0, "frame {f}: the still ball at the bench was picked");
        }
        assert_eq!(got.len(), 120, "{} frames with a sighting, want 120", got.len());
        // A ball lying for less than StillSpanS (a short stop) stays a sighting.
        let mut short = Vec::new();
        for f in (0..150).step_by(5) {
            // 5 s
            short.push(fd(f, f as f64 / 30.0, 0.8, 3.0, 3.0));
        }
        let n = pick_balls(&short, &BallConfig::default()).len();
        assert_eq!(n, 30, "short stop: {n} sightings, want 30");
    }
}
