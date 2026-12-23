use std::collections::BTreeMap;

use anyhow::Result;

use crate::{Command, new_flags, parse};

pub fn register(m: &mut BTreeMap<&'static str, Command>) {
    m.insert(
        "analysis-video",
        Command { help: "Video mit Spielstand und eingeblendeten Würfen rendern", run },
    );
}

fn run(args: &[String]) -> Result<()> {
    let mut fs = new_flags("analysis-video");
    fs.opt_float("start", "Start in Sekunden");
    fs.opt_float("end", "Ende in Sekunden");
    fs.string("output", "", "Ausgabedatei (Standard: RUN/analysis.mp4)");
    parse(&mut fs, args, 0, "")?;
    hb_analysis::run_analysis_video(
        &fs.get_string("run"),
        fs.get_opt_float("start"),
        fs.get_opt_float("end"),
        &fs.get_string("output"),
    )?;
    Ok(())
}
