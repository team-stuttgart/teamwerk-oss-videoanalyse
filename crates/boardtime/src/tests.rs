use super::*;

fn rd(ts: f64, h: i64, g: i64, c: f64) -> Reading {
    Reading { time_s: ts, home: h, guest: g, clock_s: -1, conf: c, score_conf: c, frame: 0 }
}

#[test]
fn timeline_filters_blur() {
    let mut rs = Vec::new();
    let mut add = |ts, h, g, c| rs.push(rd(ts, h, g, c));
    add(0.0, 0, 0, 0.2);
    add(0.1, 0, 0, 0.2);
    add(13.9, 8, 8, 0.12); // blur misread, single
    add(37.3, 0, 0, 0.17);
    add(38.6, 1, 0, 0.2);
    add(38.7, 1, 0, 0.2);
    add(42.8, 1, 18, 0.0); // low confidence
    add(72.8, 1, 1, 0.14);
    add(72.9, 1, 1, 0.14);
    add(80.0, 0, 1, 0.3); // decreasing: misread
    add(80.1, 0, 1, 0.3);
    let (states, ch) = timeline(&rs, 0.05, 2, 3.0);
    assert_eq!(states.len(), 3, "states = {states:?}");
    assert!(ch.len() == 2 && ch[0].side == "heim" && ch[1].side == "gast", "changes = {ch:?}");
    assert!(ch[0].after_s == 37.3 && ch[0].before_s == 38.6, "first change window {:.1}..{:.1}, want 37.3..38.6", ch[0].after_s, ch[0].before_s);
}

#[test]
fn timeline_takes_correction() {
    let mut rs = Vec::new();
    let mut add = |ts: f64, h, g, n| {
        for i in 0..n {
            rs.push(Reading { time_s: ts + i as f64 * 0.1, home: h, guest: g, clock_s: -1, conf: 0.4, score_conf: 0.4, frame: 0 });
        }
    };
    add(400.0, 4, 2, 20);
    add(415.0, 4, 3, 10); // wrong entry on the board
    add(440.0, 4, 2, 30); // corrected
    add(520.0, 5, 2, 10);
    let (states, ch) = timeline(&rs, 0.05, 2, 3.0);
    assert!(states.len() == 2 && states[0].home == 4 && states[0].guest == 2 && states[1].home == 5, "states = {states:?}, want 4:2 then 5:2");
    assert!(ch.len() == 1 && ch[0].side == "heim" && ch[0].after_s >= 440.0, "changes = {ch:?}, want one home goal after the correction");
}

#[test]
fn clock_anchors_consistent() {
    let rs = vec![
        Reading { time_s: 37.3, clock_s: 25, conf: 0.2, ..Default::default() },
        Reading { time_s: 38.6, clock_s: 26, conf: 0.2, ..Default::default() },
        Reading { time_s: 50.0, clock_s: 488, conf: 0.2, ..Default::default() },
    ];
    let a = clock_anchors(&rs, 0.05, 5.0);
    assert_eq!(a.len(), 2, "anchors = {a:?}, want the two consistent readings");
}

#[test]
fn single_reading_fills_gap() {
    let mut rs = Vec::new();
    let mut add = |ts, h, g| rs.push(rd(ts, h, g, 0.2));
    add(70.0, 1, 1);
    add(71.0, 1, 1);
    add(192.6, 2, 1); // seen once
    add(255.0, 2, 2);
    add(256.0, 2, 2);
    let (states, ch) = timeline(&rs, 0.05, 2, 3.0);
    assert!(states.len() == 3 && ch.len() == 2 && ch[0].before_s == 192.6 && ch[1].after_s == 192.6, "states {states:?} changes {ch:?}");
}

#[derive(serde::Serialize)]
struct GState {
    home: i64,
    guest: i64,
    first_s: f64,
    last_s: f64,
    n: i64,
}

#[derive(serde::Serialize)]
struct GChange {
    side: String,
    home: i64,
    guest: i64,
    after_s: f64,
    before_s: f64,
}

#[derive(serde::Serialize)]
struct GOut {
    readings: usize,
    first: String,
    states: Vec<GState>,
    changes: Vec<GChange>,
    clock: Vec<[f64; 2]>,
    to_video: Vec<[f64; 2]>,
}

/// Golden cross-check against the Go implementation on the Leonberg scoreboard.csv
/// (same parameters as goals/run.go; golden in testdata/local, not in git).
#[test]
fn golden_leonberg() {
    let (Some(run), Some(go)) = (hb_testutil::fixture_run(), hb_testutil::golden(env!("CARGO_MANIFEST_DIR"), "local/leonberg_boardtime.json")) else {
        eprintln!("fixture or golden missing, skipped");
        return;
    };
    let rs = read_readings(run.join("scoreboard.csv")).unwrap();
    let (states, changes) = timeline(&rs, 0.05, 2, 3.0);
    let clock = clock_anchors(&rs, 0.05, 6.0);
    let out = GOut {
        readings: rs.len(),
        first: rs[0].to_string(),
        states: states.iter().map(|s| GState { home: s.home, guest: s.guest, first_s: s.first_s, last_s: s.last_s, n: s.n }).collect(),
        changes: changes.iter().map(|c| GChange { side: c.side.clone(), home: c.home, guest: c.guest, after_s: c.after_s, before_s: c.before_s }).collect(),
        clock: clock.iter().map(|a| [a.video_s, a.game_s as f64]).collect(),
        to_video: (0..30).map(|k| {
            let g = k as f64 * 60.0 + 7.5;
            let (v, d) = to_video_near(&clock, g).unwrap();
            [v, d]
        }).collect(),
    };
    let rust = String::from_utf8(hb_gocompat::json_marshal_indent(&out, " ").unwrap()).unwrap();
    hb_testutil::assert_matches_go("boardtime", &go, &rust);
}

#[test]
fn video_range_spans_a_stoppage() {
    let a = |video_s: f64, game_s: i64| ClockAnchor { video_s, game_s };
    // clock 12:00 at 800 s, a 40 s stop, 14:20 at 975 s
    let anchors = [a(800.0, 720), a(805.0, 725), a(975.0, 860), a(980.0, 865)];
    // 12:53 = 773: earliest right after the anchor before, latest right before the one after
    assert_eq!(to_video_range(&anchors, 773.0), Some((853.0, 888.0)));
    // on an anchor: no range
    assert_eq!(to_video_range(&anchors, 725.0), Some((805.0, 805.0)));
    // outside: one side only
    assert_eq!(to_video_range(&anchors, 900.0), Some((1015.0, 1015.0)));
    assert_eq!(to_video_range(&[], 10.0), None);
}

// Frid/Mühl 19.12.: the clock cells were unreadable (conf 0), the score well read. The score
// confidence alone decides whether a score reading counts.
#[test]
fn score_counts_despite_unreadable_clock() {
    let mut rs = Vec::new();
    for i in 0..10 {
        let r = Reading { conf: 0.0, score_conf: 0.4, ..Default::default() };
        rs.push(Reading { time_s: i as f64 * 0.5, home: 0, guest: 0, ..r });
        rs.push(Reading { time_s: 20.0 + i as f64 * 0.5, home: 1, guest: 0, ..r });
    }
    let (states, changes) = timeline(&rs, 0.05, 2, 3.0);
    assert_eq!(states.len(), 2);
    assert_eq!(changes.len(), 1);
    assert_eq!((changes[0].after_s, changes[0].before_s), (4.5, 20.0));
}

#[test]
fn read_readings_with_and_without_score_conf() {
    let dir = std::env::temp_dir().join(format!("hb_boardtime_sc_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let old = dir.join("old.csv");
    std::fs::write(&old, "frame,time_s,clock_s,home,guest,conf\n1,0.040,-1,2,1,0.30\n").unwrap();
    let new = dir.join("new.csv");
    std::fs::write(&new, "frame,time_s,clock_s,home,guest,conf,score_conf\n1,0.040,-1,2,1,0.00,0.45\n").unwrap();
    assert_eq!(read_readings(&old).unwrap()[0].score_conf, 0.30);
    let r = read_readings(&new).unwrap()[0];
    assert_eq!((r.conf, r.score_conf), (0.0, 0.45));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn double_jump_offers_both_orders() {
    let mut rs = Vec::new();
    for i in 0..5 {
        rs.push(rd(i as f64, 8, 10, 0.4));
        rs.push(rd(30.0 + i as f64, 9, 11, 0.4));
    }
    let (_, changes) = timeline(&rs, 0.05, 2, 3.0);
    let got: Vec<(i64, i64)> = changes.iter().map(|c| (c.home, c.guest)).collect();
    assert_eq!(got, vec![(8, 11), (9, 10), (9, 11)]);
    assert!(changes.iter().all(|c| c.after_s == 4.0 && c.before_s == 30.0));
}

fn rds(from: f64, n: usize, h: i64, g: i64) -> Vec<Reading> {
    (0..n).map(|i| rd(from + i as f64 * 0.5, h, g, 0.4)).collect()
}

// Flicker: single frames read wrongly (a 0 lit as 8, a score from later) do not create or
// reorder goals; the windows lie between the last reading of the old and the first of the
// new score.
#[test]
fn align_ignores_flicker() {
    let mut rs = rds(0.0, 20, 0, 0);
    rs.push(rd(10.5, 8, 0, 0.4)); // 0 read as 8
    rs.extend(rds(20.0, 20, 1, 0));
    rs.push(rd(25.2, 1, 1, 0.4)); // flicker: the next score too early
    rs.extend(rds(40.0, 20, 1, 1));
    let a = align_to_report(&rs, &[(1, 0), (1, 1)], 0.05).unwrap();
    let got: Vec<(i64, i64, f64, f64)> = a.changes.iter().map(|c| (c.home, c.guest, c.after_s, c.before_s)).collect();
    assert_eq!(got, vec![(1, 0, 9.5, 20.0), (1, 1, 29.5, 40.0)]);
    assert_eq!((a.seen, a.total, a.contradicting), (3, 3, 2));
}

// A score never seen (board out of view) lies between its neighbours; a side swapped board
// or a board without report scores gives None.
#[test]
fn align_unseen_score_and_fallback() {
    let mut rs = rds(0.0, 10, 0, 0);
    rs.extend(rds(20.0, 10, 1, 0));
    rs.extend(rds(60.0, 10, 2, 1));
    let a = align_to_report(&rs, &[(1, 0), (1, 1), (2, 1)], 0.05).unwrap();
    let c = a.changes.iter().find(|c| (c.home, c.guest) == (1, 1)).unwrap();
    assert_eq!((c.side.as_str(), c.after_s, c.before_s), ("gast", 24.5, 60.0));
    assert!(align_to_report(&rds(0.0, 10, 5, 9), &[(1, 0), (1, 1)], 0.05).is_none());
    assert!(align_to_report(&rs, &[], 0.05).is_none());
}
