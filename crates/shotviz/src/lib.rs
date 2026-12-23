//! The data side of the shot visualisation (`hb analysis-video`, `hb shotmap`): captured
//! shots, the current shot at a video time and the score timeline. Port of
//! internal/shotviz (no drawing here; the Go package has none either).

use std::cmp::Ordering;

use anyhow::Result;
use hb_events::{Event, Match};
use hb_la::Vec2;
use hb_shotgeo::GoalHit;
use hb_shots::Store;

/// display period before the release
pub const PRE_S: f64 = 2.0;
/// display period after the ball frame
pub const POST_S: f64 = 3.0;
pub const RELEASE_RADIUS_M: f64 = 0.5;
pub const LINE_FROM_HEIGHT_M: f64 = 1.5;

/// A captured goal ready for display.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Shot {
    pub event: Event,
    pub release_t: f64,
    pub release_xy: Vec2,
    pub release_status: Option<String>,
    pub ball_t: f64,
    pub hit: GoalHit,
}

impl Shot {
    pub fn side(&self) -> &str {
        &self.event.side
    }

    pub fn is_7m(&self) -> bool {
        self.event.kind == "7m_tor"
    }

    /// Reports whether t lies in the display period of the shot.
    pub fn active(&self, t: f64) -> bool {
        self.release_t - PRE_S <= t && t <= self.ball_t + POST_S
    }
}

/// Go's math.Max (NaN wins, +0 > -0).
fn go_max(x: f64, y: f64) -> f64 {
    if x.is_nan() || y.is_nan() {
        return f64::NAN;
    }
    if x == 0.0 && y == 0.0 {
        return if x.is_sign_negative() { y } else { x };
    }
    if x > y { x } else { y }
}

/// cmp.Compare for floats (NaN sorts first).
fn cmp_f64(a: f64, b: f64) -> Ordering {
    match (a.is_nan(), b.is_nan()) {
        (true, true) => Ordering::Equal,
        (true, false) => Ordering::Less,
        (false, true) => Ordering::Greater,
        _ => a.partial_cmp(&b).unwrap(),
    }
}

/// Returns the index of the shot to show at t, or None: among the shots whose display
/// period contains t, the one whose release-to-ball interval is nearest to t
/// (overlapping periods of quick successive goals).
pub fn current_shot(shot_list: &[Shot], t: f64) -> Option<usize> {
    let mut best: Option<usize> = None;
    let (mut best_d, mut best_ball) = (0.0, 0.0);
    for (i, s) in shot_list.iter().enumerate() {
        if !s.active(t) {
            continue;
        }
        let d = go_max(0.0, go_max(s.release_t - t, t - s.ball_t));
        if best.is_none() || d < best_d || (d == best_d && s.ball_t < best_ball) {
            best = Some(i);
            best_d = d;
            best_ball = s.ball_t;
        }
    }
    best
}

/// Returns the completely captured goals, sorted by ball time.
pub fn captured_shots(m: &Match, store: &Store) -> Vec<Shot> {
    let mut out = Vec::new();
    for e in m.goals() {
        if store.status(e.seq) != hb_shots::STATUS_DONE {
            continue;
        }
        let s = &store.shots[&e.seq.to_string()];
        let (r, b) = (s.release.as_ref().unwrap(), s.ball.as_ref().unwrap());
        out.push(Shot {
            event: e,
            release_t: r.time_s,
            release_xy: [r.x, r.y],
            release_status: r.frame_status.clone(),
            ball_t: b.time_s,
            hit: GoalHit { goal: b.goal.clone(), b: b.b, h: b.h, outside_m: b.outside_m },
        });
    }
    out.sort_by(|a, b| cmp_f64(a.ball_t, b.ball_t));
    out
}

/// A point of the score timeline.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ScoreChange {
    pub t: f64,
    pub home: i64,
    pub guest: i64,
}

/// Returns the video times at which the score changes: ball frame of captured goals,
/// otherwise the middle of the goal's time window.
pub fn score_timeline(m: &Match, store: &mut Store, video_end_s: f64) -> Result<Vec<ScoreChange>> {
    let ts = store.time_sync(m, video_end_s)?;
    let mut out = Vec::new();
    for e in m.goals() {
        let t = match store.shots.get(&e.seq.to_string()).and_then(|s| s.ball.as_ref()) {
            Some(b) => b.time_s,
            None => ts.window(e.game_second as f64, hb_shots::REPORT_LAG_S).middle(),
        };
        out.push(ScoreChange { t, home: e.score_home.unwrap_or(0), guest: e.score_guest.unwrap_or(0) });
    }
    out.sort_by(|a, b| cmp_f64(a.t, b.t).then(a.home.cmp(&b.home)).then(a.guest.cmp(&b.guest)));
    Ok(out)
}

/// The score (home, guest) at video time t.
pub fn score_at(timeline: &[ScoreChange], t: f64) -> (i64, i64) {
    let (mut home, mut guest) = (0, 0);
    for c in timeline {
        if c.t <= t {
            home = c.home;
            guest = c.guest;
        }
    }
    (home, guest)
}

fn ascii_table(r: char) -> Option<&'static str> {
    Some(match r {
        'ä' => "ae",
        'ö' => "oe",
        'ü' => "ue",
        'Ä' => "Ae",
        'Ö' => "Oe",
        'Ü' => "Ue",
        'ß' => "ss",
        'é' | 'è' => "e",
        'á' | 'à' => "a",
        'ó' => "o",
        'ć' | 'č' => "c",
        'š' => "s",
        'ž' => "z",
        _ => return None,
    })
}

/// Transliterates for OpenCV's Hershey fonts (no umlauts); other non-ASCII characters
/// become '?'.
pub fn ascii_name(s: &str) -> String {
    let mut b = String::new();
    for r in s.chars() {
        match ascii_table(r) {
            Some(t) => b.push_str(t),
            None if (r as u32) < 128 => b.push(r),
            None => b.push('?'),
        }
    }
    b
}

/// Breaks s into lines of at most n characters at word boundaries.
pub fn wrap(s: &str, n: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for w in s.split_whitespace() {
        if cur.chars().count() + w.chars().count() + 1 > n && !cur.is_empty() {
            out.push(std::mem::replace(&mut cur, w.to_string()));
        } else {
            cur = format!("{cur} {w}").trim().to_string();
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

#[cfg(test)]
mod tests;
