use std::collections::BTreeMap;

use anyhow::Result;

use crate::{Command, new_flags, parse};

pub fn register(m: &mut BTreeMap<&'static str, Command>) {
    m.insert("scenes", Command { help: "Szenenliste aus Spielbericht, Anzeigetafel und Torsuche (scenes.json)", run });
}

fn run(args: &[String]) -> Result<()> {
    let mut fs = new_flags("scenes");
    parse(&mut fs, args, 0, "")?;
    hb_scenes::run(&fs.get_string("run")).map(|_| ())
}
