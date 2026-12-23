use std::collections::BTreeMap;

use anyhow::Result;

use crate::{Command, new_flags, parse};

pub fn register(m: &mut BTreeMap<&'static str, Command>) {
    m.insert(
        "teams",
        Command {
            help: "Farbgruppen bilden und Rollen vorschlagen (teams.json, teams_proposal.json, teams_samples/)",
            run,
        },
    );
}

fn run(args: &[String]) -> Result<()> {
    let mut fs = new_flags("teams");
    fs.int("clusters", hb_players::default_config().clusters as i64, "Anzahl Farbgruppen (nur wenn teams.json fehlt)");
    parse(&mut fs, args, 0, "")?;
    hb_players::propose_teams(&fs.get_string("run"), fs.get_int("clusters").max(1) as usize)?;
    Ok(())
}
