use std::collections::BTreeMap;

use anyhow::Result;

use crate::{Command, new_flags, parse};

pub fn register(m: &mut BTreeMap<&'static str, Command>) {
    m.insert(
        "report",
        Command {
            help: "Auswertung als HTML-Seite: Szenen mit Video, Tore, Wurfbilder, Laufleistung, Formationen (RUN/report.html, report_teilen.html)",
            run,
        },
    );
}

fn run(args: &[String]) -> Result<()> {
    let mut fs = new_flags("report");
    fs.bool("ball", false, "Ball und Ballhalter in der Feldansicht (ball_sam3.csv, possession.csv; unsicher)");
    parse(&mut fs, args, 0, "")?;
    let (local, share) = hb_report::run(&fs.get_string("run"), fs.get_bool("ball"))?;
    println!("Auswertung mit Video (bleibt auf diesem Rechner) -> {local}");
    println!("Auswertung zum Weitergeben (ohne Video)          -> {share}");
    Ok(())
}
