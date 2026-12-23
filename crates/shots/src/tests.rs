//! Port of internal/shots/shots_test.go.

use std::collections::HashMap;
use std::path::Path;

use hb_camera::Intrinsics;
use hb_geometry::{Calibration, CourtGeometry, Pose, STATUS_OK};
use hb_la::{Mat3, V3, Vec3};

use super::*;

fn intr() -> Intrinsics {
    Intrinsics { f: 900.0, cx: 640.0, cy: 360.0, k1: -0.12, k2: 0.03, width: 1280, height: 720 }
}

const CAM_C: Vec3 = [1.5, -17.0, 6.0];

// Invented names only (same rows as the events tests).
const EVENTS_CSV: &str = "seq,clock_time,game_time,game_second,kind,side,number,name,team,score_home,score_guest
1,10:00:26,00:26,26,tor,heim,21,Anna Beispiel,Heim A,1,0
2,10:00:59,00:59,59,tor,gast,7,Berta Muster,Gast B,1,1
3,10:03:10,02:55,175,zeitstrafe,gast,4,Clara Probe,Gast B,,
4,10:04:00,03:57,237,7m_tor,gast,7,Berta Muster,Gast B,1,2
5,10:05:00,04:30,270,auszeit,heim,,,Heim A,,
";

fn load_match(dir: &Path) -> Match {
    fs::write(dir.join("match.json"), r#"{"home": "Heim A", "guest": "Gast B", "half_minutes": 25}"#).unwrap();
    fs::write(dir.join("events.csv"), EVENTS_CSV).unwrap();
    hb_events::load_match(dir).unwrap()
}

fn look_at(c: Vec3, target: Vec3) -> Mat3 {
    let d = target.sub(c);
    let pan = d[0].atan2(d[1]) * 180.0 / std::f64::consts::PI;
    let tilt = d[2].atan2(d[0].hypot(d[1])) * 180.0 / std::f64::consts::PI;
    hb_camera::matrix_from_pan_tilt_roll(pan, tilt, 0.0)
}

fn geo(c: Vec3, frames: &[(i64, Mat3)]) -> CourtGeometry {
    let mut poses = HashMap::new();
    for &(f, r) in frames {
        poses.insert(
            f,
            Pose { frame: f, time_s: f as f64 / 30.0, r: Some(r), status: STATUS_OK.into(), inliers: 100 },
        );
    }
    CourtGeometry {
        calibration: Calibration {
            intr: intr(),
            c,
            pano_to_court: hb_la::identity(),
            median_residual_px: 0.5,
            ..Default::default()
        },
        poses,
        segments: Vec::new(),
    }
}

fn project(r: &Mat3, x: Vec3) -> (f64, f64) {
    let (uv, ok) = hb_camera::project(&intr(), CAM_C, r, x);
    assert!(ok, "{x:?} not visible");
    (uv[0], uv[1])
}

#[test]
fn store_anchors_shots_skip_and_reload() {
    let d = tempfile::tempdir().unwrap();
    let m = load_match(d.path());
    let rl = look_at(CAM_C, [-14.0, 0.0, 0.5]);
    let g = geo(CAM_C, &[(800, rl), (810, rl)]);
    let p = d.path().join("shots.json");
    let mut st = load(&p).unwrap();
    st.add_anchor(40.0, 1200, 30, Some(&m), 600.0).unwrap();
    let err = st.add_anchor(45.0, 1350, 60, Some(&m), 600.0); // 30 s game clock in 5 s video
    match err {
        Err(e) if format!("{e:#}").contains("Widersprüchliche Anker") => {}
        other => panic!("err = {other:?}"),
    }
    assert_eq!(st.anchors.len(), 1, "anchors {:?}", st.anchors);
    let (u, v) = project(&rl, [-13.0, 1.0, 0.0]);
    let r = st.set_release(1, 800, 26.7, u, v, &g).unwrap();
    assert!((r.x + 13.0).abs() <= 1e-3 && st.status(1) == STATUS_OPEN, "{r:?} {}", st.status(1));
    let (u, v) = project(&rl, [-20.0, 0.5, 1.5]);
    let b = st.set_ball(1, 810, 27.0, u, v, &g, Some(&m), 600.0).unwrap();
    assert!(b.goal == "links" && (b.b - 1.0).abs() <= 0.01 && (b.h - 1.5).abs() <= 0.01, "{b:?}");
    st.skip(2, "Werfer verdeckt").unwrap();
    let mut st2 = load(&p).unwrap();
    assert!(
        st2.status(1) == STATUS_DONE && st2.status(2) == STATUS_SKIPPED && st2.status(4) == STATUS_OPEN,
        "statuses after reload"
    );
    let c = st2.counts(&m.goals());
    assert!(c[STATUS_OPEN] == 1 && c[STATUS_DONE] == 1 && c[STATUS_SKIPPED] == 1, "counts {c:?}");
    // the captured goal is an exact anchor for the next goals
    let ts = st2.time_sync(&m, 600.0).unwrap();
    assert!(ts.anchors.iter().any(|a| a.label == "Tor 1"), "goal 1 is no anchor");
    // recompute after a "new calibration" (camera moved 0.2 m): positions change, pixels stay
    let g2 = geo(CAM_C.add([0.2, 0.0, 0.0]), &[(800, rl), (810, rl)]);
    st2.recompute(&g2).unwrap();
    let rel = st2.shots["1"].release.clone().unwrap();
    assert!(rel.u == round(r.u, 1) && (rel.x - r.x).abs() > 0.05, "recompute {rel:?} vs {r:?}");
}

#[test]
fn ball_click_is_never_discarded() {
    // Regression: a contradiction between report-time anchors used to drop the ball click silently.
    let d = tempfile::tempdir().unwrap();
    let m = load_match(d.path());
    let rl = look_at(CAM_C, [-14.0, 0.0, 0.5]);
    let g = geo(CAM_C, &[(800, rl), (810, rl)]);
    let p = d.path().join("shots.json");
    let mut st = load(&p).unwrap();
    st.add_anchor(30.0, 900, 25, Some(&m), 600.0).unwrap(); // scoreboard: 0:25 at 30 s
    let (u, v) = project(&rl, [-20.0, 0.5, 1.5]);
    let b = st.set_ball(1, 810, 15.0, u, v, &g, Some(&m), 600.0).unwrap(); // 00:26 at 15 s video is impossible
    assert_eq!(load(&p).unwrap().shots["1"].ball.as_ref().unwrap().frame, 810, "ball click lost");
    assert!(st.warning.contains("Widersprüchliche Anker") && b.goal == "links", "warning {:?}, {b:?}", st.warning);
    // falls back to the scoreboard anchors instead of failing
    st.time_sync(&m, 600.0).unwrap();
}

#[test]
fn failed_frame_is_rejected() {
    let d = tempfile::tempdir().unwrap();
    let mut st = load(d.path().join("shots.json")).unwrap();
    let g = geo(CAM_C, &[]);
    match st.set_release(1, 5, 0.0, 100.0, 100.0, &g) {
        Err(e) if format!("{e:#}").contains("unbekannt") => {}
        other => panic!("err = {other:?}"),
    }
    assert!(st.set_ball(1, 5, 0.0, 100.0, 100.0, &g, None, 0.0).is_err(), "ball on untracked frame accepted");
}
