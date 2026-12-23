//! Report anchors from goals.json (anchors.go).

use hb_identity::Anchor;
use hb_rundir::Run as RunDir;
use serde::Deserialize;

/// The fields of goals.Goal that the anchors need (Go decodes the whole goals.Goal; a
/// goals.json is written by hb itself, so the other fields always decode).
#[derive(Deserialize)]
struct Goal {
    #[serde(default)]
    game_time: String,
    #[serde(default)]
    side: String,
    #[serde(default)]
    report_number: i64,
    #[serde(default)]
    goal_s: f64,
}

/// goal_anchors: one anchor per goal of goals.json (written by `hb goals` of an earlier
/// run) with a report number and a shot moment. Without goals.json none: run `hb players`
/// again after `hb goals` to use them.
pub(crate) fn goal_anchors(run: &RunDir) -> Vec<Anchor> {
    let Ok(b) = std::fs::read(run.goals_json()) else {
        return Vec::new();
    };
    #[derive(Deserialize)]
    struct F {
        #[serde(default, deserialize_with = "hb_gocompat::null_as_empty")]
        goals: Vec<Goal>,
    }
    let Ok(f) = serde_json::from_slice::<F>(&b) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for g in &f.goals {
        if g.report_number > 0 && g.goal_s >= 0.0 {
            out.push(hb_identity::goal_anchor(&g.side, g.report_number, g.goal_s, &format!("Tor {}", g.game_time)));
        }
    }
    out
}
