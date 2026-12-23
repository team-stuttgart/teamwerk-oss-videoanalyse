use std::collections::BTreeMap;

use anyhow::Result;

use crate::{Command, new_flags, parse};

pub fn register(m: &mut BTreeMap<&'static str, Command>) {
    m.insert("possession", Command { help: "Ballbesitz je Zeitpunkt aus Ballfunden und Spielerwegen (possession.csv)", run });
}

fn run(args: &[String]) -> Result<()> {
    let mut fs = new_flags("possession");
    fs.float("step", 0.2, "Abstand der Zeitpunkte in Sekunden");
    parse(&mut fs, args, 0, "")?;
    hb_possession::run_possession(&fs.get_string("run"), fs.get_float("step"))
}
