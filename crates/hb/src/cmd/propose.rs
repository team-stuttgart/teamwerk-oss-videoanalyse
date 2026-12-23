use std::collections::BTreeMap;

use anyhow::Result;

use crate::{Command, new_flags, parse};

pub fn register(m: &mut BTreeMap<&'static str, Command>) {
    m.insert(
        "propose",
        Command { help: "Feldpunkte vorschlagen (aus ≥4 Punkten oder einem kalibrierten Spiel, zum Bestätigen)", run },
    );
}

fn run(args: &[String]) -> Result<()> {
    let mut fs = new_flags("propose");
    fs.int("per-point", 2, "Ziel: Schlüsselbilder je Feldpunkt");
    fs.strings("from", "kalibriertes Spiel aus derselben Halle (mehrfach; ohne eigene Punkte)");
    parse(&mut fs, args, 0, "")?;
    hb_solve::run_propose(&fs.get_string("run"), fs.get_int("per-point"), &fs.get_strings("from"))
}
