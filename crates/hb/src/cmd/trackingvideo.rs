use std::collections::BTreeMap;

use anyhow::Result;

use crate::{Command, new_flags, parse};

pub fn register(m: &mut BTreeMap<&'static str, Command>) {
    m.insert(
        "tracking-video",
        Command { help: "Video mit Wegen, Nummern, Ball und Feldskizze (tracking.mp4)", run },
    );
}

fn run(args: &[String]) -> Result<()> {
    let mut fs = new_flags("tracking-video");
    fs.opt_float("start", "Start in Sekunden");
    fs.opt_float("end", "Ende in Sekunden");
    fs.ints("frame", "nur diese Frames als Bild (mehrfach)");
    parse(&mut fs, args, 0, "")?;
    hb_trackviz::run(
        &fs.get_string("run"),
        fs.get_opt_float("start"),
        fs.get_opt_float("end"),
        &fs.get_ints("frame"),
    )
}
