use hb_patterns::{LatePlayer, Loss, Retreat, TRIGGER_CHANGE};

use super::*;

#[test]
fn retreat_scene() {
    let mut r = Retreat {
        loss: Loss { side: "heim".into(), at_s: 90.0, trigger: TRIGGER_CHANGE.into() },
        team_s: 4.1,
        unseen: false,
        players: vec![LatePlayer { number: 26, seen_s: 7.0 }, LatePlayer { number: 8, seen_s: 3.5 }],
    };
    let res = build(Input { retreats: vec![r.clone()], start_s: 0.0, end_s: 300.0, ..Default::default() });
    assert_eq!(res.scenes.len(), 1, "scenes = {:?}", res.scenes);
    let s = &res.scenes[0];
    assert!(
        s.title == "Rückzug Heim 4,1 s · #26 spät"
            && s.needs_review
            && s.key == "rueckzug:heim:90"
            && s.start_s == 88.0
            && s.end_s == 98.0
            && s.players.len() == 2
            && s.players[0].role == ROLE_RETREAT_LATE,
        "scene = {s:?}"
    );
    (r.players, r.team_s, r.unseen) = (r.players[1..].to_vec(), -1.0, true);
    let s = build(Input { retreats: vec![r], start_s: 0.0, end_s: 300.0, ..Default::default() }).scenes[0].clone();
    assert!(
        s.title == "Rückzug Heim außer Bild" && !s.needs_review,
        "unseen scene = {:?} review {}",
        s.title,
        s.needs_review
    );
}
