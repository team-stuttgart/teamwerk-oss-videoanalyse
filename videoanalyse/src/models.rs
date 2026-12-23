//! First start: the recognition models are missing. Asks before loading them (3.7 GB, SAM
//! License) and runs `hb setup` with its progress; viewing and loading analyses from TeamWERK
//! work without them.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::mpsc::{Receiver, channel};

use eframe::egui::{self, RichText};

use crate::theme::{self, INK, MUTED, REVIEW};

const SAM_LICENSE: &str = "https://github.com/facebookresearch/sam3/blob/main/LICENSE";

enum Msg {
    Line(String),
    Done(Result<(), String>),
}

pub struct Dialog {
    hb: PathBuf,
    /// another model folder (checks)
    dir: Option<PathBuf>,
    bytes: i64,
    /// SAM 3.1 is among the files (Apple Silicon): show its licence
    sam: bool,
    child: Option<Child>,
    rx: Option<Receiver<Msg>>,
    line: String,
    error: String,
}

/// What `hb setup --check` reports: the missing files, their size and whether SAM 3.1 is among them.
fn check(hb: &Path, dir: Option<&Path>) -> Result<(usize, i64, bool), String> {
    let mut args = vec!["setup".to_string(), "--check".to_string()];
    if let Some(d) = dir {
        args.extend(["--dir".to_string(), d.to_string_lossy().into_owned()]);
    }
    let out = crate::hb::output(hb, &args)?;
    let v: serde_json::Value = serde_json::from_str(out.trim()).map_err(|e| e.to_string())?;
    let missing = v["missing"].as_array().cloned().unwrap_or_default();
    let sam = missing
        .iter()
        .any(|m| m.as_str().is_some_and(|p| p.starts_with("sam3")));
    Ok((missing.len(), v["bytes"].as_i64().unwrap_or(0), sam))
}

impl Dialog {
    /// The dialog if models are missing; None if all are there or hb cannot tell (an old hb).
    pub fn if_missing(hb: &Path) -> Option<Dialog> {
        let dir = std::env::var_os("SPIELWERK_TEST_MODELS_DIR").map(PathBuf::from);
        match check(hb, dir.as_deref()) {
            Ok((n, bytes, sam)) if n > 0 => Some(Dialog {
                hb: hb.to_path_buf(),
                dir,
                bytes,
                sam,
                child: None,
                rx: None,
                line: String::new(),
                error: String::new(),
            }),
            _ => None,
        }
    }

    fn start(&mut self, ctx: &egui::Context) {
        let mut cmd = crate::command(&self.hb);
        cmd.arg("setup");
        if let Some(d) = &self.dir {
            cmd.arg("--dir").arg(d);
        }
        let mut child = match cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn() {
            Ok(c) => c,
            Err(e) => {
                self.error = format!("hb setup: {e}");
                return;
            }
        };
        let (tx, rx) = channel();
        let (mut out, mut err) = (child.stdout.take().unwrap(), child.stderr.take().unwrap());
        let errtx = tx.clone();
        let c2 = ctx.clone();
        // the last line of stderr is the error of a failed run
        let err_reader = std::thread::spawn(move || {
            let mut s = String::new();
            let _ = err.read_to_string(&mut s);
            s.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").to_string()
        });
        let c = ctx.clone();
        std::thread::spawn(move || {
            // progress lines end in \r, the others in \n
            let mut buf = [0u8; 4096];
            let mut cur = Vec::new();
            while let Ok(n) = out.read(&mut buf) {
                if n == 0 {
                    break;
                }
                for &b in &buf[..n] {
                    if b == b'\r' || b == b'\n' {
                        let l = String::from_utf8_lossy(&cur).trim().to_string();
                        if !l.is_empty() {
                            let _ = tx.send(Msg::Line(l));
                            c.request_repaint();
                        }
                        cur.clear();
                    } else {
                        cur.push(b);
                    }
                }
            }
            let e = err_reader.join().unwrap_or_default();
            let _ = errtx.send(Msg::Done(if e.is_empty() { Ok(()) } else { Err(e) }));
            c2.request_repaint();
        });
        self.child = Some(child);
        self.rx = Some(rx);
        self.error.clear();
        self.line = "Verbindung wird aufgebaut …".into();
    }

    fn stop(&mut self) {
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        self.rx = None;
    }

    /// Shows the dialog; Some(message) when it closes (empty: closed without loading).
    pub fn show(&mut self, ctx: &egui::Context) -> Option<String> {
        let mut done = None;
        if let Some(rx) = &self.rx {
            while let Ok(m) = rx.try_recv() {
                match m {
                    Msg::Line(l) => self.line = l,
                    Msg::Done(r) => {
                        let ok = self
                            .child
                            .as_mut()
                            .and_then(|c| c.wait().ok())
                            .is_some_and(|s| s.success());
                        self.child = None;
                        match r {
                            _ if ok => done = Some("Modelle geladen".to_string()),
                            Err(e) => self.error = e,
                            Ok(()) => self.error = "hb setup ist abgebrochen".into(),
                        }
                    }
                }
            }
            if done.is_some() || !self.error.is_empty() {
                self.rx = None;
            }
        }
        if done.is_some() {
            return done;
        }
        let running = self.rx.is_some();
        let mut close = false;
        let mut start = false;
        egui::Modal::new(egui::Id::unique("models")).show(ctx, |ui| {
            ui.set_width(520.0);
            ui.label(RichText::new("MODELLE LADEN").font(theme::display(20.0)).color(INK));
            ui.add_space(6.0);
            ui.label(format!(
                "Zum Analysieren eigener Videos braucht die VideoAnalyse Erkennungsmodelle: einmalig {} GB aus dem Internet.",
                format!("{:.1}", self.bytes as f64 / 1e9).replace('.', ",")
            ));
            ui.label(RichText::new("Spiele ansehen und Analysen aus TeamWERK laden geht auch ohne.").color(MUTED));
            ui.add_space(6.0);
            if self.sam {
                ui.horizontal_wrapped(|ui| {
                    ui.label("SAM 3.1 (Meta) steht unter der SAM License; mit dem Laden stimmst du ihr zu.");
                    ui.hyperlink_to("SAM License lesen", SAM_LICENSE);
                });
            }
            ui.add_space(8.0);
            if running {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new(&self.line).monospace().size(12.0).color(INK));
                });
                ui.add_space(6.0);
                if ui.button("Abbrechen").clicked() {
                    close = true;
                }
                return;
            }
            if !self.error.is_empty() {
                ui.colored_label(REVIEW, &self.error);
                ui.add_space(4.0);
            }
            ui.horizontal(|ui| {
                let label = if self.error.is_empty() {
                    "Modelle laden"
                } else {
                    "Erneut versuchen"
                };
                if ui.add(egui::Button::new(RichText::new(label).strong())).clicked() {
                    start = true;
                }
                if ui.button("Später").clicked() {
                    close = true;
                }
            });
        });
        if start {
            self.start(ctx);
        }
        if close {
            self.stop();
            return Some(String::new());
        }
        None
    }
}

impl Drop for Dialog {
    fn drop(&mut self) {
        self.stop();
    }
}
