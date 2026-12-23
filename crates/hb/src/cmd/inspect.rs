use std::collections::BTreeMap;

use anyhow::Result;

use crate::{Command, new_flags, parse};

pub fn register(m: &mut BTreeMap<&'static str, Command>) {
    m.insert(
        "inspect",
        Command {
            help: "Erkennungen und Spielerwege prüfen: Kennzahlen, Bilder mit Kästen, Wegen und Kacheln, Verlauf eines Wegs",
            run,
        },
    );
}

fn run(args: &[String]) -> Result<()> {
    let mut fs = new_flags("inspect");
    fs.ints("frame", "Bild mit Feldlinien, Kacheln, Erkennungen und Wegen schreiben (mehrfach)");
    fs.int("track", 0, "Verlauf dieses Wegs ausgeben");
    fs.int("from", 0, "Kennzahlen ab diesem Frame");
    fs.int("to", i64::MAX, "Kennzahlen bis zu diesem Frame");
    fs.int("examples", 0, "zusätzlich die Wege mit den meisten vom Feld verwiesenen Erkennungen auflisten (Anzahl)");
    fs.bool("flicker", false, "zusätzlich das Flackern aufschlüsseln: wer fehlt, wer die Plätze belegt");
    fs.string("out", "", "Ordner für die Bilder (Standard: RUN/inspect)");
    parse(&mut fs, args, 0, "")?;
    let run_dir = fs.get_string("run");
    let d = hb_inspect::load(&run_dir)?;
    let frames = fs.get_ints("frame");
    if !frames.is_empty() {
        let out = match fs.get_string("out") {
            o if o.is_empty() => format!("{run_dir}/inspect"),
            o => o,
        };
        for p in hb_inspect::render_frames(&d, &frames, &out)? {
            println!("{p}");
        }
        return Ok(());
    }
    if fs.get_int("track") != 0 {
        print!("{}", hb_inspect::track_report(&d, fs.get_int("track"))?);
        return Ok(());
    }
    print!("{}", hb_inspect::summary(&d, fs.get_int("from"), fs.get_int("to")));
    if fs.get_bool("flicker") {
        print!("{}", hb_inspect::flicker_report(&d, fs.get_int("from"), fs.get_int("to"), 12));
    }
    if fs.get_int("examples") > 0 {
        print!(
            "{}",
            hb_inspect::off_court_examples(&d, fs.get_int("from"), fs.get_int("to"), fs.get_int("examples") as usize)
        );
    }
    Ok(())
}
