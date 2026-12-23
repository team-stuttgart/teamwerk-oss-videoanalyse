//! Attack phases from phases.json as scenes (Go attacks.go).

use hb_boardtime::ClockAnchor;
use serde::{Deserialize, Serialize};

use super::*;

/// KindAttack is an attack phase from phases.json (hb phases).
pub const KIND_ATTACK: &str = "angriff";

// Results of an attack (Scene.detail).
pub const RESULT_GOAL: &str = "tor";
pub const RESULT_7M: &str = "7m";
pub const RESULT_PENALTY: &str = "strafe";
pub const RESULT_NONE: &str = "ohne_tor";

// Attack types and number situations (Scene.categories).
pub const CAT_POSITION: &str = "positionsangriff";
pub const CAT_COUNTER: &str = "konter";
pub const CAT_WAVE: &str = "zweite_welle";
pub const CAT_POWER_PLAY: &str = "ueberzahl";
pub const CAT_SHORT_HAND: &str = "unterzahl";

/// Time from the start of an attack to its finish up to which it counts as counter or second
/// wave.
pub const COUNTER_MAX_S: f64 = 8.0;
pub const WAVE_MAX_S: f64 = 15.0;

/// an event this long after the end of an attack still belongs to it (the attack ends where
/// the play crosses the centre line, the goal scene is anchored at the shot).
const RESULT_AFTER_S: f64 = 2.0;

/// AttackIn is an attack read from phases.json.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AttackIn {
    pub seq: i64,
    pub side: String,
    pub start_s: f64,
    pub end_s: f64,
    pub confidence: f64,
    pub needs_review: bool,
    /// tor, 7m_tor, wechsel or "" (hb phases)
    #[serde(skip_serializing_if = "String::is_empty")]
    pub end_source: String,
}

/// attack_scene turns an attack into a scene; the result comes from the report scenes whose
/// anchor lies in the attack: a goal or 7m of the attacker, a penalty against the defence.
pub(crate) fn attack_scene(a: &AttackIn, others: &[Scene], clock: &[ClockAnchor]) -> Scene {
    let mut s = Scene {
        kind: KIND_ATTACK.into(),
        side: a.side.clone(),
        start_s: a.start_s,
        end_s: a.end_s,
        anchor_s: a.end_s,
        game_time: video_to_game(clock, a.start_s),
        sources: vec![SRC_VIDEO.into()],
        confidence: a.confidence,
        detail: RESULT_NONE.into(),
        ..Default::default()
    };
    let mut result = "ohne Tor".to_string();
    let mut rank = 0; // goal 3, 7m 2, penalty 1
    for o in others {
        if o.anchor_s < a.start_s || o.anchor_s > a.end_s + RESULT_AFTER_S {
            continue;
        }
        let (r, d, txt) = if o.kind == KIND_GOAL && o.side == a.side {
            let d = if o.detail == "7m_tor" { RESULT_7M } else { RESULT_GOAL };
            (3, d, format!("{} #{} · {}", goal_label(&o.detail), number(o), o.score))
        } else if o.kind == KIND_SEVEN_M && o.side == a.side {
            (2, RESULT_7M, format!("7m ohne Tor #{}", number(o)))
        } else if o.kind == KIND_PENALTY && o.side != a.side {
            (1, RESULT_PENALTY, o.title.clone())
        } else {
            (0, "", String::new())
        };
        if r > rank {
            rank = r;
            s.detail = d.into();
            result = txt;
            s.anchor_s = o.anchor_s;
            s.score = o.score.clone();
            s.players = o.players.clone();
            s.sources = vec![SRC_VIDEO.into(), SRC_REPORT.into()];
            s.refs.event_seq = o.refs.event_seq;
        }
    }
    s.title = format!("Angriff {} · {}", side_label(&a.side), result);
    s.categories = vec![attack_type(a, &s, rank > 0).into()];
    for o in others {
        if o.kind == KIND_POWER_PLAY && a.start_s >= o.start_s && a.start_s < o.end_s {
            s.categories.push(if o.side == a.side { CAT_POWER_PLAY } else { CAT_SHORT_HAND }.into());
            break;
        }
    }
    s
}

/// attack_type from the time between the start and the finish: the result's anchor, else the
/// end of the attack. A 7m is a set piece: always a positional attack.
pub(crate) fn attack_type(a: &AttackIn, s: &Scene, has_result: bool) -> &'static str {
    if s.detail == RESULT_7M {
        return CAT_POSITION;
    }
    let finish = if has_result { s.anchor_s } else { a.end_s };
    let d = finish - a.start_s;
    if d <= COUNTER_MAX_S {
        CAT_COUNTER
    } else if d <= WAVE_MAX_S {
        CAT_WAVE
    } else {
        CAT_POSITION
    }
}

pub(crate) fn number(s: &Scene) -> i64 {
    s.players.first().map(|p| p.number).unwrap_or(0)
}

/// video_to_game gives the game clock (mm:ss) at video time t from the nearest anchor within
/// 120 s, "" without one.
pub fn video_to_game(clock: &[ClockAnchor], t: f64) -> String {
    let (mut best, mut best_d) = (None, 120.0);
    for (i, a) in clock.iter().enumerate() {
        let d = (a.video_s - t).abs();
        if d <= best_d {
            best = Some(i);
            best_d = d;
        }
    }
    let Some(b) = best else { return String::new() };
    let g = ((clock[b].game_s as f64 + t - clock[b].video_s).round() as i64).max(0);
    format!("{:02}:{:02}", g / 60, g % 60)
}
