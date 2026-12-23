//! The web app's download button has TeamWERK assemble an MP4 from the HLS stream of a video
//! (GET /api/videos/{id}/download). When that fails (server busy, transfer broken), the same
//! stream is assembled here: GET /api/videos/{id}/play gives a short-lived stream token and the
//! master playlist; ffmpeg copies the best rendition into an MP4 without re-encoding.

use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, RwLock};
use std::time::Duration;

use serde::Deserialize;

use crate::api::nd;
use crate::client::{Cancel, Client, canceled};
use crate::error::{Error, Result};

/// FFmpeg is the ffmpeg binary (tests replace it).
static FFMPEG: RwLock<String> = RwLock::new(String::new());

fn ffmpeg() -> String {
    let f = FFMPEG.read().unwrap();
    if f.is_empty() { "ffmpeg".into() } else { f.clone() }
}

/// Replaces the ffmpeg binary (tests).
pub fn set_ffmpeg(path: &str) {
    *FFMPEG.write().unwrap() = path.to_string();
}

/// exec.LookPath.
fn look_path(file: &str) -> Option<String> {
    #[cfg(unix)]
    let executable = |p: &Path| {
        use std::os::unix::fs::PermissionsExt;
        fs::metadata(p).map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0).unwrap_or(false)
    };
    #[cfg(not(unix))]
    let executable = |p: &Path| fs::metadata(p).map(|m| m.is_file()).unwrap_or(false);
    let exts: &[&str] = if cfg!(windows) && Path::new(file).extension().is_none() { &[".exe", ""] } else { &[""] };
    if file.contains(std::path::is_separator) {
        return exts.iter().map(|e| format!("{file}{e}")).find(|p| executable(Path::new(p)));
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    for dir in std::env::split_paths(&path) {
        let dir = if dir.as_os_str().is_empty() { std::path::PathBuf::from(".") } else { dir };
        for e in exts {
            let p = dir.join(format!("{file}{e}"));
            if executable(&p) {
                return Some(p.to_string_lossy().into_owned());
            }
        }
    }
    None
}

/// Go's exec.ExitError text: "exit status N" or "signal: killed".
fn exit_text(st: &std::process::ExitStatus) -> String {
    if let Some(c) = st.code() {
        return format!("exit status {c}");
    }
    #[cfg(not(unix))]
    return "exit status -1".into();
    #[cfg(unix)]
    match std::os::unix::process::ExitStatusExt::signal(st) {
        Some(9) => "signal: killed".into(),
        Some(15) => "signal: terminated".into(),
        Some(2) => "signal: interrupt".into(),
        Some(s) => format!("signal: {s}"),
        None => "exit status -1".into(),
    }
}

/// url.Values.Encode of the query with st set (keys sorted, values escaped).
fn set_query(u: &mut url::Url, key: &str, val: &str) {
    let mut pairs: Vec<(String, String)> =
        u.query_pairs().filter(|(k, _)| k != key).map(|(k, v)| (k.into_owned(), v.into_owned())).collect();
    pairs.push((key.into(), val.into()));
    pairs.sort_by(|a, b| a.0.cmp(&b.0));
    let q: Vec<String> = pairs.iter().map(|(k, v)| format!("{}={}", query_escape(k), query_escape(v))).collect();
    u.set_query(Some(&q.join("&")));
}

/// url.QueryEscape.
fn query_escape(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

impl Client {
    /// DownloadOrStream loads a video: TeamWERK's download first, the stream after an error that
    /// the stream may avoid.
    pub fn download_or_stream(&self, video_id: i64, dst: &str, progress: &mut dyn FnMut(i64), cancel: Cancel) -> Result<()> {
        let err = match self.download(video_id, dst, progress, cancel) {
            Ok(()) => return Ok(()),
            Err(e) => e,
        };
        if !err.try_stream {
            return Err(err);
        }
        if let Err(serr) = self.stream(video_id, dst, progress, cancel) {
            return Err(Error { msg: format!("{}; auch über den Stream nicht: {}", err.msg, serr.msg), ..serr });
        }
        Ok(())
    }

    /// StreamURL is the master playlist of a video with a fresh stream token.
    pub fn stream_url(&self, video_id: i64, cancel: Cancel) -> Result<String> {
        #[derive(Deserialize, Default)]
        struct Play {
            #[serde(default, deserialize_with = "nd")]
            token: String,
            #[serde(default, deserialize_with = "nd")]
            master_url: String,
        }
        let play: Option<Play> = self.get_json("Video-Stream", &format!("/api/videos/{video_id}/play"), cancel)?;
        let play = play.unwrap_or_default();
        if play.token.is_empty() || play.master_url.is_empty() {
            return Err(Error::new("Video-Stream: keine Wiedergabe-Adresse"));
        }
        // Beyond Go (internal/teamwerk/stream.go parses master_url without a host check): the
        // stream token only goes to the TeamWERK server itself, never to a foreign address.
        let mut u = self.resolve(&play.master_url).map_err(|e| Error::new(format!("Video-Stream: {e}")))?;
        set_query(&mut u, "st", &play.token);
        Ok(u.to_string())
    }

    /// Stream assembles the video from its HLS stream with ffmpeg into dst (via dst+".part").
    /// progress gets the bytes written so far.
    pub fn stream(&self, video_id: i64, dst: &str, progress: &mut dyn FnMut(i64), cancel: Cancel) -> Result<()> {
        let src = self.stream_url(video_id, cancel)?;
        let Some(bin) = look_path(&ffmpeg()) else {
            return Err(Error::new("Video-Stream: ffmpeg nicht gefunden"));
        };
        let part = format!("{dst}.part");
        // ffmpeg picks the rendition with the highest resolution and keeps its codec (-c copy)
        let mut child = Command::new(bin)
            .args(["-nostdin", "-hide_banner", "-loglevel", "error", "-y"])
            // playlist entries must not reach local files or other protocols (beyond Go)
            .args(["-protocol_whitelist", "https,http,tls,tcp,crypto", "-i", &src, "-c", "copy", "-f", "mp4"])
            .args(["-progress", "pipe:1", "-nostats", &part])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| Error::new(format!("Video-Stream: {e}")))?;
        let out = child.stdout.take().unwrap();
        let mut err_pipe = child.stderr.take().unwrap();
        let stderr = std::thread::spawn(move || {
            let mut s = String::new();
            let _ = err_pipe.read_to_string(&mut s);
            s
        });
        // CommandContext: kill the process when the request is cancelled
        let child = Mutex::new(child);
        let done = AtomicBool::new(false);
        let (status, n) = std::thread::scope(|sc| {
            sc.spawn(|| {
                while !done.load(Ordering::SeqCst) {
                    if canceled(cancel) {
                        let _ = child.lock().unwrap().kill();
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
            });
            let mut n: i64 = 0;
            for line in BufReader::new(out).lines() {
                let Ok(line) = line else { break };
                if let Some(v) = line.strip_prefix("total_size=")
                    && let Ok(b) = v.trim().parse::<i64>()
                    && b > n
                {
                    n = b;
                    progress(n);
                }
            }
            let status = loop {
                match child.lock().unwrap().try_wait() {
                    Ok(Some(st)) => break Ok(st),
                    Ok(None) => {}
                    Err(e) => break Err(e),
                }
                std::thread::sleep(Duration::from_millis(10));
            };
            done.store(true, Ordering::SeqCst);
            (status, n)
        });
        let _ = n;
        let stderr = stderr.join().unwrap_or_default();
        let status = status.map_err(|e| Error::new(format!("Video-Stream: {e}")))?;
        if !status.success() {
            let _ = fs::remove_file(&part);
            let mut msg = stderr.trim().to_string();
            if let Some(i) = msg.rfind('\n') {
                msg = msg[i + 1..].to_string();
            }
            // the token is in the URL: never show it
            msg = msg.replace(&src, "Stream");
            if let Ok(u) = url::Url::parse(&src) {
                let st = u.query_pairs().find(|(k, _)| k == "st").map(|(_, v)| v.into_owned()).unwrap_or_default();
                msg = msg.replace(&st, "…");
            }
            if msg.is_empty() {
                msg = exit_text(&status);
            }
            return Err(Error::new(format!("Video-Stream: {msg}")));
        }
        match fs::metadata(&part) {
            Ok(m) if m.len() > 0 => {}
            _ => {
                let _ = fs::remove_file(&part);
                return Err(Error::new("Video-Stream: kein Video geschrieben"));
            }
        }
        fs::rename(&part, dst).map_err(|e| Error::new(format!("rename {part} {dst}: {}", crate::api::go_io_msg(&e))))
    }
}

