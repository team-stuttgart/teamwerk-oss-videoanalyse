use std::collections::BTreeMap;

use anyhow::Result;

use crate::{Command, new_flags, parse};

pub fn register(m: &mut BTreeMap<&'static str, Command>) {
    m.insert("shots", Command { help: "Würfe erfassen: Absprungpunkt und Treffpunkt im Tor je Tor", run });
}

fn run(args: &[String]) -> Result<()> {
    let mut fs = new_flags("shots");
    fs.bool("recompute", false, "Positionen aus gespeicherten Klicks neu berechnen");
    parse(&mut fs, args, 0, "")?;
    hb_shotsui::run(&fs.get_string("run"), fs.get_bool("recompute"))
}
