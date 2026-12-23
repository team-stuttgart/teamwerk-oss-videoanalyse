use std::collections::HashMap;

use hb_boardtime::ClockAnchor;
use hb_events::Match;
use hb_stats::{GoalJson, Shot, gomath};

use crate::court::{PLAYERS_ON_COURT, SUSPENSION_S};

/// Scene is one action of the match report with where it lies in the video: goals from
/// goals.json (moment of the shot), 7m misses, suspensions and timeouts via the game clock.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Scene {
    /// clip in video seconds
    pub start_s: f64,
    pub end_s: f64,
    /// tor | 7m | 7m_fehl | zeitstrafe | auszeit
    pub kind: String,
    /// heim | gast
    pub side: String,
    /// 0 none
    pub number: i64,
    /// goals with shot position
    pub zone: String,
    pub game_time: String,
    /// goals only
    pub score: String,
    pub label: String,
    pub dist_m: String,
    /// goals: scorer of the report found in the video
    pub located: bool,
    pub plausible: bool,
    pub goal: bool,
    /// goals: tracks of the report scorer, space separated
    pub tracks: String,
    /// game clock of the action
    pub game_s: i64,
    /// players home and away may have on the court then
    pub caps: [i64; 2],
    // Shot of a plausibly located scorer: moment, court position, x of the goal attacked.
    pub has_shot: bool,
    pub shot_s: f64,
    pub shot: [f64; 2],
    pub goal_x: f64,
    /// line in the match report (for the coach's note from scenes.json)
    pub seq: i64,
}

// Clip around the moment: the build-up before a shot, the foul before the whistle.
const SHOT_LEAD_S: f64 = 6.0;
const SHOT_TAIL_S: f64 = 4.0;
const WHISTLE_LEAD_S: f64 = 12.0;
const WHISTLE_TAIL_S: f64 = 3.0;
/// MaxAnchorAwayS: an event further from a confirmed clock reading is not placed, since
/// stoppages in between shift it.
pub const MAX_ANCHOR_AWAY_S: f64 = 90.0;

fn zone_label(z: &str) -> &'static str {
    match z {
        hb_stats::ZONE_SEVEN_M => "7m",
        hb_stats::ZONE_WING => "Außen",
        hb_stats::ZONE_BACK => "Rückraum",
        hb_stats::ZONE_SIX => "6–9 m",
        _ => "",
    }
}

fn goal_scenes(gs: &[GoalJson], shots: &[Shot]) -> Vec<Scene> {
    let mut by_goal: HashMap<String, &Shot> = HashMap::new();
    for s in shots {
        by_goal.insert(format!("{}{}", s.game_time, s.score), s);
    }
    let mut out = Vec::new();
    for g in gs {
        let game_s = hb_events::parse_game_time(&g.game_time).unwrap_or(0);
        let mut sc = Scene {
            seq: g.seq,
            kind: "tor".into(),
            side: g.side.clone(),
            number: g.report_number,
            game_time: g.game_time.clone(),
            score: g.score.clone(),
            game_s,
            located: g.report_track >= 0,
            plausible: g.report_plausible,
            goal: true,
            label: "Tor".into(),
            ..Default::default()
        };
        // The report scorer's track, and hb's own scorer when it read the same number: the
        // tracker may split one player into several tracks.
        if g.report_track >= 0 {
            sc.tracks = g.report_track.to_string();
        }
        if g.scorer_track >= 0 && g.scorer_track != g.report_track && g.scorer_number == g.report_number {
            sc.tracks = format!("{} {}", sc.tracks, g.scorer_track).trim().to_string();
        }
        if g.kind == "7m_tor" {
            sc.kind = "7m".into();
            sc.label = "7m-Tor".into();
        }
        if let Some(s) = by_goal.get(&format!("{}{}", g.game_time, g.score)) {
            sc.zone = s.zone.clone();
            sc.dist_m = gomath::fmt_f(s.dist_m, 1);
            if s.zone != hb_stats::ZONE_SEVEN_M {
                sc.label = format!("Tor — {}", zone_label(&s.zone));
            }
        }
        // Moment of the shot: the report scorer's, else hb's own, else shortly before the
        // board changed.
        let mut t = g.window_to - 3.0;
        if g.report_shot_s >= 0.0 {
            t = g.report_shot_s;
        } else if g.goal_s >= 0.0 {
            t = g.goal_s;
        }
        sc.start_s = gomath::max(0.0, t - SHOT_LEAD_S);
        sc.end_s = t + SHOT_TAIL_S;
        if g.report_plausible && g.report_shot_s >= 0.0 {
            sc.has_shot = true;
            sc.shot_s = g.report_shot_s;
            sc.shot = g.report_shot;
            sc.goal_x = g.attack_goal_x;
        }
        out.push(sc);
    }
    out
}

/// eventScenes places the non-goal events of the report in [fromS, toS] of the video.
fn event_scenes(m: &Match, anchors: &[ClockAnchor], from_s: f64, to_s: f64) -> Vec<Scene> {
    let mut out = Vec::new();
    for e in &m.events {
        let (label, kind) = match e.kind.as_str() {
            "7m_kein_tor" => ("7m verworfen", "7m_fehl"),
            "zeitstrafe" => ("Zeitstrafe", "zeitstrafe"),
            "auszeit" => ("Auszeit", "auszeit"),
            _ => continue,
        };
        let Some((t, away)) = hb_boardtime::to_video_near(anchors, e.game_second as f64) else { continue };
        if away > MAX_ANCHOR_AWAY_S || t < from_s || t > to_s {
            continue;
        }
        let mut sc = Scene {
            seq: e.seq,
            kind: kind.into(),
            side: e.side.clone(),
            game_time: e.game_time(),
            label: label.into(),
            game_s: e.game_second,
            start_s: gomath::max(from_s, t - WHISTLE_LEAD_S),
            end_s: t + WHISTLE_TAIL_S,
            ..Default::default()
        };
        if let Some(n) = e.number {
            if e.kind != "auszeit" {
                sc.number = n;
            }
        }
        out.push(sc);
    }
    out
}

pub(crate) fn scenes(run_dir: &str, m: &Match, gs: &[GoalJson], shots: &[Shot], from_s: f64, to_s: f64) -> Vec<Scene> {
    let mut out = goal_scenes(gs, shots);
    // Without scoreboard readings the other events cannot be placed; the goals still can.
    if let Ok(rs) = hb_boardtime::read_readings(hb_gocompat::join_path(run_dir, "scoreboard.csv")) {
        out.extend(event_scenes(m, &hb_boardtime::clock_anchors(&rs, 0.05, 6.0), from_s, to_s));
    }
    let notes = notes(run_dir);
    for s in &mut out {
        s.caps = caps(m, s.game_s);
        if let Some(n) = notes.get(&s.seq).filter(|_| s.seq > 0) {
            s.label = format!("{} · {n}", s.label);
        }
    }
    // sort.SliceStable by StartS
    out.sort_by(|a, b| {
        if a.start_s < b.start_s {
            std::cmp::Ordering::Less
        } else if b.start_s < a.start_s {
            std::cmp::Ordering::Greater
        } else {
            std::cmp::Ordering::Equal
        }
    });
    out
}

/// notes: the coach's notes on the report scenes in scenes.json (viewer), by report line.
pub(crate) fn notes(run_dir: &str) -> HashMap<i64, String> {
    let Ok(b) = std::fs::read(hb_gocompat::join_path(run_dir, "scenes.json")) else { return HashMap::new() };
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(&b) else { return HashMap::new() };
    let mut out = HashMap::new();
    for s in v["scenes"].as_array().into_iter().flatten() {
        let (seq, kind) = (s["refs"]["event_seq"].as_i64().unwrap_or(0), s["kind"].as_str().unwrap_or(""));
        let c = s["comment"].as_str().unwrap_or("");
        // the report line's own scene, not the power play or attack around it
        if seq > 0 && !c.is_empty() && matches!(kind, "tor" | "7m" | "strafe" | "auszeit") {
            out.insert(seq, c.to_string());
        }
    }
    out
}

/// caps: players home and away may have on the court at game second s, PlayersOnCourt less
/// one per suspension or disqualification of the last SuspensionS seconds. The scene of
/// the penalty itself still has the player on the court.
pub(crate) fn caps(m: &Match, s: i64) -> [i64; 2] {
    let mut c = [PLAYERS_ON_COURT, PLAYERS_ON_COURT];
    for e in &m.events {
        if (e.kind == "zeitstrafe" || e.kind == "disqualifikation") && s > e.game_second && s <= e.game_second + SUSPENSION_S {
            if e.side == "heim" {
                c[0] -= 1;
            } else {
                c[1] -= 1;
            }
        }
    }
    c
}
