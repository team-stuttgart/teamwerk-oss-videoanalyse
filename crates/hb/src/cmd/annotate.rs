use std::collections::BTreeMap;

use anyhow::Result;

use crate::{Command, new_flags, parse};

pub fn register(m: &mut BTreeMap<&'static str, Command>) {
    m.insert("annotate", Command { help: "Feldpunkte in den Schlüsselbildern zuordnen", run });
}

fn run(args: &[String]) -> Result<()> {
    let mut fs = new_flags("annotate");
    parse(&mut fs, args, 0, "")?;
    hb_annotate::run(&fs.get_string("run"))
}
