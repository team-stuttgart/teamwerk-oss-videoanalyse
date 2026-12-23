//! TeamWERK-VideoAnalyse: viewer for a handball run (video, timeline, scenes from `scenes.json`).
// Windows: a GUI app, no console window of its own (debug builds keep it for the log)
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod analysis;
mod app;
mod board;
mod calib;
mod hb;
mod library;
mod migrate;
mod minimap;
mod model;
mod models;
mod overlay;
mod playlists;
mod settings;
mod shell;
mod shotchart;
mod statistics;
mod store;
mod teams;
mod theme;
mod timeline;
mod tracks;
mod video;
mod zonemap;

use std::path::PathBuf;

const USAGE: &str =
    "Aufruf: teamwerk-videoanalyse [--spiele <ordner>]… [--screenshot <png>]       Spieleliste (Anmeldung an TeamWERK)
       teamwerk-videoanalyse <run-dir> [--video <pfad>] [--at <sekunden>] [--player heim:8] [--statistik | --bericht kurz|wuerfe|spieler|matrix | --matrix | --wurfbild [--zone <zone>] | --erfassen | --playlists] [--screenshot <png>]

Beispiel: teamwerk-videoanalyse runs/leonberg-2026-09-20-h1 --video spiel.mp4 --at 182.65 --player heim:8
       teamwerk-videoanalyse --vermessen <run-dir> [--von <kalibrierter-run>]…   Spielfeld vermessen
       teamwerk-videoanalyse --farbgruppen <run-dir>                              Farbgruppen zuordnen

--spiele fügt einen Ordner mit Spielen hinzu (wird gemerkt). Einstellungen: Server und E-Mail, nie das Passwort
(„Angemeldet bleiben“: die Sitzung liegt im Schlüsselbund des Systems).

Tasten: Leertaste abspielen/anhalten · J/K vorige/nächste Szene · Pfeil links/rechts ±5 s
        B bestätigen · X verwerfen (nochmal: zurücknehmen) · N nächste offene Prüfszene · P Pausen überspringen
        1–9 Ecke der Torszene (wie Ziffernblock: 7 oben links, 3 unten rechts) · 0 Ecke löschen
        Umschalt+1/2/3 Ebenen Nummern/Spotlight/Laufweg
--keys spielt Tasten nach dem Laden ab (B, X, N, P, J, K, 0–9, Leerzeichen, < und > für ±5 s, ! @ # für die Ebenen), z. B. für Prüfskripte.";

struct Args {
    dir: Option<PathBuf>,
    video: Option<PathBuf>,
    folders: Vec<PathBuf>,
    calib: Option<PathBuf>,
    teams: Option<PathBuf>,
    refs: Vec<PathBuf>,
    opt: app::Options,
}

fn parse() -> Result<Args, String> {
    let mut args = std::env::args().skip(1);
    let (mut dir, mut video, mut opt, mut folders) = (None, None, app::Options::default(), vec![]);
    let (mut calib, mut teams, mut refs) = (None, None, vec![]);
    while let Some(a) = args.next() {
        let mut val = |name: &str| args.next().ok_or(format!("{name} braucht einen Wert"));
        match a.as_str() {
            "-h" | "--help" => return Err(String::new()),
            "--video" => video = Some(PathBuf::from(val("--video")?)),
            "--spiele" => folders.push(PathBuf::from(val("--spiele")?)),
            "--vermessen" => calib = Some(PathBuf::from(val("--vermessen")?)),
            "--farbgruppen" => teams = Some(PathBuf::from(val("--farbgruppen")?)),
            "--von" => refs.push(PathBuf::from(val("--von")?)),
            "--keys" => opt.keys = val("--keys")?,
            "--matrix" => opt.matrix = true,
            "--wurfbild" => opt.shots = true,
            "--erfassen" => (opt.shots, opt.capture) = (true, true),
            "--playlists" => opt.playlists = true,
            "--statistik" => opt.stats = true,
            "--bericht" => {
                let v = val("--bericht")?;
                opt.report = Some(
                    ["kurz", "wuerfe", "spieler", "matrix"]
                        .iter()
                        .position(|t| *t == v)
                        .ok_or(format!("--bericht: kurz, wuerfe, spieler oder matrix, nicht {v}"))?,
                );
            }
            "--cell" => opt.cell = Some(val("--cell")?),
            "--zone" => (opt.shots, opt.zone) = (true, Some(val("--zone")?)),
            "--player" => opt.player = Some(val("--player")?),
            "--select" => opt.select = Some(val("--select")?),
            "--screenshot" => opt.screenshot = Some(PathBuf::from(val("--screenshot")?)),
            "--at" => {
                let v = val("--at")?;
                opt.at = Some(v.parse().map_err(|_| format!("--at: keine Zahl: {v}"))?);
            }
            s if s.starts_with('-') => return Err(format!("Unbekannte Option {s}")),
            s if dir.is_none() => dir = Some(PathBuf::from(s)),
            s => return Err(format!("Überzähliges Argument {s}")),
        }
    }
    Ok(Args {
        dir,
        video,
        folders,
        calib,
        teams,
        refs,
        opt,
    })
}

/// The PATH for child processes: the viewer's folder (TeamWERK-VideoAnalyse.app brings ffmpeg and hb),
/// Homebrew, then the inherited PATH. Started from the Finder the PATH has neither; the
/// viewer forbids unsafe code (set_var), so every child gets it through `command`.
static PATH: std::sync::OnceLock<std::ffi::OsString> = std::sync::OnceLock::new();

fn child_path() -> std::ffi::OsString {
    let mut dirs: Vec<std::path::PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(d) = exe.parent()
    {
        dirs.push(d.to_path_buf());
    }
    dirs.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(std::path::PathBuf::from));
    dirs.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()));
    let mut out: Vec<std::path::PathBuf> = Vec::new();
    for d in dirs {
        if !out.contains(&d) {
            out.push(d);
        }
    }
    std::env::join_paths(out).unwrap_or_default()
}

/// A child process with the viewer's PATH (also used to find `program`).
pub fn command(program: impl AsRef<std::ffi::OsStr>) -> std::process::Command {
    let mut c = std::process::Command::new(program);
    c.env("PATH", PATH.get_or_init(child_path));
    // Windows: hb and ffmpeg are console programs; without this each would open a window
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        c.creation_flags(CREATE_NO_WINDOW);
    }
    c
}

fn main() {
    let args = match parse() {
        Ok(v) => v,
        Err(e) if e.is_empty() => {
            println!("{USAGE}");
            return;
        }
        Err(e) => {
            eprintln!("Fehler: {e}\n\n{USAGE}");
            std::process::exit(2);
        }
    };
    // With a run directory: open it directly (as before); without: the games list.
    let run = match &args.dir {
        Some(dir) => match model::Run::load(dir, args.video.clone()) {
            Ok(r) => Some(r),
            Err(e) => {
                eprintln!("Fehler: {e}");
                std::process::exit(1);
            }
        },
        None => None,
    };
    let native = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1360.0, 820.0])
            .with_title("TeamWERK-VideoAnalyse")
            .with_icon(app_icon()),
        ..Default::default()
    };
    let Args {
        folders,
        opt,
        calib,
        teams,
        refs,
        ..
    } = args;
    let calib_shell = match (calib, teams) {
        (_, Some(dir)) => match shell::Shell::teams(dir, opt.screenshot.clone()) {
            Ok(s) => Some(s),
            Err(e) => {
                eprintln!("Fehler: {e}");
                std::process::exit(1);
            }
        },
        (Some(dir), None) => match shell::Shell::calibration(dir, refs, opt.screenshot.clone()) {
            Ok(s) => Some(s),
            Err(e) => {
                eprintln!("Fehler: {e}");
                std::process::exit(1);
            }
        },
        (None, None) => None,
    };
    if let Err(e) = eframe::run_native(
        "TeamWERK-VideoAnalyse",
        native,
        Box::new(move |cc| {
            theme::install(&cc.egui_ctx);
            Ok(Box::new(match (calib_shell, run) {
                (Some(s), _) => s,
                (None, Some(run)) => shell::Shell::game(&cc.egui_ctx, run, opt),
                (None, None) => shell::Shell::library(&cc.egui_ctx, folders, opt.screenshot),
            }))
        }),
    ) {
        eprintln!("Fehler: {e}");
        std::process::exit(1);
    }
}

/// Window and Dock icon (assets/icon.png, embedded).
fn app_icon() -> egui::IconData {
    let img = image::load_from_memory(include_bytes!("../assets/icon.png"))
        .expect("icon.png")
        .into_rgba8();
    let (width, height) = img.dimensions();
    egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    }
}
