//! Ports of library_test.go, graph_test.go and estimate_test.go.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::Duration;

use anyhow::Result;
use hb_events::{LineupPlayer, TeamWerkSource};
use hb_rundir::VideoInfo;

use super::*;

/// Keeps a test away from the learned run times of this machine.
fn hermetic(t: &tempfile::TempDir) {
    let p = t.path().join("laufzeiten.json").to_string_lossy().into_owned();
    estimate::TIMES_OVERRIDE.with(|o| *o.borrow_mut() = Some(p));
}

fn tmp() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

fn path(t: &tempfile::TempDir) -> String {
    t.path().to_string_lossy().into_owned()
}

fn fake_probe(path: &str) -> Result<VideoInfo> {
    fs::metadata(path)?;
    Ok(VideoInfo {
        width: 1280,
        height: 720,
        frame_count: 3000,
        fps: 30.0,
        fps_nominal: 30.0,
        ..Default::default()
    })
}

fn touch(p: impl AsRef<Path>, content: &str) {
    let p = p.as_ref();
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, content).unwrap();
}

fn j(dir: &str, f: &str) -> String {
    hb_gocompat::join_path(dir, f)
}

#[test]
fn test_slug() {
    for c in [
        [
            "2026-09-20",
            "TS Heim 1",
            "SV Gäste/Groß",
            "2026-09-20-ts-heim-1-sv-gaste-gross",
        ],
        ["2026-01-02", "  A  ", "B--C", "2026-01-02-a-b-c"],
    ] {
        assert_eq!(slug(c[0], c[1], c[2]), c[3], "Slug({:?},{:?},{:?})", c[0], c[1], c[2]);
    }
}

#[test]
fn test_create_and_status() {
    let folder = tmp();
    let vdir = tmp();
    hermetic(&vdir);
    let video = j(&path(&vdir), "spiel.mp4");
    touch(&video, "x");
    let lineup = BTreeMap::from([(
        "heim".to_string(),
        vec![LineupPlayer {
            number: 7,
            name: "Spieler A".into(),
            ..Default::default()
        }],
    )]);
    let dir = create(
        NewGame {
            folder: path(&folder),
            home: "Heimteam".into(),
            guest: "Gastteam".into(),
            date: "2026-10-03".into(),
            half_minutes: 25,
            video: video.clone(),
            lineup: Some(lineup),
            ..Default::default()
        },
        &fake_probe,
    )
    .unwrap();
    assert!(dir.ends_with("/2026-10-03-heimteam-gastteam"), "dir {dir}");
    let st = run_status(&dir).unwrap();
    let next = st.next.as_ref().unwrap();
    assert!(
        st.state == "offen" && next.name == "keyframes" && next.args[1] == video,
        "{st:?}"
    );
    // calibration done, detect half way
    for f in [
        "keyframes.json",
        "annotations.json",
        "calibration.json",
        "poses.csv",
        "detections.csv",
    ] {
        touch(j(&dir, f), "");
    }
    // colour groups come right after the calibration (from the keyframes)
    let st = run_status(&dir).unwrap();
    let next = st.next.as_ref().unwrap();
    assert!(
        st.state == "eingabe" && next.name == "teams" && next.kind == FILE,
        "{st:?}"
    );
    touch(j(&dir, "teams.json"), r#"{"centers":[[1,2,3]],"roles":["heim"]}"#);
    touch(j(&dir, "detect_progress.txt"), "1500\n");
    let st = run_status(&dir).unwrap();
    let next = st.next.as_ref().unwrap();
    assert!(
        next.name == "detect"
            && next.progress >= 0.49
            && next.progress <= 0.51
            && st.label == "Personen und Ball erkennen 50 %",
        "{} {next:?}",
        st.label
    );
    // detect done; roles taken away again → input step before players
    touch(j(&dir, "detect_progress.txt"), "2999\n");
    touch(j(&dir, "teams.json"), r#"{"centers":[[1,2,3]],"roles":[""]}"#);
    let st = run_status(&dir).unwrap();
    let next = st.next.as_ref().unwrap();
    assert!(
        st.state == "eingabe" && next.name == "teams" && next.kind == FILE,
        "{st:?}"
    );
    touch(j(&dir, "teams.json"), r#"{"centers":[[1,2,3]],"roles":["heim"]}"#);
    for f in ["tracks.csv", "ball.csv", "phases.json", "stats/players.csv"] {
        touch(j(&dir, f), "");
    }
    let st = run_status(&dir).unwrap();
    // no scoreboard.json and no events: scoreboard, goals, corners, scenes are skipped
    assert_eq!(st.state, "fertig", "{st:?}");
    for s in &st.steps {
        assert_eq!(
            matches!(s.name.as_str(), "goals" | "corners" | "scenes" | "scoreboard"),
            s.skip,
            "{} skip={}",
            s.name,
            s.skip
        );
    }

    // the list shows it; a second Create keeps hand corrections
    touch(j(&dir, "scene_edits.json"), "[]");
    create(
        NewGame {
            folder: path(&folder),
            home: "Heimteam".into(),
            guest: "Gastteam".into(),
            date: "2026-10-03".into(),
            write_events: true,
            ..Default::default()
        },
        &fake_probe,
    )
    .unwrap();
    assert!(
        Path::new(&j(&dir, "scene_edits.json")).exists(),
        "scene_edits.json lost"
    );
    let gs = list(&[path(&folder)]);
    assert!(
        gs.len() == 1 && gs[0].home == "Heimteam" && gs[0].status.as_ref().is_some_and(|s| s.state == "fertig"),
        "{gs:?}"
    );
    let m = hb_events::read_match_file(&dir).unwrap();
    assert!(
        m.lineup.as_ref().unwrap()["heim"].len() == 1 && m.half_minutes == Some(30),
        "lineup or half lost: {m:?}"
    );
}

#[test]
fn test_video_missing() {
    let folder = tmp();
    hermetic(&folder);
    let dir = create(
        NewGame {
            folder: path(&folder),
            home: "H".into(),
            guest: "G".into(),
            date: "2026-10-03".into(),
            ..Default::default()
        },
        &fake_probe,
    )
    .unwrap();
    assert_eq!(run_status(&dir).unwrap().state, "video_fehlt");
    let vdir = tmp();
    let video = j(&path(&vdir), "v.mp4");
    touch(&video, "x");
    set_video(&dir, &video, &fake_probe).unwrap();
    assert_eq!(run_status(&dir).unwrap().state, "offen");
}

#[test]
fn test_create_refuses_other_game() {
    let folder = tmp();
    hermetic(&folder);
    let src = TeamWerkSource {
        server: "https://tw.example.org".into(),
        game_id: 11,
        ..Default::default()
    };
    let ng = |source: Option<TeamWerkSource>| NewGame {
        folder: path(&folder),
        home: "H".into(),
        guest: "G".into(),
        date: "2026-10-03".into(),
        source,
        ..Default::default()
    };
    create(ng(Some(src.clone())), &fake_probe).unwrap();
    // same game again: fine; another game or a local one with the same name: refused
    create(ng(Some(src.clone())), &fake_probe).unwrap();
    let other = TeamWerkSource {
        server: "https://tw.example.org".into(),
        game_id: 12,
        ..Default::default()
    };
    assert!(
        create(ng(Some(other)), &fake_probe).is_err(),
        "other game overwrote the run"
    );
    assert!(create(ng(None), &fake_probe).is_err(), "local game overwrote the run");
    for mut bad in [
        NewGame {
            home: "H".into(),
            guest: "G".into(),
            date: "2026-13-40".into(),
            ..Default::default()
        },
        NewGame {
            home: "H".into(),
            guest: "G".into(),
            date: "2026-10-03".into(),
            name: "../x".into(),
            ..Default::default()
        },
    ] {
        bad.folder = path(&folder);
        assert!(create(bad.clone(), &fake_probe).is_err(), "accepted {bad:?}");
    }
}

#[test]
fn source_keeps_video_and_hash() {
    let folder = tmp();
    hermetic(&folder);
    let ng = |source: TeamWerkSource| NewGame {
        folder: path(&folder),
        home: "H".into(),
        guest: "G".into(),
        date: "2026-10-03".into(),
        source: Some(source),
        ..Default::default()
    };
    let full = TeamWerkSource {
        server: "https://tw.example.org".into(),
        game_id: 11,
        video_id: 5,
        video_ids: vec![5, 6],
        analysis_sha256: "abc".into(),
        analysis_synced: "2026-12-17T20:00:00Z".into(),
    };
    let dir = create(ng(full.clone()), &fake_probe).unwrap();
    // the import again (it knows neither video nor analysis) keeps both
    create(
        ng(TeamWerkSource {
            server: full.server.clone(),
            game_id: 11,
            ..Default::default()
        }),
        &fake_probe,
    )
    .unwrap();
    let m = hb_events::read_match_file(&dir).unwrap();
    assert_eq!(m.source.and_then(|s| s.teamwerk), Some(full));
}

#[test]
fn test_graph_order() {
    let mut pos: BTreeMap<&str, usize> = BTreeMap::new();
    for (i, n) in GRAPH.iter().enumerate() {
        for d in n.deps {
            match pos.get(d) {
                None => panic!("{}: Vorgänger {} unbekannt oder später", n.name, d),
                Some(&j) => assert!(j < i, "{} vor {}", n.name, d),
            }
        }
        pos.insert(n.name, i);
    }
    assert!(pos["stats"] < pos["scenes"], "stats nach scenes");
    // the steps of RunStatus follow the graph
    let (_t, dir) = done_run();
    let st = run_status(&dir).unwrap();
    let names: Vec<&str> = st
        .steps
        .iter()
        .filter(|s| node(&s.name).is_some())
        .map(|s| s.name.as_str())
        .collect();
    let want: Vec<&str> = GRAPH.iter().map(|n| n.name).collect();
    assert_eq!(names, want);
}

/// doneRun: a run with all outputs (scoreboard and events, nothing skipped).
fn done_run() -> (Vec<tempfile::TempDir>, String) {
    let folder = tmp();
    let vdir = tmp();
    hermetic(&vdir);
    let video = j(&path(&vdir), "spiel.mp4");
    touch(&video, "x");
    let dir = create(
        NewGame {
            folder: path(&folder),
            home: "H".into(),
            guest: "G".into(),
            date: "2026-10-03".into(),
            video,
            ..Default::default()
        },
        &fake_probe,
    )
    .unwrap();
    for f in [
        "keyframes.json",
        "annotations.json",
        "calibration.json",
        "poses.csv",
        "detections.csv",
        "crops.bin",
        "tracks.csv",
        "ball.csv",
        "flights.json",
        "scoreboard.json",
        "scoreboard.csv",
        "goals.json",
        "corners.json",
        "phases.json",
        "stats/players.csv",
        "stats/formations.csv",
        "scenes.json",
    ] {
        touch(j(&dir, f), "x");
    }
    touch(j(&dir, "events.csv"), "kind\ngoal\n");
    touch(j(&dir, "detect_progress.txt"), "2999\n");
    touch(j(&dir, "teams.json"), r#"{"centers":[[1,2,3]],"roles":["heim"]}"#);
    (vec![folder, vdir], dir)
}

fn step_of(st: &Status, name: &str) -> Step {
    st.steps.iter().find(|s| s.name == name).cloned().unwrap_or_default()
}

#[test]
fn test_stale() {
    let (_t, dir) = done_run();
    let st = run_status(&dir).unwrap();
    assert_eq!(st.state, "fertig", "ohne steps.json: {} {:?}", st.label, st.next);
    for s in GRAPH {
        record_run_step(&dir, s.name).unwrap();
    }
    let st = run_status(&dir).unwrap();
    assert_eq!(st.state, "fertig", "gemerkt: {} {:?}", st.label, st.next);
    // a hand correction of numbers: players and everything after are stale, not before
    touch(j(&dir, "number_edits.json"), "{}");
    let st = run_status(&dir).unwrap();
    assert!(
        st.state == "veraltet" && st.next.as_ref().unwrap().name == "players",
        "{} {:?}",
        st.label,
        st.next
    );
    for n in ["ball", "goals", "corners", "phases", "stats", "scenes"] {
        assert!(step_of(&st, n).stale, "{n} nicht veraltet");
    }
    for n in ["detect", "scoreboard", "solve"] {
        assert!(!step_of(&st, n).stale, "{n} veraltet");
    }
    // recomputing players clears it, the successors stay stale until recomputed
    std::thread::sleep(Duration::from_millis(10));
    record_run_step(&dir, "players").unwrap();
    let st = run_status(&dir).unwrap();
    assert!(
        !step_of(&st, "players").stale && step_of(&st, "ball").stale && st.next.as_ref().unwrap().name == "ball",
        "{:?}",
        st.next
    );
    for n in ["ball", "goals", "corners", "phases", "stats", "scenes"] {
        record_run_step(&dir, n).unwrap();
    }
    // roles changed after the run (colour groups are set at the start but only players
    // reads them): players and after are stale, the long detection in between is not
    std::thread::sleep(Duration::from_millis(10));
    touch(j(&dir, "teams.json"), r#"{"centers":[[1,2,3]],"roles":["gast"]}"#);
    let st = run_status(&dir).unwrap();
    assert!(
        st.next.as_ref().unwrap().name == "players" && !step_of(&st, "detect").stale && !step_of(&st, "solve").stale,
        "teams.json: {} {:?}",
        st.label,
        st.next
    );
    // scene corrections do not make the scenes stale
    for n in ["players", "ball", "goals", "corners", "phases", "stats", "scenes"] {
        record_run_step(&dir, n).unwrap();
    }
    touch(j(&dir, "scene_edits.json"), "[]");
    let st = run_status(&dir).unwrap();
    assert_eq!(st.state, "fertig", "scene_edits: {} {:?}", st.label, st.next);
    // a goal moved in the viewer: goals and everything after are stale, not before
    touch(j(&dir, "goal_edits.json"), r#"{"format_version":1,"goals":[{"seq":1,"goal_s":52}]}"#);
    let st = run_status(&dir).unwrap();
    assert!(st.state == "veraltet" && st.next.as_ref().unwrap().name == "goals", "goal_edits: {} {:?}", st.label, st.next);
    for n in ["goals", "corners", "phases", "stats", "scenes"] {
        assert!(step_of(&st, n).stale, "{n} nicht veraltet nach goal_edits.json");
    }
    for n in ["detect", "players", "ball", "scoreboard"] {
        assert!(!step_of(&st, n).stale, "{n} veraltet nach goal_edits.json");
    }
}

#[test]
fn test_mark_unchanged_keeps_record() {
    let (_t, dir) = done_run();
    for s in GRAPH {
        record_run_step(&dir, s.name).unwrap();
    }
    // the field screen closed again for the scoreboard, nothing changed: still done
    std::thread::sleep(Duration::from_millis(10));
    mark_run_step(&dir, "annotate").unwrap();
    mark_run_step(&dir, "solve").unwrap();
    let st = run_status(&dir).unwrap();
    assert_eq!(st.state, "fertig", "unverändert: {} {:?}", st.label, st.next);
    // the camera solved again in the screen: everything after it is stale
    std::thread::sleep(Duration::from_millis(10));
    touch(j(&dir, "calibration.json"), "neu");
    mark_run_step(&dir, "solve").unwrap();
    let st = run_status(&dir).unwrap();
    let next = st.next.as_ref().unwrap();
    assert!(next.name == "track" && next.stale && !step_of(&st, "solve").stale, "{} {next:?}", st.label);
    // field points moved: annotate recorded again, solve after it stale
    std::thread::sleep(Duration::from_millis(10));
    touch(j(&dir, "annotations.json"), "neu");
    mark_run_step(&dir, "annotate").unwrap();
    let st = run_status(&dir).unwrap();
    assert!(step_of(&st, "solve").stale, "{} {:?}", st.label, st.next);
}

#[test]
fn test_keep_steps_fresh() {
    let (_t, dir) = done_run();
    touch(j(&dir, "match.json"), r#"{"home":"A"}"#);
    for s in GRAPH {
        record_run_step(&dir, s.name).unwrap();
    }
    // the TeamWERK sync state written into match.json: still done
    std::thread::sleep(Duration::from_millis(10));
    crate::keep_steps_fresh(&dir, "match.json", || {
        std::fs::write(j(&dir, "match.json"), r#"{"home":"A","source":{"synced":"jetzt"}}"#)?;
        Ok(())
    })
    .unwrap();
    let st = run_status(&dir).unwrap();
    assert_eq!(st.state, "fertig", "sync: {} {:?}", st.label, st.next);
    // a real change of match.json still makes players stale, and a stale step stays stale
    std::thread::sleep(Duration::from_millis(10));
    touch(j(&dir, "match.json"), r#"{"home":"B"}"#);
    crate::keep_steps_fresh(&dir, "match.json", || {
        std::fs::write(j(&dir, "match.json"), r#"{"home":"B","source":{"synced":"später"}}"#)?;
        Ok(())
    })
    .unwrap();
    let st = run_status(&dir).unwrap();
    assert!(step_of(&st, "players").stale, "{} {:?}", st.label, st.next);
}

#[test]
fn test_legacy_successor_stale() {
    let (_t, dir) = done_run();
    std::thread::sleep(Duration::from_millis(10));
    // solve computed again by hb step: track (no state, older output) is stale
    record_run_step(&dir, "solve").unwrap();
    let st = run_status(&dir).unwrap();
    let next = st.next.as_ref().unwrap();
    assert!(next.name == "track" && next.stale, "{next:?}");
}

#[test]
fn test_reset() {
    let (_t, dir) = done_run();
    let d = plan_reset(&dir, "solve").unwrap();
    assert!(
        d.steps.contains(&"scenes".into())
            && !d.steps.contains(&"scoreboard".into())
            && !d.steps.contains(&"annotate".into()),
        "{:?}",
        d.steps
    );
    // dry run changes nothing
    assert!(exists(&j(&dir, "calibration.json")));
    // the field points were confirmed (a fake annotations.json is not complete on its own)
    record_run_step(&dir, "annotate").unwrap();
    let d = reset(&dir, "solve", false, false).unwrap();
    for f in [
        "calibration.json",
        "poses.csv",
        "detections.csv",
        "tracks.csv",
        "stats",
        "scenes.json",
    ] {
        assert!(
            !exists(&j(&dir, f)) && exists(&j(&j(&dir, &d.into), f)),
            "{f} nicht verschoben"
        );
    }
    for f in ["annotations.json", "teams.json", "keyframes.json", "scoreboard.csv"] {
        assert!(exists(&j(&dir, f)), "{f} weg");
    }
    let st = run_status(&dir).unwrap();
    assert!(
        st.next.as_ref().unwrap().name == "solve" && st.label == "offen: Kamera berechnen",
        "{} {:?}",
        st.label,
        st.next
    );
    assert!(discarded_bytes(&dir) != 0, "verworfen/ leer");
    // keyframes without hand work: the field points stay and must be checked
    reset(&dir, "keyframes", false, true).unwrap();
    assert!(exists(&j(&dir, "annotations.json")), "annotations.json weg");
    touch(j(&dir, "keyframes.json"), "neu");
    record_run_step(&dir, "keyframes").unwrap();
    let st = run_status(&dir).unwrap();
    let next = st.next.as_ref().unwrap();
    assert!(
        next.name == "annotate" && next.stale && st.state == "eingabe",
        "{} {next:?}",
        st.label
    );
    // with hand work and delete: gone, no new folder
    let count = || fs::read_dir(j(&dir, DISCARD_DIR)).map(|r| r.count()).unwrap_or(0);
    let before = count();
    reset(&dir, "annotate", true, true).unwrap();
    assert!(!exists(&j(&dir, "annotations.json")) && count() == before, "löschen");
}

#[test]
fn test_estimate_learns() {
    let (_t, dir) = done_run(); // 3000 frames at 30 fps: 100 s of video
    let times = tmp();
    hermetic(&times);
    for f in ["detections.csv", "detect_progress.txt"] {
        touch(j(&dir, f), "");
    }
    touch(j(&dir, "detect_progress.txt"), "1500\n"); // half done
    let st = run_status(&dir).unwrap();
    let det = step_of(&st, "detect");
    assert!(
        !det.learned && det.estimate_s == (30.0 + 4.3 * 100.0) * 0.5 && st.video_s == 100.0,
        "default: {det:?} {}",
        st.video_s
    );
    // detect resumed at 50 % took 60 s for the other 50 s of video: 1.2 s per video second
    finish_step(&dir, "detect", 60.0, 0.5).unwrap();
    touch(j(&dir, "detect_progress.txt"), "0\n");
    let st = run_status(&dir).unwrap();
    let det = step_of(&st, "detect");
    assert!(
        det.learned && det.estimate_s >= 119.0 && det.estimate_s <= 121.0,
        "learned: {det:?}"
    );
    // the next measurement moves the factor half way
    finish_step(&dir, "detect", 200.0, 0.0).unwrap(); // 2.0
    let st = run_status(&dir).unwrap();
    let det = step_of(&st, "detect");
    assert!(
        det.estimate_s >= 159.0 && det.estimate_s <= 161.0 && det.took_s == 200.0,
        "ewma: {det:?}"
    );
    assert!(st.remaining_s >= det.estimate_s, "remaining {}", st.remaining_s);
}

// Every step carries its explanation for the viewer's tooltip.
#[test]
fn every_step_explained() {
    let (_t, dir) = done_run();
    let times = tmp();
    hermetic(&times);
    let st = run_status(&dir).unwrap();
    for s in &st.steps {
        assert!(!s.about.is_empty(), "step {} ({}) without explanation", s.name, s.label);
    }
    assert_eq!(ABOUT.len(), st.steps.len(), "explanations per step");
}

#[test]
fn records_round_trip_like_go() {
    // steps.json written by Go: time with offset and nanoseconds, inputs map
    let t = tmp();
    let dir = path(&t);
    let go = "{\n  \"solve\": {\n    \"done_at\": \"2026-12-16T10:11:12.5+01:00\",\n    \"seconds\": 1.25,\n    \"inputs\": {\n      \"keyframes.json\": \"-\"\n    }\n  },\n  \"x\": {\n    \"done_at\": \"2026-12-16T09:00:00Z\",\n    \"inputs\": null\n  }\n}\n";
    fs::write(j(&dir, STEPS_FILE), go).unwrap();
    let m = graph::load_records(&dir);
    graph::save_records(&dir, &m).unwrap();
    assert_eq!(fs::read_to_string(j(&dir, STEPS_FILE)).unwrap(), go);
}

/// A hall with a scoreboard that was never marked: with a report the analysis asks for the board
/// (in the measuring screen) instead of skipping goals and scenes; "keine" skips them.
#[test]
fn test_scoreboard_not_set_asks() {
    let (_t, dir) = done_run();
    for f in ["scoreboard.json", "scoreboard.csv", "goals.json", "scenes.json"] {
        fs::remove_file(j(&dir, f)).unwrap();
    }
    let st = run_status(&dir).unwrap();
    let next = st.next.as_ref().unwrap();
    assert!(
        st.state == "eingabe" && st.label == "Anzeigetafel setzen" && next.name == "scoreboard" && next.kind == WINDOW,
        "{st:?}"
    );
    assert!(!next.skip && !next.hint.is_empty() && !next.why.is_empty(), "{next:?}");
    let g = step_of(&st, "goals");
    assert!(g.skip && g.why == "wartet auf die Anzeigetafel", "{g:?}");
    // asked for with the hand input at the start, before the long steps
    let pos = |st: &Status, n: &str| st.steps.iter().position(|s| s.name == n).unwrap();
    assert!(pos(&st, "solve") < pos(&st, "scoreboard") && pos(&st, "scoreboard") < pos(&st, "teams"), "{st:?}");
    // a fresh game: the board right after the camera, before the long steps
    for f in ["poses.csv", "detections.csv", "tracks.csv", "ball.csv"] {
        fs::remove_file(j(&dir, f)).unwrap();
    }
    let st = run_status(&dir).unwrap();
    assert_eq!(st.next.as_ref().map(|n| n.name.as_str()), Some("scoreboard"), "{st:?}");

    // set: reading the board is an ordinary step again
    touch(j(&dir, "scoreboard.json"), "{}");
    let st = run_status(&dir).unwrap();
    assert!(step_of(&st, "scoreboard").kind == AUTO && st.state == "offen", "{st:?}");
    assert!(!step_of(&st, "goals").skip);
    // read after the long steps
    assert_eq!(st.next.as_ref().map(|n| n.name.as_str()), Some("track"), "{st:?}");
    assert!(pos(&st, "ball") < pos(&st, "scoreboard"), "{st:?}");

    // no board in the hall: skipped, the rest goes on
    fs::remove_file(j(&dir, "scoreboard.json")).unwrap();
    let mut m: serde_json::Value = serde_json::from_slice(&fs::read(j(&dir, "match.json")).unwrap()).unwrap();
    m["scoreboard"] = "keine".into();
    touch(j(&dir, "match.json"), &m.to_string());
    let st = run_status(&dir).unwrap();
    assert!(step_of(&st, "scoreboard").skip && step_of(&st, "goals").skip, "{st:?}");
    assert_eq!(st.next.as_ref().map(|n| n.name.as_str()), Some("track"), "{st:?}");
}

// Torecken is optional: on while its result exists (older games), off moves the result away
// and the scenes become stale, on again lets it run with the analysis.
#[test]
fn test_optional_corners() {
    let (_t, dir) = done_run();
    for s in GRAPH {
        record_run_step(&dir, s.name).unwrap();
    }
    let st = run_status(&dir).unwrap();
    let co = step_of(&st, "corners");
    assert!(co.optional && co.done && !co.skip && st.state == "fertig", "{co:?}");

    std::thread::sleep(Duration::from_millis(10));
    set_optional(&dir, "corners", false).unwrap();
    assert!(!Path::new(&j(&dir, "corners.json")).exists());
    let st = run_status(&dir).unwrap();
    let co = step_of(&st, "corners");
    assert!(co.skip && !co.done && co.why.contains("optional"), "{co:?}");
    assert!(step_of(&st, "scenes").stale, "Szenen ohne Ecken neu rechnen");
    record_run_step(&dir, "scenes").unwrap();
    assert_eq!(run_status(&dir).unwrap().state, "fertig");

    set_optional(&dir, "corners", true).unwrap();
    let st = run_status(&dir).unwrap();
    let co = step_of(&st, "corners");
    assert!(
        !co.skip && !co.done && st.next.as_ref().unwrap().name == "corners",
        "{co:?}"
    );
    assert!(set_optional(&dir, "goals", false).is_err());
}

/// change videoanalyse-name: the folder of the videos moves, the paths follow, no step goes stale.
#[test]
fn relocate_keeps_steps_done() {
    for with_parts in [false, true] {
        let (t, dir) = done_run();
        let vdir = path(&t[1]);
        if with_parts {
            // a run made of parts: run.json names parts.ffconcat, which names the files
            touch(j(&dir, "parts.ffconcat"), &format!("ffconcat version 1.0\nfile '{vdir}/spiel.mp4'\ninpoint 0\nduration 100\n# frames 3000\n"));
            let mut v: serde_json::Value = serde_json::from_str(&fs::read_to_string(j(&dir, "run.json")).unwrap()).unwrap();
            v["video"]["path"] = serde_json::Value::String(j(&dir, "parts.ffconcat"));
            fs::write(j(&dir, "run.json"), serde_json::to_string_pretty(&v).unwrap()).unwrap();
        }
        for s in GRAPH {
            record_run_step(&dir, s.name).unwrap();
        }
        assert_eq!(run_status(&dir).unwrap().state, "fertig");
        let moved = format!("{vdir}-neu");
        fs::rename(&vdir, &moved).unwrap();
        std::thread::sleep(Duration::from_millis(10));
        let folder = path(&t[0]);
        let r = relocate(std::slice::from_ref(&folder), &vdir, &moved).unwrap();
        assert_eq!(r.runs, vec![dir.clone()], "parts {with_parts}");
        let st = run_status(&dir).unwrap();
        assert_eq!(st.state, "fertig", "parts {with_parts}: {} {:?}", st.label, st.next);
        let text = fs::read_to_string(j(&dir, if with_parts { "parts.ffconcat" } else { "run.json" })).unwrap();
        assert!(text.contains(&format!("{moved}/spiel.mp4")) && !text.contains(&format!("{vdir}/")), "{text}");
        // a second run changes nothing
        assert_eq!(relocate(&[folder], &vdir, &moved).unwrap(), Relocated::default());
        fs::rename(&moved, &vdir).unwrap();
    }
}
