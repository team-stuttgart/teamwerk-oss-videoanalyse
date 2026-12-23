use std::collections::BTreeMap;
use std::path::Path;

use anyhow::Result;
use hb_cliutil::FlagSet;

use crate::Command;

pub fn register(m: &mut BTreeMap<&'static str, Command>) {
    m.insert("setup", Command { help: "Modelle laden (inkl. SAM 3.1) und prüfen", run });
}

fn run(args: &[String]) -> Result<()> {
    let mut fs = FlagSet::new("hb setup");
    fs.string("dir", "", &format!("Modellordner (Standard: {})", hb_modeldir::dir().display()));
    fs.bool("check", false, "nur prüfen, ob Modelle fehlen (JSON, ohne Prüfsummen, ohne Laden)");
    fs.parse(args)?;
    let dir = fs.get_string("dir");
    let dir = if dir.is_empty() { None } else { Some(Path::new(&dir)) };
    if fs.get_bool("check") {
        let m = hb_setup::missing(dir);
        let out = serde_json::json!({
            "dir": dir.map(Path::to_path_buf).unwrap_or_else(hb_modeldir::dir),
            "missing": m.iter().map(|f| f.path.clone()).collect::<Vec<_>>(),
            "bytes": m.iter().map(|f| f.size).sum::<i64>(),
        });
        println!("{out}");
        return Ok(());
    }
    hb_setup::run(dir)
}
