use std::collections::BTreeMap;

use anyhow::Result;

use crate::{Command, new_flags, parse};

pub fn register(m: &mut BTreeMap<&'static str, Command>) {
    m.insert("scoreboard", Command { help: "Spielzeit und Spielstand von der Anzeigetafel lesen (scoreboard.csv)", run });
}

fn run(args: &[String]) -> Result<()> {
    let mut fs = new_flags("scoreboard");
    fs.int("step", 3, "jeden n-ten Frame lesen");
    fs.float("dump", 0.0, "alle n Sekunden die entzerrte Tafel als Bild ablegen (Kalibrierung)");
    fs.float("from", -1.0, "ab Videosekunde (Standard: Bereich des Runs)");
    fs.float("to", -1.0, "bis Videosekunde");
    fs.int(
        "pool",
        0,
        "je Segment das hellste der letzten n gelesenen Frames (flimmernde LED-Tafeln); 0 = selbst wählen, 1 = aus",
    );
    fs.bool("debug", false, "Ziffern jedes gelesenen Frames ausgeben");
    parse(&mut fs, args, 0, "")?;
    let opt = |v: f64| (v >= 0.0).then_some(v);
    hb_scoreboard::run_with(
        &fs.get_string("run"),
        &hb_scoreboard::Options {
            step: fs.get_int("step"),
            dump_every_s: fs.get_float("dump"),
            from_s: opt(fs.get_float("from")),
            to_s: opt(fs.get_float("to")),
            pool: fs.get_int("pool").max(0) as usize,
            debug: fs.get_bool("debug"),
        },
    )
}
