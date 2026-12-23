use std::collections::BTreeMap;

use anyhow::Result;
use hb_cliutil::{FlagSet, parse_interspersed};
use hb_usererr::user_err;

use crate::Command;

pub fn register(m: &mut BTreeMap<&'static str, Command>) {
    m.insert("new", Command { help: "Spiel lokal anlegen (run.json, match.json)", run });
}

fn run(args: &[String]) -> Result<()> {
    let mut fs = FlagSet::new("hb new");
    fs.string("dir", "", "Spiele-Ordner");
    fs.string("home", "", "Heim");
    fs.string("guest", "", "Gast");
    fs.string("date", "", "Datum JJJJ-MM-TT");
    fs.int("half-minutes", 30, "Länge einer Halbzeit in Minuten");
    fs.string("video", "", "Videodatei (optional)");
    parse_interspersed(&mut fs, args)?;
    let g = hb_library::NewGame {
        folder: fs.get_string("dir"),
        home: fs.get_string("home"),
        guest: fs.get_string("guest"),
        date: fs.get_string("date"),
        half_minutes: fs.get_int("half-minutes"),
        video: fs.get_string("video"),
        write_events: true,
        ..Default::default()
    };
    if g.folder.is_empty() {
        return Err(user_err!("new: --dir fehlt"));
    }
    let dir = hb_library::create(g, &|p: &str| hb_vision::probe(p))?;
    println!("{dir}");
    Ok(())
}
