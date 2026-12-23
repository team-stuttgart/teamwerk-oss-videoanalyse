//! Step graph (change step-reset): which step needs which results and hand inputs, what it
//! writes, and the remembered state of its inputs (steps.json). A step run through `hb step`
//! remembers a fingerprint of its inputs; when one changes, the step and everything built on it
//! is stale. Steps without a remembered state (runs from before) count as current while their
//! output is there.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::Path;

use anyhow::{Result, anyhow};
use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};

use hb_gocompat::join_path;

use super::{Step, exists, gotime};

/// Node is a step of the graph.
#[derive(Debug, Clone)]
pub struct Node {
    pub name: &'static str,
    /// steps whose results this step reads
    pub deps: &'static [&'static str],
    /// files read (relative to the run; "video" = the video of run.json)
    pub inputs: &'static [&'static str],
    /// files and folders written
    pub outputs: &'static [&'static str],
    /// hand work belonging to the step: discarded only on explicit request
    pub hand: &'static [&'static str],
}

const fn n(
    name: &'static str,
    deps: &'static [&'static str],
    inputs: &'static [&'static str],
    outputs: &'static [&'static str],
    hand: &'static [&'static str],
) -> Node {
    Node {
        name,
        deps,
        inputs,
        outputs,
        hand,
    }
}

/// Graph lists the steps in the order they run (topological; stats before scenes, the scenes
/// read the defence formations).
pub static GRAPH: &[Node] = &[
    n(
        "keyframes",
        &[],
        &["video", hb_rundir::SPLITS_FILE],
        &["keyframes.json", "keyframes", "keyframe_matches.npz", "panorama.jpg"],
        &[],
    ),
    n(
        "annotate",
        &["keyframes"],
        &["keyframes.json"],
        &["calibration_guess.json"],
        &["annotations.json"],
    ),
    n(
        "solve",
        &["keyframes", "annotate"],
        &["keyframes.json", "annotations.json"],
        &["calibration.json"],
        &[],
    ),
    n(
        "track",
        &["keyframes", "solve"],
        &["keyframes.json", "calibration.json", CAMERAS],
        &["poses.csv", "track.log", "overlay.mp4"],
        &[],
    ),
    n(
        "detect",
        &["solve", "track"],
        &["calibration.json", "poses.csv"],
        &[
            "detections.csv",
            "crops.bin",
            "embeddings.bin",
            "ball_candidates.csv",
            "detect_progress.txt",
            "detect.log",
        ],
        &[],
    ),
    n(
        "players",
        &["detect"],
        &[
            "detections.csv",
            "crops.bin",
            "embeddings.bin",
            "teams.json",
            "match.json",
            "number_edits.json",
        ],
        &["tracks.csv", "jerseys.json", "digits.json"],
        &[
            "teams.json",
            "teams_colors.json",
            "teams_samples.jpg",
            "teams_samples",
            "teams_proposal.json",
            "number_edits.json",
        ],
    ),
    n(
        "ball",
        &["detect", "players"],
        &["ball_candidates.csv", "detections.csv", "tracks.csv"],
        &["ball.csv", "flights.json"],
        &[],
    ),
    n(
        "scoreboard",
        &[],
        &["video", "scoreboard.json"],
        &["scoreboard.csv", "scoreboard_dump"],
        &["scoreboard.json"],
    ),
    n(
        "goals",
        &["scoreboard", "players", "ball"],
        &[
            "scoreboard.csv",
            "events.csv",
            "match.json",
            "tracks.csv",
            "detections.csv",
            "crops.bin",
            "flights.json",
            // moments of goals moved in the viewer: the goal search and all after follow
            "goal_edits.json",
        ],
        &["goals.json"],
        &["goal_edits.json"],
    ),
    n(
        "corners",
        &["goals", "ball"],
        &["goals.json", "ball.csv", "calibration.json", "poses.csv", "video"],
        &["corners.json"],
        &[],
    ),
    n(
        "phases",
        &["players", "goals", "scoreboard"],
        &["tracks.csv", "goals.json", "scoreboard.csv"],
        &["phases.json"],
        &[],
    ),
    n(
        "stats",
        &["phases", "players", "ball", "goals"],
        &["phases.json", "tracks.csv", "ball.csv", "flights.json", "goals.json"],
        &["stats"],
        &[],
    ),
    // scene_edits.json is no input: the viewer writes scenes and corrections together
    n(
        "scenes",
        &["phases", "goals", "corners", "stats", "scoreboard", "players"],
        &[
            "phases.json",
            "goals.json",
            "corners.json",
            "events.csv",
            "match.json",
            "scoreboard.csv",
            "tracks.csv",
            "stats/formations.csv",
        ],
        &["scenes.json"],
        &["scene_edits.json"],
    ),
];

/// node returns the graph node of a step.
pub fn node(name: &str) -> Option<&'static Node> {
    GRAPH.iter().find(|n| n.name == name)
}

/// Successors: the step and all steps built on it, in graph order.
pub fn successors(name: &str) -> Vec<String> {
    let mut is_in: HashSet<&str> = HashSet::from([name]);
    let mut out = Vec::new();
    for n in GRAPH {
        if !is_in.contains(n.name) && n.deps.iter().any(|d| is_in.contains(d)) {
            is_in.insert(n.name);
        }
        if is_in.contains(n.name) {
            out.push(n.name.to_string());
        }
    }
    out
}

/// StepsFile is the remembered state of the steps in the run.
pub const STEPS_FILE: &str = "steps.json";

/// Record is the remembered state of one step.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Record {
    #[serde(with = "gotime::serde_time", default = "gotime::zero")]
    pub done_at: gotime::Time,
    /// run time
    #[serde(
        default,
        skip_serializing_if = "hb_gocompat::is_zero_f64",
        deserialize_with = "gotime::null_default"
    )]
    pub seconds: f64,
    /// input → fingerprint (None = nil map in Go)
    #[serde(default)]
    pub inputs: Option<BTreeMap<String, String>>,
}

pub(crate) fn load_records(dir: &str) -> BTreeMap<String, Record> {
    if let Ok(b) = fs::read(join_path(dir, STEPS_FILE)) {
        // Go: json.Unmarshal into a map; null → nil map (empty)
        if let Ok(m) = serde_json::from_slice::<Option<BTreeMap<String, Record>>>(&b) {
            return m.unwrap_or_default();
        }
    }
    BTreeMap::new()
}

pub(crate) fn save_records(dir: &str, m: &BTreeMap<String, Record>) -> Result<()> {
    let mut b = hb_gocompat::json_marshal_indent(m, "  ")?;
    b.push(b'\n');
    let tmp = join_path(dir, &format!("{STEPS_FILE}.tmp"));
    fs::write(&tmp, b)?;
    fs::rename(&tmp, join_path(dir, STEPS_FILE))?;
    Ok(())
}

/// inputPath resolves an input of the graph.
/// Pseudo input: the camera segments of a game from several video parts (change video-parts),
/// `segments.json` and the key frames and calibration of each `cam<k>/`.
const CAMERAS: &str = "Kamera-Abschnitte";

/// Fingerprint of an input of a step.
fn input_fingerprint(dir: &str, video: &str, input: &str) -> String {
    if input != CAMERAS {
        return fingerprint(&input_path(dir, video, input));
    }
    let mut fp = fingerprint(&join_path(dir, hb_rundir::SEGMENTS_FILE));
    if let Ok(Some(segs)) = hb_rundir::Segments::load(Path::new(dir)) {
        for s in segs.segments.iter().filter(|s| s.cam > 0) {
            let sub = hb_rundir::cam_dir(Path::new(dir), s.cam);
            for f in ["keyframes.json", "calibration.json"] {
                fp.push(' ');
                fp.push_str(&fingerprint(&sub.join(f).to_string_lossy()));
            }
        }
    }
    fp
}

fn input_path(dir: &str, video: &str, input: &str) -> String {
    if input == "video" {
        video.to_string()
    } else {
        join_path(dir, input)
    }
}

/// Files below a folder in lexical order (filepath.WalkDir), as (relative path, metadata).
/// Directories are descended into, not listed; unreadable directories are skipped.
pub(crate) fn walk_files(root: &str, mut f: impl FnMut(&str, &fs::Metadata)) {
    fn rec(root: &Path, rel: &str, f: &mut dyn FnMut(&str, &fs::Metadata)) {
        let dir = if rel.is_empty() {
            root.to_path_buf()
        } else {
            root.join(rel)
        };
        let Ok(rd) = fs::read_dir(&dir) else { return };
        let mut entries: Vec<_> = rd.filter_map(|e| e.ok()).collect();
        entries.sort_by(|a, b| a.file_name().as_encoded_bytes().cmp(b.file_name().as_encoded_bytes()));
        for e in entries {
            let name = e.file_name().to_string_lossy().into_owned();
            let r = if rel.is_empty() {
                name
            } else {
                format!("{rel}{}{name}", std::path::MAIN_SEPARATOR)
            };
            let Ok(md) = fs::symlink_metadata(root.join(&r)) else {
                continue;
            };
            if md.is_dir() {
                rec(root, &r, f);
            } else {
                f(&r, &md);
            }
        }
    }
    let p = Path::new(root);
    match fs::symlink_metadata(p) {
        Ok(md) if md.is_dir() => rec(p, "", &mut f),
        Ok(md) => f(".", &md),
        Err(_) => {}
    }
}

/// fingerprint: size and modification time of a file, of all files for a folder; "-" when absent.
/// Cheap also for crops.bin (GB); a content hash would be too slow.
pub(crate) fn fingerprint(p: &str) -> String {
    let st = match fs::metadata(p) {
        Ok(st) if !p.is_empty() => st,
        _ => return "-".into(),
    };
    if !st.is_dir() {
        return format!("{}:{}", st.len(), gotime::mtime_nanos(&st));
    }
    let mut h = Sha1::new();
    walk_files(p, |rel, md| {
        h.update(format!("{} {} {}\n", rel, md.len(), gotime::mtime_nanos(md)).as_bytes());
    });
    hex::encode(h.finalize())[..16].to_string()
}

/// Runs `write`, which changes the input `file` of the run only in what no step reads (e.g. the
/// TeamWERK sync state in match.json), and moves the remembered state of `file` along: steps
/// that were up to date with the old file stay up to date. Steps that were stale stay stale.
pub fn keep_steps_fresh<R>(dir: &str, file: &str, write: impl FnOnce() -> Result<R>) -> Result<R> {
    let path = join_path(dir, file);
    let before = fingerprint(&path);
    let out = write()?;
    let after = fingerprint(&path);
    if after != before {
        let mut m = load_records(dir);
        let mut moved = false;
        for r in m.values_mut() {
            if let Some(fp) = r.inputs.as_mut().and_then(|i| i.get_mut(file))
                && *fp == before
            {
                *fp = after.clone();
                moved = true;
            }
        }
        if moved {
            save_records(dir, &m)?;
        }
    }
    Ok(out)
}

/// RecordStep remembers the state of the inputs of a step (after it ran successfully).
pub fn record_step(dir: &str, video: &str, name: &str) -> Result<()> {
    record_step_secs(dir, video, name, 0.0)
}

/// MarkStep remembers a step done by hand in the viewer (`hb step --mark`), but keeps the old
/// record when nothing changed since: same inputs and no output or hand file newer than it.
/// Closing the field screen for the scoreboard (same screen) would otherwise make the camera
/// look computed again and everything after it stale.
pub fn mark_step(dir: &str, video: &str, name: &str) -> Result<()> {
    let Some(n) = node(name) else {
        return Err(anyhow!("unbekannter Schritt {}", hb_gocompat::quote(name)));
    };
    if let Some(r) = load_records(dir).get(name)
        && r.inputs.is_some()
        && changed_inputs(dir, video, n, r).is_empty()
        && newest_file(dir, n).is_none_or(|t| t <= gotime::nanos(&r.done_at))
    {
        return Ok(());
    }
    record_step(dir, video, name)
}

/// newestFile: modification time (ns) of the newest file among the outputs and hand work of a
/// step, folders included file by file (None when none exists).
fn newest_file(dir: &str, n: &Node) -> Option<i128> {
    let mut t: Option<i128> = None;
    for o in n.outputs.iter().chain(n.hand) {
        walk_files(&join_path(dir, o), |_, md| {
            let m = gotime::mtime_nanos(md);
            if t.is_none_or(|t| m > t) {
                t = Some(m);
            }
        });
    }
    t
}

pub(crate) fn record_step_secs(dir: &str, video: &str, name: &str, seconds: f64) -> Result<()> {
    let Some(n) = node(name) else {
        return Err(anyhow!("unbekannter Schritt {}", hb_gocompat::quote(name)));
    };
    let mut inputs = BTreeMap::new();
    for input in n.inputs {
        inputs.insert(input.to_string(), input_fingerprint(dir, video, input));
    }
    let r = Record {
        done_at: gotime::now(),
        seconds,
        inputs: Some(inputs),
    };
    let mut m = load_records(dir);
    m.insert(name.to_string(), r);
    save_records(dir, &m)
}

/// changedInputs: the inputs whose state differs from the remembered one.
fn changed_inputs(dir: &str, video: &str, n: &Node, r: &Record) -> Vec<String> {
    let mut out = Vec::new();
    let Some(m) = r.inputs.as_ref() else { return out };
    for input in n.inputs {
        // an input added to the graph later was not remembered: it counts as absent then
        // (`camera_splits.json` set after `hb keyframes` ran)
        let fp = m.get(*input).map_or("-", String::as_str);
        if fp != input_fingerprint(dir, video, input) {
            out.push(input.to_string());
        }
    }
    out
}

/// oldestOutput: modification time (ns) of the oldest existing output (None when none).
fn oldest_output(dir: &str, n: &Node) -> Option<i128> {
    let mut t: Option<i128> = None;
    for o in n.outputs {
        if let Ok(st) = fs::metadata(join_path(dir, o)) {
            let m = gotime::mtime_nanos(&st);
            if t.is_none_or(|t| m < t) {
                t = Some(m);
            }
        }
    }
    t
}

/// markStale sets Stale and Why on done steps: changed inputs, a stale predecessor, or (for a
/// step without remembered state) a predecessor that was computed again after it.
pub(crate) fn mark_stale(dir: &str, video: &str, steps: &mut [Step]) {
    let recs = load_records(dir);
    let idx = |steps: &[Step], name: &str| steps.iter().position(|s| s.name == name);
    for n in GRAPH {
        let Some(si) = idx(steps, n.name) else { continue };
        if !steps[si].done || steps[si].skip {
            continue;
        }
        let r = recs.get(n.name);
        if let Some(r) = r {
            let ch = changed_inputs(dir, video, n, r);
            if !ch.is_empty() {
                steps[si].stale = true;
                steps[si].why = format!("geändert: {}", ch.join(", "));
                continue;
            }
        }
        for d in n.deps {
            let Some(di) = idx(steps, d) else { continue };
            let ds = steps[di].clone();
            // a step waiting for input (the scoreboard not set yet) does not make the work after
            // it stale: once done, its new output does ("neu berechnet")
            if ds.skip || (!ds.done && !ds.stale && ds.kind == crate::WINDOW && ds.name == "scoreboard") {
                continue;
            }
            if ds.stale || !ds.done {
                steps[si].stale = true;
                steps[si].why = format!("baut auf „{}“ auf", ds.label);
                break;
            }
            if let Some(dr) = recs.get(*d)
                && r.is_none()
                && let Some(out) = oldest_output(dir, n)
                && gotime::nanos(&dr.done_at) > out
            {
                steps[si].stale = true;
                steps[si].why = format!("„{}“ neu berechnet", ds.label);
                break;
            }
            if let (Some(dr), Some(r)) = (recs.get(*d), r)
                && gotime::nanos(&dr.done_at) > gotime::nanos(&r.done_at)
            {
                steps[si].stale = true;
                steps[si].why = format!("„{}“ neu berechnet", ds.label);
                break;
            }
        }
    }
}

/// Discard is what `hb reset` moves away.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Discard {
    pub steps: Vec<String>,
    /// nil in Go when nothing is there → null
    #[serde(serialize_with = "hb_gocompat::nil_if_empty")]
    pub files: Vec<RunFile>,
    /// hand work that would go with --hand
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hand: Vec<RunFile>,
    /// folder under verworfen/ (empty when deleted)
    #[serde(skip_serializing_if = "String::is_empty")]
    pub into: String,
    pub bytes: i64,
}

/// RunFile is a file or folder of the run with its size.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct RunFile {
    /// relative to the run
    pub path: String,
    pub bytes: i64,
}

/// DiscardDir holds discarded results in the run.
pub const DISCARD_DIR: &str = "verworfen";

fn size(p: &str) -> i64 {
    let mut n = 0i64;
    walk_files(p, |_, md| n += md.len() as i64);
    n
}

/// PlanReset lists the steps and files that discarding a step affects.
pub fn plan_reset(dir: &str, name: &str) -> Result<Discard> {
    if node(name).is_none() {
        return Err(anyhow!("unbekannter Schritt {}", hb_gocompat::quote(name)));
    }
    let mut d = Discard {
        steps: successors(name),
        ..Default::default()
    };
    let mut seen: HashSet<&str> = HashSet::new();
    for s in &d.steps.clone() {
        let n = node(s).expect("graph step");
        for o in n.outputs {
            let p = join_path(dir, o);
            if !seen.contains(o) && exists(&p) {
                seen.insert(o);
                let f = RunFile {
                    path: o.to_string(),
                    bytes: size(&p),
                };
                d.bytes += f.bytes;
                d.files.push(f);
            }
        }
        for h in n.hand {
            let p = join_path(dir, h);
            if !seen.contains(h) && exists(&p) {
                seen.insert(h);
                d.hand.push(RunFile {
                    path: h.to_string(),
                    bytes: size(&p),
                });
            }
        }
    }
    Ok(d)
}

/// Reset discards a step and all steps built on it: their outputs (and with hand also the hand
/// work) move to verworfen/<time>/ in the run, or are deleted with del. The remembered states of
/// the steps go; for detect also the detect block of run.json (else detect would continue at the
/// old progress).
pub fn reset(dir: &str, name: &str, hand: bool, del: bool) -> Result<Discard> {
    let mut d = plan_reset(dir, name)?;
    let mut files = d.files.clone();
    if hand {
        files.extend(d.hand.iter().cloned());
        for h in &d.hand {
            d.bytes += h.bytes;
        }
    } else {
        d.hand.clear();
    }
    if !del && !files.is_empty() {
        d.into = join_path(DISCARD_DIR, &chrono::Local::now().format("%Y-%m-%d-%H%M%S").to_string());
    }
    for f in &files {
        let src = join_path(dir, &f.path);
        if del {
            remove_all(&src)?;
            continue;
        }
        let dst = join_path(&join_path(dir, &d.into), &f.path);
        if let Some(parent) = Path::new(&dst).parent() {
            fs::create_dir_all(parent)?;
        }
        fs::rename(&src, &dst)?;
    }
    // remembered states go; a step whose hand work stays keeps it, so it becomes stale (to be
    // checked) instead of open
    let mut recs = load_records(dir);
    for s in &d.steps {
        let n = node(s).expect("graph step");
        if !hand && !n.hand.is_empty() && kept_hand(dir, n) {
            continue;
        }
        recs.remove(s);
    }
    save_records(dir, &recs)?;
    if d.steps.iter().any(|s| s == "detect") {
        super::clear_detect(dir)?;
    }
    d.files.sort_by(|a, b| b.bytes.cmp(&a.bytes));
    Ok(d)
}

/// discard_outputs moves the outputs of one step to verworfen/<time>/ and forgets its state;
/// the steps built on it become stale (their inputs changed), not discarded.
pub(crate) fn discard_outputs(dir: &str, n: &Node) -> Result<()> {
    let into = join_path(DISCARD_DIR, &chrono::Local::now().format("%Y-%m-%d-%H%M%S").to_string());
    for o in n.outputs {
        let src = join_path(dir, o);
        if !exists(&src) {
            continue;
        }
        let dst = join_path(&join_path(dir, &into), o);
        if let Some(parent) = Path::new(&dst).parent() {
            fs::create_dir_all(parent)?;
        }
        fs::rename(&src, &dst)?;
    }
    let mut recs = load_records(dir);
    if recs.remove(n.name).is_some() {
        save_records(dir, &recs)?;
    }
    Ok(())
}

/// os.RemoveAll: no error when absent.
fn remove_all(p: &str) -> Result<()> {
    match fs::symlink_metadata(p) {
        Err(_) => Ok(()),
        Ok(md) if md.is_dir() => Ok(fs::remove_dir_all(p)?),
        Ok(_) => Ok(fs::remove_file(p)?),
    }
}

/// DiscardedBytes: size of verworfen/ in a run.
pub fn discarded_bytes(dir: &str) -> i64 {
    let p = join_path(dir, DISCARD_DIR);
    if !exists(&p) {
        return 0;
    }
    size(&p)
}

/// keptHand: hand work of the step is still in the run.
fn kept_hand(dir: &str, n: &Node) -> bool {
    n.hand.iter().any(|h| exists(&join_path(dir, h)))
}
