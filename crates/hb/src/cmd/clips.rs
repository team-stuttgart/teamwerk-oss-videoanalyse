use std::collections::BTreeMap;

use anyhow::Result;
use hb_usererr::user_err;

use crate::{Command, new_flags, parse};

pub fn register(m: &mut BTreeMap<&'static str, Command>) {
    m.insert(
        "clips",
        Command { help: "Szenen als Zusammenschnitt oder Einzelclips mit Einblendung und Kapiteln (clips/)", run },
    );
}

/// splitList: comma-separated values, trimmed, empty ones dropped.
fn split_list(v: &str) -> Vec<String> {
    v.split(',').map(str::trim).filter(|p| !p.is_empty()).map(String::from).collect()
}

fn run(args: &[String]) -> Result<()> {
    let mut fs = new_flags("clips");
    fs.string("kind", "", "Szenenarten, kommagetrennt (angriff, tor, 7m, strafe, auszeit, ueberzahl, kreuzen, eins_gegen_eins)");
    fs.string("side", "", "Mannschaft (heim, gast)");
    fs.string("number", "", "Rückennummern, kommagetrennt");
    fs.string(
        "kategorie",
        "",
        "Angriffe: Kategorien, kommagetrennt (positionsangriff, konter, zweite_welle, ueberzahl, unterzahl)",
    );
    fs.string("ergebnis", "", "Angriffe: Ergebnis, kommagetrennt (tor, 7m, strafe, ohne_tor)");
    fs.bool("sicher", false, "zu prüfende Szenen auslassen");
    fs.string("keys", "", "Szenen nach Schlüssel, kommagetrennt, in dieser Reihenfolge (Playlist)");
    fs.float("before", 0.0, "Vorlauf vor jeder Szene in s");
    fs.float("after", 0.0, "Nachlauf nach jeder Szene in s");
    fs.string("out", "", "Ausgabedatei (mit --einzeln: Ordner); Standard RUN/clips/");
    fs.bool("einzeln", false, "eine Datei je Szene");
    fs.bool("ohne-text", false, "ohne Einblendung");
    fs.string("video", "", "Originalvideo, falls es nicht mehr am Ort aus run.json liegt");
    parse(&mut fs, args, 0, "")?;
    let mut opt = hb_clips::Options {
        before_s: fs.get_float("before"),
        after_s: fs.get_float("after"),
        out: fs.get_string("out"),
        single: fs.get_bool("einzeln"),
        no_text: fs.get_bool("ohne-text"),
        video: fs.get_string("video"),
        ..Default::default()
    };
    opt.filter.safe = fs.get_bool("sicher");
    opt.filter.kinds = split_list(&fs.get_string("kind"));
    opt.filter.sides = split_list(&fs.get_string("side"));
    opt.filter.categories = split_list(&fs.get_string("kategorie"));
    opt.filter.results = split_list(&fs.get_string("ergebnis"));
    opt.filter.keys = split_list(&fs.get_string("keys"));
    for n in split_list(&fs.get_string("number")) {
        let Some(v) = atoi(&n) else {
            return Err(user_err!("--number: keine Rückennummer: {}", hb_gocompat::quote(&n)));
        };
        opt.filter.numbers.push(v);
    }
    hb_clips::run(&fs.get_string("run"), &opt).map(|_| ())
}

/// strconv.Atoi: optional sign and decimal digits, 64 bit.
fn atoi(s: &str) -> Option<i64> {
    let body = s.strip_prefix(['+', '-']).unwrap_or(s);
    if body.is_empty() || !body.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}
