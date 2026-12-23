//! Fallback backend for platforms without AVFoundation / Media Foundation: external
//! `ffmpeg` / `ffprobe` processes, as the Go tool uses for writing and probing.
//!
//! Compiled on every non-Windows platform (so it is at least built and smoke-tested on
//! macOS), used as the backend only outside macOS and Windows. Decoding: frame times from
//! `ffprobe -show_entries packet=pts_time`, pixels from an `ffmpeg ... -f rawvideo bgr24`
//! pipe; capture semantics via emul.rs. Not bit-identical to OpenCV/AVFoundation.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use anyhow::Result;
use hb_cv::MatU8;
use hb_usererr::user_err;

use crate::emul::{Decoder, Emulated, Info, Time};

fn have(tool: &str) -> bool {
    Command::new(tool)
        .arg("-version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok()
}

/// Go `parseRate`: an ffprobe rate such as "30000/1001".
fn parse_rate(s: &str) -> Option<f64> {
    let (n, d) = match s.split_once('/') {
        Some((n, d)) => (n.trim().parse::<i64>().ok()?, d.trim().parse::<i64>().ok()?),
        None => (s.trim().parse::<i64>().ok()?, 1),
    };
    if n == 0 || d == 0 {
        return None;
    }
    Some(n as f64 / d as f64)
}

/// Go `ffprobeRates`.
#[allow(dead_code)]
pub fn ffprobe_rates(path: &Path) -> Option<(f64, f64)> {
    let out = Command::new("ffprobe")
        .args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=r_frame_rate,avg_frame_rate", "-of", "json"])
        .arg(path)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    let s = v.get("streams")?.get(0)?;
    let r = parse_rate(s.get("r_frame_rate")?.as_str()?)?;
    let a = parse_rate(s.get("avg_frame_rate")?.as_str()?)?;
    Some((r, a))
}

struct FfDecoder {
    path: PathBuf,
    w: usize,
    h: usize,
    /// presentation times of all frames (in time base units), sorted
    pts: Vec<i64>,
    /// time base 1/timescale
    timescale: i32,
    child: Option<(Child, ChildStdout)>,
    next_index: usize,
}

impl FfDecoder {
    fn stop(&mut self) {
        if let Some((mut c, _)) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

impl Drop for FfDecoder {
    fn drop(&mut self) {
        self.stop();
    }
}

impl Decoder for FfDecoder {
    fn seek(&mut self, t: f64) -> bool {
        self.stop();
        // start one second early (frames before t are skipped by emul.rs); ffmpeg's accurate
        // input seek outputs the frames with pts >= ss, so ss lies between two frames.
        let ts = self.timescale as f64;
        let k = self.pts.partition_point(|&p| (p as f64 / ts) <= t - 1.0);
        let mut cmd = Command::new("ffmpeg");
        cmd.args(["-v", "error", "-nostdin"]);
        if k > 0 && k < self.pts.len() {
            let ss = (self.pts[k - 1] + self.pts[k]) as f64 / 2.0 / ts;
            cmd.arg("-ss").arg(format!("{ss:.6}"));
        }
        let k = if k >= self.pts.len() { self.pts.len() } else { k };
        cmd.arg("-i").arg(&self.path).args([
            "-map", "0:v:0", "-an", "-fps_mode", "passthrough", "-f", "rawvideo", "-pix_fmt", "bgr24", "-",
        ]);
        cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
        match cmd.spawn() {
            Ok(mut c) => {
                let out = c.stdout.take().unwrap();
                self.child = Some((c, out));
                self.next_index = k;
                true
            }
            Err(_) => false,
        }
    }

    fn next(&mut self) -> Option<(Time, Vec<u8>)> {
        let (_, out) = self.child.as_mut()?;
        let mut buf = vec![0u8; self.w * self.h * 3];
        if out.read_exact(&mut buf).is_err() {
            self.stop();
            return None;
        }
        let value = *self.pts.get(self.next_index)?;
        self.next_index += 1;
        Some((Time { value, timescale: self.timescale }, buf))
    }
}

/// Capture via ffmpeg/ffprobe processes.
pub struct Capture {
    inner: Emulated<FfDecoder>,
}

impl Capture {
    pub fn open(path: &Path) -> Option<Capture> {
        let out = Command::new("ffprobe")
            .args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=width,height,avg_frame_rate,time_base:format=duration", "-of", "json"])
            .arg(path)
            .output()
            .ok()?;
        let v: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
        let s = v.get("streams")?.get(0)?;
        let w = s.get("width")?.as_u64()? as usize;
        let h = s.get("height")?.as_u64()? as usize;
        let fps = s.get("avg_frame_rate").and_then(|r| parse_rate(r.as_str()?)).unwrap_or(0.0);
        let dur: f64 = v.get("format")?.get("duration")?.as_str()?.parse().ok()?;
        let tb = s.get("time_base")?.as_str()?;
        let (tn, td) = tb.split_once('/')?;
        if tn.trim() != "1" {
            return None;
        }
        let timescale: i32 = td.trim().parse().ok()?;
        let out = Command::new("ffprobe")
            .args(["-v", "error", "-select_streams", "v:0", "-show_entries", "packet=pts", "-of", "csv=p=0"])
            .arg(path)
            .output()
            .ok()?;
        let mut pts: Vec<i64> = String::from_utf8_lossy(&out.stdout)
            .lines()
            .filter_map(|l| l.trim().trim_end_matches(',').parse().ok())
            .collect();
        pts.sort();
        let info = Info {
            width: w,
            height: h,
            fps: fps as f32,
            duration_value: (dur * 1000.0).round() as i64,
            timescale: 1000,
        }
        .from_container(path);
        let dec = FfDecoder { path: path.to_path_buf(), w, h, pts, timescale, child: None, next_index: 0 };
        Emulated::new(dec, info).map(|inner| Capture { inner })
    }
    pub fn grab(&mut self) -> bool {
        self.inner.grab()
    }
    /// grab for reading parts one after the other (the same here).
    pub fn grab_frame(&mut self) -> bool {
        self.inner.grab()
    }
    pub fn retrieve(&mut self, out: &mut MatU8) -> bool {
        self.inner.retrieve(out)
    }
    /// grab + retrieve (`VideoCapture::read`).
    pub fn read(&mut self, out: &mut MatU8) -> bool {
        if !(self.grab() && self.retrieve(out)) {
            *out = MatU8::default();
        }
        !out.is_empty()
    }
    pub fn get(&self, prop: i32) -> f64 {
        self.inner.get(prop)
    }
    pub fn set(&mut self, prop: i32, value: f64) -> bool {
        self.inner.set(prop, value)
    }
}

/// H.264 writer via an ffmpeg pipe (the Go implementation).
pub struct Writer {
    child: Child,
    stdin: Option<ChildStdin>,
    /// ffmpeg's stderr, collected by a reader thread (Go: bytes.Buffer)
    stderr_buf: std::sync::Arc<std::sync::Mutex<String>>,
    stderr_thread: Option<std::thread::JoinHandle<()>>,
}

impl Writer {
    pub fn new(path: &Path, w: usize, h: usize, fps_num: i64, fps_den: i64) -> Result<Writer> {
        if !have("ffmpeg") {
            return Err(user_err!("ffmpeg nicht gefunden (wird für die Videoausgabe benötigt)."));
        }
        let mut child = Command::new("ffmpeg")
            .args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "bgr24", "-s"])
            .arg(format!("{w}x{h}"))
            .arg("-r")
            .arg(format!("{fps_num}/{fps_den}"))
            .args(["-i", "-", "-an", "-c:v", "libx264", "-preset", "medium", "-crf", "20", "-pix_fmt", "yuv420p", "-movflags", "+faststart"])
            .arg(path)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()?;
        let stdin = child.stdin.take();
        let stderr_buf = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
        let stderr_thread = child.stderr.take().map(|mut e| {
            let buf = stderr_buf.clone();
            std::thread::spawn(move || {
                let mut s = String::new();
                let _ = std::io::Read::read_to_string(&mut e, &mut s);
                buf.lock().unwrap().push_str(&s);
            })
        });
        Ok(Writer { child, stdin, stderr_buf, stderr_thread })
    }

    fn stderr(&self) -> String {
        self.stderr_buf.lock().unwrap().trim().to_string()
    }

    pub fn write(&mut self, bgr: &[u8]) -> Result<()> {
        let stdin = self.stdin.as_mut().ok_or_else(|| anyhow::anyhow!("ffmpeg: closed"))?;
        if let Err(e) = stdin.write_all(bgr) {
            anyhow::bail!("ffmpeg: {e} ({})", self.stderr());
        }
        Ok(())
    }

    pub fn finish(mut self) -> Result<()> {
        drop(self.stdin.take());
        let st = self.child.wait()?;
        if let Some(t) = self.stderr_thread.take() {
            let _ = t.join();
        }
        let msg = self.stderr();
        if !st.success() {
            return Err(user_err!("ffmpeg ist fehlgeschlagen: {}", msg));
        }
        Ok(())
    }

    pub fn abort(mut self) {
        drop(self.stdin.take());
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(t) = self.stderr_thread.take() {
            let _ = t.join();
        }
    }
}
