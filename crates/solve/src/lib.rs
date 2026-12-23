//! `hb solve` (camera model from keyframes and clicked court points, accuracy report) and
//! `hb propose` (court point proposals from the current model). Port of internal/solve.

pub mod propose;
pub mod transfer;

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use anyhow::Result;
use hb_annotations::Annotation;
use hb_bundle::PointObservations;
use hb_geometry::{
    CalibrationCamera, CalibrationFile, CalibrationKeyframe, ControlCriterion, Criteria, MeanResidualCriterion,
    Optimizer, PointRow, Report, SkippedAnnotation,
};
use hb_kfdata::Set;
use hb_la::{M3, Mat3, V2, V3};
use hb_usererr::user_err;

pub use propose::{
    EDGE_MIN_RADIUS, GUESS_FILE, MARGIN_PX, MIN_CLICKS, Model, ProposeInfo, model_from_clicks, propose, run_propose,
};
pub use transfer::{model_from_reference, model_from_references};

pub const MIN_POINTS: usize = 8;
pub const MIN_CONTROL: i64 = 3;
pub const MAX_MEAN_RESIDUAL_PX_AT_1280: f64 = 3.0;
pub const MAX_MEAN_CONTROL_M: f64 = 0.5;
pub const OUTLIER_FACTOR: f64 = 3.0;
pub const OUTLIER_MIN_PX: f64 = 5.0;

/// Refuses the estimation with a concrete message if the clicks are insufficient.
pub fn check_minimum(est: &[Annotation]) -> Result<()> {
    let mut names = HashSet::new();
    let mut halves = HashSet::new();
    for a in est {
        names.insert(a.name.as_str());
        // Go indexes the catalogue map: an unknown name gives the zero Point (x = 0, "mitte")
        halves.insert(hb_court::by_name(&a.name).map_or("mitte", |p| p.half()));
    }
    let mut problems = Vec::new();
    if names.len() < MIN_POINTS {
        problems.push(format!(
            "nur {} Feldpunkte als Schätzpunkte zugeordnet, mindestens {} nötig (es fehlen {})",
            names.len(),
            MIN_POINTS,
            MIN_POINTS - names.len()
        ));
    }
    for h in ["links", "rechts"] {
        if !halves.contains(h) {
            let w = if h == "rechts" { "rechten" } else { "linken" };
            problems.push(format!("kein Schätzpunkt in der {w} Spielfeldhälfte"));
        }
    }
    if !problems.is_empty() {
        return Err(user_err!("Schätzung nicht möglich: {}.", problems.join("; ")));
    }
    Ok(())
}

/// M minimising sum |B_k - A_k M|_F: projection of sum A_k^T B_k onto SO(3).
pub(crate) fn rotation_average(a: &[Mat3], b: &[Mat3]) -> Mat3 {
    let mut s: Mat3 = [[0.0; 3]; 3];
    for k in 0..a.len() {
        s = s.madd(&a[k].t().mul(&b[k]));
    }
    hb_la::nearest_rotation(&s)
}

/// Current UTC time as "2006-01-02T15:04:05+00:00".
fn now_utc() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) as i64;
    let (days, rem) = (secs.div_euclid(86400), secs.rem_euclid(86400));
    // civil from days (Howard Hinnant)
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}+00:00", y, m, d, rem / 3600, rem % 3600 / 60, rem % 60)
}

/// Estimates the camera model; returns the content of calibration.json.
/// check=false skips the "8 points in both halves" rule (used for proposals).
pub fn solve(kfs: &Set, anns: &[Annotation], fix_k2: bool, check: bool) -> Result<CalibrationFile> {
    let mut frame_to_k: HashMap<i64, usize> = HashMap::new();
    for (i, k) in kfs.keyframes.iter().enumerate() {
        frame_to_k.insert(k.frame, i);
    }
    let (mut est, mut ctrl, mut skipped) = (Vec::new(), Vec::new(), Vec::new());
    for a in anns {
        if a.proposed {
            continue; // unconfirmed proposals never enter the estimation
        }
        let known = hb_court::by_name(&a.name).is_some();
        let is_kf = frame_to_k.contains_key(&a.frame);
        if !known || !is_kf {
            skipped.push(a);
        } else if a.control {
            ctrl.push(a);
        } else {
            est.push(a);
        }
    }
    if check {
        check_minimum(&est.iter().map(|a| (*a).clone()).collect::<Vec<_>>())?;
    } else if est.len() < 6 {
        return Err(user_err!("Zu wenige Schätzpunkte ({}, mindestens 6).", est.len()));
    }

    let mut pts = PointObservations::default();
    for a in &est {
        pts.k.push(frame_to_k[&a.frame]);
        pts.x.push(hb_court::CATALOG_BY_NAME[&a.name].xyz);
        pts.uv.push([a.u, a.v]);
    }
    let mut intr0 = kfs.intr;
    if fix_k2 {
        intr0.k2 = 0.0;
    }
    let (c0, r0, _) = hb_bundle::initialize_from_clicks(&intr0, &kfs.rotations, &pts)
        .map_err(|e| user_err!("Initialisierung nicht möglich: {}", e))?;
    let mut opt = hb_bundle::default_options();
    opt.fix_k2 = fix_k2;
    let ba = hb_bundle::adjust(&intr0, &r0, &kfs.matches, Some(&pts), Some(c0), opt)?;
    let (intr, c, rs) = (ba.intr, ba.c.unwrap(), &ba.rotations);

    let res = &ba.point_residuals;
    let med = hb_la::median(res);
    let limit = (OUTLIER_FACTOR * med).max(OUTLIER_MIN_PX);
    let mut rows = Vec::new();
    let mut n_out = 0;
    for (i, a) in est.iter().enumerate() {
        let out = res[i] > limit;
        if out {
            n_out += 1;
        }
        rows.push(PointRow {
            name: a.name.clone(),
            frame: a.frame,
            u: a.u,
            v: a.v,
            control: false,
            residual_px: Some(hb_la::round(res[i], 3)),
            outlier: Some(out),
            deviation_m: None,
        });
    }
    let mut devs = Vec::new();
    let mut n_miss = 0;
    for a in &ctrl {
        let x = hb_court::CATALOG_BY_NAME[&a.name].xyz;
        let r = &rs[frame_to_k[&a.frame]];
        let mut row = PointRow { name: a.name.clone(), frame: a.frame, u: a.u, v: a.v, control: true, ..Default::default() };
        let (uv, ok) = hb_camera::project(&intr, c, r, x);
        if ok {
            row.residual_px = Some(hb_la::round(uv.sub([a.u, a.v]).norm(), 3));
        }
        let (hit, ok) = hb_camera::pixel_to_court(&intr, c, r, a.u, a.v, x[2]);
        if ok {
            let d = hit.xy().sub(x.xy()).norm();
            devs.push(d);
            row.deviation_m = Some(hb_la::round(d, 4));
        } else {
            n_miss += 1;
        }
        rows.push(row);
    }

    let mean_res = hb_la::mean(res);
    let res_limit = MAX_MEAN_RESIDUAL_PX_AT_1280 * intr.width as f64 / 1280.0;
    let mut mean_dev = if devs.is_empty() { None } else { Some(hb_la::mean(&devs)) };
    let ctrl_met = ctrl.len() as i64 >= MIN_CONTROL && n_miss == 0 && mean_dev.is_some_and(|m| m <= MAX_MEAN_CONTROL_M);
    if let Some(m) = mean_dev {
        mean_dev = Some(hb_la::round(m, 4));
    }
    let mut crit = Criteria {
        mean_residual: MeanResidualCriterion {
            value_px: hb_la::round(mean_res, 3),
            limit_px: res_limit,
            met: mean_res <= res_limit,
        },
        control_points: ControlCriterion {
            count: ctrl.len() as i64,
            min_count: MIN_CONTROL,
            misses_floor: n_miss,
            mean_deviation_m: mean_dev,
            limit_m: MAX_MEAN_CONTROL_M,
            met: ctrl_met,
        },
        met: false,
    };
    crit.met = crit.mean_residual.met && ctrl_met;

    let name_set: HashSet<&str> = est.iter().map(|a| a.name.as_str()).collect();
    let mut calib = CalibrationFile {
        format_version: hb_geometry::CALIBRATION_FORMAT_VERSION,
        created: now_utc(),
        camera: CalibrationCamera {
            intrinsics: intr,
            c,
            panorama_to_court: rotation_average(&kfs.rotations, rs),
            fix_k2,
        },
        keyframes: Vec::new(),
        points: rows,
        skipped_annotations: Vec::new(),
        report: Report {
            n_estimation_assignments: est.len() as i64,
            n_estimation_points: name_set.len() as i64,
            mean_residual_px: hb_la::round(mean_res, 3),
            median_residual_px: hb_la::round(med, 3),
            outlier_limit_px: hb_la::round(limit, 3),
            n_outliers: n_out,
            criteria: crit,
        },
        optimizer: Optimizer {
            success: ba.success,
            message: ba.message.clone(),
            cost: ba.cost,
            feature_median_residual_px: None,
        },
    };
    if !ba.feature_residuals.is_empty() {
        calib.optimizer.feature_median_residual_px = Some(hb_la::round(hb_la::median(&ba.feature_residuals), 3));
    }
    for (i, k) in kfs.keyframes.iter().enumerate() {
        let (pan, tilt, roll) = hb_camera::pan_tilt_roll(&rs[i]);
        calib.keyframes.push(CalibrationKeyframe {
            index: i as i64,
            frame: k.frame,
            quat_wxyz: hb_camera::quat_from_matrix(&rs[i]),
            pan_deg: hb_la::round(pan, 3),
            tilt_deg: hb_la::round(tilt, 3),
            roll_deg: hb_la::round(roll, 3),
        });
    }
    for a in skipped {
        calib.skipped_annotations.push(SkippedAnnotation { name: a.name.clone(), frame: a.frame });
    }
    Ok(calib)
}

fn yes(b: bool) -> &'static str {
    if b { "erfüllt" } else { "nicht erfüllt" }
}

/// Go `%+.4f`
fn plus4(x: f64) -> String {
    if x.is_sign_negative() || x.is_nan() { format!("{x:.4}") } else { format!("+{x:.4}") }
}

/// Go `%-28s` (pads by runes)
fn pad_right(s: &str, w: usize) -> String {
    let n = s.chars().count();
    if n >= w { s.to_string() } else { format!("{s}{}", " ".repeat(w - n)) }
}

/// Renders the console report of a calibration.
pub fn format_report(c: &CalibrationFile) -> String {
    let i = &c.camera.intrinsics;
    let rep = &c.report;
    let cr = &rep.criteria;
    let mut b = String::new();
    macro_rules! p {
        ($($arg:tt)*) => {{ let _ = writeln!(b, $($arg)*); }};
    }
    p!("Kameramodell:");
    p!("  f = {:.1} px, k1 = {}, k2 = {}, Hauptpunkt ({:.0}, {:.0})", i.f, plus4(i.k1), plus4(i.k2), i.cx, i.cy);
    p!("  Kameraposition C = ({:.2}, {:.2}, {:.2}) m", c.camera.c[0], c.camera.c[1], c.camera.c[2]);
    p!("Schätzpunkte: {} Feldpunkte, {} Zuordnungen", rep.n_estimation_points, rep.n_estimation_assignments);
    p!("  Restfehler: Mittel {:.2} px, Median {:.2} px", rep.mean_residual_px, rep.median_residual_px);
    let mut est: Vec<&PointRow> = c.points.iter().filter(|r| !r.control).collect();
    let ctrl: Vec<&PointRow> = c.points.iter().filter(|r| r.control).collect();
    // sort.SliceStable by residual descending
    est.sort_by(|a, b| {
        let (x, y) = (a.residual_px.unwrap_or(0.0), b.residual_px.unwrap_or(0.0));
        if x > y {
            std::cmp::Ordering::Less
        } else if y > x {
            std::cmp::Ordering::Greater
        } else {
            std::cmp::Ordering::Equal
        }
    });
    for r in &est {
        let flag = if r.outlier == Some(true) { "  <-- auffällig, bitte prüfen" } else { "" };
        p!("    {} Frame {:6}  {:6.2} px{}", pad_right(&r.name, 28), r.frame, r.residual_px.unwrap_or(0.0), flag);
    }
    p!("Kontrollpunkte: {}", ctrl.len());
    for r in &ctrl {
        let d = match r.deviation_m {
            Some(v) => format!("{v:.3} m"),
            None => "trifft den Boden nicht".to_string(),
        };
        p!("    {} Frame {:6}  Abweichung {}", pad_right(&r.name, 28), r.frame, d);
    }
    let cc = &cr.control_points;
    let mean_dev = match cc.mean_deviation_m {
        Some(v) => format!("{v:.3} m"),
        None => "–".to_string(),
    };
    p!("Erfolgskriterien:");
    p!(
        "  mittlerer Restfehler {:.2} px <= {:.1} px: {}",
        cr.mean_residual.value_px,
        cr.mean_residual.limit_px,
        yes(cr.mean_residual.met)
    );
    p!(
        "  Kontrollpunkte mittlere Abweichung {} <= {} m (mindestens {} Kontrollpunkte): {}",
        mean_dev,
        hb_gocompat::format_g(cc.limit_m),
        cc.min_count,
        yes(cc.met)
    );
    p!("  Gesamt: {}", yes(cr.met));
    let n = c.skipped_annotations.len();
    if n > 0 {
        p!("Hinweis: {} Zuordnung(en) übersprungen (Frame ist kein Schlüsselbild mehr oder unbekannter Punktname).", n);
    }
    b.strip_suffix('\n').map(str::to_string).unwrap_or(b)
}

/// Mean residual of the estimation points per video part (change video-parts): a part far above
/// the others hints at a camera moved without a new camera segment.
/// The numbers in the whole game of the parts of a run: 1, 2, … for the game itself, the parts
/// of its segment for a camera segment `cam<k>/` (empty: the same numbers).
fn game_parts(run_dir: &str) -> Vec<usize> {
    let dir = std::path::Path::new(run_dir);
    let Some(game) = dir.parent() else { return Vec::new() };
    let Ok(Some(segs)) = hb_rundir::Segments::load(game) else { return Vec::new() };
    segs.segments
        .iter()
        .find(|s| s.cam > 0 && hb_rundir::cam_dir(game, s.cam) == dir)
        .map(|s| s.parts.clone())
        .unwrap_or_default()
}

/// The part (number in the game) from which on the camera was probably moved: the first part
/// whose residual is on the other side of the limit than the part before.
pub fn moved_from(flags: &[(usize, bool)]) -> Option<usize> {
    if !flags.iter().any(|f| f.1) {
        return None;
    }
    flags.windows(2).find(|w| w[0].1 != w[1].1).map(|w| w[1].0)
}

fn part_residuals(c: &CalibrationFile, parts: &hb_rundir::Parts, game: &[usize]) -> String {
    let mut sum: std::collections::BTreeMap<usize, (f64, usize)> = Default::default();
    for r in c.points.iter().filter(|r| !r.control) {
        if let Some(v) = r.residual_px {
            let e = sum.entry(parts.part_of_frame(r.frame).0 + 1).or_default();
            e.0 += v;
            e.1 += 1;
        }
    }
    if sum.len() < 2 {
        return String::new();
    }
    let limit = c.report.criteria.mean_residual.limit_px;
    let mut b = String::from("\nRestfehler je Teil:");
    let mut flags = Vec::new();
    for (n, (s, k)) in &sum {
        let m = s / *k as f64;
        let n = game.get(n - 1).copied().unwrap_or(*n);
        flags.push((n, m > limit));
        let flag = if m > limit { "  <-- auffällig" } else { "" };
        let _ = write!(b, "\n  Teil {n}: {m:.2} px ({k} Zuordnungen){flag}");
    }
    if let Some(n) = moved_from(&flags) {
        let _ = write!(
            b,
            "\nKamera ab Teil {n} vermutlich umgestellt: Teil {n} eigens vermessen (`hb split-camera --part {n}`)"
        );
    }
    b
}

/// `hb solve`: estimate, write calibration.json and print the report.
pub fn run(run_dir: &str, fix_k2: bool) -> Result<CalibrationFile> {
    let (calib, out) = run_quiet(run_dir, fix_k2)?;
    print!("{out}");
    Ok(calib)
}

/// `hb solve` returning the console output instead of printing it (for tests).
pub fn run_quiet(run_dir: &str, fix_k2: bool) -> Result<(CalibrationFile, String)> {
    let run = hb_rundir::load(run_dir)?;
    let kfs = hb_kfdata::load(&run)?;
    let store = hb_annotations::load(run.annotations_json())?;
    if store.items.is_empty() {
        return Err(user_err!(
            "Keine Zuordnungen vorhanden (zuerst `hb annotate`): {}",
            run.annotations_json().display()
        ));
    }
    let calib = solve(&kfs, &store.items, fix_k2, true)?;
    hb_rundir::write_json(&run.calibration_json(), &calib)?;
    let mut out = format_report(&calib);
    if let Some(parts) = run.parts() {
        out.push_str(&part_residuals(&calib, &parts, &game_parts(run_dir)));
    }
    out.push_str(&format!("\nGespeichert: {}\n", run.calibration_json().display()));
    Ok((calib, out))
}

#[cfg(test)]
mod moved_tests {
    use super::moved_from;

    #[test]
    fn moved_from_first_change() {
        assert_eq!(moved_from(&[(1, false), (2, false)]), None);
        assert_eq!(moved_from(&[(1, false), (2, true), (3, true)]), Some(2));
        assert_eq!(moved_from(&[(1, true), (2, false)]), Some(2), "the first part is the reference");
        assert_eq!(moved_from(&[(1, true), (2, true)]), None, "all off: the field points, not the camera");
    }
}
