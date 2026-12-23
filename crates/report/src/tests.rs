use std::collections::BTreeMap;

use hb_events::{Event, Match};
use hb_tracks::{Row, from_rows};

use crate::colors::{ink, lab_hex};
use crate::court::testing::*;
use crate::ballmodel::HOLD_M;
use crate::court::{CourtFrame, nans};
use crate::scenes::{Scene, caps};

fn row(frame: i64, time_s: f64, track: i64, role: &str, number: i64, xs: f64, ys: f64) -> Row {
    Row { frame, time_s, track, role: role.into(), number, xs, ys, ..Default::default() }
}

fn scene(start_s: f64, end_s: f64, caps: [i64; 2]) -> Scene {
    Scene { start_s, end_s, caps, ..Default::default() }
}

// ---------------------------------------------------------------- report_test.go

/// The page shows goals by number with shot position, the players by number, flags numbers
/// that cannot be one field player, and never a name from the match report.
#[test]
fn report() {
    let dir = tempfile::tempdir().unwrap();
    let w = |name: &str, s: &str| {
        let p = dir.path().join(name);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, s).unwrap();
    };
    w(
        "run.json",
        r#"{"format_version":1,"video":{"path":"v.mp4","width":1280,"height":720,"frame_count":3000,"fps":30},"start_s":0,"end_s":100}"#,
    );
    w("match.json", r#"{"home":"Heimteam","guest":"Gastteam","half_minutes":25,"roster":{"heim":[21,7],"gast":[77]}}"#);
    w(
        "events.csv",
        concat!(
            "seq,clock_time,game_time,game_second,kind,side,number,name,team,score_home,score_guest\n",
            "1,14:00:26,00:26,26,tor,heim,21,Erika Muster,Heimteam,1,0\n2,14:00:59,00:59,59,7m_tor,gast,77,Max Muster,Gastteam,1,1\n",
            "3,14:01:10,01:10,70,zeitstrafe,heim,7,Erika Muster,Heimteam,,\n",
            "4,14:30:00,30:00,1800,auszeit,heim,,,Heimteam,,\n" // beyond the video: left out
        ),
    );
    w(
        "goals.json",
        r#"{"goals":[
 {"seq":1,"game_time":"00:26","score":"1:0","side":"heim","kind":"tor","report_number":21,"attack_goal_x":20,"report_track":9,"report_shot_xy":[13,1],"report_dist_m":7.1,"report_plausible":true},
 {"seq":2,"game_time":"00:59","score":"1:1","side":"gast","kind":"7m_tor","report_number":77,"attack_goal_x":-20,"report_track":-1}]}"#,
    );
    w(
        "stats/players.csv",
        concat!(
            "team,number,track,role,measured_s,distance_m,mean_speed_ms,max_speed_ms,walk_s,trot_s,run_s,sprints_s,sprints\n",
            "heim,21,0,heim,90,135,1.5,8,0,0,0,0,0\n",   // 90 m a minute
            "heim,7,0,heim,150,300,2,9,0,0,0,0,0\n",     // longer than the video: two players
            "heim,44,0,heim,600,100,0.2,3,0,0,0,0,0\n",  // 10 m a minute: beside the court
            "heim,,5,heim,30,40,1,3,0,0,0,0,0\n"         // no number: left out
        ),
    );
    w("stats/scorers.csv", "team,number,goals,seven_m,mean_dist_m,kreis,rueckraum,aussen\nheim,21,1,0,7.1,1,0,0\n");
    w("stats/formations.csv", "defending_team,from_s,to_s,formation,defenders,depths_m\nheim,10,70,6:0,6,1 1\n");
    w("scoreboard.csv", "frame,time_s,clock_s,home,guest,conf\n1,12.0,10,0,0,0.9\n2,14.0,12,0,0,0.9\n"); // clock 0:10 at 12 s
    w(
        "tracks.csv",
        concat!(
            "frame,time_s,track,role,number,x,y,x_smooth,y_smooth,u,v,status\n",
            "60,2.0,9,heim,21,13,1,13,1,0,0,gemessen\n",
            "60,2.0,4,unbekannt,,0,0,0,0,0,0,gemessen\n", // nobody known: left out
            "63,2.1,9,heim,21,13,1,13,1,0,0,gemessen\n",
            "66,2.2,9,heim,21,13,1,13,1,0,0,gemessen\n",
            "2400,80.0,9,heim,21,0,0,0,0,0,0,gemessen\n" // outside every scene
        ),
    );
    let (local, share) = crate::run(dir.path().to_str().unwrap(), false).unwrap();
    let s = std::fs::read_to_string(&share).unwrap();
    assert!(!s.contains("<video") && !s.contains("v.mp4"), "page to pass on carries the video");
    // #21 seen at 0:02.0–0:02.2 comes on then (later than a second into the clip) and stands
    // to the end of both goals' clips (0:04), marked as scorer in his goal only.
    assert!(
        s.contains(r#"{"t":2,"p":[1,130,10,0,21,1]}"#)
            && s.contains(r#"{"t":4,"p":[1,130,10,0,21,1]}"#)
            && s.contains(r#"{"t":2,"p":[1,130,10,0,21,0]}"#)
            && !s.contains(r#""t":1.9,"#)
            && s.matches(r#""t":"#).count() == 42,
        "court positions of the scene missing or too many"
    );
    assert!(s.contains(r#"id="sim-play""#), "page to pass on cannot play the court view");
    let l = std::fs::read_to_string(&local).unwrap();
    assert!(l.contains(r#"src="file:///"#), "local page lacks the video");
    for want in ["Heimteam – Gastteam", "#21", "7.1 m", "1:1", "nicht gefunden", "#7 ?", "#44 ?", "6:0", "1 min", r#"data-s="60.0" data-e="75.0""#, "Zeitstrafe"] {
        assert!(s.contains(want), "page lacks {want:?}");
    }
    for name in ["Erika", "Muster"] {
        assert!(!s.contains(name), "page names {name:?}");
    }
    assert!(!s.contains("Auszeit</b>"), "timeout beyond the video placed");
    assert!(!s.contains("#21 ?"), "#21 flagged");
}

// ---------------------------------------------------------------- colors_test.go

/// OpenCV Lab of a few shirts as the camera sees them, to sRGB (checked against Bruce
/// Lindbloom's formulas), with a readable number.
#[test]
fn test_lab_hex() {
    for (l, a, b, hex, ink_want) in [
        (255.0, 128.0, 128.0, "#ffffff", "#16181d"),
        (0.0, 128.0, 128.0, "#000000", "#ffffff"),
        (180.8, 119.1, 184.3, "#bcb041", "#16181d"), // Leonberg yellow
        (49.5, 128.8, 131.7, "#322e2a", "#ffffff"),  // a dark away shirt
    ] {
        let h = lab_hex(l, a, b);
        assert!(h == hex && ink(&h) == ink_want, "Lab {l} {a} {b}: {} on {h}, want {ink_want} on {hex}", ink(&h));
    }
}

// ---------------------------------------------------------------- ballmodel_test.go

/// entries splits a frame into its people.
fn entries(f: &CourtFrame) -> Vec<Vec<i64>> {
    f.p.chunks(6).map(|c| c.to_vec()).collect()
}

/// The ball stays with the player seen with it (three times) until a pass at PassMS just
/// reaches the next, flies there straight at an even pace
/// (a sighting in flight, metres off, does not bend it) and then goes with him.
#[test]
fn model_ball_pass() {
    let mut rows = Vec::new();
    for f in (0..=90).step_by(3) {
        let ts = f as f64 / 30.0;
        rows.push(row(f, ts, 4, "heim", 9, 0.0, 0.0));
        rows.push(row(f, ts, 5, "heim", 11, 10.0, 0.0));
    }
    let br = |t, x, y| BallRow { t, x, y };
    let bi = BallInfo {
        paths: Some(vec![vec![
            br(0.2, 0.3, 0.2),
            br(0.3, 0.2, 0.3),
            br(0.4, 0.3, 0.3),
            br(0.5, 0.2, 0.4), // with #9
            br(0.8, 5.0, 4.0), // in flight: the floor point far behind the ball
            br(1.3, 9.8, 0.3),
            br(1.4, 9.9, 0.2),
            br(1.5, 9.8, 0.3),
            br(1.9, 10.1, 0.2),
            br(2.5, 10.2, 0.1), // with #11
        ]]),
        ..Default::default()
    };
    let fr = court_frames(&from_rows(rows), &[scene(0.0, 3.0, [7, 7])], &bi).remove(0);
    let hold = |f: &CourtFrame| entries(f).iter().find(|e| e[5] & 4 != 0).map(|e| e[4]).unwrap_or(0);
    for (k, x, y, holder) in [(2, 6, 6, 9), (5, 6, 6, 9), (7, 31, 6, 0), (9, 56, 6, 0), (13, 106, 6, 11), (25, 106, 6, 11)] {
        let f = &fr[k];
        let b = f.b.clone().unwrap_or_default();
        assert!(b.len() == 2 && (b[0] - x).abs() <= 2 && (b[1] - y).abs() <= 2, "t={}: ball {:?}, want about ({x}, {y})", f.t, f.b);
        assert_eq!(hold(f), holder, "t={}: holder", f.t);
    }
    assert!(fr[0].b.is_none() && fr[30].b.is_none(), "ball before the first and after the last sighting: {:?} {:?}", fr[0].b, fr[30].b);
}

/// A ball in the hand of a player 10 m from a camera 4 m up is seen on the floor metres
/// behind him; that is still his ball, one seen at his feet too, one beside him not.
#[test]
fn held_dist() {
    use crate::ballmodel::held_dist;
    let cam = [0.0, -16.0, 4.0];
    let p = [0.0, -6.0];
    let d = held_dist(p, &BallRow { t: 0.0, x: 0.0, y: -6.0 + 10.0 * 1.0 / 3.0 }, Some(&cam));
    assert!(d <= 0.01, "ball 1 m up: {d:.2} m off, want 0");
    let d = held_dist(p, &BallRow { t: 0.0, x: 0.0, y: -6.2 }, Some(&cam));
    assert!(d <= HOLD_M, "ball at his feet: {d:.2} m off");
    let d = held_dist(p, &BallRow { t: 0.0, x: 3.0, y: -6.0 }, Some(&cam));
    assert!(d >= HOLD_M, "ball 3 m beside: {d:.2} m off, want more than {HOLD_M}");
}

// ---------------------------------------------------------------- court_test.go

/// One player running along the court whose track id changes and who is lost for a moment,
/// carried twice in some frames, stays one dot without gap; his number is the one read most.
#[test]
fn court_links_tracks() {
    let mut rows = Vec::new();
    for f in (0..=90).step_by(3) {
        // 3 s at 30 fps, every 3rd frame
        let ts = f as f64 / 30.0;
        let mut r = row(f, ts, 1, "heim", 8, ts * 3.0, 2.0);
        if (30..45).contains(&f) {
            continue; // lost for half a second
        } else if f >= 45 {
            r.track = 7; // new track id
            if f == 60 {
                r.number = 3; // misread once
            }
        }
        rows.push(r);
        if f == 51 {
            // carried twice
            rows.push(row(f, ts, 9, "heim", 0, ts * 3.0 + 0.3, 2.2));
        }
        rows.push(row(f, ts, 2, "gast", 5, -5.0, -3.0));
    }
    let sc = Scene { start_s: 0.0, end_s: 3.0, tracks: "7".into(), side: "heim".into(), number: 8, caps: [7, 7], ..Default::default() };
    let fr = court_frames(&from_rows(rows), &[sc], &BallInfo::default()).remove(0);
    assert_eq!(fr.len(), 31, "{} frames, want 31", fr.len());
    for f in &fr {
        let home: Vec<Vec<i64>> = entries(f).into_iter().filter(|e| e[3] == 0).collect();
        assert!(home.len() == 1 && home[0][4] == 8 && home[0][5] == 1, "t={}: home {home:?}, want one person #8 marked as scorer", f.t);
        let want = f.t * 3.0 * 10.0;
        assert!((home[0][1] as f64 - want).abs() <= 3.0, "t={}: x {} dm, want about {want:.0}", f.t, home[0][1]);
    }
}

/// A team two players short has at most five on the court; who is there the whole scene
/// stays there, even where the tracker misses him.
#[test]
fn court_caps() {
    let mut rows = Vec::new();
    for f in (0..=60).step_by(3) {
        let ts = f as f64 / 30.0;
        for p in 0..7 {
            if p == 6 && f > 30 {
                continue; // the seventh comes and goes: beyond the cap anyway
            }
            if p == 0 && (15..36).contains(&f) {
                continue; // missed for 0.7 s
            }
            rows.push(row(f, ts, 10 + p, "gast", 20 + p, p as f64 * 3.0, p as f64 - 3.0 + ts));
        }
    }
    let ev = |kind: &str, side: &str, game_second| Event { kind: kind.into(), side: side.into(), game_second, ..Default::default() };
    let m = Match {
        events: vec![
            ev("zeitstrafe", "gast", 50),
            ev("zeitstrafe", "gast", 60),
            ev("zeitstrafe", "gast", 10), // over
            ev("zeitstrafe", "heim", 60),
        ],
        ..Default::default()
    };
    let c = caps(&m, 140);
    assert_eq!(c, [6, 5], "caps {c:?}, want [6 5]");
    let fr = court_frames(&from_rows(rows), &[scene(0.0, 2.0, c)], &BallInfo::default()).remove(0);
    let mut ids = std::collections::BTreeSet::new();
    for f in &fr {
        let es = entries(f);
        assert_eq!(es.len(), 5, "t={}: {} people, want 5", f.t, es.len());
        for e in &es {
            ids.insert(e[0]);
        }
    }
    assert_eq!(ids.len(), 5, "{} ids over the scene, want the same 5 throughout", ids.len());
}

/// A team swaps its goalkeeper for a seventh field player: never more than seven on the
/// court, the goalkeeper goes off through the substitution area, the seventh field player
/// comes on. A goalkeeper who only leaves the picture at his goal stays.
#[test]
fn court_keeper_swap() {
    let mut rows = Vec::new();
    for f in (0..=120).step_by(3) {
        // 4 s
        let ts = f as f64 / 30.0;
        for p in 0..6 {
            rows.push(row(f, ts, 10 + p, "heim", 20 + p, 5.0 + p as f64 * 2.0, p as f64 - 3.0));
        }
        if ts <= 1.0 {
            // runs from his goal to the bench
            rows.push(row(f, ts, 1, "tw_heim", 1, 19.0 - 17.0 * ts, -9.0 * ts));
        }
        if ts >= 2.5 {
            // comes on at the bench, far from the goal
            rows.push(row(f, ts, 30, "heim", 30, 0.0, -9.0));
        }
    }
    let fr = court_frames(&from_rows(rows), &[scene(0.0, 4.0, [7, 7])], &BallInfo::default()).remove(0);
    for f in &fr {
        let (mut keepers, mut field) = (0, 0);
        for e in entries(f) {
            match e[3] {
                1 => keepers += 1,
                0 => field += 1,
                _ => {}
            }
        }
        assert!(keepers + field <= 7, "t={}: {} on the court", f.t, keepers + field);
        if f.t == 0.5 {
            assert!(keepers == 1 && field == 6, "t=0.5: {keepers} keepers, {field} field, want 1 and 6");
        }
        if f.t == 4.0 {
            assert!(keepers == 0 && field == 7, "t=4: {keepers} keepers, {field} field, want 0 and 7");
        }
    }
}

/// The camera does not show a team's goal: its goalkeeper, seen a little after the scene,
/// stands there assumed, and takes one of the seven places.
#[test]
fn court_keeper_out_of_picture() {
    let mut rows = Vec::new();
    for f in (0..=60).step_by(3) {
        // 2 s with seven home field players on the far side
        let ts = f as f64 / 30.0;
        for p in 0..7 {
            rows.push(row(f, ts, 10 + p, "heim", 20 + p, 8.0 + p as f64, p as f64 - 3.0));
        }
    }
    for f in (150..=180).step_by(3) {
        // seen 3 s after the scene
        rows.push(row(f, f as f64 / 30.0, 1, "tw_heim", 1, -19.0, 0.5));
    }
    let fr = court_frames(&from_rows(rows), &[scene(0.0, 2.0, [7, 7])], &BallInfo::default()).remove(0);
    for f in &fr {
        let mut keeper: Option<Vec<i64>> = None;
        let mut field = 0;
        for e in entries(f) {
            match e[3] {
                1 => keeper = Some(e),
                0 => field += 1,
                _ => {}
            }
        }
        let k = keeper.clone().unwrap_or_default();
        assert!(
            keeper.is_some() && k[1] == -190 && k[2] == 5 && k[4] == 1 && k[5] == 2,
            "t={}: goalkeeper {keeper:?}, want assumed #1 at (-19, 0.5)",
            f.t
        );
        assert_eq!(field, 6, "t={}: {field} field players, want 6 beside the goalkeeper", f.t);
    }
}

#[test]
fn court_keeper_stays_at_goal() {
    let mut rows = Vec::new();
    for f in (0..=120).step_by(3) {
        let ts = f as f64 / 30.0;
        for p in 0..6 {
            rows.push(row(f, ts, 10 + p, "gast", 20 + p, -5.0 + p as f64 * 2.0, p as f64 - 3.0));
        }
        if ts <= 1.0 {
            // the camera pans away from his goal
            rows.push(row(f, ts, 1, "tw_gast", 12, 18.0, 1.0));
        }
        if ts >= 2.5 {
            // a stray detection on the other side
            rows.push(row(f, ts, 30, "gast", 30, -15.0, 5.0));
        }
    }
    let fr = court_frames(&from_rows(rows), &[scene(0.0, 4.0, [7, 7])], &BallInfo::default()).remove(0);
    let last = entries(fr.last().unwrap());
    let (mut keepers, mut field) = (0, 0);
    for e in &last {
        match e[3] {
            3 => {
                keepers += 1;
                assert!(e[1] == 180 && e[5] & 2 != 0, "goalkeeper {e:?}, want at (18, 1) marked out of the picture");
            }
            2 => field += 1,
            _ => {}
        }
    }
    assert!(keepers == 1 && field == 6, "at the end {keepers} goalkeepers, {field} field players, want 1 and 6");
}

/// The ball is drawn where SAM saw it and across short gaps; the player whose track holds it
/// is marked.
#[test]
fn court_ball_and_holder() {
    let mut rows = Vec::new();
    for f in (0..=60).step_by(3) {
        let ts = f as f64 / 30.0;
        rows.push(row(f, ts, 4, "heim", 9, 1.0, 1.0));
        rows.push(row(f, ts, 5, "heim", 11, 6.0, 1.0));
    }
    let br = |t, x, y| BallRow { t, x, y };
    let mut bi = BallInfo {
        balls: vec![br(0.0, 1.0, 1.5), br(0.1, 1.0, 1.5), br(0.5, 6.0, 1.5), br(1.5, 6.0, 1.5)], // a pass 0.1–0.5 s
        holders: vec![HolderRow { t: 0.0, track: 4 }, HolderRow { t: 0.2, track: -1 }, HolderRow { t: 0.6, track: 5 }],
        ..Default::default()
    };
    bi.holders[1].track = 99; // nobody on the court
    let fr = court_frames(&from_rows(rows), &[scene(0.0, 2.0, [7, 7])], &bi).remove(0);
    let at = |tt: f64| fr.iter().find(|f| (f.t - tt).abs() < 1e-6).unwrap_or_else(|| panic!("no frame at {tt}")).clone();
    let b = at(0.3).b.unwrap_or_default();
    assert!(b.len() == 2 && b[0] == 35, "ball at 0.3 s {b:?}, want halfway the pass (3.5 m)");
    assert!(at(1.0).b.is_none(), "ball at 1.0 s {:?}, want none (a second without a sighting)", at(1.0).b);
    let holder = |f: &CourtFrame| entries(f).iter().find(|e| e[5] & 4 != 0).map(|e| e[4]).unwrap_or(0);
    assert_eq!(holder(&at(0.0)), 9, "holder at 0 s");
    assert_eq!(holder(&at(0.2)), 0, "holder at 0.2 s");
    assert_eq!(holder(&at(0.6)), 11, "holder at 0.6 s");
}

/// A sighting that no neighbour reaches at the speed of a thrown ball is dropped.
#[test]
fn test_plausible_balls() {
    let br = |t, x, y| BallRow { t, x, y };
    let got = plausible_balls(&[br(0.0, 0.0, 0.0), br(0.1, 1.0, 0.0), br(0.2, 9.0, 0.0), br(0.3, 2.0, 0.0), br(2.0, 5.0, 5.0)]);
    assert!(
        got.len() == 3 && got[0].x == 0.0 && got[1].x == 1.0 && got[2].x == 2.0,
        "kept {got:?}, want the ball at 0, 1 and 2 m (not the jump to 9 m, not the lone one)"
    );
}

/// Two players of a team read as #11 at the same time: the one read more often keeps it,
/// the other shows his next number, or none; a later one may be #11 again.
#[test]
fn test_unique_numbers() {
    let at = |from: usize, to: usize| {
        let mut x = nans(10);
        for v in &mut x[from..=to] {
            *v = 1.0;
        }
        x
    };
    let p = |role: i64, x: Vec<f64>, votes: &[(i64, i64)]| Path { role, x, votes: votes.iter().copied().collect::<BTreeMap<_, _>>(), ..Default::default() };
    let mut ps = vec![
        p(0, at(0, 5), &[(11, 5)]),
        p(0, at(3, 9), &[(11, 2), (81, 1)]),
        p(0, at(0, 9), &[(11, 1)]),
        p(2, at(0, 9), &[(11, 4)]), // the other team
        p(0, at(7, 9), &[(29, 3)]), // no clash
        p(0, at(6, 9), &[(11, 3)]), // after the first, read more than the second
    ];
    unique_numbers(&mut ps);
    let got: Vec<i64> = ps.iter().map(|p| p.number).collect();
    assert_eq!(got, vec![11, 81, 0, 11, 29, 11]);
}

// ---------------------------------------------------------------- goldens from Go

/// A synthetic run (testdata/synth_run, written by a temporary Go test) through Go's Run and
/// SceneSpans (testdata/synth_out): the pages must match byte for byte, incl. html/template
/// escaping of names and the video URL, the court view with and without the ball.
#[test]
fn golden_pages_match_go() {
    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata");
    for (tag, with_ball, all) in [("plain", false, false), ("ball", true, false), ("ballall", true, true)] {
        let dir = tempfile::tempdir().unwrap();
        for f in [
            "run.json",
            "match.json",
            "events.csv",
            "goals.json",
            "stats/players.csv",
            "stats/scorers.csv",
            "stats/formations.csv",
            "stats/shots_heim.png",
            "stats/heatmap_gast.png",
            "scoreboard.csv",
            "teams.json",
            "calibration.json",
            "tracks.csv",
            "ball_sam3.csv",
            "possession.csv",
        ] {
            let dst = dir.path().join(f);
            std::fs::create_dir_all(dst.parent().unwrap()).unwrap();
            std::fs::copy(base.join("synth_run").join(f), dst).unwrap();
        }
        if all {
            std::fs::copy(base.join("synth_run/ball_sam3.csv"), dir.path().join("ball_sam3_all.csv")).unwrap();
        }
        let d = dir.path().to_str().unwrap();
        let (local, share) = crate::run(d, with_ball).unwrap();
        for (p, name) in [(local, "report.html"), (share, "report_teilen.html")] {
            let mut got = std::fs::read_to_string(&p).unwrap();
            // the section „Statistik“ is new in the Rust port (hb_matchstats): not in the goldens
            let a = got.find("<section>\n  <h2>Statistik</h2>").expect("statistics section");
            let b = got.find(crate::matchstats::BEFORE).unwrap();
            assert!(got[a..b].contains("Spielverlauf") && got[a..b].contains("Torhüter"), "{tag} {name}: statistics");
            got.replace_range(a..b, "");
            let want = std::fs::read_to_string(base.join("synth_out").join(format!("{tag}_{name}"))).unwrap();
            if got != want {
                let line = got.lines().zip(want.lines()).position(|(a, b)| a != b).unwrap_or(0);
                panic!(
                    "{tag} {name}: differs from Go at line {}:\n  go: {}\n  rs: {}",
                    line + 1,
                    want.lines().nth(line).unwrap_or("").chars().take(300).collect::<String>(),
                    got.lines().nth(line).unwrap_or("").chars().take(300).collect::<String>()
                );
            }
        }
        let spans = crate::scene_spans(d).unwrap();
        let txt: Vec<String> =
            spans.iter().map(|s| format!("[{} {}]", hb_gocompat::format_g(s[0]), hb_gocompat::format_g(s[1]))).collect();
        let want = std::fs::read_to_string(base.join("synth_out").join(format!("{tag}_spans.txt"))).unwrap();
        assert_eq!(format!("[{}]\n", txt.join(" ")), want, "{tag}: scene spans");
    }
}

/// The coach's note from the viewer joins the label of the report scene.
#[test]
fn notes_from_scenes_json() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("scenes.json"),
        r#"{"scenes":[{"kind":"tor","comment":"Kempa","refs":{"event_seq":3}},{"kind":"ueberzahl","comment":"nein","refs":{"event_seq":5}},
            {"kind":"szene","comment":"eigene","refs":{"event_seq":0}},{"kind":"strafe","refs":{"event_seq":5}}]}"#,
    )
    .unwrap();
    let n = crate::scenes::notes(dir.path().to_str().unwrap());
    assert_eq!(n.len(), 1);
    assert_eq!(n[&3], "Kempa");
}
