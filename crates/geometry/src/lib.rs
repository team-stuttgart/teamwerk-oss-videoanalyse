//! The public geometry interface for later phases: pixel <-> court per frame.
//! Port of internal/geometry.
//!
//! ```text
//! geo = geometry::load_calibration(run_dir)?
//! geo.pixel_to_court(frame, u, v)      -> (x, y) on the floor, ok
//! geo.court_to_pixel(frame, x, y, z)   -> (u, v), ok
//! ```
//!
//! Needs only calibration.json and poses.csv; nothing is recomputed.

use std::collections::HashMap;
use std::fs;
use std::io::{BufReader, ErrorKind};
use std::path::Path;

use anyhow::{Result, anyhow};
use hb_camera::{Intrinsics, Quat};
use hb_la::{Mat3, V3, Vec2, Vec3};
use hb_usererr::user_err;
use serde::ser::SerializeMap;
use serde::{Deserialize, Serialize, Serializer};

pub const CALIBRATION_FORMAT_VERSION: i64 = 1;
pub const STATUS_OK: &str = "ok";
pub const STATUS_INTERPOLATED: &str = "interpoliert";
pub const STATUS_FAILED: &str = "fehlgeschlagen";

// ---------------------------------------------------------------------------
// calibration.json
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CalibrationCamera {
    pub intrinsics: Intrinsics,
    #[serde(rename = "C")]
    pub c: Vec3,
    /// M with R_court = R_panorama M
    pub panorama_to_court: Mat3,
    pub fix_k2: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CalibrationKeyframe {
    pub index: i64,
    pub frame: i64,
    /// court -> camera
    pub quat_wxyz: Quat,
    pub pan_deg: f64,
    pub tilt_deg: f64,
    pub roll_deg: f64,
}

/// One assignment in the report. Estimation points carry `outlier`, control points
/// `deviation_m` (None if the click misses the floor).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct PointRow {
    pub name: String,
    pub frame: i64,
    pub u: f64,
    pub v: f64,
    pub control: bool,
    pub residual_px: Option<f64>,
    pub outlier: Option<bool>,
    pub deviation_m: Option<f64>,
}

/// Writes deviation_m only for control points (as the Python version did). Go marshals a
/// map here, so the keys come out sorted.
impl Serialize for PointRow {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut m = s.serialize_map(Some(7))?;
        m.serialize_entry("control", &self.control)?;
        if self.control {
            m.serialize_entry("deviation_m", &self.deviation_m)?;
        }
        m.serialize_entry("frame", &self.frame)?;
        m.serialize_entry("name", &self.name)?;
        if !self.control {
            m.serialize_entry("outlier", &(self.outlier == Some(true)))?;
        }
        m.serialize_entry("residual_px", &self.residual_px)?;
        m.serialize_entry("u", &self.u)?;
        m.serialize_entry("v", &self.v)?;
        m.end()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SkippedAnnotation {
    pub name: String,
    pub frame: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MeanResidualCriterion {
    pub value_px: f64,
    pub limit_px: f64,
    pub met: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ControlCriterion {
    pub count: i64,
    pub min_count: i64,
    pub misses_floor: i64,
    pub mean_deviation_m: Option<f64>,
    pub limit_m: f64,
    pub met: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Criteria {
    pub mean_residual: MeanResidualCriterion,
    pub control_points: ControlCriterion,
    pub met: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Report {
    pub n_estimation_assignments: i64,
    pub n_estimation_points: i64,
    pub mean_residual_px: f64,
    pub median_residual_px: f64,
    pub outlier_limit_px: f64,
    pub n_outliers: i64,
    pub criteria: Criteria,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Optimizer {
    pub success: bool,
    pub message: String,
    pub cost: f64,
    pub feature_median_residual_px: Option<f64>,
}

/// The content of calibration.json (format version 1).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CalibrationFile {
    pub format_version: i64,
    pub created: String,
    pub camera: CalibrationCamera,
    #[serde(serialize_with = "hb_gocompat::nil_if_empty", deserialize_with = "hb_gocompat::null_as_empty")]
    pub keyframes: Vec<CalibrationKeyframe>,
    #[serde(serialize_with = "hb_gocompat::nil_if_empty", deserialize_with = "hb_gocompat::null_as_empty")]
    pub points: Vec<PointRow>,
    #[serde(deserialize_with = "hb_gocompat::null_as_empty")]
    pub skipped_annotations: Vec<SkippedAnnotation>,
    pub report: Report,
    pub optimizer: Optimizer,
}

/// The part of calibration.json needed for geometry.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Calibration {
    pub intr: Intrinsics,
    pub c: Vec3,
    /// frame number -> court -> camera
    pub keyframe_rotations: HashMap<i64, Mat3>,
    pub pano_to_court: Mat3,
    pub median_residual_px: f64,
    pub raw: CalibrationFile,
}

/// Converts the file content.
pub fn from_file(d: CalibrationFile) -> Result<Calibration> {
    if d.format_version != CALIBRATION_FORMAT_VERSION {
        return Err(user_err!("Unbekannte Formatversion von calibration.json: {}", d.format_version));
    }
    let rots = d.keyframes.iter().map(|k| (k.frame, hb_camera::matrix_from_quat(k.quat_wxyz))).collect();
    Ok(Calibration {
        intr: d.camera.intrinsics,
        c: d.camera.c,
        keyframe_rotations: rots,
        pano_to_court: d.camera.panorama_to_court,
        median_residual_px: d.report.median_residual_px,
        raw: d,
    })
}

/// Reads calibration.json.
pub fn read_calibration(path: &Path) -> Result<Calibration> {
    let d: CalibrationFile = hb_rundir::read_json(path, "calibration.json (zuerst `hb solve` ausführen)")?;
    from_file(d)
}

// ---------------------------------------------------------------------------
// poses.csv
// ---------------------------------------------------------------------------

/// The camera rotation of one frame. `r` is None for failed frames.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Pose {
    pub frame: i64,
    pub time_s: f64,
    pub r: Option<Mat3>,
    pub status: String,
    pub inliers: i64,
}

pub const POSES_COLUMNS: [&str; 11] =
    ["frame", "time_s", "qw", "qx", "qy", "qz", "pan_deg", "tilt_deg", "roll_deg", "status", "inliers"];

fn f(v: f64, prec: usize) -> String {
    format!("{v:.prec$}")
}

/// Writes poses.csv atomically.
pub fn write_poses(path: &Path, poses: &[Pose]) -> Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let fh = fs::File::create(&tmp)?;
    let mut w = hb_gocompat::csv::Writer::new(std::io::BufWriter::new(fh));
    w.write(&POSES_COLUMNS)?;
    for p in poses {
        let mut row = vec![p.frame.to_string(), f(p.time_s, 4)];
        match &p.r {
            None => row.extend(std::iter::repeat_n(String::new(), 7)),
            Some(r) => {
                let q = hb_camera::quat_from_matrix(r);
                let (pan, tilt, roll) = hb_camera::pan_tilt_roll(r);
                row.extend([f(q[0], 9), f(q[1], 9), f(q[2], 9), f(q[3], 9), f(pan, 4), f(tilt, 4), f(roll, 4)]);
            }
        }
        row.push(p.status.clone());
        row.push(p.inliers.to_string());
        w.write(&row)?;
    }
    w.flush()?;
    drop(w);
    fs::rename(&tmp, path)?;
    Ok(())
}

/// The pose as [`read_poses`] returns it after [`write_poses`]: time and quaternion rounded
/// as in poses.csv (time 4, quaternion 9 decimals), no rotation for a failed frame. For a
/// step that takes the poses straight from `hb track`: the same values as from the file.
pub fn stored_pose(p: &Pose) -> Pose {
    let round = |v: f64, prec: usize| f(v, prec).parse::<f64>().unwrap_or(v);
    let mut out = Pose { frame: p.frame, time_s: round(p.time_s, 4), r: None, status: p.status.clone(), inliers: p.inliers };
    if let Some(r) = &p.r
        && p.status != STATUS_FAILED
    {
        let q = hb_camera::quat_from_matrix(r).map(|v| round(v, 9));
        out.r = Some(hb_camera::matrix_from_quat(q));
    }
    out
}

/// Go `strconv.Atoi` with its error text.
fn atoi(s: &str) -> Result<i64> {
    s.parse::<i64>().map_err(|_| anyhow!("strconv.Atoi: parsing {}: invalid syntax", hb_gocompat::quote(s)))
}

/// Go `strconv.ParseFloat(s, 64)` with its error text.
fn parse_float(s: &str) -> Result<f64> {
    s.parse::<f64>().map_err(|_| anyhow!("strconv.ParseFloat: parsing {}: invalid syntax", hb_gocompat::quote(s)))
}

/// Reads poses.csv, indexed by frame number.
pub fn read_poses(path: &Path) -> Result<HashMap<i64, Pose>> {
    let fh = match fs::File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == ErrorKind::NotFound => {
            return Err(user_err!("poses.csv fehlt (zuerst `hb track` ausführen): {}", path.display()));
        }
        Err(e) => return Err(e.into()),
    };
    let ctx = |e: anyhow::Error| anyhow!("{}: {:#}", path.display(), e);
    let mut r = hb_gocompat::csv::Reader::new(BufReader::new(fh));
    let header = r.read().map_err(ctx)?.ok_or_else(|| anyhow!("{}: EOF", path.display()))?;
    let mut col: HashMap<String, usize> = HashMap::new();
    for (i, h) in header.iter().enumerate() {
        col.insert(h.clone(), i);
    }
    for c in POSES_COLUMNS {
        if !col.contains_key(c) {
            return Err(anyhow!("{}: Spalte {} fehlt", path.display(), c));
        }
    }
    let mut out = HashMap::new();
    while let Some(row) = r.read().map_err(ctx)? {
        let frame = atoi(&row[col["frame"]]);
        let t = parse_float(&row[col["time_s"]]);
        let (frame, t) = match (frame, t) {
            (Ok(a), Ok(b)) => (a, b),
            (a, b) => {
                let msgs: Vec<String> = [a.err(), b.err()].into_iter().flatten().map(|e| e.to_string()).collect();
                return Err(anyhow!("{}: {}", path.display(), msgs.join("\n")));
            }
        };
        let mut p = Pose { frame, time_s: t, status: row[col["status"]].clone(), ..Default::default() };
        let s = &row[col["inliers"]];
        if !s.is_empty() {
            p.inliers = s.parse().unwrap_or(0);
        }
        if p.status != STATUS_FAILED && !row[col["qw"]].is_empty() {
            let mut q: Quat = [0.0; 4];
            for (i, k) in ["qw", "qx", "qy", "qz"].iter().enumerate() {
                q[i] = parse_float(&row[col[*k]]).map_err(ctx)?;
            }
            p.r = Some(hb_camera::matrix_from_quat(q));
        }
        out.insert(frame, p);
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Court geometry per frame
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
pub struct CourtGeometry {
    /// the camera of the run (camera segment 0)
    pub calibration: Calibration,
    pub poses: HashMap<i64, Pose>,
    /// further camera segments (change video-parts): first frame and camera, ascending
    pub segments: Vec<(i64, Calibration)>,
}

impl CourtGeometry {
    /// The lens of camera segment 0; per frame see [`CourtGeometry::intr_at`].
    pub fn intr(&self) -> Intrinsics {
        self.calibration.intr
    }

    /// The camera centre of camera segment 0; per frame see [`CourtGeometry::c_at`].
    pub fn c(&self) -> Vec3 {
        self.calibration.c
    }

    /// The camera of the segment a frame belongs to.
    pub fn calibration_at(&self, frame: i64) -> &Calibration {
        self.segments.iter().rev().find(|(f, _)| *f <= frame).map_or(&self.calibration, |(_, c)| c)
    }

    /// The camera segment of a frame (0 = the run's own camera).
    pub fn segment_of(&self, frame: i64) -> usize {
        self.segments.iter().filter(|(f, _)| *f <= frame).count()
    }

    /// The lens at a frame (its camera segment).
    pub fn intr_at(&self, frame: i64) -> Intrinsics {
        self.calibration_at(frame).intr
    }

    /// The camera centre at a frame (its camera segment).
    pub fn c_at(&self, frame: i64) -> Vec3 {
        self.calibration_at(frame).c
    }

    /// Rotation of a frame; None if the frame is unknown or failed.
    pub fn rotation(&self, frame: i64) -> Option<Mat3> {
        let p = self.poses.get(&frame)?;
        if p.status == STATUS_FAILED {
            return None;
        }
        p.r
    }

    /// Status of a frame ("" if the frame was not tracked).
    pub fn status(&self, frame: i64) -> &str {
        self.poses.get(&frame).map(|p| p.status.as_str()).unwrap_or("")
    }

    /// The floor position (x, y) in metres seen at pixel (u, v); ok false means
    /// "keine Position".
    pub fn pixel_to_court(&self, frame: i64, u: f64, v: f64) -> (Vec2, bool) {
        let Some(r) = self.rotation(frame) else {
            return ([0.0; 2], false);
        };
        self.pixel_to_court_r(frame, &r, u, v)
    }

    /// [`CourtGeometry::pixel_to_court`] with the camera rotation r of the frame given.
    pub fn pixel_to_court_r(&self, frame: i64, r: &Mat3, u: f64, v: f64) -> (Vec2, bool) {
        let (p, ok) = hb_camera::pixel_to_court(&self.intr_at(frame), self.c_at(frame), r, u, v, 0.0);
        (p.xy(), ok)
    }

    /// The pixel of the court point (x, y, z); ok is false if the frame failed or the point
    /// is behind the camera.
    pub fn court_to_pixel(&self, frame: i64, x: f64, y: f64, z: f64) -> (Vec2, bool) {
        let Some(r) = self.rotation(frame) else {
            return ([0.0; 2], false);
        };
        self.court_to_pixel_r(frame, &r, x, y, z)
    }

    /// [`CourtGeometry::court_to_pixel`] with the camera rotation r of the frame given.
    pub fn court_to_pixel_r(&self, frame: i64, r: &Mat3, x: f64, y: f64, z: f64) -> (Vec2, bool) {
        hb_camera::project(&self.intr_at(frame), self.c_at(frame), r, [x, y, z])
    }

    /// The court position (x, y) seen at pixel (u, v) at height z above the floor (e.g.
    /// a head at 1.75 m); ok false means "keine Position".
    pub fn pixel_to_court_at(&self, frame: i64, u: f64, v: f64, z: f64) -> (Vec2, bool) {
        let Some(r) = self.rotation(frame) else {
            return ([0.0; 2], false);
        };
        let (p, ok) = hb_camera::pixel_to_court(&self.intr_at(frame), self.c_at(frame), &r, u, v, z);
        (p.xy(), ok)
    }

    /// Apparent standing height of a person whose foot point lies on the floor at (x, y)
    /// and whose box top is at pixel (u, v_top): the height at which the ray through the
    /// box top passes the vertical through (x, y). A standing person gives their body
    /// height; someone seated or behind a table (feet hidden, the box ends above the
    /// floor, so (x, y) lies too far from the camera) gives much less. None if the frame
    /// failed or the ray is vertical.
    pub fn apparent_height(&self, frame: i64, x: f64, y: f64, u: f64, v_top: f64) -> Option<f64> {
        let r = self.rotation(frame)?;
        let d = hb_camera::pixel_to_world_ray(&self.intr_at(frame), &r, [u, v_top]);
        let c = self.c_at(frame);
        let hd2 = d[0] * d[0] + d[1] * d[1];
        if hd2 < 1e-12 {
            return None;
        }
        // Point on the ray closest to the vertical line through (x, y).
        let s = ((x - c[0]) * d[0] + (y - c[1]) * d[1]) / hd2;
        Some(c[2] + s * d[2])
    }
}

/// Reads calibration.json and poses.csv of a run directory.
pub fn load_calibration(run_dir: impl AsRef<Path>) -> Result<CourtGeometry> {
    let run_dir = run_dir.as_ref();
    let mut g = load_cameras(run_dir)?;
    g.poses = read_poses(std::path::Path::new(&hb_gocompat::join_path(&run_dir.to_string_lossy(), "poses.csv")))?;
    Ok(g)
}

/// The cameras of a run without poses: calibration.json and those of further camera
/// segments (change video-parts).
pub fn load_cameras(run_dir: impl AsRef<Path>) -> Result<CourtGeometry> {
    let run_dir = run_dir.as_ref();
    let c = read_calibration(std::path::Path::new(&hb_gocompat::join_path(&run_dir.to_string_lossy(), "calibration.json")))?;
    let mut segments = Vec::new();
    if let Some(segs) = hb_rundir::Segments::load(run_dir)? {
        for s in segs.segments.iter().filter(|s| s.cam > 0) {
            let dir = hb_rundir::cam_dir(run_dir, s.cam);
            let k = read_calibration(&dir.join("calibration.json")).map_err(|_| {
                user_err!(
                    "Feldpunkte für Teil {} fehlen (Kamera-Abschnitt {}, {})",
                    s.parts.first().copied().unwrap_or(1),
                    s.cam,
                    dir.display()
                )
            })?;
            segments.push((s.first_frame, k));
        }
    }
    Ok(CourtGeometry { calibration: c, poses: HashMap::new(), segments })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_pose_is_the_pose_read_back() {
        let poses: Vec<Pose> = (0..200)
            .map(|i| {
                let a = i as f64;
                let status = match i % 7 {
                    0 => STATUS_FAILED,
                    1 => STATUS_INTERPOLATED,
                    _ => STATUS_OK,
                };
                Pose {
                    frame: i,
                    time_s: a / 29.557,
                    r: (i % 11 != 0).then(|| hb_camera::matrix_from_pan_tilt_roll(a * 0.731, -12.0 + a * 0.013, 0.4)),
                    status: status.into(),
                    inliers: 50 + i,
                }
            })
            .collect();
        let path = std::env::temp_dir().join(format!("hb_geometry_stored_{}.csv", std::process::id()));
        write_poses(&path, &poses).unwrap();
        let back = read_poses(&path).unwrap();
        let _ = fs::remove_file(&path);
        for p in &poses {
            assert_eq!(stored_pose(p), back[&p.frame], "frame {}", p.frame);
        }
    }
}
