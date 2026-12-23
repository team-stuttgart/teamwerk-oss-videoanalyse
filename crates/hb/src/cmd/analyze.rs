//! `hb analyze`: the whole chain with the time of every step (port of cmd/hb/analyze.go).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::Result;

use crate::cmd::ballsam3::{detect_flags, use_detect};
use crate::{Command, new_flags, parse};

pub fn register(m: &mut BTreeMap<&'static str, Command>) {
    m.insert("analyze", Command { help: "Gesamte Analyse mit Laufzeit je Schritt (timings.json)", run });
}

fn run(args: &[String]) -> Result<()> {
    let mut fs = new_flags("analyze");
    fs.string(
        "skip",
        "",
        "Schritte überspringen, kommagetrennt (detect, players, ball-sam3, possession, goals, phases, scenes, stats, tracking-video)",
    );
    let mut ball = hb_possession::default_ball_config();
    fs.int("ball-step", ball.step, "SAM 3.1: jeden n-ten Frame prüfen");
    detect_flags(&mut fs);
    parse(&mut fs, args, 0, "")?;
    ball.step = fs.get_int("ball-step");
    use_detect(&fs, &mut ball)?;
    run_analyze(&fs.get_string("run"), &fs.get_string("skip"), ball)
}

fn run_analyze(run_dir: &str, skip: &str, ball: hb_possession::BallConfig) -> Result<()> {
    let run = hb_rundir::load(run_dir)?;
    let skipped: BTreeSet<String> =
        skip.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
    let exists = |name: &str| Path::new(&hb_gocompat::join_path(run_dir, name)).exists();
    let video_s = match run.end_s {
        Some(e) => e - run.start(),
        None => run.video.frame_count as f64 / run.video.fps - run.start(),
    };
    fn mk<'a>(skipped: &BTreeSet<String>, name: &str, f: Box<dyn FnMut() -> Result<()> + 'a>) -> hb_analyze::Step<'a> {
        hb_analyze::Step { name: name.to_string(), run: f, skip: skipped.contains(name), why: "--skip".to_string() }
    }
    let step = |name: &str, f| mk(&skipped, name, f);
    // Without the SAM 3.1 helper (only in the Apple Silicon file, `make m2`) and without an
    // ai-connector the ball step cannot run; the rest still can (beyond Go, which stopped).
    let no_sam3 = ball.detect.is_none() && !hb_sam3::helper().is_ok_and(|p| p.exists());
    let mut steps = vec![
        step("detect", Box::new(|| hb_detect::run(run_dir, None, None, &hb_detect::default_config()))),
        step("players", Box::new(|| hb_players::run(run_dir, &hb_players::default_config()).map(|_| ()))),
        step("ball-sam3", Box::new(|| hb_possession::run_ball(run_dir, &ball))),
        step("possession", Box::new(|| hb_possession::run_possession(run_dir, 0.2))),
        step("goals", Box::new(|| hb_goalscmd::run(run_dir, hb_infer::AUTO).map(|_| ()))),
        step("phases", Box::new(|| hb_phases::run(run_dir, &hb_phases::default_config()).map(|_| ()))),
        step("scenes", Box::new(|| hb_scenes::run(run_dir).map(|_| ()))),
        step("stats", Box::new(|| hb_stats::run(run_dir))),
        step("tracking-video", Box::new(|| hb_trackviz::run(run_dir, None, None, &[]))),
    ];
    if no_sam3 && !steps[2].skip {
        steps[2].skip = true;
        steps[2].why = "kein SAM-3.1-Helfer (nur in der Apple-Silicon-Datei, make m2)".to_string();
        if !exists(hb_possession::BALL_SAM3_CSV) {
            steps[3].skip = true;
            steps[3].why = format!("kein {}", hb_possession::BALL_SAM3_CSV);
        }
    }
    if !exists("scoreboard.csv") || !exists("events.csv") {
        for i in [4, 6] {
            // goals, scenes (phases runs without them)
            steps[i].skip = true;
            steps[i].why = "keine Anzeigetafel/kein Spielbericht im Run".to_string();
        }
    }
    let (_, res) = hb_analyze::run(run_dir, video_s, &machine_name(), steps);
    res
}

/// CPU name as `sysctl -n machdep.cpu.brand_string` reports it ("?" elsewhere).
fn machine_name() -> String {
    match std::process::Command::new("sysctl").args(["-n", "machdep.cpu.brand_string"]).output() {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).trim().to_string(),
        _ => "?".to_string(),
    }
}
