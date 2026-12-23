use std::collections::BTreeMap;
use std::sync::Arc;

use anyhow::Result;
use hb_usererr::user_err;

use crate::Command;

pub fn register(m: &mut BTreeMap<&'static str, Command>) {
    m.insert(
        "teamwerk",
        Command { help: "Verbindung zu TeamWERK für den Viewer (serve: JSON-Zeilen über stdin/stdout)", run },
    );
}

fn run(args: &[String]) -> Result<()> {
    if args.len() != 1 || args[0] != "serve" {
        return Err(user_err!("Aufruf: hb teamwerk serve"));
    }
    hb_teamwerk::serve_parts(
        std::io::stdin().lock(),
        std::io::stdout(),
        Arc::new(|p: &str| hb_vision::probe(p)),
        Arc::new(|ps: &[String]| hb_vision::probe_parts(ps)),
    )
}
