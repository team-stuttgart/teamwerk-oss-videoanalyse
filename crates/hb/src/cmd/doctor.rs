use std::collections::BTreeMap;

use anyhow::Result;
use hb_cliutil::FlagSet;

use crate::Command;

pub fn register(m: &mut BTreeMap<&'static str, Command>) {
    m.insert("doctor", Command { help: "Selbsttest: eingebettete Dateien, Modelle, ONNX Runtime, SAM 3.1 (Zeit je Bild)", run });
}

fn run(args: &[String]) -> Result<()> {
    let mut fs = FlagSet::new("hb doctor");
    fs.string("video", "", "Video für die Zeitmessung von SAM 3.1");
    fs.int("from", 0, "erstes Frame für die Zeitmessung");
    fs.parse(args)?;
    hb_doctor::run(&fs.get_string("video"), fs.get_int("from"))
}
