//! `hb` as child process: finding the binary, the TeamWERK helper (`hb teamwerk serve`, JSON
//! lines over stdin/stdout) and the analysis runner (one `hb` step after the other).

use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

/// Finds `hb`: `$HB_BIN`, next to the viewer (`make viewer` puts both in `bin/`), `PATH`.
/// Never relative to the working directory.
pub fn find_hb() -> PathBuf {
    if let Some(p) = std::env::var_os("HB_BIN") {
        return PathBuf::from(p);
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let p = dir.join(format!("hb{}", std::env::consts::EXE_SUFFIX));
        if p.is_file() {
            return p;
        }
    }
    PathBuf::from("hb")
}

/// Runs `hb args…` and returns stdout (error: stderr or the exit status).
pub fn output(hb: &Path, args: &[String]) -> Result<String, String> {
    let out = crate::command(hb)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("{} nicht startbar: {e}", hb.display()))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if err.is_empty() {
            format!("hb {}: {}", args.join(" "), out.status)
        } else {
            err
        })
    }
}

// ---------------------------------------------------------------- games and status

#[derive(Deserialize, Clone, Debug, Default)]
pub struct Step {
    pub name: String,
    pub label: String,
    pub kind: String,
    /// the single command; the viewer runs steps through `hb step` (step_args)
    #[serde(default, deserialize_with = "null_default")]
    #[allow(dead_code)]
    pub args: Vec<String>,
    #[serde(default)]
    pub done: bool,
    /// done, but its inputs changed since (why says which)
    #[serde(default)]
    pub stale: bool,
    #[serde(default)]
    pub skip: bool,
    #[serde(default)]
    pub why: String,
    #[serde(default)]
    pub progress: f64,
    /// estimated seconds still to do; learned on this machine or a rough default
    #[serde(default)]
    pub estimate_s: f64,
    #[serde(default)]
    pub learned: bool,
    /// run time of the last run (s)
    #[serde(default)]
    pub took_s: f64,
    /// runs only when switched on (set_optional)
    #[serde(default)]
    pub optional: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub open: Vec<String>,
    #[serde(default)]
    pub hint: String,
    /// what the step does (tooltip)
    #[serde(default)]
    pub about: String,
    /// the run of a camera segment the step belongs to (change video-parts); empty = the game
    #[serde(default)]
    pub run: String,
}

impl Step {
    /// The run directory the step works on: a camera segment's or the game's.
    pub fn dir(&self, game: &std::path::Path) -> std::path::PathBuf {
        if self.run.is_empty() {
            game.to_path_buf()
        } else {
            std::path::PathBuf::from(&self.run)
        }
    }
}

#[derive(Deserialize, Clone, Debug, Default)]
pub struct Status {
    pub state: String,
    pub label: String,
    pub next: Option<Step>,
    #[serde(default, deserialize_with = "null_default")]
    pub steps: Vec<Step>,
    /// estimated seconds for all steps still to do
    #[serde(default)]
    pub remaining_s: f64,
}

#[derive(Deserialize, Clone, Debug)]
pub struct TeamWerkRef {
    pub server: String,
    pub game_id: i64,
    /// time (RFC 3339, UTC) of the analysis last put to or loaded from TeamWERK
    #[serde(default)]
    pub analysis_synced: String,
}

#[derive(Deserialize, Clone, Debug)]
pub struct LocalGame {
    pub dir: PathBuf,
    pub name: String,
    #[serde(default)]
    pub date: String,
    #[serde(default)]
    pub team: String,
    #[serde(default)]
    pub home: String,
    #[serde(default)]
    pub guest: String,
    pub score_home: Option<i64>,
    pub score_guest: Option<i64>,
    pub teamwerk: Option<TeamWerkRef>,
    pub status: Option<Status>,
    #[serde(default)]
    pub error: String,
    /// size of verworfen/ in the run
    #[serde(default)]
    pub discarded_bytes: i64,
    /// videos of the game on the TeamWERK server (all, ready); filled by the games list
    #[serde(skip)]
    pub server_videos: Option<(i64, i64)>,
    /// videos of the game with a VideoAnalyse analysis in TeamWERK; filled by the games list
    #[serde(skip)]
    pub server_analyses: i64,
}

/// Go writes an empty (nil) list as `null`: read it as the default (empty list).
fn null_default<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}

/// Local games of the folders (`hb games`).
pub fn local_games(hb: &Path, folders: &[PathBuf]) -> Result<Vec<LocalGame>, String> {
    let mut args = vec!["games".to_string()];
    for f in folders {
        args.push("--dir".into());
        args.push(f.to_string_lossy().into_owned());
    }
    let out = output(hb, &args)?;
    serde_json::from_str(&out).map_err(|e| format!("hb games: {e}"))
}

/// Rewrites the paths of the runs in the folders after `from` moved to `to` (`hb relocate`);
/// returns how many runs changed.
pub fn relocate(hb: &Path, folders: &[PathBuf], from: &Path, to: &Path) -> Result<usize, String> {
    let mut args = vec![
        "relocate".to_string(),
        "--from".into(),
        from.to_string_lossy().into_owned(),
        "--to".into(),
        to.to_string_lossy().into_owned(),
    ];
    for f in folders {
        args.push("--dir".into());
        args.push(f.to_string_lossy().into_owned());
    }
    let out = output(hb, &args)?;
    let v: Value = serde_json::from_str(&out).map_err(|e| format!("hb relocate: {e}"))?;
    Ok(v["runs"].as_array().map_or(0, |a| a.len()))
}

/// Status of one game (`hb status --json`).
pub fn status(hb: &Path, dir: &Path) -> Result<Status, String> {
    let out = output(
        hb,
        &[
            "status".into(),
            "--run".into(),
            dir.to_string_lossy().into_owned(),
            "--json".into(),
        ],
    )?;
    serde_json::from_str(&out).map_err(|e| format!("hb status: {e}"))
}

/// The args of `hb step`: runs a step and remembers the state of its inputs.
pub fn step_args(dir: &Path, step: &str) -> Vec<String> {
    vec![
        "step".into(),
        "--run".into(),
        dir.to_string_lossy().into_owned(),
        step.into(),
    ]
}

/// Switches an optional step on or off (`hb step --on/--off`); off moves its result away.
pub fn set_optional(hb: &Path, dir: &Path, step: &str, on: bool) -> Result<(), String> {
    let mut a = step_args(dir, step);
    a.push(if on { "--on" } else { "--off" }.into());
    output(hb, &a).map(|_| ())
}

/// Remembers steps done by hand in the viewer (`hb step --mark`), e.g. the field points.
pub fn mark_steps(hb: &Path, dir: &Path, steps: &[&str]) -> Result<(), String> {
    for s in steps {
        let mut a = step_args(dir, s);
        a.push("--mark".into());
        output(hb, &a)?;
    }
    Ok(())
}

/// A file of the run with its size.
#[derive(Deserialize, Clone, Debug, Default)]
pub struct RunFile {
    pub path: String,
    #[serde(default)]
    pub bytes: i64,
}

/// What discarding a step affects (`hb reset --json`).
#[derive(Deserialize, Clone, Debug, Default)]
pub struct Discard {
    #[serde(default, deserialize_with = "null_default")]
    pub steps: Vec<String>,
    #[serde(default, deserialize_with = "null_default")]
    pub files: Vec<RunFile>,
    #[serde(default, deserialize_with = "null_default")]
    pub hand: Vec<RunFile>,
    #[serde(default)]
    pub into: String,
    #[serde(default)]
    pub bytes: i64,
}

/// Discards a step with all steps built on it (`hb reset`); dry only lists them.
pub fn reset(hb: &Path, dir: &Path, step: &str, dry: bool, hand: bool, delete: bool) -> Result<Discard, String> {
    let mut a: Vec<String> = vec![
        "reset".into(),
        "--run".into(),
        dir.to_string_lossy().into_owned(),
        step.into(),
        "--json".into(),
    ];
    for (on, flag) in [(dry, "--dry-run"), (hand, "--hand"), (delete, "--delete")] {
        if on {
            a.push(flag.into());
        }
    }
    let out = output(hb, &a)?;
    serde_json::from_str(&out).map_err(|e| format!("hb reset: {e}"))
}

// ---------------------------------------------------------------- TeamWERK helper

/// An answer or a progress note of the helper.
#[derive(Deserialize, Debug, Clone, Default)]
pub struct Reply {
    pub id: u64,
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub error: String,
    #[serde(default)]
    pub expired: bool,
    pub progress: Option<i64>,
    #[serde(default)]
    pub data: Value,
}

/// Connection to `hb teamwerk serve`. Started on first use, ends with the viewer.
pub struct Helper {
    child: Child,
    stdin: ChildStdin,
    pub replies: Receiver<Reply>,
    next_id: u64,
}

impl Helper {
    pub fn start(hb: &Path, ctx: egui::Context) -> Result<Helper, String> {
        let mut child = crate::command(hb)
            .args(["teamwerk", "serve"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("{} nicht startbar: {e}", hb.display()))?;
        let stdin = child.stdin.take().ok_or("keine Verbindung zu hb")?;
        let stdout = child.stdout.take().ok_or("keine Verbindung zu hb")?;
        let (tx, rx) = channel();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                if let Ok(r) = serde_json::from_str::<Reply>(&line) {
                    let _ = tx.send(r);
                    ctx.request_repaint();
                }
            }
        });
        Ok(Helper {
            child,
            stdin,
            replies: rx,
            next_id: 0,
        })
    }

    /// Sends a request; returns its id.
    pub fn send(&mut self, mut req: Value) -> Result<u64, String> {
        self.next_id += 1;
        req["id"] = json!(self.next_id);
        let mut line = req.to_string();
        line.push('\n');
        self.stdin
            .write_all(line.as_bytes())
            .and_then(|_| self.stdin.flush())
            .map_err(|_| "Verbindung zu hb beendet".to_string())?;
        Ok(self.next_id)
    }
}

impl Drop for Helper {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

// ---------------------------------------------------------------- analysis runner

/// One running `hb` step; its output lines (stdout and stderr) arrive on `rx`.
pub struct Job {
    child: Child,
    pub rx: Receiver<String>,
}

impl Job {
    pub fn start(hb: &Path, args: &[String], ctx: egui::Context) -> Result<Job, String> {
        let mut child = crate::command(hb)
            .args(args)
            // steps report their progress in frames (hb_rundir::report_progress)
            .env("HB_PROGRESS", "1")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("{} nicht startbar: {e}", hb.display()))?;
        let (tx, rx) = channel();
        let pipe = |r: Box<dyn std::io::Read + Send>, tx: Sender<String>, ctx: egui::Context| {
            thread::spawn(move || {
                // progress lines may end with \r; split on both
                let mut buf = Vec::new();
                let mut rd = BufReader::new(r);
                loop {
                    buf.clear();
                    match read_until_any(&mut rd, &mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(_) => {
                            let s = String::from_utf8_lossy(&buf).trim().to_string();
                            if !s.is_empty() {
                                let _ = tx.send(s);
                                ctx.request_repaint();
                            }
                        }
                    }
                }
            })
        };
        // The readers end with the pipes; `poll` reports the exit.
        pipe(
            Box::new(child.stdout.take().ok_or("keine Ausgabe")?),
            tx.clone(),
            ctx.clone(),
        );
        pipe(Box::new(child.stderr.take().ok_or("keine Ausgabe")?), tx, ctx);
        Ok(Job { child, rx })
    }

    /// Exit status once the process ended.
    pub fn poll(&mut self) -> Option<Result<(), String>> {
        match self.child.try_wait() {
            Ok(Some(st)) if st.success() => Some(Ok(())),
            Ok(Some(st)) => Some(Err(format!("beendet mit {st}"))),
            Ok(None) => None,
            Err(e) => Some(Err(e.to_string())),
        }
    }

    pub fn kill(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        if let Ok(None) = self.child.try_wait() {
            self.kill();
        }
    }
}

fn read_until_any(r: &mut impl BufRead, buf: &mut Vec<u8>) -> std::io::Result<usize> {
    let mut n = 0;
    loop {
        let avail = r.fill_buf()?;
        if avail.is_empty() {
            return Ok(n);
        }
        if let Some(i) = avail.iter().position(|&b| b == b'\n' || b == b'\r') {
            buf.extend_from_slice(&avail[..i]);
            r.consume(i + 1);
            return Ok(n + i + 1);
        }
        let len = avail.len();
        buf.extend_from_slice(avail);
        r.consume(len);
        n += len;
    }
}

/// Last lines of a job, for the progress view.
pub struct Tail {
    pub lines: VecDeque<String>,
    pub max: usize,
}

impl Tail {
    pub fn new(max: usize) -> Tail {
        Tail {
            lines: VecDeque::new(),
            max,
        }
    }
    pub fn push(&mut self, s: String) {
        if self.lines.len() == self.max {
            self.lines.pop_front();
        }
        self.lines.push_back(s);
    }
}

/// Opens a file with the system's app (macOS `open`, Windows Explorer, else `xdg-open`).
pub fn open_file(p: &str) {
    let cmd = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    let _ = Command::new(cmd).arg(p).spawn();
}

/// Whether this system has a file chooser (`choose_file`, `choose_folder`); else paths are typed in.
pub const CAN_CHOOSE: bool = cfg!(any(target_os = "macos", windows));

/// Lets the user pick a video file (macOS: Finder dialog through osascript, Windows: the
/// system dialog through PowerShell). None: cancelled or not available (then the path is typed in).
pub fn choose_file(prompt: &str) -> Option<String> {
    choose(prompt, false)
}

/// Lets the user pick a folder (like `choose_file`).
pub fn choose_folder(prompt: &str) -> Option<String> {
    choose(prompt, true)
}

/// Lets the user pick one or more files (change video-parts): the paths one per line.
pub fn choose_files(prompt: &str) -> Option<String> {
    if cfg!(target_os = "macos") {
        let script = format!(
            "set fs to choose file with prompt \"{}\" with multiple selections allowed\n\
             set out to \"\"\n\
             repeat with f in fs\n set out to out & POSIX path of f & linefeed\nend repeat\n\
             return out",
            prompt.replace('"', "")
        );
        let out = Command::new("osascript").args(["-e", &script]).output().ok()?;
        if !out.status.success() {
            return None;
        }
        let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
        return (!s.is_empty()).then_some(s);
    }
    if cfg!(windows) {
        let prompt = prompt.replace('\'', "''");
        let script = format!(
            "Add-Type -AssemblyName System.Windows.Forms; [Console]::OutputEncoding=[Text.Encoding]::UTF8; \
             $d=New-Object System.Windows.Forms.OpenFileDialog; $d.Title='{prompt}'; $d.Multiselect=$true; \
             $o=New-Object System.Windows.Forms.Form -Property @{{TopMost=$true}}; \
             if ($d.ShowDialog($o) -eq 'OK') {{ $d.FileNames -join \"`n\" }}"
        );
        let out = crate::command("powershell")
            .args(["-NoProfile", "-NonInteractive", "-STA", "-Command", &script])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
        return (!s.is_empty()).then_some(s);
    }
    None
}

/// Orders file paths or titles naturally: runs of digits by their value („Teil 2“ before
/// „Teil 10“), the rest without case.
pub fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let (mut a, mut b) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (a.peek().copied(), b.peek().copied()) {
            (None, None) => return std::cmp::Ordering::Equal,
            (None, _) => return std::cmp::Ordering::Less,
            (_, None) => return std::cmp::Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let num = |it: &mut std::iter::Peekable<std::str::Chars>| {
                    let mut s = String::new();
                    while let Some(c) = it.peek().copied().filter(|c| c.is_ascii_digit()) {
                        s.push(c);
                        it.next();
                    }
                    s.trim_start_matches('0').to_string()
                };
                let (na, nb) = (num(&mut a), num(&mut b));
                let o = na.len().cmp(&nb.len()).then(na.cmp(&nb));
                if o != std::cmp::Ordering::Equal {
                    return o;
                }
            }
            (Some(x), Some(y)) => {
                let o = x.to_lowercase().cmp(y.to_lowercase());
                if o != std::cmp::Ordering::Equal {
                    return o;
                }
                a.next();
                b.next();
            }
        }
    }
}

/// The file name of a path (for ordering and display).
pub fn file_name(p: &str) -> &str {
    p.rsplit(['/', '\\']).next().unwrap_or(p)
}

fn choose(prompt: &str, folder: bool) -> Option<String> {
    let mut cmd = if cfg!(target_os = "macos") {
        let what = if folder { "folder" } else { "file" };
        let script = format!(
            "POSIX path of (choose {what} with prompt \"{}\")",
            prompt.replace('"', "")
        );
        let mut c = Command::new("osascript");
        c.args(["-e", &script]);
        c
    } else if cfg!(windows) {
        let prompt = prompt.replace('\'', "''");
        let dialog = if folder {
            format!(
                "$d=New-Object System.Windows.Forms.FolderBrowserDialog; $d.Description='{prompt}'; $p={{$d.SelectedPath}}"
            )
        } else {
            format!("$d=New-Object System.Windows.Forms.OpenFileDialog; $d.Title='{prompt}'; $p={{$d.FileName}}")
        };
        let script = format!(
            "Add-Type -AssemblyName System.Windows.Forms; [Console]::OutputEncoding=[Text.Encoding]::UTF8; {dialog}; \
             $o=New-Object System.Windows.Forms.Form -Property @{{TopMost=$true}}; \
             if ($d.ShowDialog($o) -eq 'OK') {{ & $p }}"
        );
        let mut c = crate::command("powershell");
        c.args(["-NoProfile", "-NonInteractive", "-STA", "-Command", &script]);
        c
    } else {
        return None;
    };
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (!s.is_empty()).then_some(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn natural_order() {
        let mut v = vec![
            "/a/GX020042.MP4",
            "/a/GX010042.MP4",
            "/a/Teil 10.mp4",
            "/a/teil 2.mp4",
            "/a/GX030042.MP4",
        ];
        v.sort_by(|a, b| natural_cmp(file_name(a), file_name(b)));
        assert_eq!(
            v,
            [
                "/a/GX010042.MP4",
                "/a/GX020042.MP4",
                "/a/GX030042.MP4",
                "/a/teil 2.mp4",
                "/a/Teil 10.mp4"
            ]
        );
        assert_eq!(natural_cmp("2. HZ", "1. HZ"), std::cmp::Ordering::Greater);
    }

    #[test]
    fn null_lists_from_go() {
        // a hand step has no command (args null), a discard without files (files null)
        let st: Status = serde_json::from_str(
            r#"{"state":"eingabe","label":"Farbgruppen zuordnen","next":{"name":"teams","label":"Farbgruppen zuordnen","kind":"datei","args":null,"open":null},"steps":null}"#,
        )
        .unwrap();
        assert_eq!(st.next.unwrap().kind, "datei");
        let d: Discard = serde_json::from_str(r#"{"steps":["stats"],"files":null,"bytes":0}"#).unwrap();
        assert!(d.files.is_empty());
    }

    #[test]
    fn parse_games_and_status() {
        let txt = r#"[{"dir":"/x/2026-10-03-a-b","name":"2026-10-03-a-b","date":"2026-10-03","home":"A","guest":"B",
          "score_home":3,"score_guest":2,"teamwerk":{"server":"https://tw.example.org","game_id":11},
          "status":{"state":"offen","label":"offen: Kamera berechnen","next":{"name":"solve","label":"Kamera berechnen",
          "kind":"auto","args":["solve","--run","/x"]},"steps":[]}}]"#;
        let gs: Vec<LocalGame> = serde_json::from_str(txt).unwrap();
        assert_eq!(gs[0].teamwerk.as_ref().unwrap().game_id, 11);
        assert_eq!(gs[0].status.as_ref().unwrap().next.as_ref().unwrap().args[0], "solve");
    }

    #[test]
    fn split_on_cr_and_lf() {
        let mut r = BufReader::new(&b"a\rb\nc"[..]);
        let mut out = vec![];
        let mut buf = vec![];
        while read_until_any(&mut r, &mut buf).unwrap() > 0 {
            out.push(String::from_utf8(buf.clone()).unwrap());
            buf.clear();
        }
        assert_eq!(out, vec!["a", "b", "c"]);
    }
}
