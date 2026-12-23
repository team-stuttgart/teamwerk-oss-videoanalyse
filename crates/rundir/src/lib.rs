//! The run directory: all outputs of one analysis run, described by run.json.
//! Port of internal/rundir.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use hb_usererr::user_err;

pub mod parts;
pub use parts::{PARTS_FILE, Part, Parts, ffmpeg_input, is_parts, missing_part};
pub mod progress;
pub use progress::{PROGRESS_PREFIX, parse_progress, report_progress};
pub mod segments;
pub use segments::{SEGMENTS_FILE, SPLITS_FILE, Segment, Segments, cam_dir, camera_splits, set_camera_split};

pub const FORMAT_VERSION: i64 = 1;

/// The source video (stored in run.json).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VideoInfo {
    pub path: String,
    pub width: i64,
    pub height: i64,
    pub frame_count: i64,
    /// average frame rate (frames / duration)
    pub fps: f64,
    /// nominal frame rate of the stream (used for output videos)
    pub fps_nominal: f64,
    pub variable_frame_rate: bool,
}

/// How hb detect ran.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DetectInfo {
    pub backend: String,
    pub profile: String,
    /// people detected in every n-th frame
    pub person_step: i64,
    pub ms_per_frame: f64,
    pub model: String,
}

/// One run directory.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Run {
    pub dir: PathBuf,
    pub video: VideoInfo,
    pub start_s: Option<f64>,
    pub end_s: Option<f64>,
    /// how hb detect ran (None before the first run)
    pub detect: Option<DetectInfo>,
}

#[derive(Serialize, Deserialize)]
struct RunFile {
    #[serde(default)]
    format_version: i64,
    #[serde(default)]
    video: VideoInfo,
    #[serde(default)]
    start_s: Option<f64>,
    #[serde(default)]
    end_s: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    detect: Option<DetectInfo>,
}

macro_rules! paths {
    ($($fn:ident => $name:literal),* $(,)?) => {
        $(pub fn $fn(&self) -> PathBuf { PathBuf::from(hb_gocompat::join_path(&self.dir.to_string_lossy(), $name)) })*
    };
}

impl Run {
    paths! {
        run_json => "run.json",
        keyframes_json => "keyframes.json",
        keyframes_dir => "keyframes",
        keyframe_matches => "keyframe_matches.npz",
        panorama => "panorama.jpg",
        annotations_json => "annotations.json",
        calibration_json => "calibration.json",
        poses_csv => "poses.csv",
        overlay_mp4 => "overlay.mp4",
        snapshots_dir => "snapshots",
        shots_json => "shots.json",
        analysis_mp4 => "analysis.mp4",
        shotmap_png => "shotmap.png",
        detections_csv => "detections.csv",
        crops_bin => "crops.bin",
        embeddings_bin => "embeddings.bin",
        ball_candidates_csv => "ball_candidates.csv",
        detect_progress => "detect_progress.txt",
        teams_json => "teams.json",
        tracks_csv => "tracks.csv",
        jerseys_json => "jerseys.json",
        player_edits_json => "player_edits.json",
        ball_csv => "ball.csv",
        flights_json => "flights.json",
        goals_json => "goals.json",
        scenes_json => "scenes.json",
        scene_edits_json => "scene_edits.json",
        goal_edits_json => "goal_edits.json",
        phases_json => "phases.json",
        stats_dir => "stats",
        tracking_mp4 => "tracking.mp4",
    }

    /// The video parts of the run (change video-parts); None for a run with one video.
    pub fn parts(&self) -> Option<Parts> {
        if !is_parts(&self.video.path) {
            return None;
        }
        Parts::load(&self.video.path).ok()
    }

    /// Frames where a new video part begins (empty for one video).
    pub fn part_boundaries(&self) -> Vec<i64> {
        self.parts().map(|p| p.boundaries()).unwrap_or_default()
    }

    /// Times where a new video part begins, s (empty for one video).
    pub fn part_boundary_times(&self) -> Vec<f64> {
        self.parts().map(|p| p.boundary_times()).unwrap_or_default()
    }

    /// Start of the run's time range (0 if open).
    pub fn start(&self) -> f64 {
        self.start_s.unwrap_or(0.0)
    }

    /// Writes run.json (creating the directory).
    pub fn save(&self) -> Result<()> {
        fs::create_dir_all(&self.dir)?;
        write_json(
            &self.run_json(),
            &RunFile {
                format_version: FORMAT_VERSION,
                video: self.video.clone(),
                start_s: self.start_s,
                end_s: self.end_s,
                detect: self.detect.clone(),
            },
        )
    }
}

/// Writes a new run.json.
pub fn create(dir: impl AsRef<Path>, video: VideoInfo, start_s: Option<f64>, end_s: Option<f64>) -> Result<Run> {
    let r = Run { dir: dir.as_ref().to_path_buf(), video, start_s, end_s, detect: None };
    r.save()?;
    Ok(r)
}

/// Reads run.json of an existing run directory.
pub fn load(dir: impl AsRef<Path>) -> Result<Run> {
    let dir = dir.as_ref();
    let p = PathBuf::from(hb_gocompat::join_path(&dir.to_string_lossy(), "run.json"));
    let data = match fs::read(&p) {
        Ok(d) => d,
        Err(e) if e.kind() == ErrorKind::NotFound => {
            return Err(user_err!("Kein Run-Verzeichnis (run.json fehlt): {}", dir.display()));
        }
        Err(e) => return Err(e.into()),
    };
    let f: RunFile = serde_json::from_slice(&data).with_context(|| p.display().to_string())?;
    if f.format_version != FORMAT_VERSION {
        return Err(user_err!("Unbekannte Formatversion {} in {}", f.format_version, p.display()));
    }
    Ok(Run { dir: dir.to_path_buf(), video: f.video, start_s: f.start_s, end_s: f.end_s, detect: f.detect })
}

/// Writes indented JSON atomically (temporary file + rename), like Go's MarshalIndent.
pub fn write_json<T: ?Sized + Serialize>(path: &Path, v: &T) -> Result<()> {
    let data = hb_gocompat::json_marshal_indent(v, "  ")?;
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    fs::write(&tmp, data)?;
    fs::rename(&tmp, path)?;
    Ok(())
}

/// Decodes a JSON file; a missing file is a user error naming `what`.
pub fn read_json<T: DeserializeOwned>(path: &Path, what: &str) -> Result<T> {
    let data = match fs::read(path) {
        Ok(d) => d,
        Err(e) if e.kind() == ErrorKind::NotFound => {
            return Err(user_err!("{} fehlt: {}", what, path.display()));
        }
        Err(e) => return Err(e.into()),
    };
    serde_json::from_slice(&data).with_context(|| path.display().to_string())
}

/// Reports whether a regular file exists.
pub fn exists(path: &Path) -> bool {
    fs::metadata(path).map(|m| m.is_file()).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_run_json() {
        let dir = std::env::temp_dir().join(format!("hb-rundir-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let v = VideoInfo { path: "/x.mp4".into(), width: 1280, height: 720, frame_count: 10, fps: 29.97, fps_nominal: 30.0, variable_frame_rate: false };
        let r = create(&dir, v.clone(), Some(0.0), None).unwrap();
        let text = fs::read_to_string(r.run_json()).unwrap();
        assert!(text.starts_with("{\n  \"format_version\": 1,\n  \"video\": {\n    \"path\": \"/x.mp4\""));
        assert!(text.contains("\"start_s\": 0,\n  \"end_s\": null\n}"));
        let l = load(&dir).unwrap();
        assert_eq!(l.video, v);
        assert_eq!(l.start_s, Some(0.0));
        assert!(hb_usererr::is(&load(dir.join("nope")).unwrap_err()));
        fs::remove_dir_all(&dir).unwrap();
    }
}
