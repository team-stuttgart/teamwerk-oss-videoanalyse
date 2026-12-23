use std::collections::BTreeMap;

use anyhow::Result;

use crate::{Command, new_flags, parse};

pub fn register(m: &mut BTreeMap<&'static str, Command>) {
    m.insert("stats", Command { help: "Analysen: Laufleistung, Heatmaps, Formationen, Ballbesitz, Pässe (RUN/stats)", run });
}

fn run(args: &[String]) -> Result<()> {
    let mut fs = new_flags("stats");
    parse(&mut fs, args, 0, "")?;
    hb_stats::run(&fs.get_string("run"))
}
