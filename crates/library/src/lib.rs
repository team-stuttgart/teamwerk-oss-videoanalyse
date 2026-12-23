//! Package library manages the games of TeamWERK-VideoAnalyse (change game-library): every game is a run
//! directory. The state of the analysis comes only from the files in the run, so an aborted
//! analysis continues at the first open step without any state of its own.
//! Port of internal/library.

use std::fs;

use anyhow::Result;
use serde::Serialize;

use hb_gocompat::join_path;
use hb_rundir::Run;

pub mod analysis;
mod estimate;
mod games;
pub mod gotime;
mod graph;
mod optional;
mod relocate;

pub use estimate::{Learned, estimate, finish_step, video_seconds};
pub use games::{
    Game, NewGame, PartsProber, Prober, abs_path, create, describe, list, set_video, set_video_part, set_video_parts, slug,
    valid_date,
};
pub use graph::{
    DISCARD_DIR, Discard, GRAPH, Node, Record, RunFile, STEPS_FILE, discarded_bytes, keep_steps_fresh, node, plan_reset,
    record_step, reset, successors,
};
pub use optional::{OPTIONAL, OPTIONS_FILE, set_optional};
pub use relocate::{Relocated, move_prefix, relocate, relocate_run};

/// Step kinds: Auto runs as `hb` without input; Window opens an `hb` window and waits for it;
/// File needs a file filled in by hand (the viewer opens it and continues afterwards).
pub const AUTO: &str = "auto";
pub const WINDOW: &str = "fenster";
pub const FILE: &str = "datei";

/// Step is one step of the analysis.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Step {
    /// hb command
    pub name: String,
    /// for the user
    pub label: String,
    pub kind: String,
    /// arguments after `hb` (none for hand steps)
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
    pub done: bool,
    /// done, but inputs changed since (why says which)
    #[serde(skip_serializing_if = "hb_gocompat::is_false")]
    pub stale: bool,
    /// not possible in this run (why)
    #[serde(skip_serializing_if = "hb_gocompat::is_false")]
    pub skip: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub why: String,
    /// 0..1 while partly done (detect)
    #[serde(skip_serializing_if = "hb_gocompat::is_zero_f64")]
    pub progress: f64,
    /// files to show for a File step
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub open: Vec<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub hint: String,
    /// what the step does, for the user (tooltip)
    #[serde(skip_serializing_if = "String::is_empty")]
    pub about: String,
    // run time: estimate of what is still to do (s), whether it was learned on this machine,
    // and how long the last run took
    #[serde(skip_serializing_if = "hb_gocompat::is_zero_f64")]
    pub estimate_s: f64,
    #[serde(skip_serializing_if = "hb_gocompat::is_false")]
    pub learned: bool,
    #[serde(skip_serializing_if = "hb_gocompat::is_zero_f64")]
    pub took_s: f64,
    /// runs only when switched on (`hb step <name> --on`); off: skip
    #[serde(skip_serializing_if = "hb_gocompat::is_false")]
    pub optional: bool,
    /// the run the step belongs to when it is not the game's own: a camera segment
    /// `cam<k>/` (change video-parts)
    #[serde(skip_serializing_if = "String::is_empty")]
    pub run: String,
}

/// Status is the state of a game.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Status {
    /// video_fehlt | offen | eingabe | veraltet | fertig
    pub state: String,
    /// short text for the list
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<Step>,
    pub steps: Vec<Step>,
    /// estimated seconds for all steps still to do (without hand work) and the video range
    #[serde(skip_serializing_if = "hb_gocompat::is_zero_f64")]
    pub remaining_s: f64,
    #[serde(skip_serializing_if = "hb_gocompat::is_zero_f64")]
    pub video_s: f64,
}

/// os.Stat succeeds (any kind of file, symlinks followed).
pub(crate) fn exists(p: &str) -> bool {
    fs::metadata(p).is_ok()
}

/// ABOUT explains each step for the user (the viewer shows it as a tooltip).
pub const ABOUT: &[(&str, &str)] = &[
    (
        "keyframes",
        "Sucht im Video Bilder, die zusammen die ganze Halle zeigen, setzt sie zu einem Panorama \
         zusammen und bestimmt, wie weit die Kamera zwischen ihnen geschwenkt ist. Auf diesen \
         Schlüsselbildern wird danach das Spielfeld vermessen.",
    ),
    (
        "annotate",
        "Du zeigst auf den Schlüsselbildern, wo bekannte Punkte des Spielfelds liegen (Ecken, \
         Torpfosten, Linien). Die VideoAnalyse schlägt die meisten vor, du bestätigst oder korrigierst sie.",
    ),
    (
        "solve",
        "Berechnet aus den vermessenen Punkten die Kamera: wo sie steht, wie hoch, Brennweite und \
         Linsenverzeichnung. Damit lässt sich jeder Bildpunkt auf eine Stelle im Spielfeld umrechnen.",
    ),
    (
        "teams",
        "Teilt die Personen nach Trikot- und Hosenfarbe und Aussehen in Gruppen; du ordnest jeder \
         Gruppe eine Rolle zu: Heim, Gast, Torwart, Schiri oder Verwerfen (Bank, Kampfgericht, Zuschauer).",
    ),
    (
        "track",
        "Bestimmt für jedes Bild des Videos, wohin die Kamera schaut (Schwenk, Neigung, Drehung). \
         Von Bild zu Bild geschätzt und immer wieder an den Schlüsselbildern ausgerichtet, damit sich kein \
         Fehler aufsummiert.",
    ),
    (
        "detect",
        "Findet in jedem Bild die Personen und den Ball, misst Trikot- und Hosenfarbe, das Aussehen \
         jeder Person und den Rückenausschnitt für die Nummer. Der längste Schritt.",
    ),
    (
        "players",
        "Verfolgt jede Person über das Spiel, gibt ihr die Rolle ihrer Farbgruppe und liest die \
         Rückennummern; eine sicher gelesene Nummer gilt für den ganzen Weg des Spielers bis zum Wechsel.",
    ),
    (
        "ball",
        "Verfolgt den Ball über das Spiel: Flüge und ihre Bahnen im Raum.",
    ),
    (
        "scoreboard",
        "Liest Spielzeit und Spielstand von der Anzeigetafel in der Halle.",
    ),
    (
        "goals",
        "Findet die Tore im Video, bestimmt die Torschützen und gleicht sie mit dem Spielbericht ab.",
    ),
    (
        "corners",
        "Optional (dauert lange): sucht den Ball um jedes Tor Bild für Bild (SAM 3.1) und \
         schlägt vor, in welche Ecke er ging; im Wurfbild mit 1–9 bestätigen oder ändern.",
    ),
    (
        "phases",
        "Teilt das Spiel in Angriffsphasen je Mannschaft und Pausen, aus den Spielerwegen und \
         der Spieluhr.",
    ),
    (
        "stats",
        "Rechnet die Auswertungen: Laufleistung, Heatmaps, Formationen, Ballbesitz, Pässe.",
    ),
    (
        "scenes",
        "Stellt die Szenenliste zusammen, aus Spielbericht, Anzeigetafel und Torsuche.",
    ),
];

/// A string field of the game's match.json ("" if missing).
fn match_value(dir: &str, key: &str) -> String {
    let Ok(b) = fs::read(join_path(dir, "match.json")) else {
        return String::new();
    };
    let Ok(m) = serde_json::from_slice::<serde_json::Map<String, serde_json::Value>>(&b) else {
        return String::new();
    };
    m.get(key).and_then(|v| v.as_str()).unwrap_or("").to_string()
}

fn step(name: &str, label: &str, kind: &str, args: Vec<String>, done: bool) -> Step {
    Step {
        name: name.into(),
        label: label.into(),
        kind: kind.into(),
        args,
        done,
        ..Default::default()
    }
}

/// RunStatus computes the steps of a run and the next one to do.
pub fn run_status(dir: &str) -> Result<Status> {
    let run = hb_rundir::load(dir)?;
    let p = |n: &str| join_path(dir, n);
    let args = |cmd: &str| -> Vec<String> { vec![cmd.into(), "--run".into(), dir.into()] };
    let mut steps: Vec<Step> = Vec::new();

    let video = run.video.path.clone();
    let mut kf_args: Vec<String> = vec!["keyframes".into(), video.clone(), "--run".into(), dir.into()];
    if let Some(s) = run.start_s {
        kf_args.extend(["--start".into(), hb_gocompat::format_f_shortest(s)]);
    }
    if let Some(e) = run.end_s {
        kf_args.extend(["--end".into(), hb_gocompat::format_f_shortest(e)]);
    }
    steps.push(step(
        "keyframes",
        "Schlüsselbilder",
        AUTO,
        kf_args,
        exists(&p("keyframes.json")),
    ));
    steps.push(step(
        "annotate",
        "Spielfeld vermessen",
        WINDOW,
        args("annotate"),
        exists(&p("calibration.json"))
            || annotations_complete(&p("annotations.json"))
            || (exists(&p("annotations.json")) && has_record(dir, "annotate")),
    ));
    steps.push(step(
        "solve",
        "Kamera berechnen",
        AUTO,
        args("solve"),
        exists(&p("calibration.json")),
    ));
    let has_events = has_events(dir);
    let mut sb = step(
        "scoreboard",
        "Anzeigetafel lesen",
        AUTO,
        args("scoreboard"),
        exists(&p("scoreboard.csv")),
    );
    let no_board = match_value(dir, "scoreboard") == "keine";
    if no_board {
        sb.skip = true;
        sb.why = "keine Anzeigetafel in der Halle".into();
    } else if !exists(&p("scoreboard.json")) && !sb.done {
        if has_events {
            // The hall has a board ("keine" not chosen) but it was never marked: without it the
            // report's goals find no place in the video, so no goal scenes, no shot chart. Ask
            // for it (in the court measuring screen) instead of skipping without a word.
            sb.kind = WINDOW.into();
            sb.label = "Anzeigetafel setzen".into();
            sb.why = "nicht gesetzt – ohne sie keine Tore, Torszenen und Wurfbilder".into();
            sb.hint = "Beim Spielfeld vermessen unter „Anzeigetafel“ die Tafel setzen oder „keine in der Halle“ wählen"
                .into();
        } else {
            sb.skip = true;
            sb.why = "Anzeigetafel nicht gesetzt (beim Spielfeld vermessen)".into();
        }
    }
    // Asked for right after the camera, in the same screen as the field points, so all hand
    // input comes before the long steps; read (`hb scoreboard`) only after them.
    let sb_late = if sb.kind == WINDOW {
        steps.push(sb);
        None
    } else {
        Some(sb)
    };
    // The colour groups right after the calibration: `hb teams` finds the people on the
    // keyframes, so the roles are set at the start and the long steps run unattended. Only
    // `hb players` reads teams.json: changing the roles later makes only it (and what builds
    // on it) stale.
    let teams_done = matches!(hb_teams::load(p("teams.json")), Ok(Some(m)) if m.complete());
    steps.push(Step {
        name: "teams".into(),
        label: "Farbgruppen zuordnen".into(),
        kind: FILE.into(),
        args: args("teams"),
        done: teams_done,
        open: vec![p("teams_samples.jpg"), p("teams_proposal.json"), p("teams.json")],
        hint: "Rollen je Farbgruppe bestätigen (VideoAnalyse) oder `hb teams` ausführen und unter \"roles\" eintragen: \
               heim, gast, tw_heim, tw_gast, schiri oder verwerfen"
            .into(),
        ..Default::default()
    });
    steps.push(step(
        "track",
        "Kamera je Bild",
        AUTO,
        args("track"),
        exists(&p("poses.csv")),
    ));
    let mut det = step("detect", "Personen und Ball erkennen", AUTO, args("detect"), false);
    (det.done, det.progress) = detect_state(&run);
    steps.push(det);
    steps.push(step(
        "players",
        "Spieler und Nummern",
        AUTO,
        args("players"),
        teams_done && exists(&p("tracks.csv")),
    ));
    steps.push(step("ball", "Ballwege", AUTO, args("ball"), exists(&p("ball.csv"))));
    if let Some(sb) = sb_late {
        steps.push(sb);
    }
    let mut g = step("goals", "Tore finden", AUTO, args("goals"), exists(&p("goals.json")));
    if !has_events {
        g.skip = true;
        g.why = "kein Spielverlauf (events.csv)".into();
    } else if no_board {
        g.skip = true;
        g.why = "keine Anzeigetafel in der Halle".into();
    } else if !exists(&p("scoreboard.json")) && !exists(&p("scoreboard.csv")) {
        g.skip = true;
        g.why = "wartet auf die Anzeigetafel".into();
    }
    // after the goals: SAM 3.1 looks at every frame around each goal (or ball.csv only)
    let mut co = step(
        "corners",
        "Torecken schätzen",
        AUTO,
        args("corners"),
        exists(&p("corners.json")),
    );
    co.optional = true;
    if g.skip {
        co.skip = true;
        co.why = g.why.clone();
    } else if !optional::is_on(dir, "corners") {
        co.skip = true;
        co.why = "optional, ausgeschaltet".into();
    }
    steps.push(g);
    steps.push(co);
    steps.push(step(
        "phases",
        "Angriffsphasen",
        AUTO,
        args("phases"),
        exists(&p("phases.json")),
    ));
    // stats before scenes: the scenes read the defence formations of the statistics
    steps.push(step(
        "stats",
        "Statistik",
        AUTO,
        args("stats"),
        exists(&p("stats/players.csv")),
    ));
    let mut sc = step("scenes", "Szenen", AUTO, args("scenes"), exists(&p("scenes.json")));
    if !has_events {
        sc.skip = true;
        sc.why = "kein Spielverlauf (events.csv)".into();
    }
    steps.push(sc);
    for s in steps.iter_mut() {
        s.about = ABOUT
            .iter()
            .find(|(n, _)| *n == s.name)
            .map(|(_, a)| a.to_string())
            .unwrap_or_default();
    }
    graph::mark_stale(dir, &video, &mut steps);
    segment_steps(dir, &mut steps)?;

    let mut st = Status {
        steps,
        ..Default::default()
    };
    estimate::add_estimates(dir, &run, &mut st);
    if video.is_empty() || !exists(&video) {
        st.state = "video_fehlt".into();
        st.label = "Video fehlt".into();
        return Ok(st);
    }
    if let Some(part) = hb_rundir::missing_part(&video) {
        st.state = "video_fehlt".into();
        st.label = format!("Video fehlt: {part}");
        return Ok(st);
    }
    // loaded from TeamWERK: nothing to compute here (the intermediate files stay with whoever
    // analysed the game)
    if analysis::loaded_from_teamwerk(dir) {
        st.state = "fertig".into();
        st.label = "aus TeamWERK".into();
        return Ok(st);
    }
    for s in &st.steps {
        if s.skip || (s.done && !s.stale) {
            continue;
        }
        let (state, label) = if !s.run.is_empty() && (s.name == "annotate" || s.stale) {
            ("eingabe", s.label.clone())
        } else if s.stale && s.name == "annotate" {
            ("eingabe", "Feldpunkte prüfen".to_string())
        } else if s.name == "scoreboard" && s.kind == WINDOW {
            ("eingabe", s.label.clone())
        } else if s.stale {
            ("veraltet", format!("veraltet: {}", s.label))
        } else if s.kind == FILE {
            ("eingabe", s.label.clone())
        } else if s.name == "annotate" {
            ("eingabe", "Kalibrierung offen".to_string())
        } else if s.progress > 0.0 {
            ("offen", format!("{} {} %", s.label, (100.0 * s.progress) as i64))
        } else {
            ("offen", format!("offen: {}", s.label))
        };
        let next = s.clone();
        st.state = state.into();
        st.label = label;
        st.next = Some(next);
        return Ok(st);
    }
    st.state = "fertig".into();
    st.label = "fertig".into();
    Ok(st)
}

/// segment_steps: a game whose camera was moved between video parts (change video-parts)
/// needs field points and a camera for every further camera segment, right after its own:
/// the steps `annotate` and `solve` of the segment's run `cam<k>/`.
fn segment_steps(dir: &str, steps: &mut Vec<Step>) -> Result<()> {
    let Some(segs) = hb_rundir::Segments::load(dir)? else {
        return Ok(());
    };
    let mut at = steps.iter().position(|s| s.name == "solve").map_or(steps.len(), |i| i + 1);
    for s in segs.segments.iter().filter(|s| s.cam > 0) {
        let sub = hb_rundir::cam_dir(dir, s.cam).to_string_lossy().into_owned();
        let n = s.parts.first().copied().unwrap_or(1);
        let Ok(sst) = run_status(&sub) else { continue };
        for mut x in sst.steps.into_iter().filter(|x| x.name == "annotate" || x.name == "solve") {
            x.label = match x.name.as_str() {
                "annotate" => format!("Feldpunkte für Teil {n}"),
                _ => format!("Kamera berechnen (Teil {n})"),
            };
            x.run = sub.clone();
            steps.insert(at, x);
            at += 1;
        }
    }
    Ok(())
}

/// hasRecord: the step was finished and remembered (e.g. the field points confirmed in the viewer).
fn has_record(dir: &str, name: &str) -> bool {
    graph::load_records(dir).contains_key(name)
}

/// clearDetect removes the detect block of run.json (with the detection discarded, detect starts
/// from the beginning).
pub(crate) fn clear_detect(dir: &str) -> Result<()> {
    let mut run = hb_rundir::load(dir)?;
    if run.detect.is_none() {
        return Ok(());
    }
    run.detect = None;
    run.save()
}

/// MarkRunStep remembers a step done by hand in the viewer (`hb step --mark`); unchanged since
/// its last record, it keeps that record.
pub fn mark_run_step(dir: &str, name: &str) -> Result<()> {
    let run = hb_rundir::load(dir)?;
    graph::mark_step(dir, &run.video.path, name)
}

/// RecordRunStep remembers the inputs of a step after it ran (`hb step`).
pub fn record_run_step(dir: &str, name: &str) -> Result<()> {
    let run = hb_rundir::load(dir)?;
    record_step(dir, &run.video.path, name)
}

/// detectState: done when the progress marker reached the end of the range (1 s tolerance).
fn detect_state(run: &Run) -> (bool, f64) {
    if !exists(&run.detections_csv().to_string_lossy()) {
        return (false, 0.0);
    }
    let marker = hb_detections::read_marker(&run.detect_progress());
    if marker < 0 {
        return (false, 0.0);
    }
    let fps = run.video.fps;
    if fps <= 0.0 {
        return (false, 0.0);
    }
    let first = run.start() * fps;
    let mut last = run.video.frame_count as f64;
    if let Some(e) = run.end_s {
        last = e * fps;
    }
    if last <= first {
        return (true, 1.0);
    }
    if marker as f64 >= last - fps {
        return (true, 1.0);
    }
    (false, 0f64.max(0.999f64.min((marker as f64 - first) / (last - first))))
}

/// annotationsComplete: enough confirmed points for the camera and no open proposals.
fn annotations_complete(path: &str) -> bool {
    let Ok(st) = hb_annotations::load(path) else {
        return false;
    };
    if st.items.is_empty() {
        return false;
    }
    let conf = st.confirmed();
    if conf.len() != st.items.len() {
        return false;
    }
    let est: Vec<_> = conf.into_iter().filter(|a| !a.control).collect();
    hb_solve::check_minimum(&est).is_ok()
}

/// hasEvents: events.csv with at least one event.
fn has_events(dir: &str) -> bool {
    let Ok(b) = fs::read(join_path(dir, "events.csv")) else {
        return false;
    };
    String::from_utf8_lossy(&b).trim().matches('\n').count() >= 1
}

/// MarshalIndent is a helper for `hb status --json`.
pub fn marshal_indent<T: ?Sized + Serialize>(v: &T) -> Vec<u8> {
    hb_gocompat::json_marshal_indent(v, "  ").unwrap_or_default()
}

#[cfg(test)]
mod tests;
