//! Human decisions and changes from the viewer: scene_edits.json (Go edits.go, extended by the
//! change scene-tagging).

use std::collections::HashMap;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use anyhow::{Result, anyhow};
use hb_gocompat::quote;
use serde::{Deserialize, Serialize};

use super::*;

// Review states of a scene (set by a human in the viewer).
pub const REVIEW_CONFIRMED: &str = "bestaetigt";
pub const REVIEW_REJECTED: &str = "verworfen";

/// Prefix of the key of a scene tagged in the viewer: hand:<n>.
pub const HAND_PREFIX: &str = "hand:";
/// Shortest scene (seconds): the end lies at least this far after the start.
pub const MIN_SCENE_S: f64 = 1.0;
/// A goal moved further than this keeps no shot position from goals.json (it belongs to the
/// old moment).
pub const MOVED_GOAL_S: f64 = 1.0;

/// Kinds a scene can have, in the order of the scene list, plus KIND_SCENE.
pub const KINDS: [&str; 11] = [
    KIND_ATTACK,
    KIND_GOAL,
    KIND_LOSS,
    KIND_SEVEN_M,
    KIND_PENALTY,
    KIND_POWER_PLAY,
    KIND_TIMEOUT,
    KIND_CROSS,
    KIND_DUEL,
    KIND_RETREAT,
    KIND_SCENE,
];

/// Edit is one human decision in scene_edits.json. Empty or missing fields mean "not
/// changed": a review status, a corner of the shot, the outcome of a ball loss, and (change
/// scene-tagging) times, kind, team, number, note and the shooter of a goal.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Edit {
    pub key: String,
    /// bestaetigt | verworfen
    #[serde(skip_serializing_if = "String::is_empty")]
    pub status: String,
    /// 1–9 like a numeric keypad (goals, misses)
    #[serde(skip_serializing_if = "hb_gocompat::is_zero_i64")]
    pub corner: i64,
    /// Ball losses: how the ball was lost, the shooter of a miss and his release point
    /// (court metres).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub outcome: String,
    #[serde(skip_serializing_if = "hb_gocompat::is_zero_i64")]
    pub shooter: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub xy: Option<[f64; 2]>,
    /// Video seconds set by hand (absolute, not an offset: they win over a new automatic
    /// placement).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_s: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_s: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub anchor_s: Option<f64>,
    /// One of KINDS.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// heim | gast | "" (no team)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub side: Option<String>,
    /// back number, 0 none
    #[serde(skip_serializing_if = "Option::is_none")]
    pub number: Option<i64>,
    /// the coach's note
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comment: Option<String>,
    /// Goals: the shooter picked in the video and his position at the take-off.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub goal_shooter: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub goal_xy: Option<[f64; 2]>,
    /// Goals and misses: zone, kind of shot and (misses) result by hand; they win over the
    /// computed ones ("" clears the kind of shot or the result).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub zone: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shot_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shot_result: Option<String>,
}

impl Edit {
    /// Whether the edit changes anything beyond review, corner and loss outcome.
    pub fn tags(&self) -> bool {
        self.start_s.is_some()
            || self.end_s.is_some()
            || self.anchor_s.is_some()
            || self.kind.is_some()
            || self.side.is_some()
            || self.number.is_some()
            || self.comment.is_some()
            || self.goal_shooter.is_some()
            || self.goal_xy.is_some()
    }

    /// Whether the edit changes nothing at all.
    pub fn is_empty(&self) -> bool {
        self.status.is_empty()
            && self.corner == 0
            && self.outcome.is_empty()
            && self.shooter == 0
            && self.xy.is_none()
            && self.zone.is_none()
            && self.shot_type.is_none()
            && self.shot_result.is_none()
            && !self.tags()
    }
}

/// EditsFile is the content of scene_edits.json (written by the viewer).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EditsFile {
    pub format_version: i64,
    #[serde(serialize_with = "hb_gocompat::nil_if_empty", deserialize_with = "hb_gocompat::null_as_empty")]
    pub edits: Vec<Edit>,
    /// Scenes tagged in the viewer, complete with key hand:<n>.
    #[serde(skip_serializing_if = "Vec::is_empty", deserialize_with = "hb_gocompat::null_as_empty")]
    pub added: Vec<Scene>,
    /// The n of the next hand:<n>; never given twice, also after a deletion.
    #[serde(skip_serializing_if = "hb_gocompat::is_zero_i64")]
    pub next_hand: i64,
}

/// Key identifies a scene independent of its running id: kind and line in the match report.
/// Attacks have no report line: side and start second instead.
pub fn key(s: &Scene) -> String {
    if s.kind == KIND_CROSS || s.kind == KIND_DUEL || s.kind == KIND_RETREAT || s.kind == KIND_LOSS {
        return pattern_key(s);
    }
    if s.kind == KIND_ATTACK {
        return format!("{}:{}:{}", s.kind, s.side, s.start_s.round() as i64);
    }
    format!("{}:{}", s.kind, s.refs.event_seq)
}

/// LoadEdits reads the decisions of scene_edits.json; a missing file means none.
pub fn load_edits(path: impl AsRef<Path>) -> Result<Vec<Edit>> {
    Ok(load_edits_file(path)?.edits)
}

/// load_edits_file reads and checks scene_edits.json; a missing file is an empty one.
pub fn load_edits_file(path: impl AsRef<Path>) -> Result<EditsFile> {
    let path = path.as_ref();
    let p = path.display().to_string();
    let b = match fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(EditsFile::default()),
        Err(e) => return Err(e.into()),
    };
    let f: EditsFile = serde_json::from_slice(&b).map_err(|e| anyhow!("{p}: {e}"))?;
    for e in &f.edits {
        check_edit(e).map_err(|m| anyhow!("{p}: {m}"))?;
    }
    for s in &f.added {
        check_added(s).map_err(|m| anyhow!("{p}: {m}"))?;
    }
    Ok(f)
}

fn check_edit(e: &Edit) -> std::result::Result<(), String> {
    let k = &e.key;
    if e.corner < 0 || e.corner > 9 {
        return Err(format!("Ecke {} bei {k} (1–9)", e.corner));
    }
    if !e.outcome.is_empty() && !valid_outcome(&e.outcome) {
        return Err(format!("unbekannter Ausgang {} bei {k}", quote(&e.outcome)));
    }
    if (!e.status.is_empty() && e.status != REVIEW_CONFIRMED && e.status != REVIEW_REJECTED) || e.is_empty() {
        return Err(format!("unbekannter Status {} bei {k}", quote(&e.status)));
    }
    if let Some(kind) = &e.kind
        && !KINDS.contains(&kind.as_str())
    {
        return Err(format!("unbekannte Art {} bei {k}", quote(kind)));
    }
    if let Some(side) = &e.side
        && !valid_side(side)
    {
        return Err(format!("unbekannte Seite {} bei {k}", quote(side)));
    }
    check_times(e.start_s, e.anchor_s, e.end_s).map_err(|m| format!("{m} bei {k}"))
}

fn check_added(s: &Scene) -> std::result::Result<(), String> {
    let k = &s.key;
    if hand_number(k).is_none() {
        return Err(format!("eigene Szene ohne Schlüssel hand:<n>: {}", quote(k)));
    }
    if !KINDS.contains(&s.kind.as_str()) {
        return Err(format!("unbekannte Art {} bei {k}", quote(&s.kind)));
    }
    if !valid_side(&s.side) {
        return Err(format!("unbekannte Seite {} bei {k}", quote(&s.side)));
    }
    check_times(Some(s.start_s), Some(s.anchor_s), Some(s.end_s)).map_err(|m| format!("{m} bei {k}"))
}

/// hand_number is the n of a key hand:<n>.
pub fn hand_number(key: &str) -> Option<i64> {
    key.strip_prefix(HAND_PREFIX)?.parse::<i64>().ok().filter(|n| *n > 0)
}

fn valid_side(side: &str) -> bool {
    matches!(side, "heim" | "gast" | "")
}

/// check_times: the given times keep start ≤ anchor ≤ end and the end at least MIN_SCENE_S
/// after the start.
fn check_times(start: Option<f64>, anchor: Option<f64>, end: Option<f64>) -> std::result::Result<(), String> {
    let bad = |v: Option<f64>| v.is_some_and(|v| !v.is_finite() || v < 0.0);
    if bad(start) || bad(anchor) || bad(end) {
        return Err("ungültige Zeit".into());
    }
    let le = |a: Option<f64>, b: Option<f64>| a.zip(b).is_none_or(|(a, b)| a <= b);
    if !le(start, anchor) || !le(anchor, end) || !le(start.map(|s| s + MIN_SCENE_S), end) {
        return Err(format!("Zeiten passen nicht zusammen (Beginn ≤ Moment ≤ Ende, mindestens {MIN_SCENE_S} s lang)"));
    }
    Ok(())
}

/// ApplyEdits applies the edits to the matching scenes (apply_edit) and returns the keys
/// without a scene.
pub fn apply_edits(sc: &mut [Scene], edits: &[Edit]) -> Vec<String> {
    let mut idx = HashMap::with_capacity(sc.len());
    for (i, s) in sc.iter().enumerate() {
        idx.insert(s.key.clone(), i);
    }
    let mut missing = Vec::new();
    for e in edits {
        let Some(&i) = idx.get(&e.key) else {
            missing.push(e.key.clone());
            continue;
        };
        sc[i] = apply_edit(&sc[i], e);
    }
    missing
}

/// apply_edit is `base` (a scene as `hb scenes` built it) with the edit applied; `auto`
/// keeps `base` when anything changed, so the viewer can reset single fields. The viewer
/// calls it as well: a change looks the same before and after the next `hb scenes`.
pub fn apply_edit(base: &Scene, e: &Edit) -> Scene {
    let mut base = base.clone();
    base.auto = None;
    let mut s = base.clone();
    if !e.status.is_empty() {
        s.review = e.status.clone();
        s.needs_review = false;
    }
    let mut retitle = false;
    if let Some(k) = e.kind.as_ref().filter(|k| **k != s.kind) {
        set_kind(&mut s, k);
        retitle = true;
    }
    if let Some(side) = e.side.as_ref().filter(|v| **v != s.side) {
        s.side = side.clone();
        retitle = true;
    }
    if let Some(n) = e.number.filter(|n| *n != number_of(&s)) {
        set_number(&mut s, n);
        retitle = true;
    }
    // the scorer of a report goal stays the report's; an own goal takes the picked shooter
    if s.kind == KIND_GOAL
        && !s.sources.iter().any(|x| x == SRC_REPORT)
        && let Some(n) = e.goal_shooter.filter(|n| *n > 0 && *n != number_of(&s))
    {
        set_number(&mut s, n);
        retitle = true;
    }
    if retitle {
        s.title = title_of(&s);
    }
    if s.kind == KIND_LOSS {
        apply_loss_edit(&mut s, e);
    }
    if e.corner > 0
        && (s.kind != KIND_LOSS || s.detail == OUTCOME_MISS)
        && let Some(sh) = s.shot.as_mut()
    {
        sh.corner = e.corner;
        sh.corner_source = CORNER_HAND.into();
    }
    set_times(&mut s, e.start_s, e.anchor_s, e.end_s);
    if s.kind == KIND_GOAL {
        apply_goal_shot(&mut s, &base, e);
    }
    apply_shot_fields(&mut s, e);
    if let Some(c) = &e.comment {
        s.comment = c.clone();
    }
    if s != base {
        s.auto = Some(Box::new(base));
    }
    s
}

/// set_times sets the given times; an edited moment outside the scene moves the nearer
/// bound, an end too close to the start moves the end ("Gültige Zeiten").
pub fn set_times(s: &mut Scene, start: Option<f64>, anchor: Option<f64>, end: Option<f64>) {
    let r = |v: f64| round(v.max(0.0));
    if let Some(v) = start {
        s.start_s = r(v);
    }
    if let Some(v) = end {
        s.end_s = r(v);
    }
    if let Some(v) = anchor {
        s.anchor_s = r(v);
    }
    if anchor.is_some() {
        s.start_s = s.start_s.min(s.anchor_s);
        s.end_s = s.end_s.max(s.anchor_s);
    }
    if s.end_s < s.start_s + MIN_SCENE_S {
        s.end_s = round(s.start_s + MIN_SCENE_S);
    }
    s.anchor_s = s.anchor_s.clamp(s.start_s, s.end_s);
}

/// set_kind changes the kind; the report line and the key stay, the fields of the old kind
/// go (detail, categories, the score and the shot of a goal).
fn set_kind(s: &mut Scene, kind: &str) {
    s.kind = kind.into();
    s.detail = String::new();
    s.categories = Vec::new();
    if kind != KIND_GOAL {
        s.score = String::new();
    }
    let keep = |sh: Shot| Shot { goal_x: sh.goal_x, defense: sh.defense, ..Default::default() };
    s.shot = match kind {
        KIND_GOAL => Some(s.shot.take().map(keep).unwrap_or_default()),
        KIND_LOSS => s.shot.take().map(keep),
        _ => None,
    };
    let role = role_of(kind);
    for p in &mut s.players {
        p.role = role.into();
    }
}

fn role_of(kind: &str) -> &'static str {
    match kind {
        KIND_GOAL => "schuetze",
        KIND_SEVEN_M | KIND_LOSS => "werfer",
        KIND_PENALTY => "bestraft",
        _ => "spieler",
    }
}

/// number_of is the first participant's number, 0 none.
pub fn number_of(s: &Scene) -> i64 {
    s.players.first().map_or(0, |p| p.number)
}

/// set_number sets the first participant (0 removes all).
fn set_number(s: &mut Scene, n: i64) {
    if n <= 0 {
        s.players.clear();
    } else if let Some(p) = s.players.first_mut() {
        p.number = n;
        p.track = 0;
    } else {
        s.players.push(Player { number: n, role: role_of(&s.kind).into(), track: 0 });
    }
}

/// apply_goal_shot: a shot position by hand wins; a position from goals.json belongs to the
/// computed moment and goes when the goal was moved away from it.
fn apply_goal_shot(s: &mut Scene, base: &Scene, e: &Edit) {
    let moved = (s.anchor_s - base.anchor_s).abs() > MOVED_GOAL_S;
    let sh = s.shot.get_or_insert_with(Shot::default);
    if moved && sh.source == SHOT_REPORT_TRACK {
        (sh.xy, sh.source, sh.zone, sh.dist_m) = (None, String::new(), String::new(), 0.0);
    }
    if let Some([x, y]) = e.goal_xy {
        if sh.goal_x == 0.0 {
            sh.goal_x = hb_court::HALF_X.copysign(x);
        }
        sh.xy = Some([round(x), round(y)]);
        sh.source = SHOT_HAND.into();
        sh.dist_m = (hb_gocompat::hypot(x - sh.goal_x, y) * 10.0).round() / 10.0;
        sh.zone = if s.detail == "7m_tor" { ZONE_SEVEN_M.into() } else { shot_zone(x, y, sh.goal_x).into() };
    }
    if moved || e.goal_xy.is_some() {
        s.categories = shot_categories(sh);
    }
}

/// apply_shot_fields sets zone, kind of shot and result by hand on a goal or a miss and
/// renews the shot categories.
fn apply_shot_fields(s: &mut Scene, e: &Edit) {
    if e.zone.is_none() && e.shot_type.is_none() && e.shot_result.is_none() {
        return;
    }
    let miss = s.kind == KIND_LOSS && s.detail == OUTCOME_MISS;
    if s.kind != KIND_GOAL && !miss {
        return;
    }
    let sh = s.shot.get_or_insert_with(Shot::default);
    if let Some(z) = e.zone.as_ref().filter(|z| ZONES.contains(&z.as_str())) {
        sh.zone = z.clone();
    }
    if let Some(t) = e.shot_type.as_ref().filter(|t| t.is_empty() || SHOT_TYPES.contains(&t.as_str())) {
        sh.shot_type = t.clone();
    }
    if miss && let Some(r) = e.shot_result.as_ref().filter(|r| r.is_empty() || MISS_RESULTS.contains(&r.as_str())) {
        sh.result = r.clone();
    }
    s.categories = shot_categories(sh);
}

/// title_of builds the title from kind, team, number and (goals) score, as the automatic
/// scenes name them: "Tor Heim #34 · 1:0", "Angriff Gast", "Szene".
pub fn title_of(s: &Scene) -> String {
    if s.kind == KIND_LOSS {
        return loss_title(s);
    }
    let mut t = match s.kind.as_str() {
        KIND_GOAL => goal_label(&s.detail).to_string(),
        KIND_SEVEN_M => "7m".into(),
        KIND_PENALTY if !s.detail.is_empty() => penalty_label(&s.detail),
        KIND_PENALTY => "Strafe".into(),
        KIND_POWER_PLAY => "Überzahl".into(),
        KIND_TIMEOUT => "Auszeit".into(),
        KIND_ATTACK => "Angriff".into(),
        KIND_CROSS => "Kreuzen".into(),
        KIND_DUEL => "1:1".into(),
        KIND_RETREAT => "Rückzug".into(),
        _ => "Szene".into(),
    };
    if !s.side.is_empty() {
        t += &format!(" {}", side_label(&s.side));
    }
    let n = number_of(s);
    if n > 0 {
        t += &format!(" #{n}");
    }
    if s.kind == KIND_SEVEN_M && s.detail == "7m_kein_tor" {
        t += " vergeben";
    }
    if s.kind == KIND_GOAL && !s.score.is_empty() {
        t += &format!(" · {}", s.score);
    }
    t
}

/// default_range is the stretch a quickly tagged scene gets around the playhead: seconds
/// before and after ("Standardbereich je Art").
pub fn default_range(kind: &str) -> (f64, f64) {
    match kind {
        KIND_GOAL | KIND_SEVEN_M | KIND_LOSS => (8.0, 3.0),
        KIND_PENALTY => (10.0, 3.0),
        KIND_ATTACK => (20.0, 2.0),
        KIND_CROSS | KIND_DUEL | KIND_RETREAT => (3.0, 3.0),
        KIND_TIMEOUT => (0.0, TIMEOUT_DEFAULT_S),
        KIND_POWER_PLAY => (0.0, POWER_PLAY_GAME_S as f64),
        _ => (5.0, 5.0),
    }
}

/// Hand is what the tag menu asks for a new scene.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Hand {
    pub kind: String,
    /// heim | gast | ""
    pub side: String,
    /// 0 none
    pub number: i64,
    pub comment: String,
}

/// hand_scene is scene n tagged in the viewer: the stretch [start, end] with its moment,
/// sources [hand], confidence 1, nothing to review.
pub fn hand_scene(n: i64, h: &Hand, start: f64, anchor: f64, end: f64) -> Scene {
    let mut s = Scene {
        key: format!("{HAND_PREFIX}{n}"),
        kind: h.kind.clone(),
        side: h.side.clone(),
        comment: h.comment.clone(),
        sources: vec![SRC_HAND.into()],
        confidence: 1.0,
        ..Default::default()
    };
    set_number(&mut s, h.number);
    if s.kind == KIND_GOAL {
        s.shot = Some(Shot::default());
    }
    set_times(&mut s, Some(start), Some(anchor), Some(end));
    s.title = title_of(&s);
    s
}

/// with_added inserts the scenes tagged in the viewer, sorts by start and numbers the ids
/// again (the keys stay).
pub fn with_added(sc: &mut Vec<Scene>, added: &[Scene]) {
    for a in added {
        let mut a = a.clone();
        a.sources = vec![SRC_HAND.into()];
        a.confidence = 1.0;
        a.needs_review = false;
        a.auto = None;
        sc.push(a);
    }
    renumber(sc);
}

/// The game time at video second `t`, taken from the nearest attack (its game time is the
/// one of its start) at most two minutes away; "" without one. The viewer uses it for own
/// scenes until `hb scenes` reads it from the clock.
pub fn game_time_near(sc: &[Scene], t: f64) -> String {
    let parse = |g: &str| {
        let (m, s) = g.split_once(':')?;
        Some(m.parse::<i64>().ok()? * 60 + s.parse::<i64>().ok()?)
    };
    let best = sc
        .iter()
        .filter(|s| s.kind == KIND_ATTACK)
        .filter_map(|s| Some((s, parse(&s.game_time)?)))
        .filter(|(s, _)| (s.start_s - t).abs() <= 120.0)
        .min_by(|a, b| (a.0.start_s - t).abs().total_cmp(&(b.0.start_s - t).abs()));
    let Some((s, g)) = best else { return String::new() };
    let g = (g + (t - s.start_s).round() as i64).max(0);
    format!("{:02}:{:02}", g / 60, g % 60)
}

/// renumber sorts by start (stable) and sets the ids 1, 2, …
pub fn renumber(sc: &mut [Scene]) {
    sc.sort_by(|a, b| a.start_s.total_cmp(&b.start_s));
    for (i, s) in sc.iter_mut().enumerate() {
        s.id = i as i64 + 1;
    }
}
