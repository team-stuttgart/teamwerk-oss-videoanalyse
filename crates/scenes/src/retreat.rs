//! Retreat scenes (change retreat): one per ball loss; to review only with a late player
//! (Go retreat.go).

use hb_boardtime::ClockAnchor;
use hb_goals::Goal;
use hb_patterns::{Loss, Retreat};

use super::*;

pub const KIND_RETREAT: &str = hb_patterns::KIND_RETREAT;
pub const RETREAT_BEFORE_S: f64 = 2.0;
pub const RETREAT_AFTER_S: f64 = 1.0;
/// shortest scene after the loss
pub const RETREAT_MIN_S: f64 = 4.0;
/// a measurement: no review unless a player is late
pub const CONF_RETREAT: f64 = 0.8;
pub const ROLE_RETREAT_LATE: &str = "zu_spaet";
pub const ROLE_RETREAT_BACK: &str = "zurueck";

/// GoalLosses: every goal with a shot moment is a ball loss of the scoring team.
pub fn goal_losses(gs: &[Goal]) -> Vec<Loss> {
    gs.iter().filter(|g| g.goal_s >= 0.0).map(|g| Loss { side: g.side.clone(), at_s: g.goal_s, trigger: g.kind.clone() }).collect()
}

/// dec formats seconds with a decimal comma.
fn dec(v: f64) -> String {
    format!("{v:.1}").replacen('.', ",", 1)
}

pub(crate) fn retreat_scene(r: &Retreat, clock: &[ClockAnchor]) -> Scene {
    let mut end = RETREAT_MIN_S.max(r.team_s);
    for p in &r.players {
        end = end.max(p.seen_s);
    }
    let mut s = Scene {
        kind: KIND_RETREAT.into(),
        side: r.side.clone(),
        anchor_s: r.at_s,
        start_s: r.at_s - RETREAT_BEFORE_S,
        end_s: r.at_s + end + RETREAT_AFTER_S,
        sources: vec![SRC_PATHS.into()],
        confidence: CONF_RETREAT,
        game_time: video_to_game(clock, r.at_s),
        ..Default::default()
    };
    let team = if r.team_s >= 0.0 {
        dec(r.team_s) + " s"
    } else if r.unseen {
        "außer Bild".into()
    } else {
        format!("über {:.0} s", hb_patterns::RETREAT_WINDOW_S)
    };
    s.title = format!("Rückzug {} {}", side_label(&r.side), team);
    let late = r.late();
    if !late.is_empty() {
        let ns: Vec<String> = late.iter().map(|p| format!("#{}", p.number)).collect();
        s.title += &format!(" · {} spät", ns.join(", "));
        s.confidence = CONF_PATTERN;
    }
    let mut seen = Vec::new();
    for p in &r.players {
        let role = if p.seen_s >= hb_patterns::RETREAT_LATE_S { ROLE_RETREAT_LATE } else { ROLE_RETREAT_BACK };
        s.players.push(Player { number: p.number, role: role.into(), track: 0 });
        seen.push(format!("#{} {} s", p.number, dec(p.seen_s)));
    }
    let trigger = match r.trigger.as_str() {
        hb_patterns::TRIGGER_GOAL => "Tor".to_string(),
        hb_patterns::TRIGGER_SEVEN => "7m-Tor".to_string(),
        hb_patterns::TRIGGER_CHANGE => "Ballverlust".to_string(),
        t => t.to_string(),
    };
    s.note = if r.team_s >= 0.0 {
        format!("Nach {trigger}: 5 von 6 in der eigenen Hälfte nach {team}")
    } else if r.unseen {
        format!("Nach {trigger}: Mannschaftszeit nicht messbar, zu wenige Spieler im Bild")
    } else {
        format!("Nach {trigger}: nach {team} noch nicht 5 von 6 in der eigenen Hälfte")
    };
    if !seen.is_empty() {
        s.note += &format!("; zuletzt vorn gesehen: {}", seen.join(", "));
    }
    s
}
