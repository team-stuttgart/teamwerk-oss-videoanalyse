//! Camera segments (change video-parts, D3): consecutive video parts recorded from one
//! camera position. A game whose parts all show the hall from one place has one segment and
//! no segments.json. Otherwise segment 0 is the run itself (keyframes.json, panorama.jpg,
//! annotations.json, calibration.json as always) and segment k > 0 is a run of its own in
//! `cam<k>/` whose video is the list of its parts; its keyframes, field points and camera are
//! found there like in any game. poses.csv of the run covers all frames: `hb track` follows
//! each segment with its keyframes, the rotations are court -> camera in every segment, and
//! the geometry takes camera centre and lens of the frame's segment.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

pub const SEGMENTS_FILE: &str = "segments.json";
/// Parts that begin a new camera segment by hand (`hb split-camera`): a camera moved only a
/// little can look unmoved to `hb keyframes` (19.12./15.11.: 1.2 m) but shows in the
/// residual per part of `hb solve`.
pub const SPLITS_FILE: &str = "camera_splits.json";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Splits {
    parts: Vec<usize>,
}

/// The parts (from 1) set by hand to begin a new camera segment.
pub fn camera_splits(run_dir: impl AsRef<Path>) -> Result<Vec<usize>> {
    let p = run_dir.as_ref().join(SPLITS_FILE);
    match fs::read(&p) {
        Ok(b) => Ok(serde_json::from_slice::<Splits>(&b).with_context(|| p.display().to_string())?.parts),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e.into()),
    }
}

/// Sets (or with `on` false clears) part n as the begin of a new camera segment.
pub fn set_camera_split(run_dir: impl AsRef<Path>, n: usize, on: bool) -> Result<()> {
    let mut parts = camera_splits(&run_dir)?;
    parts.retain(|&p| p != n);
    if on {
        parts.push(n);
    }
    parts.sort_unstable();
    let p = run_dir.as_ref().join(SPLITS_FILE);
    if parts.is_empty() {
        return match fs::remove_file(&p) {
            Err(e) if e.kind() != ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        };
    }
    crate::write_json(&p, &Splits { parts })
}

/// One camera segment.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Segment {
    /// 0 = the run itself, k = `cam<k>/`
    pub cam: usize,
    /// the parts of the segment (from 1)
    pub parts: Vec<usize>,
    /// first frame and the frame after the last on the timeline of all parts
    pub first_frame: i64,
    pub end_frame: i64,
    /// start and end time on the timeline
    pub start_s: f64,
    pub end_s: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Segments {
    pub segments: Vec<Segment>,
}

impl Segments {
    /// The segment of a frame (the last one starting at or before it).
    pub fn of_frame(&self, frame: i64) -> Option<&Segment> {
        self.segments.iter().rev().find(|s| s.first_frame <= frame).or(self.segments.first())
    }

    /// Reads `segments.json` of a run; None when the run has one camera position.
    pub fn load(run_dir: impl AsRef<Path>) -> Result<Option<Segments>> {
        let p = run_dir.as_ref().join(SEGMENTS_FILE);
        match fs::read(&p) {
            Ok(b) => Ok(Some(serde_json::from_slice(&b).with_context(|| p.display().to_string())?)),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    /// Writes `segments.json`; with one segment the file is removed (one camera position).
    pub fn save(&self, run_dir: impl AsRef<Path>) -> Result<()> {
        let p = run_dir.as_ref().join(SEGMENTS_FILE);
        if self.segments.len() <= 1 {
            match fs::remove_file(&p) {
                Err(e) if e.kind() != ErrorKind::NotFound => return Err(e.into()),
                _ => return Ok(()),
            }
        }
        crate::write_json(&p, self)
    }
}

/// The directory of camera segment k of a run: the run itself for 0, else `cam<k>/`.
pub fn cam_dir(run_dir: impl AsRef<Path>, k: usize) -> PathBuf {
    if k == 0 { run_dir.as_ref().to_path_buf() } else { run_dir.as_ref().join(format!("cam{k}")) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segment_of_frame() {
        let s = Segments {
            segments: vec![
                Segment { cam: 0, parts: vec![1, 2], first_frame: 0, end_frame: 100, ..Default::default() },
                Segment { cam: 1, parts: vec![3], first_frame: 100, end_frame: 150, ..Default::default() },
            ],
        };
        assert_eq!(s.of_frame(0).unwrap().cam, 0);
        assert_eq!(s.of_frame(99).unwrap().cam, 0);
        assert_eq!(s.of_frame(100).unwrap().cam, 1);
        assert_eq!(s.of_frame(149).unwrap().cam, 1);
        assert_eq!(cam_dir("/r", 0), PathBuf::from("/r"));
        assert_eq!(cam_dir("/r", 2), PathBuf::from("/r/cam2"));
    }
}
