use std::collections::BTreeMap;

use anyhow::Result;
use hb_cliutil::parse_interspersed;
use hb_usererr::user_err;

use crate::{Command, new_flags};

pub fn register(m: &mut BTreeMap<&'static str, Command>) {
    m.insert(
        "set-video",
        Command {
            help: "Videopfad eines Runs setzen (run.json); mehrere Dateien = Teile eines Spiels",
            run,
        },
    );
}

fn run(args: &[String]) -> Result<()> {
    let mut fs = new_flags("set-video");
    fs.int("part", 0, "nur den Pfad dieses Teils (ab 1) ersetzen, z. B. nach dem Verschieben");
    let pos = parse_interspersed(&mut fs, args)?;
    let run_dir = fs.get_string("run");
    if run_dir.is_empty() {
        return Err(user_err!("set-video: --run fehlt"));
    }
    if pos.is_empty() {
        return Err(user_err!("set-video: Videodatei fehlt"));
    }
    for p in &pos {
        if std::fs::metadata(p).is_err() {
            return Err(user_err!("Video nicht gefunden: {}", p));
        }
    }
    let part = fs.get_int("part");
    if part > 0 {
        if pos.len() != 1 {
            return Err(user_err!("set-video --part: genau eine Videodatei angeben"));
        }
        hb_library::set_video_part(&run_dir, part as usize, &pos[0], &hb_vision::probe_parts)?;
        println!("Teil {} von {}: {}", part, run_dir, pos[0]);
        return Ok(());
    }
    if pos.len() == 1 {
        let mut r = hb_rundir::load(&run_dir)?;
        // filepath.Abs: absolute and cleaned
        let p = hb_library::abs_path(&pos[0])?;
        if r.video.width == 0 {
            // game created without video: read its properties
            r.video = hb_vision::probe(&p)?;
        }
        r.video.path = p.clone();
        r.save()?;
        println!("Video von {}: {}", run_dir, p);
        return Ok(());
    }
    hb_library::set_video_parts(&run_dir, &pos, &hb_vision::probe_parts, &hb_vision::probe)?;
    let r = hb_rundir::load(&run_dir)?;
    println!("Video von {}: {} Teile, {} Bilder", run_dir, pos.len(), r.video.frame_count);
    Ok(())
}
