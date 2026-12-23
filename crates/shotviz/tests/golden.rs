//! Cross-check of hb_shots + hb_shotviz against Go golden output (scenario of a throwaway
//! Go test on the Leonberg fixture geometry; see VALIDATION.md). Skips without the
//! golden file (testdata/local is personal data and not committed).

use hb_shots::REPORT_LAG_S;
use serde_json::{Value, json};

fn err_str<T>(r: &anyhow::Result<T>) -> Value {
    match r {
        Ok(_) => Value::Null,
        Err(e) => json!(format!("{e:#}")),
    }
}

fn val<T: serde::Serialize>(r: &anyhow::Result<T>) -> Value {
    match r {
        Ok(v) => serde_json::to_value(v).unwrap(),
        Err(_) => Value::Null,
    }
}

fn nil_if_empty(v: Vec<Value>) -> Value {
    if v.is_empty() { Value::Null } else { Value::Array(v) }
}

#[test]
fn shots_golden_leonberg() {
    let Some(golden) = hb_testutil::golden(env!("CARGO_MANIFEST_DIR"), "local/shots_golden.json") else {
        eprintln!("no golden file, skipped");
        return;
    };
    let run = hb_testutil::fixture_run().expect("fixture");
    let tmp = tempfile::tempdir().unwrap();
    let geo = hb_geometry::load_calibration(&run).unwrap();
    let m = hb_events::load_match(&run).unwrap();
    let mut st = hb_shots::load(tmp.path().join("shots.json")).unwrap();
    let mut log: Vec<Value> = Vec::new();
    let end = 300.0;
    for k in 1..=25i64 {
        let vs = k as f64 * 11.0 + 0.12345;
        let mut g = k * 10 - 2 + (k * 7) % 5;
        if k % 6 == 0 {
            g += 30;
        }
        let r = st.add_anchor(vs, k * 300, g, Some(&m), end);
        log.push(json!({"op": "anchor", "k": k, "err": err_str(&r), "n": st.anchors.len()}));
    }
    for vs in [3.0, 33.5, 100.0, 200.4, 290.0] {
        let r = st.remove_anchor_near(vs, 2.0);
        log.push(json!({"op": "remove", "vs": vs, "ok": r.as_ref().map(|b| *b).unwrap_or(false), "err": err_str(&r)}));
    }
    let goals = m.goals();
    for (i, e) in goals.iter().enumerate() {
        let i = i as i64;
        let rf = (i * 613 + 37) % 8869;
        let bf = (rf + 20) % 8869;
        let fi = i as f64;
        let ru = 100.0 + (fi * 173.37) % 1080.0;
        let rv = 300.0 + (fi * 91.13) % 400.0;
        let bu = 50.0 + (fi * 251.71) % 1180.0;
        let bv = 150.0 + (fi * 57.9) % 300.0;
        let r = st.set_release(e.seq, rf, rf as f64 / 29.557, ru, rv, &geo);
        log.push(json!({"op": "release", "seq": e.seq, "r": val(&r), "err": err_str(&r), "status": st.status(e.seq)}));
        let b = st.set_ball(e.seq, bf, bf as f64 / 29.557, bu, bv, &geo, Some(&m), end);
        log.push(json!({"op": "ball", "seq": e.seq, "b": val(&b), "err": err_str(&b), "warning": st.warning,
            "status": st.status(e.seq)}));
        if i % 5 == 3 {
            let r = st.skip(e.seq, "Werfer verdeckt");
            log.push(json!({"op": "skip", "seq": e.seq, "err": err_str(&r)}));
        }
        if i % 10 == 3 {
            let r = st.reopen(e.seq);
            log.push(json!({"op": "reopen", "seq": e.seq, "err": err_str(&r)}));
        }
    }
    for c in [
        [0.0, 100.0, 100.0, 0.0],
        [100.0, 640.0, 5.0, 0.0],
        [100.0, 640.0, 700.0, 0.0],
        [100.0, 640.0, 5.0, 1.0],
        [0.0, 10.0, 10.0, 1.0],
        [100.0, 640.0, 700.0, 1.0],
        [50.0, -5000.0, 300.0, 1.0],
    ] {
        if c[3] == 0.0 {
            let r = st.set_release(999, c[0] as i64, 1.0, c[1], c[2], &geo);
            log.push(json!({"op": "release-x", "r": val(&r), "err": err_str(&r)}));
        } else {
            let b = st.set_ball(998, c[0] as i64, 1.0, c[1], c[2], &geo, None, 0.0);
            log.push(json!({"op": "ball-x", "b": val(&b), "err": err_str(&b)}));
        }
    }
    let first = std::fs::read_to_string(&st.path).unwrap();
    let mut geo2 = geo.clone();
    geo2.calibration.c = hb_la::V3::add(geo.calibration.c, [0.2, -0.1, 0.05]);
    let r = st.recompute(&geo2);
    log.push(json!({"op": "recompute", "n": r.as_ref().copied().unwrap_or(0), "err": err_str(&r)}));
    let second = std::fs::read_to_string(&st.path).unwrap();
    let ts = st.time_sync(&m, end);
    log.push(json!({"op": "timesync", "err": err_str(&ts), "warning": st.warning}));
    let (mut anchors, mut windows, mut gir) = (vec![], vec![], vec![]);
    if let Ok(ts) = &ts {
        for a in &ts.anchors {
            anchors.push(json!({"v": a.video_s, "g": a.game_s, "l": a.label, "tol": a.tol_s}));
        }
        for e in &goals {
            let w = ts.window(e.game_second as f64, REPORT_LAG_S);
            windows.push(json!([w.earliest, w.latest, w.uncertain]));
        }
        for gw in hb_shots::goals_in_range(&m, ts, 20.0, 150.0) {
            gir.push(json!([gw.event.seq, gw.window.earliest, gw.window.latest]));
        }
    }
    let tl = hb_shotviz::score_timeline(&m, &mut st, end);
    let tlo: Vec<Value> =
        tl.as_ref().map(|t| t.iter().map(|c| json!([c.t, c.home, c.guest])).collect()).unwrap_or_default();
    let cs = hb_shotviz::captured_shots(&m, &st);
    let cso: Vec<Value> = cs
        .iter()
        .map(|s| {
            json!({"seq": s.event.seq, "rt": s.release_t, "xy": s.release_xy, "rs": s.release_status,
                "bt": s.ball_t, "goal": s.hit.goal, "b": s.hit.b, "h": s.hit.h, "o": s.hit.outside_m})
        })
        .collect();
    let (mut cur, mut sc) = (vec![], vec![]);
    let empty = vec![];
    let tlv = tl.as_ref().unwrap_or(&empty);
    let mut tt = 0.0;
    while tt < 300.0 {
        cur.push(json!(hb_shotviz::current_shot(&cs, tt).map(|i| i as i64).unwrap_or(-1)));
        let (h, g) = hb_shotviz::score_at(tlv, tt);
        sc.push(json!([h, g]));
        tt += 0.7;
    }
    let res = json!({"log": log, "first": first, "second": second, "anchors": nil_if_empty(anchors),
        "windows": nil_if_empty(windows), "goals_in_range": nil_if_empty(gir), "timeline": nil_if_empty(tlo),
        "timeline_err": err_str(&tl), "captured": nil_if_empty(cso), "current": cur, "score_at": sc,
        "counts": st.counts(&goals), "warning": st.warning});
    let rust = String::from_utf8(hb_gocompat::json_marshal_indent(&res, " ").unwrap()).unwrap();
    std::fs::write(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/local/shots_rust.json"), &rust)
        .unwrap();
    let v = hb_testutil::compare_json(&golden, &rust, 0.0);
    eprintln!("golden shots: {v:?}");
    // Key order of the dump objects differs (Go sorts map keys); values must be identical
    // (tolerance 0), and shots.json ("first"/"second") byte-identical.
    assert!(
        v == hb_testutil::Verdict::Same || v == hb_testutil::Verdict::Diff("same values, different text".into()),
        "shots golden: {v:?}"
    );
}
