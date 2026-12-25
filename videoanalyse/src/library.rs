//! Games list (start page): local games and, after login, the games of TeamWERK; load,
//! create, analyse, open (change game-library). Everything is stored locally in the run of a
//! game; TeamWERK is only read.

use crate::hb::{self, Discard, Helper, Job, LocalGame, Reply, Status, Step, Tail};
use crate::settings::{self, Settings};
use crate::theme::{self, ACCENT, INK, LINE, MUTED, PAPER, REVIEW, WHITE};
use egui::{RichText, vec2};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

#[derive(Deserialize, Clone, Debug)]
pub struct TwGame {
    pub id: i64,
    pub date: String,
    #[serde(default)]
    pub team: String,
    /// half length of the age class as set in TeamWERK, 0 if unknown
    #[serde(default)]
    pub half_minutes: i64,
    /// videos on the server (also unassigned ones of the game day), -1 if unreadable
    #[serde(default)]
    pub videos: i64,
    #[serde(default)]
    pub videos_ready: i64,
    /// videos with a VideoAnalyse analysis stored at them
    #[serde(default)]
    pub analyses: i64,
    #[serde(default)]
    pub time: String,
    pub home: String,
    pub guest: String,
    #[serde(default)]
    pub training: bool,
}

#[derive(Deserialize, Clone, Debug)]
pub struct TwTeam {
    pub id: i64,
    pub name: String,
    #[serde(default)]
    pub display_short: String,
    /// half length of the age class as set in TeamWERK, 0 if unknown
    #[serde(default)]
    pub half_minutes: i64,
}

#[derive(Deserialize, Clone, Debug)]
pub struct TwVideo {
    pub id: i64,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub status: String,
    pub disk_bytes: Option<i64>,
    #[serde(default)]
    pub team_name: String,
    /// upload time in TeamWERK, e.g. "2026-09-20 18:03:11"
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub duration_sec: Option<i64>,
    /// not assigned to the game in TeamWERK (found by team and date)
    #[serde(default)]
    pub unlinked: bool,
    /// time of the VideoAnalyse analysis stored at the video
    #[serde(default)]
    pub analysis_at: Option<String>,
}

/// The analysis at a video in TeamWERK (hb: AnalysisMeta).
#[derive(Deserialize, Clone, Debug, Default)]
pub struct TwAnalysis {
    #[serde(default)]
    pub sha256: String,
    #[serde(default)]
    pub spielwerk_version: String,
    #[serde(default)]
    pub uploaded_by_name: String,
    #[serde(default)]
    pub uploaded_at: String,
    #[serde(default)]
    pub size_bytes: i64,
}

/// State of a game's analysis here and in TeamWERK (hb: AnalysisStatus).
#[derive(Deserialize, Clone, Debug, Default)]
struct ShareStatus {
    #[serde(default)]
    ready: bool,
    #[serde(default)]
    video_id: i64,
    /// a game from several videos: the TeamWERK video of each part (change video-parts)
    #[serde(default)]
    video_ids: Vec<i64>,
    #[serde(default)]
    candidates: Vec<TwVideo>,
    remote: Option<TwAnalysis>,
    #[serde(default)]
    local_sha256: String,
    #[serde(default)]
    synced: String,
    #[serde(default)]
    changed: bool,
}

/// Dialog "Analyse in TeamWERK": state, put it there or load it from there.
struct ShareDialog {
    dir: PathBuf,
    title: String,
    busy: bool,
    error: String,
    status: Option<ShareStatus>,
    /// the chosen video when the game has several
    video: i64,
    /// the replace/overwrite question is open
    confirm: Option<ShareGo>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum ShareGo {
    Upload,
    Download,
}

/// "2026-12-17T20:03:11Z" or "2026-12-17 20:03:11" → "17.12.2026"
fn day(s: &str) -> String {
    let d: Vec<&str> = s.get(..10).unwrap_or("").split('-').collect();
    match d.as_slice() {
        [y, m, d] => format!("{d}.{m}.{y}"),
        _ => s.to_string(),
    }
}

/// What an open helper request was for.
enum Pending {
    Login,
    /// sign in with the refresh token hb keeps in the keychain (change remember-login)
    Resume,
    Games,
    Teams,
    Import,
    Download {
        total: Option<i64>,
        dir: PathBuf,
    },
    Videos(PathBuf),
    New,
    SetVideo,
    /// state of the analysis for the share dialog
    ShareStatus,
    AnalysisUpload(PathBuf),
    /// load the analysis, then (from the import dialog) the video: id and size
    AnalysisDownload {
        dir: PathBuf,
        then_video: Option<(i64, Option<i64>)>,
    },
}

#[derive(Default)]
struct LoginForm {
    open: bool,
    server: String,
    email: String,
    password: String,
    error: String,
    busy: bool,
    /// "stay signed in"
    remember: bool,
    /// signing in with the saved session at start, no dialog yet
    resuming: bool,
}

/// Load dialog of a TeamWERK game, in two steps: settings, then video.
struct ImportDialog {
    game: TwGame,
    half: String,
    busy: bool,
    error: String,
    /// after the import: the run, notes and the videos of the game
    result: Option<(PathBuf, bool, Vec<String>, Vec<TwVideo>)>,
    local_video: String,
    /// only the video step (load again for a game that exists)
    retry: bool,
    /// sort column of the video list and ascending
    video_sort: (VCol, bool),
    /// videos ticked to load as the parts of the game, in their order (change video-parts)
    picked: Vec<i64>,
}

/// The proposed order of TeamWERK videos as parts: by title, numbers by value, then by upload
/// time.
fn parts_proposal(videos: &[TwVideo], ids: &mut [i64]) {
    let get = |id: &i64| videos.iter().find(|v| v.id == *id);
    ids.sort_by(|a, b| match (get(a), get(b)) {
        (Some(x), Some(y)) => crate::hb::natural_cmp(&x.title, &y.title).then(x.created_at.cmp(&y.created_at)),
        _ => a.cmp(b),
    });
}

/// Columns of the video list in the load dialog.
#[derive(Clone, Copy, PartialEq, Debug)]
enum VCol {
    Title,
    Team,
    Created,
    Duration,
    Size,
}

const VCOLS: [(VCol, &str, f32); 5] = [
    (VCol::Title, "TITEL", 230.0),
    (VCol::Team, "MANNSCHAFT", 110.0),
    (VCol::Created, "HOCHGELADEN", 110.0),
    (VCol::Duration, "DAUER", 60.0),
    (VCol::Size, "GRÖSSE", 70.0),
];

impl TwVideo {
    /// Sort key of a column; assigned videos before unassigned ones on equal keys.
    fn key(&self, col: VCol) -> (i64, String) {
        match col {
            VCol::Title => (0, self.title.to_lowercase()),
            VCol::Team => (0, self.team_name.to_lowercase()),
            VCol::Created => (0, self.created_at.clone()),
            VCol::Duration => (self.duration_sec.unwrap_or(-1), String::new()),
            VCol::Size => (self.disk_bytes.unwrap_or(-1), String::new()),
        }
    }
}

/// A left-aligned column title with a small triangle when it is the sort column (up =
/// ascending); click to sort.
fn sort_header(ui: &mut egui::Ui, title: &str, w: f32, active: bool, asc: bool) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(w, 18.0), egui::Sense::click());
    let p = ui.painter();
    let color = if active || resp.hovered() { INK } else { MUTED };
    let g = p.layout_no_wrap(title.into(), theme::display(12.0), color);
    let tw = g.size().x;
    p.galley(egui::pos2(r.left(), r.center().y - g.size().y / 2.0), g, color);
    if active {
        let c = egui::pos2(r.left() + tw + 8.0, r.center().y);
        let d = if asc { -1.0 } else { 1.0 };
        p.add(egui::Shape::convex_polygon(
            vec![
                egui::pos2(c.x - 4.0, c.y - 2.5 * d),
                egui::pos2(c.x + 4.0, c.y - 2.5 * d),
                egui::pos2(c.x, c.y + 2.5 * d),
            ],
            INK,
            egui::Stroke::NONE,
        ));
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// "2026-09-20 18:03:11" or RFC 3339 → "2026-09-20 18:03"
fn created_short(s: &str) -> String {
    let s = s.replace('T', " ");
    s.chars().take(16).collect()
}

/// 3125 s → "52:05"
fn duration(sec: i64) -> String {
    format!("{}:{:02}", sec / 60, sec % 60)
}

struct NewDialog {
    team_name: String,
    home: String,
    guest: String,
    date: String,
    half: String,
    video: String,
    /// several files: the parts of the game in this order (change video-parts)
    videos: Vec<String>,
    team: Option<i64>,
    side: String,
    busy: bool,
    error: String,
}

/// State of the analysis of one game.
#[derive(PartialEq, Debug, Clone)]
enum RunState {
    Idle,
    Checking,
    Running,
    Input(String, Vec<String>), // hint, files to open
    Calibrate,                  // the court is measured in the calibration screen
    Teams,                      // the colour groups get their roles in the teams screen
    Paused(String),             // stopped after a step on request (label of the step)
    Failed(String),
    Done,
}

/// Runs the open steps of a game one after the other as `hb` processes.
struct Runner {
    dir: Option<PathBuf>,
    title: String,
    state: RunState,
    step: Option<Step>,
    last_step: Option<String>,
    job: Option<Job>,
    tail: Tail,
    status_rx: Option<Receiver<Result<Status, String>>>,
    progress: f64,
    polled: Instant,
    /// stop when the running step is done
    pause_after: bool,
    /// run time forecast: start of the running step, its estimate (s), its progress at the
    /// start, and the steps after it with their estimates
    step_started: Instant,
    step_est: f64,
    p0: f64,
    upcoming: Vec<(String, f64)>,
    /// the running step reports its progress itself (lines `@fortschritt done total`)
    measured: bool,
}

impl Runner {
    fn new() -> Runner {
        Runner {
            dir: None,
            title: String::new(),
            state: RunState::Idle,
            step: None,
            last_step: None,
            job: None,
            tail: Tail::new(6),
            status_rx: None,
            progress: 0.0,
            polled: Instant::now(),
            pause_after: false,
            step_started: Instant::now(),
            step_est: 0.0,
            p0: 0.0,
            upcoming: vec![],
            measured: false,
        }
    }

    fn busy(&self) -> bool {
        matches!(self.state, RunState::Checking | RunState::Running)
    }
}

pub struct Library {
    pub hb: PathBuf,
    settings: Settings,
    settings_path: PathBuf,
    local: Vec<LocalGame>,
    local_rx: Option<Receiver<Result<Vec<LocalGame>, String>>>,
    local_error: String,
    helper: Option<Helper>,
    helper_error: String,
    pending: HashMap<u64, Pending>,
    logged_in: bool,
    tw_server: String,
    season: String,
    tw_games: Vec<TwGame>,
    tw_teams: Vec<TwTeam>,
    tw_error: String,
    login: LoginForm,
    import: Option<ImportDialog>,
    new_game: Option<NewDialog>,
    parts_dialog: Option<PartsDialog>,
    folder_input: Option<String>,
    message: Option<(String, bool, Instant)>,
    runner: Runner,
    choose_rx: Option<(Receiver<Option<String>>, ChooseFor)>,
    /// games whose steps are shown; the open discard question
    expanded: HashSet<PathBuf>,
    discard: Option<DiscardDialog>,
    share: Option<ShareDialog>,
    /// first start without models: the question to load them
    models: Option<crate::models::Dialog>,
    /// running video downloads (run → progress text) and the last failure per run
    downloads: HashMap<PathBuf, String>,
    download_errors: HashMap<PathBuf, String>,
    /// set when the user opens a game; the shell switches to it
    pub open_request: Option<PathBuf>,
    /// set when the analysis needs the court measured; the shell opens the calibration screen
    pub calib_request: Option<PathBuf>,
    /// set when the colour groups need roles (or the user asks); the shell opens the teams screen
    pub teams_request: Option<PathBuf>,
    /// scripted checks: start the analysis of this game once the list is loaded
    test_analyse: Option<PathBuf>,
    /// checks: SPIELWERK_TEST_STEPS=<run> shows its steps, SPIELWERK_TEST_DISCARD=<run>|<step>
    /// opens the discard question (once)
    test_steps: bool,
    /// sort column of the list and ascending
    sort: (Col, bool),
    /// scripted checks: open the video dialog of this game once TeamWERK games are loaded
    test_videos: Option<PathBuf>,
    /// scripted checks: open the TeamWERK dialog of this game once logged in
    test_share: Option<PathBuf>,
}

/// Columns of the games list: title, width (0 = rest).
#[derive(Clone, Copy, PartialEq, Debug)]
enum Col {
    Date,
    Team,
    Match,
    Score,
    Videos,
    Origin,
    State,
}

const COLS: [(Col, &str, f32); 7] = [
    (Col::Date, "DATUM", 96.0),
    (Col::Team, "JUGEND", 70.0),
    (Col::Match, "BEGEGNUNG", 320.0),
    (Col::Score, "ERGEBNIS", 76.0),
    (Col::Videos, "VIDEOS", 136.0),
    (Col::Origin, "HERKUNFT", 96.0),
    (Col::State, "STAND", 0.0),
];

#[derive(Clone)]
enum ChooseFor {
    Import,
    New,
    Missing(PathBuf),
    /// the file of one part (from 1) of a game from several videos
    MissingPart(PathBuf, usize),
    Folder,
}

/// Several files chosen for „Video wählen“: their order before they become parts.
struct PartsDialog {
    dir: PathBuf,
    videos: Vec<String>,
}

/// The order of the parts with ⬆/⬇ and × (change video-parts).
fn parts_order<T>(ui: &mut egui::Ui, videos: &mut Vec<T>, label: impl Fn(&T) -> (String, String)) {
    let mut swap: Option<(usize, usize)> = None;
    let mut drop: Option<usize> = None;
    let n = videos.len();
    for (i, v) in videos.iter().enumerate() {
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("Teil {}", i + 1)).color(MUTED));
            let (name, hover) = label(v);
            ui.label(name).on_hover_text(hover);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("×").on_hover_text("weglassen").clicked() {
                    drop = Some(i);
                }
                if ui.add_enabled(i + 1 < n, egui::Button::new("⬇").small()).clicked() {
                    swap = Some((i, i + 1));
                }
                if ui.add_enabled(i > 0, egui::Button::new("⬆").small()).clicked() {
                    swap = Some((i - 1, i));
                }
            });
        });
    }
    if let Some((a, b)) = swap {
        videos.swap(a, b);
    }
    if let Some(i) = drop {
        videos.remove(i);
    }
}

/// A camera segment `cam<k>/` of a game from several video parts (change video-parts).
pub struct CameraSegment {
    pub game: PathBuf,
    /// first part of the segment (from 1)
    pub first_part: usize,
    /// run and last part of the segment before
    pub prev_dir: PathBuf,
    pub prev_part: usize,
    /// the other camera segments of the game that have a camera, the earlier ones first
    pub others: Vec<PathBuf>,
}

/// The camera segment a run directory is, if it is one.
pub fn camera_segment(dir: &Path) -> Option<CameraSegment> {
    let game = dir.parent()?;
    let segs = hb_rundir::Segments::load(game).ok()??;
    let i = segs
        .segments
        .iter()
        .position(|s| s.cam > 0 && hb_rundir::cam_dir(game, s.cam) == dir)?;
    let (s, p) = (&segs.segments[i], &segs.segments[i - 1]);
    Some(CameraSegment {
        game: game.to_path_buf(),
        first_part: s.parts.first().copied().unwrap_or(1),
        prev_dir: hb_rundir::cam_dir(game, p.cam),
        prev_part: p.parts.last().copied().unwrap_or(1),
        others: segs
            .segments
            .iter()
            .map(|x| hb_rundir::cam_dir(game, x.cam))
            .filter(|d| d != dir && *d != hb_rundir::cam_dir(game, p.cam) && d.join("calibration.json").is_file())
            .collect(),
    })
}

/// A file in the order list: its name, the whole path on hover.
fn file_label(p: &str) -> (String, String) {
    (crate::hb::file_name(p).to_string(), p.to_string())
}

/// Chosen files (one per line) in the proposed order: by file name, numbers by value.
fn chosen_files(p: &str) -> Vec<String> {
    let mut v: Vec<String> = p
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect();
    v.sort_by(|a, b| crate::hb::natural_cmp(crate::hb::file_name(a), crate::hb::file_name(b)));
    v
}

impl Library {
    pub fn new(ctx: &egui::Context, extra: Vec<PathBuf>) -> Library {
        let settings_path = settings::path();
        // an installation from before the rename moves over (not in checks with their own settings)
        let moved = if std::env::var_os("SPIELWERK_SETTINGS").is_none() {
            let home = settings::home();
            crate::migrate::run(
                &settings::config_dir(true),
                &settings::config_dir(false),
                &home.join(settings::OLD_GAMES_ROOT),
                &home.join(settings::GAMES_ROOT),
            )
        } else {
            crate::migrate::Moved::default()
        };
        let mut settings = Settings::load(&settings_path);
        let mut added = false;
        if let Some((from, to)) = moved.games {
            settings.move_paths(&from, &to);
            // the old games folder was often added by hand: now it is the default one
            let default = settings.games_folder();
            settings.extra_folders.retain(|f| *f != default);
            settings.relocate = Some((from, to));
            added = true;
        } else if settings.folder.is_none() {
            // both folders exist: the old default stays in the list
            let old = settings::home().join(settings::OLD_GAMES_ROOT).join("spiele");
            if old.is_dir() && !settings.extra_folders.contains(&old) {
                settings.extra_folders.push(old);
                added = true;
            }
        }
        for f in extra {
            let f = std::fs::canonicalize(&f).unwrap_or(f);
            if !settings.extra_folders.contains(&f) {
                settings.extra_folders.push(f);
                added = true;
            }
        }
        if added {
            let _ = settings.save(&settings_path);
        }
        let hb = hb::find_hb();
        let mut relocate_note = None;
        if let Some((from, to)) = settings.relocate.clone() {
            match hb::relocate(&hb, &settings.folders(), &from, &to) {
                Ok(n) => {
                    settings.relocate = None;
                    let _ = settings.save(&settings_path);
                    relocate_note = Some((format!("Spiele nach {} umgezogen ({n} angepasst)", to.display()), false));
                }
                Err(e) => relocate_note = Some((format!("Umzug der Spiele nach {}: {e}", to.display()), true)),
            }
        }
        let models = crate::models::Dialog::if_missing(&hb);
        let (helper, helper_error) = match Helper::start(&hb, ctx.clone()) {
            Ok(h) => (Some(h), String::new()),
            Err(e) => (None, e),
        };
        let login = LoginForm {
            open: true,
            server: settings.server.clone(),
            email: settings.email.clone(),
            remember: settings.remember(),
            ..Default::default()
        };
        let mut lib = Library {
            hb,
            settings,
            settings_path,
            local: vec![],
            local_rx: None,
            local_error: String::new(),
            helper,
            helper_error,
            pending: HashMap::new(),
            logged_in: false,
            tw_server: String::new(),
            season: String::new(),
            tw_games: vec![],
            tw_teams: vec![],
            tw_error: String::new(),
            login,
            import: None,
            new_game: None,
            parts_dialog: None,
            folder_input: None,
            message: None,
            runner: Runner::new(),
            choose_rx: None,
            expanded: HashSet::new(),
            discard: None,
            share: None,
            models,
            downloads: HashMap::new(),
            download_errors: HashMap::new(),
            open_request: None,
            calib_request: None,
            teams_request: None,
            sort: (Col::Date, false),
            test_videos: std::env::var_os("SPIELWERK_TEST_VIDEOS")
                .map(PathBuf::from)
                .map(|p| std::fs::canonicalize(&p).unwrap_or(p)),
            test_share: std::env::var_os("SPIELWERK_TEST_SHARE")
                .map(PathBuf::from)
                .map(|p| std::fs::canonicalize(&p).unwrap_or(p)),
            test_analyse: std::env::var_os("SPIELWERK_TEST_ANALYSE")
                .map(PathBuf::from)
                .map(|p| std::fs::canonicalize(&p).unwrap_or(p)),
            test_steps: false,
        };
        // Scripts and checks: log in without the dialog (the password is not stored anywhere).
        if let Ok(v) = std::env::var("SPIELWERK_TEST_LOGIN")
            && let [server, email, password] = v.splitn(3, '|').collect::<Vec<_>>()[..]
        {
            lib.login.server = server.into();
            lib.login.email = email.into();
            lib.login.password = password.into();
            // checks never touch the keychain
            lib.login.remember = false;
            lib.submit_login();
        } else if lib.login.remember
            && lib.helper.is_some()
            && !lib.settings.server.is_empty()
            && !lib.settings.email.is_empty()
        {
            // stay signed in: the saved session, the dialog only if it has run out
            lib.login.open = false;
            lib.login.resuming = true;
            let req = json!({"op": "resume", "server": lib.settings.server, "email": lib.settings.email});
            lib.send(req, Pending::Resume);
        }
        if let Some((msg, err)) = relocate_note {
            lib.note(msg, err);
        }
        lib.refresh_local(ctx);
        lib
    }

    pub fn show_error(&mut self, e: String) {
        self.note(e, true);
    }

    /// Nothing loading (for screenshots).
    pub fn idle(&self) -> bool {
        self.local_rx.is_none()
            && !self.login.busy
            && !self.login.resuming
            && self.pending.is_empty()
            && self.choose_rx.is_none()
            && self.test_analyse.is_none()
            && self.test_share.is_none()
            && !self.runner.busy()
    }

    pub fn remember_last(&mut self, dir: &Path) {
        self.settings.last = Some(dir.to_path_buf());
        self.save_settings();
    }

    fn save_settings(&mut self) {
        if let Err(e) = self.settings.save(&self.settings_path) {
            self.note(format!("Einstellungen nicht gespeichert: {e}"), true);
        }
    }

    fn note(&mut self, s: String, err: bool) {
        self.message = Some((s, err, Instant::now()));
    }

    /// Calibrated games (newest first, without `except`): their camera may be taken over by a
    /// game from the same hall.
    pub fn calibrated_games(&self, except: &Path) -> Vec<PathBuf> {
        let mut v: Vec<&LocalGame> = self
            .local
            .iter()
            .filter(|g| g.dir != except && g.dir.join("calibration.json").is_file())
            .collect();
        v.sort_by(|a, b| b.date.cmp(&a.date));
        v.into_iter().map(|g| g.dir.clone()).collect()
    }

    /// Title of a local game for headers.
    pub fn game_title(&self, dir: &Path) -> String {
        self.local.iter().find(|g| g.dir == dir).map(title).unwrap_or_else(|| {
            dir.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default()
        })
    }

    /// The calibration screen was closed; finished: continue the analysis.
    pub fn calibration_closed(&mut self, ctx: &egui::Context, finished: bool) {
        if finished && self.runner.state == RunState::Calibrate {
            self.runner.last_step = None;
            self.check_status(ctx);
        }
        self.refresh_local(ctx);
    }

    /// The teams screen was closed; finished: continue the analysis (when it waited for the roles).
    pub fn teams_closed(&mut self, ctx: &egui::Context, finished: bool) {
        if finished && self.runner.state == RunState::Teams {
            self.runner.last_step = None;
            self.check_status(ctx);
        }
        self.refresh_local(ctx);
    }

    pub fn refresh_local(&mut self, ctx: &egui::Context) {
        let (tx, rx) = channel();
        let (hb, folders, ctx) = (self.hb.clone(), self.settings.folders(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(hb::local_games(&hb, &folders));
            ctx.request_repaint();
        });
        self.local_rx = Some(rx);
    }

    fn send(&mut self, req: Value, what: Pending) {
        let Some(h) = self.helper.as_mut() else {
            self.note(format!("Keine Verbindung zu hb: {}", self.helper_error), true);
            return;
        };
        match h.send(req) {
            Ok(id) => {
                self.pending.insert(id, what);
            }
            Err(e) => self.note(e, true),
        }
    }

    fn submit_login(&mut self) {
        self.login.error.clear();
        if self.login.server.trim().is_empty() || self.login.email.trim().is_empty() || self.login.password.is_empty() {
            self.login.error = "Server, E-Mail und Passwort angeben".into();
            return;
        }
        self.login.busy = true;
        let req = json!({"op": "login", "server": self.login.server.trim(), "email": self.login.email.trim(),
            "password": self.login.password, "remember": self.login.remember});
        self.send(req, Pending::Login);
    }

    /// Signed in (password or saved session): load games and teams.
    fn signed_in(&mut self, data: &Value) {
        self.logged_in = true;
        self.login.open = false;
        self.tw_server = data["server"].as_str().unwrap_or_default().to_string();
        self.send(json!({"op": "games"}), Pending::Games);
        self.send(json!({"op": "teams"}), Pending::Teams);
    }

    fn logout(&mut self) {
        self.send(json!({"op": "logout"}), Pending::Login);
        self.logged_in = false;
        self.tw_games.clear();
        self.tw_teams.clear();
        self.login.password.clear();
        self.login.open = true;
    }

    /// Background work: helper answers, local list, runner, file choosers. Called every frame,
    /// also while a game is open.
    pub fn tick(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.local_rx
            && let Ok(r) = rx.try_recv()
        {
            self.local_rx = None;
            match r {
                Ok(v) => {
                    self.local = v;
                    self.local_error.clear();
                    if let Some(dir) = std::env::var_os("SPIELWERK_TEST_OPEN")
                        && self.open_request.is_none()
                        && self.settings.last.as_deref() != Some(Path::new(&dir))
                    {
                        self.open_request = Some(PathBuf::from(dir));
                    }
                    if !self.test_steps {
                        self.test_steps = true;
                        let canon = |p: &str| std::fs::canonicalize(p).unwrap_or_else(|_| PathBuf::from(p));
                        if let Ok(d) = std::env::var("SPIELWERK_TEST_STEPS") {
                            self.expanded.insert(canon(&d));
                        }
                        if let Ok(v) = std::env::var("SPIELWERK_TEST_DISCARD")
                            && let Some((d, step)) = v.split_once('|')
                        {
                            let dir = canon(d);
                            self.expanded.insert(dir.clone());
                            self.act(ctx, Action::Discard(dir, step.into(), step.into()));
                        }
                    }
                    if let Some(dir) = self.test_analyse.take() {
                        match self.local.iter().find(|g| g.dir == dir).cloned() {
                            Some(g) => self.start_analysis(ctx, &g),
                            None => self.note(format!("Spiel nicht in der Liste: {}", dir.display()), true),
                        }
                    }
                }
                Err(e) => self.local_error = e,
            }
        }
        let replies: Vec<Reply> = self
            .helper
            .as_ref()
            .map(|h| h.replies.try_iter().collect())
            .unwrap_or_default();
        for r in replies {
            self.on_reply(ctx, r);
        }
        if let Some((rx, what)) = &self.choose_rx
            && let Ok(choice) = rx.try_recv()
        {
            let what = what.clone();
            self.choose_rx = None;
            if let Some(p) = choice {
                self.on_chosen(ctx, what, p);
            }
        }
        self.tick_runner(ctx);
    }

    fn on_reply(&mut self, ctx: &egui::Context, r: Reply) {
        if r.progress.is_some() {
            let n = r.progress.unwrap_or(0);
            let analysis = match self.pending.get(&r.id) {
                Some(Pending::AnalysisUpload(dir)) => {
                    let total = r.data.as_i64().unwrap_or(0);
                    let txt = if total > 0 {
                        format!("Analyse wird abgelegt: {} von {}", mb(n), mb(total))
                    } else {
                        format!("Analyse wird abgelegt: {}", mb(n))
                    };
                    Some((dir.clone(), txt))
                }
                Some(Pending::AnalysisDownload { dir, .. }) => {
                    Some((dir.clone(), format!("Analyse wird geladen: {}", mb(n))))
                }
                _ => None,
            };
            if let Some((dir, txt)) = analysis {
                self.downloads.insert(dir, txt.clone());
                self.message = Some((txt, false, Instant::now()));
                return;
            }
            if let Some(Pending::Download { total, dir }) = self.pending.get(&r.id) {
                let n = r.progress.unwrap_or(0);
                let txt = match total {
                    Some(t) if *t > 0 => format!("Video wird geladen: {} von {}", mb(n), mb(*t)),
                    _ => format!("Video wird geladen: {}", mb(n)),
                };
                self.downloads.insert(dir.clone(), txt.clone());
                self.message = Some((txt, false, Instant::now()));
            }
            return;
        }
        let Some(what) = self.pending.remove(&r.id) else { return };
        if r.expired && !matches!(what, Pending::Login | Pending::Resume) {
            self.logged_in = false;
            self.login.open = true;
            self.login.error = "Sitzung abgelaufen, bitte erneut anmelden".into();
        }
        match what {
            Pending::Login => {
                self.login.busy = false;
                self.login.password.clear();
                if r.ok && !r.data.is_null() {
                    self.settings.server = self.login.server.trim().to_string();
                    self.settings.email = self.login.email.trim().to_string();
                    self.settings.remember = Some(self.login.remember);
                    self.save_settings();
                    if self.login.remember && r.data["remembered"] == json!(false) {
                        self.note(
                            "Anmeldung kann auf diesem System nicht gespeichert werden".into(),
                            false,
                        );
                    }
                    self.signed_in(&r.data);
                } else if !r.error.is_empty() {
                    self.login.error = r.error;
                }
            }
            Pending::Resume => {
                self.login.resuming = false;
                if r.ok && !r.data.is_null() {
                    self.signed_in(&r.data);
                } else if r.expired {
                    // run out or nothing saved: the dialog, server and e-mail filled in
                    self.login.open = true;
                    self.login.error = r.error;
                } else {
                    // server unreachable: the saved session stays for the next start
                    self.note(format!("TeamWERK nicht erreichbar: {}", r.error), true);
                }
            }
            Pending::Games => {
                if r.ok {
                    self.season = r.data["season"].as_str().unwrap_or_default().to_string();
                    self.tw_games = serde_json::from_value(r.data["games"].clone()).unwrap_or_default();
                    self.tw_error.clear();
                } else {
                    self.tw_error = r.error;
                }
            }
            Pending::Teams => {
                if r.ok {
                    self.tw_teams = serde_json::from_value(r.data).unwrap_or_default();
                }
            }
            Pending::Import => {
                let Some(d) = self.import.as_mut() else { return };
                d.busy = false;
                if !r.ok {
                    d.error = r.error;
                    return;
                }
                let dir = PathBuf::from(r.data["dir"].as_str().unwrap_or_default());
                let has_report = r.data["has_report"].as_bool().unwrap_or(false);
                let notes: Vec<String> = serde_json::from_value(r.data["notes"].clone()).unwrap_or_default();
                let videos: Vec<TwVideo> = serde_json::from_value(r.data["videos"].clone()).unwrap_or_default();
                d.result = Some((dir, has_report, notes, videos));
                self.refresh_local(ctx);
            }
            Pending::Download { dir, .. } => {
                self.downloads.remove(&dir);
                if r.ok {
                    self.download_errors.remove(&dir);
                    self.note("Video geladen".into(), false);
                } else {
                    self.download_errors.insert(dir, r.error.clone());
                    self.note(format!("Video laden fehlgeschlagen: {}", r.error), true);
                }
                self.refresh_local(ctx);
            }
            Pending::Videos(dir) => {
                let Some(d) = self.import.as_mut() else { return };
                d.busy = false;
                if r.ok {
                    let videos: Vec<TwVideo> = serde_json::from_value(r.data).unwrap_or_default();
                    d.result = Some((dir, false, vec![], videos));
                } else {
                    d.error = r.error;
                }
            }
            Pending::New => {
                let Some(d) = self.new_game.as_mut() else { return };
                d.busy = false;
                if r.ok {
                    self.new_game = None;
                    self.note("Spiel angelegt".into(), false);
                    self.refresh_local(ctx);
                } else {
                    d.error = r.error;
                }
            }
            Pending::SetVideo => {
                if r.ok {
                    self.note("Video gesetzt".into(), false);
                } else {
                    self.note(r.error, true);
                }
                self.refresh_local(ctx);
            }
            Pending::ShareStatus => {
                let Some(d) = self.share.as_mut() else { return };
                d.busy = false;
                if r.ok {
                    let st: ShareStatus = serde_json::from_value(r.data).unwrap_or_default();
                    if st.video_id > 0 {
                        d.video = st.video_id;
                    }
                    d.status = Some(st);
                    d.error.clear();
                } else {
                    d.error = r.error;
                }
            }
            Pending::AnalysisUpload(dir) => {
                self.downloads.remove(&dir);
                if r.ok {
                    self.note("Analyse in TeamWERK abgelegt".into(), false);
                } else {
                    self.note(format!("Analyse ablegen fehlgeschlagen: {}", r.error), true);
                }
                self.refresh_local(ctx);
            }
            Pending::AnalysisDownload { dir, then_video } => {
                self.downloads.remove(&dir);
                if !r.ok {
                    self.note(format!("Analyse laden fehlgeschlagen: {}", r.error), true);
                } else if let Some((vid, total)) = then_video {
                    self.start_download(dir, vid, total);
                    return;
                } else {
                    self.note("Analyse aus TeamWERK geladen".into(), false);
                }
                self.refresh_local(ctx);
            }
        }
    }

    /// Starts the download of a TeamWERK video into the game folder.
    /// Loads several TeamWERK videos as the parts of a game (change video-parts).
    fn start_download_parts(&mut self, dir: PathBuf, ids: Vec<i64>, total: Option<i64>) {
        self.download_errors.remove(&dir);
        self.downloads
            .insert(dir.clone(), format!("{} Videos werden geladen …", ids.len()));
        self.send(
            json!({"op": "download", "video_ids": ids, "dir": dir}),
            Pending::Download { total, dir },
        );
        self.note(format!("{} Videos werden nacheinander geladen …", ids.len()), false);
    }

    fn start_download(&mut self, dir: PathBuf, vid: i64, total: Option<i64>) {
        self.download_errors.remove(&dir);
        self.downloads.insert(dir.clone(), "Video wird geladen …".into());
        self.send(
            json!({"op": "download", "video_id": vid, "dir": dir}),
            Pending::Download { total, dir },
        );
        self.note("Video wird geladen …".into(), false);
    }

    /// Opens the share dialog of a game and asks hb for the state.
    fn open_share(&mut self, dir: PathBuf) {
        if !self.logged_in {
            self.login.open = true;
            self.note("Für die Analyse in TeamWERK anmelden".into(), true);
            return;
        }
        let title = self.local.iter().find(|g| g.dir == dir).map(title).unwrap_or_default();
        self.share = Some(ShareDialog {
            dir: dir.clone(),
            title,
            busy: true,
            error: String::new(),
            status: None,
            video: 0,
            confirm: None,
        });
        self.send(json!({"op": "analysis_status", "dir": dir}), Pending::ShareStatus);
    }

    fn share_dialog(&mut self, ctx: &egui::Context) {
        let Some(d) = self.share.as_mut() else { return };
        let mut close = false;
        let mut ask_video: Option<i64> = None;
        let mut go: Option<ShareGo> = None;
        egui::Modal::new(egui::Id::unique("share")).show(ctx, |ui| {
            ui.set_width(520.0);
            ui.label(RichText::new("ANALYSE IN TEAMWERK").font(theme::display(20.0)).color(INK));
            ui.label(RichText::new(&d.title).strong());
            ui.add_space(6.0);
            if d.busy {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("TeamWERK wird gefragt …");
                });
            }
            if !d.error.is_empty() {
                ui.colored_label(REVIEW, &d.error);
            }
            if let Some(st) = &d.status {
                if st.video_id == 0 && !st.candidates.is_empty() {
                    ui.label("Zu diesem Spiel gibt es mehrere Videos. Zu welchem gehört die Analyse?");
                    for v in &st.candidates {
                        let t = if v.title.is_empty() { format!("Video {}", v.id) } else { v.title.clone() };
                        let mut extra = v.duration_sec.map(duration).unwrap_or_default();
                        if let Some(at) = &v.analysis_at {
                            extra += &format!("  · Analyse vom {}", day(at));
                        }
                        ui.radio_value(&mut d.video, v.id, format!("{t}  {extra}"));
                    }
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if d.video > 0 && ui.button("Weiter").clicked() {
                            ask_video = Some(d.video);
                        }
                        if ui.button("Abbrechen").clicked() {
                            close = true;
                        }
                    });
                    return;
                }
                let same = st.remote.as_ref().is_some_and(|r| !r.sha256.is_empty() && r.sha256 == st.local_sha256);
                ui.label(RichText::new("Hier").strong());
                ui.label(if !st.ready {
                    "Analyse noch nicht fertig: Spielerwege und Szenen fehlen.".to_string()
                } else if st.synced.is_empty() {
                    "Analyse fertig, noch nicht in TeamWERK abgelegt.".to_string()
                } else if st.changed {
                    format!("Seit dem Abgleich am {} lokal geändert.", day(&st.synced))
                } else {
                    format!("Stand vom Abgleich am {}.", day(&st.synced))
                });
                ui.add_space(4.0);
                ui.label(RichText::new("TeamWERK").strong());
                if st.video_ids.len() > 1 {
                    ui.label(format!(
                        "Spiel aus {} Videos: die Analyse liegt am ersten und gilt für alle.",
                        st.video_ids.len()
                    ));
                }
                match &st.remote {
                    None => {
                        ui.label("Keine Analyse am Video abgelegt.");
                    }
                    Some(r) => {
                        let by = if r.uploaded_by_name.is_empty() { String::new() } else { format!(" von {}", r.uploaded_by_name) };
                        ui.label(format!(
                            "Analyse vom {}{by} ({}, VideoAnalyse {}).",
                            day(&r.uploaded_at),
                            mb(r.size_bytes),
                            r.spielwerk_version
                        ));
                        let state = if same && !st.changed {
                            ("Aktuell: hier und in TeamWERK dieselbe Analyse.", ACCENT)
                        } else if same {
                            ("Hier geändert; TeamWERK hat den Stand vor der Änderung.", REVIEW)
                        } else if !st.synced.is_empty() && r.uploaded_at > st.synced {
                            ("In TeamWERK neuer als hier.", REVIEW)
                        } else {
                            ("Hier und in TeamWERK verschiedene Analysen.", REVIEW)
                        };
                        ui.colored_label(state.1, state.0);
                    }
                }
                ui.add_space(8.0);
                match d.confirm {
                    Some(ShareGo::Upload) => {
                        let r = st.remote.clone().unwrap_or_default();
                        ui.colored_label(
                            REVIEW,
                            format!("Ersetzt die Analyse vom {} in TeamWERK für alle, die das Video sehen.", day(&r.uploaded_at)),
                        );
                        ui.horizontal(|ui| {
                            if ui.add(egui::Button::new(RichText::new("Ersetzen").strong())).clicked() {
                                go = Some(ShareGo::Upload);
                            }
                            if ui.button("Abbrechen").clicked() {
                                d.confirm = None;
                            }
                        });
                    }
                    Some(ShareGo::Download) => {
                        ui.colored_label(
                            REVIEW,
                            "Überschreibt die Analyse hier (Spielerwege, Szenen, Korrekturen). Zwischenergebnisse bleiben.",
                        );
                        ui.horizontal(|ui| {
                            if ui.add(egui::Button::new(RichText::new("Überschreiben").strong())).clicked() {
                                go = Some(ShareGo::Download);
                            }
                            if ui.button("Abbrechen").clicked() {
                                d.confirm = None;
                            }
                        });
                    }
                    None => {
                        ui.horizontal(|ui| {
                            let can_up = st.ready && !(same && !st.changed);
                            if can_up
                                && ui
                                    .add(egui::Button::new(RichText::new("In TeamWERK ablegen").strong()))
                                    .on_hover_text("Ohne Namen: Spielbericht und Aufstellung bleiben hier.")
                                    .clicked()
                            {
                                if st.remote.is_some() && !same {
                                    d.confirm = Some(ShareGo::Upload);
                                } else {
                                    go = Some(ShareGo::Upload);
                                }
                            }
                            if st.remote.is_some() && !same && ui.button("Aus TeamWERK laden").clicked() {
                                if st.ready {
                                    d.confirm = Some(ShareGo::Download);
                                } else {
                                    go = Some(ShareGo::Download);
                                }
                            }
                            if ui.button("Schließen").clicked() {
                                close = true;
                            }
                        });
                    }
                }
            } else if !d.busy && ui.button("Schließen").clicked() {
                close = true;
            }
        });
        if let Some(v) = ask_video {
            d.busy = true;
            d.status = None;
            let dir = d.dir.clone();
            self.send(
                json!({"op": "analysis_status", "dir": dir, "video_id": v}),
                Pending::ShareStatus,
            );
            return;
        }
        if let Some(g) = go {
            let (dir, vid) = (d.dir.clone(), d.video);
            let vids = d.status.as_ref().map(|s| s.video_ids.clone()).unwrap_or_default();
            self.share = None;
            match g {
                ShareGo::Upload => {
                    self.downloads.insert(dir.clone(), "Analyse wird gepackt …".into());
                    self.send(
                        json!({"op": "analysis_upload", "dir": dir, "video_id": vid, "video_ids": vids}),
                        Pending::AnalysisUpload(dir.clone()),
                    );
                }
                ShareGo::Download => {
                    self.downloads.insert(dir.clone(), "Analyse wird geladen …".into());
                    self.send(
                        json!({"op": "analysis_download", "dir": dir, "video_id": vid}),
                        Pending::AnalysisDownload {
                            dir: dir.clone(),
                            then_video: None,
                        },
                    );
                }
            }
            return;
        }
        if close {
            self.share = None;
        }
    }

    fn choose(&mut self, ctx: &egui::Context, what: ChooseFor) {
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        let folder = matches!(what, ChooseFor::Folder);
        let several = matches!(what, ChooseFor::New | ChooseFor::Missing(_));
        let prompt = match &what {
            ChooseFor::MissingPart(_, n) => format!("Video für Teil {n} wählen"),
            ChooseFor::New | ChooseFor::Missing(_) => "Video wählen (mehrere Dateien = Teile eines Spiels)".into(),
            _ => "Video wählen".into(),
        };
        std::thread::spawn(move || {
            let r = if folder {
                hb::choose_folder("Ordner mit Spielen wählen")
            } else if several {
                hb::choose_files(&prompt)
            } else {
                hb::choose_file(&prompt)
            };
            let _ = tx.send(r);
            ctx.request_repaint();
        });
        self.choose_rx = Some((rx, what));
    }

    fn on_chosen(&mut self, ctx: &egui::Context, what: ChooseFor, p: String) {
        match what {
            ChooseFor::Import => {
                if let Some(d) = self.import.as_mut() {
                    d.local_video = p;
                }
            }
            ChooseFor::New => {
                if let Some(d) = self.new_game.as_mut() {
                    let vs = chosen_files(&p);
                    if vs.len() > 1 {
                        d.video.clear();
                        d.videos = vs;
                    } else {
                        d.video = vs.into_iter().next().unwrap_or_default();
                        d.videos.clear();
                    }
                }
            }
            ChooseFor::Missing(dir) => {
                let vs = chosen_files(&p);
                if vs.len() > 1 {
                    self.parts_dialog = Some(PartsDialog { dir, videos: vs });
                } else if let Some(v) = vs.first() {
                    self.set_video(&dir, v);
                }
            }
            ChooseFor::MissingPart(dir, n) => {
                self.send(
                    json!({"op": "set_video", "dir": dir, "video": p.trim(), "part": n}),
                    Pending::SetVideo,
                );
            }
            ChooseFor::Folder => self.add_folder(ctx, PathBuf::from(p)),
        }
    }

    fn set_video(&mut self, dir: &Path, video: &str) {
        self.send(
            json!({"op": "set_video", "dir": dir, "video": video.trim()}),
            Pending::SetVideo,
        );
    }

    fn add_folder(&mut self, ctx: &egui::Context, f: PathBuf) {
        let f = std::fs::canonicalize(&f).unwrap_or(f);
        if !f.is_dir() {
            self.note(format!("Kein Ordner: {}", f.display()), true);
            return;
        }
        if !self.settings.extra_folders.contains(&f) {
            self.settings.extra_folders.push(f);
            self.save_settings();
        }
        self.refresh_local(ctx);
    }

    // ------------------------------------------------------------ analysis

    fn start_analysis(&mut self, ctx: &egui::Context, g: &LocalGame) {
        if self.runner.busy() {
            self.note("Es läuft schon eine Analyse".into(), true);
            return;
        }
        self.runner = Runner::new();
        self.runner.dir = Some(g.dir.clone());
        self.runner.title = title(g);
        self.check_status(ctx);
    }

    fn check_status(&mut self, ctx: &egui::Context) {
        let Some(dir) = self.runner.dir.clone() else { return };
        if self.runner.job.is_none() {
            self.runner.state = RunState::Checking;
        }
        let (tx, rx) = channel();
        let (hb, ctx) = (self.hb.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(hb::status(&hb, &dir));
            ctx.request_repaint();
        });
        self.runner.status_rx = Some(rx);
        self.runner.polled = Instant::now();
    }

    fn tick_runner(&mut self, ctx: &egui::Context) {
        let mut lines = vec![];
        if let Some(job) = &self.runner.job {
            lines.extend(job.rx.try_iter());
        }
        for l in lines {
            // progress lines move the bar (frames done of all), they are not shown
            if let Some(p) = hb_rundir::parse_progress(&l) {
                if !self.runner.measured {
                    // the speed counts from here
                    self.runner.measured = true;
                    self.runner.p0 = p;
                    self.runner.step_started = Instant::now();
                }
                self.runner.progress = p;
                continue;
            }
            self.runner.tail.push(l);
        }
        // a status answer
        if let Some(rx) = &self.runner.status_rx
            && let Ok(r) = rx.try_recv()
        {
            self.runner.status_rx = None;
            match r {
                Err(e) => {
                    if self.runner.job.is_none() {
                        self.runner.state = RunState::Failed(e);
                    }
                }
                Ok(st) if self.runner.job.is_some() => {
                    // progress while a step runs
                    if let (Some(n), Some(s)) = (&st.next, &self.runner.step) {
                        if n.name == s.name {
                            if !self.runner.measured {
                                self.runner.progress = n.progress;
                            }
                        } else if s.name == "track" && n.name == "detect" {
                            // `hb step track` goes on with detect in the same process (pipeline):
                            // follow detect from here, else the bar stops at the estimate's 97 %
                            let n = n.clone();
                            self.runner.tail.push(format!("▶ {}", n.label));
                            self.runner.progress = n.progress;
                            self.runner.p0 = n.progress;
                            self.runner.measured = false;
                            self.runner.step_started = Instant::now();
                            self.runner.step_est = n.estimate_s;
                            self.runner.upcoming.retain(|u| u.0 != n.label);
                            self.runner.step = Some(n);
                        }
                    }
                }
                Ok(st) => self.next_step(ctx, st),
            }
        }
        // the running step
        let exit = self.runner.job.as_mut().and_then(|j| j.poll());
        if let Some(res) = exit {
            self.runner.job = None;
            let tail = self.runner.tail.lines.iter().rev().find(|l| !l.is_empty()).cloned();
            match res {
                Ok(()) if self.runner.pause_after => {
                    self.runner.pause_after = false;
                    let label = self.runner.step.as_ref().map(|s| s.label.clone()).unwrap_or_default();
                    self.runner.tail.push(format!("■ angehalten nach {label}"));
                    self.runner.state = RunState::Paused(label);
                }
                Ok(()) => self.check_status(ctx),
                Err(e) => {
                    // a step that stops for input (teams.json) ends with an error: look again
                    self.runner.state = RunState::Failed(match tail {
                        Some(t) => format!("{e}: {t}"),
                        None => e,
                    });
                    self.check_status_after_failure(ctx);
                }
            }
            self.refresh_local(ctx);
        }
        if self.runner.job.is_some() {
            if self.runner.status_rx.is_none() && self.runner.polled.elapsed() > Duration::from_secs(3) {
                self.check_status(ctx);
            }
            ctx.request_repaint_after(Duration::from_millis(500));
        }
    }

    fn check_status_after_failure(&mut self, ctx: &egui::Context) {
        let Some(dir) = self.runner.dir.clone() else { return };
        if let Ok(st) = hb::status(&self.hb, &dir)
            && let Some(n) = &st.next
            && n.kind == "datei"
        {
            if n.name == "teams" {
                self.runner.state = RunState::Teams;
                self.teams_request = Some(dir);
            } else {
                self.runner.state = RunState::Input(n.hint.clone(), n.open.clone());
            }
            self.runner.step = Some(n.clone());
        }
        let _ = ctx;
    }

    fn next_step(&mut self, ctx: &egui::Context, st: Status) {
        let Some(next) = st.next.clone() else {
            self.runner.state = if st.state == "video_fehlt" {
                RunState::Failed("Video fehlt".into())
            } else {
                RunState::Done
            };
            self.runner.step = None;
            self.refresh_local(ctx);
            return;
        };
        if st.state == "video_fehlt" {
            self.runner.state = RunState::Failed("Video fehlt".into());
            return;
        }
        if next.name == "teams" {
            self.runner.state = RunState::Teams;
            self.teams_request = self.runner.dir.clone();
            self.runner.step = Some(next);
            return;
        }
        if next.kind == "datei" {
            self.runner.state = RunState::Input(next.hint.clone(), next.open.clone());
            self.runner.step = Some(next);
            return;
        }
        // the field points, or the scoreboard that is set in the same screen
        if next.name == "annotate" || (next.name == "scoreboard" && next.kind == "fenster") {
            self.runner.state = RunState::Calibrate;
            self.calib_request = self.runner.dir.as_ref().map(|d| next.dir(d));
            self.runner.step = Some(next);
            return;
        }
        if self.runner.last_step.as_deref() == Some(next.name.as_str()) {
            self.runner.state = RunState::Failed(format!("„{}“ hat sein Ergebnis nicht geschrieben", next.label));
            return;
        }
        let Some(dir) = self.runner.dir.clone() else { return };
        let dir = next.dir(&dir);
        // through `hb step`: it remembers the state of the inputs, so later changes are seen
        match Job::start(&self.hb, &hb::step_args(&dir, &next.name), ctx.clone()) {
            Ok(j) => {
                self.runner.tail.push(format!("▶ {}", next.label));
                self.runner.job = Some(j);
                self.runner.progress = next.progress;
                self.runner.measured = false;
                self.runner.last_step = Some(next.name.clone());
                self.runner.step_started = Instant::now();
                self.runner.step_est = next.estimate_s;
                self.runner.p0 = next.progress;
                self.runner.upcoming = st
                    .steps
                    .iter()
                    .skip_while(|s| s.name != next.name)
                    .skip(1)
                    .filter(|s| s.estimate_s > 0.0)
                    .map(|s| (s.label.clone(), s.estimate_s))
                    .collect();
                self.runner.step = Some(next);
                self.runner.state = RunState::Running;
                self.runner.polled = Instant::now();
            }
            Err(e) => self.runner.state = RunState::Failed(e),
        }
    }

    /// What the calibration screen is opened for: the field points or only the scoreboard.
    fn calib_label(&self) -> String {
        match &self.runner.step {
            Some(s) if s.name == "scoreboard" => "Anzeigetafel setzen".into(),
            Some(s) if !s.run.is_empty() => s.label.clone(),
            _ => "Spielfeld vermessen".into(),
        }
    }

    fn cancel_analysis(&mut self, ctx: &egui::Context) {
        if let Some(mut j) = self.runner.job.take() {
            j.kill();
        }
        self.runner.state = RunState::Failed("abgebrochen".into());
        self.refresh_local(ctx);
    }

    /// Short line for the header of an open game.
    pub fn runner_line(&self) -> Option<String> {
        if !self.runner.busy() {
            return None;
        }
        let s = self.runner.step.as_ref().map(|s| s.label.clone()).unwrap_or_default();
        let pause = if self.runner.pause_after {
            " (hält danach an)"
        } else {
            ""
        };
        let Some(f) = self.forecast() else {
            return Some(format!("Analyse: {s}{pause}"));
        };
        Some(format!(
            "Analyse: {s} {:.0} % · gesamt noch {}{pause}",
            100.0 * f.progress,
            eta(f.total)
        ))
    }

    /// Forecast of the running step: progress and remaining time from the real progress when
    /// the step reports one (detection), else from the estimate and the time it has run.
    fn forecast(&self) -> Option<Forecast> {
        if self.runner.state != RunState::Running {
            return None;
        }
        let r = &self.runner;
        let elapsed = r.step_started.elapsed().as_secs_f64();
        let rest: f64 = r.upcoming.iter().map(|u| u.1).sum();
        let done_part = r.progress - r.p0;
        if done_part > 0.005 && elapsed > 10.0 {
            // measured speed of this run
            let rem = (1.0 - r.progress) * elapsed / done_part;
            return Some(Forecast {
                progress: r.progress,
                step: rem,
                total: rem + rest,
                over: false,
                measured: true,
            });
        }
        if r.step_est <= 0.0 {
            return None;
        }
        let frac = (elapsed / r.step_est).min(0.97);
        let over = elapsed > r.step_est;
        let rem = (r.step_est - elapsed).max(0.0);
        Some(Forecast {
            progress: r.p0 + (1.0 - r.p0) * frac,
            step: rem,
            total: rem + rest,
            over,
            measured: false,
        })
    }

    // ------------------------------------------------------------ UI

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        egui::Panel::top("lib_header")
            .exact_size(48.0)
            .frame(egui::Frame::NONE.fill(INK).inner_margin(egui::Margin::symmetric(16, 0)))
            .show(ui, |ui| self.header(ui));
        if self.runner.dir.is_some() && self.runner.state != RunState::Idle {
            egui::Panel::bottom("lib_runner")
                .frame(
                    egui::Frame::NONE
                        .fill(WHITE)
                        .inner_margin(egui::Margin::symmetric(16, 10)),
                )
                .show(ui, |ui| self.runner_panel(ui, &ctx));
        }
        egui::CentralPanel::no_frame().show(ui, |ui| {
            egui::Frame::NONE
                .fill(PAPER)
                .inner_margin(egui::Margin::symmetric(24, 16))
                .show(ui, |ui| {
                    ui.set_min_size(ui.available_size());
                    self.list(ui, &ctx);
                });
        });
        self.dialogs(&ctx);
    }

    fn header(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_centered(|ui| {
            ui.label(
                RichText::new("TEAMWERK-VIDEOANALYSE")
                    .font(theme::display(22.0))
                    .color(WHITE),
            );
            ui.add_space(16.0);
            ui.label(RichText::new("Spiele").size(14.0).color(egui::Color32::from_gray(170)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.logged_in {
                    if ui.button("Abmelden").clicked() {
                        self.logout();
                    }
                    ui.label(
                        RichText::new(format!("TeamWERK · {} · {}", self.settings.email, self.tw_server))
                            .size(12.0)
                            .color(egui::Color32::from_gray(200)),
                    );
                } else if self.login.resuming {
                    ui.spinner();
                    ui.label(
                        RichText::new("TeamWERK: Anmeldung …")
                            .size(12.0)
                            .color(egui::Color32::from_gray(200)),
                    );
                } else if ui.button("Bei TeamWERK anmelden").clicked() {
                    self.login.open = true;
                }
            });
        });
    }

    fn list(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if self.logged_in
            && !self.tw_games.is_empty()
            && let Some(dir) = self.test_videos.take()
        {
            match self
                .local
                .iter()
                .find(|g| g.dir == dir)
                .and_then(|g| g.teamwerk.clone())
            {
                Some(tw) => self.load_video(dir, tw.game_id),
                None => self.test_videos = Some(dir),
            }
        }
        if self.logged_in
            && !self.tw_games.is_empty()
            && let Some(dir) = self.test_share.take()
        {
            if self.local.iter().any(|g| g.dir == dir) {
                self.open_share(dir);
            } else {
                self.test_share = Some(dir);
            }
        }
        ui.horizontal(|ui| {
            ui.label(RichText::new("SPIELE").font(theme::display(20.0)).color(INK));
            ui.add_space(12.0);
            if ui.button("+ Neues Spiel").clicked() {
                self.new_game = Some(NewDialog {
                    team_name: String::new(),
                    home: String::new(),
                    guest: String::new(),
                    date: today(),
                    half: "30".into(),
                    video: String::new(),
                    videos: Vec::new(),
                    team: None,
                    side: "heim".into(),
                    busy: false,
                    error: String::new(),
                });
            }
            if ui.button("Ordner hinzufügen").clicked() {
                if crate::hb::CAN_CHOOSE {
                    self.choose(ctx, ChooseFor::Folder);
                } else {
                    self.folder_input = Some(String::new());
                }
            }
            if ui.button("Aktualisieren").clicked() {
                self.refresh_local(ctx);
                if self.logged_in {
                    self.send(json!({"op": "games"}), Pending::Games);
                }
            }
            if let Some((m, err, at)) = &self.message
                && at.elapsed() < Duration::from_secs(8)
            {
                ui.add_space(12.0);
                ui.label(RichText::new(m).color(if *err { REVIEW } else { MUTED }));
            }
        });
        ui.label(
            RichText::new(format!(
                "Spiele-Ordner: {}{}",
                self.settings.games_folder().display(),
                if self.settings.extra_folders.is_empty() {
                    String::new()
                } else {
                    format!(" · weitere: {}", self.settings.extra_folders.len())
                }
            ))
            .size(11.0)
            .color(MUTED),
        );
        if !self.local_error.is_empty() {
            ui.colored_label(REVIEW, &self.local_error);
        }
        ui.add_space(8.0);
        let loaded: Vec<(String, i64)> = self
            .local
            .iter()
            .filter_map(|g| g.teamwerk.as_ref().map(|t| (t.server.clone(), t.game_id)))
            .collect();
        // only games that took place: later ones have no video yet (today counts); also local
        // ones (e.g. loaded early), their folders stay
        let today = today();
        let hidden = self.local.iter().filter(|g| !played(&g.date, &today)).count();
        let mut rows: Vec<Row> = self
            .local
            .iter()
            .filter(|g| played(&g.date, &today))
            .cloned()
            .map(|mut g| {
                // a loaded game shows the videos the server has for it
                let tw = g.teamwerk.as_ref().and_then(|t| {
                    self.tw_games
                        .iter()
                        .find(|w| w.id == t.game_id && same_server(&t.server, &self.tw_server))
                });
                g.server_videos = tw.map(|w| (w.videos, w.videos_ready));
                g.server_analyses = tw.map_or(0, |w| w.analyses);
                Row::Local(Box::new(g))
            })
            .collect();
        if self.logged_in {
            for g in self.tw_games.iter().filter(|g| played(&g.date, &today)) {
                if !loaded
                    .iter()
                    .any(|(s, id)| *id == g.id && same_server(s, &self.tw_server))
                {
                    rows.push(Row::TeamWerk(g.clone()));
                }
            }
        }
        let (col, asc) = self.sort;
        rows.sort_by(|a, b| {
            let o = a.key(col).cmp(&b.key(col)).then_with(|| b.date().cmp(a.date()));
            if asc { o } else { o.reverse() }
        });
        self.header_row(ui);
        let mut action = None;
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            if rows.is_empty() {
                ui.label(RichText::new("Noch keine Spiele. Bei TeamWERK anmelden, ein neues Spiel anlegen oder einen Ordner hinzufügen.").color(MUTED));
            }
            if hidden > 0 {
                ui.label(
                    RichText::new(format!(
                        "{hidden} lokale(s) Spiel(e) in der Zukunft ausgeblendet (die Ordner bleiben erhalten)."
                    ))
                    .size(11.0)
                    .color(MUTED),
                );
            }
            for row in &rows {
                if let Some(a) = self.row(ui, row) {
                    action = Some(a);
                }
                if let Row::Local(g) = row
                    && self.expanded.contains(&g.dir)
                    && let Some(a) = self.steps_panel(ui, g)
                {
                    action = Some(a);
                }
            }
            if self.logged_in && !self.tw_error.is_empty() {
                ui.colored_label(REVIEW, format!("TeamWERK: {}", self.tw_error));
            }
        });
        if let Some(a) = action {
            self.act(ctx, a);
        }
    }

    /// Column titles; a click sorts by the column, a second click turns the order round.
    fn header_row(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.add_space(14.0);
            for (col, title, w) in COLS {
                let w = if w == 0.0 { 120.0 } else { w };
                let active = self.sort.0 == col;
                let resp = sort_header(ui, title, w, active, self.sort.1);
                if resp.clicked() {
                    // dates and results start newest/highest first, text A–Z
                    let first_asc = !matches!(col, Col::Date | Col::Score | Col::Videos);
                    self.sort = if active { (col, !self.sort.1) } else { (col, first_asc) };
                }
            }
        });
        ui.add_space(4.0);
    }

    fn row(&self, ui: &mut egui::Ui, row: &Row) -> Option<Action> {
        let mut out = None;
        egui::Frame::NONE
            .fill(WHITE)
            .stroke(egui::Stroke::new(1.0, LINE))
            .corner_radius(6.0)
            .inner_margin(egui::Margin::symmetric(14, 10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    // left-aligned like the column titles
                    let cell = |ui: &mut egui::Ui, w: f32, t: RichText| {
                        ui.allocate_ui_with_layout(
                            vec2(w, 20.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.set_width(w);
                                ui.add(egui::Label::new(t).truncate());
                            },
                        );
                    };
                    cell(ui, COLS[0].2, RichText::new(row.date()).color(MUTED));
                    cell(ui, COLS[1].2, RichText::new(row.team()).strong().color(INK));
                    cell(ui, COLS[2].2, RichText::new(row.matchup()).strong().color(INK));
                    cell(ui, COLS[3].2, RichText::new(row.score()).strong().color(INK));
                    let (vtext, vcol, vtip) = match row.server_videos() {
                        None => (String::new(), MUTED, String::new()),
                        Some((n, _)) if n < 0 => ("?".into(), MUTED, "Videos aus TeamWERK nicht lesbar".into()),
                        Some((0, _)) => (
                            "keins".into(),
                            MUTED,
                            "Auf dem Server liegt kein Video zu diesem Spiel.".into(),
                        ),
                        Some((n, ready)) => (
                            if n == 1 {
                                "1 Video".into()
                            } else {
                                format!("{n} Videos")
                            },
                            if ready > 0 { ACCENT } else { MUTED },
                            if ready == n {
                                "Auf dem Server, zum Laden bereit".into()
                            } else {
                                format!("Auf dem Server; {ready} von {n} zum Laden bereit, die übrigen in Bearbeitung")
                            },
                        ),
                    };
                    let r = ui
                        .allocate_ui_with_layout(
                            vec2(COLS[4].2, 20.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.set_width(COLS[4].2);
                                ui.label(RichText::new(vtext).strong().color(vcol));
                                let n = row.server_analyses();
                                if n > 0 {
                                    ui.label(RichText::new("Analyse").size(11.0).color(ACCENT)).on_hover_text(
                                        if n == 1 {
                                            "In TeamWERK liegt eine Analyse der VideoAnalyse zu diesem Spiel.".to_string()
                                        } else {
                                            format!("In TeamWERK liegen {n} Analysen der VideoAnalyse zu diesem Spiel (je Video eine).")
                                        },
                                    );
                                }
                            },
                        )
                        .response;
                    if !vtip.is_empty() {
                        r.on_hover_text(vtip);
                    }
                    let origin = row.origin();
                    ui.allocate_ui_with_layout(
                        vec2(COLS[5].2, 20.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.set_width(COLS[5].2);
                            chip(ui, origin, if origin == "LOKAL" { LINE } else { ACCENT });
                        },
                    );
                    let state = row.state();
                    let state_col = match row {
                        Row::Local(g) => match g.status.as_ref().map(|s| s.state.as_str()) {
                            Some("fertig") => ACCENT,
                            Some("video_fehlt") | Some("veraltet") | None => REVIEW,
                            _ => MUTED,
                        },
                        Row::TeamWerk(_) => MUTED,
                    };
                    // a running or failed video download is the state that matters
                    let dl = match row {
                        Row::Local(g) => self
                            .downloads
                            .get(&g.dir)
                            .map(|t| (t.clone(), MUTED, None))
                            .or_else(|| {
                                self.download_errors
                                    .get(&g.dir)
                                    .filter(|_| g.status.as_ref().is_some_and(|s| s.state == "video_fehlt"))
                                    .map(|e| ("Video laden fehlgeschlagen".to_string(), REVIEW, Some(e.clone())))
                            }),
                        Row::TeamWerk(_) => None,
                    };
                    let (state, state_col) = match &dl {
                        Some((t, c, _)) => (t.clone(), *c),
                        None => (state, state_col),
                    };
                    let r = ui.label(RichText::new(state).color(state_col));
                    let r = match dl.and_then(|d| d.2) {
                        Some(e) => r.on_hover_text(e),
                        None => r,
                    };
                    if let Row::Local(g) = row
                        && let Some(st) = &g.status
                    {
                        r.on_hover_ui(|ui| steps_tooltip(ui, st));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| match row {
                        Row::Local(g) => {
                            let st = g.status.as_ref().map(|s| s.state.as_str()).unwrap_or("");
                            if self.downloads.contains_key(&g.dir) {
                                ui.spinner();
                            } else if st == "video_fehlt" {
                                if ui.button("Video wählen").on_hover_text("lokale Videodatei").clicked() {
                                    out = Some(Action::ChooseVideo(g.dir.clone()));
                                }
                                if let Some(tw) = &g.teamwerk {
                                    let label = if self.download_errors.contains_key(&g.dir) {
                                        "Erneut laden"
                                    } else {
                                        "Video laden"
                                    };
                                    if ui
                                        .add(egui::Button::new(RichText::new(label).strong()))
                                        .on_hover_text("Video aus TeamWERK laden")
                                        .clicked()
                                    {
                                        out = Some(Action::LoadVideo(g.dir.clone(), tw.game_id));
                                    }
                                }
                            } else if !st.is_empty() {
                                if ui.add(egui::Button::new(RichText::new("Öffnen").strong())).clicked() {
                                    out = Some(Action::Open(g.dir.clone()));
                                }
                                let open = self.expanded.contains(&g.dir);
                                if ui
                                    .selectable_label(open, "Schritte")
                                    .on_hover_text("Stand je Schritt; Schritte verwerfen und neu rechnen")
                                    .clicked()
                                {
                                    out = Some(Action::ToggleSteps(g.dir.clone()));
                                }
                                let running = self.runner.busy() && self.runner.dir.as_ref() == Some(&g.dir);
                                if st != "fertig" && !running && ui.button("Analysieren").clicked() {
                                    out = Some(Action::Analyse(g.clone()));
                                }
                                // only where there is something to exchange: a finished analysis or
                                // one that was put to or loaded from TeamWERK before
                                let shared = g.teamwerk.as_ref().is_some_and(|t| !t.analysis_synced.is_empty());
                                // not analysed here, but TeamWERK has one: load it instead of computing
                                let fetch = st != "fertig" && !shared && g.server_analyses > 0;
                                if g.teamwerk.is_some() && (st == "fertig" || shared || fetch) && !running {
                                    let b = if fetch {
                                        ui.add(egui::Button::new(RichText::new("Analyse laden").strong()))
                                            .on_hover_text("Die Analyse aus TeamWERK laden: nichts muss neu gerechnet werden.")
                                    } else {
                                        ui.button("TeamWERK").on_hover_text(share_hint(g))
                                    };
                                    if b.clicked() {
                                        out = Some(Action::Share(g.dir.clone()));
                                    }
                                }
                            }
                        }
                        Row::TeamWerk(g) => {
                            if ui.button("Laden").clicked() {
                                out = Some(Action::Import(g.clone()));
                            }
                        }
                    });
                });
            });
        ui.add_space(6.0);
        out
    }

    /// The steps of a game below its row: state per step, discard.
    fn steps_panel(&self, ui: &mut egui::Ui, g: &LocalGame) -> Option<Action> {
        let st = g.status.as_ref()?;
        let mut out = None;
        let running = self.runner.dir.as_ref() == Some(&g.dir)
            && matches!(
                self.runner.state,
                RunState::Running | RunState::Checking | RunState::Calibrate
            );
        egui::Frame::NONE
            .fill(egui::Color32::from_gray(248))
            .stroke(egui::Stroke::new(1.0, LINE))
            .corner_radius(6.0)
            .inner_margin(egui::Margin {
                left: 40,
                right: 14,
                top: 6,
                bottom: 8,
            })
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                if st.remaining_s > 0.0 {
                    ui.label(
                        RichText::new(format!("Noch zu rechnen: {}", eta(st.remaining_s)))
                            .strong()
                            .color(INK),
                    )
                    .on_hover_text(
                        "Schätzung aus den Laufzeiten auf diesem Rechner (wird mit jedem Lauf angepasst); „grob“ = noch nicht gemessen. Handarbeit nicht eingerechnet.",
                    );
                }
                for s in &st.steps {
                    ui.horizontal(|ui| {
                        let (col, state) = if s.stale {
                            (REVIEW, "veraltet")
                        } else if s.done {
                            (ACCENT, "erledigt")
                        } else if s.skip {
                            (MUTED, "übersprungen")
                        } else if s.kind == "fenster" || s.kind == "datei" {
                            (REVIEW, "Eingabe nötig")
                        } else if s.progress > 0.0 {
                            (INK, "teilweise")
                        } else {
                            (MUTED, "offen")
                        };
                        step_mark(ui, s);
                        let left = egui::Layout::left_to_right(egui::Align::Center);
                        ui.allocate_ui_with_layout(vec2(240.0, 18.0), left, |ui| {
                            ui.set_width(240.0);
                            let r = ui.add(egui::Label::new(RichText::new(&s.label).color(INK)).truncate());
                            if !s.about.is_empty() {
                                r.on_hover_text(&s.about);
                            }
                        });
                        let mut txt = state.to_string();
                        if s.progress > 0.0 && !s.done {
                            txt = format!("{:.0} %", 100.0 * s.progress);
                        }
                        if !s.why.is_empty() && (s.stale || s.skip || !s.done) {
                            txt += &format!(" – {}", s.why);
                        }
                        if s.estimate_s > 0.0 {
                            txt += &format!(" · {}{}", eta(s.estimate_s), if s.learned { "" } else { " (grob)" });
                        } else if s.done && s.took_s > 0.0 {
                            txt += &format!(" · dauerte {}", eta(s.took_s).trim_start_matches("ca. "));
                        }
                        ui.allocate_ui_with_layout(vec2(420.0, 18.0), left, |ui| {
                            ui.set_width(420.0);
                            ui.add(egui::Label::new(RichText::new(txt).size(12.0).color(col)).truncate());
                        });
                        // colour groups: check or change the roles later
                        if s.name == "players" && g.dir.join("teams.json").is_file() {
                            let b = ui.add_enabled(
                                !running,
                                egui::Button::new(RichText::new("Farbgruppen …").size(12.0)),
                            );
                            let b = if running {
                                b.on_disabled_hover_text("Während die Analyse dieses Spiels läuft nicht möglich")
                            } else {
                                b.on_hover_text("Rollen der Trikotfarben prüfen oder ändern (geänderte Rollen machen die Spieler veraltet)")
                            };
                            if b.clicked() {
                                out = Some(Action::Teams(g.dir.clone()));
                            }
                        }
                        // optional steps (long, not needed for the rest): switch on or off
                        if s.optional && !(s.skip && !s.why.starts_with("optional")) {
                            let on = s.skip;
                            let (text, tip) = if on {
                                (
                                    "Einschalten",
                                    "Läuft dann mit der Analyse. Dauert lange: bei „Torecken schätzen“ ab etwa einer halben Stunde für ein Spiel, je nach Mac.",
                                )
                            } else {
                                (
                                    "Ausschalten",
                                    "Das Ergebnis wandert in den Ordner „verworfen“; was darauf aufbaut, wird ohne es neu gerechnet.",
                                )
                            };
                            let b = ui.add_enabled(!running, egui::Button::new(RichText::new(text).size(12.0)));
                            let b = if running {
                                b.on_disabled_hover_text("Während die Analyse dieses Spiels läuft nicht möglich")
                            } else {
                                b.on_hover_text(tip)
                            };
                            if b.clicked() {
                                out = Some(Action::Optional(g.dir.clone(), s.name.clone(), on));
                            }
                        }
                        // discard: only for real graph steps with something to discard
                        let can = (s.done || s.stale || s.progress > 0.0) && s.kind != "datei";
                        if can {
                            let b =
                                ui.add_enabled(!running, egui::Button::new(RichText::new("Verwerfen …").size(12.0)));
                            let b = if running {
                                b.on_disabled_hover_text("Während die Analyse dieses Spiels läuft nicht möglich")
                            } else {
                                b.on_hover_text("Diesen Schritt und alle darauf aufbauenden verwerfen und neu rechnen")
                            };
                            if b.clicked() {
                                out = Some(Action::Discard(g.dir.clone(), s.name.clone(), s.label.clone()));
                            }
                        }
                    });
                }
                if g.discarded_bytes > 0 {
                    ui.label(
                        RichText::new(format!(
                            "Verworfenes im Ordner „verworfen“: {} (von Hand löschen oder zurückholen)",
                            mb(g.discarded_bytes)
                        ))
                        .size(11.0)
                        .color(MUTED),
                    );
                }
            });
        ui.add_space(6.0);
        out
    }

    fn discard_dialog(&mut self, ctx: &egui::Context) {
        let Some(d) = self.discard.as_mut() else { return };
        let mut close = false;
        let mut go: Option<bool> = None; // Some(analyse afterwards)
        let label_of = |st: &Option<Status>, name: &str| -> String {
            st.as_ref()
                .and_then(|s| s.steps.iter().find(|x| x.name == name).map(|x| x.label.clone()))
                .unwrap_or_else(|| name.to_string())
        };
        let status = self
            .local
            .iter()
            .find(|g| g.dir == d.dir)
            .and_then(|g| g.status.clone());
        egui::Modal::new(egui::Id::unique("discard")).show(ctx, |ui| {
            ui.set_width(520.0);
            ui.label(RichText::new("SCHRITT VERWERFEN").font(theme::display(20.0)).color(INK));
            ui.label(RichText::new(format!("{} · {}", d.title, d.label)).strong());
            ui.add_space(6.0);
            match &d.plan {
                Err(e) => {
                    ui.colored_label(REVIEW, e);
                }
                Ok(p) => {
                    ui.label("Verworfen und neu gerechnet werden:");
                    ui.label(
                        RichText::new(p.steps.iter().map(|s| label_of(&status, s)).collect::<Vec<_>>().join(" · "))
                            .color(INK),
                    );
                    ui.add_space(4.0);
                    if p.files.is_empty() {
                        ui.label(RichText::new("Keine Dateien vorhanden.").color(MUTED));
                    } else {
                        ui.label(RichText::new(format!("Dateien ({}):", mb(p.bytes))).size(12.0).color(MUTED));
                        egui::ScrollArea::vertical().max_height(160.0).show(ui, |ui| {
                            for f in &p.files {
                                ui.label(RichText::new(format!("{}  {}", f.path, mb(f.bytes))).monospace().size(11.0));
                            }
                        });
                    }
                    if !p.hand.is_empty() {
                        ui.add_space(4.0);
                        let names: Vec<&str> = p.hand.iter().map(|f| f.path.as_str()).collect();
                        ui.checkbox(&mut d.hand, format!("Handarbeit auch verwerfen ({})", names.join(", ")))
                            .on_hover_text(
                                "Ohne Haken bleiben Feldpunkte, Farbgruppen und Korrekturen erhalten und werden beim Neurechnen wieder benutzt.",
                            );
                    }
                    ui.checkbox(&mut d.delete, "Endgültig löschen (sonst in den Ordner „verworfen“ im Spiel)");
                }
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if d.plan.is_ok() {
                    if ui.add(egui::Button::new(RichText::new("Verwerfen und analysieren").strong())).clicked() {
                        go = Some(true);
                    }
                    if ui.button("Nur verwerfen").clicked() {
                        go = Some(false);
                    }
                }
                if ui.button("Abbrechen").clicked() {
                    close = true;
                }
            });
        });
        if let Some(analyse) = go {
            let (dir, step, hand, delete) = (d.dir.clone(), d.step.clone(), d.hand, d.delete);
            self.discard = None;
            match hb::reset(&self.hb, &dir, &step, false, hand, delete) {
                Ok(r) => {
                    let into = if r.into.is_empty() {
                        String::new()
                    } else {
                        format!(" (nach {})", r.into)
                    };
                    self.note(format!("Verworfen: {} Schritt(e){into}", r.steps.len()), false);
                    if analyse {
                        // fresh status, then the analysis continues at the first open step
                        if let Ok(st) = hb::status(&self.hb, &dir)
                            && let Some(g) = self.local.iter().find(|g| g.dir == dir).cloned()
                        {
                            let mut g = g;
                            g.status = Some(st);
                            self.start_analysis(ctx, &g);
                        }
                    }
                }
                Err(e) => self.note(format!("Verwerfen fehlgeschlagen: {e}"), true),
            }
            self.refresh_local(ctx);
        } else if close {
            self.discard = None;
        }
    }

    /// Video dialog of an existing TeamWERK game: list its videos, then download one.
    fn load_video(&mut self, dir: PathBuf, game_id: i64) {
        if !self.logged_in {
            self.login.open = true;
            self.note("Zum Laden des Videos bei TeamWERK anmelden".into(), true);
            return;
        }
        let game = self.tw_games.iter().find(|g| g.id == game_id).cloned();
        let Some(game) = game.or_else(|| {
            // a game of an earlier season: only id and names are needed here
            let g = self.local.iter().find(|g| g.dir == dir)?;
            serde_json::from_value(json!({"id": game_id, "date": g.date, "home": g.home, "guest": g.guest})).ok()
        }) else {
            return;
        };
        self.import = Some(ImportDialog {
            half: "30".into(),
            game,
            busy: true,
            error: String::new(),
            result: None,
            local_video: String::new(),
            retry: true,
            video_sort: (VCol::Title, true),
            picked: Vec::new(),
        });
        self.send(json!({"op": "videos", "game_id": game_id}), Pending::Videos(dir));
    }

    fn act(&mut self, ctx: &egui::Context, a: Action) {
        match a {
            Action::Open(dir) => self.open_request = Some(dir),
            Action::Analyse(g) => self.start_analysis(ctx, &g),
            Action::ChooseVideo(dir) => {
                if crate::hb::CAN_CHOOSE {
                    // a game from several videos: only the missing part's file
                    let missing = hb_rundir::load(&dir)
                        .ok()
                        .and_then(|r| r.parts())
                        .and_then(|p| p.missing())
                        .map(|(n, _)| n);
                    match missing {
                        Some(n) => self.choose(ctx, ChooseFor::MissingPart(dir, n)),
                        None => self.choose(ctx, ChooseFor::Missing(dir)),
                    }
                } else {
                    self.note("Pfad mit `hb set-video --run <spiel> <video>` setzen".into(), true);
                }
            }
            Action::Import(g) => {
                self.import = Some(ImportDialog {
                    half: if g.half_minutes > 0 { g.half_minutes } else { 30 }.to_string(),
                    game: g,
                    busy: false,
                    error: String::new(),
                    result: None,
                    local_video: String::new(),
                    retry: false,
                    video_sort: (VCol::Title, true),
                    picked: Vec::new(),
                })
            }
            Action::LoadVideo(dir, game_id) => self.load_video(dir, game_id),
            Action::ToggleSteps(dir) => {
                if !self.expanded.remove(&dir) {
                    self.expanded.insert(dir);
                }
            }
            Action::Teams(dir) => {
                self.teams_request = Some(dir);
            }
            Action::Share(dir) => self.open_share(dir),
            Action::Optional(dir, step, on) => {
                match hb::set_optional(&self.hb, &dir, &step, on) {
                    Ok(()) if on => self.note("Eingeschaltet: läuft mit der nächsten Analyse".into(), false),
                    Ok(()) => self.note(
                        "Ausgeschaltet: die Szenen werden ohne das Ergebnis neu gerechnet".into(),
                        false,
                    ),
                    Err(e) => self.note(format!("Umschalten fehlgeschlagen: {e}"), true),
                }
                self.refresh_local(ctx);
            }
            Action::Discard(dir, step, label) => {
                let plan = hb::reset(&self.hb, &dir, &step, true, false, false);
                // the label as the list shows it (scripts only know the step name)
                let label = self
                    .local
                    .iter()
                    .find(|g| g.dir == dir)
                    .and_then(|g| g.status.as_ref())
                    .and_then(|st| st.steps.iter().find(|s| s.name == step))
                    .map(|s| s.label.clone())
                    .unwrap_or(label);
                let title = self.local.iter().find(|g| g.dir == dir).map(title).unwrap_or_default();
                self.discard = Some(DiscardDialog {
                    dir,
                    title,
                    step,
                    label,
                    plan,
                    hand: false,
                    delete: false,
                });
            }
        }
    }

    fn runner_panel(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let state = self.runner.state.clone();
        ui.horizontal(|ui| {
            ui.label(RichText::new("ANALYSE").font(theme::display(16.0)).color(INK));
            ui.label(RichText::new(&self.runner.title).strong());
            let step = self.runner.step.as_ref().map(|s| s.label.clone()).unwrap_or_default();
            match &state {
                RunState::Checking => {
                    ui.spinner();
                    ui.label("Stand wird geprüft …");
                }
                RunState::Running => {
                    ui.spinner();
                    ui.label(&step);
                    match self.forecast() {
                        Some(f) => {
                            ui.add(
                                egui::ProgressBar::new(f.progress as f32)
                                    .desired_width(220.0)
                                    .show_percentage(),
                            );
                            let txt = if f.over {
                                "dauert länger als geschätzt".to_string()
                            } else {
                                format!("noch {}", eta(f.step))
                            };
                            ui.label(RichText::new(txt).color(if f.over { REVIEW } else { INK }))
                                .on_hover_text(if f.measured {
                                    "hochgerechnet aus dem bisherigen Fortschritt dieses Laufs"
                                } else {
                                    "geschätzt aus früheren Laufzeiten; wird mit jedem Lauf genauer"
                                });
                            if f.total > f.step + 1.0 {
                                ui.label(RichText::new(format!("· gesamt noch {}", eta(f.total))).color(MUTED));
                            }
                        }
                        None if self.runner.progress > 0.0 => {
                            ui.add(
                                egui::ProgressBar::new(self.runner.progress as f32)
                                    .desired_width(220.0)
                                    .show_percentage(),
                            );
                        }
                        None => {}
                    }
                }
                RunState::Input(..) => {
                    ui.label(RichText::new(format!("Eingabe nötig: {step}")).color(REVIEW).strong());
                }
                RunState::Calibrate => {
                    ui.label(
                        RichText::new(format!("Eingabe nötig: {}", self.calib_label()))
                            .color(REVIEW)
                            .strong(),
                    );
                }
                RunState::Teams => {
                    ui.label(
                        RichText::new("Eingabe nötig: Farbgruppen zuordnen")
                            .color(REVIEW)
                            .strong(),
                    );
                }
                RunState::Paused(label) => {
                    ui.label(
                        RichText::new(format!(
                            "Angehalten nach „{label}“ – später mit „Fortsetzen“ oder „Analysieren“ weiter"
                        ))
                        .color(INK),
                    );
                }
                RunState::Failed(e) => {
                    ui.label(RichText::new(format!("Angehalten: {e}")).color(REVIEW));
                }
                RunState::Done => {
                    ui.label(RichText::new("fertig").color(ACCENT).strong());
                }
                RunState::Idle => {}
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| match &state {
                RunState::Running | RunState::Checking => {
                    if ui
                        .button("Abbrechen")
                        .on_hover_text(
                            "bricht den laufenden Schritt ab; die Erkennung setzt später an ihrem Fortschritt fort",
                        )
                        .clicked()
                    {
                        self.cancel_analysis(ctx);
                    }
                    if self.runner.pause_after {
                        if ui.button("Doch weiterlaufen").clicked() {
                            self.runner.pause_after = false;
                        }
                        ui.label(RichText::new("hält nach diesem Schritt an").color(REVIEW));
                    } else if ui
                        .add(egui::Button::new(
                            RichText::new("Nach diesem Schritt anhalten").strong(),
                        ))
                        .on_hover_text("Der laufende Schritt wird fertig gerechnet, dann hält die Analyse an.")
                        .clicked()
                    {
                        self.runner.pause_after = true;
                    }
                }
                RunState::Paused(_) => {
                    if ui.button("Schließen").clicked() {
                        self.runner = Runner::new();
                    }
                    if ui
                        .add(egui::Button::new(RichText::new("Fortsetzen").strong()))
                        .clicked()
                    {
                        self.runner.last_step = None;
                        self.check_status(ctx);
                    }
                }
                RunState::Input(_, files) => {
                    if ui.button("Weiter").clicked() {
                        self.runner.last_step = None;
                        self.check_status(ctx);
                    }
                    if ui.button("Dateien öffnen").clicked() {
                        for f in files {
                            hb::open_file(f);
                        }
                    }
                }
                RunState::Calibrate => {
                    if ui.button(self.calib_label()).clicked() {
                        let step = self.runner.step.clone();
                        self.calib_request = self
                            .runner
                            .dir
                            .as_ref()
                            .map(|d| step.as_ref().map_or(d.clone(), |s| s.dir(d)));
                    }
                }
                RunState::Teams => {
                    if ui.button("Farbgruppen zuordnen").clicked() {
                        self.teams_request = self.runner.dir.clone();
                    }
                }
                RunState::Failed(_) => {
                    if ui.button("Schließen").clicked() {
                        self.runner = Runner::new();
                    }
                    if ui.button("Erneut versuchen").clicked() {
                        self.runner.last_step = None;
                        self.check_status(ctx);
                    }
                }
                RunState::Done => {
                    if ui.button("Schließen").clicked() {
                        self.runner = Runner::new();
                    }
                }
                RunState::Idle => {}
            });
        });
        if let RunState::Input(hint, _) = &state {
            ui.label(RichText::new(hint).color(MUTED));
        }
        if state == RunState::Running && !self.runner.upcoming.is_empty() {
            let next: Vec<String> = self
                .runner
                .upcoming
                .iter()
                .map(|(l, e)| format!("{l} {}", eta(*e)))
                .collect();
            ui.label(
                RichText::new(format!("Danach: {}", next.join(" · ")))
                    .size(12.0)
                    .color(MUTED),
            );
        }
        for l in &self.runner.tail.lines {
            ui.label(RichText::new(l).monospace().size(11.0).color(MUTED));
        }
    }

    fn dialogs(&mut self, ctx: &egui::Context) {
        if let Some(m) = self.models.as_mut() {
            if let Some(msg) = m.show(ctx) {
                self.models = None;
                if !msg.is_empty() {
                    self.note(msg, false);
                }
            }
        } else if self.discard.is_some() {
            self.discard_dialog(ctx);
        } else if self.share.is_some() && self.logged_in {
            self.share_dialog(ctx);
        } else if self.login.open && !self.logged_in {
            self.login_dialog(ctx);
        } else if self.import.is_some() {
            self.import_dialog(ctx);
        } else if self.new_game.is_some() {
            self.new_dialog(ctx);
        } else if self.parts_dialog.is_some() {
            self.parts_dialog(ctx);
        } else if self.folder_input.is_some() {
            let mut close = false;
            let mut add = None;
            egui::Modal::new(egui::Id::unique("folder")).show(ctx, |ui| {
                ui.heading("Ordner hinzufügen");
                if let Some(f) = self.folder_input.as_mut() {
                    ui.add(
                        egui::TextEdit::singleline(f)
                            .hint_text("/pfad/zum/ordner")
                            .desired_width(360.0),
                    );
                    ui.horizontal(|ui| {
                        if ui.button("Hinzufügen").clicked() {
                            add = Some(PathBuf::from(f.trim()));
                        }
                        if ui.button("Abbrechen").clicked() {
                            close = true;
                        }
                    });
                }
            });
            if let Some(f) = add {
                self.folder_input = None;
                self.add_folder(ctx, f);
            } else if close {
                self.folder_input = None;
            }
        }
    }

    fn login_dialog(&mut self, ctx: &egui::Context) {
        let mut submit = false;
        let mut skip = false;
        egui::Modal::new(egui::Id::unique("login")).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.label(
                RichText::new("BEI TEAMWERK ANMELDEN")
                    .font(theme::display(20.0))
                    .color(INK),
            );
            ui.label(
                RichText::new(
                    "Spiele, Spielberichte, Kader und Videos aus TeamWERK laden. Das Passwort wird nie gespeichert.",
                )
                .size(12.0)
                .color(MUTED),
            );
            ui.add_space(8.0);
            let busy = self.login.busy;
            egui::Grid::new("login_grid")
                .num_columns(2)
                .spacing([8.0, 6.0])
                .show(ui, |ui| {
                    ui.label("Server");
                    ui.add_enabled(
                        !busy,
                        egui::TextEdit::singleline(&mut self.login.server)
                            .hint_text("https://teamwerk.example.org")
                            .desired_width(260.0),
                    );
                    ui.end_row();
                    ui.label("E-Mail");
                    ui.add_enabled(
                        !busy,
                        egui::TextEdit::singleline(&mut self.login.email).desired_width(260.0),
                    );
                    ui.end_row();
                    ui.label("Passwort");
                    let r = ui.add_enabled(
                        !busy,
                        egui::TextEdit::singleline(&mut self.login.password)
                            .password(true)
                            .desired_width(260.0),
                    );
                    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        submit = true;
                    }
                    ui.end_row();
                });
            ui.add_enabled(
                !busy,
                egui::Checkbox::new(&mut self.login.remember, "Angemeldet bleiben"),
            )
            .on_hover_text(
                "Die Sitzung (nicht das Passwort) liegt im Schlüsselbund des Systems. \
                     Sie gilt 7 Tage ab der letzten Nutzung; Abmelden löscht sie.",
            );
            if !self.login.error.is_empty() {
                ui.colored_label(REVIEW, &self.login.error);
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if busy {
                    ui.spinner();
                } else if ui.add(egui::Button::new(RichText::new("Anmelden").strong())).clicked() {
                    submit = true;
                }
                if ui.button("Ohne Anmeldung weiter").clicked() {
                    skip = true;
                }
            });
        });
        if submit && !self.login.busy {
            self.submit_login();
        }
        if skip {
            self.login.open = false;
            self.login.password.clear();
        }
    }

    fn import_dialog(&mut self, ctx: &egui::Context) {
        let mut close = false;
        let mut do_import = false;
        let mut download = None;
        let mut download_parts: Option<(PathBuf, Vec<i64>, Option<i64>)> = None;
        let mut use_local = None;
        let mut choose = false;
        let folder = self.settings.games_folder();
        let Some(d) = self.import.as_mut() else { return };
        egui::Modal::new(egui::Id::unique("import")).show(ctx, |ui| {
            ui.set_width(460.0);
            ui.label(
                RichText::new(if d.retry { "VIDEO LADEN" } else { "SPIEL LADEN" })
                    .font(theme::display(20.0))
                    .color(INK),
            );
            ui.label(RichText::new(format!("{} · {} – {}", d.game.date.clone(), d.game.home, d.game.guest)).strong());
            ui.add_space(6.0);
            match &d.result {
                None if d.retry => {
                    ui.horizontal(|ui| {
                        if d.busy {
                            ui.spinner();
                            ui.label("Videos des Spiels werden in TeamWERK gesucht …");
                        }
                    });
                    if !d.error.is_empty() {
                        ui.colored_label(REVIEW, &d.error);
                    }
                    if ui.button("Abbrechen").clicked() {
                        close = true;
                    }
                }
                None => {
                    ui.horizontal(|ui| {
                        ui.label("Halbzeit (Minuten)");
                        ui.add(egui::TextEdit::singleline(&mut d.half).desired_width(40.0));
                    });
                    ui.label(
                        RichText::new(format!(
                            "Spielbericht, Aufstellung und Spielverlauf werden nach {} geschrieben.",
                            folder.display()
                        ))
                        .size(12.0)
                        .color(MUTED),
                    );
                    if !d.error.is_empty() {
                        ui.colored_label(REVIEW, &d.error);
                    }
                    ui.horizontal(|ui| {
                        if d.busy {
                            ui.spinner();
                        } else if ui.add(egui::Button::new(RichText::new("Laden").strong())).clicked() {
                            do_import = true;
                        }
                        if ui.button("Abbrechen").clicked() {
                            close = true;
                        }
                    });
                }
                Some((dir, has_report, notes, videos)) => {
                    if !d.retry {
                        ui.label(if *has_report {
                            "Spielbericht geladen: Aufstellung und Spielverlauf."
                        } else {
                            "Kein Spielbericht: Aufstellung aus dem Kader, der Spielverlauf fehlt."
                        });
                    }
                    for n in notes {
                        ui.label(RichText::new(n).size(12.0).color(MUTED));
                    }
                    ui.add_space(6.0);
                    ui.label(RichText::new("Video").strong());
                    if videos.is_empty() {
                        ui.label(
                            RichText::new(
                                "In TeamWERK gibt es kein Video zu diesem Spiel (bei keiner der Mannschaften des Spiels, auch nicht am Spieltag ohne Zuordnung).",
                            )
                            .color(MUTED),
                        );
                    }
                    if !videos.is_empty() {
                        let (col, asc) = d.video_sort;
                        let mut order: Vec<&TwVideo> = videos.iter().collect();
                        order.sort_by(|a, b| {
                            let o = a.key(col).cmp(&b.key(col)).then(a.unlinked.cmp(&b.unlinked));
                            if asc { o } else { o.reverse() }
                        });
                        egui::Grid::new("videos").spacing(vec2(10.0, 6.0)).show(ui, |ui| {
                            for (c, title, w) in VCOLS {
                                let active = col == c;
                                let r = sort_header(ui, title, w, active, asc);
                                if r.clicked() {
                                    // text A–Z, upload, length and size newest/largest first
                                    let first_asc = matches!(c, VCol::Title | VCol::Team);
                                    d.video_sort = if active { (c, !asc) } else { (c, first_asc) };
                                }
                            }
                            ui.label("");
                            ui.label("TEIL").on_hover_text("mehrere ankreuzen: als Teile eines Spiels laden");
                            ui.end_row();
                            for v in order {
                                let title = if v.title.is_empty() { "Video" } else { &v.title };
                                ui.horizontal(|ui| {
                                    ui.set_width(VCOLS[0].2);
                                    ui.add(egui::Label::new(RichText::new(title).color(INK)).truncate());
                                    if v.unlinked {
                                        ui.label(RichText::new("ohne Zuordnung").size(11.0).color(REVIEW)).on_hover_text(
                                            "In TeamWERK ohne Spiel hochgeladen; gefunden über Mannschaft und Datum.",
                                        );
                                    }
                                    if let Some(at) = &v.analysis_at {
                                        ui.label(RichText::new("Analyse").size(11.0).color(ACCENT))
                                            .on_hover_text(format!("Analyse vom {}", day(at)));
                                    }
                                });
                                ui.label(RichText::new(&v.team_name).size(12.0).color(MUTED));
                                ui.label(RichText::new(created_short(&v.created_at)).size(12.0).color(MUTED));
                                ui.label(RichText::new(v.duration_sec.map(duration).unwrap_or_default()).size(12.0).color(MUTED));
                                ui.label(RichText::new(v.disk_bytes.map(mb).unwrap_or_default()).size(12.0).color(MUTED));
                                if v.status == "ready" {
                                    ui.horizontal(|ui| {
                                        if ui.button("Aus TeamWERK laden").clicked() {
                                            download = Some((dir.clone(), v.id, v.disk_bytes, false));
                                        }
                                        if let Some(at) = &v.analysis_at
                                            && ui
                                                .add(egui::Button::new(RichText::new("Mit Analyse laden").strong()))
                                                .on_hover_text(format!(
                                                    "Video und Analyse vom {}: nichts muss neu gerechnet werden.",
                                                    day(at)
                                                ))
                                                .clicked()
                                        {
                                            download = Some((dir.clone(), v.id, v.disk_bytes, true));
                                        }
                                    });
                                } else {
                                    ui.label(
                                        RichText::new(format!("noch nicht fertig ({})", v.status))
                                            .size(11.0)
                                            .color(MUTED),
                                    );
                                }
                                if v.status == "ready" {
                                    let mut on = d.picked.contains(&v.id);
                                    if ui.checkbox(&mut on, "").on_hover_text("als Teil des Spiels laden").changed() {
                                        if on {
                                            d.picked.push(v.id);
                                            parts_proposal(videos, &mut d.picked);
                                        } else {
                                            d.picked.retain(|&id| id != v.id);
                                        }
                                    }
                                } else {
                                    ui.label("");
                                }
                                ui.end_row();
                            }
                        });
                    }
                    if d.picked.len() > 1 {
                        ui.add_space(4.0);
                        ui.label(RichText::new("Als Teile eines Spiels, in dieser Reihenfolge:").strong());
                        parts_order(ui, &mut d.picked, |id| {
                            let v = videos.iter().find(|v| v.id == *id);
                            let t = v.map(|v| v.title.clone()).filter(|t| !t.is_empty()).unwrap_or(format!("Video {id}"));
                            let up = v.map(|v| format!("hochgeladen {}", created_short(&v.created_at))).unwrap_or_default();
                            (t, up)
                        });
                        if ui.add(egui::Button::new(RichText::new(format!("{} Videos als Teile laden", d.picked.len())).strong())).clicked() {
                            let total: i64 = d
                                .picked
                                .iter()
                                .filter_map(|id| videos.iter().find(|v| v.id == *id).and_then(|v| v.disk_bytes))
                                .sum();
                            download_parts = Some((dir.clone(), d.picked.clone(), (total > 0).then_some(total)));
                        }
                    } else if videos.iter().filter(|v| v.status == "ready").count() > 1 {
                        ui.label(
                            RichText::new("Zwei Halbzeiten oder abgebrochene Aufnahmen: unter TEIL alle ankreuzen und als Teile laden.")
                                .size(11.0)
                                .color(MUTED),
                        );
                    }
                    ui.label(
                        RichText::new(
                            "Das Video aus TeamWERK ist neu encodiert; das Original erkennt Rückennummern besser.",
                        )
                        .size(11.0)
                        .color(MUTED),
                    );
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut d.local_video)
                                .hint_text("Lokale Videodatei")
                                .desired_width(300.0),
                        );
                        if crate::hb::CAN_CHOOSE && ui.button("Wählen …").clicked() {
                            choose = true;
                        }
                        if !d.local_video.trim().is_empty() && ui.button("Übernehmen").clicked() {
                            use_local = Some((dir.clone(), d.local_video.clone()));
                        }
                    });
                    ui.add_space(6.0);
                    if ui.button("Später").clicked() {
                        close = true;
                    }
                }
            }
        });
        if do_import {
            let half: i64 = d.half.trim().parse().unwrap_or(0);
            if !(10..=45).contains(&half) {
                d.error = "Halbzeit zwischen 10 und 45 Minuten".into();
            } else {
                d.busy = true;
                d.error.clear();
                let id = d.game.id;
                self.send(
                    json!({"op": "import", "game_id": id, "folder": folder, "half_minutes": half}),
                    Pending::Import,
                );
            }
        }
        if choose {
            self.choose(ctx, ChooseFor::Import);
        }
        if let Some((dir, vid, total, with_analysis)) = download {
            if with_analysis {
                // the analysis first (small), then the video
                self.downloads.insert(dir.clone(), "Analyse wird geladen …".into());
                self.send(
                    json!({"op": "analysis_download", "dir": dir, "video_id": vid}),
                    Pending::AnalysisDownload {
                        dir: dir.clone(),
                        then_video: Some((vid, total)),
                    },
                );
            } else {
                self.start_download(dir, vid, total);
            }
            close = true;
        }
        if let Some((dir, ids, total)) = download_parts {
            self.start_download_parts(dir, ids, total);
            close = true;
        }
        if let Some((dir, v)) = use_local {
            self.set_video(&dir, &v);
            close = true;
        }
        if close {
            self.import = None;
            self.refresh_local(ctx);
        }
    }

    fn parts_dialog(&mut self, ctx: &egui::Context) {
        let (mut close, mut ok) = (false, false);
        let Some(d) = self.parts_dialog.as_mut() else { return };
        egui::Modal::new(egui::Id::unique("parts_order")).show(ctx, |ui| {
            ui.set_width(460.0);
            ui.label(RichText::new("TEILE DES SPIELS").font(theme::display(20.0)).color(INK));
            ui.label(
                RichText::new("Die Videos werden in dieser Reihenfolge aneinandergehängt.")
                    .size(12.0)
                    .color(MUTED),
            );
            ui.add_space(6.0);
            parts_order(ui, &mut d.videos, |p: &String| file_label(p));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        !d.videos.is_empty(),
                        egui::Button::new(RichText::new("Übernehmen").strong()),
                    )
                    .clicked()
                {
                    ok = true;
                }
                if ui.button("Abbrechen").clicked() {
                    close = true;
                }
            });
        });
        if ok {
            let d = self.parts_dialog.take().expect("dialog");
            self.send(
                json!({"op": "set_video", "dir": d.dir, "videos": d.videos}),
                Pending::SetVideo,
            );
        } else if close {
            self.parts_dialog = None;
        }
    }

    fn new_dialog(&mut self, ctx: &egui::Context) {
        let mut close = false;
        let mut create = false;
        let mut choose = false;
        let teams = self.tw_teams.clone();
        let logged_in = self.logged_in;
        let Some(d) = self.new_game.as_mut() else { return };
        egui::Modal::new(egui::Id::unique("new_game")).show(ctx, |ui| {
            ui.set_width(460.0);
            ui.label(RichText::new("NEUES SPIEL").font(theme::display(20.0)).color(INK));
            ui.label(
                RichText::new("Nur lokal, z. B. ein Trainingsspiel. In TeamWERK wird nichts angelegt.")
                    .size(12.0)
                    .color(MUTED),
            );
            ui.add_space(6.0);
            egui::Grid::new("new_grid")
                .num_columns(2)
                .spacing([8.0, 6.0])
                .show(ui, |ui| {
                    ui.label("Jugend");
                    ui.add(
                        egui::TextEdit::singleline(&mut d.team_name)
                            .hint_text("z. B. mB2")
                            .desired_width(80.0),
                    );
                    ui.end_row();
                    ui.label("Heim");
                    ui.add(egui::TextEdit::singleline(&mut d.home).desired_width(300.0));
                    ui.end_row();
                    ui.label("Gast");
                    ui.add(egui::TextEdit::singleline(&mut d.guest).desired_width(300.0));
                    ui.end_row();
                    ui.label("Datum");
                    ui.add(
                        egui::TextEdit::singleline(&mut d.date)
                            .hint_text("JJJJ-MM-TT")
                            .desired_width(100.0),
                    );
                    ui.end_row();
                    ui.label("Halbzeit (Min.)");
                    ui.add(egui::TextEdit::singleline(&mut d.half).desired_width(40.0));
                    ui.end_row();
                    ui.label("Video");
                    ui.horizontal(|ui| {
                        if d.videos.len() > 1 {
                            ui.label(format!("{} Teile", d.videos.len()));
                        } else {
                            ui.add(
                                egui::TextEdit::singleline(&mut d.video)
                                    .hint_text("optional")
                                    .desired_width(220.0),
                            );
                        }
                        if crate::hb::CAN_CHOOSE
                            && ui
                                .button("Wählen …")
                                .on_hover_text("mehrere Dateien = Teile eines Spiels")
                                .clicked()
                        {
                            choose = true;
                        }
                    });
                    ui.end_row();
                    if d.videos.len() > 1 {
                        ui.label("");
                        ui.vertical(|ui| parts_order(ui, &mut d.videos, |p: &String| file_label(p)));
                        ui.end_row();
                    }
                    if logged_in && !teams.is_empty() {
                        ui.label("Kader");
                        ui.horizontal(|ui| {
                            let name = |id: Option<i64>| match id.and_then(|i| teams.iter().find(|t| t.id == i)) {
                                Some(t) if !t.display_short.is_empty() => t.display_short.clone(),
                                Some(t) => t.name.clone(),
                                None => "keiner".into(),
                            };
                            let before = d.team;
                            egui::ComboBox::from_id_salt("kader")
                                .selected_text(name(d.team))
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(&mut d.team, None, "keiner");
                                    for t in &teams {
                                        ui.selectable_value(&mut d.team, Some(t.id), name(Some(t.id)));
                                    }
                                });
                            // a newly chosen squad proposes its age group and half length
                            if d.team != before
                                && let Some(t) = d.team.and_then(|i| teams.iter().find(|t| t.id == i))
                            {
                                d.team_name = t.display_short.clone();
                                if t.half_minutes > 0 {
                                    d.half = t.half_minutes.to_string();
                                }
                            }
                            if d.team.is_some() {
                                ui.selectable_value(&mut d.side, "heim".to_string(), "als Heim");
                                ui.selectable_value(&mut d.side, "gast".to_string(), "als Gast");
                            }
                        });
                        ui.end_row();
                    }
                });
            if !d.error.is_empty() {
                ui.colored_label(REVIEW, &d.error);
            }
            ui.horizontal(|ui| {
                if d.busy {
                    ui.spinner();
                } else if ui.add(egui::Button::new(RichText::new("Anlegen").strong())).clicked() {
                    create = true;
                }
                if ui.button("Abbrechen").clicked() {
                    close = true;
                }
            });
        });
        if choose {
            self.choose(ctx, ChooseFor::New);
            return;
        }
        if close {
            self.new_game = None;
            return;
        }
        if create {
            let half: i64 = d.half.trim().parse().unwrap_or(0);
            if !(10..=45).contains(&half) {
                d.error = "Halbzeit zwischen 10 und 45 Minuten".into();
                return;
            }
            d.busy = true;
            d.error.clear();
            let mut req = json!({"op": "new", "folder": self.settings.games_folder(), "home": d.home.trim(),
                "guest": d.guest.trim(), "date": d.date.trim(), "half_minutes": half, "video": d.video.trim(),
                "team": d.team_name.trim()});
            if let Some(t) = d.team {
                req["team_id"] = json!(t);
                req["side"] = json!(d.side);
            }
            if d.videos.len() > 1 {
                req["videos"] = json!(d.videos);
            }
            self.send(req, Pending::New);
        }
    }
}

enum Row {
    Local(Box<LocalGame>),
    TeamWerk(TwGame),
}

impl Row {
    fn date(&self) -> &str {
        match self {
            Row::Local(g) => &g.date,
            Row::TeamWerk(g) => &g.date,
        }
    }

    fn team(&self) -> &str {
        match self {
            Row::Local(g) => &g.team,
            Row::TeamWerk(g) => &g.team,
        }
    }

    fn matchup(&self) -> String {
        match self {
            Row::Local(g) if g.home.is_empty() => g.name.clone(),
            Row::Local(g) => format!("{} – {}", g.home, g.guest),
            Row::TeamWerk(g) => format!(
                "{} – {}{}{}",
                g.home,
                g.guest,
                if g.time.is_empty() {
                    String::new()
                } else {
                    format!(" · {}", g.time)
                },
                if g.training { " · Training" } else { "" }
            ),
        }
    }

    fn goals(&self) -> Option<(i64, i64)> {
        match self {
            Row::Local(g) => g.score_home.zip(g.score_guest),
            Row::TeamWerk(_) => None,
        }
    }

    fn score(&self) -> String {
        self.goals().map(|(h, a)| format!("{h}:{a}")).unwrap_or_default()
    }

    /// videos on the TeamWERK server (all, ready); None for games without TeamWERK
    fn server_videos(&self) -> Option<(i64, i64)> {
        match self {
            Row::Local(g) => g.server_videos,
            Row::TeamWerk(g) => Some((g.videos, g.videos_ready)),
        }
    }

    /// videos of the game with a VideoAnalyse analysis in TeamWERK
    fn server_analyses(&self) -> i64 {
        match self {
            Row::Local(g) => g.server_analyses,
            Row::TeamWerk(g) => g.analyses,
        }
    }

    fn origin(&self) -> &'static str {
        match self {
            Row::Local(g) if g.teamwerk.is_none() => "LOKAL",
            _ => "TEAMWERK",
        }
    }

    fn state(&self) -> String {
        match self {
            Row::Local(g) => g
                .status
                .as_ref()
                .map(|s| s.label.clone())
                .unwrap_or_else(|| g.error.clone()),
            Row::TeamWerk(_) => "nicht geladen".into(),
        }
    }

    /// Sort key of a column: text lower case; results by goal difference, then goals.
    fn key(&self, col: Col) -> (i64, i64, String) {
        match col {
            Col::Date => (0, 0, self.date().to_string()),
            Col::Team => (0, 0, self.team().to_lowercase()),
            Col::Match => (0, 0, self.matchup().to_lowercase()),
            Col::Score => match self.goals() {
                Some((h, a)) => (1, h - a, format!("{:04}", h + a)),
                None => (0, 0, String::new()),
            },
            Col::Videos => match self.server_videos() {
                Some((n, ready)) => (n, ready, String::new()),
                None => (-2, 0, String::new()),
            },
            Col::Origin => (0, 0, self.origin().into()),
            Col::State => (0, 0, self.state().to_lowercase()),
        }
    }
}

enum Action {
    Open(PathBuf),
    Analyse(Box<LocalGame>),
    ChooseVideo(PathBuf),
    Import(TwGame),
    /// video of a TeamWERK game (again): run, game id
    LoadVideo(PathBuf, i64),
    /// show or hide the steps of a game
    ToggleSteps(PathBuf),
    /// ask before discarding a step: run, step name, step label
    Discard(PathBuf, String, String),
    /// open the colour group screen of a game
    Teams(PathBuf),
    /// switch an optional step on or off: run, step name, on
    Optional(PathBuf, String, bool),
    /// the analysis of a game in TeamWERK: state, put it there, load it from there
    Share(PathBuf),
}

/// The steps of the analysis: done, skipped (with reason), open.
fn steps_tooltip(ui: &mut egui::Ui, st: &Status) {
    for s in &st.steps {
        let col = if s.stale {
            REVIEW
        } else if s.skip {
            MUTED
        } else {
            INK
        };
        let mut t = s.label.clone();
        if (s.skip || s.stale) && !s.why.is_empty() {
            t += &format!(" ({})", s.why);
        }
        ui.horizontal(|ui| {
            step_mark(ui, s);
            ui.label(RichText::new(t).color(col));
        });
    }
}

/// Forecast of the running analysis.
struct Forecast {
    progress: f64,
    step: f64,  // seconds left in the running step
    total: f64, // seconds left in all steps
    over: bool, // running longer than estimated
    measured: bool,
}

/// "ca. 40 s", "ca. 12 min", "ca. 1 h 05 min".
fn eta(s: f64) -> String {
    if s < 60.0 {
        format!("ca. {:.0} s", s.max(1.0))
    } else if s < 3600.0 {
        format!("ca. {:.0} min", s / 60.0)
    } else {
        format!("ca. {} h {:02} min", s as u64 / 3600, s as u64 % 3600 / 60)
    }
}

/// Question before discarding a step.
struct DiscardDialog {
    dir: PathBuf,
    title: String,
    step: String,
    label: String,
    plan: Result<Discard, String>,
    hand: bool,
    delete: bool,
}

/// State mark of a step, painted (the fonts have no check mark): filled dot done, ring open,
/// dash skipped, "!" stale.
fn step_mark(ui: &mut egui::Ui, s: &Step) {
    let (rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), egui::Sense::hover());
    let c = rect.center();
    let p = ui.painter();
    if s.stale {
        p.circle_filled(c, 6.5, REVIEW);
        p.text(
            c,
            egui::Align2::CENTER_CENTER,
            "!",
            egui::FontId::proportional(11.0),
            WHITE,
        );
    } else if s.done {
        p.circle_filled(c, 5.5, ACCENT);
    } else if s.skip {
        p.line_segment([c - vec2(5.0, 0.0), c + vec2(5.0, 0.0)], egui::Stroke::new(2.0, MUTED));
    } else {
        p.circle_stroke(
            c,
            5.0,
            egui::Stroke::new(1.5, if s.progress > 0.0 { INK } else { MUTED }),
        );
    }
}

/// Tooltip of the TeamWERK button of a game: the last exchange of its analysis.
fn share_hint(g: &LocalGame) -> String {
    match g.teamwerk.as_ref().filter(|t| !t.analysis_synced.is_empty()) {
        Some(t) => format!(
            "Analyse in TeamWERK: zuletzt abgeglichen am {}",
            day(&t.analysis_synced)
        ),
        None => "Analyse in TeamWERK ablegen oder von dort laden".into(),
    }
}

fn title(g: &LocalGame) -> String {
    if g.home.is_empty() {
        g.name.clone()
    } else {
        format!("{} – {}", g.home, g.guest)
    }
}

fn same_server(a: &str, b: &str) -> bool {
    a.trim_end_matches('/') == b.trim_end_matches('/')
}

fn chip(ui: &mut egui::Ui, text: &str, bg: egui::Color32) {
    let galley = ui.painter().layout_no_wrap(text.into(), theme::display(12.0), INK);
    let (r, _) = ui.allocate_exact_size(galley.size() + vec2(12.0, 6.0), egui::Sense::hover());
    ui.painter().rect_filled(r, 3.0, bg);
    ui.painter().galley(r.min + vec2(6.0, 3.0), galley, INK);
}

fn mb(b: i64) -> String {
    if b >= 1 << 30 {
        format!("{:.1} GB", b as f64 / (1u64 << 30) as f64)
    } else {
        format!("{:.0} MB", b as f64 / (1u64 << 20) as f64)
    }
}

/// A TeamWERK game dated today or earlier (dates as JJJJ-MM-TT; an unknown date is shown).
fn played(date: &str, today: &str) -> bool {
    let d = date.get(..10).unwrap_or(date);
    d.is_empty() || d <= today
}

/// Today as JJJJ-MM-TT (from the system clock, UTC).
fn today() -> String {
    let days = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() / 86_400)
        .unwrap_or(0) as i64;
    // civil from days (H. Hinnant)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn video_keys() {
        let v = |t: &str, c: &str, b: i64| TwVideo {
            id: 1,
            title: t.into(),
            status: "ready".into(),
            disk_bytes: Some(b),
            team_name: String::new(),
            created_at: c.into(),
            duration_sec: Some(3125),
            unlinked: false,
            analysis_at: None,
        };
        let (a, b) = (
            v("Spiel 1/2", "2026-09-20 18:03:11", 900),
            v("Spiel 2/2", "2026-09-20 19:10:00", 800),
        );
        assert!(a.key(VCol::Title) < b.key(VCol::Title));
        assert!(a.key(VCol::Created) < b.key(VCol::Created));
        assert!(b.key(VCol::Size) < a.key(VCol::Size));
        assert_eq!(created_short("2026-09-20T18:03:11Z"), "2026-09-20 18:03");
        assert_eq!(duration(3125), "52:05");
    }

    #[test]
    fn sort_keys() {
        let tw = |date: &str, team: &str| {
            Row::TeamWerk(TwGame {
                id: 1,
                date: date.into(),
                team: team.into(),
                half_minutes: 25,
                videos: 2,
                videos_ready: 1,
                analyses: 0,
                time: String::new(),
                home: "A".into(),
                guest: "B".into(),
                training: false,
            })
        };
        let (a, b) = (tw("2026-09-20", "mB2"), tw("2026-10-04", "mA1"));
        assert!(a.key(Col::Date) < b.key(Col::Date));
        assert!(b.key(Col::Team) < a.key(Col::Team));
        assert!(a.key(Col::Videos) > (1, 1, String::new()));
        // no result sorts below any result
        assert!(a.key(Col::Score) < (1, -5, String::new()));
    }

    #[test]
    fn dates() {
        assert!(played("2026-12-09", "2026-12-10"));
        assert!(played("2026-12-10", "2026-12-10"));
        assert!(played("2026-12-10T18:00", "2026-12-10"));
        assert!(!played("2026-12-11", "2026-12-10"));
        assert!(played("", "2026-12-10"));
        let t = today();
        assert_eq!(t.len(), 10);
        assert!(t.as_str() > "2025-01-01");
        assert!(same_server("https://a.example/", "https://a.example"));
    }
}
