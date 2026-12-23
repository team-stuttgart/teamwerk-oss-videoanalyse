//! `hb possession-label`: label for every second of a range where the ball is (holder, free
//! ball, pause, unclear) in a window. Port of internal/possessionui.

use std::collections::HashMap;

use anyhow::Result;
use hb_annotate as annotate;
use hb_cv::MatU8;
use hb_detections::Person as Detection;
use hb_possession::{self as possession, GT, Label, Point, pt};
use hb_rundir::Run;
use hb_tracks::Set;
use hb_usererr::user_err;
use hb_vision::{self as vision, Color, bgr};

const SIDEBAR_W: usize = 360;
const LINE_H: i32 = 18;
const WINDOW: &str = "hb possession-label";

/// GTFile is the ground truth file in the run directory.
pub const GT_FILE: &str = "possession_gt.csv";

/// KeyHelp is the single source for the key bindings: side bar and docs/development/cli.md.
pub const KEY_HELP: [[&str; 2]; 10] = [
    ["Klick auf Spieler", "Ballhalter"],
    ["Klick daneben", "Ball frei an dieser Stelle"],
    ["p", "Pause (Spiel unterbrochen)"],
    ["?", "unklar (wird nicht gewertet)"],
    ["Pfeil links/rechts, a/d", "1 s zurueck/vor"],
    [", / .", "1 Frame zurueck/vor (Ansicht)"],
    ["Leertaste", "2 s abspielen, dann zurueck"],
    ["n", "naechste offene Sekunde"],
    ["z", "Ansicht vergroessern an/aus"],
    ["q / Esc", "beenden (alles ist gespeichert)"],
];

const COLOR_HOME: Color = [0, 220, 255, 0];
const COLOR_GUEST: Color = [255, 120, 255, 0];
const COLOR_OTHER: Color = [160, 160, 160, 0];
const COLOR_HOLDER: Color = [60, 220, 60, 0];
const COLOR_FREE: Color = [255, 80, 255, 0];
const COLOR_TEXT: Color = [235, 235, 235, 0];
const COLOR_INFO: Color = [0, 230, 255, 0];

/// second is one labelling step.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Second {
    t: f64,
    frame: i64,
}

struct SpanFrame {
    t: f64,
    img: MatU8,
}

/// Span of frames decoded around a second: a few before (stepping back) and 2 s after
/// (playback).
const SPAN_BEFORE: i64 = 10;
const SPAN_AFTER: i64 = 62;

/// Tool is the state of the labelling window.
pub struct Tool {
    run: Run,
    gt: GT,
    video: Option<vision::Reader>,
    /// decoded frames around the current second
    span: HashMap<i64, SpanFrame>,
    ts: Set,
    by_frame: HashMap<i64, Vec<Detection>>,
    steps: Vec<Second>,
    /// current second
    idx: usize,
    /// view frames relative to the second's frame
    offset: i64,
    zoom: bool,
    /// play 2 s from the second's frame, then return
    play: bool,
    mouse: Point,
    message: String,
}

/// The frame nearest to every full second of [start, end) (Go: part of New).
fn seconds(poses: &HashMap<i64, hb_geometry::Pose>, start: f64, end: f64) -> Vec<Second> {
    let mut frames: Vec<i64> = poses.keys().copied().collect();
    frames.sort_unstable();
    let mut steps = Vec::new();
    let mut j = 0;
    let mut t = start.ceil();
    while t < end {
        while j + 1 < frames.len()
            && (poses[&frames[j + 1]].time_s - t).abs() <= (poses[&frames[j]].time_s - t).abs()
        {
            j += 1;
        }
        if !frames.is_empty() {
            steps.push(Second { t, frame: frames[j] });
        }
        t += 1.0;
    }
    steps
}

impl Tool {
    /// New loads the run's tracks, detections and ground truth for [start, end).
    pub fn new(run: Run, start: f64, end: f64) -> Result<Tool> {
        let geo = hb_geometry::load_calibration(&run.dir)?;
        let ts = hb_tracks::read(run.tracks_csv()).map_err(|e| {
            user_err!("{} fehlt oder ist unlesbar (zuerst hb players): {:#}", run.tracks_csv().display(), e)
        })?;
        let people = hb_detections::read_people(run.detections_csv())?;
        let gt = possession::load_gt(hb_gocompat::join_path(&run.dir.to_string_lossy(), GT_FILE))?;
        let steps = seconds(&geo.poses, start, end);
        if steps.is_empty() {
            return Err(user_err!("keine Frames im Bereich {:.0}-{:.0} s", start, end));
        }
        let mut vr = vision::open_reader(&run.video.path)?;
        vr.load_frame_times(&run.poses_csv().to_string_lossy())?;
        let by_frame = hb_detections::by_frame(&people);
        Ok(Tool::with_data(run, gt, Some(vr), ts, by_frame, steps))
    }

    fn with_data(
        run: Run,
        gt: GT,
        video: Option<vision::Reader>,
        ts: Set,
        by_frame: HashMap<i64, Vec<Detection>>,
        steps: Vec<Second>,
    ) -> Tool {
        let mut t = Tool {
            run,
            gt,
            video,
            span: HashMap::new(),
            ts,
            by_frame,
            steps,
            idx: 0,
            offset: 0,
            zoom: false,
            play: false,
            mouse: pt(-1, -1),
            message: String::new(),
        };
        t.idx = t.gt.first_open(&t.secs()).min(t.steps.len() - 1);
        t
    }

    fn secs(&self) -> Vec<f64> {
        self.steps.iter().map(|s| s.t).collect()
    }

    /// get returns the time and image of a frame near the current second, decoding the
    /// span around the second when needed (exact frame times, see vision::Reader::read_span).
    fn get(&mut self, frame: i64) -> Result<(f64, &MatU8)> {
        if !self.span.contains_key(&frame) {
            self.span.clear();
            let first = (self.steps[self.idx].frame - SPAN_BEFORE).max(0);
            let video = self.video.as_mut().ok_or_else(|| user_err!("Frame {} ausserhalb des Videos", frame))?;
            let (ts, imgs) = video.read_span(first, (SPAN_BEFORE + SPAN_AFTER) as usize)?;
            for (i, (t, img)) in ts.into_iter().zip(imgs).enumerate() {
                self.span.insert(first + i as i64, SpanFrame { t, img });
            }
        }
        match self.span.get(&frame) {
            Some(f) => Ok((f.t, &f.img)),
            None => Err(user_err!("Frame {} ausserhalb des Videos", frame)),
        }
    }

    fn frame(&self) -> i64 {
        self.steps[self.idx].frame + self.offset
    }

    /// people returns the persons' boxes in a frame, as the evaluation sees them.
    fn people(&self, frame: i64) -> Vec<possession::Person> {
        possession::people_at(&self.ts, &self.by_frame, frame, false)
    }

    /// OnMouse labels the current second with a click.
    pub fn on_mouse(&mut self, event: i32, mut x: i32, mut y: i32) {
        if self.zoom {
            let o = self.zoom_origin();
            (x, y) = (x / 2 + o.x as i32, y / 2 + o.y as i32);
        }
        self.mouse = pt(x as i64, y as i64);
        if event != annotate::EVENT_LBUTTON_DOWN || x as i64 >= self.run.video.width {
            return;
        }
        let s = self.steps[self.idx];
        let mut l = Label {
            time_s: s.t,
            frame: self.frame(),
            u: x as f64,
            v: y as f64,
            state: possession::FREE.to_string(),
            track: 0,
        };
        if let Some(tr) = possession::holder_at(&self.people(self.frame()), self.mouse) {
            l.state = possession::HOLDER.to_string();
            l.track = tr;
        }
        self.store(l);
    }

    fn store(&mut self, l: Label) {
        let (time_s, state, track) = (l.time_s, l.state.clone(), l.track);
        if let Err(e) = self.gt.set(l) {
            self.message = format!("Fehler beim Speichern: {e:#}");
            return;
        }
        self.message = format!("{time_s:.0} s: {state}");
        if state == possession::HOLDER {
            self.message += &format!(" (Weg {track})");
        }
        self.move_by(1);
    }

    fn move_by(&mut self, n: i64) {
        self.idx = (self.idx as i64 + n).clamp(0, self.steps.len() as i64 - 1) as usize;
        self.offset = 0;
    }

    /// OnKey handles a key; returns false to quit.
    pub fn on_key(&mut self, key: i32) -> bool {
        let s = self.steps[self.idx];
        match key {
            _ if key == 'q' as i32 || key == 27 => return false,
            _ if annotate::KEYS_PREV.contains(&key) => self.move_by(-1),
            _ if annotate::KEYS_NEXT.contains(&key) => self.move_by(1),
            _ if key == ',' as i32 => self.offset = (-SPAN_BEFORE).max(self.offset - 1),
            _ if key == '.' as i32 => self.offset = (SPAN_AFTER - 1).min(self.offset + 1),
            _ if key == 'z' as i32 => self.zoom = !self.zoom,
            _ if key == 'n' as i32 => {
                self.idx = self.gt.first_open(&self.secs()).min(self.steps.len() - 1);
                self.offset = 0;
            }
            _ if key == 'p' as i32 => self.store(Label {
                time_s: s.t,
                frame: s.frame,
                state: possession::PAUSE.to_string(),
                ..Label::default()
            }),
            _ if key == '?' as i32 => self.store(Label {
                time_s: s.t,
                frame: s.frame,
                state: possession::UNCLEAR.to_string(),
                ..Label::default()
            }),
            _ if key == ' ' as i32 => self.play = true,
            _ => {}
        }
        true
    }

    fn zoom_origin(&self) -> Point {
        let (w, h) = (self.run.video.width, self.run.video.height);
        let mut c = self.mouse;
        if c.x < 0 {
            c = pt(w / 2, h / 2);
        }
        pt((c.x - w / 4).min(w - w / 2).max(0), (c.y - h / 4).min(h - h / 2).max(0))
    }

    /// Render draws the current view frame with players, the stored label and the side bar.
    pub fn render(&mut self) -> Result<MatU8> {
        let f = self.frame();
        let (tsec, mut img) = {
            let (t, cached) = self.get(f)?;
            (t, cached.clone())
        };
        let label = self.gt.labels.get(&possession::key(self.steps[self.idx].t)).cloned();
        let labelled = label.is_some();
        let l = label.unwrap_or_default();
        let people = self.people(f);
        for r in self.ts.at(f) {
            let mut c = match r.role.as_str() {
                "heim" | "tw_heim" => COLOR_HOME,
                "gast" | "tw_gast" => COLOR_GUEST,
                _ => COLOR_OTHER,
            };
            for p in &people {
                if p.track != r.track {
                    continue;
                }
                let mut th = 1;
                if labelled && l.state == possession::HOLDER && l.track == r.track {
                    (c, th) = (COLOR_HOLDER, 3);
                }
                let (min, max) = (p.bbox.min, p.bbox.max);
                vision::rectangle(&mut img, (min.x as i32, min.y as i32), (max.x as i32, max.y as i32), c, th);
                let name =
                    if r.number > 0 { format!("#{}", r.number) } else { format!("W{}", r.track) };
                vision::text(&mut img, &name, min.x as i32, min.y as i32 - 3, c, 0.4, 1);
            }
        }
        if labelled && l.state == possession::FREE && self.offset == 0 {
            vision::circle_aa(&mut img, (l.u as i32, l.v as i32), 10, COLOR_FREE, 2);
        }
        let view = if self.zoom {
            let o = self.zoom_origin();
            let (cols, rows) = (img.cols(), img.rows());
            let reg = img.roi(o.x as usize, o.y as usize, cols / 2, rows / 2);
            hb_cv::resize(&reg, cols, rows, hb_cv::Interp::Cubic)
        } else {
            img
        };
        let bar = self.sidebar(f, tsec, &l, labelled);
        Ok(hb_cv::hconcat(&view, &bar))
    }

    fn sidebar(&self, f: i64, tsec: f64, l: &Label, labelled: bool) -> MatU8 {
        let h = self.run.video.height;
        let mut bar = MatU8::filled(h as usize, SIDEBAR_W, 3, [40.0, 40.0, 40.0, 0.0]);
        let mut y = 22;
        let line = |bar: &mut MatU8, y: &mut i32, s: &str, c: Color, scale: f64| {
            annotate::plain(bar, s, 10, *y, c, scale);
            *y += LINE_H;
        };
        let done = self.steps.iter().filter(|s| self.gt.labels.contains_key(&possession::key(s.t))).count();
        line(
            &mut bar,
            &mut y,
            &format!("Sekunde {:.0}  ({}/{} beschriftet)", self.steps[self.idx].t, done, self.steps.len()),
            COLOR_INFO,
            0.55,
        );
        let view = if self.offset != 0 { format!("  Ansicht {:+} Frames", self.offset) } else { String::new() };
        line(&mut bar, &mut y, &format!("Frame {f}  t = {tsec:.2} s{view}"), COLOR_TEXT, 0.45);
        let mut state = "noch offen".to_string();
        if labelled {
            state = l.state.clone();
            if l.state == possession::HOLDER {
                state += &format!(" (Weg {})", l.track);
            }
        }
        line(&mut bar, &mut y, &format!("Stand: {state}"), COLOR_HOLDER, 0.5);
        y += 6;
        line(&mut bar, &mut y, &self.message, COLOR_TEXT, 0.42);
        let mut y = h as i32 - LINE_H * (KEY_HELP.len() as i32 + 1);
        for kh in KEY_HELP {
            annotate::plain(&mut bar, &format!("{}: {}", kh[0], kh[1]), 10, y, bgr(180, 180, 180), 0.38);
            y += LINE_H;
        }
        bar
    }

    /// Loop shows the window until q/Esc or the window is closed.
    pub fn run_loop(&mut self) -> Result<()> {
        use vision::gui;
        let mut win = gui::Window::new(WINDOW, gui::WINDOW_NORMAL | gui::WINDOW_KEEP_RATIO | gui::WINDOW_GUI_NORMAL)?;
        win.resize_window(self.run.video.width + SIDEBAR_W as i64, self.run.video.height)?;
        loop {
            if self.play {
                self.play = false;
                let n = (2.0 * self.run.video.fps).round() as i64;
                for k in 0..n {
                    self.offset = k;
                    let img = self.render()?;
                    win.imshow(&img)?;
                    if win.wait_key_ex((1000.0 / self.run.video.fps) as i32, &mut |e, x, y| self.on_mouse(e, x, y))
                        != -1
                    {
                        break;
                    }
                }
                self.offset = 0;
            }
            let img = self.render()?;
            win.imshow(&img)?;
            let key = win.wait_key_ex(30, &mut |e, x, y| self.on_mouse(e, x, y));
            if key != -1 && !self.on_key(key) {
                break;
            }
            if !win.is_visible() {
                break;
            }
        }
        self.gt.save()
    }
}

/// Run is `hb possession-label`.
pub fn run(run_dir: &str, start: f64, end: f64) -> Result<()> {
    let run = hb_rundir::load(run_dir)?;
    let mut t = Tool::new(run, start, end)?;
    t.run_loop()?;
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for s in &t.steps {
        if let Some(l) = t.gt.labels.get(&possession::key(s.t)) {
            *counts.entry(match l.state.as_str() {
                possession::HOLDER => possession::HOLDER,
                possession::FREE => possession::FREE,
                possession::PAUSE => possession::PAUSE,
                possession::UNCLEAR => possession::UNCLEAR,
                _ => "",
            })
            .or_default() += 1;
        }
    }
    let c = |k: &str| counts.get(k).copied().unwrap_or(0);
    println!(
        "{} von {} Sekunden beschriftet (Halter {}, frei {}, Pause {}, unklar {}) -> {}",
        c(possession::HOLDER) + c(possession::FREE) + c(possession::PAUSE) + c(possession::UNCLEAR),
        t.steps.len(),
        c(possession::HOLDER),
        c(possession::FREE),
        c(possession::PAUSE),
        c(possession::UNCLEAR),
        t.gt.path.display()
    );
    Ok(())
}

#[cfg(test)]
mod tests;
