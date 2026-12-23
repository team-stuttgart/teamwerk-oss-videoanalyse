//! The shot capture data (shots.json): scoreboard anchors and per-goal release/ball
//! clicks. Port of internal/shots.

use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;

use anyhow::{Context, Result};
use hb_events::{Event, Match};
use hb_geometry::CourtGeometry;
use hb_la::round;
use hb_timesync::{TimeSync, Window};
use hb_usererr::user_err;
use serde::{Deserialize, Serialize};

pub const FORMAT_VERSION: i64 = 1;
pub const STATUS_OPEN: &str = "offen";
pub const STATUS_DONE: &str = "erfasst";
pub const STATUS_SKIPPED: &str = "uebersprungen";
/// Report game times lag the scoreboard by a few seconds (observed ~3 s, varying).
pub const REPORT_LAG_S: f64 = 5.0;

/// The reasons selectable with x, 1-4.
pub fn skip_reasons() -> BTreeMap<i64, &'static str> {
    BTreeMap::from([
        (1, "nicht im Bild"),
        (2, "Werfer verdeckt"),
        (3, "Ball nicht sichtbar"),
        (4, "Kamera schwenkt zu schnell"),
    ])
}

/// A scoreboard reading: game clock at a video time.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Anchor {
    pub video_s: f64,
    pub frame: i64,
    pub game_s: i64,
}

/// The click on the thrower's foot point and the derived floor position.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Release {
    pub frame: i64,
    pub time_s: f64,
    pub u: f64,
    pub v: f64,
    pub x: f64,
    pub y: f64,
    pub frame_status: Option<String>,
}

/// The click on the ball crossing the goal line and the derived point in the goal.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ball {
    pub frame: i64,
    pub time_s: f64,
    pub u: f64,
    pub v: f64,
    pub goal: String,
    pub b: f64,
    pub h: f64,
    pub outside_m: f64,
    pub plausible: bool,
    pub frame_status: Option<String>,
}

/// The capture state of one goal.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shot {
    pub status: String,
    pub skip_reason: Option<String>,
    pub release: Option<Release>,
    pub ball: Option<Ball>,
}

#[derive(Serialize)]
struct FileOut<'a> {
    format_version: i64,
    anchors: &'a [Anchor],
    shots: &'a BTreeMap<String, Shot>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct FileIn {
    format_version: i64,
    anchors: Option<Vec<Anchor>>,
    shots: Option<BTreeMap<String, Shot>>,
}

/// shots.json; every change is saved immediately.
#[derive(Debug, Clone, Default)]
pub struct Store {
    pub path: PathBuf,
    pub anchors: Vec<Anchor>,
    /// key: event seq as string (BTreeMap = Go's sorted key order)
    pub shots: BTreeMap<String, Shot>,
    /// last warning ("" = none)
    pub warning: String,
}

/// Reads shots.json (an absent file gives an empty store).
pub fn load(path: impl Into<PathBuf>) -> Result<Store> {
    let path = path.into();
    let mut s = Store { path: path.clone(), ..Default::default() };
    let data = match fs::read(&path) {
        Ok(d) => d,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(s),
        Err(e) => return Err(e.into()),
    };
    let f: FileIn = serde_json::from_slice(&data).with_context(|| path.display().to_string())?;
    if f.format_version != FORMAT_VERSION {
        return Err(user_err!("Unbekannte Formatversion in {}", path.display()));
    }
    if let Some(a) = f.anchors {
        s.anchors = a;
    }
    if let Some(sh) = f.shots {
        s.shots = sh;
    }
    Ok(s)
}

fn key(seq: i64) -> String {
    seq.to_string()
}

fn str_ptr(v: &str) -> Option<String> {
    if v.is_empty() { None } else { Some(v.to_string()) }
}

fn cmp_float(a: f64, b: f64) -> std::cmp::Ordering {
    a.partial_cmp(&b).unwrap_or(std::cmp::Ordering::Equal)
}

fn scoreboard_anchors(anchors: &[Anchor]) -> Vec<hb_timesync::Anchor> {
    anchors
        .iter()
        .map(|a| hb_timesync::Anchor {
            video_s: a.video_s,
            game_s: a.game_s as f64,
            label: "Anzeigetafel".into(),
            tol_s: None,
        })
        .collect()
}

fn status_or_unknown(st: &str) -> &str {
    if st.is_empty() { "unbekannt" } else { st }
}

impl Store {
    pub fn save(&self) -> Result<()> {
        hb_rundir::write_json(
            &self.path,
            &FileOut { format_version: FORMAT_VERSION, anchors: &self.anchors, shots: &self.shots },
        )
    }

    // -----------------------------------------------------------------------
    // Anchors
    // -----------------------------------------------------------------------

    /// Adds (or replaces, for the same frame) a scoreboard anchor. With a match,
    /// contradicting anchors are rejected before saving.
    pub fn add_anchor(
        &mut self,
        video_s: f64,
        frame: i64,
        game_s: i64,
        m: Option<&Match>,
        video_end_s: f64,
    ) -> Result<()> {
        let n = Anchor { video_s: round(video_s, 3), frame, game_s };
        let mut trial: Vec<Anchor> = self.anchors.iter().filter(|a| a.frame != frame).cloned().collect();
        trial.push(n);
        if let Some(m) = m {
            self.strict_time_sync(&trial, m, video_end_s)?;
        }
        trial.sort_by(|a, b| cmp_float(a.video_s, b.video_s));
        self.anchors = trial;
        self.save()
    }

    /// Removes the anchor nearest to video_s if it lies within within_s (Python default
    /// 2 s). Returns whether one was removed.
    pub fn remove_anchor_near(&mut self, video_s: f64, within_s: f64) -> Result<bool> {
        if self.anchors.is_empty() {
            return Ok(false);
        }
        let mut best = 0;
        for (i, a) in self.anchors.iter().enumerate() {
            if (a.video_s - video_s).abs() < (self.anchors[best].video_s - video_s).abs() {
                best = i;
            }
        }
        if (self.anchors[best].video_s - video_s).abs() > within_s {
            return Ok(false);
        }
        self.anchors.remove(best);
        self.save()?;
        Ok(true)
    }

    /// Returns a user error on contradicting anchors. Captured goals are added as anchors
    /// with the report tolerance.
    fn strict_time_sync(&self, anchors: &[Anchor], m: &Match, video_end_s: f64) -> Result<TimeSync> {
        let mut al = scoreboard_anchors(anchors);
        for (k, sh) in &self.shots {
            let Some(ball) = &sh.ball else { continue };
            let Ok(seq) = hb_events::atoi(k) else { continue };
            let Some(e) = m.by_seq(seq) else { continue };
            al.push(hb_timesync::Anchor {
                video_s: ball.time_s,
                game_s: e.game_second as f64,
                label: format!("Tor {k}"),
                tol_s: Some(REPORT_LAG_S),
            });
        }
        TimeSync::new(al, video_end_s, hb_timesync::DEFAULT_TOLERANCE)
    }

    /// Uses the scoreboard anchors plus captured goals. If the goals contradict the
    /// anchors (report times are imprecise), it falls back to the scoreboard anchors only
    /// and sets warning.
    pub fn time_sync(&mut self, m: &Match, video_end_s: f64) -> Result<TimeSync> {
        match self.strict_time_sync(&self.anchors, m, video_end_s) {
            Ok(ts) => Ok(ts),
            Err(err) => {
                if !hb_usererr::is(&err) {
                    return Err(err);
                }
                self.warning =
                    format!("Warnung: {err:#} Erfasste Tore werden für die Zeitfenster ignoriert.");
                TimeSync::new(scoreboard_anchors(&self.anchors), video_end_s, hb_timesync::DEFAULT_TOLERANCE)
            }
        }
    }

    // -----------------------------------------------------------------------
    // Shots
    // -----------------------------------------------------------------------

    fn shot(&mut self, seq: i64) -> &mut Shot {
        self.shots.entry(key(seq)).or_insert_with(|| Shot { status: STATUS_OPEN.into(), ..Default::default() })
    }

    /// Status of the goal with sequence number seq.
    pub fn status(&self, seq: i64) -> &'static str {
        let Some(sh) = self.shots.get(&key(seq)) else { return STATUS_OPEN };
        if sh.status == STATUS_SKIPPED {
            return STATUS_SKIPPED;
        }
        if sh.release.is_some() && sh.ball.is_some() {
            return STATUS_DONE;
        }
        STATUS_OPEN
    }

    /// Counts per status over the given goals.
    pub fn counts(&self, goals: &[Event]) -> BTreeMap<String, i64> {
        let mut c: BTreeMap<String, i64> =
            [STATUS_OPEN, STATUS_DONE, STATUS_SKIPPED].iter().map(|s| (s.to_string(), 0)).collect();
        for e in goals {
            *c.entry(self.status(e.seq).to_string()).or_insert(0) += 1;
        }
        c
    }

    /// Stores the release click and its floor position.
    pub fn set_release(
        &mut self,
        seq: i64,
        frame: i64,
        time_s: f64,
        u: f64,
        v: f64,
        geo: &CourtGeometry,
    ) -> Result<Release> {
        let st = geo.status(frame).to_string();
        let (xy, ok) = geo.pixel_to_court(frame, u, v);
        if !ok {
            return Err(user_err!(
                "Frame {} hat keine Ausrichtung (Status {}) oder der Klick trifft den Boden nicht; \
                 bitte einen anderen Frame wählen.",
                frame,
                status_or_unknown(&st)
            ));
        }
        let sh = self.shot(seq);
        let r = Release {
            frame,
            time_s: round(time_s, 4),
            u: round(u, 1),
            v: round(v, 1),
            x: round(xy[0], 3),
            y: round(xy[1], 3),
            frame_status: str_ptr(&st),
        };
        sh.release = Some(r.clone());
        sh.status = if sh.ball.is_some() { STATUS_DONE } else { STATUS_OPEN }.into();
        sh.skip_reason = None;
        self.save()?;
        Ok(r)
    }

    /// Stores the ball click and the point in the goal. A click is never discarded; with
    /// a match, contradictions with the anchors only set warning.
    #[allow(clippy::too_many_arguments)]
    pub fn set_ball(
        &mut self,
        seq: i64,
        frame: i64,
        time_s: f64,
        u: f64,
        v: f64,
        geo: &CourtGeometry,
        m: Option<&Match>,
        video_end_s: f64,
    ) -> Result<Ball> {
        let Some(r) = geo.rotation(frame) else {
            return Err(user_err!(
                "Frame {} hat keine Ausrichtung (Status {}); bitte einen anderen Frame wählen.",
                frame,
                status_or_unknown(geo.status(frame))
            ));
        };
        let Some(hit) = hb_shotgeo::goal_hit_for(&geo.intr_at(frame), geo.c_at(frame), &r, u, v) else {
            return Err(user_err!("Der Klick liegt in keiner Torebene vor der Kamera."));
        };
        let b = Ball {
            frame,
            time_s: round(time_s, 4),
            u: round(u, 1),
            v: round(v, 1),
            goal: hit.goal.clone(),
            b: round(hit.b, 3),
            h: round(hit.h, 3),
            outside_m: round(hit.outside_m, 3),
            plausible: hit.plausible(),
            frame_status: str_ptr(geo.status(frame)),
        };
        let sh = self.shot(seq);
        sh.ball = Some(b.clone());
        sh.status = if sh.release.is_some() { STATUS_DONE } else { STATUS_OPEN }.into();
        sh.skip_reason = None;
        self.save()?;
        self.warning.clear();
        if let Some(m) = m
            && let Err(err) = self.strict_time_sync(&self.anchors, m, video_end_s)
        {
            if !hb_usererr::is(&err) {
                return Err(err);
            }
            self.warning = format!("Warnung: {err:#}");
        }
        Ok(b)
    }

    /// Marks a goal as skipped with a reason.
    pub fn skip(&mut self, seq: i64, reason: &str) -> Result<()> {
        let sh = self.shot(seq);
        sh.status = STATUS_SKIPPED.into();
        sh.skip_reason = Some(reason.to_string());
        self.save()
    }

    /// Undoes skip.
    pub fn reopen(&mut self, seq: i64) -> Result<()> {
        let sh = self.shot(seq);
        sh.status = STATUS_OPEN.into();
        sh.skip_reason = None;
        self.save()
    }

    /// Recomputes positions from the stored pixels (after a new calibration). Returns the
    /// number of recomputed releases.
    pub fn recompute(&mut self, geo: &CourtGeometry) -> Result<i64> {
        let mut n = 0;
        let keys: Vec<String> = self.shots.keys().cloned().collect();
        for k in keys {
            let Ok(seq) = hb_events::atoi(&k) else { continue };
            let sh = &self.shots[&k];
            let (r, b) = (sh.release.clone(), sh.ball.clone());
            if let Some(r) = r {
                self.set_release(seq, r.frame, r.time_s, r.u, r.v, geo)?;
                n += 1;
            }
            if let Some(b) = b {
                self.set_ball(seq, b.frame, b.time_s, b.u, b.v, geo, None, 0.0)?;
            }
        }
        self.save()?;
        Ok(n)
    }
}

/// A goal with its video time window.
#[derive(Debug, Clone, PartialEq)]
pub struct GoalWindow {
    pub event: Event,
    pub window: Window,
}

/// Returns the goals whose time window overlaps the processed video range.
pub fn goals_in_range(m: &Match, ts: &TimeSync, start_s: f64, end_s: f64) -> Vec<GoalWindow> {
    let mut out = Vec::new();
    for e in m.goals() {
        let w = ts.window(e.game_second as f64, REPORT_LAG_S);
        if w.latest >= start_s && w.earliest < end_s {
            out.push(GoalWindow { event: e, window: w });
        }
    }
    out
}

#[cfg(test)]
mod tests;
