//! Shot position, zone, corner and defence of goal scenes (Go shots.go).

use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use anyhow::{Result, anyhow};
use hb_court as court;
use hb_events::Event;
use hb_goals::Goal;
use serde::{Deserialize, Serialize};

use super::{Scene, round};

// Shot zones (Shot.zone and a category of the goal scene), 10 in all. Left and right as seen
// by the shooter. Merging left, centre and right gives the EHF categories wing, 6 m, 9 m, 7m.
pub const ZONE_SEVEN_M: &str = "7m";
pub const ZONE_WING_LEFT: &str = "aussen_links";
pub const ZONE_WING_RIGHT: &str = "aussen_rechts";
pub const ZONE_SIX_LEFT: &str = "6m_links";
pub const ZONE_SIX_CENTRE: &str = "6m_mitte";
pub const ZONE_SIX_RIGHT: &str = "6m_rechts";
pub const ZONE_BACK_LEFT: &str = "rueckraum_links";
pub const ZONE_BACK_CENTRE: &str = "rueckraum_mitte";
pub const ZONE_BACK_RIGHT: &str = "rueckraum_rechts";
/// LONG_SHOT_M and further
pub const ZONE_LONG: &str = "fernwurf";
/// All zones in display order.
pub const ZONES: [&str; 10] = [
    ZONE_WING_LEFT,
    ZONE_SIX_LEFT,
    ZONE_SIX_CENTRE,
    ZONE_SIX_RIGHT,
    ZONE_WING_RIGHT,
    ZONE_BACK_LEFT,
    ZONE_BACK_CENTRE,
    ZONE_BACK_RIGHT,
    ZONE_LONG,
    ZONE_SEVEN_M,
];

// Zone limits (design.md D1): distance from the goal centre, angle to the goal line as seen
// by the shooter (0° at his left, 90° straight in front of the goal).
pub const LONG_SHOT_M: f64 = 13.0;
/// the 9 m line: closer is the 6 m area or a wing
pub const NEAR_M: f64 = 9.0;
/// closer to the goal line than this angle (on either side): a wing
pub const WING_DEG: f64 = 32.0;
/// half width of the centre in the 6 m area
pub const SIX_CENTRE_DEG: f64 = 18.0;
/// half width of the centre in the back court
pub const BACK_CENTRE_DEG: f64 = 25.0;

// Kinds of shot (Shot.shot_type, also a category); "" a set attack.
pub const SHOT_FAST_BREAK: &str = "gegenstoss";
pub const SHOT_SECOND_WAVE: &str = "zweite_welle";
pub const SHOT_BREAKTHROUGH: &str = "durchbruch";
pub const SHOT_EMPTY_GOAL: &str = "leeres_tor";
pub const SHOT_TYPES: [&str; 4] = [SHOT_FAST_BREAK, SHOT_SECOND_WAVE, SHOT_BREAKTHROUGH, SHOT_EMPTY_GOAL];

// Results of a shot (Shot.result); goals are always SHOT_RESULT_GOAL, a miss may stay unknown.
pub const SHOT_RESULT_GOAL: &str = "tor";
pub const SHOT_RESULT_SAVED: &str = "gehalten";
pub const SHOT_RESULT_WIDE: &str = "vorbei";
pub const SHOT_RESULT_BLOCKED: &str = "geblockt";
pub const MISS_RESULTS: [&str; 3] = [SHOT_RESULT_SAVED, SHOT_RESULT_WIDE, SHOT_RESULT_BLOCKED];
const DEFENSE_SHARE: f64 = 1.0 / 3.0;

// Sources of a shot position and corner.
/// shots.json (hb shots)
pub const SHOT_RECORDED: &str = "erfasst";
/// goals.json: the report scorer on his track
pub const SHOT_REPORT_TRACK: &str = "bericht-weg";
pub const SHOT_SEVEN_M_MARK: &str = "7m-punkt";
/// scene_edits.json (viewer)
pub const CORNER_HAND: &str = "hand";
/// corners.json (hb corners): the ball seen in the goal, to confirm
pub const CORNER_SUGGESTED: &str = "vorschlag";
/// shot position set in the viewer (misses)
pub const SHOT_HAND: &str = "hand";

/// Shot is the throw of a goal scene.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shot {
    /// shot position, court metres: the take-off, outside the goal area
    #[serde(skip_serializing_if = "Option::is_none")]
    pub xy: Option<[f64; 2]>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub source: String,
    /// attacked goal (±20), 0 unknown
    #[serde(skip_serializing_if = "hb_gocompat::is_zero_f64")]
    pub goal_x: f64,
    /// from the goal centre
    #[serde(skip_serializing_if = "hb_gocompat::is_zero_f64")]
    pub dist_m: f64,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub zone: String,
    /// 1–9 like a numeric keypad, 0 unknown
    #[serde(skip_serializing_if = "hb_gocompat::is_zero_i64")]
    pub corner: i64,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub corner_source: String,
    /// formation of the defence: 6:0, 5:1, 3:2:1
    #[serde(skip_serializing_if = "String::is_empty")]
    pub defense: String,
    /// one of SHOT_TYPES, "" a set attack
    #[serde(skip_serializing_if = "String::is_empty")]
    pub shot_type: String,
    /// SHOT_SHOT_RESULT_GOAL or one of MISS_RESULTS, "" unknown
    #[serde(skip_serializing_if = "String::is_empty")]
    pub result: String,
}

/// ShotZone classifies a shot position (x, y) against the goal at goal_x (±20).
pub fn shot_zone(x: f64, y: f64, goal_x: f64) -> &'static str {
    let d = hb_gocompat::hypot(x - goal_x, y);
    // attacking +x, the shooter's left is +y
    let left = if goal_x < 0.0 { -y } else { y };
    let depth = (goal_x - x).abs();
    // 0° along the goal line at the shooter's left, 90° in front of the goal, 180° right
    let w = depth.atan2(left).to_degrees();
    let side = |half: f64, l: &'static str, c: &'static str, r: &'static str| {
        if w < 90.0 - half {
            l
        } else if w <= 90.0 + half {
            c
        } else {
            r
        }
    };
    if d >= LONG_SHOT_M {
        ZONE_LONG
    } else if d < NEAR_M {
        if w < WING_DEG {
            ZONE_WING_LEFT
        } else if w > 180.0 - WING_DEG {
            ZONE_WING_RIGHT
        } else {
            side(SIX_CENTRE_DEG, ZONE_SIX_LEFT, ZONE_SIX_CENTRE, ZONE_SIX_RIGHT)
        }
    } else {
        side(BACK_CENTRE_DEG, ZONE_BACK_LEFT, ZONE_BACK_CENTRE, ZONE_BACK_RIGHT)
    }
}

/// shot_type_of_attack: the kind of shot an attack type gives (fast break, second wave).
pub fn shot_type_of_attack(attack_type: &str) -> &'static str {
    match attack_type {
        crate::CAT_COUNTER => SHOT_FAST_BREAK,
        crate::CAT_WAVE => SHOT_SECOND_WAVE,
        _ => "",
    }
}

pub use hb_shotgeo::corner_from_goal;

/// FormationIn is a defence phase from stats/formations.csv (hb stats).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FormationIn {
    pub team: String,
    pub from_s: f64,
    pub to_s: f64,
    pub formation: String,
}

/// known: formations that count; "andere" is unknown.
fn known_formation(f: &str) -> bool {
    matches!(f, "6:0" | "5:1" | "4:2" | "3:3" | "3:2:1" | "1:5")
}

/// DefenseCategory is the category of a formation: gegen_6_0 etc.
pub fn defense_category(f: &str) -> String {
    format!("gegen_{}", f.replace(':', "_"))
}

/// formation_at is the known formation of team at video second t ("" none).
pub(crate) fn formation_at(fs: &[FormationIn], team: &str, t: f64) -> String {
    fs.iter()
        .find(|f| f.team == team && t >= f.from_s && t <= f.to_s && known_formation(&f.formation))
        .map(|f| f.formation.clone())
        .unwrap_or_default()
}

/// formation_over is the known formation of team with the longest overlap with [a, b], if it
/// covers at least a third of it.
pub(crate) fn formation_over(fs: &[FormationIn], team: &str, a: f64, b: f64) -> String {
    let (mut best, mut best_s) = (String::new(), (b - a) * DEFENSE_SHARE);
    for f in fs {
        let ov = b.min(f.to_s) - a.max(f.from_s);
        if f.team == team && known_formation(&f.formation) && ov >= best_s && ov > 0.0 {
            best = f.formation.clone();
            best_s = ov;
        }
    }
    best
}

pub(crate) fn other_side(side: &str) -> &'static str {
    if side == "heim" { "gast" } else { "heim" }
}

/// goal_shot builds the shot of a goal scene from shots.json (rec), goals.json (g) and the
/// 7m mark.
pub(crate) fn goal_shot(e: &Event, s: &Scene, g: Option<&Goal>, rec: Option<&hb_shots::Shot>, fs: &[FormationIn]) -> Shot {
    let mut sh = Shot::default();
    let is7m = e.kind == "7m_tor";
    if let Some(g) = g {
        sh.goal_x = g.attack_goal_x;
    }
    if sh.goal_x == 0.0
        && let Some(ball) = rec.and_then(|r| r.ball.as_ref())
    {
        sh.goal_x = if ball.goal == "links" { -court::HALF_X } else { court::HALF_X };
    }
    if let Some(rel) = rec.and_then(|r| r.release.as_ref()) {
        sh.xy = Some([rel.x, rel.y]);
        sh.source = SHOT_RECORDED.into();
    } else if let Some(g) = g.filter(|g| g.report_plausible) {
        sh.xy = Some([g.report_shot[0], g.report_shot[1]]);
        sh.source = SHOT_REPORT_TRACK.into();
    } else if is7m && sh.goal_x != 0.0 {
        let sign = 1f64.copysign(sh.goal_x);
        sh.xy = Some([sh.goal_x - sign * court::SEVEN_M_DIST, 0.0]);
        sh.source = SHOT_SEVEN_M_MARK.into();
    }
    if let Some([x, y]) = sh.xy {
        if sh.goal_x == 0.0 {
            sh.goal_x = court::HALF_X.copysign(x);
        }
        sh.xy = Some([round(x), round(y)]);
        sh.dist_m = (hb_gocompat::hypot(x - sh.goal_x, y) * 10.0).round() / 10.0;
        sh.zone = shot_zone(x, y, sh.goal_x).into();
    }
    if is7m {
        sh.zone = ZONE_SEVEN_M.into();
    }
    sh.result = SHOT_RESULT_GOAL.into();
    if let Some(ball) = rec.and_then(|r| r.ball.as_ref())
        && ball.plausible
    {
        sh.corner = corner_from_goal(ball.b, ball.h);
        sh.corner_source = SHOT_RECORDED.into();
    }
    let mut t = s.anchor_s;
    if let Some(g) = g
        && g.report_plausible
        && g.report_shot_s >= 0.0
    {
        t = g.report_shot_s;
    }
    sh.defense = formation_at(fs, other_side(&e.side), t);
    sh
}

/// shot_categories are the categories a shot adds to its scene.
pub(crate) fn shot_categories(sh: &Shot) -> Vec<String> {
    let mut c = Vec::new();
    if !sh.zone.is_empty() {
        c.push(sh.zone.clone());
    }
    if !sh.defense.is_empty() {
        c.push(defense_category(&sh.defense));
    }
    if !sh.shot_type.is_empty() {
        c.push(sh.shot_type.clone());
    }
    c
}

/// ReadFormations reads stats/formations.csv; a missing file gives an empty list.
pub fn read_formations(path: impl AsRef<Path>) -> Result<Vec<FormationIn>> {
    let path = path.as_ref();
    let p = path.display().to_string();
    let f = match fs::File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.into()),
    };
    let rows = hb_gocompat::csv::Reader::new(std::io::BufReader::new(f)).read_all().map_err(|e| anyhow!("{p}: {e:#}"))?;
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let mut col = std::collections::HashMap::new();
    for (i, h) in rows[0].iter().enumerate() {
        col.insert(h.as_str(), i);
    }
    for n in ["defending_team", "from_s", "to_s", "formation"] {
        if !col.contains_key(n) {
            return Err(anyhow!("{p}: Spalte {n} fehlt"));
        }
    }
    let mut out = Vec::new();
    for r in &rows[1..] {
        let from = hb_cliutil::parse_float(&r[col["from_s"]]);
        let to = hb_cliutil::parse_float(&r[col["to_s"]]);
        let (Some(from), Some(to)) = (from, to) else {
            return Err(anyhow!("{p}: Zeit in [{}]", r.join(" ")));
        };
        out.push(FormationIn { team: r[col["defending_team"]].clone(), from_s: from, to_s: to, formation: r[col["formation"]].clone() });
    }
    Ok(out)
}
