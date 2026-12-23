//! The window: games list or an open game. The games list keeps running in the background
//! (TeamWERK session, analysis) while a game is open.

use crate::app::{Options, SpielwerkApp};
use crate::calib::Calib;
use crate::library::Library;
use crate::model::Run;
use crate::teams::Teams;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

pub struct Shell {
    lib: Option<Library>,
    game: Option<Box<SpielwerkApp>>,
    calib: Option<Box<Calib>>,
    teams: Option<Box<Teams>>,
    /// Screenshot of the games list (scripted checks): path, frames waited, done.
    shot: Option<(PathBuf, u32, Arc<AtomicBool>, bool)>,
}

impl Shell {
    /// A run given on the command line: no games list.
    pub fn game(ctx: &egui::Context, run: Run, opt: Options) -> Shell {
        Shell {
            lib: None,
            game: Some(Box::new(SpielwerkApp::new(ctx, run, opt))),
            calib: None,
            teams: None,
            shot: None,
        }
    }

    pub fn library(ctx: &egui::Context, folders: Vec<PathBuf>, shot: Option<PathBuf>) -> Shell {
        Shell {
            lib: Some(Library::new(ctx, folders)),
            game: None,
            calib: None,
            teams: None,
            shot: shot.map(|p| (p, 0, Arc::new(AtomicBool::new(false)), false)),
        }
    }

    /// The calibration screen of one game (`--vermessen`, scripted checks); other calibrated
    /// games for the takeover come from `refs`.
    pub fn calibration(dir: PathBuf, refs: Vec<PathBuf>, shot: Option<PathBuf>) -> Result<Shell, String> {
        let title = dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        Ok(Shell {
            lib: None,
            game: None,
            calib: Some(Box::new(Calib::new(crate::hb::find_hb(), dir, refs, title)?)),
            teams: None,
            shot: shot.map(|p| (p, 0, Arc::new(AtomicBool::new(false)), false)),
        })
    }

    /// The colour group screen of one game (`--farbgruppen`, scripted checks).
    pub fn teams(dir: PathBuf, shot: Option<PathBuf>) -> Result<Shell, String> {
        let title = dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        Ok(Shell {
            lib: None,
            game: None,
            calib: None,
            teams: Some(Box::new(Teams::new(crate::hb::find_hb(), dir, title)?)),
            shot: shot.map(|p| (p, 0, Arc::new(AtomicBool::new(false)), false)),
        })
    }

    fn open_teams(&mut self, dir: PathBuf) {
        let Some(lib) = self.lib.as_mut() else { return };
        let title = lib.game_title(&dir);
        match Teams::new(lib.hb.clone(), dir, title) {
            Ok(t) => self.teams = Some(Box::new(t)),
            Err(e) => lib.show_error(e),
        }
    }

    fn open_calibration(&mut self, dir: PathBuf) {
        let Some(lib) = self.lib.as_mut() else { return };
        // a camera segment `cam<k>/` of a game from several parts (change video-parts): the
        // previous segment is the first reference
        let seg = crate::library::camera_segment(&dir);
        let (refs, title) = match &seg {
            Some(s) => {
                let mut refs = vec![s.prev_dir.clone()];
                refs.extend(s.others.iter().cloned());
                let more: Vec<PathBuf> = lib
                    .calibrated_games(&s.game)
                    .into_iter()
                    .filter(|r| !refs.contains(r))
                    .collect();
                refs.extend(more);
                (refs, format!("{} – Teil {}", lib.game_title(&s.game), s.first_part))
            }
            None => (lib.calibrated_games(&dir), lib.game_title(&dir)),
        };
        match Calib::new(lib.hb.clone(), dir, refs, title) {
            Ok(mut c) => {
                c.same_camera = seg.map(|s| (s.prev_dir, s.prev_part));
                self.calib = Some(Box::new(c))
            }
            Err(e) => lib.show_error(e),
        }
    }

    fn open(&mut self, ctx: &egui::Context, dir: PathBuf) {
        let Some(lib) = self.lib.as_mut() else { return };
        match Run::load(&dir, None) {
            Ok(run) => {
                // a scripted screenshot of the list moves to the opened game
                let opt = Options {
                    at: Some(30.0),
                    screenshot: self.shot.take().map(|(p, ..)| p),
                    ..Options::default()
                };
                let opt = if opt.screenshot.is_some() {
                    opt
                } else {
                    Options::default()
                };
                let mut app = SpielwerkApp::new(ctx, run, opt);
                app.from_library = true;
                self.game = Some(Box::new(app));
                lib.remember_last(&dir);
            }
            Err(e) => lib.show_error(e.to_string()),
        }
    }

    fn screenshot(&mut self, ctx: &egui::Context) {
        let ready = self.lib.as_ref().is_none_or(|l| l.idle())
            && self.calib.as_ref().is_none_or(|c| c.idle())
            && self.teams.as_ref().is_none_or(|t| t.idle());
        let Some((path, frames, done, requested)) = &mut self.shot else {
            return;
        };
        if done.load(Ordering::SeqCst) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        if *requested {
            return;
        }
        *frames += 1;
        ctx.request_repaint();
        if *frames < 30 || !ready && *frames < 20_000 {
            return;
        }
        *requested = true;
        let (path, done, c) = (path.clone(), done.clone(), ctx.clone());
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

impl eframe::App for Shell {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if let Some(lib) = self.lib.as_mut() {
            lib.tick(&ctx);
        }
        if let Some(c) = self.calib.as_mut() {
            c.ui(ui);
            if let Some(finished) = c.result {
                // remember the field points (and the camera solved in the screen) as done, so
                // later changes make the steps after them stale
                if finished {
                    let mut steps = vec!["annotate"];
                    if c.dir.join("calibration.json").exists() {
                        steps.push("solve");
                    }
                    if let Err(e) = crate::hb::mark_steps(&crate::hb::find_hb(), &c.dir, &steps) {
                        eprintln!("Stand merken: {e}");
                    }
                }
                self.calib = None;
                match self.lib.as_mut() {
                    Some(lib) => lib.calibration_closed(&ctx, finished),
                    None => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                }
            }
            self.screenshot(&ctx);
            return;
        }
        if let Some(t) = self.teams.as_mut() {
            t.ui(ui);
            if let Some(finished) = t.result {
                self.teams = None;
                match self.lib.as_mut() {
                    Some(lib) => lib.teams_closed(&ctx, finished),
                    None => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                }
            }
            self.screenshot(&ctx);
            return;
        }
        if let Some(dir) = self.lib.as_mut().and_then(|l| l.teams_request.take()) {
            self.open_teams(dir);
            return;
        }
        if let Some(dir) = self.lib.as_mut().and_then(|l| l.calib_request.take()) {
            self.open_calibration(dir);
            return;
        }
        if let Some(game) = self.game.as_mut() {
            game.status_line = self.lib.as_ref().and_then(|l| l.runner_line());
            game.ui(ui, frame);
            if game.back {
                self.game = None;
                if let Some(lib) = self.lib.as_mut() {
                    lib.refresh_local(&ctx);
                }
            }
            return;
        }
        if let Some(lib) = self.lib.as_mut() {
            lib.ui(ui);
            if let Some(dir) = lib.open_request.take() {
                self.open(&ctx, dir);
            }
        }
        self.screenshot(&ctx);
    }
}
