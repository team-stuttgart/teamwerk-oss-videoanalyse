use std::fs;

use super::*;

#[test]
fn key_and_apply_edits() {
    let mut sc = vec![
        Scene { kind: "tor".into(), refs: Refs { event_seq: 3, goal_seq: 0 }, needs_review: true, ..Default::default() },
        Scene { kind: "strafe".into(), refs: Refs { event_seq: 7, goal_seq: 0 }, ..Default::default() },
        Scene { kind: "ueberzahl".into(), refs: Refs { event_seq: 7, goal_seq: 0 }, ..Default::default() },
    ];
    for s in sc.iter_mut() {
        s.key = key(s);
    }
    assert!(sc[0].key == "tor:3" && sc[2].key == "ueberzahl:7", "keys: {:?} {:?}", sc[0].key, sc[2].key);
    let missing = apply_edits(
        &mut sc,
        &[
            Edit { key: "tor:3".into(), status: REVIEW_CONFIRMED.into(), ..Default::default() },
            Edit { key: "ueberzahl:7".into(), status: REVIEW_REJECTED.into(), ..Default::default() },
            Edit { key: "tor:99".into(), status: REVIEW_REJECTED.into(), ..Default::default() },
        ],
    );
    assert!(sc[0].review == REVIEW_CONFIRMED && !sc[0].needs_review, "confirmed: {:?}", sc[0]);
    assert!(sc[1].review.is_empty() && sc[2].review == REVIEW_REJECTED, "strafe {:?}, ueberzahl {:?}", sc[1].review, sc[2].review);
    assert_eq!(missing, vec!["tor:99".to_string()], "missing: {missing:?}");
}

#[test]
fn load_edits() {
    let dir = tempfile::tempdir().unwrap();
    match crate::load_edits(dir.path().join("scene_edits.json")) {
        Ok(e) if e.is_empty() => {}
        r => panic!("missing file: {r:?}"),
    }
    let p = dir.path().join("scene_edits.json");
    fs::write(&p, r#"{"format_version":1,"edits":[{"key":"tor:3","status":"verworfen"}]}"#).unwrap();
    match crate::load_edits(&p) {
        Ok(e) if e.len() == 1 && e[0].status == REVIEW_REJECTED => {}
        r => panic!("load: {r:?}"),
    }
    fs::write(&p, r#"{"format_version":1,"edits":[{"key":"tor:3","status":"vielleicht"}]}"#).unwrap();
    assert!(crate::load_edits(&p).is_err(), "unknown status must fail");
}

fn goal(seq: i64, anchor: f64) -> Scene {
    let mut s = Scene {
        kind: KIND_GOAL.into(),
        detail: "tor".into(),
        side: "heim".into(),
        start_s: anchor - 8.0,
        anchor_s: anchor,
        end_s: anchor + 3.0,
        score: "1:0".into(),
        players: vec![Player { number: 34, role: "schuetze".into(), track: 7 }],
        sources: vec![SRC_REPORT.into(), SRC_BOARD.into()],
        refs: Refs { event_seq: seq, goal_seq: seq },
        shot: Some(Shot {
            xy: Some([12.0, 1.0]),
            source: SHOT_REPORT_TRACK.into(),
            goal_x: 20.0,
            zone: ZONE_BACK_CENTRE.into(),
            ..Default::default()
        }),
        categories: vec![ZONE_BACK_CENTRE.into()],
        ..Default::default()
    };
    s.title = title_of(&s);
    s.key = key(&s);
    s
}

/// An old file (only status and corner) reads as before; the new fields, wrong times and an
/// unknown kind are checked.
#[test]
fn load_edits_new_fields() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("scene_edits.json");
    fs::write(&p, r#"{"format_version":1,"edits":[{"key":"tor:3","status":"verworfen"},{"key":"tor:4","corner":7}]}"#).unwrap();
    let f = load_edits_file(&p).unwrap();
    assert!(f.edits.len() == 2 && f.added.is_empty() && f.next_hand == 0 && f.edits[1].corner == 7, "{f:?}");
    fs::write(
        &p,
        r#"{"format_version":1,"edits":[{"key":"angriff:heim:600","end_s":645,"comment":"zu langsam"},{"key":"tor:1","anchor_s":1052,"start_s":1044,"end_s":1060}],
            "added":[{"key":"hand:1","kind":"szene","start_s":10,"anchor_s":12,"end_s":20,"comment":"Abwehr zu passiv"}],"next_hand":2}"#,
    )
    .unwrap();
    let f = load_edits_file(&p).unwrap();
    assert_eq!(f.edits[0].end_s, Some(645.0));
    assert_eq!(f.edits[0].comment.as_deref(), Some("zu langsam"));
    assert!(f.added.len() == 1 && f.added[0].comment == "Abwehr zu passiv" && f.next_hand == 2, "{f:?}");
    for bad in [
        r#"{"edits":[{"key":"tor:1","start_s":20,"end_s":10}]}"#,
        r#"{"edits":[{"key":"tor:1","start_s":10,"end_s":10.5}]}"#,
        r#"{"edits":[{"key":"tor:1","anchor_s":30,"end_s":20}]}"#,
        r#"{"edits":[{"key":"tor:1","kind":"freistoss"}]}"#,
        r#"{"edits":[{"key":"tor:1","side":"links"}]}"#,
        r#"{"edits":[{"key":"tor:1"}]}"#,
        r#"{"added":[{"key":"tor:9","kind":"tor","start_s":1,"anchor_s":2,"end_s":5}]}"#,
        r#"{"added":[{"key":"hand:1","kind":"tor","start_s":1,"anchor_s":9,"end_s":5}]}"#,
    ] {
        fs::write(&p, bad).unwrap();
        assert!(load_edits_file(&p).is_err(), "must fail: {bad}");
    }
}

/// Times, kind, number and note; the automatic state stays in `auto`.
#[test]
fn apply_edit_changes() {
    let mut loss = Scene {
        kind: KIND_LOSS.into(),
        side: "heim".into(),
        start_s: 630.0,
        anchor_s: 640.0,
        end_s: 642.0,
        detail: OUTCOME_MISS.into(),
        shot: Some(Shot { goal_x: 20.0, zone: ZONE_WING_LEFT.into(), ..Default::default() }),
        categories: vec![ZONE_WING_LEFT.into()],
        ..Default::default()
    };
    loss.title = title_of(&loss);
    loss.key = "ballverlust:heim:640".into();
    // longer end
    let s = apply_edit(&loss, &Edit { key: loss.key.clone(), end_s: Some(645.0), ..Default::default() });
    assert!(s.end_s == 645.0 && s.start_s == 630.0 && s.anchor_s == 640.0, "{s:?}");
    assert_eq!(s.auto.as_deref(), Some(&loss));
    // Ballverlust -> Angriff: title and categories new, the shot goes, the key stays
    let s = apply_edit(&loss, &Edit { key: loss.key.clone(), kind: Some(KIND_ATTACK.into()), ..Default::default() });
    assert!(s.kind == KIND_ATTACK && s.title == "Angriff Heim" && s.categories.is_empty() && s.shot.is_none(), "{s:?}");
    assert_eq!(s.key, "ballverlust:heim:640");
    // number at a goal: title follows
    let g = goal(1, 113.4);
    let s = apply_edit(&g, &Edit { key: g.key.clone(), number: Some(8), comment: Some("Kempa".into()), ..Default::default() });
    assert!(s.title == "Tor Heim #8 · 1:0" && s.players[0].number == 8 && s.comment == "Kempa", "{s:?}");
    // a goal that turns into something else loses score and shot
    let s = apply_edit(&g, &Edit { key: g.key.clone(), kind: Some(KIND_SEVEN_M.into()), ..Default::default() });
    assert!(s.score.is_empty() && s.shot.is_none() && s.title == "7m Heim #34", "{s:?}");
    // nothing changed: no auto
    let s = apply_edit(&g, &Edit { key: g.key.clone(), kind: Some(KIND_GOAL.into()), ..Default::default() });
    assert!(s.auto.is_none() && s == g, "{s:?}");
}

/// "Gültige Zeiten": a moment behind the end moves the end, the end stays ≥ start + 1 s.
#[test]
fn valid_times() {
    let mut s = Scene { start_s: 100.0, anchor_s: 105.0, end_s: 110.0, ..Default::default() };
    set_times(&mut s, None, Some(112.0), None);
    assert!(s.start_s == 100.0 && s.anchor_s == 112.0 && s.end_s == 112.0, "{s:?}");
    set_times(&mut s, None, Some(90.0), None);
    assert!(s.start_s == 90.0 && s.anchor_s == 90.0, "{s:?}");
    set_times(&mut s, Some(120.0), None, None);
    assert!(s.start_s == 120.0 && s.end_s == 121.0 && s.anchor_s == 120.0, "{s:?}");
}

/// Scenes tagged in the viewer join the list in order of their start, keys stay.
#[test]
fn added_scenes_in_order() {
    let mut sc = vec![goal(1, 50.0), goal(2, 200.0)];
    renumber(&mut sc);
    let h = |n, kind: &str, t: f64| {
        hand_scene(n, &Hand { kind: kind.into(), side: "heim".into(), number: 34, comment: String::new() }, t - 8.0, t, t + 3.0)
    };
    let a = h(2, KIND_GOAL, 1052.0);
    assert!(a.key == "hand:2" && a.title == "Tor Heim #34" && a.sources == vec![SRC_HAND.to_string()] && a.confidence == 1.0, "{a:?}");
    assert!(a.start_s == 1044.0 && a.anchor_s == 1052.0 && a.end_s == 1055.0, "{a:?}");
    with_added(&mut sc, &[a, h(1, KIND_SCENE, 100.0)]);
    let keys: Vec<(&str, i64)> = sc.iter().map(|s| (s.key.as_str(), s.id)).collect();
    assert_eq!(keys, vec![("tor:1", 1), ("hand:1", 2), ("tor:2", 3), ("hand:2", 4)]);
    assert_eq!(sc[1].title, "Szene Heim #34");
    // B/X on an own scene
    let miss = apply_edits(&mut sc, &[Edit { key: "hand:1".into(), status: REVIEW_REJECTED.into(), ..Default::default() }]);
    assert!(miss.is_empty() && sc[1].review == REVIEW_REJECTED);
}

/// Scenario "Verschobenes Tor vor neuer Torsuche": the position from goals.json belongs to
/// the old moment and goes; "Werfer setzen": a position by hand wins with source hand.
#[test]
fn moved_goal_and_hand_shooter() {
    let g = goal(1, 113.4);
    let s = apply_edit(&g, &Edit { key: g.key.clone(), start_s: Some(1044.0), anchor_s: Some(1052.0), end_s: Some(1060.0), ..Default::default() });
    let sh = s.shot.as_ref().unwrap();
    assert!(sh.xy.is_none() && sh.zone.is_empty() && sh.goal_x == 20.0 && s.categories.is_empty(), "{s:?}");
    assert!(s.title == "Tor Heim #34 · 1:0" && s.key == "tor:1" && s.refs.event_seq == 1, "{s:?}");
    // moved less than a second: the position stays
    let s = apply_edit(&g, &Edit { key: g.key.clone(), anchor_s: Some(113.9), ..Default::default() });
    assert_eq!(s.shot.as_ref().unwrap().xy, Some([12.0, 1.0]));
    // shooter by hand
    let s = apply_edit(
        &g,
        &Edit { key: g.key.clone(), anchor_s: Some(1052.0), goal_shooter: Some(34), goal_xy: Some([18.0, -6.0]), ..Default::default() },
    );
    let sh = s.shot.as_ref().unwrap();
    assert!(sh.source == SHOT_HAND && sh.xy == Some([18.0, -6.0]) && sh.zone == ZONE_WING_RIGHT, "{sh:?}");
    assert_eq!(s.categories, vec![ZONE_WING_RIGHT.to_string()]);
    // the report scorer stays even if another shooter is picked
    let s = apply_edit(&g, &Edit { key: g.key.clone(), goal_shooter: Some(9), goal_xy: Some([12.0, 0.0]), ..Default::default() });
    assert_eq!(s.players[0].number, 34);
}

#[test]
fn default_ranges() {
    assert_eq!(default_range(KIND_GOAL), (8.0, 3.0));
    assert_eq!(default_range(KIND_PENALTY), (10.0, 3.0));
    assert_eq!(default_range(KIND_ATTACK), (20.0, 2.0));
    assert_eq!(default_range(KIND_DUEL), (3.0, 3.0));
    assert_eq!(default_range(KIND_TIMEOUT), (0.0, 60.0));
}

/// Own scenes take the game time of the nearest attack.
#[test]
fn game_time_near_attack() {
    let a = Scene { kind: KIND_ATTACK.into(), start_s: 600.0, game_time: "08:10".into(), ..Default::default() };
    let far = Scene { kind: KIND_ATTACK.into(), start_s: 900.0, game_time: "12:00".into(), ..Default::default() };
    let sc = vec![a, far];
    assert_eq!(game_time_near(&sc, 635.0), "08:45");
    assert_eq!(game_time_near(&sc, 2000.0), "");
}
