use std::collections::HashMap;

use hb_tracks::{Row, from_rows};

use super::*;

// The report's scorer is found by his number, not by being nearest to the goal: track 2
// (number 21) comes to 5 m, track 1 (number 7) closer. Track 2's closest point lies
// inside the goal area, so the shot is where he crossed the 6 m line (14 m, 12.5 s).
#[test]
fn locate_reported_by_number() {
    let mut rows = Vec::new();
    let mut add = |tr: i64, ts: f64, x: f64| {
        rows.push(Row {
            frame: (ts * 30.0) as i64,
            time_s: ts,
            track: tr,
            role: "heim".into(),
            xs: x,
            status: "gemessen".into(),
            ..Default::default()
        })
    };
    for i in 0..=20 {
        let ts = 10.0 + i as f64 * 0.25;
        add(1, ts, 17.0); // number 7, 3 m from the goal all the time
        add(2, ts, 9.0 + i.min(12) as f64 * 0.5); // number 21, runs in to 15 m = 5 m from the goal
        add(3, ts, -5.0); // no number
    }
    let numbers: HashMap<i64, i64> = [(1, 7), (2, 21), (3, 0)].into_iter().collect();
    let set = from_rows(rows);
    let nf = |tr: i64, _t: f64, _r: Option<&BTreeSet<i64>>| numbers[&tr];
    let m = Match::default();
    let rosters = hb_identity::Rosters::new();
    let inp = Input {
        match_: &m,
        states: &[],
        changes: &[],
        clock: &[],
        tracks: &set,
        flights: &[],
        start_s: 0.0,
        end_s: 0.0,
        number_of: Some(&nf),
        rosters: &rosters,
        hand: &BTreeMap::new(),
    };
    let mut g = Goal { side: "heim".into(), attack_goal_x: 20.0, window_from: 10.0, window_to: 15.0, report_number: 21, report_track: -1, ..Default::default() };
    locate_reported(&mut g, &inp, false);
    assert!(
        g.report_track == 2 && g.report_dist_m == 6.0 && g.report_shot_s == 12.5 && g.report_plausible,
        "got track {} at {:.2} s, {:.1} m, plausible {}; want track 2 at 12.5 s, 6 m, plausible",
        g.report_track,
        g.report_shot_s,
        g.report_dist_m,
        g.report_plausible
    );
    let mut g = Goal { side: "heim".into(), attack_goal_x: 20.0, window_from: 10.0, window_to: 15.0, report_number: 8, report_track: -1, ..Default::default() };
    locate_reported(&mut g, &inp, false);
    assert_eq!(g.report_track, -1, "number 8 is on no track, got track {}", g.report_track);
}

/// Golden cross-check against the Go implementation: goals.Run (no refinement) on a copy
/// of the Leonberg fixture, without and with a synthetic flights.json. goals.json and
/// stdout are compared. Goldens (from a temporary Go test) in testdata/local, not in git.
fn golden_case(case: &str, flights: bool) {
    let man = env!("CARGO_MANIFEST_DIR");
    let (Some(src), Some(go_json), Some(go_out)) = (
        hb_testutil::fixture_run(),
        hb_testutil::golden(man, &format!("local/goals_{case}.json")),
        hb_testutil::golden(man, &format!("local/goals_{case}_stdout.txt")),
    ) else {
        eprintln!("fixture or golden missing, skipped");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    for f in ["run.json", "match.json", "events.csv", "scoreboard.csv", "tracks.csv", "jerseys.json"] {
        std::fs::copy(src.join(f), dir.path().join(f)).unwrap();
    }
    if flights {
        std::fs::copy(std::path::Path::new(man).join("testdata/local/flights_synthetic.json"), dir.path().join("flights.json")).unwrap();
    }
    let gs = run(dir.path().to_str().unwrap()).unwrap();
    let rust_json = std::fs::read_to_string(dir.path().join("goals.json")).unwrap();
    hb_testutil::assert_matches_go(&format!("goals {case}"), &go_json, &rust_json);
    // stdout: run() again in a child process of this test binary (golden_child) and
    // compare the printed report byte for byte.
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["tests::golden_child", "--exact", "--nocapture", "--test-threads=1"])
        .env("HB_GOALS_GOLDEN_DIR", dir.path())
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    let start = text.find("Identitäten:").expect("report in child stdout");
    let tail = &text[start..];
    let end = tail.find("Schütze laut Bericht im Video").unwrap();
    let end = end + tail[end..].find('\n').unwrap() + 1;
    assert_eq!(&tail[..end], go_out, "stdout {case}");
    eprintln!("golden goals {case} stdout: Same ({} goals)", gs.len());
}

#[test]
fn golden_child() {
    if let Some(d) = std::env::var_os("HB_GOALS_GOLDEN_DIR") {
        run(d.to_str().unwrap()).unwrap();
    }
}

#[test]
fn golden_goals_plain() {
    golden_case("plain", false);
}

#[test]
fn golden_goals_flights() {
    golden_case("flights", true);
}

// The teams change ends at half time: home defends the right end (x > 0) for 10 minutes,
// then the left one after a cut-out break. Field players stand at the defended end, the
// home team nearer to it.
#[test]
fn halves_follow_the_side_change() {
    let mut rows = Vec::new();
    for sec in (0..600).chain(700..1300) {
        let end = if sec < 600 { 1.0 } else { -1.0 };
        for tr in 0..6 {
            let (role, x) = if tr < 3 { ("heim", 15.0) } else { ("gast", 10.0) };
            rows.push(Row {
                frame: sec * 30,
                time_s: sec as f64 + 0.5,
                track: tr,
                role: role.into(),
                xs: end * x,
                status: "gemessen".into(),
                ..Default::default()
            });
        }
    }
    let set = from_rows(rows);
    let hs = halves(&set, 0.0, 1300.0);
    assert_eq!(hs.len(), 2, "{hs:?}");
    assert!(hs[0].to_s > 599.0 && hs[0].to_s < 700.0, "{hs:?}");
    assert_eq!((goal_x_at(&hs, "heim", 100.0), goal_x_at(&hs, "gast", 100.0)), (-20.0, 20.0));
    assert_eq!((goal_x_at(&hs, "heim", 1000.0), goal_x_at(&hs, "gast", 1000.0)), (20.0, -20.0));
    // one half only: no change
    let hs = halves(&set, 0.0, 590.0);
    assert_eq!(hs.len(), 1);
    assert_eq!(goal_x_at(&hs, "heim", 1000.0), -20.0);
}

fn row(tr: i64, ts: f64, x: f64, y: f64, role: &str) -> Row {
    Row {
        frame: (ts * 25.0).round() as i64,
        time_s: ts,
        track: tr,
        role: role.into(),
        xs: x,
        ys: y,
        status: "gemessen".into(),
        ..Default::default()
    }
}

// A back-court shooter runs in at 2 m/s and lands 8 m in front of the goal: the take-off
// is half a second earlier (1 m further out), not the landing.
#[test]
fn take_off_back_court_half_a_second_before_landing() {
    let rows: Vec<Row> =
        (0..=50).map(|i| row(1, 10.0 + i as f64 * 0.04, 10.0 + (i as f64 * 0.08).min(2.0), 0.0, "heim")).collect();
    let set = from_rows(rows);
    let (t, p) = take_off(&set, 1, 11.0, [12.0, 0.0], 20.0);
    assert!((t - 10.5).abs() < 0.05 && (p[0] - 11.0).abs() < 0.1, "take-off {t:.2} s at {p:?}");
}

// Running in fast, the take-off is at most MAX_JUMP_M before the landing.
#[test]
fn take_off_not_further_than_a_jump() {
    let rows: Vec<Row> = (0..=25).map(|i| row(1, 10.0 + i as f64 * 0.04, 4.0 + i as f64 * 0.32, 0.0, "heim")).collect();
    let set = from_rows(rows);
    let (_, p) = take_off(&set, 1, 11.0, [12.0, 0.0], 20.0);
    assert!((12.0 - p[0] - MAX_JUMP_M).abs() < 0.35, "take-off at {p:?}");
}

// Landing inside the goal area: the last position outside; behind a gap in the track the
// point where the way crosses the 6 m line; inside all along: moved out onto the line.
#[test]
fn take_off_outside_the_goal_area() {
    let mut rows: Vec<Row> =
        (0..=10).map(|i| row(1, 10.0 + i as f64 * 0.04, 12.0 + i as f64 * 0.1, 0.0, "heim")).collect();
    rows.push(row(1, 11.2, 16.0, 0.0, "heim")); // gap of 0.8 s, then 4 m from the goal
    let set = from_rows(rows);
    let (t, p) = take_off(&set, 1, 11.2, [16.0, 0.0], 20.0);
    assert!((p[0] - 14.0).abs() < 0.01 && (t - 10.667).abs() < 0.01, "crossing {t:.2} s at {p:?}");
    let set = from_rows(vec![row(2, 11.0, 18.0, 5.0, "heim")]);
    let (_, p) = take_off(&set, 2, 11.0, [18.0, 5.0], 20.0);
    let d = goal_area_dist(20.0, p[0], p[1]);
    assert!((d - court::GOAL_AREA_RADIUS).abs() < 1e-9 && p[1] > 5.0, "onto the line: {p:?} ({d:.2} m)");
}

// The scoring team stands deep in the attacked half until 20 s, then all run back into
// their own half (throw-off): the retreat moment is the last deep half second.
#[test]
fn retreat_moment_when_the_team_runs_back() {
    let mut rows = Vec::new();
    for i in 0..=300 {
        let t = i as f64 * 0.1;
        let x = if t <= 20.0 { 12.0 } else { (12.0 - (t - 20.0) * 4.0).max(-8.0) };
        for p in 0..4 {
            rows.push(row(p + 1, t, x + p as f64, 0.0, "heim"));
        }
    }
    let set = from_rows(rows);
    let t = retreat_moment(&set, "heim", 20.0, 10.0, 24.0).expect("retreat");
    assert!((t - 20.0).abs() <= 0.5, "retreat at {t}");
    assert_eq!(retreat_moment(&set, "heim", -20.0, 10.0, 24.0), None, "attacking the other goal");
}

/// Scenario "Neu suchen nach dem Verschieben": a moment from goal_edits.json is the goal
/// moment (method hand), without board or clock, the report scorer searched around it;
/// a line without a goal in the report is ignored by find (run reports it).
#[test]
fn hand_moment_wins() {
    let mut rows = Vec::new();
    for i in 0..=40 {
        let ts = 1046.0 + i as f64 * 0.25;
        rows.push(Row {
            frame: (ts * 30.0) as i64,
            time_s: ts,
            track: 5,
            role: "heim".into(),
            xs: 8.0 + (i.min(24) as f64) * 0.25,
            ys: 1.0,
            status: "gemessen".into(),
            ..Default::default()
        });
    }
    let set = from_rows(rows);
    let nf = |_tr: i64, _t: f64, _r: Option<&BTreeSet<i64>>| 34;
    let ev = hb_events::Event {
        seq: 1,
        game_second: 38,
        kind: "tor".into(),
        side: "heim".into(),
        number: Some(34),
        score_home: Some(1),
        score_guest: Some(0),
        ..Default::default()
    };
    let m = Match { events: vec![ev], ..Default::default() };
    let rosters = hb_identity::Rosters::new();
    // the board says the goal was at 110 s: the hand moment wins
    let ch = [hb_boardtime::Change { side: "heim".into(), home: 1, guest: 0, after_s: 100.0, before_s: 120.0 }];
    let hand: BTreeMap<i64, f64> = [(1, 1052.0), (7, 2000.0)].into_iter().collect();
    let gs = find(&Input {
        match_: &m,
        states: &[],
        changes: &ch,
        clock: &[],
        tracks: &set,
        flights: &[],
        start_s: 0.0,
        end_s: 3600.0,
        number_of: Some(&nf),
        rosters: &rosters,
        hand: &hand,
    });
    assert_eq!(gs.len(), 1);
    let g = &gs[0];
    assert!(g.goal_s == 1052.0 && g.method == METHOD_HAND && g.board_after_s < 0.0, "{g:?}");
    assert!(g.window_from == 1050.0 && g.window_to == 1054.0, "{g:?}");
    assert!(g.report_track == 5 && g.is_match && g.scorer_number == 34, "{g:?}");
}

#[test]
fn goal_edits_file() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("goal_edits.json");
    assert!(load_goal_edits(&p).unwrap().is_empty(), "missing file");
    std::fs::write(&p, r#"{"format_version":1,"goals":[{"seq":1,"goal_s":1052.0},{"seq":9,"goal_s":3.5}]}"#).unwrap();
    let h = load_goal_edits(&p).unwrap();
    assert!(h.len() == 2 && h[&1] == 1052.0 && h[&9] == 3.5, "{h:?}");
    std::fs::write(&p, r#"{"goals":[{"seq":0,"goal_s":5}]}"#).unwrap();
    assert!(load_goal_edits(&p).is_err());
}
