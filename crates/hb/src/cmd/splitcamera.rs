use std::collections::BTreeMap;

use anyhow::Result;
use hb_cliutil::parse_interspersed;
use hb_usererr::user_err;

use crate::{Command, new_flags};

pub fn register(m: &mut BTreeMap<&'static str, Command>) {
    m.insert(
        "split-camera",
        Command {
            help: "Spiel aus mehreren Teilen: mit Teil n beginnt eine neue Kamera (eigene Vermessung)",
            run,
        },
    );
}

fn run(args: &[String]) -> Result<()> {
    let mut fs = new_flags("split-camera");
    fs.int("part", 0, "Teil (ab 2), mit dem die Kamera an einem anderen Platz stand");
    fs.bool("undo", false, "Teilung wieder aufheben (Teil gehört zur Kamera davor)");
    parse_interspersed(&mut fs, args)?;
    let run_dir = fs.get_string("run");
    if run_dir.is_empty() {
        return Err(user_err!("split-camera: --run fehlt"));
    }
    let n = fs.get_int("part");
    let parts = hb_rundir::load(&run_dir)?.parts().map_or(1, |p| p.parts.len());
    if n < 2 || n as usize > parts {
        return Err(user_err!("split-camera: --part muss zwischen 2 und {} liegen", parts.max(2)));
    }
    let undo = fs.get_bool("undo");
    hb_rundir::set_camera_split(&run_dir, n as usize, !undo)?;
    if undo {
        println!("Teil {n} gehört wieder zur Kamera davor; „Schlüsselbilder“ neu berechnen");
    } else {
        println!("Mit Teil {n} beginnt eine neue Kamera; „Schlüsselbilder“ neu berechnen, dann Teil {n} vermessen");
    }
    Ok(())
}
