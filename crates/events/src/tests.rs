use super::*;

struct Row {
    seq: i64,
    clock: &'static str,
    gt: &'static str,
    kind: &'static str,
    side: &'static str,
    nr: Option<i64>,
    name: &'static str,
    team: &'static str,
    sh: Option<i64>,
    sg: Option<i64>,
}

#[rustfmt::skip]
fn rows() -> Vec<Row> {
    // Invented names only.
    vec![
        Row { seq: 1, clock: "10:00:26", gt: "00:26", kind: "tor", side: "heim", nr: Some(21), name: "Anna Beispiel", team: "Heim A", sh: Some(1), sg: Some(0) },
        Row { seq: 2, clock: "10:00:59", gt: "00:59", kind: "tor", side: "gast", nr: Some(7), name: "Berta Muster", team: "Gast B", sh: Some(1), sg: Some(1) },
        Row { seq: 3, clock: "10:03:10", gt: "02:55", kind: "zeitstrafe", side: "gast", nr: Some(4), name: "Clara Probe", team: "Gast B", sh: None, sg: None },
        Row { seq: 4, clock: "10:04:00", gt: "03:57", kind: "7m_tor", side: "gast", nr: Some(7), name: "Berta Muster", team: "Gast B", sh: Some(1), sg: Some(2) },
        Row { seq: 5, clock: "10:05:00", gt: "04:30", kind: "auszeit", side: "heim", nr: None, name: "", team: "Heim A", sh: None, sg: None },
    ]
}

fn opt(p: Option<i64>) -> String {
    p.map(|v| v.to_string()).unwrap_or_default()
}

fn write_match(dir: &Path, rs: &[Row]) {
    fs::write(
        dir.join("match.json"),
        r#"{"home": "Heim A", "guest": "Gast B", "half_minutes": 25}"#,
    )
    .unwrap();
    let mut w = hb_gocompat::csv::Writer::new(fs::File::create(dir.join("events.csv")).unwrap());
    w.write(COLUMNS).unwrap();
    for r in rs {
        let gs = parse_game_time(r.gt).unwrap();
        w.write(&[
            r.seq.to_string(),
            r.clock.into(),
            r.gt.into(),
            gs.to_string(),
            r.kind.into(),
            r.side.into(),
            opt(r.nr),
            r.name.into(),
            r.team.into(),
            opt(r.sh),
            opt(r.sg),
        ])
        .unwrap();
    }
    w.flush().unwrap();
}

#[test]
fn load_match_ok() {
    let d = tempfile::tempdir().unwrap();
    write_match(d.path(), &rows());
    let m = load_match(d.path()).unwrap();
    let seqs: Vec<i64> = m.events.iter().map(|e| e.seq).collect();
    assert!(seqs.len() == 5 && seqs[0] == 1 && seqs[4] == 5, "seqs {seqs:?}");
    let g = m.goals();
    assert!(
        g.len() == 3 && g[0].score() == "1:0" && g[1].score() == "1:1" && g[2].score() == "1:2",
        "goals {g:?}"
    );
    assert!(g[2].kind == "7m_tor" && g[2].game_second == 237, "goal 3 {:?}", g[2]);
    assert_eq!(m.score_before(4), (1, 1));
    assert!(m.half_minutes == 25 && m.home == "Heim A", "meta {m:?}");
}

#[test]
fn inconsistent_score_is_rejected() {
    let d = tempfile::tempdir().unwrap();
    let mut rs = rows();
    rs[3] = Row {
        seq: 4,
        clock: "10:04:00",
        gt: "03:57",
        kind: "7m_tor",
        side: "gast",
        nr: Some(7),
        name: "Berta Muster",
        team: "Gast B",
        sh: Some(2),
        sg: Some(1),
    };
    write_match(d.path(), &rs);
    let err = load_match(d.path()).unwrap_err();
    let re = regex::Regex::new(r"Ereignis 4 \(Spielzeit 03:57\).*2:1 statt erwartet 1:2").unwrap();
    assert!(re.is_match(&err.to_string()), "err = {err}");
    assert!(hb_usererr::is(&err));
}

#[test]
fn parse_game_time_cases() {
    for (s, want) in [("6:32", 392), ("632", 392), ("1205", 725), ("06:32", 392)] {
        assert_eq!(parse_game_time(s).unwrap(), want, "{s}");
    }
    for s in ["6:75", "12", "ab3", ""] {
        assert!(parse_game_time(s).is_err(), "{s} accepted");
    }
}

/// Golden cross-check against the Go implementation on the Leonberg fixture (numbers only;
/// golden dumped by a throwaway Go test into testdata/local, not in git).
#[test]
fn golden_leonberg() {
    let (Some(run), Some(go)) = (
        hb_testutil::fixture_run(),
        hb_testutil::golden(env!("CARGO_MANIFEST_DIR"), "local/leonberg_events.json"),
    ) else {
        eprintln!("fixture or golden missing, skipped");
        return;
    };
    let m = load_match(&run).unwrap();
    let rust = golden_dump(&m);
    hb_testutil::assert_matches_go("events", &go, &rust);
}

#[derive(serde::Serialize)]
struct GEvent {
    seq: i64,
    game_second: i64,
    game_time: String,
    kind: String,
    side: String,
    number: String,
    score: String,
    goal: bool,
}

#[derive(serde::Serialize)]
struct GMatch {
    half_minutes: i64,
    events: Vec<GEvent>,
    score_before: Vec<[i64; 2]>,
}

pub(crate) fn golden_dump(m: &Match) -> String {
    let g = GMatch {
        half_minutes: m.half_minutes,
        events: m
            .events
            .iter()
            .map(|e| GEvent {
                seq: e.seq,
                game_second: e.game_second,
                game_time: e.game_time(),
                kind: e.kind.clone(),
                side: e.side.clone(),
                number: e.number_str(),
                score: e.score(),
                goal: e.is_goal(),
            })
            .collect(),
        score_before: m
            .events
            .iter()
            .map(|e| {
                let (h, g) = m.score_before(e.seq);
                [h, g]
            })
            .collect(),
    };
    String::from_utf8(hb_gocompat::json_marshal_indent(&g, " ").unwrap()).unwrap()
}
