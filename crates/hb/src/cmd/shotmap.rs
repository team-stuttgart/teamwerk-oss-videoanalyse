use std::collections::BTreeMap;

use anyhow::Result;

use crate::{Command, new_flags, parse};

pub fn register(m: &mut BTreeMap<&'static str, Command>) {
    m.insert("shotmap", Command { help: "Wurfkarte als Bild (RUN/shotmap.png)", run });
}

fn run(args: &[String]) -> Result<()> {
    let mut fs = new_flags("shotmap");
    parse(&mut fs, args, 0, "")?;
    hb_analysis::run_shotmap(&fs.get_string("run"))?;
    Ok(())
}
