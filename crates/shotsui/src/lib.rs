//! `hb shots`: capture release point and ball-in-goal point for every goal (window). Port
//! of internal/shotsui.

use std::time::{Duration, Instant};

use anyhow::Result;
use hb_annotate as annotate;
use hb_cv::MatU8;
use hb_events::{Event, Match};
use hb_geometry::CourtGeometry;
use hb_la::Vec3;
use hb_rundir::Run;
use hb_shots::{GoalWindow, STATUS_DONE, STATUS_OPEN, STATUS_SKIPPED, Shot, Store};
use hb_shotviz as shotviz;
use hb_timesync::Window;
use hb_usererr::user_err;
use hb_vision::{self as vision, Color, FrameSource};

const SIDEBAR_W: usize = 420;
const LINE_H: i32 = 18;
const WINDOW: &str = "hb shots";

/// KeyHelp is the single source for the key bindings: side bar and docs/development/cli.md.
pub const KEY_HELP: [[&str; 2]; 11] = [
    ["Pfeil links/rechts, a/d", "1 Frame zurueck/vor"],
    ["A/D oder , / .", "10 Frames zurueck/vor"],
    ["j / l", "1 s zurueck/vor"],
    ["n / p", "naechstes/voriges Tor (Fensteranfang)"],
    ["t, Ziffern, Enter", "Anker: Spielzeit der Anzeigetafel"],
    ["Entf / Backspace", "Anker beim aktuellen Frame loeschen"],
    ["w, Klick", "Absprung: Fusspunkt des Werfers beim Absprung"],
    ["b, Klick", "Ball beim Ueberqueren der Torlinie"],
    ["x, 1-4", "Tor ueberspringen (Begruendung)"],
    ["r", "Tor wieder oeffnen"],
    ["q / Esc", "beenden"],
];

const KEYS_BACK10: [i32; 2] = ['A' as i32, ',' as i32];
const KEYS_FWD10: [i32; 2] = ['D' as i32, '.' as i32];
const COLOR_RELEASE: Color = [60, 220, 60, 0];
const COLOR_BALL: Color = [255, 80, 255, 0];
const COLOR_INFO: Color = [0, 230, 255, 0];
const COLOR_TEXT: Color = [235, 235, 235, 0];
const COLOR_DIM: Color = [160, 160, 160, 0];
const COLOR_GREY: Color = [190, 190, 190, 0];
const COLOR_WHITE: Color = [255, 255, 255, 0];

/// Frames is the random frame access the tool needs (vision::FrameSource; tests inject
/// decoded frames).
pub trait Frames {
    fn frame_count(&self) -> i64;
    /// (time in s, BGR image) of a frame, clamped to the video.
    fn get(&mut self, frame: i64) -> Result<(f64, &MatU8)>;
    /// The frame whose timestamp is closest to t.
    fn frame_at_time(&mut self, t: f64, guess_fps: f64) -> i64;
}

impl Frames for FrameSource {
    fn frame_count(&self) -> i64 {
        self.frame_count
    }
    fn get(&mut self, frame: i64) -> Result<(f64, &MatU8)> {
        FrameSource::get(self, frame)
    }
    fn frame_at_time(&mut self, t: f64, guess_fps: f64) -> i64 {
        FrameSource::frame_at_time(self, t, guess_fps)
    }
}

/// put writes one side bar line and advances y.
fn put(bar: &mut MatU8, y: &mut i32, s: &str, c: Color, scale: f64) {
    annotate::plain(bar, s, 10, *y, c, scale);
    *y += LINE_H;
}

/// Tool is the state of the shots window.
pub struct Tool {
    run: Run,
    m: Match,
    geo: CourtGeometry,
    pub store: Store,
    frames: Box<dyn Frames>,
    fps: f64,
    start_s: f64,
    end_s: f64,
    goal_lines: Vec<Vec<Vec3>>,
    /// "t" (typing game time), "w", "b", "x" or ""
    mode: String,
    typed: String,
    message: String,
    alert: String,
    alert_until: Instant,
    mouse: (i32, i32),
    idx: usize,
    frame: i64,
    goals: Vec<GoalWindow>,
}

impl Tool {
    /// New opens the video and loads match, calibration and shots.json of a run.
    pub fn new(run: Run) -> Result<Tool> {
        let m = hb_events::load_match(&run.dir)?;
        let geo = hb_geometry::load_calibration(&run.dir)?;
        let store = hb_shots::load(run.shots_json())?;
        let mut fs = vision::new_frame_source(&run.video.path, 120)?;
        // the frame times: seeking by frame number is not exact with a variable frame rate
        let _ = fs.load_frame_times(&run.poses_csv().to_string_lossy());
        Tool::with_data(run, m, geo, store, Box::new(fs))
    }

    /// with_data is the part of New after loading (tests inject the frames).
    pub fn with_data(run: Run, m: Match, geo: CourtGeometry, store: Store, frames: Box<dyn Frames>) -> Result<Tool> {
        let fps = run.video.fps;
        let end_s = match run.end_s {
            Some(e) => e,
            None => frames.frame_count() as f64 / fps,
        };
        let mut t = Tool {
            start_s: run.start(),
            run,
            m,
            geo,
            store,
            frames,
            fps,
            end_s,
            goal_lines: hb_court::lines_by_name("torrahmen"),
            mode: String::new(),
            typed: String::new(),
            message: String::new(),
            alert: String::new(),
            alert_until: Instant::now(),
            mouse: (-1, -1),
            idx: 0,
            frame: 0,
            goals: Vec::new(),
        };
        t.refresh_goals()?;
        let first =
            t.goals.iter().position(|g| t.store.status(g.event.seq) == STATUS_OPEN).unwrap_or(0);
        t.goto_goal(first as i64);
        Ok(t)
    }

    // -- state -------------------------------------------------------------------------

    fn refresh_goals(&mut self) -> Result<()> {
        let ts = self.store.time_sync(&self.m, self.end_s)?;
        self.goals = hb_shots::goals_in_range(&self.m, &ts, self.start_s, self.end_s);
        if self.goals.is_empty() {
            return Err(user_err!("Keine Tore im Zeitbereich des Runs."));
        }
        self.idx = self.idx.min(self.goals.len() - 1);
        Ok(())
    }

    fn event(&self) -> &Event {
        &self.goals[self.idx].event
    }

    fn window(&self) -> Window {
        self.goals[self.idx].window
    }

    fn shot(&self) -> Shot {
        self.store.shots.get(&self.event().seq.to_string()).cloned().unwrap_or_default()
    }

    /// warn shows an error or warning: side bar message plus a red box in the image.
    fn warn(&mut self, text: &str) {
        self.message = text.chars().take(160).collect();
        self.alert = text.to_string();
        self.alert_until = Instant::now() + Duration::from_secs(6);
    }

    fn goto_goal(&mut self, i: i64) {
        let n = self.goals.len() as i64;
        self.idx = i.rem_euclid(n) as usize;
        if let Some(r) = self.shot().release {
            self.frame = r.frame;
        } else {
            let t = self.start_s.max(self.window().earliest);
            self.frame = self.frames.frame_at_time(t, self.fps);
        }
        self.mode.clear();
    }

    fn step(&mut self, n: i64) {
        self.frame = 0.max((self.frames.frame_count() - 1).min(self.frame + n));
    }

    fn frame_time(&mut self) -> f64 {
        match self.frames.get(self.frame) {
            Ok((ts, _)) => ts,
            Err(e) => {
                self.warn(&format!("{e:#}"));
                0.0
            }
        }
    }

    fn reselect(&mut self, seq: i64) {
        if let Some(i) = self.goals.iter().position(|g| g.event.seq == seq) {
            self.idx = i;
        }
    }

    fn report(&mut self, r: Result<()>) {
        if let Err(e) = r {
            self.warn(&format!("{e:#}"));
        }
    }

    // -- input -------------------------------------------------------------------------

    /// OnKey handles a key; returns false to quit.
    pub fn on_key(&mut self, key: i32) -> bool {
        if (key == 'q' as i32 || key == 27) && self.mode.is_empty() {
            return false;
        }
        if key == 27 {
            self.mode.clear();
            self.typed.clear();
            self.message = "abgebrochen".into();
            return true;
        }
        match self.mode.as_str() {
            "t" => {
                if ('0' as i32..='9' as i32).contains(&key) {
                    self.typed.push(char::from_u32(key as u32).unwrap());
                } else if annotate::KEYS_DELETE.contains(&key) {
                    self.typed.pop();
                } else if annotate::KEYS_CONFIRM.contains(&key) && key != 'j' as i32 {
                    self.commit_anchor();
                }
                return true;
            }
            "x" => {
                if ('1' as i32..='4' as i32).contains(&key) {
                    let reason = hb_shots::skip_reasons()[&((key - '0' as i32) as i64)];
                    let seq = self.event().seq;
                    let r = self.store.skip(seq, reason);
                    self.report(r);
                    self.message = format!("uebersprungen: {reason}");
                    self.mode.clear();
                }
                return true;
            }
            _ => {}
        }
        match key {
            _ if annotate::KEYS_PREV.contains(&key) => self.step(-1),
            _ if annotate::KEYS_NEXT.contains(&key) => self.step(1),
            _ if KEYS_BACK10.contains(&key) => self.step(-10),
            _ if KEYS_FWD10.contains(&key) => self.step(10),
            _ if key == 'j' as i32 => self.step(-(self.fps.round() as i64)),
            _ if key == 'l' as i32 => self.step(self.fps.round() as i64),
            _ if key == 'n' as i32 => self.goto_goal(self.idx as i64 + 1),
            _ if key == 'p' as i32 => self.goto_goal(self.idx as i64 - 1),
            _ if key == 't' as i32 => {
                self.mode = "t".into();
                self.typed.clear();
            }
            _ if annotate::KEYS_DELETE.contains(&key) => {
                let ts = self.frame_time();
                let r = self.store.remove_anchor_near(ts, 2.0);
                self.message = "kein Anker in der Naehe".into();
                let r = match r {
                    Ok(removed) => {
                        if removed {
                            self.message = "Anker geloescht".into();
                        }
                        Ok(())
                    }
                    Err(e) => Err(e),
                };
                self.report(r);
                let r = self.refresh_goals();
                self.report(r);
            }
            _ if key == 'w' as i32 || key == 'b' as i32 => {
                self.mode = char::from_u32(key as u32).unwrap().to_string();
            }
            _ if key == 'x' as i32 => self.mode = "x".into(),
            _ if key == 'r' as i32 => {
                let seq = self.event().seq;
                let r = self.store.reopen(seq);
                self.report(r);
                self.message = "Tor wieder offen".into();
            }
            _ => {}
        }
        true
    }

    fn commit_anchor(&mut self) {
        self.commit_anchor_inner();
        self.mode.clear();
        self.typed.clear();
    }

    fn commit_anchor_inner(&mut self) {
        let game_s = match hb_events::parse_game_time(&self.typed) {
            Ok(g) => g,
            Err(e) => return self.warn(&format!("{e:#}")),
        };
        let ts = self.frame_time();
        let seq = self.event().seq;
        if let Err(e) = self.store.add_anchor(ts, self.frame, game_s, Some(&self.m), self.end_s) {
            return self.warn(&format!("{e:#}"));
        }
        self.message = format!("Anker {} bei {:.1} s", hb_events::format_game_time(game_s), ts);
        if let Err(e) = self.refresh_goals() {
            return self.warn(&format!("{e:#}"));
        }
        self.reselect(seq);
    }

    /// OnMouse handles a mouse event of the window.
    pub fn on_mouse(&mut self, event: i32, x: i32, y: i32) {
        self.mouse = (x, y);
        if event != annotate::EVENT_LBUTTON_DOWN
            || (self.mode != "w" && self.mode != "b")
            || x as i64 >= self.run.video.width
        {
            return;
        }
        self.click(x, y);
        self.mode.clear();
    }

    fn click(&mut self, x: i32, y: i32) {
        let ts = self.frame_time();
        let seq = self.event().seq;
        if self.mode == "w" {
            match self.store.set_release(seq, self.frame, ts, x as f64, y as f64, &self.geo) {
                Ok(r) => self.message = format!("Absprung bei ({:.1}, {:.1}) m", r.x, r.y),
                Err(e) => self.warn(&format!("{e:#}")),
            }
            return;
        }
        let b = match self.store.set_ball(seq, self.frame, ts, x as f64, y as f64, &self.geo, Some(&self.m), self.end_s)
        {
            Ok(b) => b,
            Err(e) => return self.warn(&format!("{e:#}")),
        };
        let note = if b.plausible { "" } else { "  UNPLAUSIBEL (mehr als 0,3 m neben dem Tor)" };
        self.message = format!("Ball: Tor {}, b={:.2} m, h={:.2} m{}", b.goal, b.b, b.h, note);
        if !self.store.warning.is_empty() {
            let w = self.store.warning.clone();
            self.warn(&w);
        } else if !b.plausible {
            let msg = self.message.clone();
            self.warn(&msg);
        }
        if let Err(e) = self.refresh_goals() {
            return self.warn(&format!("{e:#}"));
        }
        self.reselect(seq);
    }

    // -- drawing -------------------------------------------------------------------------

    /// Render draws the current frame with markings plus the side bar.
    pub fn render(&mut self) -> Result<MatU8> {
        let (ts, mut img) = {
            let (ts, cached) = self.frames.get(self.frame)?;
            (ts, cached.clone())
        };
        let shot = self.shot();
        if let Some(r) = self.geo.rotation(self.frame) {
            let (intr, c) = (self.geo.intr_at(self.frame), self.geo.c_at(self.frame));
            for poly in &self.goal_lines {
                let (uv, ok) = hb_camera::project_all(&intr, c, &r, poly);
                if ok.iter().all(|&o| o) {
                    let pts: Vec<(i32, i32)> = uv.iter().map(|&p| vision::pt(p)).collect();
                    vision::polylines_int(&mut img, &[pts], false, vision::bgr(200, 200, 200), 1);
                }
            }
            if let Some(rel) = &shot.release {
                let (uv, ok) = hb_camera::project(&intr, c, &r, [rel.x, rel.y, 0.0]);
                if ok {
                    vision::draw_marker(&mut img, vision::pt(uv), COLOR_RELEASE, vision::MARKER_TILTED_CROSS, 16, 2);
                }
            }
        }
        if let Some(m) = &shot.release
            && m.frame == self.frame
        {
            vision::circle_aa(&mut img, (m.u as i32, m.v as i32), 9, COLOR_RELEASE, 2);
        }
        if let Some(m) = &shot.ball
            && m.frame == self.frame
        {
            vision::circle_aa(&mut img, (m.u as i32, m.v as i32), 9, COLOR_BALL, 2);
        }
        if self.mode == "w" || self.mode == "b" {
            let src = img.clone();
            annotate::magnifier(&mut img, &src, self.mouse.0, self.mouse.1, COLOR_INFO, "", false);
        }
        if !self.alert.is_empty() && Instant::now() < self.alert_until {
            let lines = shotviz::wrap(&shotviz::ascii_name(&self.alert), 90);
            let h = 14 + 26 * lines.len() as i32;
            let cols = img.cols() as i32;
            vision::rectangle(&mut img, (40, 40), (cols - 40, 40 + h), vision::bgr(0, 0, 170), -1);
            for (i, ln) in lines.iter().enumerate() {
                vision::text(&mut img, ln, 52, 66 + 26 * i as i32, COLOR_WHITE, 0.6, 1);
            }
        }
        let bar = self.sidebar(ts);
        Ok(hb_cv::hconcat(&img, &bar))
    }

    fn sidebar(&self, ts: f64) -> MatU8 {
        let h = self.run.video.height as i32;
        let mut bar = MatU8::filled(h as usize, SIDEBAR_W, 3, [40.0, 40.0, 40.0, 0.0]);
        let (e, w) = (self.event(), self.window());
        let mut y = 22;
        put(
            &mut bar,
            &mut y,
            &format!("Tor {}/{}  [{}]", self.idx + 1, self.goals.len(), self.store.status(e.seq)),
            COLOR_INFO,
            0.55,
        );
        let kind = if e.kind == "7m_tor" { "7m-Tor" } else { "Tor" };
        put(&mut bar, &mut y, &format!("{} zum {}  Spielzeit {}", kind, e.score(), e.game_time()), COLOR_TEXT, 0.45);
        put(&mut bar, &mut y, &format!("#{} {}", e.number_str(), shotviz::ascii_name(&e.name)), COLOR_TEXT, 0.45);
        put(&mut bar, &mut y, &format!("{} ({})", shotviz::ascii_name(&e.team), e.side), COLOR_GREY, 0.4);
        let unsure = if w.uncertain { " (unsicher)" } else { "" };
        put(&mut bar, &mut y, &format!("Fenster: {:.1} - {:.1} s{}", w.earliest, w.latest, unsure), COLOR_TEXT, 0.45);
        y += 4;
        let mut status = self.geo.status(self.frame);
        if status.is_empty() {
            status = "keine Ausrichtung";
        }
        put(&mut bar, &mut y, &format!("Frame {}  t = {:.2} s  [{}]", self.frame, ts, status), COLOR_TEXT, 0.45);
        let shot = self.shot();
        match &shot.release {
            Some(rel) => put(
                &mut bar,
                &mut y,
                &format!("Absprung: Frame {}  ({:.1}, {:.1}) m", rel.frame, rel.x, rel.y),
                COLOR_RELEASE,
                0.45,
            ),
            None => put(&mut bar, &mut y, "Absprung: -", COLOR_DIM, 0.45),
        }
        match &shot.ball {
            Some(b) => {
                let flag = if b.plausible { "" } else { " !" };
                put(
                    &mut bar,
                    &mut y,
                    &format!("Ball: Frame {}  Tor {}  b={:.2} h={:.2}{}", b.frame, b.goal, b.b, b.h, flag),
                    COLOR_BALL,
                    0.45,
                );
            }
            None => put(&mut bar, &mut y, "Ball: -", COLOR_DIM, 0.45),
        }
        if let Some(r) = &shot.skip_reason {
            put(&mut bar, &mut y, &format!("uebersprungen: {r}"), vision::bgr(120, 120, 255), 0.45);
        }
        let evs: Vec<Event> = self.goals.iter().map(|g| g.event.clone()).collect();
        let c = self.store.counts(&evs);
        put(
            &mut bar,
            &mut y,
            &format!("offen {}  erfasst {}  uebersprungen {}", c[STATUS_OPEN], c[STATUS_DONE], c[STATUS_SKIPPED]),
            COLOR_TEXT,
            0.45,
        );
        let anchors: Vec<String> = self
            .store
            .anchors
            .iter()
            .map(|a| format!("{:.0}s={}", a.video_s, hb_events::format_game_time(a.game_s)))
            .collect();
        let mut a = anchors.join(", ");
        if a.is_empty() {
            a = "-".into();
        }
        put(&mut bar, &mut y, &format!("Anker: {a}"), COLOR_GREY, 0.4);
        y += 6;
        let prompt = match self.mode.as_str() {
            "t" => format!("Spielzeit eingeben: {}_  (Enter)", self.typed),
            "w" => "Klick: Fusspunkt des Werfers".into(),
            "b" => "Klick: Ball an der Torlinie".into(),
            "x" => {
                let sr = hb_shots::skip_reasons();
                let parts: Vec<String> = (1..=4).map(|k| format!("{}={}", k, sr[&k])).collect();
                format!("Grund: {}", parts.join("  "))
            }
            _ => String::new(),
        };
        for chunk in shotviz::wrap(&prompt, 52) {
            put(&mut bar, &mut y, &chunk, COLOR_INFO, 0.45);
        }
        for chunk in shotviz::wrap(&shotviz::ascii_name(&self.message), 52) {
            put(&mut bar, &mut y, &chunk, COLOR_WHITE, 0.4);
        }
        let mut y = h - LINE_H * (KEY_HELP.len() as i32 + 1);
        for kh in KEY_HELP {
            annotate::plain(&mut bar, &format!("{}: {}", kh[0], kh[1]), 10, y, vision::bgr(180, 180, 180), 0.38);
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
            let img = match self.render() {
                Ok(img) => img,
                Err(e) => {
                    let _ = self.store.save();
                    return Err(e);
                }
            };
            win.imshow(&img)?;
            let key = win.wait_key_ex(30, &mut |e, x, y| self.on_mouse(e, x, y));
            if key != -1 && !self.on_key(key) {
                break;
            }
            if !win.is_visible() {
                break;
            }
        }
        self.store.save()
    }

    fn counts_line(&self) -> String {
        let evs: Vec<Event> = self.goals.iter().map(|g| g.event.clone()).collect();
        let c = self.store.counts(&evs);
        format!(
            "Tore im Bereich: {}  erfasst {}, übersprungen {}, offen {}  ({})",
            self.goals.len(),
            c[STATUS_DONE],
            c[STATUS_SKIPPED],
            c[STATUS_OPEN],
            self.store.path.display()
        )
    }
}

/// Run is `hb shots`; with recompute it only recomputes the positions from the stored clicks.
pub fn run(run_dir: &str, recompute: bool) -> Result<()> {
    let run = hb_rundir::load(run_dir)?;
    if recompute {
        let geo = hb_geometry::load_calibration(&run.dir)?;
        let mut store = hb_shots::load(run.shots_json())?;
        let n = store.recompute(&geo)?;
        println!("{} Würfe neu berechnet: {}", n, store.path.display());
        return Ok(());
    }
    let mut t = Tool::new(run)?;
    t.run_loop()?;
    println!("{}", t.counts_line());
    Ok(())
}

#[cfg(test)]
mod tests;
