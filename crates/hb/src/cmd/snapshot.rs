use std::collections::BTreeMap;

use anyhow::Result;

use crate::{Command, new_flags, parse};

pub fn register(m: &mut BTreeMap<&'static str, Command>) {
    m.insert("snapshot", Command { help: "Overlay-Einzelbilder exportieren", run });
}

fn run(args: &[String]) -> Result<()> {
    let mut fs = new_flags("snapshot");
    fs.floats("at", "Zeitstempel in Sekunden (mehrfach)");
    fs.ints("frame", "Frame-Nummer (mehrfach)");
    parse(&mut fs, args, 0, "")?;
    hb_overlay::run_snapshot(&fs.get_string("run"), &fs.get_floats("at"), &fs.get_ints("frame"))?;
    Ok(())
}
