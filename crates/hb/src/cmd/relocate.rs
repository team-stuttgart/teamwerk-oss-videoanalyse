use std::collections::BTreeMap;

use anyhow::Result;
use hb_cliutil::{FlagSet, parse_interspersed};
use hb_usererr::user_err;

use crate::Command;

pub fn register(m: &mut BTreeMap<&'static str, Command>) {
    m.insert(
        "relocate",
        Command {
            help: "Pfade der Spiele nach einem Umzug des Ordners umschreiben (JSON)",
            run,
        },
    );
}

fn run(args: &[String]) -> Result<()> {
    let mut fs = FlagSet::new("hb relocate");
    fs.strings("dir", "Spiele-Ordner oder Run-Verzeichnis (mehrfach)");
    fs.string("from", "", "alter Ordner, z. B. ~/SpielWERK");
    fs.string("to", "", "neuer Ordner, z. B. ~/TeamWERK");
    parse_interspersed(&mut fs, args)?;
    let (dirs, from, to) = (fs.get_strings("dir"), fs.get_string("from"), fs.get_string("to"));
    if dirs.is_empty() || from.is_empty() || to.is_empty() {
        return Err(user_err!("relocate: --dir, --from und --to angeben"));
    }
    let r = hb_library::relocate(&dirs, &from, &to)?;
    println!("{}", String::from_utf8_lossy(&hb_library::marshal_indent(&r)));
    Ok(())
}
