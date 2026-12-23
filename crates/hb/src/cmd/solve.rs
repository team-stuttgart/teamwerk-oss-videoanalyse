use std::collections::BTreeMap;

use anyhow::Result;

use crate::{Command, new_flags, parse};

pub fn register(m: &mut BTreeMap<&'static str, Command>) {
    m.insert("solve", Command { help: "Kameramodell schätzen, Genauigkeitsbericht", run });
}

fn run(args: &[String]) -> Result<()> {
    let mut fs = new_flags("solve");
    fs.bool("fix-k2", false, "Verzeichnung k2 auf 0 festhalten");
    parse(&mut fs, args, 0, "")?;
    hb_solve::run(&fs.get_string("run"), fs.get_bool("fix-k2"))?;
    Ok(())
}
