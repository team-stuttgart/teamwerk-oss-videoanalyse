use std::collections::BTreeMap;

use anyhow::Result;

use crate::{Command, new_flags, parse};

pub fn register(m: &mut BTreeMap<&'static str, Command>) {
    m.insert("detect", Command { help: "Personen und Ball je Frame erkennen (detections.csv, ball_candidates.csv)", run });
}

fn run(args: &[String]) -> Result<()> {
    let mut fs = new_flags("detect");
    fs.opt_float("start", "Start in Sekunden");
    fs.opt_float("end", "Ende in Sekunden");
    fs.ints("snapshot", "nur diese Frames erkennen und als Bild ausgeben (mehrfach)");
    let mut cfg = hb_detect::default_config();
    fs.string("model", &cfg.model, "ONNX-Modell (YOLOX)");
    fs.int("tile", cfg.tile_side, "Kachelgröße in Bildpixeln");
    fs.string("backend", &cfg.backend, &format!("Inferenz: {}", hb_infer::BACKENDS.join(", ")));
    fs.string("profile", &cfg.profile, &format!("Profil: {}", hb_detect::PROFILES.join(", ")));
    parse(&mut fs, args, 0, "")?;
    cfg.model = fs.get_string("model");
    cfg.tile_side = fs.get_int("tile");
    cfg.backend = fs.get_string("backend");
    cfg.profile = fs.get_string("profile");
    let run = fs.get_string("run");
    let snap = fs.get_ints("snapshot");
    if !snap.is_empty() {
        return hb_detect::snapshot(&run, &snap, &cfg, &format!("{run}/snapshots"));
    }
    hb_detect::run(&run, fs.get_opt_float("start"), fs.get_opt_float("end"), &cfg)
}
