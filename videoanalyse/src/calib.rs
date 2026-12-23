//! „Spielfeld vermessen“: the court points of the keyframes for the camera model, in the viewer
//! (replaces the OpenCV window of `hb annotate`). The user mostly confirms proposals:
//!
//! 1. Without own points the calibration of an earlier game from the same hall is taken over
//!    (`hb propose --from`); without such a game the user sets four start points.
//! 2. From four points on, `hb propose` projects every catalogue point into a keyframe; the user
//!    confirms (Enter), drags a proposal onto the right place (also confirms) or discards it.
//! 3. Once enough points are confirmed, `hb solve` computes the camera; points with a large
//!    error are marked. „Fertig“ continues the analysis.
//!
//! Files: `keyframes.json` (read), `annotations.json` (read and written, same format as `hb
//! annotate`), `calibration_guess.json` (model of the proposals) and `calibration.json`.

use crate::board::{BOXES, Board, CORNERS};
use crate::hb::{self, Job, Tail};
use crate::theme::{self, ACCENT, INK, LINE, MUTED, PAPER, REVIEW, WHITE};
use crate::tracks::{Camera, Rot, parse_camera, rot_from_quat};
use egui::{Align2, Color32, ColorImage, FontId, Key, Pos2, Rect, RichText, Sense, Stroke, TextureHandle, pos2, vec2};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

const PROPOSED: Color32 = Color32::from_rgb(0xd9, 0x46, 0xef);
const CONFIRMED: Color32 = Color32::from_rgb(0x22, 0xc5, 0x5e);
const CONTROL: Color32 = Color32::from_rgb(0xf9, 0x73, 0x16);
const COURT: Color32 = Color32::from_rgba_premultiplied(0x2d, 0xd4, 0xbf, 0xb0);

/// Start points without an earlier game: both goals and the centre line, easy to see.
const START: [&str; 6] = [
    "pfosten_links_nah_unten",
    "pfosten_links_fern_unten",
    "pfosten_rechts_nah_unten",
    "pfosten_rechts_fern_unten",
    "mitte_seitenlinie_fern",
    "mitte_seitenlinie_nah",
];
const MIN_CLICKS: usize = 4; // hb propose (solve.MinClicks)
const MIN_POINTS: usize = 8; // hb solve (solve.MinPoints)
const HIT_PX: f32 = 12.0; // screen distance for grabbing a point
/// Points may lie outside the keyframe (hidden behind the stand or beyond the edge): share of
/// the image size around it where they can be placed.
const OUTSIDE: f32 = 0.12;
const CLICK: Color32 = Color32::from_rgb(0xfa, 0xcc, 0x15);

#[derive(Deserialize, Clone)]
struct CourtPoint {
    name: String,
    label: String,
    xyz: [f64; 3],
}

#[derive(Deserialize, Clone)]
struct LineGroup {
    name: String,
    lines: Vec<Vec<[f64; 3]>>,
}

#[derive(Deserialize, Clone, Default)]
struct Court {
    points: Vec<CourtPoint>,
    lines: Vec<LineGroup>,
}

impl Court {
    fn index(&self, name: &str) -> Option<usize> {
        self.points.iter().position(|p| p.name == name)
    }
    fn half(&self, name: &str) -> &'static str {
        match self.index(name).map(|i| self.points[i].xyz[0]) {
            Some(x) if x < -1e-9 => "links",
            Some(x) if x > 1e-9 => "rechts",
            _ => "mitte",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Ann {
    name: String,
    frame: i64,
    u: f64,
    v: f64,
    #[serde(default)]
    control: bool,
    #[serde(default)]
    proposed: bool,
}

#[derive(Serialize, Deserialize, Default)]
struct AnnFile {
    format_version: i64,
    annotations: Vec<Ann>,
}

struct Keyframe {
    frame: i64,
    file: PathBuf,
    pan: f64,
}

/// Camera of the proposals (guess) or of `hb solve`.
struct Model {
    cam: Camera,
    rots: HashMap<i64, Rot>,
    solved: bool,
    mean_px: f64,
    limit_px: f64,
    met: bool,
    /// (name, frame) → (error px, conspicuous)
    residuals: HashMap<(String, i64), (f64, bool)>,
}

#[derive(Clone, Copy, PartialEq)]
enum Task {
    FromGames,
    Propose,
    Solve,
    /// the camera of the previous camera segment taken over without clicks (change video-parts)
    SameCamera,
}

pub struct Calib {
    pub dir: PathBuf,
    hb: PathBuf,
    refs: Vec<PathBuf>,
    /// a camera segment of a game from several parts: the run and first part of the previous
    /// segment, for „gleiche Kamera wie Teil n“ (change video-parts)
    pub same_camera: Option<(PathBuf, usize)>,
    /// `hb solve` found the camera moved from this part on (residual per part, change
    /// video-parts): offered as „Teil n eigens vermessen“
    moved_part: Option<usize>,
    pub title: String,
    court: Court,
    kfs: Vec<Keyframe>,
    tex: Vec<Option<TextureHandle>>,
    img_size: [f32; 2],
    anns: Vec<Ann>,
    model: Option<Model>,
    k: usize,
    cur: usize,
    focus: Option<usize>,
    drag: Option<(usize, bool)>, // index, moved
    job: Option<(Job, Task)>,
    tail: Tail,
    msg: String,
    msg_err: bool,
    started: bool,
    refs_failed: bool,
    proposed_at: Option<usize>, // number of confirmed points of the last proposal round
    edited: bool,               // changes since the last `hb solve`
    edit_gen: u64,              // counts the edits
    solve_gen: Option<u64>,     // edit_gen at the start of the last `hb solve`
    last_edit: Instant,
    strip_off: f32,
    strip_k: Option<usize>, // keyframe the strip last scrolled to
    /// side line with the substitution zone (match.json "bench_side"): "nah", "fern" or ""
    bench: String,
    /// „Alles zurücksetzen“ asked, waiting for the confirmation
    confirm_reset: bool,
    /// the hall's scoreboard (scoreboard.json); board_edit: corners or boxes being set
    board: Board,
    board_edit: bool,
    board_drag: Option<Pos2>, // start of the box being drawn (share of the board)
    /// Some(true): finished (continue the analysis), Some(false): closed for later.
    pub result: Option<bool>,
}

/// Half width of the court (centre to side line), metres.
const HALF_Y: f64 = 10.0;

/// Where the camera stands, in words: "1,2 m links der Mitte · 6,2 m hinter der Seitenlinie · 4,2 m hoch".
fn camera_place(c: [f64; 3]) -> String {
    let m = |v: f64| format!("{:.1} m", v.abs()).replace('.', ",");
    let side = if c[0].abs() < 0.05 {
        "auf Höhe der Mittellinie".to_string()
    } else {
        format!("{} {} der Mitte", m(c[0]), if c[0] < 0.0 { "links" } else { "rechts" })
    };
    let d = -HALF_Y - c[1];
    let dist = if d >= 0.0 {
        format!("{} hinter der Seitenlinie", m(d))
    } else {
        format!("{} innerhalb des Felds", m(d))
    };
    format!("{side} · {dist} · {} hoch", m(c[2]))
}

/// Reads "bench_side" from match.json ("" if unset).
fn load_bench(dir: &Path) -> String {
    std::fs::read_to_string(dir.join("match.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v["bench_side"].as_str().map(str::to_string))
        .filter(|s| s == "nah" || s == "fern")
        .unwrap_or_default()
}

/// Writes "bench_side" into match.json, keeping all other fields ("" removes it).
fn save_bench(dir: &Path, side: &str) -> Result<(), String> {
    save_match(dir, "bench_side", side)
}

/// Writes a field of match.json, keeping all others ("" removes it).
fn save_match(dir: &Path, key: &str, value: &str) -> Result<(), String> {
    let p = dir.join("match.json");
    let txt = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
    let mut v: serde_json::Value = serde_json::from_str(&txt).map_err(|e| format!("match.json: {e}"))?;
    let o = v.as_object_mut().ok_or("match.json: kein Objekt")?;
    if value.is_empty() {
        o.remove(key);
    } else {
        o.insert(key.into(), value.into());
    }
    let mut out = serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?;
    out.push('\n');
    let tmp = p.with_extension("json.tmp");
    std::fs::write(&tmp, out)
        .and_then(|_| std::fs::rename(&tmp, &p))
        .map_err(|e| format!("{}: {e}", p.display()))
}

fn mtime(p: &Path) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

fn load_keyframes(dir: &Path) -> Result<Vec<Keyframe>, String> {
    let p = dir.join("keyframes.json");
    let txt = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
    let v: serde_json::Value = serde_json::from_str(&txt).map_err(|e| format!("keyframes.json: {e}"))?;
    let mut out: Vec<Keyframe> = v["keyframes"]
        .as_array()
        .ok_or("keyframes.json: keine Schlüsselbilder")?
        .iter()
        .filter_map(|k| {
            Some(Keyframe {
                frame: k["frame"].as_i64()?,
                file: dir.join(k["file"].as_str()?),
                pan: k["pan_deg"].as_f64().unwrap_or(0.0),
            })
        })
        .collect();
    if out.is_empty() {
        return Err("keyframes.json: keine Schlüsselbilder".into());
    }
    out.sort_by(|a, b| a.pan.total_cmp(&b.pan)); // the strip runs from left to right
    Ok(out)
}

fn load_anns(dir: &Path) -> Result<Vec<Ann>, String> {
    let p = dir.join("annotations.json");
    match std::fs::read_to_string(&p) {
        Ok(t) => serde_json::from_str::<AnnFile>(&t)
            .map(|f| f.annotations)
            .map_err(|e| format!("annotations.json: {e}")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![]),
        Err(e) => Err(format!("{}: {e}", p.display())),
    }
}

fn save_anns(dir: &Path, anns: &[Ann]) -> Result<(), String> {
    let p = dir.join("annotations.json");
    let f = AnnFile {
        format_version: 1,
        annotations: anns.to_vec(),
    };
    let mut txt = serde_json::to_string_pretty(&f).map_err(|e| e.to_string())?;
    txt.push('\n');
    let tmp = p.with_extension("json.tmp");
    std::fs::write(&tmp, txt)
        .and_then(|_| std::fs::rename(&tmp, &p))
        .map_err(|e| format!("{}: {e}", p.display()))
}

/// The newer of calibration.json (solved) and calibration_guess.json (proposals).
fn load_model(dir: &Path) -> Option<Model> {
    let cal = dir.join("calibration.json");
    let guess = dir.join("calibration_guess.json");
    let solved = match (mtime(&cal), mtime(&guess)) {
        (Some(a), Some(b)) => a >= b,
        (Some(_), None) => true,
        (None, Some(_)) => false,
        (None, None) => return None,
    };
    let txt = std::fs::read_to_string(if solved { &cal } else { &guess }).ok()?;
    let cam = parse_camera(&txt).ok()?;
    let v: serde_json::Value = serde_json::from_str(&txt).ok()?;
    let mut rots = HashMap::new();
    for k in v["keyframes"].as_array()? {
        let q: Vec<f64> = k["quat_wxyz"].as_array()?.iter().filter_map(|x| x.as_f64()).collect();
        if let (Some(f), [w, x, y, z]) = (k["frame"].as_i64(), q.as_slice()) {
            rots.insert(f, rot_from_quat(*w, *x, *y, *z));
        }
    }
    let mut residuals = HashMap::new();
    for p in v["points"].as_array().into_iter().flatten() {
        if let (Some(n), Some(f), Some(r)) = (p["name"].as_str(), p["frame"].as_i64(), p["residual_px"].as_f64()) {
            residuals.insert((n.to_string(), f), (r, p["outlier"].as_bool().unwrap_or(false)));
        }
    }
    let rep = &v["report"];
    Some(Model {
        cam,
        rots,
        solved,
        mean_px: rep["mean_residual_px"].as_f64().unwrap_or(0.0),
        limit_px: rep["criteria"]["mean_residual"]["limit_px"].as_f64().unwrap_or(3.0),
        met: rep["criteria"]["mean_residual"]["met"].as_bool().unwrap_or(false),
        residuals,
    })
}

impl Calib {
    /// refs: calibrated games (newest first) whose camera may be taken over.
    pub fn new(hb: PathBuf, dir: PathBuf, refs: Vec<PathBuf>, title: String) -> Result<Calib, String> {
        let court: Court =
            serde_json::from_str(&hb::output(&hb, &["court".into()])?).map_err(|e| format!("hb court: {e}"))?;
        let kfs = load_keyframes(&dir)?;
        let anns = load_anns(&dir)?;
        let model = load_model(&dir);
        // a camera newer than the points is up to date
        let edited = match (
            mtime(&dir.join("calibration.json")),
            mtime(&dir.join("annotations.json")),
        ) {
            (Some(c), Some(a)) => a > c,
            _ => true,
        };
        let mut c = Calib {
            tex: (0..kfs.len()).map(|_| None).collect(),
            dir,
            hb,
            refs,
            same_camera: None,
            moved_part: None,
            title,
            court,
            kfs,
            img_size: [1280.0, 720.0],
            anns,
            model,
            k: 0,
            cur: 0,
            focus: None,
            drag: None,
            job: None,
            tail: Tail::new(4),
            msg: String::new(),
            msg_err: false,
            started: false,
            refs_failed: false,
            proposed_at: None,
            edited,
            edit_gen: 0,
            solve_gen: None,
            last_edit: Instant::now(),
            strip_off: 0.0,
            strip_k: None,
            bench: String::new(),
            confirm_reset: false,
            board: Board::default(),
            board_edit: false,
            board_drag: None,
            result: None,
        };
        c.bench = load_bench(&c.dir);
        c.board = Board::load(&c.dir);
        c.next_start_point();
        if c.open_proposals() > 0 {
            c.next_proposal();
        }
        Ok(c)
    }

    /// No `hb` step running (scripted screenshots wait for this).
    pub fn idle(&self) -> bool {
        self.started && self.job.is_none()
    }

    // ------------------------------------------------------------ counts

    fn confirmed_est(&self) -> Vec<&Ann> {
        self.anns.iter().filter(|a| !a.proposed && !a.control).collect()
    }

    fn open_proposals(&self) -> usize {
        self.anns.iter().filter(|a| a.proposed).count()
    }

    /// Confirmed estimation points by name and per half.
    fn coverage(&self) -> (usize, usize, usize) {
        let mut names: Vec<&str> = self.confirmed_est().iter().map(|a| a.name.as_str()).collect();
        names.sort();
        names.dedup();
        let l = names.iter().filter(|n| self.court.half(n) == "links").count();
        let r = names.iter().filter(|n| self.court.half(n) == "rechts").count();
        (names.len(), l, r)
    }

    fn minimum_met(&self) -> bool {
        let (n, l, r) = self.coverage();
        n >= MIN_POINTS && l > 0 && r > 0
    }

    fn frame(&self) -> i64 {
        self.kfs[self.k].frame
    }

    fn kf_of(&self, frame: i64) -> Option<usize> {
        self.kfs.iter().position(|k| k.frame == frame)
    }

    // ------------------------------------------------------------ edits

    /// A step that rewrites the points runs (`hb propose`); `hb solve` runs alongside editing.
    fn blocking(&self) -> bool {
        matches!(&self.job, Some((_, t)) if *t != Task::Solve)
    }

    fn save(&mut self) {
        self.edited = true;
        self.edit_gen += 1;
        self.last_edit = Instant::now();
        if let Err(e) = save_anns(&self.dir, &self.anns) {
            self.say(format!("Speichern fehlgeschlagen: {e}"), true);
        }
    }

    fn say(&mut self, s: String, err: bool) {
        self.msg = s;
        self.msg_err = err;
    }

    fn set_point(&mut self, name: &str, u: f64, v: f64) {
        let f = self.frame();
        if let Some(i) = self.anns.iter().position(|a| a.name == name && a.frame == f) {
            self.anns[i].u = u;
            self.anns[i].v = v;
            self.anns[i].proposed = false;
        } else {
            self.anns.push(Ann {
                name: name.into(),
                frame: f,
                u,
                v,
                control: false,
                proposed: false,
            });
        }
        let label = self
            .court
            .points
            .iter()
            .find(|p| p.name == name)
            .map(|p| p.label.clone());
        self.say(format!("gesetzt: {}", label.unwrap_or_default()), false);
        self.save();
        self.next_start_point();
    }

    fn confirm(&mut self, i: usize) {
        if self.anns.get(i).is_some_and(|a| a.proposed) {
            self.anns[i].proposed = false;
            self.save();
        }
        self.next_proposal();
    }

    fn delete(&mut self, i: usize) {
        if i >= self.anns.len() {
            return;
        }
        let was_proposal = self.anns[i].proposed;
        self.anns.remove(i);
        self.focus = None;
        self.save();
        if was_proposal {
            self.next_proposal();
        }
    }

    /// Removes a catalogue point from every keyframe (from the court plan).
    fn delete_point(&mut self, name: &str) {
        let before = self.anns.len();
        self.anns.retain(|a| a.name != name);
        let n = before - self.anns.len();
        if n == 0 {
            return;
        }
        self.focus = None;
        self.drag = None;
        self.save();
        self.say(
            format!(
                "gelöscht: {} ({})",
                self.label(name),
                if n == 1 {
                    "1 Bild".to_string()
                } else {
                    format!("{n} Bilder")
                }
            ),
            false,
        );
        self.next_start_point();
    }

    /// Starts over: all points and the camera of this game are removed. The old files are kept
    /// as `*.bak` next to them.
    fn reset(&mut self) {
        for f in ["annotations.json", "calibration_guess.json", "calibration.json"] {
            let p = self.dir.join(f);
            if p.exists()
                && let Err(e) = std::fs::rename(&p, self.dir.join(format!("{f}.bak")))
            {
                self.say(format!("{f}: {e}"), true);
                return;
            }
        }
        self.anns.clear();
        self.model = None;
        self.focus = None;
        self.drag = None;
        self.proposed_at = None;
        self.solve_gen = None;
        self.refs_failed = false;
        self.save();
        self.next_start_point();
        self.say("Alles zurückgesetzt – neu beginnen.".into(), false);
    }

    fn confirm_all(&mut self) {
        let mut n = 0;
        for a in self.anns.iter_mut().filter(|a| a.proposed) {
            a.proposed = false;
            n += 1;
        }
        if n > 0 {
            self.save();
            self.say(format!("Alle {n} Vorschläge bestätigt"), false);
        }
        self.focus = None;
    }

    fn confirm_all_here(&mut self) {
        let f = self.frame();
        let mut n = 0;
        for a in self.anns.iter_mut().filter(|a| a.proposed && a.frame == f) {
            a.proposed = false;
            n += 1;
        }
        if n > 0 {
            self.save();
            self.say(format!("{n} Vorschläge bestätigt"), false);
        }
        self.next_proposal();
    }

    /// Focuses the next open proposal: in this keyframe first, then along the strip.
    fn next_proposal(&mut self) {
        let props: Vec<usize> = (0..self.anns.len()).filter(|&i| self.anns[i].proposed).collect();
        if props.is_empty() {
            self.focus = None;
            return;
        }
        let key = |i: usize| {
            let a = &self.anns[i];
            (
                self.kf_of(a.frame).unwrap_or(usize::MAX),
                self.court.index(&a.name).unwrap_or(usize::MAX),
            )
        };
        let here = self
            .focus
            .filter(|&f| f < self.anns.len())
            .map(key)
            .unwrap_or((self.k, 0));
        let mut sorted = props.clone();
        sorted.sort_by_key(|&i| key(i));
        let next = sorted
            .iter()
            .copied()
            .find(|&i| key(i) >= here && Some(i) != self.focus)
            .unwrap_or(sorted[0]);
        self.focus = Some(next);
        if let Some(k) = self.kf_of(self.anns[next].frame) {
            self.k = k;
        }
        if let Some(c) = self.court.index(&self.anns[next].name) {
            self.cur = c;
        }
    }

    /// While fewer than MIN_CLICKS points are set: the next start point not yet set.
    fn next_start_point(&mut self) {
        if self.confirmed_est().len() >= MIN_CLICKS {
            return;
        }
        let set: Vec<String> = self.confirmed_est().iter().map(|a| a.name.clone()).collect();
        if let Some(i) = START
            .iter()
            .find(|n| !set.iter().any(|s| s == *n))
            .and_then(|n| self.court.index(n))
        {
            self.cur = i;
        }
    }

    // ------------------------------------------------------------ hb jobs

    fn start(&mut self, ctx: &egui::Context, task: Task) {
        let dir = self.dir.to_string_lossy().into_owned();
        let mut args: Vec<String> = match task {
            Task::Solve => vec!["solve".into(), "--run".into(), dir],
            _ => vec!["propose".into(), "--run".into(), dir, "--per-point".into(), "1".into()],
        };
        if task == Task::SameCamera
            && let Some((prev, _)) = &self.same_camera
        {
            args.push("--from".into());
            args.push(prev.to_string_lossy().into_owned());
        }
        if task == Task::FromGames {
            for r in &self.refs {
                args.push("--from".into());
                args.push(r.to_string_lossy().into_owned());
            }
        }
        match Job::start(&self.hb, &args, ctx.clone()) {
            Ok(j) => {
                self.tail = Tail::new(4);
                self.job = Some((j, task));
                self.say(
                    match task {
                        Task::FromGames => "Suche das Spielfeld mit Hilfe früherer Spiele …".into(),
                        Task::SameCamera => "Übernehme die Kamera des vorigen Teils …".into(),
                        Task::Propose => "Berechne Vorschläge …".into(),
                        Task::Solve => "Berechne die Kamera …".into(),
                    },
                    false,
                );
            }
            Err(e) => self.say(e, true),
        }
    }

    fn tick(&mut self, ctx: &egui::Context) {
        if let Some((job, task)) = &mut self.job {
            let task = *task;
            for l in job.rx.try_iter().collect::<Vec<_>>() {
                self.tail.push(l);
            }
            if let Some(res) = job.poll() {
                // the readers may still hold the last lines
                std::thread::sleep(std::time::Duration::from_millis(30));
                for l in job.rx.try_iter().collect::<Vec<_>>() {
                    self.tail.push(l);
                }
                self.job = None;
                self.finished(task, res);
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(200));
            }
            return;
        }
        // automatic next step: only confirming is left to the user
        let n_est = self.confirmed_est().len();
        let open = self.open_proposals();
        if !self.started {
            self.started = true;
            if n_est == 0 && open == 0 && !self.refs.is_empty() {
                self.start(ctx, Task::FromGames);
                return;
            }
        }
        if open > 0 {
            return;
        }
        if self.minimum_met() {
            if self.edited && self.solve_gen != Some(self.edit_gen) {
                let wait = Duration::from_millis(700).saturating_sub(self.last_edit.elapsed());
                if wait.is_zero() && self.drag.is_none() {
                    self.solve_gen = Some(self.edit_gen);
                    self.start(ctx, Task::Solve);
                } else {
                    ctx.request_repaint_after(wait.max(Duration::from_millis(50)));
                }
            }
        } else if n_est >= MIN_CLICKS && self.proposed_at != Some(n_est) {
            self.proposed_at = Some(n_est);
            self.start(ctx, Task::Propose);
        }
    }

    fn finished(&mut self, task: Task, res: Result<(), String>) {
        let last = self.tail.lines.back().cloned().unwrap_or_default();
        match res {
            Ok(()) => {
                if task != Task::Solve {
                    match load_anns(&self.dir) {
                        Ok(a) => self.anns = a,
                        Err(e) => self.say(e, true),
                    }
                }
                self.model = load_model(&self.dir);
                match task {
                    Task::SameCamera => {
                        // the proposals are the previous segment's camera: confirmed at once,
                        // the camera is computed next (tick)
                        for a in self.anns.iter_mut().filter(|a| a.proposed) {
                            a.proposed = false;
                        }
                        self.save();
                        self.focus = None;
                        self.say(
                            "Kamera des vorigen Teils übernommen; die Kamera wird berechnet …".into(),
                            false,
                        );
                    }
                    Task::Solve => {
                        self.moved_part = moved_part(self.tail.lines.iter());
                        // edits while it ran make it outdated again
                        self.edited = self.solve_gen != Some(self.edit_gen);
                        let m = self.model.as_ref().filter(|m| m.solved);
                        let n_out = m.map(|m| m.residuals.values().filter(|r| r.1).count()).unwrap_or(0);
                        let mean = m.map(|m| m.mean_px).unwrap_or(0.0);
                        self.say(
                            if n_out > 0 {
                                format!(
                                    "Kamera berechnet (Restfehler {mean:.1} px). {n_out} Punkt(e) auffällig – rot markiert, bitte prüfen."
                                )
                            } else {
                                format!("Kamera berechnet: Restfehler {mean:.1} px.")
                            },
                            n_out > 0,
                        );
                    }
                    _ => {
                        let n = self.open_proposals();
                        self.say(
                            if task == Task::FromGames {
                                format!("{n} Vorschläge aus einem früheren Spiel. Prüfen und bestätigen.")
                            } else {
                                format!("{n} neue Vorschläge. Prüfen und bestätigen.")
                            },
                            false,
                        );
                        self.focus = None;
                        self.next_proposal();
                    }
                }
            }
            Err(e) => {
                if task == Task::SameCamera {
                    self.say(
                        "Dieser Teil ließ sich im vorigen nicht wiederfinden. Bitte 4 Startpunkte setzen.".into(),
                        false,
                    );
                } else if task == Task::FromGames {
                    self.refs_failed = true;
                    self.say(
                        "Kein früheres Spiel passt zu dieser Halle. Bitte 4 Startpunkte setzen.".into(),
                        false,
                    );
                } else {
                    self.say(if last.is_empty() { e } else { last }, true);
                    if task == Task::Solve {
                        self.solve_gen = Some(self.edit_gen); // no retry loop; the next edit retries
                    }
                }
            }
        }
    }

    fn residual(&self, a: &Ann) -> Option<(f64, bool)> {
        let m = self.model.as_ref()?;
        if m.solved
            && !self.edited
            && let Some(r) = m.residuals.get(&(a.name.clone(), a.frame))
        {
            return Some(*r);
        }
        let p = self.court.points.iter().find(|p| p.name == a.name)?;
        let (u, v) = m.cam.project(m.rots.get(&a.frame)?, p.xyz)?;
        Some((((u - a.u).powi(2) + (v - a.v).powi(2)).sqrt(), false))
    }

    // ------------------------------------------------------------ UI

    fn load_textures(&mut self, ctx: &egui::Context) {
        // the shown keyframe first, then one more per frame
        let todo = if self.tex[self.k].is_none() {
            Some(self.k)
        } else {
            self.tex.iter().position(|t| t.is_none())
        };
        let Some(i) = todo else { return };
        match image::open(&self.kfs[i].file) {
            Ok(img) => {
                let rgba = img.to_rgba8();
                let size = [rgba.width() as usize, rgba.height() as usize];
                if i == self.k {
                    self.img_size = [size[0] as f32, size[1] as f32];
                }
                let ci = ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
                self.tex[i] = Some(ctx.load_texture(format!("kf{i}"), ci, egui::TextureOptions::LINEAR));
            }
            Err(e) => {
                self.say(format!("{}: {e}", self.kfs[i].file.display()), true);
                self.tex[i] = Some(ctx.load_texture(format!("kf{i}"), ColorImage::example(), Default::default()));
            }
        }
        ctx.request_repaint();
    }

    fn keys(&mut self, ctx: &egui::Context) {
        if self.blocking() || ctx.memory(|m| m.focused().is_some()) {
            return;
        }
        let shift = ctx.input(|i| i.modifiers.shift);
        let (enter, space, del, left, right, k, esc) = ctx.input(|i| {
            (
                i.key_pressed(Key::Enter),
                i.key_pressed(Key::Space),
                i.key_pressed(Key::Backspace) || i.key_pressed(Key::Delete),
                i.key_pressed(Key::ArrowLeft),
                i.key_pressed(Key::ArrowRight),
                i.key_pressed(Key::K),
                i.key_pressed(Key::Escape),
            )
        });
        let n = self.kfs.len();
        if left {
            self.k = (self.k + n - 1) % n;
        }
        if right {
            self.k = (self.k + 1) % n;
        }
        if space {
            self.next_proposal();
        }
        if enter && shift {
            self.confirm_all();
        } else if enter && let Some(f) = self.focus {
            self.confirm(f);
        }
        if del && let Some(f) = self.focus {
            self.delete(f);
        }
        if k && let Some(f) = self.focus.filter(|&f| f < self.anns.len()) {
            self.anns[f].control = !self.anns[f].control;
            self.anns[f].proposed = false;
            self.save();
        }
        if esc {
            self.focus = None;
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.tick(&ctx);
        self.load_textures(&ctx);
        self.keys(&ctx);
        egui::Panel::top("calib_header")
            .exact_size(48.0)
            .frame(egui::Frame::NONE.fill(INK).inner_margin(egui::Margin::symmetric(16, 0)))
            .show(ui, |ui| self.header(ui));
        egui::Panel::right("calib_side")
            .exact_size(360.0)
            .frame(
                egui::Frame::NONE
                    .fill(WHITE)
                    .inner_margin(egui::Margin::symmetric(16, 12)),
            )
            .show(ui, |ui| self.side(ui, &ctx));
        egui::Panel::bottom("calib_strip")
            .exact_size(124.0)
            .frame(
                egui::Frame::NONE
                    .fill(WHITE)
                    .inner_margin(egui::Margin::symmetric(12, 8)),
            )
            .show(ui, |ui| self.strip(ui));
        egui::CentralPanel::no_frame().show(ui, |ui| {
            let r = ui.max_rect();
            ui.painter().rect_filled(r, 0.0, INK);
            self.image(ui);
        });
    }

    fn header(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_centered(|ui| {
            ui.label(
                RichText::new("TEAMWERK-VIDEOANALYSE")
                    .font(theme::display(22.0))
                    .color(WHITE),
            );
            ui.add_space(16.0);
            if ui.button("‹ Spiele").clicked() {
                self.result = Some(false);
            }
            ui.add_space(8.0);
            ui.label(
                RichText::new("Spielfeld vermessen")
                    .size(14.0)
                    .color(Color32::from_gray(170)),
            );
            ui.label(RichText::new(&self.title).size(14.0).color(WHITE).strong());
        });
    }

    /// Image rect of the keyframe in the central area (aspect kept).
    fn fit(&self, area: Rect) -> Rect {
        let [w, h] = self.img_size;
        let s = (area.width() / w).min(area.height() / h);
        Rect::from_center_size(area.center(), vec2(w * s, h * s))
    }

    fn image(&mut self, ui: &mut egui::Ui) {
        let area = ui.max_rect().shrink(8.0);
        let rect = self.fit(area.shrink2(vec2(area.width() * 0.07, area.height() * 0.09)));
        let resp = ui.allocate_rect(area, Sense::click_and_drag());
        let s = rect.width() / self.img_size[0];
        let to_screen = |u: f64, v: f64| pos2(rect.left() + u as f32 * s, rect.top() + v as f32 * s);
        let to_img = |p: Pos2| (((p.x - rect.left()) / s) as f64, ((p.y - rect.top()) / s) as f64);
        let painter = ui.painter_at(area);
        let [iw, ih] = self.img_size;
        let clamp_img = |u: f64, v: f64| {
            let (mu, mv) = ((iw * OUTSIDE) as f64, (ih * OUTSIDE) as f64);
            (u.clamp(-mu, iw as f64 + mu), v.clamp(-mv, ih as f64 + mv))
        };
        let inside = |u: f64, v: f64| u >= 0.0 && v >= 0.0 && u <= iw as f64 && v <= ih as f64;
        let Some(tex) = self.tex[self.k].clone() else {
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                "lädt …",
                FontId::proportional(16.0),
                WHITE,
            );
            return;
        };
        painter.image(
            tex.id(),
            rect,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
        // the margin where hidden points can be estimated
        let margin = rect
            .expand2(vec2(rect.width() * OUTSIDE, rect.height() * OUTSIDE))
            .intersect(area);
        painter.rect_stroke(
            margin,
            4.0,
            Stroke::new(1.0, Color32::from_white_alpha(40)),
            egui::StrokeKind::Inside,
        );
        painter.text(
            margin.left_bottom() + vec2(6.0, -4.0),
            Align2::LEFT_BOTTOM,
            "Rand: verdeckte Punkte hier schätzen",
            FontId::proportional(11.0),
            Color32::from_white_alpha(90),
        );
        let frame = self.frame();
        let busy = self.blocking();

        // court lines of the current model
        if let Some(m) = &self.model
            && let Some(r) = m.rots.get(&frame)
        {
            for g in &self.court.lines {
                for l in &g.lines {
                    let mut pts: Vec<Pos2> = vec![];
                    let flush = |pts: &mut Vec<Pos2>| {
                        if pts.len() > 1 {
                            painter.add(egui::Shape::line(std::mem::take(pts), Stroke::new(1.2, COURT)));
                        }
                        pts.clear();
                    };
                    for w in l.windows(2) {
                        for t in 0..=12 {
                            let t = t as f64 / 12.0;
                            let p = [0, 1, 2].map(|i| w[0][i] + (w[1][i] - w[0][i]) * t);
                            match m.cam.project(r, p) {
                                Some((u, v)) if m.cam.depth(r, p) > 0.5 => pts.push(to_screen(u, v)),
                                _ => flush(&mut pts),
                            }
                        }
                    }
                    flush(&mut pts);
                }
            }
        }

        // grab, drag, click
        let hover = resp.hover_pos();
        let near = |anns: &[Ann], p: Pos2| {
            anns.iter()
                .enumerate()
                .filter(|(_, a)| a.frame == frame)
                .map(|(i, a)| (i, to_screen(a.u, a.v).distance(p)))
                .filter(|(_, d)| *d <= HIT_PX)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(i, _)| i)
        };
        if !busy {
            if resp.drag_started()
                && let Some(p) = resp.interact_pointer_pos()
                && let Some(i) = near(&self.anns, p)
            {
                self.drag = Some((i, false));
                if self.anns[i].proposed {
                    self.focus = Some(i);
                }
            }
            if let Some((i, _)) = self.drag
                && resp.dragged()
                && let Some(p) = resp.interact_pointer_pos()
                && i < self.anns.len()
            {
                let (u, v) = clamp_img(to_img(p).0, to_img(p).1);
                self.anns[i].u = u;
                self.anns[i].v = v;
                self.drag = Some((i, true));
            }
            if resp.drag_stopped()
                && let Some((i, moved)) = self.drag.take()
                && moved
                && i < self.anns.len()
            {
                let was = self.anns[i].proposed;
                self.anns[i].proposed = false;
                self.save();
                self.say(format!("korrigiert: {}", self.label(&self.anns[i].name)), false);
                if was {
                    self.next_proposal();
                }
            }
            if resp.clicked()
                && let Some(p) = resp.interact_pointer_pos()
                && self.board_edit
                && self.board.corners.len() < 4
            {
                // a corner of the scoreboard instead of a court point
                if self.board.frame != Some(frame) {
                    self.board.corners.clear();
                    self.board.frame = Some(frame);
                }
                let (u, v) = to_img(p);
                self.board.corners.push([u, v]);
                if self.board.corners.len() == 4 {
                    self.say(
                        "Ecken der Anzeigetafel gesetzt – rechts die Rahmen um die Ziffern ziehen.".into(),
                        false,
                    );
                }
            } else if resp.clicked()
                && let Some(p) = resp.interact_pointer_pos()
            {
                match near(&self.anns, p) {
                    Some(i) if self.anns[i].proposed => self.focus = Some(i),
                    Some(i) => {
                        self.focus = Some(i);
                        if let Some(c) = self.court.index(&self.anns[i].name) {
                            self.cur = c;
                        }
                    }
                    None if margin.contains(p) => {
                        let (u, v) = clamp_img(to_img(p).0, to_img(p).1);
                        let name = self.court.points[self.cur].name.clone();
                        self.set_point(&name, u, v);
                        self.focus = None;
                    }
                    None => {}
                }
            }
        }

        // the selected catalogue point where the model expects it
        if let Some(m) = &self.model
            && let Some(r) = m.rots.get(&frame)
            && self.focus.is_none()
            && !self
                .anns
                .iter()
                .any(|a| a.frame == frame && a.name == self.court.points[self.cur].name)
            && let Some((u, v)) = m.cam.project(r, self.court.points[self.cur].xyz)
        {
            let c = to_screen(u, v);
            painter.circle_stroke(c, 9.0, Stroke::new(1.0, Color32::from_white_alpha(160)));
            painter.text(
                c + vec2(12.0, -10.0),
                Align2::LEFT_BOTTOM,
                format!("{} hier?", self.court.points[self.cur].label),
                FontId::proportional(12.0),
                Color32::from_white_alpha(200),
            );
        }

        // points
        for (i, a) in self.anns.iter().enumerate().filter(|(_, a)| a.frame == frame) {
            let c = to_screen(a.u, a.v);
            let res = self.residual(a);
            let outlier = !a.proposed && res.is_some_and(|r| r.1);
            let col = if a.proposed {
                PROPOSED
            } else if outlier {
                REVIEW
            } else if a.control {
                CONTROL
            } else {
                CONFIRMED
            };
            let focused = self.focus == Some(i);
            if focused {
                painter.circle_stroke(c, 16.0, Stroke::new(2.5, col));
            }
            painter.circle_stroke(c, 6.0, Stroke::new(if a.proposed { 1.5 } else { 2.0 }, col));
            painter.line_segment([c - vec2(3.0, 0.0), c + vec2(3.0, 0.0)], Stroke::new(1.0, col));
            painter.line_segment([c - vec2(0.0, 3.0), c + vec2(0.0, 3.0)], Stroke::new(1.0, col));
            let mut label = self.label(&a.name);
            if !inside(a.u, a.v) {
                label.push_str(" (geschätzt)");
            }
            if a.proposed {
                label.push_str(" ?");
            } else if let Some((r, _)) = res.filter(|_| self.model.as_ref().is_some_and(|m| m.solved)) {
                label.push_str(&format!("  {r:.1} px"));
            }
            let font = FontId::proportional(if focused { 13.0 } else { 11.0 });
            let g = painter.layout_no_wrap(label, font, col);
            let tp = c + vec2(9.0, 6.0);
            painter.rect_filled(
                Rect::from_min_size(tp, g.size()).expand(2.0),
                2.0,
                Color32::from_black_alpha(150),
            );
            painter.galley(tp, g, col);
        }

        // magnifier: at the cursor, else at the proposal under review
        let mag_at = hover.filter(|p| rect.contains(*p)).map(|p| (p, true)).or_else(|| {
            self.focus
                .and_then(|f| self.anns.get(f))
                .filter(|a| a.frame == frame && inside(a.u, a.v))
                .map(|a| (to_screen(a.u, a.v), false))
        });
        if let Some((p, at_cursor)) = mag_at {
            let (u, v) = to_img(p);
            let r_img = 18.0_f32; // image pixels around the point
            let size = 168.0;
            let uv = Rect::from_center_size(
                pos2(u as f32 / self.img_size[0], v as f32 / self.img_size[1]),
                vec2(2.0 * r_img / self.img_size[0], 2.0 * r_img / self.img_size[1]),
            );
            let mut box_min = p + vec2(28.0, 28.0);
            if box_min.x + size > rect.right() {
                box_min.x = p.x - 28.0 - size;
            }
            if box_min.y + size > rect.bottom() {
                box_min.y = p.y - 28.0 - size;
            }
            let b = Rect::from_min_size(box_min, vec2(size, size));
            let fg = ui.painter().clone().with_layer_id(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::unique("calib_mag"),
            ));
            fg.image(tex.id(), b, uv, Color32::WHITE);
            let z = size / (2.0 * r_img);
            // points inside the magnifier
            for a in self.anns.iter().filter(|a| a.frame == frame) {
                let q = b.center() + vec2((a.u - u) as f32 * z, (a.v - v) as f32 * z);
                if b.shrink(4.0).contains(q) {
                    let col = if a.proposed { PROPOSED } else { CONFIRMED };
                    fg.circle_stroke(q, 5.0, Stroke::new(1.5, col));
                }
            }
            let cc = b.center();
            let cross = if at_cursor {
                Color32::from_rgb(0xfa, 0xcc, 0x15)
            } else {
                PROPOSED
            };
            fg.line_segment([cc - vec2(10.0, 0.0), cc + vec2(10.0, 0.0)], Stroke::new(1.0, cross));
            fg.line_segment([cc - vec2(0.0, 10.0), cc + vec2(0.0, 10.0)], Stroke::new(1.0, cross));
            fg.rect_stroke(b, 3.0, Stroke::new(2.0, WHITE), egui::StrokeKind::Outside);
        }

        // the scoreboard on its keyframe
        if self.board.frame == Some(frame) && !self.board.corners.is_empty() && !self.board.none {
            let mut pts: Vec<Pos2> = self.board.corners.iter().map(|c| to_screen(c[0], c[1])).collect();
            if pts.len() == 4 {
                pts.push(pts[0]);
            }
            painter.add(egui::Shape::line(pts.clone(), Stroke::new(2.0, ACCENT)));
            for q in &pts {
                painter.circle_filled(*q, 3.5, ACCENT);
            }
            if pts.len() == 5 {
                painter.text(
                    pts[0] + vec2(0.0, -6.0),
                    Align2::LEFT_BOTTOM,
                    "Anzeigetafel",
                    FontId::proportional(12.0),
                    ACCENT,
                );
            }
        }
        if self.board_edit && self.board.corners.len() < 4 && !busy {
            let n = if self.board.frame == Some(frame) {
                self.board.corners.len()
            } else {
                0
            };
            let p = ui.painter().clone().with_layer_id(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::unique("calib_board_banner"),
            ));
            let title = p.layout_no_wrap(
                format!("ECKE {}", CORNERS[n].to_uppercase()),
                theme::display(26.0),
                WHITE,
            );
            let sub = p.layout_no_wrap(
                format!("ANZEIGETAFEL – Ecke {} von 4 anklicken", n + 1),
                FontId::proportional(13.0),
                ACCENT,
            );
            let w = title.size().x.max(sub.size().x) + 32.0;
            let b = Rect::from_min_size(pos2(area.center().x - w / 2.0, area.top() + 8.0), vec2(w, 64.0));
            p.rect_filled(b, 8.0, Color32::from_rgba_unmultiplied(0x0f, 0x17, 0x2a, 235));
            p.rect_stroke(b, 8.0, Stroke::new(2.0, ACCENT), egui::StrokeKind::Inside);
            p.galley(b.min + vec2(16.0, 10.0), sub, ACCENT);
            p.galley(b.min + vec2(16.0, 28.0), title, WHITE);
        } else {
            self.banner(ui, area);
        }
        if matches!(&self.job, Some((_, Task::Solve))) {
            let b = Rect::from_min_size(area.right_top() + vec2(-250.0, 8.0), vec2(242.0, 28.0));
            painter.rect_filled(b, 6.0, Color32::from_black_alpha(170));
            painter.text(
                b.center(),
                Align2::CENTER_CENTER,
                "Kamera wird neu berechnet …",
                FontId::proportional(13.0),
                WHITE,
            );
            ui.ctx().request_repaint_after(Duration::from_millis(200));
        }
        if busy {
            painter.rect_filled(rect, 0.0, Color32::from_black_alpha(110));
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                &self.msg,
                FontId::proportional(18.0),
                WHITE,
            );
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
        }
        if hover.is_some_and(|p| margin.contains(p)) && !busy {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        }
    }

    /// Large prompt at the top of the picture: which point a click sets, or which proposal is
    /// under review, with its place in a small court plan.
    fn banner(&self, ui: &egui::Ui, area: Rect) {
        if self.blocking() {
            return;
        }
        let focus = self
            .focus
            .and_then(|f| self.anns.get(f))
            .filter(|a| a.frame == self.frame());
        let (head, name, col) = match focus {
            Some(a) if a.proposed => ("PRÜFEN – liegt der Punkt richtig?", a.name.clone(), PROPOSED),
            Some(a) => ("AUSGEWÄHLT – ziehen zum Korrigieren", a.name.clone(), CONFIRMED),
            None => {
                let solved_ok = self.model.as_ref().is_some_and(|m| m.solved) && !self.edited;
                if solved_ok && self.open_proposals() == 0 && self.drag.is_none() {
                    return; // done: the picture belongs to the check of the lines
                }
                ("KLICK SETZT", self.court.points[self.cur].name.clone(), CLICK)
            }
        };
        let Some(pi) = self.court.index(&name) else { return };
        let pt = &self.court.points[pi];
        let p = ui.painter().clone().with_layer_id(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::unique("calib_banner"),
        ));
        let title = p.layout_no_wrap(pt.label.to_uppercase(), theme::display(26.0), WHITE);
        let sub = p.layout_no_wrap(head.to_string(), FontId::proportional(13.0), col);
        let (pw, ph) = (120.0, 64.0);
        let w = title.size().x.max(sub.size().x) + pw + 40.0;
        let b = Rect::from_min_size(pos2(area.center().x - w / 2.0, area.top() + 8.0), vec2(w, ph + 16.0));
        p.rect_filled(b, 8.0, Color32::from_rgba_unmultiplied(0x0f, 0x17, 0x2a, 235));
        p.rect_stroke(b, 8.0, Stroke::new(2.0, col), egui::StrokeKind::Inside);
        // small court plan, camera at the bottom
        let plan = Rect::from_min_size(b.min + vec2(10.0, 8.0), vec2(pw, ph));
        let s = pw / 40.0;
        let at = |x: f64, y: f64| pos2(plan.center().x + x as f32 * s, plan.top() + 2.0 + (10.0 - y as f32) * s);
        for g in &self.court.lines {
            if g.name == "freiwurflinien" {
                continue;
            }
            for l in &g.lines {
                let pts: Vec<Pos2> = l.iter().map(|q| at(q[0], q[1])).collect();
                p.add(egui::Shape::line(pts, Stroke::new(1.0, Color32::from_gray(140))));
            }
        }
        let c = at(pt.xyz[0], pt.xyz[1]);
        p.circle_filled(c, 4.0, col);
        p.circle_stroke(c, 8.0, Stroke::new(2.0, col));
        if pt.xyz[2] > 0.0 {
            p.text(
                c + vec2(10.0, -6.0),
                Align2::LEFT_CENTER,
                "oben",
                FontId::proportional(10.0),
                col,
            );
        }
        let tx = plan.right() + 16.0;
        p.galley(pos2(tx, b.top() + 10.0), sub, col);
        p.galley(pos2(tx, b.top() + 30.0), title, WHITE);
        if focus.is_none() {
            p.text(
                pos2(tx, b.bottom() - 8.0),
                Align2::LEFT_BOTTOM,
                "Verdeckt? Trotzdem schätzen, auch im Rand außerhalb des Bildes.",
                FontId::proportional(11.0),
                Color32::from_gray(170),
            );
        }
    }

    fn label(&self, name: &str) -> String {
        self.court
            .points
            .iter()
            .find(|p| p.name == name)
            .map(|p| p.label.clone())
            .unwrap_or_else(|| name.to_string())
    }

    fn strip(&mut self, ui: &mut egui::Ui) {
        // the mouse wheel scrolls the strip sideways
        let wheel = if ui.rect_contains_pointer(ui.max_rect()) {
            ui.input(|i| i.smooth_scroll_delta.y)
        } else {
            0.0
        };
        let mut sa = egui::ScrollArea::horizontal()
            .id_salt("calib_strip")
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible);
        if wheel != 0.0 {
            sa = sa.horizontal_scroll_offset((self.strip_off - wheel).max(0.0));
        }
        ui.style_mut().spacing.scroll = egui::style::ScrollStyle::solid();
        let n = self.kfs.len();
        ui.horizontal(|ui| {
            if ui
                .button("‹")
                .on_hover_text("voriges Schlüsselbild (Pfeil links)")
                .clicked()
            {
                self.k = (self.k + n - 1) % n;
            }
            ui.label(
                RichText::new(format!("Bild {} von {n}", self.k + 1))
                    .size(12.0)
                    .color(MUTED),
            );
            if ui
                .button("›")
                .on_hover_text("nächstes Schlüsselbild (Pfeil rechts)")
                .clicked()
            {
                self.k = (self.k + 1) % n;
            }
            ui.label(
                RichText::new("Mausrad oder Leiste: ganzen Streifen durchblättern")
                    .size(11.0)
                    .color(MUTED),
            );
        });
        let follow = self.strip_k != Some(self.k);
        self.strip_k = Some(self.k);
        let out = sa.show(ui, |ui| {
            ui.horizontal(|ui| {
                for i in 0..self.kfs.len() {
                    let f = self.kfs[i].frame;
                    let conf = self.anns.iter().filter(|a| a.frame == f && !a.proposed).count();
                    let open = self.anns.iter().filter(|a| a.frame == f && a.proposed).count();
                    let (r, resp) = ui.allocate_exact_size(vec2(104.0, 58.0), Sense::click());
                    let p = ui.painter();
                    match &self.tex[i] {
                        Some(t) => p.image(
                            t.id(),
                            r,
                            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                            Color32::WHITE,
                        ),
                        None => p.rect_filled(r, 2.0, LINE),
                    };
                    if i == self.k {
                        if follow {
                            ui.scroll_to_rect(r, Some(egui::Align::Center));
                        }
                        let p = ui.painter();
                        p.rect_stroke(r, 2.0, Stroke::new(3.0, ACCENT), egui::StrokeKind::Inside);
                    } else if resp.hovered() {
                        p.rect_stroke(r, 2.0, Stroke::new(2.0, WHITE), egui::StrokeKind::Inside);
                    }
                    let mut x = r.left() + 4.0;
                    for (n, col) in [(conf, CONFIRMED), (open, PROPOSED)] {
                        if n > 0 {
                            let b = Rect::from_min_size(pos2(x, r.top() + 4.0), vec2(22.0, 16.0));
                            p.rect_filled(b, 3.0, col);
                            p.text(
                                b.center(),
                                Align2::CENTER_CENTER,
                                n.to_string(),
                                FontId::proportional(11.0),
                                WHITE,
                            );
                            x += 25.0;
                        }
                    }
                    if resp.clicked() {
                        self.k = i;
                        self.focus = self.focus.filter(|&j| self.anns.get(j).is_some_and(|a| a.frame == f));
                    }
                }
            });
        });
        self.strip_off = out.state.clamped_offset().x;
    }

    /// The side bar: the checklist and the controls scroll, „Fertig“ stays at the bottom, so
    /// every button is reachable on a small screen.
    fn side(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let busy = self.blocking();
        let open = self.open_proposals();
        let solved_ok = self.model.as_ref().is_some_and(|m| m.solved) && !self.edited;
        let field_done = solved_ok && open == 0;
        let board_done = self.board.none || self.board.complete();
        egui::Panel::bottom("calib_side_end")
            .frame(egui::Frame::NONE.fill(WHITE).inner_margin(egui::Margin {
                top: 8,
                ..Default::default()
            }))
            .show(ui, |ui| self.side_end(ui, busy, field_done, board_done));
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| self.side_body(ui, ctx));
    }

    /// The end of the side bar: „Fertig“ (only when the field and the scoreboard are done, else
    /// what is missing), the keys and the last lines of hb.
    fn side_end(&mut self, ui: &mut egui::Ui, busy: bool, field_done: bool, board_done: bool) {
        ui.set_max_width(ui.available_width());
        let solved_ok = self.model.as_ref().is_some_and(|m| m.solved) && !self.edited;
        if self.minimum_met() && self.open_proposals() == 0 && !solved_ok {
            let b = egui::Button::new(RichText::new("Kamera berechnen").strong().color(INK))
                .fill(ACCENT)
                .min_size(vec2(ui.available_width(), 34.0));
            if ui.add_enabled(!busy, b).clicked() {
                let ctx = ui.ctx().clone();
                self.start(&ctx, Task::Solve);
            }
            ui.add_space(4.0);
        }
        let done = field_done && board_done && !busy;
        let b = egui::Button::new(RichText::new("Fertig – Analyse fortsetzen").strong().color(if done {
            INK
        } else {
            MUTED
        }))
        .fill(if done { ACCENT } else { LINE })
        .min_size(vec2(ui.available_width(), 34.0));
        if ui.add_enabled(done, b).clicked() {
            self.result = Some(true);
        }
        let missing = if !field_done {
            "Erst die Spielfeldpunkte und die Kamera (Schritte 1 und 2 oben)."
        } else if !board_done {
            "Noch die Anzeigetafel: setzen oder „keine in der Halle“ wählen."
        } else {
            ""
        };
        if !missing.is_empty() {
            ui.label(RichText::new(missing).size(11.0).color(REVIEW));
        }
        ui.add_space(4.0);
        for l in self
            .tail
            .lines
            .iter()
            .rev()
            .take(2)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
        {
            ui.add(egui::Label::new(RichText::new(l).monospace().size(10.0).color(MUTED)).truncate());
        }
        ui.label(
            RichText::new("Tasten: Enter bestätigen · Umschalt+Enter alle · Entf verwerfen · Leertaste nächster Vorschlag · Pfeil links/rechts Bild · K Kontrollpunkt")
                .size(11.0)
                .color(MUTED),
        );
    }

    /// What is to do in this screen, as a list: done, the current one, still open.
    fn checklist(&self, ui: &mut egui::Ui, n: usize, open: usize, solved_ok: bool) {
        let points_ok = self.minimum_met() && open == 0;
        let points = if open > 0 {
            format!("{open} Vorschläge prüfen")
        } else if points_ok {
            format!("{n} Punkte bestätigt")
        } else {
            format!("{n} von mindestens {MIN_POINTS}, in beiden Hälften")
        };
        let camera = match &self.model {
            Some(m) if solved_ok => format!("Restfehler {:.1} px – liegen die Linien richtig?", m.mean_px),
            _ if points_ok => "„Kamera berechnen“ klicken".into(),
            _ => "nach den Punkten".into(),
        };
        let bench = match self.bench.as_str() {
            "nah" => "Kameraseite",
            "fern" => "gegenüber",
            _ => "freiwillig – hilft bei den Rückennummern",
        };
        let board = if self.board.none {
            "keine in der Halle".to_string()
        } else if self.board.complete() {
            "gesetzt".to_string()
        } else if self.board.corners.len() < 4 {
            format!(
                "{}/4 Ecken, dann 3 Rahmen – oder „keine in der Halle“",
                self.board.corners.len()
            )
        } else {
            format!("{}/3 Rahmen auf der Tafel", self.board.boxes.len())
        };
        let board_done = self.board.none || self.board.complete();
        // (label, done, optional, detail)
        let items = [
            ("Spielfeldpunkte setzen", points_ok, false, points),
            ("Kamera berechnen", solved_ok && points_ok, false, camera),
            ("Wechselzone wählen", !self.bench.is_empty(), true, bench.to_string()),
            ("Anzeigetafel setzen", board_done, false, board),
        ];
        let all = items.iter().all(|i| i.1 || i.2);
        let current = items.iter().position(|i| !i.1 && !i.2);
        egui::Frame::NONE
            .fill(PAPER)
            .corner_radius(6.0)
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("ZU TUN IN DIESEM BILDSCHIRM").size(11.0).color(MUTED));
                ui.add_space(2.0);
                let row =
                    |ui: &mut egui::Ui, i: usize, label: &str, done: bool, optional: bool, detail: &str, now: bool| {
                        ui.horizontal(|ui| {
                            let (rect, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                            let c = rect.center();
                            let p = ui.painter();
                            if done {
                                p.circle_filled(c, 7.0, ACCENT);
                                let st = Stroke::new(1.6, INK);
                                p.line_segment([c + vec2(-3.5, 0.0), c + vec2(-1.0, 2.8)], st);
                                p.line_segment([c + vec2(-1.0, 2.8), c + vec2(3.8, -2.8)], st);
                            } else if now {
                                p.circle_filled(c, 7.0, INK);
                                p.text(
                                    c,
                                    Align2::CENTER_CENTER,
                                    i.to_string(),
                                    FontId::proportional(10.0),
                                    WHITE,
                                );
                            } else {
                                p.circle_stroke(c, 6.5, Stroke::new(1.2, MUTED));
                                p.text(
                                    c,
                                    Align2::CENTER_CENTER,
                                    i.to_string(),
                                    FontId::proportional(10.0),
                                    MUTED,
                                );
                            }
                            ui.vertical(|ui| {
                                let t = RichText::new(if optional {
                                    format!("{label} (freiwillig)")
                                } else {
                                    label.into()
                                })
                                .size(13.0);
                                ui.label(if now {
                                    t.strong().color(INK)
                                } else if done {
                                    t.color(INK)
                                } else {
                                    t.color(MUTED)
                                });
                                if !detail.is_empty() {
                                    ui.add(
                                        egui::Label::new(RichText::new(detail).size(11.0).color(if now {
                                            INK
                                        } else {
                                            MUTED
                                        }))
                                        .wrap(),
                                    );
                                }
                            });
                        });
                    };
                for (k, (label, done, optional, detail)) in items.iter().enumerate() {
                    row(ui, k + 1, label, *done, *optional, detail, current == Some(k));
                }
                row(
                    ui,
                    items.len() + 1,
                    "Fertig – Analyse fortsetzen",
                    false,
                    false,
                    if all { "unten klicken" } else { "" },
                    all,
                );
            });
    }

    fn side_body(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let busy = self.blocking();
        ui.set_max_width(ui.available_width());
        ui.label(
            RichText::new("SPIELFELD VERMESSEN")
                .font(theme::display(20.0))
                .color(INK),
        );
        ui.add_space(4.0);

        let (n, l, r) = self.coverage();
        let open = self.open_proposals();
        let solved_ok = self.model.as_ref().is_some_and(|m| m.solved) && !self.edited;
        self.checklist(ui, n, open, solved_ok);
        ui.add_space(8.0);

        // what to do now
        let board_done = self.board.none || self.board.complete();
        let todo: String = if busy {
            self.msg.clone()
        } else if self.board_edit && !self.board.none && self.board.corners.len() < 4 {
            let k = if self.board.frame == Some(self.frame()) {
                self.board.corners.len()
            } else {
                0
            };
            format!(
                "Anzeigetafel: im Bild die Ecke {} der Tafel anklicken ({}/4), in einem Bild, in dem die Ziffern gut zu sehen sind.",
                CORNERS[k.min(3)],
                k + 1
            )
        } else if !self.board.none && self.board.corners.len() == 4 && self.board.boxes.len() < 3 {
            let k = self.board.boxes.len();
            format!(
                "Anzeigetafel: auf der entzerrten Tafel unten einen Rahmen um {} ziehen ({}/3).",
                BOXES[k],
                k + 1
            )
        } else if open > 0 {
            "Liegen die violetten Punkte richtig? Enter bestätigt einen, Umschalt+Enter alle. Ziehen korrigiert, Entf verwirft.".into()
        } else if self.confirmed_est().len() < MIN_CLICKS {
            format!(
                "Klicke ins Bild, wo „{}“ ist (die Mitte der Linie). Nach {} Punkten schlägt die VideoAnalyse den Rest vor. Nicht im Bild? Unten ein anderes Schlüsselbild wählen oder rechts einen anderen Punkt.",
                self.court.points[self.cur].label,
                MIN_CLICKS - self.confirmed_est().len().min(MIN_CLICKS)
            )
        } else if !self.minimum_met() {
            format!(
                "Noch {} Punkte, auch in beiden Hälften: Punkt im Feldplan wählen und ins Bild klicken.",
                MIN_POINTS.saturating_sub(n).max(1)
            )
        } else if solved_ok && !board_done {
            "Die Feldlinien sollten jetzt in allen Bildern auf den echten Linien liegen. Wenn ja: hier \
             darunter die Anzeigetafel setzen – oder „keine in der Halle“ wählen."
                .into()
        } else if solved_ok {
            "Alles erledigt. Liegen die Feldlinien in allen Bildern auf den echten Linien? Dann unten „Fertig – \
             Analyse fortsetzen“."
                .into()
        } else {
            "Genug Punkte – Kamera berechnen.".into()
        };
        egui::Frame::NONE
            .fill(PAPER)
            .corner_radius(6.0)
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    if busy {
                        ui.spinner();
                    }
                    ui.add(egui::Label::new(RichText::new(todo).size(13.0).color(INK)).wrap());
                });
            });
        if !self.msg.is_empty() && !busy {
            ui.add_space(4.0);
            ui.label(
                RichText::new(&self.msg)
                    .size(12.0)
                    .color(if self.msg_err { REVIEW } else { MUTED }),
            );
        }
        ui.add_space(8.0);
        // the field done, the scoreboard next: its section right here instead of far below
        let board_first = solved_ok && open == 0 && !board_done;
        if board_first {
            self.board_ui(ui);
            ui.add_space(12.0);
        }

        // all proposals at once (after a look at the lines in the pictures)
        if open > 1 && !busy {
            let b = egui::Button::new(
                RichText::new(format!("Alle {open} Vorschläge bestätigen"))
                    .strong()
                    .color(WHITE),
            )
            .fill(PROPOSED)
            .min_size(vec2(ui.available_width(), 30.0));
            if ui
                .add(b)
                .on_hover_text("Umschalt+Enter. Verdeckte oder falsche Punkte vorher verwerfen oder ziehen.")
                .clicked()
            {
                self.confirm_all();
            }
            ui.add_space(8.0);
        }
        // proposal under review
        if let Some(f) = self.focus.filter(|&f| f < self.anns.len()) {
            let a = self.anns[f].clone();
            ui.label(
                RichText::new(self.label(&a.name))
                    .strong()
                    .size(15.0)
                    .color(if a.proposed { PROPOSED } else { INK }),
            );
            ui.add_enabled_ui(!busy, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if a.proposed
                        && ui
                            .add(
                                egui::Button::new(RichText::new("Bestätigen (Enter)").strong())
                                    .fill(CONFIRMED.gamma_multiply(0.25)),
                            )
                            .clicked()
                    {
                        self.confirm(f);
                    }
                    if ui
                        .button("Verwerfen (Entf)")
                        .on_hover_text("z. B. wenn der Punkt verdeckt ist")
                        .clicked()
                    {
                        self.delete(f);
                    }
                    if open > 0 && ui.button("Später").clicked() {
                        self.next_proposal();
                    }
                });
                let here = self
                    .anns
                    .iter()
                    .filter(|x| x.proposed && x.frame == self.frame())
                    .count();
                if here > 1
                    && ui
                        .button(format!("Alle {here} Vorschläge in diesem Bild bestätigen"))
                        .clicked()
                {
                    self.confirm_all_here();
                }
            });
            ui.add_space(8.0);
        }

        // court plan: choose a point
        ui.label(RichText::new("Feldplan – Punkt wählen").size(12.0).color(MUTED));
        self.court_plan(ui);
        if let Some(m) = &self.model {
            let final_ = m.solved && !self.edited;
            ui.label(
                RichText::new(format!(
                    "Kamera{}: {}",
                    if final_ { "" } else { " (vorläufig)" },
                    camera_place(m.cam.c)
                ))
                .size(12.0)
                .color(if final_ { INK } else { MUTED }),
            )
            .on_hover_text("Aus den Punkten berechnete Position des Stativs: seitlich zur Mittellinie, Abstand zur nahen Seitenlinie, Höhe über dem Boden");
        }
        let cur = self.court.points[self.cur].clone();
        let set = self.anns.iter().filter(|a| a.name == cur.name).count();
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(format!("Gewählt: {}", cur.label)).size(12.0).color(INK));
            if set > 0
                && ui
                    .add_enabled(!busy, egui::Button::new(RichText::new("Löschen").size(12.0)))
                    .on_hover_text(if set == 1 {
                        "Den Punkt entfernen (gesetzt in 1 Bild). Rechtsklick im Feldplan geht auch.".to_string()
                    } else {
                        format!("Den Punkt aus allen {set} Bildern entfernen. Rechtsklick im Feldplan geht auch.")
                    })
                    .clicked()
            {
                self.delete_point(&cur.name);
            }
        });
        ui.add_space(8.0);

        // the substitution zone: only its side matters (4.5 m either side of the centre line),
        // so it can be chosen even where it is outside every picture
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Wechselzone").size(12.0).color(INK).strong());
            for (side, label, tip) in [
                (
                    "nah",
                    "Kameraseite",
                    "Bänke und Wechselzone auf der Seite der Kamera (oft nicht im Bild)",
                ),
                (
                    "fern",
                    "gegenüber",
                    "Bänke und Wechselzone an der Seitenlinie gegenüber der Kamera",
                ),
                (
                    "",
                    "weiß nicht",
                    "Die VideoAnalyse versucht es aus den Wegen zu erkennen",
                ),
            ] {
                if ui
                    .selectable_label(self.bench == side, label)
                    .on_hover_text(tip)
                    .clicked()
                    && self.bench != side
                {
                    match save_bench(&self.dir, side) {
                        Ok(()) => self.bench = side.to_string(),
                        Err(e) => {
                            self.msg = e;
                            self.msg_err = true;
                        }
                    }
                }
            }
        });
        if self.bench.is_empty() {
            ui.label(
                RichText::new(
                    "Wo sitzen die Bänke? Spieler wechseln nur dort ein und aus – das hält die Rückennummern stabil.",
                )
                .size(11.0)
                .color(REVIEW),
            );
        }
        if !board_first {
            ui.add_space(8.0);
            self.board_ui(ui);
            ui.add_space(8.0);
        }

        // progress
        ui.label(
            RichText::new(format!(
                "Bestätigt: {n} Punkte (links {l}, rechts {r}) · offen: {open} Vorschläge"
            ))
            .size(12.0)
            .color(INK),
        );
        if !self.minimum_met() {
            ui.label(
                RichText::new(format!("Für die Kamera: {MIN_POINTS} Punkte, in beiden Hälften"))
                    .size(11.0)
                    .color(MUTED),
            );
        }
        if let Some(m) = self.model.as_ref().filter(|m| m.solved) {
            let col = if m.met { CONFIRMED } else { REVIEW };
            ui.label(
                RichText::new(format!(
                    "Kamera: Restfehler {:.1} px (Grenze {:.1} px){}",
                    m.mean_px,
                    m.limit_px,
                    if self.edited { " – veraltet" } else { "" }
                ))
                .size(12.0)
                .color(col),
            );
            let outliers: Vec<(usize, String)> = self
                .anns
                .iter()
                .enumerate()
                .filter(|(_, a)| m.residuals.get(&(a.name.clone(), a.frame)).is_some_and(|r| r.1))
                .map(|(i, a)| (i, self.label(&a.name)))
                .collect();
            for (i, name) in outliers {
                if ui
                    .link(RichText::new(format!("auffällig: {name}")).color(REVIEW).size(12.0))
                    .clicked()
                {
                    if let Some(k) = self.kf_of(self.anns[i].frame) {
                        self.k = k;
                    }
                    self.focus = Some(i);
                }
            }
        }
        ui.add_space(10.0);

        ui.add_enabled_ui(!busy, |ui| {
            ui.horizontal_wrapped(|ui| {
                if let Some(n) = self.moved_part
                    && ui
                        .button(format!("Teil {n} eigens vermessen"))
                        .on_hover_text(format!(
                            "Die Kamera stand ab Teil {n} offenbar an einem anderen Platz: Teil {n} bekommt eigene \
                             Schlüsselbilder und eine eigene Vermessung; die Analyse rechnet die Schlüsselbilder neu"
                        ))
                        .clicked()
                {
                    let game = game_dir(&self.dir);
                    let args = [
                        "split-camera".into(),
                        "--run".into(),
                        game.to_string_lossy().into_owned(),
                        "--part".into(),
                        n.to_string(),
                    ];
                    match hb::output(&self.hb, &args) {
                        Ok(_) => self.result = Some(true),
                        Err(e) => self.say(e, true),
                    }
                }
                if let Some((_, n)) = &self.same_camera
                    && ui
                        .button(format!("Gleiche Kamera wie Teil {n}"))
                        .on_hover_text(
                            "Die Kamera stand am selben Platz: übernimmt die Vermessung, ohne Punkte zu klicken",
                        )
                        .clicked()
                {
                    self.start(ctx, Task::SameCamera);
                }
                let can_propose =
                    self.confirmed_est().len() >= MIN_CLICKS || (!self.refs.is_empty() && !self.refs_failed);
                if can_propose
                    && ui
                        .button("Neue Vorschläge")
                        .on_hover_text("Berechnet Vorschläge für alle noch fehlenden Punkte neu")
                        .clicked()
                {
                    let task = if self.confirmed_est().len() >= MIN_CLICKS {
                        Task::Propose
                    } else {
                        Task::FromGames
                    };
                    self.start(ctx, task);
                }
            });
            ui.add_space(6.0);
            if !self.confirm_reset {
                if ui
                    .button("Alles zurücksetzen …")
                    .on_hover_text("Alle Punkte und die Kamera dieses Spiels löschen und neu beginnen")
                    .clicked()
                {
                    self.confirm_reset = true;
                }
            } else {
                egui::Frame::NONE
                    .fill(REVIEW.gamma_multiply(0.12))
                    .corner_radius(6.0)
                    .inner_margin(egui::Margin::same(8))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!(
                                    "Alle {} Punkte und die Kamera dieses Spiels löschen?",
                                    self.anns.len()
                                ))
                                .size(12.0)
                                .color(INK),
                            )
                            .wrap(),
                        );
                        ui.horizontal(|ui| {
                            if ui
                                .add(
                                    egui::Button::new(RichText::new("Ja, zurücksetzen").strong().color(WHITE))
                                        .fill(REVIEW),
                                )
                                .clicked()
                            {
                                self.confirm_reset = false;
                                self.reset();
                            }
                            if ui.button("Abbrechen").clicked() {
                                self.confirm_reset = false;
                            }
                        });
                    });
            }
        });
    }

    /// The scoreboard: none in the hall, or its corners on a keyframe and the boxes around clock
    /// and goals on the rectified board (scoreboard.json for `hb scoreboard`).
    fn board_ui(&mut self, ui: &mut egui::Ui) {
        let busy = self.blocking();
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Anzeigetafel").size(12.0).color(INK).strong());
            for (none, label, tip) in [
                (
                    false,
                    "vorhanden",
                    "Spielzeit und Spielstand werden aus dem Video gelesen",
                ),
                (
                    true,
                    "keine in der Halle",
                    "Ohne Tafel entfallen das Lesen der Tafel und die Torsuche",
                ),
            ] {
                if ui
                    .selectable_label(self.board.none == none, label)
                    .on_hover_text(tip)
                    .clicked()
                    && self.board.none != none
                {
                    match save_match(&self.dir, "scoreboard", if none { "keine" } else { "" }) {
                        Ok(()) => {
                            self.board.none = none;
                            self.board_edit = false;
                        }
                        Err(e) => self.say(e, true),
                    }
                }
            }
        });
        if self.board.none {
            return;
        }
        if self.board.corners.len() < 4 {
            if self.board_edit {
                let n = if self.board.frame == Some(self.frame()) {
                    self.board.corners.len()
                } else {
                    0
                };
                ui.label(
                    RichText::new(format!(
                        "Im Bild die Ecke {} der Tafel anklicken ({}/4), in einem Bild, in dem die Ziffern gut zu sehen sind.",
                        CORNERS[n],
                        n + 1
                    ))
                    .size(11.0)
                    .color(INK),
                );
                if ui.small_button("Abbrechen").clicked() {
                    self.board = Board::load(&self.dir);
                    self.board_edit = false;
                }
            } else {
                ui.label(
                    RichText::new(
                        "Nicht gesetzt: Spielzeit und Spielstand werden nicht gelesen – ohne Tafel keine Tore, \
                         Torszenen und Wurfbilder. Gibt es keine Tafel, „keine in der Halle“ wählen.",
                    )
                    .size(11.0)
                    .color(REVIEW),
                );
                if ui
                    .add_enabled(
                        !busy,
                        egui::Button::new(RichText::new("Anzeigetafel setzen").strong().color(INK)).fill(ACCENT),
                    )
                    .on_hover_text("Vier Ecken im Bild anklicken, dann Rahmen um Spielzeit und Tore ziehen")
                    .clicked()
                {
                    self.board.corners.clear();
                    self.board.boxes.clear();
                    self.board.frame = None;
                    self.board_edit = true;
                }
            }
            return;
        }
        self.board_view(ui);
        let n = self.board.boxes.len();
        ui.label(
            RichText::new(if n < 3 {
                format!("Auf der Tafel einen Rahmen um {} ziehen ({}/3).", BOXES[n], n + 1)
            } else {
                "Gespeichert. Die Kästchen sollten ungefähr auf den Ziffern liegen – beim Lesen legt die VideoAnalyse sie genau darauf.".to_string()
            })
            .size(11.0)
            .color(if n < 3 { INK } else { MUTED }),
        );
        ui.horizontal(|ui| {
            if ui.small_button("Rahmen neu").clicked() {
                self.board.boxes.clear();
                self.board_edit = true;
            }
            if ui.small_button("Ecken neu").clicked() {
                self.board.corners.clear();
                self.board.boxes.clear();
                self.board.frame = None;
                self.board_edit = true;
            }
            if ui.small_button("Entfernen").clicked() {
                match Board::remove(&self.dir) {
                    Ok(()) => {
                        self.board = Board::load(&self.dir);
                        self.board_edit = false;
                    }
                    Err(e) => self.say(e, true),
                }
            }
        });
    }

    /// The rectified board (from its keyframe) with the boxes and digit cells; dragging draws
    /// the next box.
    fn board_view(&mut self, ui: &mut egui::Ui) {
        let (bw, bh) = self.board.size();
        let avail = ui.available_width();
        let h = (avail * (bh / bw) as f32).min(150.0);
        let w = (h * (bw / bh) as f32).min(avail);
        let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::drag());
        let p = ui.painter_at(rect.expand(1.0));
        let tex = self
            .board
            .frame
            .and_then(|f| self.kf_of(f))
            .and_then(|k| self.tex[k].clone());
        match tex {
            Some(t) => {
                let [iw, ih] = self.img_size;
                let n = 8;
                let mut mesh = egui::Mesh::with_texture(t.id());
                for j in 0..=n {
                    for i in 0..=n {
                        let (fx, fy) = (i as f64 / n as f64, j as f64 / n as f64);
                        let [u, v] = self.board.at(fx, fy);
                        mesh.vertices.push(egui::epaint::Vertex {
                            pos: rect.lerp_inside(vec2(fx as f32, fy as f32)),
                            uv: pos2(u as f32 / iw, v as f32 / ih),
                            color: Color32::WHITE,
                        });
                    }
                }
                for j in 0..n {
                    for i in 0..n {
                        let a = (j * (n + 1) + i) as u32;
                        let s = (n + 1) as u32;
                        mesh.add_triangle(a, a + 1, a + s + 1);
                        mesh.add_triangle(a, a + s + 1, a + s);
                    }
                }
                p.add(egui::Shape::mesh(mesh));
            }
            None => {
                p.rect_filled(rect, 2.0, LINE);
            }
        }
        let share = |q: Pos2| {
            let t = (q - rect.min) / rect.size();
            pos2(t.x.clamp(0.0, 1.0), t.y.clamp(0.0, 1.0))
        };
        let at = |s: [f64; 4]| {
            Rect::from_min_max(
                rect.lerp_inside(vec2(s[0] as f32, s[1] as f32)),
                rect.lerp_inside(vec2(s[2] as f32, s[3] as f32)),
            )
        };
        for c in self.board.cell_shares() {
            p.rect_stroke(
                at(c),
                0.0,
                Stroke::new(1.0, ACCENT.gamma_multiply(0.8)),
                egui::StrokeKind::Inside,
            );
        }
        for b in &self.board.boxes {
            p.rect_stroke(at(*b), 0.0, Stroke::new(2.0, ACCENT), egui::StrokeKind::Outside);
        }
        if self.board.boxes.len() >= 3 {
            return;
        }
        if resp.drag_started() {
            self.board_drag = resp.interact_pointer_pos().map(share);
        }
        if let (Some(s), Some(q)) = (self.board_drag, resp.interact_pointer_pos()) {
            let e = share(q);
            p.rect_stroke(
                Rect::from_two_pos(rect.lerp_inside(s.to_vec2()), rect.lerp_inside(e.to_vec2())),
                0.0,
                Stroke::new(2.0, WHITE),
                egui::StrokeKind::Outside,
            );
            if resp.drag_stopped() {
                self.board_drag = None;
                let (x0, x1) = (s.x.min(e.x) as f64, s.x.max(e.x) as f64);
                let (y0, y1) = (s.y.min(e.y) as f64, s.y.max(e.y) as f64);
                if x1 - x0 > 0.03 && y1 - y0 > 0.03 {
                    self.board.boxes.push([x0, y0, x1, y1]);
                    if self.board.complete() {
                        match self.board.save(&self.dir) {
                            Ok(()) => {
                                self.board_edit = false;
                                self.say("Anzeigetafel gespeichert.".into(), false);
                            }
                            Err(e) => self.say(e, true),
                        }
                    }
                }
            }
        }
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        }
    }

    /// Top view of the court (camera at the bottom) with all catalogue points: click selects.
    fn court_plan(&mut self, ui: &mut egui::Ui) {
        let w = ui.available_width();
        let s = (w - 20.0) / 40.0;
        // the camera of the current model, usually some metres behind the near side line
        let cam = self.model.as_ref().map(|m| m.cam.c);
        let behind = cam.map_or(0.0, |c| (-HALF_Y - c[1]).clamp(0.0, 15.0) as f32);
        let extra = if cam.is_some() { behind * s + 6.0 } else { 0.0 };
        let (rect, resp) = ui.allocate_exact_size(vec2(w, w * 0.5 + 16.0 + extra), Sense::click());
        let p = ui.painter_at(rect.expand(2.0));
        p.rect_filled(rect, 4.0, Color32::from_rgb(0xe8, 0xf3, 0xef));
        let o = pos2(rect.center().x, rect.top() + 8.0 + 10.0 * s);
        let at = |x: f64, y: f64| pos2(o.x + x as f32 * s, o.y - y as f32 * s);
        for g in &self.court.lines {
            for l in &g.lines {
                let pts: Vec<Pos2> = l.iter().map(|q| at(q[0], q[1])).collect();
                p.add(egui::Shape::line(
                    pts,
                    Stroke::new(if g.name == "torrahmen" { 2.0 } else { 1.0 }, MUTED),
                ));
            }
        }
        if !self.bench.is_empty() {
            let y = if self.bench == "nah" { -10.0 } else { 10.0 };
            p.line_segment([at(-4.5, y), at(4.5, y)], Stroke::new(5.0, ACCENT));
            p.text(
                at(0.0, y) + vec2(0.0, if self.bench == "nah" { -6.0 } else { 6.0 }),
                if self.bench == "nah" {
                    Align2::CENTER_BOTTOM
                } else {
                    Align2::CENTER_TOP
                },
                "Wechselzone",
                FontId::proportional(10.0),
                INK,
            );
        }
        match cam {
            Some(c) => {
                let q = at(c[0].clamp(-21.0, 21.0), c[1].max(-HALF_Y - 15.0));
                p.line_segment([q, at(0.0, 0.0)], Stroke::new(1.0, INK.gamma_multiply(0.25)));
                let body = Rect::from_center_size(q, vec2(12.0, 8.0));
                p.rect_filled(body, 2.0, INK);
                p.circle_filled(body.center_top() + vec2(0.0, -1.0), 2.5, INK);
                p.text(
                    q + vec2(10.0, 0.0),
                    Align2::LEFT_CENTER,
                    "Kamera",
                    FontId::proportional(10.0),
                    INK,
                );
            }
            None => {
                p.text(
                    pos2(rect.center().x, rect.bottom() - 1.0),
                    Align2::CENTER_BOTTOM,
                    "Kamera",
                    FontId::proportional(10.0),
                    MUTED,
                );
            }
        }
        let hover = resp.hover_pos();
        let mut best: Option<(usize, f32)> = None;
        for (i, pt) in self.court.points.iter().enumerate() {
            // the upper post ends sit a little above the lower ones
            let q = at(pt.xyz[0], pt.xyz[1]) + vec2(0.0, -(pt.xyz[2] as f32) * 3.0);
            let confirmed = self.anns.iter().any(|a| a.name == pt.name && !a.proposed);
            let proposed = self.anns.iter().any(|a| a.name == pt.name && a.proposed);
            let col = if confirmed {
                CONFIRMED
            } else if proposed {
                PROPOSED
            } else {
                Color32::from_gray(150)
            };
            p.circle_filled(q, 3.5, col);
            if i == self.cur {
                p.circle_stroke(q, 7.0, Stroke::new(2.0, INK));
            }
            if let Some(h) = hover {
                let d = h.distance(q);
                if d < 10.0 && best.is_none_or(|b| d < b.1) {
                    best = Some((i, d));
                }
            }
        }
        if let Some((i, _)) = best
            && resp.secondary_clicked()
        {
            self.cur = i;
            self.focus = None;
        }
        if !self.blocking() {
            resp.context_menu(|ui| {
                let pt = self.court.points[self.cur].clone();
                let set = self.anns.iter().filter(|a| a.name == pt.name).count();
                ui.label(RichText::new(&pt.label).strong());
                if set == 0 {
                    ui.label(RichText::new("nicht gesetzt").color(MUTED));
                } else if ui
                    .button(if set == 1 {
                        "Löschen".to_string()
                    } else {
                        format!("Löschen (in allen {set} Bildern)")
                    })
                    .clicked()
                {
                    self.delete_point(&pt.name);
                    ui.close();
                }
            });
        }
        if let Some((i, _)) = best {
            resp.clone().on_hover_text(&self.court.points[i].label);
            if resp.clicked() {
                self.cur = i;
                self.focus = None;
                // jump to a keyframe where the model sees the point, if the current one doesn't
                self.show_point(i);
            }
        }
    }

    /// Switches to the keyframe where catalogue point i is closest to the image centre.
    fn show_point(&mut self, i: usize) {
        let Some(m) = &self.model else { return };
        let xyz = self.court.points[i].xyz;
        let [w, h] = self.img_size;
        let score = |k: &Keyframe| {
            let r = m.rots.get(&k.frame)?;
            let (u, v) = m.cam.project(r, xyz)?;
            (m.cam.depth(r, xyz) > 0.5 && u > 20.0 && v > 20.0 && u < w as f64 - 20.0 && v < h as f64 - 20.0)
                .then(|| (u - w as f64 / 2.0).abs() / w as f64 + (v - h as f64 / 2.0).abs() / h as f64)
        };
        if score(&self.kfs[self.k]).is_some() {
            return;
        }
        if let Some((k, _)) = self
            .kfs
            .iter()
            .enumerate()
            .filter_map(|(k, kf)| score(kf).map(|s| (k, s)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
        {
            self.k = k;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn annotations_round_trip() {
        let dir = std::env::temp_dir().join(format!("spielwerk-calib-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let a = vec![Ann {
            name: "ecke_links_nah".into(),
            frame: 12,
            u: 1.5,
            v: 2.0,
            control: false,
            proposed: true,
        }];
        save_anns(&dir, &a).unwrap();
        assert_eq!(load_anns(&dir).unwrap(), a);
        let txt = std::fs::read_to_string(dir.join("annotations.json")).unwrap();
        assert!(txt.contains("\"format_version\": 1"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn camera_place_in_words() {
        assert_eq!(
            camera_place([-2.24, -16.2, 4.26]),
            "2,2 m links der Mitte · 6,2 m hinter der Seitenlinie · 4,3 m hoch"
        );
        assert_eq!(
            camera_place([0.01, -9.0, 3.0]),
            "auf Höhe der Mittellinie · 1,0 m innerhalb des Felds · 3,0 m hoch"
        );
    }

    #[test]
    fn half_of_points() {
        let c = Court {
            points: vec![
                CourtPoint {
                    name: "a".into(),
                    label: "A".into(),
                    xyz: [-20.0, 0.0, 0.0],
                },
                CourtPoint {
                    name: "m".into(),
                    label: "M".into(),
                    xyz: [0.0, 10.0, 0.0],
                },
            ],
            lines: vec![],
        };
        assert_eq!(c.half("a"), "links");
        assert_eq!(c.half("m"), "mitte");
    }

    #[test]
    fn bench_side_kept_in_match_json() {
        let dir = std::env::temp_dir().join(format!("spielwerk-bench-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("match.json"),
            r#"{"home":"H","guest":"G","roster":{"heim":[7]},"x":1}"#,
        )
        .unwrap();
        assert_eq!(load_bench(&dir), "");
        save_bench(&dir, "nah").unwrap();
        assert_eq!(load_bench(&dir), "nah");
        let v: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(dir.join("match.json")).unwrap()).unwrap();
        assert_eq!(
            (v["home"].as_str(), v["x"].as_i64(), v["roster"]["heim"][0].as_i64()),
            (Some("H"), Some(1), Some(7))
        );
        save_bench(&dir, "").unwrap();
        assert_eq!(load_bench(&dir), "");
    }
}

/// The part from which on `hb solve` found the camera moved („Kamera ab Teil n vermutlich
/// umgestellt“), from its last output lines.
fn moved_part<'a>(lines: impl Iterator<Item = &'a String>) -> Option<usize> {
    lines
        .filter_map(|l| l.trim().strip_prefix("Kamera ab Teil "))
        .find_map(|rest| rest.split_whitespace().next()?.parse().ok())
}

/// The game a field screen belongs to: its run, or for a camera segment `cam<k>/` the run
/// around it.
fn game_dir(dir: &Path) -> PathBuf {
    match dir.parent() {
        Some(p)
            if p.join(hb_rundir::SEGMENTS_FILE).is_file()
                && dir.file_name().is_some_and(|n| n.to_string_lossy().starts_with("cam")) =>
        {
            p.to_path_buf()
        }
        _ => dir.to_path_buf(),
    }
}

#[cfg(test)]
mod moved_tests {
    #[test]
    fn moved_part_from_solve_output() {
        let lines: Vec<String> = [
            "  Teil 1: 12.54 px (28 Zuordnungen)  <-- auffällig",
            "  Teil 2: 1.61 px (24 Zuordnungen)",
            "Kamera ab Teil 2 vermutlich umgestellt: Teil 2 eigens vermessen (`hb split-camera --part 2`)",
            "Gespeichert: /x/calibration.json",
        ]
        .map(String::from)
        .into();
        assert_eq!(super::moved_part(lines.iter()), Some(2));
        assert_eq!(super::moved_part(lines[..2].iter()), None);
    }
}
