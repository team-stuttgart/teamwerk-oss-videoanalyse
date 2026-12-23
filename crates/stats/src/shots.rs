use std::path::Path;

use anyhow::Result;
use serde::Deserialize;

use hb_court as court;

use crate::gomath::hypot;
use crate::images::{Rgba, new_court_image, draw_court, save_png, set_px, to_px};

/// Shot is a goal with the scorer from the report and his shot position from the video
/// (`hb goals`: report_*), mirrored so that every team attacks the goal at x = +20.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Shot {
    pub team: String,
    pub number: i64,
    pub game_time: String,
    pub score: String,
    /// tor | 7m_tor
    pub kind: String,
    pub x: f64,
    pub y: f64,
    pub dist_m: f64,
    pub zone: String,
}

// Zones of a shot position (attacking +x): 7m, wing (|y| >= 5 m and closer than 9 m),
// back court (9 m and further), else the area in front of the goal between 6 and 9 m.
pub const ZONE_SEVEN_M: &str = "7m";
pub const ZONE_WING: &str = "aussen";
pub const ZONE_BACK: &str = "rueckraum";
pub const ZONE_SIX: &str = "kreis";

fn zone_of(kind: &str, _x: f64, y: f64, dist: f64) -> &'static str {
    if kind == "7m_tor" {
        ZONE_SEVEN_M
    } else if dist >= 9.0 {
        ZONE_BACK
    } else if y.abs() >= 5.0 {
        ZONE_WING
    } else {
        ZONE_SIX
    }
}

/// The fields of goals.Goal that stats and report read from goals.json (Go decodes into
/// goals.Goal; missing fields stay zero).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct GoalJson {
    pub seq: i64,
    pub game_time: String,
    pub score: String,
    pub side: String,
    pub kind: String,
    pub report_number: i64,
    #[serde(rename = "window_to_s")]
    pub window_to: f64,
    pub goal_s: f64,
    pub attack_goal_x: f64,
    pub scorer_track: i64,
    pub scorer_number: i64,
    pub report_track: i64,
    pub report_shot_s: f64,
    #[serde(rename = "report_shot_xy")]
    pub report_shot: [f64; 2],
    pub report_plausible: bool,
}

/// goals.json: `{"goals": [...]}`.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct GoalsFile {
    #[serde(deserialize_with = "hb_gocompat::null_as_empty")]
    pub goals: Vec<GoalJson>,
}

/// ReadShots reads goals.json and returns the goals whose report scorer was found at a
/// plausible shot position; skipped counts the others.
pub fn read_shots(path: impl AsRef<Path>) -> Result<(Vec<Shot>, i64)> {
    let b = std::fs::read(path.as_ref())?;
    let f: GoalsFile = serde_json::from_slice(&b)?;
    let mut shots = Vec::new();
    let mut skipped = 0;
    for g in &f.goals {
        if g.report_track < 0 || !g.report_plausible {
            skipped += 1;
            continue;
        }
        let (mut x, mut y) = (g.report_shot[0], g.report_shot[1]);
        if g.attack_goal_x < 0.0 {
            x = -x;
            y = -y;
        }
        let dist = hypot(x - court::HALF_X, y);
        shots.push(Shot {
            team: g.side.clone(),
            number: g.report_number,
            game_time: g.game_time.clone(),
            score: g.score.clone(),
            kind: g.kind.clone(),
            x,
            y,
            dist_m: dist,
            zone: zone_of(&g.kind, x, y, dist).into(),
        });
    }
    shots.sort_by(|a, b| a.game_time.cmp(&b.game_time)); // sort.SliceStable
    Ok((shots, skipped))
}

fn zone_colour(zone: &str) -> Rgba {
    match zone {
        ZONE_SEVEN_M => [255, 255, 255, 255],
        ZONE_WING => [0, 200, 120, 255],
        ZONE_BACK => [255, 220, 0, 255],
        ZONE_SIX => [230, 40, 40, 255],
        _ => [0, 0, 0, 0],
    }
}

/// ShotMap draws the shot positions of one team on the attacking half (goal at the right),
/// coloured by zone: red 6-9 m, yellow back court, green wing, white 7m.
pub fn shot_map(path: impl AsRef<Path>, shots: &[Shot], team: &str) -> Result<()> {
    let mut img = new_court_image();
    draw_court(&mut img);
    for s in shots {
        if s.team != team {
            continue;
        }
        let (cx, cy) = to_px(s.x, s.y);
        let c = zone_colour(&s.zone);
        for dy in -7..=7i64 {
            for dx in -7..=7i64 {
                let d = dx * dx + dy * dy;
                if d <= 30 {
                    set_px(&mut img, cx + dx, cy + dy, c);
                } else if d <= 49 {
                    set_px(&mut img, cx + dx, cy + dy, [0, 0, 0, 255]);
                }
            }
        }
    }
    save_png(path, &img)
}
