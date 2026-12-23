//! Reads and writes keyframes.json and keyframe_matches.npz (the outputs of `hb keyframes`
//! used by annotate, solve, propose and track). Rotations here live in the panorama frame.
//! Port of internal/kfdata.

use anyhow::Result;
use hb_bundle::FeatureMatches;
use hb_camera::{Intrinsics, Quat};
use hb_la::{Mat3, Vec2};
use hb_rundir::Run;
use hb_usererr::user_err;
use serde::{Deserialize, Serialize};

pub const FORMAT_VERSION: i64 = 1;

/// One entry of keyframes.json.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Keyframe {
    pub index: i64,
    pub frame: i64,
    pub time_s: f64,
    pub file: String,
    pub sharpness: f64,
    pub inlier_ratio: f64,
    pub quat_wxyz: Quat,
    pub pan_deg: f64,
    pub tilt_deg: f64,
    pub roll_deg: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Coverage {
    pub keyframe_pan_min_deg: f64,
    pub keyframe_pan_max_deg: f64,
    pub visible_pan_min_deg: f64,
    pub visible_pan_max_deg: f64,
    pub visible_pan_range_deg: f64,
    pub complete: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Panorama {
    pub file: String,
    pub pan_min_deg: f64,
    pub pan_max_deg: f64,
    pub tilt_min_deg: f64,
    pub tilt_max_deg: f64,
    pub deg_per_px: f64,
    pub width: i64,
    pub height: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CoarseTrack {
    pub samples: i64,
    pub ok: i64,
    pub resets: i64,
    pub relocalised: i64,
    pub step_s: f64,
    /// 2 if the first pass tracked too few samples and was repeated with its own
    /// intrinsics; first_pass_ok_ratio is then the first pass's share. init: start
    /// intrinsics ("fov", "first_pass" or the file given with --intrinsics).
    #[serde(skip_serializing_if = "hb_gocompat::is_zero_i64")]
    pub passes: i64,
    #[serde(skip_serializing_if = "hb_gocompat::is_zero_f64")]
    pub first_pass_ok_ratio: f64,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub init: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Matching {
    pub pairs: i64,
    pub pairs_dropped: i64,
    pub unconnected: i64,
    pub matches: i64,
    pub median_residual_px: Option<f64>,
}

/// The content of keyframes.json.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct File {
    pub format_version: i64,
    pub intrinsics: Intrinsics,
    #[serde(serialize_with = "hb_gocompat::nil_if_empty", deserialize_with = "hb_gocompat::null_as_empty")]
    pub keyframes: Vec<Keyframe>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub coverage: Option<Coverage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub panorama: Option<Panorama>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub coarse_track: Option<CoarseTrack>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub matching: Option<Matching>,
}

/// The loaded keyframe data.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Set {
    pub intr: Intrinsics,
    pub keyframes: Vec<Keyframe>,
    /// panorama frame -> camera
    pub rotations: Vec<Mat3>,
    pub matches: FeatureMatches,
}

impl Set {
    /// The keyframe index of a frame number.
    pub fn index_of_frame(&self, frame: i64) -> Option<usize> {
        self.keyframes.iter().position(|k| k.frame == frame)
    }
}

/// Reads keyframes.json and (if present) keyframe_matches.npz of a run.
pub fn load(run: &Run) -> Result<Set> {
    let f: File = hb_rundir::read_json(&run.keyframes_json(), "keyframes.json (zuerst `hb keyframes` ausführen)")?;
    if f.format_version != FORMAT_VERSION {
        return Err(user_err!("Unbekannte Formatversion {} in {}", f.format_version, run.keyframes_json().display()));
    }
    let rotations = f.keyframes.iter().map(|k| hb_camera::matrix_from_quat(k.quat_wxyz)).collect();
    let mut s = Set { intr: f.intrinsics, keyframes: f.keyframes, rotations, matches: FeatureMatches::default() };
    if hb_rundir::exists(&run.keyframe_matches()) {
        s.matches = read_matches(&run.keyframe_matches().display().to_string())?;
    }
    Ok(s)
}

/// Reads keyframe_matches.npz (arrays ka, kb, pa, pb).
pub fn read_matches(path: &str) -> Result<FeatureMatches> {
    let z = hb_npz::read(path)?;
    for k in ["ka", "kb", "pa", "pb"] {
        if !z.contains_key(k) {
            return Err(user_err!("{}: Feld {} fehlt", path, k));
        }
    }
    let idx = |name: &str| z[name].ints().into_iter().map(|v| v as usize).collect::<Vec<_>>();
    let pts = |name: &str| -> Vec<Vec2> {
        let a = &z[name];
        (0..a.data.len() / 2).map(|i| [a.data[2 * i], a.data[2 * i + 1]]).collect()
    };
    let m = FeatureMatches { ka: idx("ka"), kb: idx("kb"), pa: pts("pa"), pb: pts("pb") };
    if m.kb.len() != m.ka.len() || m.pa.len() != m.ka.len() || m.pb.len() != m.ka.len() {
        return Err(user_err!("{}: Feldlängen passen nicht zusammen", path));
    }
    Ok(m)
}

/// Writes keyframe_matches.npz.
pub fn write_matches(path: &str, m: &FeatureMatches) -> Result<()> {
    let n = m.len() as i64;
    let flat = |p: &[Vec2]| p.iter().flat_map(|q| [q[0], q[1]]).collect::<Vec<f64>>();
    let ints = |v: &[usize]| v.iter().map(|&x| x as f64).collect::<Vec<f64>>();
    hb_npz::write(
        path,
        &[
            hb_npz::Entry { name: "ka".into(), shape: vec![n], data: ints(&m.ka), int: true },
            hb_npz::Entry { name: "kb".into(), shape: vec![n], data: ints(&m.kb), int: true },
            hb_npz::Entry { name: "pa".into(), shape: vec![n, 2], data: flat(&m.pa), int: false },
            hb_npz::Entry { name: "pb".into(), shape: vec![n, 2], data: flat(&m.pb), int: false },
        ],
    )
}
