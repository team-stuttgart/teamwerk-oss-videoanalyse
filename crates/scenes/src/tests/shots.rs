use std::collections::BTreeMap;
use std::fs;

use hb_goals::Goal;
use hb_patterns::Pattern;

use super::*;

fn fin(team: &str, from_s: f64, to_s: f64, formation: &str) -> FormationIn {
    FormationIn { team: team.into(), from_s, to_s, formation: formation.into() }
}

#[test]
fn shot_zone() {
    for (x, y, goal, want) in [
        (12.7, 1.7, 20.0, ZONE_SIX_CENTRE),
        (9.0, 1.0, 20.0, ZONE_BACK_CENTRE),
        (18.8, -0.7, 20.0, ZONE_SIX_RIGHT),
        (14.0, 3.5, 20.0, ZONE_SIX_LEFT),
        (18.0, 7.0, 20.0, ZONE_WING_LEFT),
        (18.0, -7.0, 20.0, ZONE_WING_RIGHT),
        (-18.0, -7.0, -20.0, ZONE_WING_LEFT), // attacking -x: the shooter's left is -y
        (11.0, 5.0, 20.0, ZONE_BACK_LEFT),
        (-11.0, 5.0, -20.0, ZONE_BACK_RIGHT),
        (8.0, 0.0, 20.0, ZONE_BACK_CENTRE),
        (7.0, 0.0, 20.0, ZONE_LONG),
        (2.0, 0.0, 20.0, ZONE_LONG),
    ] {
        let got = crate::shot_zone(x, y, goal);
        assert_eq!(got, want, "ShotZone({x}, {y}, {goal}) = {got}, want {want}");
    }
}

#[test]
fn corner_from_goal() {
    for (b, h, want) in [(0.4, 1.8, 7), (2.9, 0.1, 3), (1.5, 1.0, 5), (-0.2, 2.3, 7), (3.5, -1.0, 3)] {
        let got = crate::corner_from_goal(b, h);
        assert_eq!(got, want, "CornerFromGoal({b}, {h}) = {got}, want {want}");
    }
}

#[test]
fn formations() {
    let fs_ = vec![fin("gast", 10.0, 40.0, "5:1"), fin("gast", 40.0, 60.0, "andere"), fin("heim", 0.0, 100.0, "6:0")];
    let f = formation_at(&fs_, "gast", 30.0);
    assert_eq!(f, "5:1", "at 30: {f:?}");
    let f = formation_at(&fs_, "gast", 50.0);
    assert_eq!(f, "", "andere counts as unknown: {f:?}");
    let f = formation_over(&fs_, "gast", 31.0, 61.0);
    assert_eq!(f, "", "9 of 30 s is below a third: {f:?}");
    let f = formation_over(&fs_, "gast", 30.0, 60.0);
    assert_eq!(f, "5:1", "10 of 30 s is a third: {f:?}");
    let f = formation_over(&fs_, "gast", 25.0, 55.0);
    assert_eq!(f, "5:1", "15 of 30 s: {f:?}");
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("formations.csv");
    fs::write(&p, "defending_team,from_s,to_s,formation,defenders,depths_m\nheim,43.8,70.4,5:1,16,0.1 0.2\n").unwrap();
    match read_formations(&p) {
        Ok(got) if got.len() == 1 && got[0] == fin("heim", 43.8, 70.4, "5:1") => {}
        r => panic!("ReadFormations = {r:?}"),
    }
    match read_formations(dir.path().join("fehlt.csv")) {
        Ok(got) if got.is_empty() => {}
        r => panic!("missing file: {r:?}"),
    }
}

#[test]
fn goal_shot() {
    let clock = running_clock(0, 400, 10.0);
    let evs = vec![
        ev(1, 175, "tor", "heim", 8, 2, 1),
        ev(2, 237, "7m_tor", "gast", 77, 2, 2),
        ev(3, 300, "tor", "heim", 21, 3, 2),
    ];
    let gs = vec![
        Goal {
            seq: 1,
            goal_s: 187.2,
            attack_goal_x: 20.0,
            board_before_s: 190.0,
            report_shot_s: 185.5,
            report_shot: [12.7, 1.7],
            report_plausible: true,
            ..Default::default()
        },
        Goal { seq: 2, goal_s: 252.0, attack_goal_x: -20.0, board_before_s: 255.0, ..Default::default() },
        Goal {
            seq: 3,
            goal_s: 312.0,
            attack_goal_x: 20.0,
            board_before_s: 314.0,
            report_shot: [1.0, 1.0],
            report_plausible: false,
            ..Default::default()
        },
    ];
    let rec = BTreeMap::from([(
        3,
        hb_shots::Shot {
            release: Some(hb_shots::Release { x: 18.0, y: 7.0, ..Default::default() }),
            ball: Some(hb_shots::Ball { goal: "rechts".into(), b: 0.4, h: 1.8, plausible: true, ..Default::default() }),
            ..Default::default()
        },
    )]);
    let fs_ = vec![fin("gast", 180.0, 190.0, "5:1")];
    let mut r = build(Input {
        events: evs,
        clock,
        goals: gs,
        shots: rec,
        formations: fs_,
        start_s: 0.0,
        end_s: 1000.0,
        attacks: vec![AttackIn { seq: 1, side: "heim".into(), start_s: 170.0, end_s: 186.0, confidence: 1.0, ..Default::default() }],
        // suggestions: goal 2 takes it, goal 3 keeps its recorded corner
        corners: BTreeMap::from([(2, 3), (3, 1)]),
        ..Default::default()
    });

    let s1 = find(&r, KIND_GOAL, 1);
    let ok = s1.shot.as_ref().is_some_and(|sh| {
        sh.source == SHOT_REPORT_TRACK
            && sh.xy == Some([12.7, 1.7])
            && sh.zone == ZONE_SIX_CENTRE
            && sh.defense == "5:1"
            && sh.corner == 0
            && sh.dist_m == 7.5
    });
    assert!(ok, "goal 1 shot {:?}", s1.shot);
    assert_eq!(s1.categories, vec![ZONE_SIX_CENTRE.to_string(), "gegen_5_1".to_string()], "goal 1 categories");
    let s2 = find(&r, KIND_GOAL, 2);
    let ok = s2
        .shot
        .as_ref()
        .is_some_and(|sh| sh.source == SHOT_SEVEN_M_MARK && sh.xy == Some([-13.0, 0.0]) && sh.zone == ZONE_SEVEN_M);
    assert!(ok, "7m shot {:?}", s2.shot);
    let sh2 = s2.shot.as_ref().unwrap();
    assert_eq!((sh2.corner, sh2.corner_source.as_str()), (3, CORNER_SUGGESTED), "suggested corner");
    let s3 = find(&r, KIND_GOAL, 3);
    let ok = s3.shot.as_ref().is_some_and(|sh| {
        sh.source == SHOT_RECORDED && sh.zone == ZONE_WING_LEFT && sh.corner == 7 && sh.corner_source == SHOT_RECORDED
    });
    assert!(ok, "recorded shot {:?}", s3.shot);
    for s in &r.scenes {
        if s.kind == KIND_ATTACK {
            assert!(
                s.categories.iter().any(|c| c == "gegen_5_1"),
                "attack 170–186 overlaps the 5:1 phase 180–190: {:?}",
                s.categories
            );
        }
    }
    // A hand corner wins over shots.json.
    let missing = apply_edits(
        &mut r.scenes,
        &[
            Edit { key: s3.key.clone(), corner: 9, ..Default::default() },
            Edit { key: s1.key.clone(), corner: 1, status: REVIEW_CONFIRMED.into(), ..Default::default() },
        ],
    );
    let (s3, s1) = (find(&r, KIND_GOAL, 3), find(&r, KIND_GOAL, 1));
    let (sh3, sh1) = (s3.shot.clone().unwrap(), s1.shot.clone().unwrap());
    assert!(
        missing.is_empty()
            && sh3.corner == 9
            && sh3.corner_source == CORNER_HAND
            && s3.review.is_empty()
            && sh1.corner == 1
            && s1.review == REVIEW_CONFIRMED,
        "edits: missing {missing:?}, s3 {sh3:?} {:?}, s1 {sh1:?} {:?}",
        s3.review,
        s1.review
    );
}

#[test]
fn load_edits_corner() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("scene_edits.json");
    fs::write(&p, r#"{"format_version":1,"edits":[{"key":"tor:3","corner":9},{"key":"tor:1","status":"bestaetigt","corner":1}]}"#)
        .unwrap();
    match load_edits(&p) {
        Ok(e) if e.len() == 2 && e[0].corner == 9 && e[0].status.is_empty() => {}
        r => panic!("{r:?}"),
    }
    for bad in [r#"{"key":"tor:3"}"#, r#"{"key":"tor:3","corner":10}"#, r#"{"key":"tor:3","status":"x","corner":2}"#] {
        fs::write(&p, format!(r#"{{"format_version":1,"edits":[{bad}]}}"#)).unwrap();
        assert!(load_edits(&p).is_err(), "{bad}: kein Fehler");
    }
}

#[test]
fn pattern_scene() {
    let pl = |number, role: &str| hb_patterns::Player { number, role: role.into() };
    let r = build(Input {
        start_s: 0.0,
        end_s: 300.0,
        patterns: vec![
            Pattern {
                kind: KIND_CROSS.into(),
                side: "heim".into(),
                at_s: 267.1,
                dist_m: 1.2,
                players: vec![pl(26, "kreuzer"), pl(29, "kreuzer")],
            },
            Pattern {
                kind: KIND_DUEL.into(),
                side: "heim".into(),
                at_s: 184.7,
                dist_m: 0.4,
                players: vec![pl(8, "angreifer"), pl(32, "verteidiger")],
            },
            Pattern { kind: KIND_DUEL.into(), side: "gast".into(), at_s: 400.0, dist_m: 0.0, players: vec![pl(77, "angreifer")] },
        ],
        ..Default::default()
    });
    assert_eq!(r.scenes.len(), 2, "scenes {}", r.scenes.len());
    let (d, c) = (&r.scenes[0], &r.scenes[1]);
    assert!(
        d.title == "1:1 Heim #8 gegen #32" && d.key == "eins_gegen_eins:heim:185" && d.needs_review && d.start_s == 180.7,
        "duel {d:?}"
    );
    assert!(
        c.title == "Kreuzen Heim #26 / #29" && c.key == "kreuzen:heim:267" && c.players.len() == 2,
        "cross {c:?}"
    );
}

#[test]
fn shot_types_and_hand_fields() {
    let sc = |kind: &str, detail: &str, side: &str, a: f64, b: f64, cats: &[&str]| Scene {
        kind: kind.into(),
        detail: detail.into(),
        side: side.into(),
        start_s: a,
        end_s: b,
        anchor_s: b,
        categories: cats.iter().map(|c| c.to_string()).collect(),
        shot: (kind != KIND_ATTACK).then(Shot::default),
        ..Default::default()
    };
    let mut v = vec![
        sc(KIND_ATTACK, "", "heim", 100.0, 106.0, &[CAT_COUNTER]),
        sc(KIND_GOAL, "tor", "heim", 103.0, 106.0, &[]),
        sc(KIND_GOAL, "7m_tor", "heim", 103.0, 106.0, &[]),
        sc(KIND_LOSS, OUTCOME_MISS, "gast", 103.0, 106.0, &[]),
    ];
    crate::set_shot_types(&mut v);
    assert_eq!(v[1].shot.as_ref().unwrap().shot_type, SHOT_FAST_BREAK);
    assert!(v[1].categories.iter().any(|c| c == SHOT_FAST_BREAK));
    assert_eq!(v[2].shot.as_ref().unwrap().shot_type, "", "no kind of shot for a 7m");
    assert_eq!(v[3].shot.as_ref().unwrap().shot_type, "", "other team");
    // by hand: zone, kind and result win; a result only on a miss
    let e = Edit {
        key: "k".into(),
        zone: Some(ZONE_BACK_LEFT.into()),
        shot_type: Some(SHOT_BREAKTHROUGH.into()),
        shot_result: Some(SHOT_RESULT_SAVED.into()),
        ..Default::default()
    };
    let g = apply_edit(&v[1], &e);
    let sh = g.shot.as_ref().unwrap();
    assert_eq!((sh.zone.as_str(), sh.shot_type.as_str(), sh.result.as_str()), (ZONE_BACK_LEFT, SHOT_BREAKTHROUGH, ""));
    assert_eq!(g.categories, vec![ZONE_BACK_LEFT.to_string(), SHOT_BREAKTHROUGH.to_string()]);
    let m = apply_edit(&v[3], &e);
    assert_eq!(m.shot.as_ref().unwrap().result, SHOT_RESULT_SAVED);
    let bad = Edit { key: "k".into(), zone: Some("kreis".into()), ..Default::default() };
    assert_eq!(apply_edit(&v[1], &bad).shot.as_ref().unwrap().zone, "", "unknown zones are ignored");
}
