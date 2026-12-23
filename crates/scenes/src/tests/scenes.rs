use hb_goals::Goal;

use super::*;

/// Goals: shot moment from goals.json, board window only, no score change, and clock only.
#[test]
fn goals() {
    let inp = Input {
        events: vec![
            ev(1, 26, "tor", "heim", 21, 1, 0),
            ev(2, 59, "tor", "gast", 73, 1, 1),
            ev(3, 175, "tor", "heim", 8, 2, 1),
            ev(4, 237, "7m_tor", "gast", 77, 2, 2),
        ],
        clock: running_clock(0, 240, 12.0),
        goals: vec![
            Goal { seq: 1, goal_s: 35.1, board_before_s: 38.6, window_from: 30.6, window_to: 38.6, report_track: 24, ..Default::default() },
            Goal { seq: 2, goal_s: -1.0, board_before_s: 72.8, window_from: 59.9, window_to: 72.8, report_track: -1, ..Default::default() },
            Goal { seq: 3, goal_s: 187.2, board_before_s: -1.0, window_from: 180.0, window_to: 195.0, report_track: 67, ..Default::default() },
        ],
        start_s: 0.0,
        end_s: 300.0,
        ..Default::default()
    };
    let r = build(inp);
    assert!(
        r.scenes.len() == 4 && r.outside == 0,
        "got {} scenes, {} outside; want 4, 0",
        r.scenes.len(),
        r.outside
    );
    let s = find(&r, KIND_GOAL, 1);
    assert!(
        s.anchor_s == 35.1 && s.start_s == 27.1 && s.end_s == 38.1,
        "shot moment: got {:.1} [{:.1}, {:.1}]",
        s.anchor_s,
        s.start_s,
        s.end_s
    );
    assert!(
        has(&s.sources, SRC_BOARD) && has(&s.sources, SRC_VIDEO) && s.confidence >= 0.9 && !s.needs_review,
        "goal with board change: sources {:?} conf {:.2} review {}",
        s.sources,
        s.confidence,
        s.needs_review
    );
    assert!(
        s.title == "Tor Heim #21 · 1:0" && s.score == "1:0" && s.refs.goal_seq == 1,
        "title {:?} score {:?} goal ref {}",
        s.title,
        s.score,
        s.refs.goal_seq
    );
    assert!(
        s.players.len() == 1 && s.players[0] == Player { number: 21, role: "schuetze".into(), track: 24 },
        "players {:?}",
        s.players
    );

    let s = find(&r, KIND_GOAL, 2); // board window, no shot moment
    assert!(
        s.start_s == 59.9 && s.end_s == 72.8 && s.anchor_s == 68.8 && !has(&s.sources, SRC_VIDEO) && !s.needs_review,
        "board window: {s:?}"
    );

    let s = find(&r, KIND_GOAL, 3); // no score change on the board
    assert!(
        s.needs_review && s.note.contains("Standwechsel") && !has(&s.sources, SRC_BOARD),
        "goal without board change must be reviewed: {s:?}"
    );

    let s = find(&r, KIND_GOAL, 4); // not in goals.json: clock, report time 237 → video 249
    assert!(
        s.anchor_s == 249.0 && s.start_s == 239.0 && s.end_s == 251.0 && has(&s.sources, SRC_CLOCK) && !s.needs_review,
        "clock goal: {s:?}"
    );
    assert!(s.title == "7m-Tor Gast #77 · 2:2" && s.detail == "7m_tor", "title {:?} detail {:?}", s.title, s.detail);
}

/// A time penalty gives a penalty scene and the power play of the other side; the power
/// play spans two minutes of game time in video time (here with a 30 s stoppage).
#[test]
fn penalty_and_power_play() {
    let mut clock = running_clock(380, 440, 20.0);
    clock.extend(running_clock(442, 520, 50.0)); // stoppage at 440
    let r = build(Input {
        events: vec![ev(7, 393, "zeitstrafe", "gast", 43, -1, -1)],
        clock: clock.clone(),
        start_s: 0.0,
        end_s: 1000.0,
        ..Default::default()
    });
    let pen = find(&r, KIND_PENALTY, 7);
    assert!(
        pen.anchor_s == 413.0 && pen.start_s == 403.0 && pen.end_s == 416.0 && pen.side == "gast" && pen.title == "2 min Gast #43",
        "penalty: {pen:?}"
    );
    assert!(
        pen.players[0] == Player { number: 43, role: "bestraft".into(), track: 0 },
        "penalised player {:?}",
        pen.players
    );
    let pp = find(&r, KIND_POWER_PLAY, 7);
    // 393+120 = 513 → 513+50
    assert!(pp.side == "heim" && pp.start_s == 413.0 && pp.end_s == 563.0, "power play: {pp:?}");
    assert!(!pp.needs_review, "power play with near anchors needs no review: {pp:?}");
    // A warning has no power play.
    let r = build(Input {
        events: vec![ev(8, 400, "verwarnung", "heim", 7, -1, -1)],
        clock,
        start_s: 0.0,
        end_s: 1000.0,
        ..Default::default()
    });
    assert!(r.scenes.len() == 1 && r.scenes[0].title == "Verwarnung Heim #7", "warning: {:?}", r.scenes);
}

/// A timeout lasts from the clock stop until it runs again.
#[test]
fn timeout() {
    // Clock runs until 719 (video 731), stands, then runs again from 719 at video 801.
    let mut clock = running_clock(701, 719, 12.0);
    clock.extend(running_clock(721, 760, 82.0));
    let r = build(Input {
        events: vec![ev(13, 719, "auszeit", "gast", 0, -1, -1)],
        clock,
        start_s: 0.0,
        end_s: 2000.0,
        ..Default::default()
    });
    let s = find(&r, KIND_TIMEOUT, 13);
    assert!(
        s.start_s == 731.0 && s.end_s == 801.0 && s.title == "Auszeit Gast" && s.note.is_empty(),
        "timeout: {s:?}"
    );
    // Clock never seen again: default duration with a note.
    let r = build(Input {
        events: vec![ev(13, 719, "auszeit", "gast", 0, -1, -1)],
        clock: running_clock(701, 719, 12.0),
        start_s: 0.0,
        end_s: 2000.0,
        ..Default::default()
    });
    let s = find(&r, KIND_TIMEOUT, 13);
    assert!(s.end_s == 731.0 + TIMEOUT_DEFAULT_S && !s.note.is_empty(), "timeout without restart: {s:?}");
}

/// 7m without a goal, and a far clock anchor that needs review.
#[test]
fn seven_m_and_far_anchor() {
    let clock = running_clock(700, 760, 10.0);
    let r = build(Input {
        events: vec![
            ev(14, 755, "7m_kein_tor", "gast", 77, -1, -1),
            ev(20, 1010, "zeitstrafe", "heim", 7, -1, -1), // 250 game seconds after the last anchor
        ],
        clock,
        start_s: 0.0,
        end_s: 2000.0,
        ..Default::default()
    });
    let s = find(&r, KIND_SEVEN_M, 14);
    assert!(
        s.anchor_s == 765.0 && s.start_s == 757.0 && s.end_s == 768.0 && s.title == "7m Gast #77 vergeben" && !s.needs_review,
        "7m: {s:?}"
    );
    assert!(s.players[0].role == "werfer", "7m role {:?}", s.players);
    let far = find(&r, KIND_PENALTY, 20);
    assert!(far.needs_review && far.confidence == CONF_CLOCK_FAR, "far anchor must be reviewed: {far:?}");
}

/// Events outside the video range are counted, not built; times are clipped to the range
/// and the list is sorted with ids from 1.
#[test]
fn range_and_order() {
    let clock = running_clock(0, 600, 10.0);
    let r = build(Input {
        events: vec![
            ev(5, 309, "7m_tor", "heim", 11, 3, 2), // video 319, outside
            ev(2, 59, "tor", "gast", 73, 1, 1),
            ev(1, 0, "tor", "heim", 21, 1, 0), // video 10, window starts before the range
            ev(7, 280, "zeitstrafe", "gast", 43, -1, -1),
        ],
        clock,
        start_s: 5.0,
        end_s: 300.0,
        ..Default::default()
    });
    // penalty + power play inside
    assert!(
        r.outside == 1 && r.scenes.len() == 4,
        "got {} scenes, {} outside: {:?}",
        r.scenes.len(),
        r.outside,
        r.scenes
    );
    for (i, s) in r.scenes.iter().enumerate() {
        assert_eq!(s.id, i as i64 + 1, "scene {i} has id {}", s.id);
        if i > 0 {
            assert!(s.start_s >= r.scenes[i - 1].start_s, "not sorted at {i}");
        }
        assert!(
            s.start_s <= s.anchor_s && s.anchor_s <= s.end_s && s.start_s >= 5.0 && s.end_s <= 300.0,
            "times out of order or range: {s:?}"
        );
    }
    let pp = find(&r, KIND_POWER_PLAY, 7);
    assert!(pp.end_s == 300.0 && !pp.note.is_empty(), "power play past the range must be clipped with a note: {pp:?}");
    assert_eq!(
        build(Input { events: vec![ev(1, 26, "tor", "heim", 21, 1, 0)], start_s: 0.0, end_s: 300.0, ..Default::default() }).outside,
        1,
        "without clock anchors an event cannot be placed"
    );
}

/// scenes.json carries numbers and sides, never the names of the report.
#[test]
fn no_names() {
    let r = build(Input {
        events: vec![
            ev(1, 26, "tor", "heim", 21, 1, 0),
            ev(7, 100, "zeitstrafe", "gast", 43, -1, -1),
            ev(9, 150, "auszeit", "heim", 0, -1, -1),
        ],
        clock: running_clock(0, 400, 10.0),
        start_s: 0.0,
        end_s: 1000.0,
        ..Default::default()
    });
    let b = serde_json::to_string(&r.scenes).unwrap();
    for name in ["Max", "Mustermann", "Musterverein"] {
        assert!(!b.contains(name), "{name:?} in scenes.json: {b}");
    }
}

/// Misread clock values that confirm each other (game 482/485 at video 14/17 s while the
/// clock shows 2–5 s) must not place a late event into the range.
#[test]
fn misread_clock() {
    let mut clock = running_clock(0, 240, 12.0);
    clock.extend([ClockAnchor { video_s: 13.9, game_s: 482 }, ClockAnchor { video_s: 16.6, game_s: 485 }]);
    let r = build(Input {
        events: vec![ev(10, 496, "tor", "heim", 26, 7, 2), ev(1, 26, "tor", "heim", 21, 1, 0)],
        clock: clock.clone(),
        start_s: 0.0,
        end_s: 300.0,
        ..Default::default()
    });
    assert!(
        r.outside == 1 && r.scenes.len() == 1 && r.scenes[0].refs.event_seq == 1,
        "event 10 (08:16) must be outside: {:?}, outside {}",
        r.scenes,
        r.outside
    );
    let got = consistent_clock(&clock).len();
    assert_eq!(got, clock.len() - 2, "kept {got} of {} anchors, want all but the two misreads", clock.len());
}

/// Without a readable clock, goals found on the board anchor the game clock: a penalty
/// between two such goals lands between them (Frid/Mühl 19.12.).
#[test]
fn goal_anchors_without_clock() {
    let r = build(Input {
        events: vec![
            ev(1, 100, "tor", "heim", 5, 1, 0),
            ev(2, 160, "zeitstrafe", "gast", 13, -1, -1),
            ev(3, 200, "tor", "gast", 10, 1, 1),
        ],
        goals: vec![
            Goal { seq: 1, goal_s: 400.0, board_after_s: 398.0, board_before_s: 410.0, ..Default::default() },
            Goal { seq: 3, goal_s: 560.0, board_after_s: 555.0, board_before_s: 570.0, ..Default::default() },
        ],
        start_s: 0.0,
        end_s: 1000.0,
        ..Default::default()
    });
    let pen = find(&r, KIND_PENALTY, 2);
    assert!(pen.anchor_s > 400.0 && pen.anchor_s < 560.0, "penalty between the goals: {pen:?}");
    // With a read clock nearby the goals add nothing.
    let r = build(Input {
        events: vec![ev(2, 160, "zeitstrafe", "gast", 13, -1, -1)],
        clock: running_clock(140, 180, 700.0),
        goals: vec![Goal { seq: 1, goal_s: 400.0, board_after_s: 398.0, ..Default::default() }],
        start_s: 0.0,
        end_s: 1000.0,
        ..Default::default()
    });
    assert_eq!(find(&r, KIND_PENALTY, 2).anchor_s, 860.0);
}
