use std::collections::HashMap;
use std::fmt::Write as _;

use hb_mathrand::Rand;
use hb_tracks::{Row, from_rows};

use super::*;

/// path builds rows of one track at 30 fps; pos(t) gives the position, gap(t) drops rows.
#[allow(clippy::too_many_arguments)]
fn path(
    track: i64,
    role: &str,
    number: i64,
    from: f64,
    to: f64,
    pos: impl Fn(f64) -> (f64, f64),
    gap: Option<&dyn Fn(f64) -> bool>,
    noise: f64,
    rng: &mut Rand,
) -> Vec<Row> {
    let mut out = Vec::new();
    for f in (from * 30.0) as i64..(to * 30.0) as i64 {
        let t = f as f64 / 30.0;
        if let Some(g) = gap {
            if g(t) {
                continue;
            }
        }
        let (mut x, mut y) = pos(t);
        x += rng.norm_float64() * noise;
        y += rng.norm_float64() * noise;
        out.push(Row { frame: f, time_s: t, track, role: role.into(), number, x, y, xs: x, ys: y, ..Default::default() });
    }
    out
}

#[test]
fn standing_player_no_distance() {
    let mut rng = Rand::new(1);
    // Smoothed positions still carry a few cm of noise.
    let ts = from_rows(path(1, "heim", 7, 0.0, 10.0, |_| (3.0, 2.0), None, 0.005, &mut rng));
    let r = running_stats(&ts);
    assert!(r.len() == 1 && r[0].distance_m <= 1.0, "standing player ran {:.2} m in 10 s", r[0].distance_m);
}

#[test]
fn gap_not_counted() {
    let mut rng = Rand::new(1);
    let gap = |t: f64| t > 10.0 && t < 30.0;
    let rows = path(1, "heim", 7, 0.0, 40.0, |t| (-15.0 + t * 0.5, 0.0), Some(&gap), 0.0, &mut rng);
    let r = running_stats(&from_rows(rows))[0].clone();
    assert!(
        (r.measured_s - 20.0).abs() <= 0.2 && (r.distance_m - 10.0).abs() <= 0.3,
        "measured {:.1} s / {:.1} m, want 20 s / 10 m (gap excluded)",
        r.measured_s,
        r.distance_m
    );
}

#[test]
fn pass_and_turnover() {
    let mut rng = Rand::new(1);
    let mut rows = Vec::new();
    rows.extend(path(1, "heim", 7, 0.0, 5.0, |_| (0.0, 0.0), None, 0.0, &mut rng));
    rows.extend(path(2, "heim", 11, 0.0, 5.0, |_| (5.0, 0.0), None, 0.0, &mut rng));
    rows.extend(path(3, "gast", 4, 0.0, 5.0, |_| (8.0, 0.0), None, 0.0, &mut rng));
    let ts = from_rows(rows);
    let (passes, turnovers) = passes(
        &ts,
        &[
            PassFlight { from_s: 1.0, to_s: 1.5, from_track: 1, to_trk: 2 },
            PassFlight { from_s: 3.0, to_s: 3.5, from_track: 2, to_trk: 3 },
        ],
    );
    assert!(
        passes.len() == 1 && passes[0].from.number == 7 && passes[0].to.number == 11 && turnovers == 1,
        "passes {passes:?}, turnovers {turnovers}; want one pass 7->11 and one turnover"
    );
    // Possession goes to the guest after the interception.
    let mut ball = Vec::new();
    for f in 0..150 {
        let h = if (45..90).contains(&f) {
            2
        } else if f >= 105 {
            3
        } else {
            1
        };
        ball.push(BallAt { frame: f, time_s: f as f64 / 30.0, holder: h });
    }
    let p = possession_stats(&ts, &mut ball, 0.5, 3.0);
    // 1.5 s at the guest minus 0.5 s hysteresis
    assert!(p.changes == 1 && p.team_s.get("gast").copied().unwrap_or(0.0) >= 0.9, "possession {p:?}");
}

#[test]
fn test_formations() {
    let mut rng = Rand::new(1);
    let mut defend = HashMap::new();
    defend.insert("gast".to_string(), 20.0);
    defend.insert("heim".to_string(), -20.0);
    // Six defenders on an arc 1 m in front of the 6 m line (7 m from the goal centre).
    let mut rows = Vec::new();
    for i in 0..6 {
        let a = -1.1 + i as f64 * 0.44;
        rows.extend(path(10 + i, "gast", 0, 0.0, 6.0, |_| (20.0 - 7.2 * a.cos(), 7.2 * a.sin()), None, 0.05, &mut rng));
    }
    let fs = formations(&from_rows(rows.clone()), &defend);
    assert!(fs.len() == 1 && fs[0].name == "6:0", "formations {fs:?}, want one 6:0");
    // A spectator counted as field player for 2 s, 4 m further out, does not make it "andere".
    let mut extra = rows.clone();
    extra.extend(path(30, "gast", 0, 2.0, 4.0, |_| (9.0, 0.0), None, 0.05, &mut rng));
    let fs = formations(&from_rows(extra), &defend);
    assert!(fs.len() == 1 && fs[0].name == "6:0" && fs[0].defenders == 6, "with spectator: {fs:?}");
    // Only four defenders measured -> unknown (no phase at all with < 5 near the goal).
    let fs = formations(&from_rows(rows[..4 * 180].to_vec()), &defend);
    for f in &fs {
        assert_eq!(f.name, "unbekannt", "with 4 defenders got {}", f.name);
    }
}

#[test]
fn stats_from_possession_csv() {
    let mut rng = Rand::new(1);
    let mut rows = Vec::new();
    rows.extend(path(1, "heim", 7, 0.0, 10.0, |_| (0.0, 0.0), None, 0.0, &mut rng));
    rows.extend(path(2, "heim", 11, 0.0, 10.0, |_| (5.0, 0.0), None, 0.0, &mut rng));
    rows.extend(path(3, "gast", 4, 0.0, 10.0, |_| (8.0, 0.0), None, 0.0, &mut rng));
    let ts = from_rows(rows);
    let dir = tempfile::tempdir().unwrap();
    let csv_path = dir.path().join("possession.csv");
    let mut b = String::from("time_s,state,track,role,number,x,y\n");
    for i in 0..40 {
        // every 0.2 s
        let tm = i as f64 * 0.2;
        let (mut state, mut track) = ("halter", 1);
        if i == 5 {
            // 0.2 s jump to the guest standing close: not a ball change
            track = 3;
        } else if (10..12).contains(&i) {
            (state, track) = ("frei", 0);
        } else if (12..25).contains(&i) {
            // pass 7 -> 11
            track = 2;
        } else if (25..27).contains(&i) {
            (state, track) = ("frei", 0);
        } else if i >= 27 {
            // intercepted by the guest
            track = 3;
        }
        writeln!(b, "{tm:.2},{state},{track},,,0,0").unwrap();
    }
    std::fs::write(&csv_path, b).unwrap();
    let mut ball = crate::run::read_possession_csv_for_test(csv_path.to_str().unwrap()).unwrap();
    let (passes, turnovers) = passes(&ts, &holder_changes(&ball, MIN_HOLDER_S));
    assert!(
        passes.len() == 1 && passes[0].from.number == 7 && passes[0].to.number == 11 && turnovers == 1,
        "passes {passes:?}, turnovers {turnovers}; want one pass 7->11 and one turnover"
    );
    let p = possession_stats(&ts, &mut ball, 0.5, 3.0);
    assert!(
        p.changes == 1 && p.team_s.get("heim").copied().unwrap_or(0.0) >= 4.0 && p.team_s.get("gast").copied().unwrap_or(0.0) >= 1.5,
        "possession {p:?}"
    );
}

/// Shots from goals.json: only plausible report scorers, mirrored onto the goal at +20,
/// zones by position.
#[test]
fn test_read_shots() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("goals.json");
    std::fs::write(
        &p,
        r#"{"goals":[
 {"side":"heim","report_number":21,"game_time":"00:26","kind":"tor","attack_goal_x":20,"report_track":9,"report_shot_xy":[16.3,1.7],"report_plausible":true},
 {"side":"gast","report_number":77,"game_time":"03:57","kind":"7m_tor","attack_goal_x":-20,"report_track":87,"report_shot_xy":[-12.9,-0.3],"report_plausible":true},
 {"side":"gast","report_number":54,"game_time":"17:36","kind":"tor","attack_goal_x":-20,"report_track":5,"report_shot_xy":[-9.6,6.5],"report_plausible":true},
 {"side":"heim","report_number":8,"game_time":"07:38","kind":"tor","attack_goal_x":20,"report_track":250,"report_shot_xy":[-7.2,-0.4],"report_plausible":false},
 {"side":"heim","report_number":26,"game_time":"11:54","kind":"tor","attack_goal_x":20,"report_track":-1}]}"#,
    )
    .unwrap();
    let (shots, skipped) = read_shots(&p).unwrap();
    assert!(shots.len() == 3 && skipped == 2, "{} shots, {} skipped; want 3 and 2", shots.len(), skipped);
    let want = [(16.3, 1.7, ZONE_SIX), (12.9, 0.3, ZONE_SEVEN_M), (9.6, -6.5, ZONE_BACK)];
    for (i, w) in want.iter().enumerate() {
        let s = &shots[i];
        assert!(
            (s.x - w.0).abs() <= 1e-9 && (s.y - w.1).abs() <= 1e-9 && s.zone == w.2,
            "shot {i}: ({:.1}, {:.1}) {}, want ({:.1}, {:.1}) {}",
            s.x,
            s.y,
            s.zone,
            w.0,
            w.1,
            w.2
        );
    }
}

#[test]
fn test_phase_team_s() {
    let a = |side: &str, s: f64, e: f64| hb_phases::Attack { side: side.into(), start_s: s, end_s: e, ..Default::default() };
    let got = phase_team_s(&[a("heim", 10.0, 40.0), a("gast", 40.0, 70.0), a("heim", 70.0, 90.0)], 20.0, 80.0);
    assert!(got["heim"] == 30.0 && got["gast"] == 30.0, "{got:?}");
}

#[test]
fn test_shape_of() {
    for (depths, name, tip) in [
        (vec![0.5, 0.8, 1.0, 1.2, 0.6, 1.5], "6:0", -1),
        (vec![1.0, 4.0, 1.5, 2.0, 1.2, 1.8], "5:1", 1), // a pushed-up line, one forward
        (vec![0.5, 0.7, 0.9, 3.0, 3.2, 3.4], "3:3", -1),
        (vec![0.5, 0.7, 0.9, 2.5, 2.8, 4.5], "3:2:1", 5),
        (vec![0.5, 2.0, 2.2, 2.4, 2.6, 2.8], "1:5", -1),
        (vec![0.5, 2.0, 3.5, 5.0, 6.5, 8.0], "", -1),
    ] {
        assert_eq!(shape_of(&depths), (name, tip), "{depths:?}");
    }
}

#[test]
fn test_formation_five_one_with_tip() {
    let mut rng = Rand::new(2);
    let mut defend = HashMap::new();
    defend.insert("gast".to_string(), 20.0);
    defend.insert("heim".to_string(), -20.0);
    // Five defenders 2 m in front of the 6 m line, #77 4.5 m further out in the middle.
    let mut rows = Vec::new();
    for i in 0..5 {
        let a = -1.0 + i as f64 * 0.5;
        rows.extend(path(10 + i, "gast", 30 + i, 0.0, 6.0, |_| (20.0 - 8.0 * a.cos(), 8.0 * a.sin()), None, 0.05, &mut rng));
    }
    rows.extend(path(20, "gast", 77, 0.0, 6.0, |_| (7.5, 0.0), None, 0.05, &mut rng));
    let fs = formations(&from_rows(rows), &defend);
    assert!(
        fs.len() == 1 && fs[0].name == "5:1" && fs[0].tip == 77 && fs[0].front_m >= 0.5 && fs[0].share >= 0.9,
        "formations {fs:?}, want one 5:1 with #77 in front"
    );
}
