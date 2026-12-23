use super::*;

// A thrown ball, weaker for SAM than a spare ball lying still at the bench and a head
// popping up once: the path follows the thrown ball.
#[test]
fn path_follows_the_ball() {
    let mut all = Vec::new();
    let mut times = Vec::new();
    for k in 0..60i64 {
        let tt = k as f64 / 10.0;
        times.push(tt);
        all.push(Cand::new(k * 3, tt, 100.0 + 15.0 * k as f64, 300.0, 0.35, k as f64 * 0.4, 0.0));
        all.push(Cand::new(k * 3, tt, 900.0, 120.0, 0.7, 5.0, 11.0)); // lies still for 6 s
        if k == 30 {
            all.push(Cand::new(k * 3, tt, 300.0, 500.0, 0.9, -3.0, -5.0)); // a head, once
        }
    }
    let path = path(&all, &times, default_params());
    for (k, c) in path.iter().enumerate() {
        let want = 100.0 + 15.0 * k as f64;
        assert!(c.is_some_and(|c| (c.u - want).abs() <= 1.0), "sample {k}: {c:?}, want the thrown ball at u={want}");
    }
}

// Where nothing is detected there is no ball, and the path takes it up again after.
#[test]
fn path_gap() {
    let mut all = Vec::new();
    let mut times = Vec::new();
    for k in 0..30i64 {
        let tt = k as f64 / 10.0;
        times.push(tt);
        if !(10..20).contains(&k) {
            all.push(Cand::new(k * 3, tt, 400.0 + 5.0 * k as f64, 300.0, 0.5, k as f64 * 0.2, 1.0));
        }
    }
    let path = path(&all, &times, default_params());
    for (k, c) in path.iter().enumerate() {
        assert_eq!(!(10..20).contains(&k), c.is_some(), "sample {k}: {c:?}");
    }
}

/// Golden cross-check: ball_sam3.csv of the Leonberg run read as ball_sam3_all.csv
/// (same columns), samples every 0.1 s over the first 300 s. Golden in testdata/local.
#[test]
fn golden_leonberg() {
    let (Some(run), Some(go)) = (hb_testutil::fixture_run(), hb_testutil::golden(env!("CARGO_MANIFEST_DIR"), "local/leonberg_balltrack.json")) else {
        eprintln!("fixture or golden missing, skipped");
        return;
    };
    let all = read_all(run.join("ball_sam3.csv")).unwrap();
    let times: Vec<f64> = (0..3000).map(|k| k as f64 / 10.0).collect();
    let p = path(&all, &times, default_params());
    let out: Vec<Option<[f64; 7]>> = p.iter().map(|c| c.map(|c| [c.frame as f64, c.t, c.u, c.v, c.score, c.x, c.y])).collect();
    #[derive(serde::Serialize)]
    struct G {
        n: usize,
        path: Vec<Option<[f64; 7]>>,
    }
    let rust = String::from_utf8(hb_gocompat::json_marshal_indent(&G { n: all.len(), path: out }, " ").unwrap()).unwrap();
    hb_testutil::assert_matches_go("balltrack", &go, &rust);
}
