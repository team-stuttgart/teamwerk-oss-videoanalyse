use std::fs;
use std::path::Path;

use tempfile::TempDir;

use super::*;

fn new_run() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    hb_rundir::create(
        dir.path(),
        hb_rundir::VideoInfo { frame_count: 9000, fps: 30.0, ..Default::default() },
        None,
        Some(300.0),
    )
    .unwrap();
    dir
}

fn write(dir: &Path, name: &str, content: &str) {
    fs::write(dir.join(name), content).unwrap();
}

const MATCH_JSON: &str = r#"{"home": "Heim", "guest": "Gast", "half_minutes": 25}"#;
const EVENTS_CSV: &str = "seq,clock_time,game_time,game_second,kind,side,number,name,team,score_home,score_guest\n\
1,14:00:26,00:26,26,tor,heim,21,Max Mustermann,Heim,1,0\n";

/// Missing report: a user error and no scenes.json.
#[test]
fn run_missing_inputs() {
    let tmp = new_run();
    let dir = tmp.path();
    let d = dir.to_str().unwrap();
    match run(d) {
        Err(e) if hb_usererr::is(&e) => {}
        r => panic!("without events.csv: want a user error, got {:?}", r.map(|_| ())),
    }
    match fs::metadata(dir.join("scenes.json")) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        r => panic!("scenes.json must not be written: {r:?}"),
    }
}

/// Without a scoreboard (none in the hall) scenes.json is still written; the report goal
/// has no clock anchor and so no scene.
#[test]
fn run_without_scoreboard() {
    let tmp = new_run();
    let dir = tmp.path();
    write(dir, "match.json", MATCH_JSON);
    write(dir, "events.csv", EVENTS_CSV);
    let res = run(dir.to_str().unwrap()).unwrap();
    assert!(res.scenes.is_empty(), "scenes without clock: {:?}", res.scenes);
    assert!(dir.join("scenes.json").exists());
}

/// With report and a running clock (video = game + 10 s) the goal lands at video 36 s.
#[test]
fn run_writes_scenes() {
    let tmp = new_run();
    let dir = tmp.path();
    write(dir, "match.json", MATCH_JSON);
    write(dir, "events.csv", EVENTS_CSV);
    // time_s = game + 10
    let mut board = String::from("frame,time_s,clock_s,home,guest,conf\n");
    for g in 0..=60 {
        board += &format!("{},{}.0,{},0,0,0.9\n", g, g + 10, g);
    }
    write(dir, "scoreboard.csv", &board);
    let res = run(dir.to_str().unwrap()).unwrap();
    let b = fs::read(dir.join("scenes.json")).unwrap();
    let f: File = serde_json::from_slice(&b).unwrap();
    assert!(
        f.format_version == 1 && f.range_s == [0.0, 300.0] && f.scenes.len() == 1 && res.scenes.len() == 1,
        "scenes.json: {}",
        String::from_utf8_lossy(&b)
    );
    let s = &f.scenes[0];
    assert!(s.kind == KIND_GOAL && s.anchor_s == 36.0 && s.title == "Tor Heim #21 · 1:0", "scene {s:?}");
}

fn board_with_clock(dir: &Path) {
    let mut board = String::from("frame,time_s,clock_s,home,guest,conf\n");
    for g in 0..=60 {
        board += &format!("{},{}.0,{},0,0,0.9\n", g, g + 10, g);
    }
    write(dir, "scoreboard.csv", &board);
}

/// Scenarios "Neu rechnen" and "Geänderte Zeit bleibt": an own scene, a note and a changed
/// end survive a new run of hb scenes; "Ältere Datei" reads as before.
#[test]
fn run_keeps_edits_and_own_scenes() {
    let tmp = new_run();
    let dir = tmp.path();
    write(dir, "match.json", MATCH_JSON);
    write(dir, "events.csv", EVENTS_CSV);
    board_with_clock(dir);
    write(dir, "scene_edits.json", r#"{"format_version":1,"edits":[{"key":"tor:1","status":"bestaetigt","corner":7}]}"#);
    let res = run(dir.to_str().unwrap()).unwrap();
    assert!(res.scenes[0].review == REVIEW_CONFIRMED && res.scenes[0].shot.as_ref().unwrap().corner == 7, "{:?}", res.scenes);
    write(
        dir,
        "scene_edits.json",
        r#"{"format_version":1,"edits":[{"key":"tor:1","end_s":45,"comment":"schön"}],
            "added":[{"key":"hand:1","kind":"szene","title":"Szene","start_s":5,"anchor_s":6,"end_s":9,"comment":"Abwehr zu passiv"}],"next_hand":2}"#,
    );
    for _ in 0..2 {
        run(dir.to_str().unwrap()).unwrap();
        let f: File = serde_json::from_slice(&fs::read(dir.join("scenes.json")).unwrap()).unwrap();
        let keys: Vec<(&str, i64)> = f.scenes.iter().map(|s| (s.key.as_str(), s.id)).collect();
        assert_eq!(keys, vec![("hand:1", 1), ("tor:1", 2)]);
        let (h, g) = (&f.scenes[0], &f.scenes[1]);
        assert!(h.comment == "Abwehr zu passiv" && h.sources == vec![SRC_HAND.to_string()] && !h.needs_review, "{h:?}");
        assert!(g.end_s == 45.0 && g.comment == "schön" && g.auto.as_ref().unwrap().end_s == 38.0, "{g:?}");
    }
}
