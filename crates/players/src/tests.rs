use super::*;

#[test]
fn measure_numbers_test() {
    let dir = std::env::temp_dir().join(format!("hb_players_mn_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let csv = "frame,time_s,track,role,number,x,y,x_smooth,y_smooth,u,v,status\n".to_string()
        + "1,0.0,1,heim,11,0,0,0,0,100.0,200.0,gemessen\n"
        + "1,0.0,2,gast,38,0,0,0,0,300.0,200.0,gemessen\n"
        + "1,0.0,3,gast,,0,0,0,0,500.0,200.0,gemessen\n"
        + "1,0.0,4,schiri,,0,0,0,0,700.0,200.0,gemessen\n";
    let gt = "frame,time_s,team,u,v,number\n".to_string()
        + "1,0.0,heim,100.4,200.0,11\n" // right
        + "1,0.0,gast,300.0,199.5,77\n" // wrong
        + "1,0.0,gast,500.0,200.0,43\n" // none
        + "1,0.0,heim,700.0,200.0,8\n" // referee track: lost
        + "1,0.0,x,900.0,200.0,0\n";
    std::fs::write(dir.join("tracks.csv"), csv).unwrap();
    std::fs::write(dir.join(GROUND_TRUTH_CSV), gt).unwrap();
    let ts = hb_tracks::read(dir.join("tracks.csv")).unwrap();
    let q = measure_numbers(&dir.to_string_lossy(), &ts).unwrap();
    std::fs::remove_dir_all(&dir).ok();
    let want = NumberQuality { field: 3, numbered: 2, labelled: true, right: 1, wrong: 1, none: 1, lost: 1, ..Default::default() };
    assert_eq!(q, want);
}

fn pt(frame: i64, t: f64, x: f64, status: &'static str) -> Point {
    Point { frame, time_s: t, x, y: 0.0, status, obs_idx: if status == hb_mot::MEASURED { 0 } else { -1 } }
}

#[test]
fn fill_gaps_interpolates_short_gaps() {
    let frames: Vec<Point> = (0..6).map(|f| Point { frame: f, time_s: f as f64 * 0.5, ..Default::default() }).collect();
    let mut ts = vec![Track {
        points: vec![pt(0, 0.0, 0.0, hb_mot::MEASURED), pt(1, 0.5, 9.0, hb_mot::PREDICTED), pt(3, 1.5, 3.0, hb_mot::MEASURED)],
        ..Default::default()
    }];
    assert_eq!(fill_gaps(&mut ts, &frames, MAX_FILL_S), 2);
    let xs: Vec<f64> = ts[0].points.iter().map(|p| p.x).collect();
    assert_eq!(xs, vec![0.0, 1.0, 2.0, 3.0]);
    assert_eq!(ts[0].points[1].status, hb_mot::INTERPOLATED);
}

#[test]
fn cap_identified_drops_predicted_and_short() {
    let mk = |role: &str, n: usize, st: &'static str| Track {
        role: role.into(),
        points: (0..n).map(|i| pt(i as i64, i as f64, 0.0, if i == 0 { st } else { hb_mot::MEASURED })).collect(),
        ..Default::default()
    };
    let mut ts = vec![mk(teams::REFEREE, 5, hb_mot::MEASURED), mk(teams::REFEREE, 3, hb_mot::MEASURED), mk(teams::REFEREE, 9, hb_mot::PREDICTED)];
    // frame 0: three referees, the predicted point goes first; frames 1-2: the two that
    // held the places keep them, also without numbers (no turns frame by frame).
    assert_eq!(cap_identified(&mut ts), 3);
    assert_eq!(ts[2].points.len(), 6);
    assert_eq!(ts[0].points.len(), 5);
    assert_eq!(ts[1].points.len(), 3);
}

#[test]
fn cap_identified_keeps_the_previous_holder() {
    use hb_mot::{MEASURED, Point};
    // Seven identified heim players over frames 0..10: track 7 is long but appears only
    // from frame 5; the six others hold the places since frame 0 and keep them.
    let mk = |id: i64, from: i64, len: usize| {
        let points: Vec<Point> = (0..len as i64)
            .map(|k| Point { frame: from + k, time_s: (from + k) as f64, status: MEASURED, ..Default::default() })
            .collect();
        let n = points.len();
        Track { id, role: "heim".into(), points, point_number: vec![id + 1; n], ..Default::default() }
    };
    let mut ts: Vec<Track> = (1..=6).map(|id| mk(id, 0, 10)).collect();
    ts.push(mk(7, 5, 50));
    assert_eq!(cap_identified(&mut ts), 5);
    assert!(ts[..6].iter().all(|t| t.points.len() == 10));
    assert_eq!(ts[6].points[0].frame, 10);
}

#[test]
fn cap_identified_lets_a_newcomer_in_only_after_hold_s() {
    // Six anonymous heim places at 10 frames per second: five measured all along, the sixth
    // measured until frame 4 and only estimated afterwards. A newcomer 5 m away is measured
    // from frame 5: it takes the place once measured for HOLD_S (frame 10), not earlier,
    // and the places do not turn frame by frame.
    let mk = |id: i64, x: f64, from: i64, measured_to: i64| Track {
        id,
        role: "heim".into(),
        points: (from..30)
            .map(|f| pt(f, f as f64 * 0.1, x, if f <= measured_to { hb_mot::MEASURED } else { hb_mot::PREDICTED }))
            .collect(),
        ..Default::default()
    };
    let mut ts: Vec<Track> = (1..=5).map(|id| mk(id, id as f64 * 3.0, 0, 99)).collect();
    ts.push(mk(6, 20.0, 0, 4));
    ts.push(mk(7, 25.0, 5, 99));
    cap_identified(&mut ts);
    let frames = |t: &Track| t.points.iter().map(|p| p.frame).collect::<Vec<_>>();
    assert_eq!(frames(&ts[5]), (0..10).collect::<Vec<_>>());
    assert_eq!(frames(&ts[6]), (10..30).collect::<Vec<_>>());
}

#[test]
fn substitution_zone_and_groups() {
    assert!(in_substitution_zone(0.0, 9.0));
    assert!(!in_substitution_zone(7.0, 9.0));
    let p = Person { x: -19.0, y: 0.0, ..Default::default() };
    assert_eq!(group_of(teams::REFEREE, &p), "tw_links");
    assert_eq!(group_of(teams::HOME, &p), teams::HOME);
}

#[test]
fn count_jumps_test() {
    let mut rows: Vec<hb_tracks::Row> = Vec::new();
    for i in 0..=20 {
        // #8 walks along x at 2 m/s for 2 s, from 1.0 to 1.4 s on a piece 10 m away
        let ts = 0.1 * i as f64;
        let mut x = 2.0 * ts;
        if (10..=14).contains(&i) {
            x += 10.0;
        }
        rows.push(hb_tracks::Row { time_s: ts, role: "heim".into(), number: 8, xs: x, ..Default::default() });
    }
    rows.push(hb_tracks::Row { time_s: 0.0, role: "schiri".into(), xs: 50.0, ..Default::default() });
    rows.push(hb_tracks::Row { time_s: 3.0, role: "gast".into(), ..Default::default() });
    let (j, s) = quality::count_jumps(&rows);
    assert!(j == 2 && s == 3.0, "jumps {j}, seconds {s}"); // there and back
}

#[test]
fn cap_identified_prefers_numbered_players() {
    use hb_mot::{INTERPOLATED, MEASURED, Point};
    let pt = |status| Point { frame: 1, time_s: 0.0, x: 0.0, y: 0.0, status, obs_idx: -1 };
    // Track id, status in frame 1, number there, track length (padding in other frames).
    let mk = |id: i64, status: &'static str, number: i64, len: usize| {
        let mut points = vec![pt(status)];
        for k in 1..len {
            points.push(Point { frame: id * 1000 + k as i64, ..pt(MEASURED) });
        }
        let n = points.len();
        Track { id, role: "heim".into(), points, point_number: vec![number; n], ..Default::default() }
    };
    let mut ts = vec![
        mk(1, MEASURED, 0, 500),     // anonymous, measured, long
        mk(2, MEASURED, 0, 400),     // anonymous, measured
        mk(3, INTERPOLATED, 7, 50),  // identified #7, estimated: keeps its place
        mk(4, MEASURED, 4, 60),
        mk(5, MEASURED, 5, 60),
        mk(6, MEASURED, 6, 60),
        mk(8, MEASURED, 8, 60),
        mk(9, INTERPOLATED, 4, 30),  // second #4 in the frame: counts as anonymous
    ];
    assert_eq!(cap_identified(&mut ts), 2);
    let in_frame: Vec<i64> = ts.iter().filter(|t| t.points.iter().any(|p| p.frame == 1)).map(|t| t.id).collect();
    assert_eq!(in_frame, vec![1, 3, 4, 5, 6, 8]);
    // point_number stays aligned with the points
    assert!(ts.iter().all(|t| t.point_number.len() == t.points.len()));
}

/// A person at (x, y) with the head at height h, seen by a camera behind the near sideline.
fn seated_setup() -> (CourtGeometry, impl Fn(f64, f64, f64) -> Person) {
    let intr = hb_camera::Intrinsics { f: 1400.0, cx: 960.0, cy: 540.0, width: 1920, height: 1080, ..Default::default() };
    let c: [f64; 3] = [0.0, -18.0, 6.0];
    let d = [0.0 - c[0], 9.0 - c[1], 0.0 - c[2]];
    let r = hb_camera::matrix_from_pan_tilt_roll(
        d[0].atan2(d[1]).to_degrees(),
        d[2].atan2(d[0].hypot(d[1])).to_degrees(),
        0.0,
    );
    let g = CourtGeometry {
        calibration: hb_geometry::Calibration { intr, c, pano_to_court: hb_la::identity(), ..Default::default() },
        poses: [(
            1,
            hb_geometry::Pose { frame: 1, r: Some(r), status: hb_geometry::STATUS_OK.into(), ..Default::default() },
        )]
        .into_iter()
        .collect(),
        segments: Vec::new(),
    };
    let person = move |x: f64, y: f64, h: f64| {
        let (foot, ok1) = hb_camera::project(&intr, c, &r, [x, y, 0.0]);
        let (head, ok2) = hb_camera::project(&intr, c, &r, [x, y, h]);
        assert!(ok1 && ok2, "not in view");
        Person { frame: 1, x, y, x1: head[0] - 15.0, x2: head[0] + 15.0, y1: head[1], y2: foot[1], ..Default::default() }
    };
    (g, person)
}

#[test]
fn seated_at_sidelines() {
    let (g, person) = seated_setup();
    // (name, x, y, h, seated_spectator (hb players), seated_at_sideline (examples))
    for (name, x, y, h, spectator, seated) in [
        ("bench at the far line", 4.0, 9.8, 1.2, false, true),
        ("player at the far line", 4.0, 9.8, 1.75, false, false),
        ("low player in the middle", 4.0, 3.0, 1.2, false, false), // away from the lines: never by height
        ("beyond the far line", 4.0, 10.6, 1.75, true, false),
        ("spectator at the near line", 2.0, -9.6, 1.1, true, true),
    ] {
        let p = person(x, y, h);
        assert_eq!(seated_spectator(&g, &p), spectator, "{name}: seated_spectator");
        assert_eq!(seated_at_sideline(&g, &p), seated, "{name}: seated_at_sideline");
    }
}
