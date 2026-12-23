use std::collections::BTreeMap;

use anyhow::Result;
use hb_usererr::user_err;

use crate::{Command, new_flags, parse};

pub fn register(m: &mut BTreeMap<&'static str, Command>) {
    m.insert(
        "possession-label",
        Command { help: "Ballbesitz je Sekunde von Hand festlegen (Wahrheit, possession_gt.csv)", run },
    );
}

fn run(args: &[String]) -> Result<()> {
    let mut fs = new_flags("possession-label");
    fs.opt_float("start", "Start in Sekunden");
    fs.opt_float("end", "Ende in Sekunden");
    parse(&mut fs, args, 0, "")?;
    let (Some(start), Some(end)) = (fs.get_opt_float("start"), fs.get_opt_float("end")) else {
        return Err(user_err!("--start und --end angeben (z. B. --start 60 --end 180)"));
    };
    hb_possessionui::run(&fs.get_string("run"), start, end)
}
