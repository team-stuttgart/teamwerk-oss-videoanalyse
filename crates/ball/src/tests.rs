use super::*;
use hb_mathrand::Rand;

// A pass from player 1 to player 2 with clutter candidates and a short gap.
#[test]
fn pass_with_clutter() {
    let mut rng = Rand::new(1);
    let mut cs = Vec::new();
    for f in 0..60i64 {
        let t = f as f64 / 30.0;
        if f != 20 && f != 21 {
            // short gap
            let az = -0.2 + 0.4 * t; // moving ball
            let el = -0.1 + 0.05 * t - 0.1 * t * t;
            cs.push(Cand { frame: f, t, az, el, u: 100.0 + 300.0 * t, v: 300.0, score: 0.6, src: "det".into() });
        }
        // Random clutter.
        for _ in 0..2 {
            let az = rng.float64() - 0.5;
            let el = rng.float64() * 0.3 - 0.15;
            cs.push(Cand { frame: f, t, az, el, score: 0.1, ..Default::default() });
        }
    }
    let pts = link(&cs, default_config());
    let good = pts.iter().filter(|p| p.score > 0.5).count();
    assert!(good >= 55, "only {good} of 58 true ball positions chosen ({} points)", pts.len());
    // Ball at player 1 until u=150, at player 2 from u=350, flight in between.
    let holder = |_: i64, u: f64, _: f64| {
        if u < 150.0 {
            Some(1)
        } else if u > 350.0 {
            Some(2)
        } else {
            None
        }
    };
    let flights: Vec<Section> =
        sections(&pts, holder, 5).into_iter().filter(|s| s.kind == FLIGHT && s.points[0].score > 0.5).collect();
    assert!(flights.len() == 1 && flights[0].from_holder == 1 && flights[0].to_holder == 2, "flights = {flights:?}, want one flight from 1 to 2");
}

#[test]
fn resting_ball_dropped() {
    let cs: Vec<Cand> =
        (0..200).map(|f| Cand { frame: f, t: f as f64 / 30.0, az: 0.3, el: -0.2, score: 0.5, ..Default::default() }).collect();
    let pts = link(&cs, default_config());
    assert!(pts.is_empty(), "resting ball kept ({} points)", pts.len());
}

#[derive(serde::Serialize)]
struct GSection {
    kind: String,
    from: i64,
    to: i64,
    holder: i64,
    from_holder: i64,
    to_holder: i64,
    n: usize,
}

#[derive(serde::Serialize)]
struct GOut {
    cands: usize,
    points: Vec<[f64; 8]>,
    sections: Vec<GSection>,
}

/// Golden cross-check on the Leonberg ball_candidates.csv (az/el derived from the pixel
/// by a fixed linear map, identical in the Go dumper). Golden in testdata/local.
#[test]
fn golden_leonberg() {
    let (Some(run), Some(go)) = (hb_testutil::fixture_run(), hb_testutil::golden(env!("CARGO_MANIFEST_DIR"), "local/leonberg_ball.json")) else {
        eprintln!("fixture or golden missing, skipped");
        return;
    };
    let f = std::fs::File::open(run.join("ball_candidates.csv")).unwrap();
    let recs = hb_gocompat::csv::Reader::new(std::io::BufReader::new(f)).read_all().unwrap();
    let mut cs = Vec::new();
    for r in &recs[1..] {
        let frame: i64 = r[0].parse().unwrap();
        if frame > 6000 {
            break;
        }
        let num = |i: usize| r[i].parse::<f64>().unwrap();
        let (u, v) = (num(4), num(5));
        cs.push(Cand { frame, t: num(1), az: (u - 640.0) / 900.0, el: (v - 360.0) / 900.0, u, v, score: num(3), src: r[2].clone() });
    }
    let pts = link(&cs, default_config());
    let holder = |_: i64, u: f64, _: f64| {
        if u < 400.0 {
            Some(1)
        } else if u > 900.0 {
            Some(2)
        } else {
            None
        }
    };
    let secs = sections(&pts, holder, 5);
    let out = GOut {
        cands: cs.len(),
        points: pts.iter().map(|p| [p.frame as f64, p.t, p.az, p.el, p.u, p.v, p.score, p.track as f64]).collect(),
        sections: secs
            .iter()
            .map(|s| GSection { kind: s.kind.into(), from: s.from, to: s.to, holder: s.holder, from_holder: s.from_holder, to_holder: s.to_holder, n: s.points.len() })
            .collect(),
    };
    let rust = String::from_utf8(hb_gocompat::json_marshal_indent(&out, " ").unwrap()).unwrap();
    hb_testutil::assert_matches_go("ball", &go, &rust);
}
