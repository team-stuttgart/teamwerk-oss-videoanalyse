//! Port of internal/shotviz/shotviz_test.go.

use std::collections::HashMap;
use std::path::Path;

use hb_camera::Intrinsics;
use hb_geometry::{Calibration, CourtGeometry, Pose, STATUS_OK};
use hb_la::{V3, round};

use super::*;

const HEADER: &str = "seq,clock_time,game_time,game_second,kind,side,number,name,team,score_home,score_guest\n";

fn load_match(dir: &Path, csv: &str) -> Match {
    std::fs::write(dir.join("match.json"), r#"{"home": "Heim A", "guest": "Gast B", "half_minutes": 25}"#).unwrap();
    std::fs::write(dir.join("events.csv"), format!("{HEADER}{csv}")).unwrap();
    hb_events::load_match(dir).unwrap()
}

fn shot(m: &Match, seq: i64, release_t: f64, xy: Vec2, ball_t: f64, goal: &str) -> Shot {
    let e = m.by_seq(seq).unwrap_or_default();
    Shot {
        event: e,
        release_t,
        release_xy: xy,
        ball_t,
        hit: GoalHit { goal: goal.into(), b: 0.5, h: 1.5, ..Default::default() },
        ..Default::default()
    }
}

fn idx(i: Option<usize>) -> i64 {
    i.map(|i| i as i64).unwrap_or(-1)
}

#[test]
fn current_shot_with_overlapping_periods() {
    let d = tempfile::tempdir().unwrap();
    let m = load_match(
        d.path(),
        "1,10:00:26,00:26,26,tor,heim,21,Anna Beispiel,Heim A,1,0\n\
         2,10:00:59,00:59,59,tor,gast,7,Berta Muster,Gast B,1,1\n",
    );
    let a = shot(&m, 1, 1.0, [-13.0, 0.0], 1.5, "links");
    let b = shot(&m, 2, 3.0, [10.0, 0.0], 3.5, "rechts");
    let list = vec![a, b];
    for (t, want) in [(0.0, 0), (2.4, 1), (2.0, 0), (7.0, -1)] {
        assert_eq!(idx(current_shot(&list, t)), want, "t={t}");
    }
}

// Port of the pure part of test_analysis_video_and_shotmap: score timeline and current shot
// from captured shots (a known camera instead of a solved calibration).
#[test]
fn score_timeline_and_captured_shots() {
    let d = tempfile::tempdir().unwrap();
    let m = load_match(
        d.path(),
        "1,10:00:01,00:01,1,tor,heim,21,Anna Beispiel,Heim A,1,0\n\
         2,10:00:02,00:02,2,7m_tor,gast,7,Berta Muster,Gast B,1,1\n",
    );
    let intr = Intrinsics { f: 900.0, cx: 640.0, cy: 360.0, k1: -0.12, k2: 0.03, width: 1280, height: 720 };
    let c = [1.5, -17.0, 6.0];
    let dir = [-15.0, 0.0, 0.5].sub(c);
    let r = hb_camera::matrix_from_pan_tilt_roll(
        dir[0].atan2(dir[1]) * 180.0 / std::f64::consts::PI,
        dir[2].atan2(dir[0].hypot(dir[1])) * 180.0 / std::f64::consts::PI,
        0.0,
    );
    let mut poses = HashMap::new();
    for i in 0..90 {
        poses.insert(i, Pose { frame: i, time_s: i as f64 / 30.0, r: Some(r), status: STATUS_OK.into(), inliers: 100 });
    }
    let geo = CourtGeometry {
        calibration: Calibration { intr, c, pano_to_court: hb_la::identity(), ..Default::default() },
        poses,
        segments: Vec::new(),
    };
    let mut st = hb_shots::load(d.path().join("shots.json")).unwrap();
    // Go iterates a map here (random order); the result does not depend on it.
    for (seq, rf, bf, rel, ball) in [
        (1, 10, 30, [-13.0, 0.0, 0.0], [-20.0, 1.0, 1.5]),
        (2, 50, 70, [-12.0, 2.0, 0.0], [-20.0, -1.0, 0.3]),
    ] {
        let (uv, _) = hb_camera::project(&intr, c, &r, rel);
        st.set_release(seq, rf, rf as f64 / 30.0, uv[0], uv[1], &geo).unwrap();
        let (uv, _) = hb_camera::project(&intr, c, &r, ball);
        st.set_ball(seq, bf, bf as f64 / 30.0, uv[0], uv[1], &geo, Some(&m), 3.0).unwrap();
    }
    let tl = score_timeline(&m, &mut st, 3.0).unwrap();
    assert!(
        tl.len() == 2 && round(tl[0].t, 3) == 1.0 && round(tl[1].t, 3) == round(70.0 / 30.0, 3),
        "timeline {tl:?}"
    );
    assert_eq!(score_at(&tl, 29.0 / 30.0), (0, 0), "score before the ball frame");
    assert_eq!(score_at(&tl, 30.0 / 30.0), (1, 0), "score at the ball frame"); // changes in the ball frame
    let list = captured_shots(&m, &st);
    assert!(list.len() == 2 && list[1].is_7m() && list[0].side() == "heim", "{list:?}");
    let bt = list[1].ball_t;
    let i = current_shot(&list, bt + 3.0);
    assert!(i == Some(1) && list[1].event.seq == 2, "current at bt+3: {i:?}");
    assert_eq!(current_shot(&list, bt + 3.05), None, "shot still active after the display period");
}

#[test]
fn ascii_name_and_wrap() {
    assert_eq!(ascii_name("Jürgen Öß é漢"), "Juergen Oess e?");
    let got = wrap("Widersprüchliche Anker: zwischen a und b", 12);
    assert_eq!(got, vec!["Widersprüchliche", "Anker:", "zwischen a", "und b"]);
}
