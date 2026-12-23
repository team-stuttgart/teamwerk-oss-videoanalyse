//! Layout and interaction: header, video with scene overlay, transport, timeline, scene list.

use crate::model::{self, Filter, KINDS, Run, Scene};
use crate::overlay::{self, Layers};
use crate::store::{Field, Store};
use crate::theme::{self, ACCENT, INK, LINE, MUTED, PAPER, REVIEW, WHITE};
use crate::timeline;
use crate::tracks::{Label, Role, Row, Tracks, Who};
use crate::video::{Decoder, Frame};
use egui::{Align2, ColorImage, Key, Rect, Sense, TextureHandle, TextureOptions, pos2, vec2};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

mod capture;
mod list;
mod playlists;
mod report;
mod saving;
mod tagging;

use saving::Leave;

/// Width of the clock label below the video (fits „88:88.8 / 88:88.8“).
const TIME_LABEL_W: f32 = 150.0;
/// Decoded width of the video (enough for the view, cheap to upload).
const DECODE_W: u32 = 960;

#[derive(Default)]
pub struct Options {
    pub at: Option<f64>,
    pub screenshot: Option<PathBuf>,
    /// Keys to press after loading (scripted checks), e.g. "NX".
    pub keys: String,
    /// Open the matrix tab (scripted checks).
    pub matrix: bool,
    /// Preselected matrix cell "side:row:col" by keys, e.g. "heim:positionsangriff:tor".
    pub cell: Option<String>,
    /// Open the shot chart tab.
    pub shots: bool,
    /// open the detail of this zone in the shot chart
    pub zone: Option<String>,
    /// start „Würfe erfassen“ (Heim)
    pub capture: bool,
    /// Open the PLAYLISTS tab.
    pub playlists: bool,
    /// Open with the statistics tab.
    pub stats: bool,
    /// Open the report on this tab (0 short report … 3 matrix).
    pub report: Option<usize>,
    /// Preselected player "side:number", e.g. "heim:8".
    pub player: Option<String>,
    /// Scene chosen in the list by its key, e.g. "tor:1" (scripted checks of M).
    pub select: Option<String>,
}

/// What a key or button does.
#[derive(Clone, Copy, Debug)]
enum Action {
    Play,
    PrevScene,
    NextScene,
    Back,
    Forward,
    Confirm,
    Reject,
    NextReview,
    SkipPauses,
    /// Toggle overlay layer 0 numbers, 1 spotlight, 2 trail, 3 field.
    Layer(usize),
    /// Corner 1–9 of the goal at the playhead, 0 removes it.
    Corner(u8),
    /// Outcome (index in model::OUTCOMES) of the ball loss at the playhead; again clears it.
    Outcome(usize),
    /// Tag a scene (S): the marked range or the stretch of its kind around the playhead.
    Tag,
    /// Start (I) and end (O) of the marked range.
    MarkIn,
    MarkOut,
    /// Edit the scene at the playhead (E).
    Edit,
    /// Move the selected scene so its moment lies at the playhead (M).
    Move,
    /// Delete the own scene at the playhead (Entf).
    Delete,
    /// Enter in the tag window (scripted checks: "=").
    Enter,
    /// Add the chosen scene (else the one at the playhead) to the active playlist (L).
    ToPlaylist,
    /// Switch between video and report (Tab).
    Report,
}

impl Action {
    fn from_char(c: char) -> Option<Action> {
        Some(match c.to_ascii_uppercase() {
            ' ' => Action::Play,
            'J' => Action::PrevScene,
            'K' => Action::NextScene,
            '<' => Action::Back,
            '>' => Action::Forward,
            'B' => Action::Confirm,
            'X' => Action::Reject,
            'N' => Action::NextReview,
            'S' => Action::Tag,
            'I' => Action::MarkIn,
            'O' => Action::MarkOut,
            'E' => Action::Edit,
            'M' => Action::Move,
            '=' => Action::Enter,
            'L' => Action::ToPlaylist,
            '%' => Action::Report,
            'P' => Action::SkipPauses,
            '!' => Action::Layer(0),
            '@' => Action::Layer(1),
            '#' => Action::Layer(2),
            '$' => Action::Layer(3),
            d @ '0'..='9' => Action::Corner(d as u8 - b'0'),
            c => Action::Outcome(model::OUTCOMES.iter().position(|(_, _, k)| *k == c)?),
        })
    }
}

pub struct SpielwerkApp {
    run: Run,
    scenes: Vec<Scene>,
    filter: Filter,
    dec: Decoder,
    tex: Option<TextureHandle>,
    /// Frame received but not yet due.
    next: Option<Frame>,
    /// Time of the frame on screen.
    shown_t: Option<f64>,
    /// The first frame after a seek is shown at once (also while paused).
    show_next_now: bool,
    playhead: f64,
    playing: bool,
    last: Instant,
    shot: Option<Shot>,
    /// Scripted key presses, run one per frame once the first frame is on screen.
    pending: Vec<Action>,
    /// Short message over the video (text, since, is error).
    toast: Option<(String, Instant, bool)>,
    /// Jump over pauses while playing.
    skip_pauses: bool,
    /// Side panel tab: 0 scenes, 1 playlists, 2 shot chart.
    tab: usize,
    /// The report fills the area of the video.
    report: bool,
    /// Report tab: 0 short report, 1 shots, 2 players, 3 matrix.
    report_tab: usize,
    matrix_side: String,
    /// Zones and game minutes the shot chart shows.
    shot_filter: model::ShotFilter,
    /// Zone whose detail the shot chart shows.
    shot_zone: Option<String>,
    /// Length of a half in minutes (match.json), for the shot chart's time filter.
    half_min: f64,
    /// The match report (events.csv) for the statistics tab.
    events: Vec<hb_matchstats::Event>,
    /// Tracks for the overlay, loaded in the background.
    tracks: Option<Arc<Tracks>>,
    tracks_rx: Option<std::sync::mpsc::Receiver<Result<Option<Tracks>, String>>>,
    layers: Layers,
    /// Track of the followed person in the last frame.
    spot_track: Option<u32>,
    /// Person without number followed by click (a player with number is `filter.player`).
    spot_unnumbered: Option<u32>,
    /// Clickable persons of the last drawn frame.
    hits: Vec<overlay::Hit>,
    /// Count of UI passes (for the number menu).
    pass: u64,
    /// Players for the selection (side, number).
    players: Vec<(String, u32)>,
    /// Back numbers set by hand (number_edits.json).
    labels: Vec<Label>,
    /// Hand numbers changed and not yet written.
    labels_dirty: bool,
    /// Playlists changed and not yet written.
    playlists_dirty: bool,
    /// Asking whether to save before leaving or before a step that reads the files.
    leave: Option<Leave>,
    /// Closing is confirmed (saved or dropped).
    may_close: bool,
    /// Squad numbers per side from match.json.
    rosters: std::collections::HashMap<String, Vec<u32>>,
    /// Ball sightings for the field view (ball_sam3.csv).
    ball: Vec<crate::minimap::Ball>,
    /// Open number menu (right click on a player).
    number_menu: Option<NumberMenu>,
    /// Opened from the games list: the header shows "Spiele"; `back` asks to return there.
    pub from_library: bool,
    pub back: bool,
    /// Line about a running analysis (from the games list), shown in the header.
    pub status_line: Option<String>,
    /// „Würfe erfassen“: going through the incomplete shots.
    capture_mode: Option<capture::CaptureMode>,
    /// Playback speed (½ while capturing slowly).
    rate: f64,
    /// The scene list with its edits on disk (None without scenes.json).
    store: Option<Store>,
    /// Scene chosen in the list (key): M moves it, E and Entf prefer it.
    selected: Option<String>,
    /// Marked range (I, O).
    mark_in: Option<f64>,
    mark_out: Option<f64>,
    /// Open tag or edit window.
    tagger: Option<Tagger>,
    /// The SZENEN tab lists attacks (else all scenes), with team and result.
    list_attacks: bool,
    poss: model::PossFilter,
    /// Attacks folded against the default (open at the playhead, else closed).
    toggled: std::collections::HashSet<String>,
    /// Row the list last scrolled to (it follows the playhead once per row change).
    scrolled_key: Option<String>,
    /// The timeline of the last frame (the tag window stands over it).
    timeline: Option<timeline::Shown>,
    /// Playlists of the run, the one shown, the entry playing, a name being edited, an export.
    playlists: Vec<crate::playlists::Playlist>,
    pl_active: usize,
    pl_play: Option<usize>,
    pl_rename: Option<String>,
    pl_export: Option<playlists::Export>,
    /// Kind, team and number of the last tagged scene (the next menu starts with them).
    last_tag: hb_scenes::Hand,
}

/// The window to tag a new scene or edit one.
struct Tagger {
    /// None: a new scene over `span`; Some: editing the scene with this key.
    key: Option<String>,
    /// start, moment, end of a new scene
    span: (f64, f64, f64),
    hand: hb_scenes::Hand,
    /// ball losses: fehlwurf, technischer_fehler, stuermerfoul or ""
    outcome: String,
    /// pass in which it opened: the key that opened it is no Enter
    pass: u64,
}

/// What the tag window asks for, applied after drawing it.
enum TagOp {
    Kind(String),
    Side(String),
    Number(i64),
    Comment(String),
    /// the kind of a ball loss (model::OUTCOMES key or "")
    Outcome(String),
    /// a time set to an absolute value
    Time(Field, f64),
    Reset(Field),
    ResetAll,
    Delete,
    Create,
    /// move this report goal to the moment instead of tagging an own goal
    MoveReport(String),
    Close,
}

/// Kinds for tagging with their labels (singular), "Szene" last.
const TAG_KINDS: [(&str, &str); 11] = [
    ("tor", "Tor"),
    ("angriff", "Angriff"),
    ("ballverlust", "Ballverlust"),
    ("7m", "7m"),
    ("strafe", "Strafe"),
    ("ueberzahl", "Überzahl"),
    ("auszeit", "Auszeit"),
    ("kreuzen", "Kreuzen"),
    ("eins_gegen_eins", "1:1"),
    ("rueckzug", "Rückzug"),
    ("szene", "Szene"),
];

/// A report goal this close to a new own goal is offered to be moved instead (seconds).
const NEAR_REPORT_GOAL_S: f64 = 30.0;

/// The number menu: where it opened and on whom.
#[derive(Clone)]
struct NumberMenu {
    pos: egui::Pos2,
    /// Pass in which it opened: the opening click does not close it.
    pass: u64,
    row: Row,
    t: f64,
}

/// Squad numbers per side ("roster" in match.json); empty without.
fn load_rosters(dir: &std::path::Path) -> std::collections::HashMap<String, Vec<u32>> {
    let Ok(text) = std::fs::read_to_string(dir.join("match.json")) else {
        return Default::default();
    };
    let v: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
    let mut out = std::collections::HashMap::new();
    if let Some(m) = v["roster"].as_object() {
        for (side, ns) in m {
            let mut ns: Vec<u32> = ns
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|n| n.as_u64())
                .map(|n| n as u32)
                .collect();
            ns.sort();
            out.insert(side.clone(), ns);
        }
    }
    out
}

struct Shot {
    path: PathBuf,
    frames_after_target: u32,
    requested: bool,
    done: Arc<AtomicBool>,
}

impl SpielwerkApp {
    pub fn new(egui_ctx: &egui::Context, run: Run, opt: Options) -> Self {
        let dec = Decoder::start(
            run.video.path.clone(),
            run.fps(),
            run.video.width,
            run.video.height,
            DECODE_W,
        );
        let scenes = run.scenes.clone().unwrap_or_default();
        let half_min = model::half_minutes(&run.dir, &scenes);
        let run_dir_events = run.dir.join("events.csv");
        let mut app = SpielwerkApp {
            run,
            scenes,
            filter: Filter::default(),
            dec,
            tex: None,
            next: None,
            shown_t: None,
            show_next_now: true,
            playhead: 0.0,
            playing: false,
            last: Instant::now(),
            shot: opt.screenshot.map(|path| Shot {
                path,
                frames_after_target: 0,
                requested: false,
                done: Arc::new(AtomicBool::new(false)),
            }),
            pending: opt.keys.chars().rev().filter_map(Action::from_char).collect(),
            toast: None,
            skip_pauses: false,
            tab: if opt.shots {
                2
            } else if opt.playlists {
                1
            } else {
                0
            },
            report: opt.stats || opt.matrix || opt.report.is_some(),
            report_tab: opt.report.unwrap_or(if opt.matrix { 3 } else { 0 }),
            matrix_side: "heim".into(),
            shot_filter: model::ShotFilter::default(),
            shot_zone: None,
            half_min,
            events: std::fs::read_to_string(run_dir_events)
                .map(|t| hb_matchstats::parse_events_csv(&t))
                .unwrap_or_default(),
            tracks: None,
            tracks_rx: None,
            layers: Layers::default(),
            spot_track: None,
            spot_unnumbered: None,
            hits: vec![],
            pass: 0,
            players: vec![],
            labels: vec![],
            labels_dirty: false,
            playlists_dirty: false,
            leave: None,
            may_close: false,
            rosters: Default::default(),
            ball: vec![],
            number_menu: None,
            from_library: false,
            back: false,
            status_line: None,
            capture_mode: None,
            rate: 1.0,
            store: None,
            selected: None,
            mark_in: None,
            mark_out: None,
            tagger: None,
            list_attacks: true,
            poss: model::PossFilter::default(),
            toggled: Default::default(),
            scrolled_key: None,
            timeline: None,
            playlists: vec![],
            pl_active: 0,
            pl_play: None,
            pl_rename: None,
            pl_export: None,
            last_tag: hb_scenes::Hand {
                kind: "tor".into(),
                side: "heim".into(),
                ..Default::default()
            },
        };
        app.load_store();
        app.load_playlists();
        let (home, guest) = model::load_kits(&app.run.dir);
        theme::set_kits(home, guest);
        app.ball = crate::minimap::load_ball(&app.run.dir);
        app.rosters = load_rosters(&app.run.dir);
        app.load_tracks(egui_ctx);
        app.players = app.scene_players();
        if let Some(pl) = &opt.player {
            match pl.split_once(':').map(|(s, n)| (s, n.parse::<u32>())) {
                Some((side @ ("heim" | "gast"), Ok(n))) => app.filter.player = Some((side.to_string(), n)),
                _ => eprintln!("Fehler: --player erwartet heim:<nummer> oder gast:<nummer>"),
            }
        }
        if let Some(c) = &opt.cell {
            let p: Vec<&str> = c.split(':').collect();
            let row = p
                .get(1)
                .and_then(|k| model::MATRIX_ROWS.iter().position(|(r, _)| r == k));
            let col = p
                .get(2)
                .and_then(|k| model::MATRIX_COLS.iter().position(|(c, _)| c == k));
            match (p.first(), row, col) {
                (Some(side), Some(r), Some(c)) => app.filter.cell = Some((side.to_string(), r, c)),
                _ => eprintln!("Fehler: --cell erwartet seite:zeile:spalte, z. B. heim:positionsangriff:tor"),
            }
        }
        app.selected = opt.select.clone();
        app.skip_pauses = app
            .run
            .phases
            .as_ref()
            .is_some_and(|p| p.pauses.iter().any(|q| q.end_s > q.start_s));
        app.seek(opt.at.unwrap_or(0.0));
        app.shot_zone = opt.zone.clone();
        if opt.capture {
            app.start_capture_mode();
        }
        app
    }

    fn seek(&mut self, t: f64) {
        let t = t.clamp(0.0, (self.run.duration() - 0.1).max(0.0));
        self.dec.seek(t);
        self.playhead = t;
        self.next = None;
        self.show_next_now = true;
    }

    /// Pulls due frames from the decoder and advances the playhead.
    fn pump(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        let dt = now.duration_since(self.last).as_secs_f64();
        self.last = now;
        let frame_s = 1.0 / self.run.fps();
        if self.playing {
            // Do not run ahead of the decoder.
            let limit = self.shown_t.map_or(self.playhead, |t| t + 2.0 * frame_s);
            self.playhead = (self.playhead + dt * self.rate).min(limit.max(self.playhead));
            if self.playhead >= self.run.duration() - frame_s {
                self.playing = false;
            }
            let pause_end = self
                .run
                .phases
                .as_ref()
                .and_then(|p| p.pause_at(self.playhead))
                .map(|p| p.end_s);
            if self.skip_pauses
                && let Some(end) = pause_end
            {
                self.seek(end);
            }
        }
        let mut latest: Option<Frame> = None;
        loop {
            if self.next.is_none() {
                match self.dec.frames.try_recv() {
                    Ok(f) if f.generation == self.dec.generation() => self.next = Some(f),
                    Ok(_) => continue, // old seek
                    Err(_) => break,
                }
            }
            let due = self
                .next
                .as_ref()
                .is_some_and(|f| self.show_next_now || f.t <= self.playhead + frame_s / 2.0);
            if !due {
                break;
            }
            self.show_next_now = false;
            latest = self.next.take();
        }
        if let Some(f) = latest {
            let img = ColorImage::from_rgba_unmultiplied([f.width, f.height], &f.rgba);
            match &mut self.tex {
                Some(t) => t.set(img, TextureOptions::LINEAR),
                None => self.tex = Some(ctx.load_texture("video", img, TextureOptions::LINEAR)),
            }
            if !self.playing {
                self.playhead = f.t;
            }
            self.shown_t = Some(f.t);
            if let Some(s) = &mut self.shot {
                s.frames_after_target += 1;
            }
        }
        if self.playing || self.show_next_now || self.shot.is_some() {
            ctx.request_repaint();
        }
    }

    fn keys(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input() || self.capture_keys(ctx) {
            return;
        }
        let map = [
            (Key::Space, Action::Play),
            (Key::J, Action::PrevScene),
            (Key::K, Action::NextScene),
            (Key::ArrowLeft, Action::Back),
            (Key::ArrowRight, Action::Forward),
            (Key::B, Action::Confirm),
            (Key::X, Action::Reject),
            (Key::N, Action::NextReview),
            (Key::P, Action::SkipPauses),
            (Key::W, Action::Outcome(0)),
            (Key::T, Action::Outcome(1)),
            (Key::F, Action::Outcome(2)),
            (Key::S, Action::Tag),
            (Key::I, Action::MarkIn),
            (Key::O, Action::MarkOut),
            (Key::E, Action::Edit),
            (Key::M, Action::Move),
            (Key::Delete, Action::Delete),
            (Key::L, Action::ToPlaylist),
            (Key::Tab, Action::Report),
            (Key::Backspace, Action::Delete),
        ];
        let digits = [
            Key::Num0,
            Key::Num1,
            Key::Num2,
            Key::Num3,
            Key::Num4,
            Key::Num5,
            Key::Num6,
            Key::Num7,
            Key::Num8,
            Key::Num9,
        ];
        let pressed: Vec<Action> = ctx.input(|i| {
            let mut v: Vec<Action> = map.iter().filter(|(k, _)| i.key_pressed(*k)).map(|(_, a)| *a).collect();
            for (d, k) in digits.iter().enumerate() {
                if i.key_pressed(*k) {
                    v.push(match (i.modifiers.shift, d) {
                        (true, 1..=4) => Action::Layer(d - 1),
                        (true, _) => continue,
                        (false, _) => Action::Corner(d as u8),
                    });
                }
            }
            v
        });
        let (enter, escape) = ctx.input(|i| (i.key_pressed(Key::Enter), i.key_pressed(Key::Escape)));
        for a in pressed {
            // with the tag window open only playing and seeking work (to find the times)
            if self.tagger.is_some()
                && !matches!(
                    a,
                    Action::Play | Action::PrevScene | Action::NextScene | Action::Back | Action::Forward
                )
            {
                continue;
            }
            self.act(a);
        }
        if enter && self.tagger.as_ref().is_some_and(|t| t.pass < self.pass) {
            self.act(Action::Enter);
        }
        if escape && self.number_menu.is_none() {
            if self.tagger.is_some() {
                self.tagger = None;
            } else if self.mark_in.is_some() || self.mark_out.is_some() {
                (self.mark_in, self.mark_out) = (None, None);
                self.notify("Bereich aufgehoben", false);
            }
        }
        // Scripted keys: one per frame after the first frame of the last seek.
        if self.shown_t.is_some()
            && !self.show_next_now
            && let Some(a) = self.pending.pop()
        {
            self.act(a);
            ctx.request_repaint();
        }
    }

    fn act(&mut self, a: Action) {
        match a {
            Action::Play => self.toggle_play(),
            Action::PrevScene => {
                if let Some(t) = self.step(false) {
                    self.seek(t);
                }
            }
            Action::NextScene => {
                if let Some(t) = self.step(true) {
                    self.seek(t);
                }
            }
            Action::Back => self.seek(self.playhead - 5.0),
            Action::Forward => self.seek(self.playhead + 5.0),
            Action::Confirm => self.review(model::CONFIRMED),
            Action::Reject => self.review(model::REJECTED),
            Action::Layer(i) => {
                let l = &mut self.layers;
                let (flag, name) = match i {
                    0 => (&mut l.numbers, "Nummern"),
                    1 => (&mut l.spotlight, "Spotlight"),
                    2 => (&mut l.trail, "Laufweg"),
                    _ => (&mut l.field, "Feld"),
                };
                *flag = !*flag;
                let msg = format!("{name}: {}", if *flag { "an" } else { "aus" });
                self.notify(&msg, false);
            }
            Action::Corner(c) => self.set_corner(c),
            Action::Outcome(i) => self.set_outcome(i),
            Action::SkipPauses => {
                self.skip_pauses = !self.skip_pauses;
                let msg = if self.skip_pauses {
                    "Pausen überspringen: an"
                } else {
                    "Pausen überspringen: aus"
                };
                self.notify(msg, false);
            }
            Action::NextReview => match model::next_review(&self.scenes, self.playhead) {
                Some(s) => self.seek(s.start_s),
                None => self.notify("Keine Szene mehr zu prüfen", false),
            },
            Action::Tag => self.open_tag(),
            Action::MarkIn => {
                self.mark_in = Some(self.playhead);
                self.notify(
                    &format!("Bereich ab {} · O setzt das Ende", model::fmt_time(self.playhead)),
                    false,
                );
            }
            Action::MarkOut => {
                self.mark_out = Some(self.playhead);
                self.notify(
                    &format!("Bereich bis {} · S taggt ihn", model::fmt_time(self.playhead)),
                    false,
                );
            }
            Action::Edit => self.open_edit(),
            Action::Move => self.move_scene(),
            Action::Delete => self.delete_scene(),
            Action::Enter => self.apply_tag_ops(vec![TagOp::Create]),
            Action::ToPlaylist => self.add_to_playlist(None),
            Action::Report => {
                self.report = !self.report;
                if self.report {
                    self.playing = false;
                    self.pl_play = None;
                }
            }
        }
    }

    /// Confirms or rejects the scene at the playhead (second press: undo) and saves at once.
    fn review(&mut self, status: &str) {
        let Some(s) = model::current(&self.scenes, &self.filter, self.playhead) else {
            self.notify("Keine Szene am Abspielkopf", false);
            return;
        };
        let (key, new) = (s.key.clone(), if s.review == status { "" } else { status });
        let Some(s) = self.edit_store(&key, |st| st.change(&key, |e| e.status = new.into()).map_err(|e| e.0)) else {
            return;
        };
        let msg = match new {
            model::CONFIRMED => format!("Bestätigt: {}", s.title),
            model::REJECTED => format!("Verworfen: {}", s.title),
            _ => format!("Wieder offen: {}", s.title),
        };
        self.notify(&msg, false);
    }

    /// Index of the scene of `pred` at the playhead whose anchor is nearest.
    fn scene_at(&self, pred: impl Fn(&Scene) -> bool) -> Option<usize> {
        let t = self.playhead;
        self.scenes
            .iter()
            .enumerate()
            .filter(|(_, s)| pred(s) && s.start_s <= t && t <= s.end_s)
            .min_by(|(_, a), (_, b)| (a.anchor_s - t).abs().total_cmp(&(b.anchor_s - t).abs()))
            .map(|(i, _)| i)
    }

    /// The scene E and Entf work on: the one chosen in the list if the playhead is in it,
    /// else the shown one at the playhead with the nearest moment.
    fn target_scene(&self) -> Option<String> {
        let t = self.playhead;
        if let Some(k) = &self.selected
            && self
                .scenes
                .iter()
                .any(|s| &s.key == k && s.start_s <= t && t <= s.end_s)
        {
            return Some(k.clone());
        }
        self.scene_at(|s| self.filter.shows(s))
            .map(|i| self.scenes[i].key.clone())
    }

    /// Loads the tracks (with the hand numbers) in the background.
    fn load_tracks(&mut self, ctx: &egui::Context) {
        let (tx, rx) = std::sync::mpsc::channel();
        let (dir, ctx) = (self.run.dir.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(Tracks::load(&dir));
            ctx.request_repaint();
        });
        self.tracks_rx = Some(rx);
    }

    /// Loads the edits of the run (after loading or rebuilding the scenes).
    fn load_store(&mut self) {
        self.store = None;
        if self.run.scenes.is_none() {
            return;
        }
        match Store::load(&self.run.dir, self.run.duration()) {
            Ok(st) => {
                self.scenes = st.scenes();
                self.store = Some(st);
            }
            Err(e) => self.notify(&format!("Änderungen nicht geladen: {e}"), true),
        }
    }

    /// Runs a change on the store and takes over the new list; returns the scene `key`
    /// afterwards (None on an error, which is shown).
    fn edit_store<R>(&mut self, key: &str, f: impl FnOnce(&mut Store) -> Result<R, String>) -> Option<Scene> {
        let Some(st) = self.store.as_mut() else {
            self.notify("Keine Szenenliste in diesem Run (hb scenes)", true);
            return None;
        };
        let res = f(st);
        self.scenes = st.scenes();
        match res {
            Ok(_) => self.scenes.iter().find(|s| s.key == key).cloned(),
            Err(e) => {
                self.notify(&format!("Nicht gespeichert: {e}"), true);
                None
            }
        }
    }

    /// Sets the outcome of the ball loss at the playhead (pressing the same key again
    /// clears it); a shooter and release point stay only for a miss.
    fn set_outcome(&mut self, i: usize) {
        let Some(k) = self.scene_at(|s| s.kind == "ballverlust") else {
            self.notify("Kein Ballverlust am Abspielkopf", false);
            return;
        };
        let s = &self.scenes[k];
        let (outcome, label, _) = model::OUTCOMES[i];
        let new = if s.detail == outcome { "" } else { outcome };
        let had_xy = s.shot.as_ref().is_some_and(|sh| sh.xy.is_some());
        let key = s.key.clone();
        let Some(s) = self.edit_store(&key, |st| {
            st.change(&key, |e| {
                e.outcome = new.into();
                if new != "fehlwurf" {
                    (e.shooter, e.xy, e.corner) = (0, None, 0);
                }
            })
            .map_err(|e| e.0)
        }) else {
            return;
        };
        let msg = if new.is_empty() {
            format!("{}: Ausgang entfernt", s.title)
        } else if new == "fehlwurf" && !had_xy {
            format!("{label} · Rechtsklick auf den Werfer setzt die Wurfposition")
        } else {
            s.title.clone()
        };
        self.notify(&msg, false);
    }

    /// Marks the player of the number menu as the shooter of a miss in the ball loss at the
    /// playhead (his position at that moment is the release point).
    fn set_shooter(&mut self, m: &NumberMenu) {
        let side = m.row.role.side().unwrap_or_default().to_string();
        let Some(k) = self.scene_at(|s| s.kind == "ballverlust" && s.side == side) else {
            return;
        };
        let key = self.scenes[k].key.clone();
        let (n, xy) = (m.row.number as i64, [m.row.x, m.row.y]);
        if let Some(s) = self.edit_store(&key, |st| {
            st.change(&key, |e| {
                (e.outcome, e.shooter, e.xy) = ("fehlwurf".into(), n, Some(xy));
            })
            .map_err(|e| e.0)
        }) {
            self.notify(&format!("{} · Ecke mit 1–9", s.title), false);
        }
    }

    /// Marks the player of the number menu as the shooter of the goal at the playhead: his
    /// position now is the shot position.
    fn set_goal_shooter(&mut self, m: &NumberMenu) {
        let side = m.row.role.side().unwrap_or_default().to_string();
        let Some(k) = self.scene_at(|s| s.kind == "tor" && s.side == side) else {
            return;
        };
        let key = self.scenes[k].key.clone();
        let (n, xy) = (m.row.number as i64, [m.row.x, m.row.y]);
        if let Some(s) = self.edit_store(&key, |st| {
            st.change(&key, |e| (e.goal_shooter, e.goal_xy) = (Some(n), Some(xy)))
                .map_err(|e| e.0)
        }) {
            let zone = s.shot.as_ref().map(|sh| sh.zone.as_str()).unwrap_or_default();
            let zone = model::ZONES.iter().find(|(z, _)| *z == zone).map_or(zone, |(_, l)| *l);
            self.notify(&format!("{} · Wurfposition {zone} · Ecke mit 1–9", s.title), false);
        }
    }

    fn set_corner(&mut self, c: u8) {
        let Some(k) = self.scene_at(|s| s.kind == "tor" || s.is_miss()) else {
            self.notify("Keine Torszene und kein Fehlwurf am Abspielkopf", false);
            return;
        };
        if self.scenes[k].shot.is_none() {
            self.notify("Torszene ohne Wurf (hb scenes neu ausführen)", true);
            return;
        }
        let key = self.scenes[k].key.clone();
        if let Some(s) = self.edit_store(&key, |st| st.change(&key, |e| e.corner = c as i64).map_err(|e| e.0)) {
            self.notify(&format!("{}: Ecke {}", s.title, model::corner_label(c)), false);
        }
    }

    fn notify(&mut self, msg: &str, error: bool) {
        if error {
            eprintln!("Fehler: {msg}");
        }
        self.toast = Some((msg.to_string(), Instant::now(), error));
    }

    fn toggle_play(&mut self) {
        self.playing = !self.playing;
        self.last = Instant::now();
    }

    fn screenshot(&mut self, ctx: &egui::Context) {
        let Some(s) = &mut self.shot else { return };
        if s.done.load(Ordering::SeqCst) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        // A few frames after the target frame so the layout has settled.
        if !s.requested && s.frames_after_target >= 1 && !self.show_next_now && self.pending.is_empty() {
            s.frames_after_target += 1;
            if s.frames_after_target < 4 {
                return;
            }
            s.requested = true;
            let (path, done, c) = (s.path.clone(), s.done.clone(), ctx.clone());
            ctx.request_screenshot(move |img| {
                let raw: Vec<u8> = img.pixels.iter().flat_map(|p| p.to_array()).collect();
                match image::RgbaImage::from_raw(img.size[0] as u32, img.size[1] as u32, raw).map(|i| i.save(&path)) {
                    Some(Ok(())) => println!("Bildschirmfoto -> {}", path.display()),
                    Some(Err(e)) => eprintln!("Fehler: Bildschirmfoto {}: {e}", path.display()),
                    None => eprintln!("Fehler: Bildschirmfoto mit falscher Größe"),
                }
                done.store(true, Ordering::SeqCst);
                c.request_repaint();
            });
        }
    }

    /// Players named in the scenes (side, number).
    fn scene_players(&self) -> Vec<(String, u32)> {
        let mut v: Vec<(String, u32)> = self
            .scenes
            .iter()
            .filter(|s| s.kind != "ueberzahl")
            .flat_map(|s| {
                s.players
                    .iter()
                    .filter(|p| p.number > 0)
                    .map(|p| (s.side.clone(), p.number))
            })
            .collect();
        v.sort();
        v.dedup();
        v
    }

    fn poll_tracks(&mut self) {
        let Some(rx) = &self.tracks_rx else { return };
        match rx.try_recv() {
            Ok(Ok(Some(mut t))) => {
                match crate::tracks::load_labels(&self.run.dir) {
                    Ok(ls) => {
                        for l in &ls {
                            t.apply_label(l);
                        }
                        self.labels = ls;
                    }
                    Err(e) => self.notify(&format!("Handkorrekturen nicht geladen: {e}"), true),
                }
                let mut ps = self.scene_players();
                ps.extend(t.numbers(30)); // numbers seen in at least 1 s of frames
                ps.sort();
                ps.dedup();
                self.players = ps;
                self.tracks = Some(Arc::new(t));
                self.tracks_rx = None;
            }
            Ok(Ok(None)) => self.tracks_rx = None, // no tracks in this run: no overlay
            Ok(Err(e)) => {
                self.tracks_rx = None;
                self.notify(&format!("Wege nicht geladen: {e}"), true);
            }
            Err(_) => {}
        }
    }

    fn player_selector(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let label = |p: &Option<(String, u32)>| match p {
            Some((s, n)) => format!("{} #{n}", if s == "heim" { "Heim" } else { "Gast" }),
            None => "Alle Spieler".to_string(),
        };
        let mut sel = self.filter.player.clone();
        ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
            ui.horizontal_centered(|ui| {
                egui::ComboBox::from_id_salt("player")
                    .width(130.0)
                    .selected_text(label(&sel))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut sel, None, "Alle Spieler");
                        for p in &self.players {
                            let v = Some(p.clone());
                            let role = if p.0 == "heim" { Role::Home } else { Role::Guest };
                            if ui
                                .add(team_button(&label(&v), role, sel == v, ui.available_width()))
                                .clicked()
                            {
                                sel = v;
                                ui.close();
                            }
                        }
                    });
                if let Some(key) = &sel
                    && let Some(st) = self.run.player_stats.get(key)
                {
                    ui.label(
                        egui::RichText::new(format!(
                            "{:.0} m · {} Sprints · max {:.1} m/s",
                            st.distance_m, st.sprints, st.max_speed_ms
                        ))
                        .color(egui::Color32::from_gray(200))
                        .size(12.0),
                    );
                }
            });
        });
        if sel != self.filter.player {
            self.filter.player = sel;
            self.spot_track = None;
            self.spot_unnumbered = None;
        }
    }

    fn header(&mut self, ui: &mut egui::Ui) {
        let rect = ui.max_rect();
        let p = ui.painter();
        p.text(
            pos2(rect.left() + 16.0, rect.center().y),
            Align2::LEFT_CENTER,
            "VIDEOANALYSE",
            theme::display(17.0),
            WHITE,
        );
        let name = self
            .run
            .dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        // From the games list: a way back, the game name moves right.
        let shift = if self.from_library {
            let r = Rect::from_min_size(pos2(rect.left() + 128.0, rect.top() + 11.0), vec2(80.0, 26.0));
            let resp = ui.interact(r, ui.scope_id().with("back"), Sense::click());
            let p = ui.painter();
            p.rect_filled(
                r,
                4.0,
                if resp.hovered() {
                    egui::Color32::from_gray(70)
                } else {
                    egui::Color32::from_gray(45)
                },
            );
            p.text(
                r.center(),
                Align2::CENTER_CENTER,
                "‹ SPIELE",
                theme::display(14.0),
                WHITE,
            );
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                let ctx = ui.ctx().clone();
                self.request(Leave::Back, &ctx);
            }
            92.0
        } else {
            0.0
        };
        // name, then the player selector right after it; the netto figures need the right 480 px
        let p = ui.painter();
        let x0 = rect.left() + 130.0 + shift;
        let saving = if self.unsaved() { 215.0 } else { 0.0 };
        let room = (rect.right() - 720.0 - saving - x0).max(120.0);
        let sel_w = if self.players.is_empty() { 0.0 } else { 170.0 };
        let gray = egui::Color32::from_gray(170);
        let g = theme::elided(
            p,
            &name,
            egui::FontId::proportional(13.0),
            gray,
            (room - sel_w - 16.0).min(320.0),
        );
        let name_rect = Rect::from_min_size(pos2(x0, rect.center().y - g.size().y / 2.0), g.size());
        let cut = g.rows.first().is_some_and(|r| r.text().ends_with('…'));
        p.galley(name_rect.min, g, gray);
        if cut {
            ui.interact(name_rect, ui.scope_id().with("name"), Sense::hover())
                .on_hover_text(&name);
        }
        if let Some(line) = &self.status_line {
            let p = ui.painter();
            let g = theme::elided(p, line, egui::FontId::proportional(10.0), ACCENT, room);
            p.galley(pos2(x0, rect.bottom() - 2.0 - g.size().y), g, ACCENT);
        }
        if !self.players.is_empty() {
            let x = name_rect.right() + 16.0;
            let r = Rect::from_min_max(
                pos2(x, rect.top() + 8.0),
                pos2(
                    x + sel_w,
                    rect.bottom() - (if self.status_line.is_some() { 15.0 } else { 8.0 }),
                ),
            );
            self.player_selector(ui, r);
        }
        // VIDEO | AUSWERTUNG, unsaved changes left of it
        let mut x = rect.right() - 700.0;
        self.save_header(ui, x - 12.0);
        for (label, report) in [("VIDEO", false), ("AUSWERTUNG", true)] {
            let g = ui
                .painter()
                .layout_no_wrap(label.to_string(), theme::display(15.0), WHITE);
            let r = Rect::from_min_size(pos2(x, rect.top() + 11.0), vec2(g.size().x + 22.0, 26.0));
            let resp = ui.interact(r, ui.scope_id().with(("view", label)), Sense::click());
            let on = self.report == report;
            let p = ui.painter();
            p.rect_filled(
                r,
                4.0,
                if on {
                    ACCENT
                } else if resp.hovered() {
                    egui::Color32::from_gray(70)
                } else {
                    egui::Color32::from_gray(45)
                },
            );
            p.text(
                r.center(),
                Align2::CENTER_CENTER,
                label,
                theme::display(15.0),
                if on { INK } else { WHITE },
            );
            let hint = if report {
                "Kurzbericht, Würfe, Spieler und Matrix in voller Breite (Tab)"
            } else {
                "Video mit Zeitleiste (Tab)"
            };
            if resp
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(hint)
                .clicked()
            {
                self.report = report;
            }
            x = r.right() + 6.0;
        }
        let p = ui.painter();
        if let Some(ph) = &self.run.phases {
            let mmss = |s: f64| format!("{}:{:02}", s as u64 / 60, s as u64 % 60);
            p.text(
                pos2(rect.right() - 230.0, rect.center().y),
                Align2::RIGHT_CENTER,
                format!("NETTO {} VON {}", mmss(ph.net_s), mmss(ph.gross_s)),
                theme::display(16.0),
                WHITE,
            );
        }
        let n = self.scenes.len();
        let review = model::open_reviews(&self.scenes);
        let txt = if review > 0 {
            format!("{n} SZENEN · {review} PRÜFEN")
        } else {
            format!("{n} SZENEN")
        };
        let g = p.layout_no_wrap(txt.clone(), theme::display(14.0), INK);
        theme::chip(
            p,
            pos2(rect.right() - g.size().x - 34.0, rect.center().y),
            &txt,
            theme::display(14.0),
            if review > 0 { REVIEW } else { ACCENT },
            INK,
        );
    }

    /// The person followed by spotlight and trail: the selected player, or a player without
    /// number clicked in the video. Nobody without a choice.
    fn spot(&self) -> Option<Who> {
        match (&self.filter.player, self.spot_unnumbered) {
            (Some((side, n)), _) => Some(Who::Player(side.clone(), *n)),
            (None, Some(t)) => Some(Who::Track(t)),
            (None, None) => None,
        }
    }

    /// Click on a person in the video: follow them; a click on the followed person ends it.
    /// Returns false when no person was hit.
    fn pick_at(&mut self, pos: egui::Pos2) -> bool {
        let Some(hit) = overlay::hit_at(&self.hits, pos) else {
            return false;
        };
        let who = hit.who.clone();
        let same = self.spot().is_some_and(|w| w == who)
            || matches!(&who, Who::Track(t) if Some(*t) == self.spot_track && self.spot().is_some());
        self.filter.player = None;
        self.spot_unnumbered = None;
        self.spot_track = None;
        if !same {
            match who {
                Who::Player(side, n) => {
                    if !self.players.contains(&(side.clone(), n)) {
                        self.players.push((side.clone(), n));
                        self.players.sort();
                    }
                    self.filter.player = Some((side, n));
                }
                Who::Track(t) => self.spot_unnumbered = Some(t),
            }
        }
        true
    }

    /// Players of the frame on screen; spotlight and trail on the chosen person.
    fn draw_overlay(&mut self, p: &egui::Painter, img: Rect, hover: Option<egui::Pos2>) {
        self.hits.clear();
        let (Some(t), Some(shown)) = (self.tracks.clone(), self.shown_t) else {
            return;
        };
        let Some(frame) = t.frame_at(shown, 1.0 / self.run.fps()) else {
            return;
        };
        let spot = self.spot();
        let drawn = overlay::draw(
            p,
            img,
            self.run.video.width as f64,
            self.run.video.height as f64,
            &t,
            frame,
            self.layers,
            spot.as_ref(),
            self.spot_track,
            hover,
        );
        if drawn.hovered {
            p.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        // keep the last track while the person is out of the picture
        self.spot_track = drawn.track.or(self.spot_track.filter(|_| spot.is_some()));
        self.hits = drawn.hits;
        if self.layers.field {
            crate::minimap::draw(p, img, &t, frame, &self.ball, shown, spot.as_ref());
        }
    }

    /// Layer chips in the top right corner of the video.
    fn layer_chips(&mut self, ui: &mut egui::Ui, img: Rect) {
        if self.tracks.is_none() {
            return;
        }
        let mut x = img.right() - 12.0;
        let names = [
            ("4 FELD", self.layers.field, 3),
            ("3 LAUFWEG", self.layers.trail, 2),
            ("2 SPOTLIGHT", self.layers.spotlight, 1),
            ("1 NUMMERN", self.layers.numbers, 0),
        ];
        for (name, on, i) in names {
            let font = theme::display(13.0);
            let w = ui
                .painter()
                .layout_no_wrap(name.to_string(), font.clone(), INK)
                .size()
                .x
                + 18.0;
            x -= w + 6.0;
            let r = Rect::from_min_size(pos2(x, img.top() + 12.0), vec2(w, 22.0));
            let resp = ui.interact(r, ui.scope_id().with(("layer", i)), Sense::click());
            let (fill, fg) = if on {
                (ACCENT, INK)
            } else {
                (INK.gamma_multiply(0.75), MUTED)
            };
            theme::chip(ui.painter(), pos2(r.left(), r.center().y), name, font, fill, fg);
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                self.act(Action::Layer(i));
            }
        }
    }

    fn video(&mut self, ui: &mut egui::Ui) {
        let avail = ui.available_rect_before_wrap();
        ui.painter().rect_filled(avail, 0.0, INK);
        let aspect = self.dec.width as f32 / self.dec.height as f32;
        let mut size = vec2(avail.width(), avail.width() / aspect);
        if size.y > avail.height() {
            size = vec2(avail.height() * aspect, avail.height());
        }
        let r = Rect::from_center_size(avail.center(), size);
        let resp = ui.allocate_rect(avail, Sense::click());
        if resp.clicked() && !resp.interact_pointer_pos().is_some_and(|q| self.pick_at(q)) {
            self.toggle_play();
        }
        if resp.secondary_clicked()
            && let Some(q) = resp.interact_pointer_pos()
        {
            self.open_number_menu(q);
        }
        let p = ui.painter_at(avail);
        if let Some(t) = &self.tex {
            p.image(t.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), WHITE);
            let hover = resp.hover_pos().filter(|_| self.number_menu.is_none());
            self.draw_overlay(&p, r, hover);
            self.layer_chips(ui, r);
        } else {
            p.text(
                avail.center(),
                Align2::CENTER_CENTER,
                "Video wird geladen …",
                egui::FontId::proportional(16.0),
                MUTED,
            );
        }
        if let Some(s) = model::current(&self.scenes, &self.filter, self.playhead) {
            let h = r.height() * 0.06;
            let y = r.bottom() - r.height() * 0.045 - h / 2.0;
            let mut x = r.left() + r.height() * 0.045;
            if !s.game_time.is_empty() {
                x = theme::chip(&p, pos2(x, y), &s.game_time, theme::display(h * 0.62), ACCENT, INK).right() + 6.0;
            }
            let x = theme::chip(
                &p,
                pos2(x, y),
                &s.title.to_uppercase(),
                theme::display(h * 0.62),
                if s.rejected() { MUTED } else { INK },
                WHITE,
            )
            .right()
                + 6.0;
            let (stamp, fill) = match s.review.as_str() {
                model::CONFIRMED => ("BESTÄTIGT", ACCENT),
                model::REJECTED => ("VERWORFEN", WHITE),
                _ if s.needs_review => ("PRÜFEN · B / X", REVIEW),
                _ => ("", INK),
            };
            if !stamp.is_empty() {
                theme::chip(&p, pos2(x, y), stamp, theme::display(h * 0.45), fill, INK);
            }
        }
        if let Some((msg, since, error)) = &self.toast {
            if since.elapsed().as_secs_f32() < 2.5 {
                theme::chip(
                    &p,
                    pos2(r.left() + 16.0, r.top() + 24.0),
                    msg,
                    theme::display(16.0),
                    if *error { REVIEW } else { WHITE },
                    INK,
                );
                ui.ctx().request_repaint();
            } else {
                self.toast = None;
            }
        }
        if let Some(b) = self.playlist_banner() {
            let y = if self.toast.is_some() {
                r.top() + 60.0
            } else {
                r.top() + 24.0
            };
            theme::chip(&p, pos2(r.left() + 16.0, y), &b, theme::display(16.0), ACCENT, INK);
        }
        self.number_menu_ui(ui.ctx());
    }

    /// Opens the number menu on the field player under `pos`.
    fn open_number_menu(&mut self, pos: egui::Pos2) {
        self.number_menu = None;
        let Some(hit) = overlay::hit_at(&self.hits, pos) else {
            return;
        };
        if !matches!(hit.row.role, Role::Home | Role::Guest) {
            return;
        }
        let (Some(t), Some(shown)) = (&self.tracks, self.shown_t) else {
            return;
        };
        let Some(fi) = t.frame_at(shown, 1.0 / self.run.fps()) else {
            return;
        };
        self.number_menu = Some(NumberMenu {
            pos: pos + vec2(8.0, 8.0),
            pass: self.pass,
            row: hit.row,
            t: t.frames[fi].t,
        });
    }

    fn number_menu_ui(&mut self, ctx: &egui::Context) {
        let Some(m) = self.number_menu.clone() else { return };
        let side = m.row.role.side().unwrap_or_default();
        let mut nums = self.rosters.get(side).cloned().unwrap_or_default();
        if nums.is_empty() {
            nums = self
                .players
                .iter()
                .filter(|(s, _)| s == side)
                .map(|(_, n)| *n)
                .collect();
        }
        let has_label = self.labels.iter().any(|l| same_spot(l, &m));
        let loss_here = self.scene_at(|s| s.kind == "ballverlust" && s.side == side).is_some();
        let goal_here = self.scene_at(|s| s.kind == "tor" && s.side == side).is_some();
        let mut shooter = false;
        let mut goal_shooter = false;
        let mut pick: Option<Option<u32>> = None; // Some(Some(n)): set n, Some(None): remove
        let area = egui::Area::new(egui::Id::unique("number_menu"))
            .fixed_pos(m.pos)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.label(format!("Nummer ({side})"));
                    egui::Grid::new("number_menu_grid").show(ui, |ui| {
                        for (i, n) in nums.iter().enumerate() {
                            if ui
                                .add(team_button(&n.to_string(), m.row.role, *n == m.row.number, 36.0))
                                .clicked()
                            {
                                pick = Some(Some(*n));
                            }
                            if i % 4 == 3 {
                                ui.end_row();
                            }
                        }
                    });
                    if has_label && ui.button("Korrektur entfernen").clicked() {
                        pick = Some(None);
                    }
                    if goal_here {
                        ui.separator();
                        if ui
                            .button("Werfer (Tor)")
                            .on_hover_text("Torschütze, Wurfposition = seine Position jetzt (beim Absprung)")
                            .clicked()
                        {
                            goal_shooter = true;
                        }
                    }
                    if loss_here {
                        ui.separator();
                        if ui
                            .button("Werfer (Fehlwurf)")
                            .on_hover_text("Fehlwurf dieses Spielers, Wurfposition = seine Position jetzt")
                            .clicked()
                        {
                            shooter = true;
                        }
                    }
                });
            });
        if shooter {
            self.number_menu = None;
            self.set_shooter(&m);
        }
        if goal_shooter {
            self.number_menu = None;
            self.set_goal_shooter(&m);
        }
        if let Some(p) = pick {
            self.number_menu = None;
            self.set_hand_number(&m, p);
        } else if (self.pass > m.pass + 1 && area.response.clicked_elsewhere())
            || ctx.input(|i| i.key_pressed(Key::Escape))
        {
            self.number_menu = None;
        }
    }

    /// Sets (Some) or removes (None) the hand number at the menu's spot, applies it to the
    /// loaded tracks and saves number_edits.json.
    fn set_hand_number(&mut self, m: &NumberMenu, n: Option<u32>) {
        let side = m.row.role.side().unwrap_or_default().to_string();
        self.labels.retain(|l| !same_spot(l, m));
        let msg = match n {
            Some(n) => {
                let l = Label {
                    side: side.clone(),
                    number: n,
                    time_s: m.t,
                    x: m.row.x,
                    y: m.row.y,
                    track: m.row.track,
                };
                if let Some(t) = &mut self.tracks {
                    Arc::make_mut(t).apply_label(&l);
                }
                self.labels.push(l);
                if !self.players.contains(&(side.clone(), n)) {
                    self.players.push((side.clone(), n));
                    self.players.sort();
                }
                self.spot_unnumbered = None;
                self.filter.player = Some((side, n));
                format!("#{n} gesetzt · für Statistik `hb players` neu starten")
            }
            None => "Korrektur entfernt · wirkt nach Neustart".to_string(),
        };
        self.labels_dirty = true;
        self.notify(&msg, false);
    }

    fn transport(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if icon_button(ui, if self.playing { Icon::Pause } else { Icon::Play })
                .on_hover_text("Leertaste")
                .clicked()
            {
                self.toggle_play();
            }
            if icon_button(ui, Icon::Prev)
                .on_hover_text("vorige Zeile der Liste (J)")
                .clicked()
                && let Some(t) = self.step(false)
            {
                self.seek(t);
            }
            if ui.button("−5 s").on_hover_text("Pfeil links").clicked() {
                self.seek(self.playhead - 5.0);
            }
            if ui.button("+5 s").on_hover_text("Pfeil rechts").clicked() {
                self.seek(self.playhead + 5.0);
            }
            if icon_button(ui, Icon::Next)
                .on_hover_text("nächste Zeile der Liste (K)")
                .clicked()
                && let Some(t) = self.step(true)
            {
                self.seek(t);
            }
            ui.add_space(8.0);
            // fixed width: the label must not push the controls right of it while the
            // clock counts (digits of the display font differ in width)
            let time = egui::RichText::new(format!(
                "{} / {}",
                model::fmt_time(self.playhead),
                model::fmt_time(self.run.duration())
            ))
            .font(theme::display(17.0))
            .color(INK);
            ui.add_sized(
                [TIME_LABEL_W, ui.spacing().interact_size.y],
                egui::Label::new(time).wrap_mode(egui::TextWrapMode::Extend),
            );
            if self.run.phases.as_ref().is_some_and(|p| !p.pauses.is_empty()) {
                ui.add_space(8.0);
                ui.checkbox(&mut self.skip_pauses, "Pausen überspringen (P)");
            }
        });
        let cur = model::current(&self.scenes, &self.filter, self.playhead).map(|s| s.id);
        let (action, shown) = timeline::show(
            ui,
            self.run.duration(),
            self.playhead,
            &self.scenes,
            &self.filter,
            cur,
            self.run.phases.as_ref(),
            (self.mark_in, self.mark_out),
            &self.run.part_starts,
        );
        self.timeline = Some(shown);
        if let Some(a) = action {
            self.timeline_action(a);
        }
    }

    /// Right column: tabs "Szenen" and "Matrix".
    fn side_panel(&mut self, ui: &mut egui::Ui) {
        if self.capture_mode.is_some() {
            egui::ScrollArea::vertical()
                .id_salt("capture")
                .show(ui, |ui| self.capture_ui(ui));
            return;
        }
        ui.add_space(10.0);
        self.now_card(ui);
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            for (label, tab) in [("SZENEN", 0), ("PLAYLISTS", 1), ("WURFBILD", 2)] {
                let active = self.tab == tab;
                let resp = ui.add(
                    egui::Label::new(egui::RichText::new(label).font(theme::display(16.0)).color(if active {
                        INK
                    } else {
                        MUTED
                    }))
                    .sense(Sense::click()),
                );
                if active {
                    let r = resp.rect;
                    ui.painter().line_segment(
                        [pos2(r.left(), r.bottom() + 2.0), pos2(r.right(), r.bottom() + 2.0)],
                        egui::Stroke::new(3.0, ACCENT),
                    );
                }
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    self.tab = tab;
                }
                ui.add_space(6.0);
            }
        });
        match self.tab {
            1 => self.playlists_ui(ui),
            2 => self.shot_chart(ui),
            _ => self.scene_list(ui),
        }
    }

    /// The scene at the playhead (fixed height, so nothing below jumps while playing).
    fn now_card(&mut self, ui: &mut egui::Ui) {
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 84.0), Sense::click());
        let p = ui.painter();
        let t = self.playhead;
        let mut here: Vec<&model::Scene> = self
            .scenes
            .iter()
            .filter(|s| self.filter.shows(s) && s.start_s <= t && t <= s.end_s)
            .collect();
        here.sort_by(|a, b| b.start_s.total_cmp(&a.start_s));
        let inner = r.shrink2(vec2(14.0, 9.0));
        let mut seek = None;
        if let Some(s) = here.first() {
            p.rect_filled(r, 4.0, INK);
            p.rect_filled(
                Rect::from_min_size(r.min, vec2(5.0, r.height())),
                egui::CornerRadius {
                    nw: 4,
                    sw: 4,
                    ne: 0,
                    se: 0,
                },
                theme::kind_color(&s.kind),
            );
            let (stamp, col) = stamp(s);
            let sg = p.layout_no_wrap(stamp.clone(), theme::display(12.0), INK);
            let chip_x = inner.right() - sg.size().x - 18.0;
            theme::chip(
                p,
                pos2(chip_x, inner.top() + 8.0),
                &stamp,
                theme::display(12.0),
                col,
                INK,
            );
            let head = format!(
                "JETZT · {} · {}–{}",
                model::kind_short(&s.kind).to_uppercase(),
                model::fmt_time(s.start_s),
                model::fmt_time(s.end_s)
            );
            let g = theme::elided(p, &head, theme::display(13.0), ACCENT, chip_x - inner.left() - 8.0);
            p.galley(pos2(inner.left(), inner.top()), g, ACCENT);
            let g = theme::elided(p, &s.label(), egui::FontId::proportional(16.0), WHITE, inner.width());
            p.galley(pos2(inner.left(), inner.top() + 21.0), g, WHITE);
            // progress through the scene
            let bar = Rect::from_min_size(pos2(inner.left(), inner.top() + 47.0), vec2(inner.width() - 64.0, 4.0));
            let f = ((t - s.start_s) / (s.end_s - s.start_s).max(1e-6)).clamp(0.0, 1.0) as f32;
            p.rect_filled(bar, 2.0, egui::Color32::from_gray(70));
            p.rect_filled(
                Rect::from_min_size(bar.min, vec2(bar.width() * f, bar.height())),
                2.0,
                ACCENT,
            );
            p.text(
                pos2(inner.right(), bar.center().y),
                Align2::RIGHT_CENTER,
                format!("noch {:.0} s", (s.end_s - t).max(0.0)),
                egui::FontId::proportional(11.0),
                egui::Color32::from_gray(170),
            );
            if here.len() > 1 {
                let also: Vec<&str> = here[1..].iter().map(|s| s.title.as_str()).collect();
                let g = theme::elided(
                    p,
                    &format!("auch: {}", also.join(" · ")),
                    egui::FontId::proportional(11.0),
                    egui::Color32::from_gray(170),
                    inner.width(),
                );
                p.galley(
                    pos2(inner.left(), inner.bottom() - 13.0),
                    g,
                    egui::Color32::from_gray(170),
                );
            }
            if resp.clone().on_hover_text("Szene von vorn").clicked() {
                seek = Some(s.start_s);
            }
        } else {
            p.rect_filled(r, 4.0, PAPER);
            p.text(
                pos2(inner.left(), inner.top() + 8.0),
                Align2::LEFT_CENTER,
                "JETZT · KEINE SZENE",
                theme::display(13.0),
                MUTED,
            );
            if let Some(n) = model::next(&self.scenes, &self.filter, t) {
                let g = theme::elided(
                    p,
                    &format!("nächste: {}", n.title),
                    egui::FontId::proportional(15.0),
                    INK,
                    inner.width(),
                );
                p.galley(pos2(inner.left(), inner.top() + 21.0), g, INK);
                p.text(
                    pos2(inner.left(), inner.top() + 52.0),
                    Align2::LEFT_CENTER,
                    {
                        let d = (n.start_s - t).max(0.0).round() as u64;
                        let d = if d < 60 {
                            format!("{d} s")
                        } else {
                            format!("{}:{:02} min", d / 60, d % 60)
                        };
                        format!("in {d} · Klick oder K springt hin")
                    },
                    egui::FontId::proportional(11.0),
                    MUTED,
                );
                if resp.clicked() {
                    seek = Some(n.start_s);
                }
            }
        }
        resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        if let Some(t) = seek {
            self.seek(t);
        }
    }

    /// Team chips Heim/Gast for matrix and shot chart.
    fn side_chips(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            for (side, label) in [("heim", "Heim"), ("gast", "Gast")] {
                let on = self.matrix_side == side;
                let g = ui
                    .painter()
                    .layout_no_wrap(label.to_string(), theme::display(15.0), INK);
                let (r, resp) = ui.allocate_exact_size(g.size() + vec2(24.0, 8.0), Sense::click());
                let fill = if !on {
                    PAPER
                } else if side == "heim" {
                    theme::home()
                } else {
                    theme::guest()
                };
                let fg = if on { theme::on(fill) } else { MUTED };
                theme::chip(
                    ui.painter(),
                    pos2(r.left() + 2.0, r.center().y),
                    label,
                    theme::display(15.0),
                    fill,
                    fg,
                );
                if resp.clicked() {
                    self.matrix_side = side.to_string();
                    // a player of the other team would switch the side back
                    if self.filter.player.as_ref().is_some_and(|(s, _)| s != side) {
                        self.filter.player = None;
                    }
                }
            }
        });
    }
    /// Filter of the shot chart: game time (whole game, a half or minutes from–to) and zones.
    fn shot_filter_ui(&mut self, ui: &mut egui::Ui) {
        let half = self.half_min;
        let f = &mut self.shot_filter;
        let small = |t: &str| egui::RichText::new(t).size(11.0).color(MUTED);
        let chip = |ui: &mut egui::Ui, on: bool, text: &str, col: egui::Color32| {
            let fg = if on { theme::on(col) } else { INK };
            let b = egui::Button::new(egui::RichText::new(text).size(12.0).color(fg))
                .fill(if on { col } else { PAPER })
                .stroke(egui::Stroke::new(1.0, col))
                .min_size(vec2(0.0, 20.0));
            ui.add(b)
        };
        ui.add_space(6.0);
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(small("ZEIT"));
                for (label, from, to) in [
                    ("Spiel", 0.0, f64::INFINITY),
                    ("1. HZ", 0.0, half),
                    ("2. HZ", half, f64::INFINITY),
                ] {
                    if chip(ui, f.from_min == from && f.to_min == to, label, ACCENT).clicked() {
                        (f.from_min, f.to_min) = (from, to);
                    }
                }
                let end = 2.0 * half;
                let mut from = f.from_min;
                let mut to = f.to_min.min(end);
                fn minutes(v: &mut f64, end: f64) -> egui::DragValue<'_> {
                    egui::DragValue::new(v)
                        .range(0.0..=end)
                        .speed(0.2)
                        .fixed_decimals(0)
                        .suffix("′")
                }
                ui.add_space(4.0);
                let a = ui
                    .add(minutes(&mut from, end))
                    .on_hover_text("ab Spielminute (ziehen oder tippen)");
                ui.label(small("–"));
                let b = ui
                    .add(minutes(&mut to, end))
                    .on_hover_text("bis Spielminute; das Spielende schließt alles danach ein");
                if a.changed() || b.changed() {
                    f.from_min = from.min(to);
                    f.to_min = if to >= end { f64::INFINITY } else { to.max(from) };
                }
            });
        });
    }

    fn shot_chart(&mut self, ui: &mut egui::Ui) {
        ui.add_space(8.0);
        // a selected player shows his team (his shots are only there)
        if let Some((side, _)) = &self.filter.player
            && *side != self.matrix_side
        {
            self.matrix_side = side.clone();
        }
        self.side_chips(ui);
        self.shot_filter_ui(ui);
        let chart = model::shot_chart(
            &self.scenes,
            &self.matrix_side,
            self.filter.player.as_ref(),
            &self.shot_filter,
        );
        if let Some((side, n)) = &self.filter.player {
            ui.label(
                egui::RichText::new(format!(
                    "Nur {} #{n} (Spielerauswahl)",
                    if side == "heim" { "Heim" } else { "Gast" }
                ))
                .size(11.0)
                .color(ACCENT),
            );
        }
        let target = self
            .scene_at(|s| s.kind == "tor" || s.is_miss())
            .map(|k| self.scenes[k].title.clone());
        let unfiltered = |s: &Self| {
            let c = model::shot_chart(
                &s.scenes,
                &s.matrix_side,
                s.filter.player.as_ref(),
                &model::ShotFilter::default(),
            );
            c.goals + c.misses
        };
        let missing = if chart.goals + chart.misses == 0 && self.shot_filter.active() && unfiltered(self) > 0 {
            "Keine Würfe in diesem Zeitraum. Oben „Spiel“ wählen.".to_string()
        } else if chart.goals + chart.misses == 0 {
            model::shots_missing(
                &self.run.dir,
                &self.scenes,
                &self.matrix_side,
                self.filter.player.as_ref(),
            )
        } else {
            String::new()
        };
        let other = if self.matrix_side == "heim" { "gast" } else { "heim" };
        let opp = model::shot_chart(&self.scenes, other, None, &self.shot_filter);
        let sel = self.shot_zone.clone();
        let clicked = egui::ScrollArea::vertical()
            .id_salt("shots")
            .show(ui, |ui| {
                crate::shotchart::show(
                    ui,
                    &chart,
                    &self.scenes,
                    &self.matrix_side,
                    target.as_deref(),
                    &missing,
                    &opp,
                    sel.as_deref(),
                )
            })
            .inner;
        match clicked {
            Some(crate::shotchart::Click::Capture) => self.start_capture_mode(),
            Some(crate::shotchart::Click::Corner(c)) => self.set_corner(c),
            Some(crate::shotchart::Click::Zone(z)) => self.shot_zone = z,
            Some(crate::shotchart::Click::Scene(id)) => {
                if let Some(t) = self.scenes.iter().find(|s| s.id == id).map(|s| s.start_s) {
                    self.seek(t);
                }
            }
            None => {}
        }
    }
}

/// Review stamp of a scene and its colour.
fn stamp(s: &model::Scene) -> (String, egui::Color32) {
    match s.review.as_str() {
        model::CONFIRMED => ("BESTÄTIGT".to_string(), ACCENT),
        model::REJECTED => ("VERWORFEN".to_string(), LINE),
        _ if s.own() => ("EIGENE".to_string(), ACCENT),
        _ if s.needs_review => (format!("PRÜFEN {:.0} %", s.confidence * 100.0), REVIEW),
        _ => ("SICHER".to_string(), ACCENT),
    }
}

impl eframe::App for SpielwerkApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.pass += 1;
        let ctx = ui.ctx().clone();
        self.save_keys(&ctx);
        self.keys(&ctx);
        self.pump(&ctx);
        self.poll_tracks();
        self.capture_loop();
        self.poll_export(&ctx);
        self.follow_playlist();
        egui::Panel::top("header")
            .exact_size(48.0)
            .frame(egui::Frame::NONE.fill(INK))
            .show(ui, |ui| self.header(ui));
        egui::Panel::right("scenes")
            .exact_size(340.0)
            .frame(
                egui::Frame::NONE
                    .fill(WHITE)
                    .inner_margin(egui::Margin::symmetric(14, 4)),
            )
            .show(ui, |ui| self.side_panel(ui));
        if !self.report {
            egui::Panel::bottom("transport")
                .frame(
                    egui::Frame::NONE
                        .fill(WHITE)
                        .inner_margin(egui::Margin::symmetric(14, 10)),
                )
                .show(ui, |ui| self.transport(ui));
        }
        if self.report {
            egui::CentralPanel::default()
                .frame(
                    egui::Frame::NONE
                        .fill(WHITE)
                        .inner_margin(egui::Margin::symmetric(22, 14)),
                )
                .show(ui, |ui| self.report_ui(ui));
        } else {
            egui::CentralPanel::no_frame().show(ui, |ui| self.video(ui));
        }
        self.tagger_ui(&ctx);
        self.leave_dialog(&ctx);
        self.screenshot(&ctx);
    }
}

#[derive(Clone, Copy)]
enum Icon {
    Play,
    Pause,
    Prev,
    Next,
}

/// Transport button with a painted symbol (the bundled fonts have no media glyphs).
fn icon_button(ui: &mut egui::Ui, icon: Icon) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(34.0, 26.0), Sense::click());
    let p = ui.painter();
    p.rect_filled(r, 4.0, if resp.hovered() { LINE } else { PAPER });
    let c = r.center();
    let tri = |x: f32, dir: f32| {
        egui::Shape::convex_polygon(
            vec![
                pos2(x - 5.0 * dir, c.y - 6.0),
                pos2(x + 5.0 * dir, c.y),
                pos2(x - 5.0 * dir, c.y + 6.0),
            ],
            INK,
            egui::Stroke::NONE,
        )
    };
    let bar = |x: f32| Rect::from_center_size(pos2(x, c.y), vec2(3.0, 12.0));
    match icon {
        Icon::Play => {
            p.add(tri(c.x + 1.0, 1.0));
        }
        Icon::Pause => {
            p.rect_filled(bar(c.x - 3.5), 0.0, INK);
            p.rect_filled(bar(c.x + 3.5), 0.0, INK);
        }
        Icon::Prev => {
            p.rect_filled(bar(c.x - 6.0), 0.0, INK);
            p.add(tri(c.x + 1.0, -1.0));
        }
        Icon::Next => {
            p.rect_filled(bar(c.x + 6.0), 0.0, INK);
            p.add(tri(c.x - 1.0, 1.0));
        }
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A label at the menu's spot: same track within half a second.
fn same_spot(l: &Label, m: &NumberMenu) -> bool {
    l.track == m.row.track && (l.time_s - m.t).abs() < 0.5
}

/// A list entry for a player: the selected one in the team colours of the number chips
/// (home black on yellow, guest white on black).
fn team_button(text: &str, role: Role, selected: bool, width: f32) -> egui::Button<'static> {
    let b = if selected {
        let (bg, fg) = overlay::colors(role).unwrap_or((ACCENT, INK));
        egui::Button::new(egui::RichText::new(text).color(fg).strong()).fill(bg)
    } else {
        egui::Button::new(egui::RichText::new(text)).frame(false)
    };
    b.min_size(vec2(width, 24.0))
}
