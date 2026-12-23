use hb_goals::Goal;

use super::*;

#[test]
fn attack_scenes() {
    let mut inp = Input {
        events: vec![
            ev(3, 175, "tor", "heim", 8, 2, 1),
            ev(7, 230, "zeitstrafe", "gast", 43, 0, 0),
            ev(8, 237, "7m_tor", "gast", 77, 2, 2),
        ],
        clock: running_clock(0, 280, 12.0),
        goals: vec![Goal {
            seq: 3,
            goal_s: 187.2,
            board_before_s: 190.0,
            window_from: 180.0,
            window_to: 195.0,
            report_track: 67,
            ..Default::default()
        }],
        start_s: 0.0,
        end_s: 300.0,
        attacks: vec![
            AttackIn { seq: 1, side: "heim".into(), start_s: 146.0, end_s: 190.5, confidence: 1.0, ..Default::default() },
            // penalty against gast
            AttackIn { seq: 2, side: "heim".into(), start_s: 236.0, end_s: 246.0, confidence: 0.5, needs_review: true, ..Default::default() },
            AttackIn { seq: 3, side: "gast".into(), start_s: 246.0, end_s: 255.5, confidence: 1.0, ..Default::default() },
            AttackIn { seq: 4, side: "heim".into(), start_s: 255.5, end_s: 280.0, confidence: 0.9, ..Default::default() },
        ],
        ..Default::default()
    };
    let r = build(inp.clone());
    let att: Vec<Scene> = r.scenes.iter().filter(|s| s.kind == KIND_ATTACK).cloned().collect();
    assert_eq!(att.len(), 4, "want 4 attack scenes, got {}", att.len());
    let a = &att[0];
    assert!(
        a.title == "Angriff Heim · Tor #8 · 2:1"
            && a.detail == RESULT_GOAL
            && a.anchor_s == 187.2
            && a.key == "angriff:heim:146"
            && a.game_time == "02:14"
            && a.players[0].number == 8,
        "goal attack: {a:?}"
    );
    let a = &att[1];
    assert!(
        a.detail == RESULT_PENALTY && a.title == "Angriff Heim · 2 min Gast #43" && a.needs_review,
        "penalty attack: {a:?}"
    );
    let a = &att[2];
    assert!(a.detail == RESULT_7M && a.title == "Angriff Gast · 7m-Tor #77 · 2:2", "7m attack: {a:?}");
    let a = &att[3];
    assert!(
        a.detail == RESULT_NONE && a.title == "Angriff Heim · ohne Tor" && !a.needs_review && a.refs.event_seq == 0,
        "attack without result: {a:?}"
    );
    // 41 s to the goal
    let c = &att[0].categories;
    assert!(c.len() == 1 && c[0] == CAT_POSITION, "categories goal attack: {c:?}");
    // penalty against gast at video 242: power play heim from there
    // starts at 236, before the penalty; 6 s to it
    let c = &att[1].categories;
    assert!(c.len() == 1 && c[0] == CAT_COUNTER, "categories penalty attack: {c:?}");
    // 7m, gast short-handed
    let c = &att[2].categories;
    assert!(c.len() == 2 && c[0] == CAT_POSITION && c[1] == CAT_SHORT_HAND, "categories 7m attack: {c:?}");
    let c = &att[3].categories;
    assert!(c.len() == 2 && c[1] == CAT_POWER_PLAY, "categories heim power play: {c:?}");
    // without phases.json nothing changes
    inp.attacks = Vec::new();
    for s in build(inp).scenes {
        assert!(s.kind != KIND_ATTACK, "attack without phases");
    }
}

#[test]
fn attack_type() {
    struct Case {
        start: f64,
        end: f64,
        anchor: f64,
        detail: &'static str,
        result: bool,
        want: &'static str,
    }
    let c = |start, end, anchor, detail, result, want| Case { start, end, anchor, detail, result, want };
    for tc in [
        c(100.0, 120.0, 106.0, RESULT_GOAL, true, CAT_COUNTER),
        c(100.0, 120.0, 112.0, RESULT_GOAL, true, CAT_WAVE),
        c(100.0, 140.0, 130.0, RESULT_GOAL, true, CAT_POSITION),
        c(100.0, 105.0, 103.0, RESULT_7M, true, CAT_POSITION),
        c(100.0, 107.0, 0.0, RESULT_NONE, false, CAT_COUNTER),
        c(100.0, 140.0, 0.0, RESULT_NONE, false, CAT_POSITION),
    ] {
        let got = crate::attacks::attack_type(
            &AttackIn { start_s: tc.start, end_s: tc.end, ..Default::default() },
            &Scene { detail: tc.detail.into(), anchor_s: tc.anchor, ..Default::default() },
            tc.result,
        );
        assert_eq!(
            got, tc.want,
            "{{start:{} end:{} anchor:{} detail:{} result:{}}}",
            tc.start, tc.end, tc.anchor, tc.detail, tc.result
        );
    }
}
