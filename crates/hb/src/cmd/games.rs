use std::collections::BTreeMap;

use anyhow::Result;
use hb_cliutil::{FlagSet, parse_interspersed};
use hb_usererr::user_err;

use crate::Command;

pub fn register(m: &mut BTreeMap<&'static str, Command>) {
    m.insert("games", Command { help: "Spiele in Ordnern auflisten (für den Viewer, JSON)", run });
}

fn run(args: &[String]) -> Result<()> {
    let mut fs = FlagSet::new("hb games");
    fs.strings("dir", "Spiele-Ordner oder Run-Verzeichnis (mehrfach)");
    parse_interspersed(&mut fs, args)?;
    let dirs = fs.get_strings("dir");
    if dirs.is_empty() {
        return Err(user_err!("games: --dir fehlt"));
    }
    println!("{}", String::from_utf8_lossy(&hb_library::marshal_indent(&hb_library::list(&dirs))));
    Ok(())
}
