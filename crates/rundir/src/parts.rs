//! Video parts of one game (change video-parts): a list in FFmpeg's concat format
//! (`parts.ffconcat` in the run), which `run.json` names as its video. FFmpeg reads the
//! list as one video (`-f concat -safe 0`); hb_video reads it part by part. Part n starts
//! with frame `Σ frames(<n)` and time `Σ duration_s(<n)` of the parts before it.
//!
//! ```text
//! ffconcat version 1.0
//! file '/videos/teil1.mp4'
//! duration 1800.04
//! # frames 45001
//! ```

use std::fs;
use std::path::Path;

use anyhow::{Context, Result};
use hb_usererr::user_err;

/// File name of the part list in a run.
pub const PARTS_FILE: &str = "parts.ffconcat";

/// One video file of a game.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Part {
    pub path: String,
    /// decodable frames (samples of the video track)
    pub frames: i64,
    /// time from its first frame to the end of its last one, s
    pub duration_s: f64,
}

/// The parts of a game in their order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Parts {
    pub parts: Vec<Part>,
}

/// Whether a video path names a part list.
pub fn is_parts(path: &str) -> bool {
    path.to_ascii_lowercase().ends_with(".ffconcat")
}

impl Parts {
    /// Frame where part `i` starts.
    pub fn first_frame(&self, i: usize) -> i64 {
        self.parts[..i.min(self.parts.len())].iter().map(|p| p.frames).sum()
    }

    /// Time where part `i` starts, s.
    pub fn start_s(&self, i: usize) -> f64 {
        self.parts[..i.min(self.parts.len())].iter().fold(0.0, |a, p| a + p.duration_s)
    }

    /// All frames.
    pub fn frames(&self) -> i64 {
        self.parts.iter().map(|p| p.frames).sum()
    }

    /// All time, s.
    pub fn duration_s(&self) -> f64 {
        self.parts.iter().map(|p| p.duration_s).sum()
    }

    /// First frames of the parts after the first: the frames where a part begins.
    pub fn boundaries(&self) -> Vec<i64> {
        (1..self.parts.len()).map(|i| self.first_frame(i)).collect()
    }

    /// Start times of the parts after the first, s.
    pub fn boundary_times(&self) -> Vec<f64> {
        (1..self.parts.len()).map(|i| self.start_s(i)).collect()
    }

    /// Part holding frame `f` (the last part for frames past the end) and its local frame.
    pub fn part_of_frame(&self, f: i64) -> (usize, i64) {
        let mut first = 0;
        for (i, p) in self.parts.iter().enumerate() {
            if f < first + p.frames || i + 1 == self.parts.len() {
                return (i, f - first);
            }
            first += p.frames;
        }
        (0, f)
    }

    /// Part holding time `t` (the last part past the end) and its local time.
    pub fn part_of_time(&self, t: f64) -> (usize, f64) {
        let mut start = 0.0;
        for (i, p) in self.parts.iter().enumerate() {
            if t < start + p.duration_s - 1e-9 || i + 1 == self.parts.len() {
                return (i, t - start);
            }
            start += p.duration_s;
        }
        (0, t)
    }

    /// The list in FFmpeg's concat format.
    pub fn to_ffconcat(&self) -> String {
        let mut s = String::from("ffconcat version 1.0\n");
        for p in &self.parts {
            s += &format!("file '{}'\n", p.path.replace('\'', "'\\''"));
            // keep each file's own timestamps (as AVFoundation and a one-video run do): without an
            // inpoint the concat demuxer subtracts the file's start time, and a part starting at
            // 0.08 s would show its frames 2 frames early
            s += "inpoint 0\n";
            s += &format!("duration {:.6}\n", p.duration_s);
            s += &format!("# frames {}\n", p.frames);
        }
        s
    }

    /// Reads a list written by `to_ffconcat`.
    pub fn parse(text: &str) -> Result<Parts> {
        let mut out = Parts::default();
        for line in text.lines().map(str::trim) {
            if let Some(f) = line.strip_prefix("file ") {
                let f = f.trim();
                let path = if let Some(q) = f.strip_prefix('\'').and_then(|q| q.strip_suffix('\'')) {
                    q.replace("'\\''", "'")
                } else {
                    f.to_string()
                };
                out.parts.push(Part { path, ..Default::default() });
            } else if let Some(d) = line.strip_prefix("duration ") {
                let p = out.parts.last_mut().ok_or_else(|| user_err!("Teilliste: duration vor file"))?;
                p.duration_s = d.trim().parse().context("Teilliste: duration")?;
            } else if let Some(n) = line.strip_prefix("# frames ") {
                let p = out.parts.last_mut().ok_or_else(|| user_err!("Teilliste: frames vor file"))?;
                p.frames = n.trim().parse().context("Teilliste: frames")?;
            }
        }
        if out.parts.is_empty() {
            return Err(user_err!("Teilliste ohne Videos"));
        }
        Ok(out)
    }

    /// Reads a part list file.
    pub fn load(path: impl AsRef<Path>) -> Result<Parts> {
        let p = path.as_ref();
        let text = fs::read_to_string(p).map_err(|_| user_err!("Teilliste nicht lesbar: {}", p.display()))?;
        Parts::parse(&text).with_context(|| p.display().to_string())
    }

    /// Writes the list atomically.
    pub fn save(&self, path: impl AsRef<Path>) -> Result<()> {
        let p = path.as_ref();
        let mut tmp = p.as_os_str().to_owned();
        tmp.push(".tmp");
        fs::write(&tmp, self.to_ffconcat())?;
        fs::rename(&tmp, p)?;
        Ok(())
    }

    /// The first part whose file is missing: (number from 1, path).
    pub fn missing(&self) -> Option<(usize, String)> {
        self.parts.iter().enumerate().find(|(_, p)| fs::metadata(&p.path).is_err()).map(|(i, p)| (i + 1, p.path.clone()))
    }
}

/// The ffmpeg/ffprobe options that go before `-i path`: a part list is read with the concat
/// demuxer (its times are the timeline of the parts, as `Capture` reads them).
pub fn ffmpeg_input(path: &str) -> Vec<String> {
    if is_parts(path) { ["-f", "concat", "-safe", "0"].map(String::from).to_vec() } else { Vec::new() }
}

/// For a part list: the first part whose file is missing, as „Teil n (Pfad)“; None for a
/// single video or when all parts are there (or the list cannot be read: then the caller's
/// own check of the list file reports it).
pub fn missing_part(path: &str) -> Option<String> {
    if !is_parts(path) {
        return None;
    }
    let (n, p) = Parts::load(path).ok()?.missing()?;
    Some(format!("Teil {n} ({p})"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn three() -> Parts {
        Parts {
            parts: vec![
                Part { path: "/v/teil1.mp4".into(), frames: 45_000, duration_s: 1800.0 },
                Part { path: "/v/O'Neil 2.mp4".into(), frames: 100, duration_s: 4.0 },
                Part { path: "/v/teil3.mp4".into(), frames: 50, duration_s: 2.0 },
            ],
        }
    }

    #[test]
    fn timeline() {
        let p = three();
        assert_eq!(p.first_frame(1), 45_000);
        assert_eq!(p.part_of_frame(45_000), (1, 0));
        assert_eq!(p.part_of_frame(44_999), (0, 44_999));
        assert_eq!(p.part_of_frame(45_120), (2, 20));
        assert_eq!(p.part_of_time(1800.0), (1, 0.0));
        assert_eq!(p.part_of_time(1805.0), (2, 1.0));
        assert_eq!(p.boundaries(), vec![45_000, 45_100]);
        assert_eq!(p.frames(), 45_150);
        assert!((p.duration_s() - 1806.0).abs() < 1e-9);
    }

    #[test]
    fn ffconcat_roundtrip() {
        let p = three();
        let text = p.to_ffconcat();
        assert!(text.starts_with("ffconcat version 1.0\nfile '/v/teil1.mp4'\ninpoint 0\nduration 1800.000000\n# frames 45000\n"));
        assert!(text.contains(r"file '/v/O'\''Neil 2.mp4'"));
        assert_eq!(Parts::parse(&text).unwrap(), p);
        assert!(Parts::parse("ffconcat version 1.0\n").is_err());
        assert!(is_parts("/r/parts.ffconcat") && !is_parts("/r/video.mp4"));
    }
}
