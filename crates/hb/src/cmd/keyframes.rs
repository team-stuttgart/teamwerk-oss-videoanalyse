use std::collections::BTreeMap;

use anyhow::Result;

use crate::{Command, new_flags, parse};

pub fn register(m: &mut BTreeMap<&'static str, Command>) {
    m.insert("keyframes", Command { help: "Schlüsselbilder auswählen und Panorama erzeugen", run });
}

fn run(args: &[String]) -> Result<()> {
    let mut fs = new_flags("keyframes");
    fs.opt_float("start", "Start in Sekunden");
    fs.opt_float("end", "Ende in Sekunden");
    fs.string(
        "intrinsics",
        "",
        "Startwerte für Brennweite und Verzeichnung aus keyframes.json oder calibration.json eines früheren Laufs",
    );
    let pos = parse(&mut fs, args, 1, "Videodatei")?;
    let intrinsics = fs.get_string("intrinsics");
    let given = if intrinsics.is_empty() { None } else { Some(hb_keyframes::load_init(&intrinsics)?) };
    hb_keyframes::run(
        &pos[0],
        &fs.get_string("run"),
        fs.get_opt_float("start"),
        fs.get_opt_float("end"),
        &hb_keyframes::default_config(),
        given.as_ref(),
    )
}
