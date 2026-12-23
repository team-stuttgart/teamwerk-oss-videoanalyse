use std::collections::BTreeMap;

use anyhow::Result;

use crate::{Command, new_flags, parse};

pub fn register(m: &mut BTreeMap<&'static str, Command>) {
    m.insert("ball", Command { help: "Ball verfolgen: Flüge und 3D-Bahnen (ball.csv, flights.json)", run });
}

fn run(args: &[String]) -> Result<()> {
    let mut fs = new_flags("ball");
    parse(&mut fs, args, 0, "")?;
    hb_ballcmd::run(&fs.get_string("run"))?;
    Ok(())
}
