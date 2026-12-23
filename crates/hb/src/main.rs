//! Command hb is the handball video analysis tool (court calibration and shot analysis).
//! Port of cmd/hb. Every sub command lives in its own module under `cmd/` and registers
//! itself in [`commands`].

use std::collections::BTreeMap;
use std::process::ExitCode;

use anyhow::Result;
use hb_cliutil::{ErrHelp, FlagSet, parse_interspersed};
use hb_usererr::user_err;

mod cmd;

pub struct Command {
    pub help: &'static str,
    pub run: fn(&[String]) -> Result<()>,
}

/// Creates the flag set of a sub command with a required --run.
pub fn new_flags(name: &str) -> FlagSet {
    let mut fs = FlagSet::new(format!("hb {name}"));
    fs.string("run", "", "Run-Verzeichnis");
    fs
}

/// Parses args; checks --run and the number of positional arguments.
pub fn parse(fs: &mut FlagSet, args: &[String], n_pos: usize, pos_name: &str) -> Result<Vec<String>> {
    let pos = parse_interspersed(fs, args)?;
    if fs.get_string("run").is_empty() {
        return Err(user_err!("{}: --run fehlt", fs.name()));
    }
    if pos.len() != n_pos {
        if n_pos == 0 {
            return Err(user_err!("{}: unerwartetes Argument {}", fs.name(), hb_gocompat_quote(&pos[0])));
        }
        return Err(user_err!("{}: {} fehlt", fs.name(), pos_name));
    }
    Ok(pos)
}

fn hb_gocompat_quote(s: &str) -> String {
    hb_cliutil::quote(s)
}

fn commands() -> BTreeMap<&'static str, Command> {
    let mut m = BTreeMap::new();
    cmd::register(&mut m);
    m
}

fn usage(cmds: &BTreeMap<&'static str, Command>) {
    eprintln!("Handball-Videoanalyse: Feldkalibrierung und Wurfanalyse\n\nAufruf: hb BEFEHL [Optionen]\n\nBefehle:");
    for (n, c) in cmds {
        eprintln!("  {:<15} {}", n, c.help);
    }
    eprintln!("\nOptionen eines Befehls: hb BEFEHL -h");
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let cmds = commands();
    if args.len() < 2 || args[1] == "-h" || args[1] == "--help" {
        usage(&cmds);
        return if args.len() < 2 { ExitCode::from(2) } else { ExitCode::SUCCESS };
    }
    let Some(cmd) = cmds.get(args[1].as_str()) else {
        eprintln!("Fehler: unbekannter Befehl {}\n", hb_cliutil::quote(&args[1]));
        usage(&cmds);
        return ExitCode::from(2);
    };
    match (cmd.run)(&args[2..]) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) if e.downcast_ref::<ErrHelp>().is_some() => ExitCode::SUCCESS,
        Err(e) if hb_usererr::is(&e) => {
            eprintln!("Fehler: {e:#}");
            ExitCode::from(1)
        }
        Err(e) => {
            eprintln!("Unerwarteter Fehler: {e:#}");
            ExitCode::from(1)
        }
    }
}
