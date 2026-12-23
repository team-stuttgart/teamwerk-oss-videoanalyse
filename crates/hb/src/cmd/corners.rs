use std::collections::BTreeMap;

use anyhow::Result;

use crate::{Command, new_flags, parse};

pub fn register(m: &mut BTreeMap<&'static str, Command>) {
    m.insert(
        "corners",
        Command {
            help: "Torecken vorschlagen: Ball um jedes Tor suchen (SAM 3.1), Treffpunkt im Tor (corners.json)",
            run,
        },
    );
}

fn run(args: &[String]) -> Result<()> {
    let mut fs = new_flags("corners");
    fs.bool("no-sam", false, "ohne SAM 3.1, nur Ballfunde aus ball.csv");
    fs.bool("fresh", false, "SAM auch dort neu suchen lassen, wo corners.json das Fenster schon hat");
    parse(&mut fs, args, 0, "")?;
    hb_corners::run(
        &fs.get_string("run"),
        &hb_corners::Options { sam: !fs.get_bool("no-sam"), fresh: fs.get_bool("fresh") },
    )?;
    Ok(())
}
