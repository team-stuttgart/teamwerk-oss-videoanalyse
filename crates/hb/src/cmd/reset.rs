use std::collections::BTreeMap;

use anyhow::Result;
use hb_usererr::user_err;

use super::status::human_bytes;
use crate::{Command, new_flags, parse};

pub fn register(m: &mut BTreeMap<&'static str, Command>) {
    m.insert("reset", Command { help: "Einen Analyseschritt mit allen darauf aufbauenden verwerfen", run });
}

fn run(args: &[String]) -> Result<()> {
    let mut fs = new_flags("reset");
    fs.bool("hand", false, "auch Handarbeit verwerfen (Feldpunkte, Farbgruppen, Korrekturen)");
    fs.bool("delete", false, "endgültig löschen statt nach verworfen/ verschieben");
    fs.bool("dry-run", false, "nur anzeigen, was verworfen würde");
    fs.bool("json", false, "als JSON ausgeben");
    let pos = parse(&mut fs, args, 1, "<schritt>")?;
    let run_dir = fs.get_string("run");
    let (hand, dry) = (fs.get_bool("hand"), fs.get_bool("dry-run"));
    let d = if dry {
        hb_library::plan_reset(&run_dir, &pos[0])
    } else {
        hb_library::reset(&run_dir, &pos[0], hand, fs.get_bool("delete"))
    }
    .map_err(|e| user_err!("reset: {e:#}"))?;
    if fs.get_bool("json") {
        println!("{}", String::from_utf8_lossy(&hb_library::marshal_indent(&d)));
        return Ok(());
    }
    let verb = if dry { "würde verworfen" } else { "verworfen" };
    println!("Schritte {verb}: [{}]", d.steps.join(" "));
    for f in &d.files {
        println!("  {} ({})", f.path, human_bytes(f.bytes));
    }
    if !d.hand.is_empty() {
        let label = if hand && !dry { "Handarbeit:" } else { "Handarbeit (bleibt, mit --hand verwerfen):" };
        println!("{label}");
        for f in &d.hand {
            println!("  {}", f.path);
        }
    }
    if !d.into.is_empty() {
        println!("Verschoben nach {}", d.into);
    }
    Ok(())
}
