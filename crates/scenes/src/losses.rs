//! Ball losses at the end of attacks without a result (Go losses.go).

use hb_boardtime::ClockAnchor;

use super::*;

/// KindLoss is the end of an attack without a goal, 7m or penalty (change miss-tagging): the
/// team lost the ball. How (Scene.detail) is set by hand in the viewer.
pub const KIND_LOSS: &str = "ballverlust";

// Outcomes of a ball loss (Scene.detail, Edit.outcome).
/// shot saved, wide or blocked
pub const OUTCOME_MISS: &str = "fehlwurf";
/// bad pass, catch, steps, …
pub const OUTCOME_TECHNICAL: &str = "technischer_fehler";
/// offensive foul
pub const OUTCOME_FOUL: &str = "stuermerfoul";

/// ValidOutcome reports whether o is one of the outcomes.
pub fn valid_outcome(o: &str) -> bool {
    o == OUTCOME_MISS || o == OUTCOME_TECHNICAL || o == OUTCOME_FOUL
}

// Window and confidence of a loss scene.
pub const LOSS_BEFORE_S: f64 = 8.0;
pub const LOSS_AFTER_S: f64 = 3.0;
/// the end is the turnaround of the players (or a goal)
pub const CONF_LOSS_TURN: f64 = 0.8;
/// the end is only the line-up of the next attack
pub const CONF_LOSS_LINE_UP: f64 = 0.6;
/// an attack ending this close to the end of the run is cut, not lost.
const LOSS_RANGE_END_S: f64 = 1.0;

/// loss_scene is the ball loss at the end of attack a, if the attack ended without a result
/// (attack scene as_ with detail RESULT_NONE). goal_x is the goal a attacks (±20, 0 unknown).
pub(crate) fn loss_scene(
    a: &AttackIn,
    as_: &Scene,
    goal_x: f64,
    range_end: f64,
    fs: &[FormationIn],
    clock: &[ClockAnchor],
) -> Option<Scene> {
    if as_.detail != RESULT_NONE || a.end_s >= range_end - LOSS_RANGE_END_S {
        return None;
    }
    let mut s = Scene {
        kind: KIND_LOSS.into(),
        side: a.side.clone(),
        start_s: a.end_s - LOSS_BEFORE_S,
        end_s: a.end_s + LOSS_AFTER_S,
        anchor_s: a.end_s,
        game_time: video_to_game(clock, a.end_s),
        sources: vec![SRC_VIDEO.into()],
        confidence: CONF_LOSS_LINE_UP,
        note: "Ende des Angriffs aus der Aufstellung".into(),
        ..Default::default()
    };
    if !a.end_source.is_empty() {
        s.confidence = CONF_LOSS_TURN;
        s.note = "Ende des Angriffs am Kehrtmachen der Spieler".into();
    }
    s.shot = Some(Shot { goal_x, defense: formation_at(fs, other_side(&a.side), a.end_s), ..Default::default() });
    s.title = loss_title(&s);
    Some(s)
}

/// loss_title: "Ballverlust Heim", "Fehlwurf Heim #21", "Technischer Fehler Gast".
pub(crate) fn loss_title(s: &Scene) -> String {
    let label = match s.detail.as_str() {
        OUTCOME_MISS => "Fehlwurf",
        OUTCOME_TECHNICAL => "Technischer Fehler",
        OUTCOME_FOUL => "Stürmerfoul",
        _ => "Ballverlust",
    };
    let mut t = format!("{} {}", label, side_label(&s.side));
    let n = number(s);
    if n > 0 {
        t += &format!(" #{n}");
    }
    t
}

/// apply_loss_edit sets the outcome, the shooter and his release point on a loss scene.
pub(crate) fn apply_loss_edit(s: &mut Scene, e: &Edit) {
    if e.outcome.is_empty() && e.shooter == 0 && e.xy.is_none() {
        return;
    }
    s.detail = e.outcome.clone();
    s.players = Vec::new();
    if e.shooter > 0 {
        s.players = vec![Player { number: e.shooter, role: "werfer".into(), track: 0 }];
    }
    let sh = s.shot.get_or_insert_with(Shot::default);
    sh.xy = None;
    sh.source = String::new();
    sh.zone = String::new();
    sh.dist_m = 0.0;
    if e.outcome == OUTCOME_MISS
        && let Some([x, y]) = e.xy
    {
        if sh.goal_x == 0.0 {
            sh.goal_x = 20f64.copysign(x);
        }
        sh.xy = Some([round(x), round(y)]);
        sh.source = SHOT_HAND.into();
        sh.dist_m = (hb_gocompat::hypot(x - sh.goal_x, y) * 10.0).round() / 10.0;
        sh.zone = shot_zone(x, y, sh.goal_x).into();
    }
    let cats = if e.outcome == OUTCOME_MISS { shot_categories(sh) } else { Vec::new() };
    s.categories = cats;
    s.title = loss_title(s);
}
