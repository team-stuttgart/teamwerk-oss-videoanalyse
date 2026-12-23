//! Optional steps: long work the rest of the analysis does not need (corners: SAM 3.1 around
//! every goal, about an hour). They run only when switched on for a game; the choice lives in
//! options.json of the game. Without a choice a step counts as on when its result exists
//! (games analysed before the step became optional).

use std::collections::BTreeMap;
use std::fs;

use anyhow::{Result, anyhow};
use serde::{Deserialize, Serialize};

use hb_gocompat::join_path;

/// OPTIONS_FILE holds the choices of a game.
pub const OPTIONS_FILE: &str = "options.json";

/// Steps that run only when switched on.
pub const OPTIONAL: &[&str] = &["corners"];

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Options {
    /// optional step → switched on
    steps: BTreeMap<String, bool>,
}

fn load(dir: &str) -> Options {
    fs::read(join_path(dir, OPTIONS_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// is_on: whether an optional step is switched on (no choice: on when its result exists).
pub fn is_on(dir: &str, name: &str) -> bool {
    if let Some(&on) = load(dir).steps.get(name) {
        return on;
    }
    crate::graph::node(name).is_some_and(|n| {
        n.outputs
            .iter()
            .any(|o| std::path::Path::new(&join_path(dir, o)).exists())
    })
}

/// set_optional switches an optional step on or off. Off moves its result to verworfen/ (the
/// steps built on it become stale and are recomputed without it).
pub fn set_optional(dir: &str, name: &str, on: bool) -> Result<()> {
    if !OPTIONAL.contains(&name) {
        return Err(anyhow!("{} ist kein optionaler Schritt", hb_gocompat::quote(name)));
    }
    if !on && let Some(n) = crate::graph::node(name) {
        crate::graph::discard_outputs(dir, n)?;
    }
    let mut o = load(dir);
    o.steps.insert(name.to_string(), on);
    let mut b = serde_json::to_vec_pretty(&o)?;
    b.push(b'\n');
    let p = join_path(dir, OPTIONS_FILE);
    let tmp = format!("{p}.tmp");
    fs::write(&tmp, b)?;
    fs::rename(&tmp, &p)?;
    Ok(())
}
