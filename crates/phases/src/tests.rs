use super::*;
use hb_tracks::{Row, from_rows};

/// seq builds samples of 0.5 s from a label string: H heim, G gast, . mitte, _ none.
fn seq(s: &str) -> Vec<Sample> {
    s.chars()
        .enumerate()
        .map(|(i, c)| Sample {
            time_s: i as f64 * 0.5,
            label: match c {
                'H' => HOME,
                'G' => GUEST,
                '.' => MIDDLE,
                _ => NONE,
            }
            .into(),
            covered: c != '_',
            keeper: if c == 'H' || c == 'G' { 1 } else { 0 },
            speed: 2.0,
        })
        .collect()
}

fn rep(c: &str, n: usize) -> String {
    c.repeat(n)
}

#[test]
fn attacks_basic() {
    let cfg = default_config();
    // 10 s heim, 2 s gast flicker, 10 s heim, 3 s middle, 12 s gast
    let ss = seq(&(rep("H", 20) + &rep("G", 4) + &rep("H", 20) + &rep(".", 6) + &rep("G", 24)));
    let as_ = attacks(&ss, &[], &cfg);
    assert_eq!(as_.len(), 2, "{as_:?}");
    assert!(as_[0].side == HOME && as_[0].start_s == 0.0 && as_[0].end_s == 23.5, "first: {:?}", as_[0]);
    assert!(as_[1].side == GUEST && as_[1].start_s == 23.5 && as_[1].end_s == 37.0, "second: {:?}", as_[1]);
    assert!(as_[0].confidence == 1.0 && !as_[0].needs_review, "confidence: {:?}", as_[0]);
}

#[test]
fn attacks_pause_and_short() {
    let cfg = default_config();
    let ss = seq(&(rep(".", 10) + &rep("H", 20) + &rep("G", 6)));
    let p = Pause { start_s: 0.0, end_s: 3.0, ..Default::default() };
    let as_ = attacks(&ss, &[p], &cfg);
    assert!(as_.len() == 1 && as_[0].start_s == 3.0 && as_[0].side == HOME && as_[0].end_s == 15.0, "{as_:?}");
    let as_ = attacks(&seq(&(rep("H", 20) + &rep("G", 6))), &[], &cfg);
    assert_eq!(as_.len(), 1, "short attack kept: {as_:?}");
    let as_ = attacks(&seq(&(rep("H", 20) + &rep("_", 30) + &rep("H", 20))), &[], &cfg);
    assert_eq!(as_.len(), 2, "tracking loss: {as_:?}");
}

#[test]
fn confidence_keeper_contradiction() {
    let mut ss = seq(&rep("H", 40));
    for (i, s) in ss.iter_mut().enumerate() {
        if i % 2 == 0 {
            s.keeper = -1;
        }
    }
    let as_ = attacks(&ss, &[], &default_config());
    assert!(as_.len() == 1 && as_[0].confidence <= 0.5 && as_[0].needs_review, "{as_:?}");
}

#[test]
fn label_cases() {
    let cfg = default_config();
    let home = [8.0, 9.0, 10.0, 11.0, 12.0, 10.0];
    let guest = [13.0, 14.0, 12.0, 14.0, 13.0, 12.0];
    let k = BTreeMap::from([(GUEST.to_string(), 19.0), (HOME.to_string(), -19.0)]);
    assert_eq!(label(&home, &guest, &k, &cfg), (HOME, 1));
    let k = BTreeMap::from([(HOME.to_string(), 19.0)]);
    assert_eq!(label(&home, &guest, &k, &cfg), (HOME, -1));
    assert_eq!(label(&[-2.0, 1.0, 2.0, 0.0], &[1.0, -1.0, 2.0, 3.0], &BTreeMap::new(), &cfg).0, MIDDLE);
}

#[test]
fn samples_basic() {
    let mut rows = Vec::new();
    for f in 0..30 {
        let tm = f as f64 / 30.0;
        for i in 0..5 {
            rows.push(Row { frame: f, time_s: tm, track: 1 + i, role: HOME.into(), xs: 10.0 + i as f64 + tm, ys: 0.0, ..Default::default() });
            rows.push(Row { frame: f, time_s: tm, track: 10 + i, role: GUEST.into(), xs: 14.0 + i as f64 / 2.0, ys: 0.0, ..Default::default() });
        }
        rows.push(Row { frame: f, time_s: tm, track: 20, role: "tw_gast".into(), xs: 19.0, ..Default::default() });
    }
    let ss = samples(&from_rows(rows), 0.0, 1.0, &default_config());
    assert!(ss.len() == 2 && ss[0].label == HOME && ss[0].keeper == 1 && ss[0].covered, "{ss:?}");
    assert!((ss[0].speed - 0.5).abs() <= 0.06, "speed {}", ss[0].speed);
}

#[test]
fn pauses_basic() {
    let cfg = default_config();
    let mut ss = seq(&rep("H", 400));
    for s in &mut ss[200..320] {
        s.speed = 0.2;
    }
    let mut anchors = vec![
        ClockAnchor { video_s: 37.6, game_s: 25 },
        ClockAnchor { video_s: 80.0, game_s: 67 },
        ClockAnchor { video_s: 180.0, game_s: 107 },
    ];
    let ps = pauses(&mut anchors, &ss, 0.0, 200.0, &cfg);
    assert_eq!(ps.len(), 2, "{ps:?}");
    assert!(ps[0].source == "anpfiff" && ps[0].start_s == 0.0 && (ps[0].end_s - 12.6).abs() <= 1e-9, "{:?}", ps[0]);
    assert!(ps[1].source == "uhr" && ps[1].start_s == 100.0 && ps[1].end_s == 160.0, "{:?}", ps[1]);
    assert!((net(&ps, 0.0, 200.0) - (200.0 - 12.6 - 60.0)).abs() <= 1e-9);
    assert!(pauses(&mut [], &ss, 0.0, 200.0, &cfg).is_empty());
}

#[test]
fn at_losses_basic() {
    let a = |side: &str, s: f64, e: f64| Attack { side: side.into(), start_s: s, end_s: e, ..Default::default() };
    let mut as_ = vec![a("heim", 10.0, 40.0), a("gast", 40.0, 70.0), a("heim", 70.0, 90.0)];
    let l = |side: &str, t: f64, tr: &str| Loss { side: side.into(), at_s: t, trigger: tr.into() };
    let ls = vec![
        l("heim", 36.5, hb_patterns::TRIGGER_CHANGE),
        l("gast", 50.0, hb_patterns::TRIGGER_GOAL),
        l("heim", 95.0, hb_patterns::TRIGGER_GOAL),
    ];
    assert_eq!(at_losses(&mut as_, &ls), 1);
    assert!(
        as_[0].end_s == 36.5 && as_[1].start_s == 36.5 && as_[0].end_source == hb_patterns::TRIGGER_CHANGE && as_[1].end_s == 70.0,
        "{as_:?}"
    );
}

#[test]
fn part_boundary_splits_without_sliver() {
    // change video-parts: 20 s of heim across a part boundary at 10.08 s (between samples)
    let cfg = default_config();
    let ss = seq(&rep("H", 40));
    let p = Pause { start_s: 10.08, end_s: 10.08, source: "teil".into(), ..Default::default() };
    let as_ = attacks(&ss, &[p], &cfg);
    assert_eq!(as_.len(), 2, "{as_:?}");
    // the sample at 10.0 s holds the boundary: the first attack ends there, the second starts
    // with the next sample, nothing of an attack lies between 10.0 s and the boundary
    assert!(as_[0].end_s <= 10.08 && as_[1].start_s >= 10.08, "{as_:?}");
    assert!(as_[1].start_s - 10.08 < cfg.step_s, "{as_:?}");
}
