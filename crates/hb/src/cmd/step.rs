use std::collections::BTreeMap;
use std::time::Instant;

use anyhow::{Result, anyhow};
use hb_usererr::user_err;

use crate::{Command, new_flags, parse};

pub fn register(m: &mut BTreeMap<&'static str, Command>) {
    m.insert("step", Command { help: "Einen Analyseschritt ausführen und den Stand seiner Eingaben merken", run });
}

fn run(args: &[String]) -> Result<()> {
    let mut fs = new_flags("step");
    fs.bool("mark", false, "nur den Stand merken (Schritt wurde im Viewer erledigt)");
    fs.bool("on", false, "optionalen Schritt einschalten (läuft dann mit der Analyse)");
    fs.bool("off", false, "optionalen Schritt ausschalten (sein Ergebnis wandert nach verworfen/)");
    let pos = parse(&mut fs, args, 1, "<schritt>")?;
    let run_dir = fs.get_string("run");
    let name = &pos[0];
    if fs.get_bool("mark") {
        return hb_library::mark_run_step(&run_dir, name);
    }
    if fs.get_bool("on") || fs.get_bool("off") {
        if !hb_library::OPTIONAL.contains(&name.as_str()) {
            return Err(user_err!("step: {} ist kein optionaler Schritt", hb_gocompat::quote(name)));
        }
        return hb_library::set_optional(&run_dir, name, fs.get_bool("on"));
    }
    let st = hb_library::run_status(&run_dir)?;
    let Some(step) = st.steps.iter().rev().find(|s| s.name == *name) else {
        return Err(user_err!("step: unbekannter Schritt {}", hb_gocompat::quote(name)));
    };
    if step.skip {
        return Err(user_err!("step: {} übersprungen ({})", step.label, step.why));
    }
    if step.kind != hb_library::AUTO || step.args.is_empty() {
        return Err(user_err!("step: {} ist Handarbeit; nach dem Erledigen mit --mark merken", step.label));
    }
    let cmds = crate::commands();
    let Some(cmd) = cmds.get(step.args[0].as_str()) else {
        return Err(anyhow!("step: kein Befehl {}", hb_gocompat::quote(&step.args[0])));
    };
    if name == "track" && std::env::var("HB_PIPELINE").map_or(true, |v| v != "0") {
        let det = st.steps.iter().find(|s| s.name == "detect");
        // detect as `hb step detect` would run it, not begun yet (nothing to continue)
        if let Some(det) = det
            && det.kind == hb_library::AUTO
            && !det.skip
            && det.progress == 0.0
            && det.args == ["detect", "--run", run_dir.as_str()]
        {
            return track_and_detect(&run_dir, step.progress);
        }
    }
    let t0 = Instant::now();
    (cmd.run)(&step.args[1..])?;
    hb_library::finish_step(&run_dir, name, t0.elapsed().as_secs_f64(), step.progress)
}

/// `hb step track` with detect next: both at once. Tracking runs on the CPU, the detector
/// mostly on the GPU; detect takes each frame's pose as soon as it is final (5 s of video
/// after it) instead of reading poses.csv afterwards. Same files as one step after the
/// other. HB_PIPELINE=0: one after the other.
fn track_and_detect(run_dir: &str, progress: f64) -> Result<()> {
    let t0 = Instant::now();
    let (tx, rx) = std::sync::mpsc::channel();
    let (res_t, res_d, secs_t) = std::thread::scope(|sc| {
        let det = sc.spawn(|| {
            let r = hb_detect::run_feed(run_dir, &hb_detect::default_config(), rx);
            (r, t0.elapsed().as_secs_f64())
        });
        let res_t = hb_tracker::run_feed(run_dir, hb_track::default_config(), Some(tx)).map(|_| ());
        let secs_t = t0.elapsed().as_secs_f64();
        let res_d = det.join().unwrap_or_else(|_| (Err(anyhow!("detect abgestürzt")), 0.0));
        (res_t, res_d, secs_t)
    });
    // the tracking's error first: detect then lacked poses
    res_t?;
    hb_library::finish_step(run_dir, "track", secs_t, progress)?;
    let (res_d, secs_d) = res_d;
    res_d?;
    // detect's own share: the time after the tracking (its estimate learns what it adds)
    hb_library::finish_step(run_dir, "detect", (secs_d - secs_t).max(0.0), 0.0)
}
