//! Pattern scenes (change pattern-suggestions): suggestions from the player paths, always to
//! review (Go patterns.go).

use hb_boardtime::ClockAnchor;
use hb_patterns::Pattern;

use super::*;

pub const KIND_CROSS: &str = hb_patterns::KIND_CROSS;
pub const KIND_DUEL: &str = hb_patterns::KIND_DUEL;
pub const SRC_PATHS: &str = "wege";

pub const PATTERN_BEFORE_S: f64 = 4.0;
pub const PATTERN_AFTER_S: f64 = 2.0;
/// below REVIEW_BELOW: every pattern is to be reviewed
pub const CONF_PATTERN: f64 = 0.5;

pub(crate) fn pattern_scene(p: &Pattern, clock: &[ClockAnchor]) -> Scene {
    let mut s = Scene {
        kind: p.kind.clone(),
        side: p.side.clone(),
        anchor_s: p.at_s,
        start_s: p.at_s - PATTERN_BEFORE_S,
        end_s: p.at_s + PATTERN_AFTER_S,
        sources: vec![SRC_PATHS.into()],
        confidence: CONF_PATTERN,
        game_time: video_to_game(clock, p.at_s),
        ..Default::default()
    };
    for pl in &p.players {
        s.players.push(Player { number: pl.number, role: pl.role.clone(), track: 0 });
    }
    let n = |i: usize| p.players.get(i).map(|pl| format!("#{}", pl.number)).unwrap_or_else(|| "?".into());
    if p.kind == KIND_CROSS {
        s.title = format!("Kreuzen {} {} / {}", side_label(&p.side), n(0), n(1));
    } else {
        s.title = format!("1:1 {} {}", side_label(&p.side), n(0));
        if p.players.len() > 1 {
            s.title += &format!(" gegen {}", n(1));
        }
    }
    s.note = format!("Vorschlag aus den Wegen, Abstand {:.1} m", p.dist_m);
    s
}

pub(crate) fn pattern_key(s: &Scene) -> String {
    format!("{}:{}:{}", s.kind, s.side, s.anchor_s.round() as i64)
}
