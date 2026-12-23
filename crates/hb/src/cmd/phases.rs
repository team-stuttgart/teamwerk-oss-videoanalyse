use std::collections::BTreeMap;

use anyhow::Result;

use crate::{Command, new_flags, parse};

pub fn register(m: &mut BTreeMap<&'static str, Command>) {
    m.insert("phases", Command { help: "Angriffsphasen je Team und Pausen aus Spielerwegen und Spieluhr (phases.json)", run });
}

fn run(args: &[String]) -> Result<()> {
    let mut fs = new_flags("phases");
    parse(&mut fs, args, 0, "")?;
    hb_phases::run(&fs.get_string("run"), &hb_phases::default_config()).map(|_| ())
}
