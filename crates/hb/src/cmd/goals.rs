use std::collections::BTreeMap;

use anyhow::Result;

use crate::{Command, new_flags, parse};

pub fn register(m: &mut BTreeMap<&'static str, Command>) {
    m.insert("goals", Command { help: "Tore im Video finden, Torschützen bestimmen und mit dem Bericht abgleichen (goals.json)", run });
}

fn run(args: &[String]) -> Result<()> {
    let mut fs = new_flags("goals");
    fs.string("backend", hb_infer::AUTO, &format!("Inferenz: {}", hb_infer::BACKENDS.join(", ")));
    parse(&mut fs, args, 0, "")?;
    hb_goalscmd::run(&fs.get_string("run"), &fs.get_string("backend"))?;
    Ok(())
}
