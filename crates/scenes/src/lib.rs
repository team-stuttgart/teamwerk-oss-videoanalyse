//! Builds the scene list of a run (scenes.json) from the match report, the game clock of the
//! scoreboard and the goal search (goals.json): one scene per report event inside the video
//! range, with video times, category, sources and confidence. No OpenCV. Port of
//! internal/scenes.

use std::collections::BTreeMap;

use hb_boardtime::ClockAnchor;
use hb_events::Event;
use hb_goals::Goal;
use serde::{Deserialize, Serialize};

mod attacks;
mod edits;
mod losses;
mod pattern_scenes;
mod retreat;
mod run;
mod shot;

pub use attacks::*;
pub use edits::*;
pub use losses::*;
pub use pattern_scenes::*;
pub use retreat::*;
pub use run::*;
pub use shot::*;

// Scene kinds.
pub const KIND_GOAL: &str = "tor";
/// 7m without a goal
pub const KIND_SEVEN_M: &str = "7m";
pub const KIND_PENALTY: &str = "strafe";
pub const KIND_TIMEOUT: &str = "auszeit";
pub const KIND_POWER_PLAY: &str = "ueberzahl";
/// a scene tagged in the viewer without a meaning for the statistics
pub const KIND_SCENE: &str = "szene";

// Sources of a scene.
pub const SRC_REPORT: &str = "bericht";
pub const SRC_BOARD: &str = "tafel";
pub const SRC_CLOCK: &str = "uhr";
pub const SRC_VIDEO: &str = "video";
/// tagged in the viewer (scene_edits.json, list `added`)
pub const SRC_HAND: &str = "hand";

// Windows around the anchor (video seconds).
/// around the shot moment
pub const GOAL_BEFORE_S: f64 = 8.0;
pub const GOAL_AFTER_S: f64 = 3.0;
/// around the report time (the board changes after the shot)
pub const CLOCK_GOAL_BEFORE_S: f64 = 10.0;
pub const CLOCK_GOAL_AF_S: f64 = 2.0;
pub const SEVEN_M_BEFORE_S: f64 = 8.0;
pub const SEVEN_M_AFTER_S: f64 = 3.0;
pub const PENALTY_BEFORE_S: f64 = 10.0;
pub const PENALTY_AFTER_S: f64 = 3.0;
/// when the clock is not seen running again
pub const TIMEOUT_DEFAULT_S: f64 = 60.0;
/// longer is not a timeout but a gap in the readings
pub const TIMEOUT_MAX_S: f64 = 180.0;
/// a time penalty lasts two minutes of game time
pub const POWER_PLAY_GAME_S: i64 = 120;

// Confidence levels (design.md) and the review threshold.
/// goal with its score change on the board
pub const CONF_BOARD: f64 = 0.95;
/// goal in goals.json, but no score change found
pub const CONF_NO_BOARD: f64 = 0.6;
/// clock anchor within CLOCK_NEAR_S game seconds
pub const CONF_CLOCK_NEAR: f64 = 0.85;
/// within CLOCK_MID_S
pub const CONF_CLOCK_MID: f64 = 0.6;
pub const CONF_CLOCK_FAR: f64 = 0.4;
pub const CLOCK_NEAR_S: f64 = 30.0;
pub const CLOCK_MID_S: f64 = 120.0;
pub const REVIEW_BELOW: f64 = 0.75;

/// Player is a participant of a scene (no names: the report's names stay out of scenes.json).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Player {
    pub number: i64,
    /// schuetze | werfer | bestraft
    pub role: String,
    /// track in tracks.csv, 0 = unknown
    #[serde(skip_serializing_if = "hb_gocompat::is_zero_i64")]
    pub track: i64,
}

/// Refs point to the files the scene comes from.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Refs {
    pub event_seq: i64,
    #[serde(skip_serializing_if = "hb_gocompat::is_zero_i64")]
    pub goal_seq: i64,
}

/// Scene is one entry of scenes.json.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Scene {
    pub id: i64,
    /// <kind>:<event_seq>, stable across runs
    pub key: String,
    pub kind: String,
    /// report kind: tor, 7m_tor, 7m_kein_tor, zeitstrafe, …
    pub detail: String,
    /// heim | gast
    pub side: String,
    pub start_s: f64,
    pub end_s: f64,
    pub anchor_s: f64,
    pub game_time: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub score: String,
    pub title: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub players: Vec<Player>,
    #[serde(serialize_with = "hb_gocompat::nil_if_empty", deserialize_with = "hb_gocompat::null_as_empty")]
    pub sources: Vec<String>,
    pub confidence: f64,
    pub needs_review: bool,
    /// "" | bestaetigt | verworfen (scene_edits.json)
    #[serde(skip_serializing_if = "String::is_empty")]
    pub review: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// the coach's note from the viewer (`note` holds the automatic hints)
    #[serde(skip_serializing_if = "String::is_empty")]
    pub comment: String,
    /// attacks: type first, then ueberzahl/unterzahl, gegen_…; goals: zone, gegen_…
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub categories: Vec<String>,
    /// goals only
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shot: Option<Shot>,
    pub refs: Refs,
    /// The automatic state of a scene changed in the viewer, as `hb scenes` built it: the
    /// viewer resets single fields from it and applies the edits to it again.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto: Option<Box<Scene>>,
}

impl Scene {
    /// Whether the coach tagged this scene in the viewer ("hand:<n>").
    pub fn own(&self) -> bool {
        self.key.starts_with(edits::HAND_PREFIX)
    }

    /// label is the title with the coach's note: "Szene · Abwehr zu passiv".
    pub fn label(&self) -> String {
        if self.comment.is_empty() { self.title.clone() } else { format!("{} · {}", self.title, self.comment) }
    }
}

/// Input of build.
#[derive(Debug, Clone, Default)]
pub struct Input {
    pub events: Vec<Event>,
    pub clock: Vec<ClockAnchor>,
    /// empty without goals.json
    pub goals: Vec<Goal>,
    /// video range of the run
    pub start_s: f64,
    pub end_s: f64,
    /// Attacks from phases.json (empty without the file).
    pub attacks: Vec<AttackIn>,
    /// Shots from shots.json by report seq.
    pub shots: BTreeMap<i64, hb_shots::Shot>,
    /// Defence formations from stats/formations.csv.
    pub formations: Vec<FormationIn>,
    /// Patterns from the player paths (empty without tracks.csv or phases.json).
    pub patterns: Vec<hb_patterns::Pattern>,
    /// Retreats after ball losses (empty without tracks.csv or phases.json).
    pub retreats: Vec<hb_patterns::Retreat>,
    /// the goal each side attacks (±20) per half; missing sides are taken from the goals.
    pub goal_x: Vec<hb_goals::Half>,
    /// suggested corner (1–9) per report seq from corners.json
    pub corners: BTreeMap<i64, i64>,
}

/// Result of build.
#[derive(Debug, Clone, Default)]
pub struct BuildResult {
    pub scenes: Vec<Scene>,
    /// report events whose time lies outside the video range (or has no clock)
    pub outside: i64,
}

/// Build turns the report events into scenes.
pub fn build(mut inp: Input) -> BuildResult {
    let by_seq: BTreeMap<i64, Goal> = inp.goals.iter().map(|g| (g.seq, g.clone())).collect();
    inp.clock = consistent_clock(&inp.clock);
    inp.clock = with_goal_anchors(&inp.clock, &inp.events, &inp.goals);
    let mut res = BuildResult::default();
    let (start, end) = (inp.start_s, inp.end_s);
    let in_range = |t: f64| t >= start && t <= end;
    let add = |res: &mut BuildResult, mut s: Scene| {
        s.start_s = round(s.start_s.max(start));
        s.end_s = round(s.end_s.min(end));
        s.anchor_s = round(s.anchor_s.max(s.start_s).min(s.end_s));
        s.confidence = round(s.confidence);
        s.needs_review = s.confidence < REVIEW_BELOW;
        res.scenes.push(s);
    };
    for e in &inp.events {
        let sc = if e.is_goal() {
            goal_scene(e, &by_seq, &inp.clock).map(|mut s| {
                let g = by_seq.get(&e.seq);
                let mut sh = goal_shot(e, &s, g, inp.shots.get(&e.seq), &inp.formations);
                if let Some(&c) = inp.corners.get(&e.seq).filter(|_| sh.corner == 0) {
                    sh.corner = c;
                    sh.corner_source = CORNER_SUGGESTED.into();
                }
                s.categories = shot_categories(&sh);
                s.shot = Some(sh);
                s
            })
        } else {
            clock_scene(e, &inp.clock)
        };
        let Some(s) = sc.filter(|s| in_range(s.anchor_s)) else {
            res.outside += 1;
            continue;
        };
        let pen = s.clone();
        add(&mut res, s);
        if e.kind == "zeitstrafe"
            && let Some(pp) = power_play(e, &pen, &inp.clock, end)
        {
            add(&mut res, pp);
        }
    }
    let report = res.scenes.clone();
    for a in &inp.attacks {
        if a.end_s < start || a.start_s > end {
            continue;
        }
        let mut as_ = attack_scene(a, &report, &inp.clock);
        let f = formation_over(&inp.formations, other_side(&a.side), a.start_s, a.end_s);
        if !f.is_empty() {
            as_.categories.push(defense_category(&f));
        }
        add(&mut res, as_);
        let last = res.scenes.last_mut().unwrap();
        last.needs_review = last.needs_review || a.needs_review;
        let last = last.clone();
        if let Some(ls) = loss_scene(a, &last, goal_x_of(&inp, &a.side, a.end_s), end, &inp.formations, &inp.clock) {
            add(&mut res, ls);
        }
    }
    for p in &inp.patterns {
        if p.at_s >= start && p.at_s <= end {
            add(&mut res, pattern_scene(p, &inp.clock));
        }
    }
    for r in &inp.retreats {
        if r.at_s >= start && r.at_s <= end {
            add(&mut res, retreat_scene(r, &inp.clock));
        }
    }
    set_shot_types(&mut res.scenes);
    res.scenes.sort_by(|a, b| a.start_s.partial_cmp(&b.start_s).unwrap());
    for (i, s) in res.scenes.iter_mut().enumerate() {
        s.id = i as i64 + 1;
        s.key = key(s);
    }
    res
}

/// set_shot_types gives goals and misses at the end of a fast break or second wave that kind
/// of shot (design.md D2); 7m goals keep none.
pub(crate) fn set_shot_types(scenes: &mut [Scene]) {
    let attacks: Vec<(String, f64, f64, &'static str)> = scenes
        .iter()
        .filter(|s| s.kind == KIND_ATTACK)
        .filter_map(|s| {
            let t = shot_type_of_attack(s.categories.first()?);
            (!t.is_empty()).then(|| (s.side.clone(), s.start_s, s.end_s, t))
        })
        .collect();
    for s in scenes.iter_mut() {
        let shot_scene = (s.kind == KIND_GOAL && s.detail != "7m_tor") || (s.kind == KIND_LOSS && s.detail == OUTCOME_MISS);
        if !shot_scene {
            continue;
        }
        let Some(t) = attacks
            .iter()
            .find(|(side, a, b, _)| *side == s.side && s.anchor_s >= *a - 0.5 && s.anchor_s <= *b + 0.5)
            .map(|x| x.3)
        else {
            continue;
        };
        if let Some(sh) = s.shot.as_mut()
            && sh.shot_type.is_empty()
        {
            sh.shot_type = t.into();
            if !s.categories.iter().any(|c| c == t) {
                s.categories.push(t.into());
            }
        }
    }
}

/// goal_x_of is the goal side attacks at t: from inp.goal_x, else from the nearest goal of
/// that side.
fn goal_x_of(inp: &Input, side: &str, t: f64) -> f64 {
    let x = hb_goals::goal_x_at(&inp.goal_x, side, t);
    if x != 0.0 {
        return x;
    }
    let near = |g: &&Goal| (g.goal_s - t).abs();
    inp.goals
        .iter()
        .filter(|g| g.side == side && g.attack_goal_x != 0.0)
        .min_by(|a, b| near(a).total_cmp(&near(b)))
        .map(|g| g.attack_goal_x)
        .unwrap_or(0.0)
}

/// goal_scene places a goal: shot moment or board window from goals.json, else the clock.
fn goal_scene(e: &Event, by_seq: &BTreeMap<i64, Goal>, clock: &[ClockAnchor]) -> Option<Scene> {
    let mut s = base(e, KIND_GOAL);
    s.score = score(e);
    s.title = format!("{} {} #{} · {}", goal_label(&e.kind), side_label(&e.side), num(e), s.score);
    let mut p = Player { number: num(e), role: "schuetze".into(), track: 0 };
    if let Some(g) = by_seq.get(&e.seq)
        && (g.goal_s >= 0.0 || g.window_to > g.window_from)
    {
        s.refs.goal_seq = g.seq;
        if g.report_track > 0 {
            p.track = g.report_track;
        }
        if g.goal_s >= 0.0 {
            (s.anchor_s, s.start_s, s.end_s) = (g.goal_s, g.goal_s - GOAL_BEFORE_S, g.goal_s + GOAL_AFTER_S);
        } else {
            (s.start_s, s.end_s) = (g.window_from, g.window_to);
            s.anchor_s = g.window_from.max(g.window_to - hb_goals::BOARD_LAG_S / 2.0);
        }
        if g.board_before_s >= 0.0 {
            s.sources.push(SRC_BOARD.into());
            s.confidence = CONF_BOARD;
        } else {
            s.sources.push(SRC_CLOCK.into());
            s.confidence = CONF_NO_BOARD;
            s.note = "kein Standwechsel auf der Tafel gefunden".into();
        }
        if g.goal_s >= 0.0 {
            s.sources.push(SRC_VIDEO.into());
        }
        s.players = vec![p];
        return Some(s);
    }
    let (t, conf) = via_clock(clock, e.game_second)?;
    (s.anchor_s, s.start_s, s.end_s) = (t, t - CLOCK_GOAL_BEFORE_S, t + CLOCK_GOAL_AF_S);
    s.sources.push(SRC_CLOCK.into());
    s.confidence = conf;
    s.players = vec![p];
    Some(s)
}

/// clock_scene places a 7m, penalty or timeout through the game clock.
fn clock_scene(e: &Event, clock: &[ClockAnchor]) -> Option<Scene> {
    let (t, conf) = via_clock(clock, e.game_second)?;
    let mut s;
    match e.kind.as_str() {
        "7m_kein_tor" => {
            s = base(e, KIND_SEVEN_M);
            s.title = format!("7m {} #{} vergeben", side_label(&e.side), num(e));
            s.players = vec![Player { number: num(e), role: "werfer".into(), track: 0 }];
            (s.start_s, s.end_s) = (t - SEVEN_M_BEFORE_S, t + SEVEN_M_AFTER_S);
        }
        "auszeit" => {
            s = base(e, KIND_TIMEOUT);
            s.title = format!("Auszeit {}", side_label(&e.side));
            (s.start_s, s.end_s) = (t, t + TIMEOUT_DEFAULT_S);
            match clock_runs_again(clock, e.game_second, t) {
                Some(end) => s.end_s = end,
                None => s.note = "Wiederanlauf der Uhr nicht gesehen, Dauer geschätzt".into(),
            }
        }
        _ => {
            // zeitstrafe, verwarnung, disqualifikation
            s = base(e, KIND_PENALTY);
            s.title = format!("{} {} #{}", penalty_label(&e.kind), side_label(&e.side), num(e));
            s.players = vec![Player { number: num(e), role: "bestraft".into(), track: 0 }];
            (s.start_s, s.end_s) = (t - PENALTY_BEFORE_S, t + PENALTY_AFTER_S);
        }
    }
    s.anchor_s = t;
    s.sources.push(SRC_CLOCK.into());
    s.confidence = conf;
    Some(s)
}

/// power_play is the two minutes of a time penalty for the other side.
fn power_play(e: &Event, pen: &Scene, clock: &[ClockAnchor], end_s: f64) -> Option<Scene> {
    let (end, conf) = via_clock(clock, e.game_second + POWER_PLAY_GAME_S)?;
    if end <= pen.anchor_s {
        return None;
    }
    let other = if e.side == "heim" { "gast" } else { "heim" };
    let mut s = Scene {
        kind: KIND_POWER_PLAY.into(),
        detail: e.kind.clone(),
        side: other.into(),
        game_time: e.game_time(),
        start_s: pen.anchor_s,
        anchor_s: pen.anchor_s,
        end_s: end,
        title: format!("Überzahl {} ({} #{})", side_label(other), side_label(&e.side), num(e)),
        sources: vec![SRC_REPORT.into(), SRC_CLOCK.into()],
        confidence: conf.min(pen.confidence),
        refs: Refs { event_seq: e.seq, goal_seq: 0 },
        ..Default::default()
    };
    if end > end_s {
        s.note = "endet nach dem Videobereich".into();
    }
    Some(s)
}

// The clock filter lives in boardtime (also used by the goal search).
pub use hb_boardtime::{CLOCK_MIN_SUPPORT, CLOCK_OFFSET_TOL_S, CLOCK_SUPPORT_S, consistent_clock};

fn sorted_by_video(clock: &[ClockAnchor]) -> Vec<ClockAnchor> {
    let mut as_ = clock.to_vec();
    hb_gocompat::sort::slice(&mut as_, |a, b| a.video_s < b.video_s);
    as_
}

/// A goal anchor counts only where no clock anchor lies within this many game seconds.
pub const GOAL_ANCHOR_GAP_S: i64 = 30;

/// with_goal_anchors adds the goals found on the board (score change and shot moment) as
/// anchors of the game clock where the clock itself was not read: report game second at the
/// shot. Penalties, 7m and timeouts between two such goals then land between them instead of
/// following a sparse, misread clock (Frid/Mühl 19.12.: clock read in 8 % of the frames, 50
/// of 54 goals on the board). Where the clock was read, it stays the only source.
fn with_goal_anchors(clock: &[ClockAnchor], events: &[Event], goals: &[Goal]) -> Vec<ClockAnchor> {
    let mut out = clock.to_vec();
    for g in goals {
        if g.goal_s < 0.0 || g.board_after_s < 0.0 {
            continue;
        }
        let Some(e) = events.iter().find(|e| e.seq == g.seq) else { continue };
        if clock.iter().any(|a| (a.game_s - e.game_second).abs() <= GOAL_ANCHOR_GAP_S) {
            continue;
        }
        out.push(ClockAnchor { video_s: g.goal_s, game_s: e.game_second });
    }
    sorted_by_video(&out)
}

/// via_clock maps a game second to video time and grades the confidence by how far the
/// nearest clock anchor lies in game time.
fn via_clock(clock: &[ClockAnchor], game_s: i64) -> Option<(f64, f64)> {
    let (t, away) = hb_boardtime::to_video_near(clock, game_s as f64)?;
    Some(if away <= CLOCK_NEAR_S {
        (t, CONF_CLOCK_NEAR)
    } else if away <= CLOCK_MID_S {
        (t, CONF_CLOCK_MID)
    } else {
        (t, CONF_CLOCK_FAR)
    })
}

/// clock_runs_again: the end of a timeout at game second game_s that started at video time
/// start_s: the first running-clock anchor later than the stop with a game second ≥ game_s,
/// minus the clock time that has run since.
fn clock_runs_again(clock: &[ClockAnchor], game_s: i64, start_s: f64) -> Option<f64> {
    for a in sorted_by_video(clock) {
        if a.game_s < game_s || a.video_s <= start_s {
            continue;
        }
        let end = a.video_s - (a.game_s - game_s) as f64;
        // The clock ran right on (no stop seen) or the readings have a long gap.
        if end - start_s < 5.0 || end - start_s > TIMEOUT_MAX_S {
            return None;
        }
        return Some(end);
    }
    None
}

fn base(e: &Event, kind: &str) -> Scene {
    Scene {
        kind: kind.into(),
        detail: e.kind.clone(),
        side: e.side.clone(),
        game_time: e.game_time(),
        sources: vec![SRC_REPORT.into()],
        refs: Refs { event_seq: e.seq, goal_seq: 0 },
        ..Default::default()
    }
}

fn num(e: &Event) -> i64 {
    e.number.unwrap_or(0)
}

fn score(e: &Event) -> String {
    match (e.score_home, e.score_guest) {
        (Some(h), Some(g)) => format!("{h}:{g}"),
        _ => String::new(),
    }
}

pub(crate) fn side_label(side: &str) -> &'static str {
    if side == "heim" { "Heim" } else { "Gast" }
}

pub(crate) fn goal_label(kind: &str) -> &'static str {
    if kind == "7m_tor" { "7m-Tor" } else { "Tor" }
}

pub(crate) fn penalty_label(kind: &str) -> String {
    match kind {
        "zeitstrafe" => "2 min".into(),
        "verwarnung" => "Verwarnung".into(),
        "disqualifikation" => "Disqualifikation".into(),
        k => k.into(),
    }
}

pub(crate) fn round(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

#[cfg(test)]
mod tests;
