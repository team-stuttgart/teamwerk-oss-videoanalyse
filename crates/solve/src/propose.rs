//! `hb propose`: a camera model for the run's keyframes comes from the user's confirmed
//! clicks (from 4 points; without the flagged outliers) or, without clicks, from an already
//! calibrated game recorded from the same camera position (`--from`, see transfer.rs). Every
//! catalogue point is projected into keyframes where it is visible: one keyframe with the
//! point near the image centre and one with the point near the border (supports the
//! distortion estimate). Proposals are stored in annotations.json with `proposed: true`;
//! `hb solve` ignores them until the user confirms them. The model is written to
//! calibration_guess.json, so the viewer can draw the court lines before the camera is
//! computed.

use std::collections::HashSet;

use anyhow::Result;
use hb_annotations::Annotation;
use hb_bundle::PointObservations;
use hb_camera::Intrinsics;
use hb_geometry::{CalibrationCamera, CalibrationKeyframe, Optimizer, PointRow, Report, SkippedAnnotation};
use hb_kfdata::Set;
use hb_la::{Mat3, V2, Vec2, Vec3};
use hb_usererr::user_err;
use serde::Serialize;

use crate::{rotation_average, solve};

pub const MARGIN_PX: f64 = 40.0;
/// normalised distance from the image centre for the "border" proposal
pub const EDGE_MIN_RADIUS: f64 = 0.55;
/// confirmed points for proposals from clicks
pub const MIN_CLICKS: usize = 4;

/// Model is a camera for the run's keyframes: rotations in keyframe order (court -> camera).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Model {
    pub intr: Intrinsics,
    pub c: Vec3,
    pub rs: Vec<Mat3>,
}

/// Summary of the camera used for the proposals.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProposeInfo {
    /// "klicks" or the directory of the reference game
    pub source: String,
    /// name and frame of the excluded clicks
    pub outliers_excluded: Vec<Annotation>,
    /// clicks: of the model; reference: of the reference
    pub mean_residual_px: f64,
    /// reference: keyframe pairs used
    pub pairs: i64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Candidate {
    r: f64,
    frame: i64,
    u: f64,
    v: f64,
}

/// model_from_clicks estimates the camera from the confirmed clicks: with at least 6 a full
/// estimate (outliers removed), with 4 or 5 only the pose with the lens of the panorama.
pub fn model_from_clicks(kfs: &Set, confirmed: &[Annotation]) -> Result<(Model, ProposeInfo)> {
    let mut info = ProposeInfo { source: "klicks".into(), ..Default::default() };
    let est: Vec<Annotation> = confirmed
        .iter()
        .filter(|a| hb_court::CATALOG_BY_NAME.contains_key(&a.name) && !a.control && kfs.index_of_frame(a.frame).is_some())
        .cloned()
        .collect();
    if est.len() < MIN_CLICKS {
        return Err(user_err!("Zu wenige bestätigte Punkte ({}, mindestens {}).", est.len(), MIN_CLICKS));
    }
    if est.len() < 6 {
        let mut pts = PointObservations::default();
        for a in &est {
            pts.k.push(kfs.index_of_frame(a.frame).unwrap());
            pts.x.push(hb_court::CATALOG_BY_NAME[&a.name].xyz);
            pts.uv.push([a.u, a.v]);
        }
        let (c, rs, _) = hb_bundle::initialize_from_clicks(&kfs.intr, &kfs.rotations, &pts)
            .map_err(|e| user_err!("Aus den Punkten lässt sich keine Kamera bestimmen: {:#}", e))?;
        let m = Model { intr: kfs.intr, c, rs };
        let mut res = Vec::new();
        for (i, &k) in pts.k.iter().enumerate() {
            let (uv, ok) = hb_camera::project(&m.intr, c, &m.rs[k], pts.x[i]);
            if ok {
                res.push(uv.sub(pts.uv[i]).norm());
            }
        }
        if !res.is_empty() {
            info.mean_residual_px = hb_la::mean(&res);
        }
        return Ok((m, info));
    }
    // The "both halves" rule protects the final calibration; proposals only need a usable camera.
    let mut calib = solve(kfs, &est, false, false)?;
    let mut outliers: HashSet<(String, i64)> = HashSet::new();
    for p in &calib.points {
        if !p.control && p.outlier == Some(true) {
            outliers.insert((p.name.clone(), p.frame));
            info.outliers_excluded.push(Annotation { name: p.name.clone(), frame: p.frame, ..Default::default() });
        }
    }
    hb_gocompat::sort::slice(&mut info.outliers_excluded, |a, b| a.name < b.name || (a.name == b.name && a.frame < b.frame));
    if !outliers.is_empty() {
        let clean: Vec<Annotation> =
            est.iter().filter(|a| !outliers.contains(&(a.name.clone(), a.frame))).cloned().collect();
        match solve(kfs, &clean, false, false) {
            Ok(c2) => calib = c2,
            Err(e) if !hb_usererr::is(&e) => return Err(e),
            Err(_) => {} // without the outliers the minimum is not met: keep the first estimate
        }
    }
    info.mean_residual_px = calib.report.mean_residual_px;
    let m = Model {
        intr: calib.camera.intrinsics,
        c: calib.camera.c,
        rs: calib.keyframes.iter().map(|k| hb_camera::matrix_from_quat(k.quat_wxyz)).collect(),
    };
    Ok((m, info))
}

/// Proposals for catalogue points with fewer than per_point confirmed keyframes.
pub fn propose(kfs: &Set, m: &Model, confirmed: &[Annotation], per_point: i64) -> Vec<Annotation> {
    let intr = m.intr;
    let c = m.c;
    let centre: Vec2 = [intr.cx, intr.cy];
    let (w, h) = (intr.width as f64, intr.height as f64);

    let mut out = Vec::new();
    for p in hb_court::CATALOG.iter() {
        let have: HashSet<i64> = confirmed.iter().filter(|a| a.name == p.name).map(|a| a.frame).collect();
        let need = per_point - have.len() as i64;
        if need <= 0 {
            continue;
        }
        let need = need as usize;
        let mut cands = Vec::new();
        for (i, k) in kfs.keyframes.iter().enumerate() {
            if have.contains(&k.frame) {
                continue;
            }
            let (uv, ok) = hb_camera::project(&intr, c, &m.rs[i], p.xyz);
            let (u, v) = (uv[0], uv[1]);
            if ok && MARGIN_PX <= u && u <= w - MARGIN_PX && MARGIN_PX <= v && v <= h - MARGIN_PX {
                cands.push(Candidate { r: uv.sub(centre).div(centre).norm(), frame: k.frame, u, v });
            }
        }
        if cands.is_empty() {
            continue;
        }
        hb_gocompat::sort::slice(&mut cands, |a, b| if a.r != b.r { a.r < b.r } else { a.frame < b.frame });
        let mut picks: Vec<Candidate> = Vec::new();
        if have.is_empty() {
            picks.push(cands[0]); // most central view
        }
        let edge: Vec<Candidate> = cands.iter().filter(|c| c.r >= EDGE_MIN_RADIUS && !picks.contains(c)).copied().collect();
        if !edge.is_empty() && picks.len() < need {
            picks.push(edge[edge.len() - 1]); // nearest to the border
        }
        for c in &cands {
            if picks.len() >= need {
                break;
            }
            if !picks.contains(c) {
                picks.push(*c);
            }
        }
        for c in &picks[..need.min(picks.len())] {
            out.push(Annotation {
                name: p.name.clone(),
                frame: c.frame,
                u: hb_la::round(c.u, 1),
                v: hb_la::round(c.v, 1),
                control: false,
                proposed: true,
            });
        }
    }
    out
}

/// GUESS_FILE is the name of the proposal model in the run (calibration.json format, camera
/// and keyframes only).
pub const GUESS_FILE: &str = "calibration_guess.json";

/// calibration.json written by write_guess: like CalibrationFile, but with `points` as an
/// empty list (Go: `[]PointRow{}`), where CalibrationFile writes null for no points.
#[derive(Serialize)]
struct GuessFile {
    format_version: i64,
    created: String,
    camera: CalibrationCamera,
    #[serde(serialize_with = "hb_gocompat::nil_if_empty")]
    keyframes: Vec<CalibrationKeyframe>,
    points: Vec<PointRow>,
    skipped_annotations: Vec<SkippedAnnotation>,
    report: Report,
    optimizer: Optimizer,
}

fn write_guess(dir: &str, kfs: &Set, m: &Model) -> Result<()> {
    let mut f = GuessFile {
        format_version: hb_geometry::CALIBRATION_FORMAT_VERSION,
        created: String::new(),
        camera: CalibrationCamera {
            intrinsics: m.intr,
            c: m.c,
            panorama_to_court: rotation_average(&kfs.rotations, &m.rs),
            fix_k2: false,
        },
        keyframes: Vec::new(),
        points: Vec::new(),
        skipped_annotations: Vec::new(),
        report: Report::default(),
        optimizer: Optimizer::default(),
    };
    for (i, k) in kfs.keyframes.iter().enumerate() {
        let (pan, tilt, roll) = hb_camera::pan_tilt_roll(&m.rs[i]);
        f.keyframes.push(CalibrationKeyframe {
            index: i as i64,
            frame: k.frame,
            quat_wxyz: hb_camera::quat_from_matrix(&m.rs[i]),
            pan_deg: hb_la::round(pan, 3),
            tilt_deg: hb_la::round(tilt, 3),
            roll_deg: hb_la::round(roll, 3),
        });
    }
    hb_rundir::write_json(std::path::Path::new(&hb_gocompat::join_path(dir, GUESS_FILE)), &f)
}

/// `hb propose`. With at least MIN_CLICKS confirmed points the model comes from the clicks,
/// otherwise from the best matching game of `from`.
pub fn run_propose(run_dir: &str, per_point: i64, from: &[String]) -> Result<()> {
    let out = run_propose_quiet(run_dir, per_point, from)?;
    print!("{out}");
    Ok(())
}

/// `hb propose` returning the console output instead of printing it (for tests).
pub fn run_propose_quiet(run_dir: &str, per_point: i64, from: &[String]) -> Result<String> {
    let run = hb_rundir::load(run_dir)?;
    let kfs = hb_kfdata::load(&run)?;
    let mut store = hb_annotations::load(run.annotations_json())?;
    let confirmed = store.confirmed();
    let n_est = confirmed.iter().filter(|a| !a.control).count();
    let (m, info) = if n_est >= MIN_CLICKS {
        model_from_clicks(&kfs, &confirmed)?
    } else if !from.is_empty() {
        crate::transfer::model_from_references(&run, &kfs, from)?
    } else {
        return Err(user_err!(
            "Für Vorschläge mindestens {} Punkte setzen (bisher {}) oder ein kalibriertes Spiel \
             aus derselben Halle angeben (--from).",
            MIN_CLICKS,
            n_est
        ));
    };
    let props = propose(&kfs, &m, &confirmed, per_point);
    let n_old = store.items.len() - confirmed.len();
    let n_props = props.len();
    store.items = confirmed;
    store.items.extend(props);
    store.save()?;
    write_guess(&run.dir.to_string_lossy(), &kfs, &m)?;
    let mut o = String::new();
    if !info.outliers_excluded.is_empty() {
        o.push_str("Für die Vorschläge nicht verwendet (auffällig, bitte prüfen):\n");
        for a in &info.outliers_excluded {
            o.push_str(&format!("  {}  Frame {}\n", a.name, a.frame));
        }
    }
    if info.source == "klicks" {
        o.push_str(&format!("Kameramodell aus {} Punkten: mittlerer Restfehler {:.2} px\n", n_est, info.mean_residual_px));
    } else {
        o.push_str(&format!("Kameramodell übernommen aus {} ({} Bildpaare)\n", info.source, info.pairs));
    }
    if n_old > 0 {
        o.push_str(&format!("{n_old} alte offene Vorschläge ersetzt.\n"));
    }
    o.push_str(&format!("{} Vorschläge gespeichert in {}\n", n_props, run.annotations_json().display()));
    Ok(o)
}
