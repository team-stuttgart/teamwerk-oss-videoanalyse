use std::collections::BTreeMap;
use std::path::Path;

use super::*;

fn gx(pairs: &[(&str, f64)]) -> Vec<hb_goals::Half> {
    let goal_x: BTreeMap<String, f64> = pairs.iter().map(|(k, v)| (k.to_string(), *v)).collect();
    vec![hb_goals::Half { from_s: 0.0, to_s: 300.0, goal_x }]
}

#[test]
fn loss_scenes() {
    let inp = Input {
        start_s: 0.0,
        end_s: 300.0,
        goal_x: gx(&[("heim", 20.0), ("gast", -20.0)]),
        attacks: vec![
            AttackIn { side: "heim".into(), start_s: 10.0, end_s: 40.0, end_source: "wechsel".into(), ..Default::default() },
            // line-up end: to review
            AttackIn { side: "gast".into(), start_s: 40.0, end_s: 80.0, ..Default::default() },
            // cut by the run end
            AttackIn { side: "heim".into(), start_s: 80.0, end_s: 299.5, end_source: "wechsel".into(), ..Default::default() },
        ],
        formations: vec![FormationIn { team: "gast".into(), from_s: 20.0, to_s: 45.0, formation: "5:1".into() }],
        ..Default::default()
    };
    let losses: Vec<Scene> = build(inp).scenes.into_iter().filter(|s| s.kind == KIND_LOSS).collect();
    assert_eq!(losses.len(), 2, "losses {losses:?}");
    let (h, g) = (&losses[0], &losses[1]);
    let hs = h.shot.as_ref();
    assert!(
        h.key == "ballverlust:heim:40"
            && h.anchor_s == 40.0
            && h.start_s == 32.0
            && h.title == "Ballverlust Heim"
            && !h.needs_review
            && hs.is_some_and(|s| s.goal_x == 20.0 && s.defense == "5:1"),
        "heim {h:?} {hs:?}"
    );
    assert!(g.needs_review && g.shot.as_ref().unwrap().goal_x == -20.0, "gast {g:?}");
}

#[test]
fn loss_edits() {
    let inp = Input {
        start_s: 0.0,
        end_s: 300.0,
        goal_x: gx(&[("heim", 20.0)]),
        attacks: vec![
            AttackIn { side: "heim".into(), start_s: 10.0, end_s: 40.0, end_source: "wechsel".into(), ..Default::default() },
            AttackIn { side: "gast".into(), start_s: 40.0, end_s: 300.0, ..Default::default() },
        ],
        ..Default::default()
    };
    let mut sc = build(inp).scenes;
    let missing = apply_edits(
        &mut sc,
        &[Edit {
            key: "ballverlust:heim:40".into(),
            outcome: OUTCOME_MISS.into(),
            shooter: 21,
            xy: Some([11.0, 5.0]),
            corner: 9,
            ..Default::default()
        }],
    );
    assert!(missing.is_empty(), "{missing:?}");
    let mut s = Scene::default();
    for x in &sc {
        if x.kind == KIND_LOSS {
            s = x.clone();
        }
    }
    let sh = s.shot.clone().unwrap();
    assert!(
        s.detail == OUTCOME_MISS
            && s.title == "Fehlwurf Heim #21"
            && sh.zone == ZONE_BACK_LEFT
            && sh.corner == 9
            && sh.source == SHOT_HAND
            && sh.dist_m == 10.3
            && s.categories.len() == 1,
        "{s:?} {sh:?}"
    );
    // a technical fault has no release point
    apply_edits(
        &mut sc,
        &[Edit { key: "ballverlust:heim:40".into(), outcome: OUTCOME_TECHNICAL.into(), xy: Some([11.0, 5.0]), ..Default::default() }],
    );
    for x in &sc {
        if x.kind == KIND_LOSS {
            assert!(
                x.title == "Technischer Fehler Heim" && x.shot.as_ref().unwrap().xy.is_none() && x.categories.is_empty(),
                "{x:?}"
            );
        }
    }
}

#[test]
fn load_edits_outcome() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("scene_edits.json");
    let write = |s: &str| write_file(&p, s).unwrap();
    write(r#"{"format_version":1,"edits":[{"key":"ballverlust:heim:40","outcome":"fehlwurf","shooter":21,"xy":[11,5]}]}"#);
    match load_edits(&p) {
        Ok(e) if e.len() == 1 && e[0].xy.is_some() => {}
        r => panic!("{r:?}"),
    }
    write(r#"{"format_version":1,"edits":[{"key":"ballverlust:heim:40","outcome":"abseits"}]}"#);
    assert!(load_edits(&p).is_err(), "unknown outcome accepted");
}

fn write_file(p: &Path, s: &str) -> std::io::Result<()> {
    std::fs::write(p, s)
}
