//! Port of internal/solve/solve_test.go. Go's captureStdout is replaced by the *_quiet
//! variants that return the console output.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use hb_la::{Mat3, V2, V3};
use hb_synth::{RunOptions, Shift};
use serde_json::Value;

static N: AtomicUsize = AtomicUsize::new(0);

fn temp_dir() -> PathBuf {
    let d = std::env::temp_dir().join(format!("hb-solve-test-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn make_run(opt: RunOptions) -> (String, Vec<Mat3>, Vec<i64>) {
    let dir = temp_dir().join("r");
    let (rs, frames, _) = hb_synth::make_run(&dir, &hb_synth::intr(), hb_synth::TRUE_C, &opt).unwrap();
    (dir.display().to_string(), rs, frames)
}

fn edit_annotations(dir: &str, f: impl FnOnce(Vec<Value>) -> Vec<Value>) {
    let p = Path::new(dir).join("annotations.json");
    let mut data: Value = serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
    let anns = data["annotations"].as_array().unwrap().clone();
    data["annotations"] = Value::Array(f(anns));
    std::fs::write(&p, serde_json::to_vec(&data).unwrap()).unwrap();
}

#[test]
fn too_few_points_is_refused() {
    let (dir, _, _) = make_run(RunOptions { n_points: 6, ..Default::default() });
    let err = hb_solve::run_quiet(&dir, false).unwrap_err().to_string();
    let i = err.find("nur 6 Feldpunkte").map(|i| err[i..].contains("es fehlen 2"));
    assert_eq!(i, Some(true), "err = {err}");
    assert!(!Path::new(&dir).join("calibration.json").exists(), "calibration.json must not be written");
}

#[test]
fn one_half_only_is_refused() {
    let (dir, _, _) = make_run(RunOptions::default());
    edit_annotations(&dir, |a| {
        a.into_iter().filter(|x| hb_court::CATALOG_BY_NAME[x["name"].as_str().unwrap()].xyz[0] <= 0.0).collect()
    });
    let err = hb_solve::run_quiet(&dir, false).unwrap_err().to_string();
    assert!(err.contains("rechten Spielfeldhälfte"), "err = {err}");
}

#[test]
fn solve_writes_complete_calibration() {
    let (dir, rs, _) = make_run(RunOptions::default());
    let (calib, out) = hb_solve::run_quiet(&dir, false).unwrap();
    let on_disk = hb_geometry::read_calibration(&Path::new(&dir).join("calibration.json")).unwrap();
    assert_eq!(on_disk.raw.report.mean_residual_px, calib.report.mean_residual_px, "report on disk differs");
    let intr = hb_synth::intr();
    let d = (calib.camera.intrinsics.f / intr.f - 1.0).abs();
    assert!(d <= 0.005, "f = {:.2}", calib.camera.intrinsics.f);
    let d = calib.camera.c.sub(hb_synth::TRUE_C).norm();
    assert!(d <= 0.05, "C off by {d:.3} m");
    for (i, k) in calib.keyframes.iter().enumerate() {
        let a = hb_camera::angle_between(&hb_camera::matrix_from_quat(k.quat_wxyz), &rs[i]);
        assert!(a <= 0.05, "keyframe {i} off by {a:.3} deg");
    }
    let rep = &calib.report;
    assert!(rep.mean_residual_px < 1.0 && rep.n_outliers == 0, "mean residual {:.2} px, {} outliers", rep.mean_residual_px, rep.n_outliers);
    let n = calib.points.iter().filter(|p| p.control).count();
    assert!(n == 3 && rep.criteria.met, "{n} control points, criteria met {}", rep.criteria.met);
    assert!(out.contains("Gesamt: erfüllt"), "report: {out}");
    // panorama_to_court maps the synthetic panorama frame onto the court frame
    let a = hb_camera::angle_between(&calib.camera.panorama_to_court, &hb_synth::PANO_OFFSET);
    assert!(a <= 0.05, "panorama_to_court off by {a:.3} deg");
}

#[test]
fn misclick_is_flagged() {
    let (dir, _, _) = make_run(RunOptions::default());
    let mut bad = Value::Null;
    edit_annotations(&dir, |mut a| {
        for x in a.iter_mut() {
            if !x["control"].as_bool().unwrap() {
                x["u"] = Value::from(x["u"].as_f64().unwrap() + 25.0);
                bad = x.clone();
                break;
            }
        }
        a
    });
    let (calib, _) = hb_solve::run_quiet(&dir, false).unwrap();
    let flagged: Vec<_> = calib.points.iter().filter(|p| !p.control && p.outlier.unwrap()).collect();
    assert!(
        flagged.len() == 1 && flagged[0].name == bad["name"].as_str().unwrap() && flagged[0].frame as f64 == bad["frame"].as_f64().unwrap(),
        "flagged {flagged:?}, want {}/{}",
        bad["name"],
        bad["frame"]
    );
}

fn control_devs(dir: &str) -> (hb_geometry::CalibrationFile, std::collections::HashMap<String, f64>, String) {
    let (calib, out) = hb_solve::run_quiet(dir, false).unwrap();
    let devs = calib.points.iter().filter(|p| p.control).map(|p| (p.name.clone(), p.deviation_m.unwrap())).collect();
    (calib, devs, out)
}

#[test]
fn shifted_control_point_fails_criteria() {
    // The criterion is the *mean* control deviation (<= 0.5 m). With three control
    // points a single point must be off by more than 1.5 m to fail it.
    let (dir, _, _) = make_run(RunOptions { shift: Some(Shift { name: "7m_links".into(), dx: 2.0, dy: 0.0 }), ..Default::default() });
    let (calib, devs, out) = control_devs(&dir);
    assert!((devs["7m_links"] - 2.0).abs() <= 0.1, "deviation {:.3}", devs["7m_links"]);
    let c = &calib.report.criteria.control_points;
    assert!(c.mean_deviation_m.unwrap() > 0.5 && !c.met && !calib.report.criteria.met, "criteria {c:?}");
    assert!(out.contains("Gesamt: nicht erfüllt"), "report: {out}");
}

#[test]
fn one_metre_shift_is_reported() {
    let (dir, _, _) = make_run(RunOptions { shift: Some(Shift { name: "4m_rechts".into(), dx: 0.0, dy: 1.0 }), ..Default::default() });
    let (_, devs, _) = control_devs(&dir);
    assert!((devs["4m_rechts"] - 1.0).abs() <= 0.1, "deviation {:.3}", devs["4m_rechts"]);
}

#[test]
fn propose_suggests_true_positions_and_solve_ignores_them() {
    let (dir, rs, frames) = make_run(RunOptions { n_points: 9, ..Default::default() });
    edit_annotations(&dir, |mut a| {
        a[0]["u"] = Value::from(a[0]["u"].as_f64().unwrap() + 60.0); // a misclick must not spoil the proposals
        a
    });
    hb_solve::propose::run_propose_quiet(&dir, 2, &[]).unwrap();
    let store = hb_annotations::load(Path::new(&dir).join("annotations.json")).unwrap();
    let k_of: std::collections::HashMap<i64, usize> = frames.iter().enumerate().map(|(k, &f)| (f, k)).collect();
    let mut errs = Vec::new();
    let mut n_est = 0;
    for a in &store.items {
        if !a.proposed {
            if !a.control {
                n_est += 1;
            }
            continue;
        }
        let (uv, _) = hb_camera::project(&hb_synth::intr(), hb_synth::TRUE_C, &rs[k_of[&a.frame]], hb_court::CATALOG_BY_NAME[&a.name].xyz);
        errs.push(uv.sub([a.u, a.v]).norm());
    }
    assert!(errs.len() > 20, "only {} proposals", errs.len());
    let m = hb_la::median(&errs);
    assert!(m < 3.0, "median proposal error {m:.2} px");
    let (calib, _) = hb_solve::run_quiet(&dir, false).unwrap();
    assert_eq!(calib.report.n_estimation_assignments, n_est, "solve used {} assignments", calib.report.n_estimation_assignments);
}

#[test]
fn geometry_from_files_roundtrip() {
    use hb_geometry::{Pose, STATUS_FAILED, STATUS_INTERPOLATED, STATUS_OK};
    let (dir, rs, _) = make_run(RunOptions::default());
    hb_solve::run_quiet(&dir, false).unwrap();
    let poses = vec![
        Pose { frame: 1000, time_s: 33.3, r: Some(rs[3]), status: STATUS_OK.into(), inliers: 120 },
        Pose { frame: 1001, time_s: 33.33, r: Some(rs[4]), status: STATUS_INTERPOLATED.into(), inliers: 0 },
        Pose { frame: 1002, time_s: 33.37, r: None, status: STATUS_FAILED.into(), inliers: 3 },
    ];
    let p = Path::new(&dir).join("poses.csv");
    hb_geometry::write_poses(&p, &poses).unwrap();
    let raw = std::fs::read_to_string(&p).unwrap();
    let h = raw.split('\n').next().unwrap();
    assert_eq!(h, "frame,time_s,qw,qx,qy,qz,pan_deg,tilt_deg,roll_deg,status,inliers");
    let geo = hb_geometry::load_calibration(&dir).unwrap();
    assert!(geo.poses[&1002].r.is_none(), "failed frame must have no rotation");
    for frame in [1000, 1001] {
        let (uv, ok) = geo.court_to_pixel(frame, -13.0, 0.0, 0.0); // 7 m mark
        assert!(ok, "7 m mark not visible");
        let (xy, ok) = geo.pixel_to_court(frame, uv[0], uv[1]);
        assert!(ok && (xy[0] + 13.0).hypot(xy[1]) < 0.05, "frame {frame}: {xy:?}");
        let (back, _) = geo.court_to_pixel(frame, xy[0], xy[1], 0.0);
        assert!(back.sub(uv).norm() < 1e-6, "roundtrip {uv:?} -> {back:?}");
    }
    assert!(!geo.pixel_to_court(1002, 640.0, 360.0).1, "failed frame");
    assert!(!geo.court_to_pixel(1002, 0.0, 0.0, 0.0).1, "failed frame");
    assert!(!geo.pixel_to_court(99999, 640.0, 360.0).1, "unknown frame");
    let r = geo.rotation(1000).unwrap();
    let (sky, _) = hb_camera::project(&geo.intr(), geo.c(), &r, [-13.0, 200.0, 60.0]);
    assert!(!geo.pixel_to_court(1000, sky[0], sky[1]).1, "pixel above the horizon has a floor position");
}
