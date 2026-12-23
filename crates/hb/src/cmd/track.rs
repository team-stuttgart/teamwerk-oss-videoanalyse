use std::collections::BTreeMap;

use anyhow::Result;

use crate::{Command, new_flags, parse};

pub fn register(m: &mut BTreeMap<&'static str, Command>) {
    m.insert("track", Command { help: "Ausrichtung pro Frame bestimmen (poses.csv)", run });
}

fn run(args: &[String]) -> Result<()> {
    let mut fs = new_flags("track");
    parse(&mut fs, args, 0, "")?;
    hb_tracker::run(&fs.get_string("run"), hb_track::default_config())?;
    Ok(())
}
