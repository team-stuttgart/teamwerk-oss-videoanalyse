use super::*;
use hb_tracks::{Row, from_rows};

fn row(frame: i64, t: f64, track: i64, role: &str, number: i64, x: f64, y: f64) -> Row {
    Row { frame, time_s: t, track, role: role.into(), number, x, y, xs: x, ys: y, ..Default::default() }
}

/// rows of a player at 10 Hz from 0 to 4 s along pos(t).
fn walk(track: i64, role: &str, number: i64, pos: impl Fn(f64) -> (f64, f64)) -> Vec<Row> {
    (0..=40)
        .map(|i| {
            let t = 0.1 * i as f64;
            let (x, y) = pos(t);
            row(i, t, track, role, number, x, y)
        })
        .collect()
}

fn attack() -> Vec<Attack> {
    vec![Attack { side: "heim".into(), start_s: 0.0, end_s: 4.0 }]
}

pub(crate) fn goals() -> BTreeMap<String, f64> {
    BTreeMap::from([("heim".to_string(), 20.0), ("gast".to_string(), -20.0)])
}

#[test]
fn crossing() {
    // #26 runs from y = +3 to -3, #29 from -3 to +3, both 10 m from the goal: they cross at 2 s.
    let mut rows = walk(1, "heim", 26, |t| (10.0, 3.0 - 1.5 * t));
    rows.extend(walk(2, "heim", 29, |t| (10.5, -3.0 + 1.5 * t)));
    let ps = find(&from_rows(rows.clone()), &attack(), &goals());
    assert!(
        ps.len() == 1
            && ps[0].kind == KIND_CROSS
            && ps[0].players[0].number == 26
            && ps[0].players[1].number == 29
            && ps[0].at_s >= 1.8
            && ps[0].at_s <= 2.2,
        "got {ps:?}"
    );
    // Far from the goal (> 12 m) or without attack: nothing.
    let mut far = walk(1, "heim", 26, |t| (0.0, 3.0 - 1.5 * t));
    far.extend(walk(2, "heim", 29, |t| (0.5, -3.0 + 1.5 * t)));
    assert!(find(&from_rows(far), &attack(), &goals()).is_empty());
    assert!(find(&from_rows(rows), &[], &goals()).is_empty());
    // Parallel runs 3 m apart do not cross.
    let mut par = walk(1, "heim", 26, |t| (10.0 + t, 3.0));
    par.extend(walk(2, "heim", 29, |t| (10.0 + t, 0.0)));
    assert!(find(&from_rows(par), &attack(), &goals()).is_empty());
}

#[test]
fn duel() {
    // #8 runs at 5 m/s from 10 m towards the goal, defender #32 stays next to him.
    let mut rows = walk(1, "heim", 8, |t| (10.0 + 5.0 * t, 0.0));
    rows.extend(walk(2, "gast", 32, |t| (10.5 + 5.0 * t, 0.6)));
    let ps = find(&from_rows(rows), &attack(), &goals());
    assert!(
        ps.len() == 1
            && ps[0].kind == KIND_DUEL
            && ps[0].players[0].number == 8
            && ps[0].players.len() == 2
            && ps[0].players[1].number == 32
            && ps[0].players[1].role == "verteidiger",
        "got {ps:?}"
    );
    // Defender 3 m away: no duel.
    let mut free = walk(1, "heim", 8, |t| (10.0 + 5.0 * t, 0.0));
    free.extend(walk(2, "gast", 32, |t| (10.0 + 5.0 * t, 3.0)));
    assert!(find(&from_rows(free), &attack(), &goals()).is_empty());
}

/// path of a player at 10 Hz over [0, 20] s along pos(t); pos returns None where the player
/// is out of the picture.
fn path(track: i64, role: &str, number: i64, pos: impl Fn(f64) -> Option<f64>) -> Vec<Row> {
    let mut rs = Vec::new();
    for i in 0..=200 {
        let t = 0.1 * i as f64;
        if let Some(x) = pos(t) {
            rs.push(row(i, t, track, role, number, x, track as f64 - 6.0));
        }
    }
    rs
}

/// back: at x0 until t0, then running towards the own half (x < 0 for heim) at 5 m/s, down to -10.
fn back(x0: f64, t0: f64) -> impl Fn(f64) -> Option<f64> + Clone {
    move |t| if t < t0 { Some(x0) } else { Some((-10f64).max(x0 - 5.0 * (t - t0))) }
}

#[test]
fn retreat_after_turnover() {
    let mut rows = Vec::new();
    for (i, n) in [8, 11, 21, 41].into_iter().enumerate() {
        rows.extend(path(1 + i as i64, "heim", n, back(10.0, 2.0)));
    }
    rows.extend(path(5, "heim", 26, back(10.0, 9.0)));
    rows.extend(path(6, "heim", 29, |t| if t < 3.0 { back(10.0, 2.0)(t) } else { None }));
    for i in 0..6 {
        rows.extend(path(10 + i, "gast", 30 + i, back(12.0, 2.0)));
    }
    let as_ = vec![
        Attack { side: "heim".into(), start_s: 0.0, end_s: 5.0 },
        Attack { side: "gast".into(), start_s: 5.0, end_s: 20.0 },
    ];
    let rs = retreats(&from_rows(rows), &as_, &[], &goals());
    assert_eq!(rs.len(), 1, "retreats = {rs:?}");
    let r = &rs[0];
    assert!(r.side == "heim" && r.trigger == TRIGGER_CHANGE && (r.at_s - 2.0).abs() <= 0.3, "loss = {:?}", r.loss);
    assert!(r.team_s >= 1.5 && r.team_s <= 2.6, "team time = {}", r.team_s);
    let late = r.late();
    assert!(late.len() == 1 && late[0].number == 26 && late[0].seen_s >= 6.5, "late = {late:?}");
}

#[test]
fn retreat_after_goal_and_nothing_to_measure() {
    let mut rows = Vec::new();
    for i in 0..6 {
        rows.extend(path(1 + i, "heim", 1 + i, back(10.0, 4.0)));
    }
    let mut g = vec![Loss { side: "heim".into(), at_s: 4.0, trigger: TRIGGER_GOAL.into() }];
    let ts = from_rows(rows);
    let rs = retreats(&ts, &[], &g, &goals());
    assert!(rs.len() == 1 && rs[0].trigger == TRIGGER_GOAL && rs[0].at_s == 4.0 && rs[0].late().is_empty(), "{rs:?}");
    g[0].at_s = 10.0;
    assert!(retreats(&ts, &[], &g, &goals()).is_empty());
}

#[test]
fn retreat_out_of_picture() {
    let mut rows = Vec::new();
    for i in 0..6 {
        if i >= 2 {
            rows.extend(path(1 + i, "heim", 1 + i, |t| if t < 4.5 { Some(10.0) } else { None }));
        } else {
            rows.extend(path(1 + i, "heim", 1 + i, back(10.0, 6.0)));
        }
    }
    let rs = retreats(&from_rows(rows), &[], &[Loss { side: "heim".into(), at_s: 4.0, trigger: TRIGGER_GOAL.into() }], &goals());
    assert!(rs.len() == 1 && rs[0].unseen && rs[0].team_s == -1.0 && rs[0].late().is_empty(), "{rs:?}");
}
