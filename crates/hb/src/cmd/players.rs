use std::collections::BTreeMap;

use anyhow::Result;
use hb_cliutil::{FlagSet, parse_interspersed};

use crate::{Command, new_flags, parse};

pub fn register(m: &mut BTreeMap<&'static str, Command>) {
    m.insert(
        "players",
        Command {
            help: "Wege, Rollen und Rückennummern der Spieler (tracks.csv, jerseys.json)",
            run,
        },
    );
    m.insert(
        hb_players::READER_CMD,
        Command {
            help: "intern: liest Rückennummern für hb players (Ausschnitte über stdin)",
            run: run_reader,
        },
    );
}

fn run(args: &[String]) -> Result<()> {
    let mut fs = new_flags("players");
    let mut cfg = hb_players::default_config();
    fs.string(
        "backend",
        &cfg.backend,
        &format!("Inferenz: {}", hb_infer::BACKENDS.join(", ")),
    );
    parse(&mut fs, args, 0, "")?;
    cfg.backend = fs.get_string("backend");
    hb_players::run(&fs.get_string("run"), &cfg)?;
    Ok(())
}

/// One reader process of `hb players` (CPUs with SME, see hb_players::reader_worker).
fn run_reader(args: &[String]) -> Result<()> {
    let mut cfg = hb_players::default_config();
    let mut fs = FlagSet::new(format!("hb {}", hb_players::READER_CMD));
    fs.string("backend", &cfg.backend, "Inferenz");
    fs.string("jersey-model", &cfg.jersey_model, "CRNN-Modell");
    fs.string("pp-model", &cfg.pp_model, "PP-OCR-Modell");
    parse_interspersed(&mut fs, args)?;
    cfg.backend = fs.get_string("backend");
    cfg.jersey_model = fs.get_string("jersey-model");
    cfg.pp_model = fs.get_string("pp-model");
    hb_players::reader_worker(&cfg)
}
