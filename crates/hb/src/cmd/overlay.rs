use std::collections::BTreeMap;

use anyhow::Result;

use crate::{Command, new_flags, parse};

pub fn register(m: &mut BTreeMap<&'static str, Command>) {
    m.insert("overlay", Command { help: "Prüfvideo mit Feldlinien rendern", run });
}

fn run(args: &[String]) -> Result<()> {
    let mut fs = new_flags("overlay");
    fs.opt_float("start", "Start in Sekunden");
    fs.opt_float("end", "Ende in Sekunden");
    fs.string("output", "", "Ausgabedatei (Standard: RUN/overlay.mp4)");
    parse(&mut fs, args, 0, "")?;
    hb_overlay::run_overlay(
        &fs.get_string("run"),
        fs.get_opt_float("start"),
        fs.get_opt_float("end"),
        &fs.get_string("output"),
    )?;
    Ok(())
}
