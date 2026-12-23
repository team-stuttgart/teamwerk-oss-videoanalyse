//! Converts between game clock and video time. Port of internal/timesync.
//!
//! The game clock never runs faster than the video but stops during interruptions
//! while the recording continues. Anchors pair a video time with the game clock read
//! off the scoreboard; between two anchors a and b an event at game time g lies in
//!
//! ```text
//! earliest = a.video + (g - a.game)      clock ran without stop since a
//! latest   = b.video - (b.game - g)      clock ran without stop until b
//! ```

use anyhow::Result;

use hb_usererr::user_err;

/// DefaultTolerance is the default anchor tolerance in seconds.
pub const DEFAULT_TOLERANCE: f64 = 1.0;

/// Anchor pairs a video time with a game clock reading.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Anchor {
    pub video_s: f64,
    pub game_s: f64,
    /// e.g. "Anzeigetafel" or "Tor 5"
    pub label: String,
    /// uncertainty of game_s; None = TimeSync default
    pub tol_s: Option<f64>,
}

/// Window is the video time range in which an event lies.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Window {
    pub earliest: f64,
    pub latest: f64,
    /// one side open (before the first / after the last anchor)
    pub uncertain: bool,
}

impl Window {
    pub fn middle(&self) -> f64 {
        (self.earliest + self.latest) / 2.0
    }
}

fn describe(a: &Anchor) -> String {
    let mut s = format!(
        "Videozeit {:.1} s / Spielzeit {}",
        a.video_s,
        hb_events::format_game_time(a.game_s.round_ties_even() as i64)
    );
    if !a.label.is_empty() {
        s += &format!(" ({})", a.label);
    }
    s
}

/// TimeSync maps game times to video time windows.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TimeSync {
    /// sorted by video time, including the kick-off anchor
    pub anchors: Vec<Anchor>,
    pub video_end_s: f64,
    pub tol: f64,
}

impl TimeSync {
    /// New checks the anchors for contradictions. tolerance_s absorbs rounding: scoreboard
    /// and report show whole seconds (Python default 1.0).
    pub fn new(anchors: Vec<Anchor>, video_end_s: f64, tolerance_s: f64) -> Result<TimeSync> {
        // Kick-off: the video starts with the throw-off (game clock 0).
        let mut all = vec![Anchor { video_s: 0.0, game_s: 0.0, label: "Anpfiff".into(), tol_s: None }];
        all.extend(anchors);
        all.sort_by(|a, b| a.video_s.partial_cmp(&b.video_s).unwrap_or(std::cmp::Ordering::Equal));
        let ts = TimeSync { anchors: all, video_end_s, tol: tolerance_s };
        for i in 0..ts.anchors.len().saturating_sub(1) {
            let (a, b) = (&ts.anchors[i], &ts.anchors[i + 1]);
            if b.game_s - a.game_s > b.video_s - a.video_s + ts.tol(a) + ts.tol(b) {
                return Err(user_err!(
                    "Widersprüchliche Anker: zwischen {} und {} vergeht mehr Spielzeit als Videozeit.",
                    describe(a),
                    describe(b)
                ));
            }
            if b.game_s < a.game_s - ts.tol(a) - ts.tol(b) {
                return Err(user_err!(
                    "Widersprüchliche Anker: Spielzeit läuft rückwärts zwischen {} und {}.",
                    describe(a),
                    describe(b)
                ));
            }
        }
        Ok(ts)
    }

    fn tol(&self, a: &Anchor) -> f64 {
        a.tol_s.unwrap_or(self.tol)
    }

    /// Window is the video time window of an event at game time game_s.
    ///
    /// event_lag_s: the event's game time may lag the true game clock by up to this much
    /// (report times are entered a few seconds after the scoreboard shows them).
    pub fn window(&self, game_s: f64, event_lag_s: f64) -> Window {
        let mut a: Option<&Anchor> = None;
        let mut b: Option<&Anchor> = None;
        for x in &self.anchors {
            if x.game_s <= game_s && a.is_none_or(|a| x.video_s > a.video_s) {
                a = Some(x);
            }
            if x.game_s >= game_s && b.is_none_or(|b| x.video_s < b.video_s) {
                b = Some(x);
            }
        }
        let mut earliest = 0.0;
        if let Some(a) = a {
            earliest = a.video_s + (game_s - event_lag_s - a.game_s);
        }
        let mut latest;
        let mut uncertain = false;
        if let Some(b) = b {
            latest = b.video_s - (b.game_s - game_s);
        } else {
            latest = self.video_end_s;
            uncertain = true;
        }
        let tol_a = a.map(|a| self.tol(a)).unwrap_or(0.0);
        earliest = go_max(0.0, earliest - tol_a);
        if let Some(b) = b {
            latest = go_min(self.video_end_s, latest + self.tol(b));
        }
        Window { earliest, latest: go_max(earliest, latest), uncertain }
    }
}

/// Go's math.Max (NaN wins, +0 > -0).
pub fn go_max(x: f64, y: f64) -> f64 {
    if x.is_infinite() && x > 0.0 || y.is_infinite() && y > 0.0 {
        return f64::INFINITY;
    }
    if x.is_nan() || y.is_nan() {
        return f64::NAN;
    }
    if x == 0.0 && x == y {
        return if x.is_sign_negative() { y } else { x };
    }
    if x > y { x } else { y }
}

/// Go's math.Min (NaN wins, -0 < +0).
pub fn go_min(x: f64, y: f64) -> f64 {
    if x.is_infinite() && x < 0.0 || y.is_infinite() && y < 0.0 {
        return f64::NEG_INFINITY;
    }
    if x.is_nan() || y.is_nan() {
        return f64::NAN;
    }
    if x == 0.0 && x == y {
        return if x.is_sign_negative() { x } else { y };
    }
    if x < y { x } else { y }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn must_new(a: Vec<Anchor>, end: f64, tol: f64) -> TimeSync {
        TimeSync::new(a, end, tol).unwrap()
    }

    fn an(v: f64, g: f64) -> Anchor {
        Anchor { video_s: v, game_s: g, ..Default::default() }
    }

    #[test]
    fn window_between_anchors_spec_scenario() {
        let w = must_new(vec![an(100.0, 90.0), an(450.0, 392.0)], 600.0, 0.0).window(309.0, 0.0);
        assert_eq!(w, Window { earliest: 319.0, latest: 367.0, uncertain: false });
    }

    #[test]
    fn tolerance_widens_window() {
        let w = must_new(vec![an(100.0, 90.0), an(450.0, 392.0)], 600.0, 1.0).window(309.0, 0.0);
        assert!(w.earliest == 318.0 && w.latest == 368.0, "{w:?}");
    }

    #[test]
    fn contradicting_anchors() {
        let err = TimeSync::new(vec![an(100.0, 90.0), an(150.0, 160.0)], 600.0, DEFAULT_TOLERANCE).unwrap_err();
        let re = regex::Regex::new(r"Videozeit 100.0 s / Spielzeit 01:30.*Videozeit 150.0 s / Spielzeit 02:40").unwrap();
        assert!(re.is_match(&err.to_string()), "err = {err}");
    }

    #[test]
    fn open_window_after_last_anchor_and_kickoff_bound() {
        let ts = must_new(vec![an(450.0, 392.0)], 600.0, 0.0);
        let w = ts.window(450.0, 0.0);
        assert!(w.uncertain && w.earliest == 508.0 && w.latest == 600.0, "{w:?}");
        let w0 = ts.window(26.0, 0.0); // between kick-off (0/0) and the anchor
        assert!(!w0.uncertain && w0.earliest == 26.0 && w0.latest == 450.0 - (392.0 - 26.0), "{w0:?}");
    }

    #[test]
    fn captured_shot_narrows_following_windows() {
        let anchors = vec![an(450.0, 392.0)];
        let wide = must_new(anchors.clone(), 600.0, 0.0).window(330.0, 0.0);
        let mut a2 = anchors.clone();
        a2.push(Anchor { video_s: 360.0, game_s: 309.0, label: "Tor 5".into(), tol_s: None });
        let narrow = must_new(a2, 600.0, 0.0).window(330.0, 0.0);
        assert!(
            narrow.earliest > wide.earliest && narrow.latest - narrow.earliest < wide.latest - wide.earliest,
            "wide {wide:?} narrow {narrow:?}"
        );
        assert_eq!(narrow.earliest, 360.0 + 21.0);
    }

    #[test]
    fn anchor_tolerance_and_report_lag() {
        // Two captured goals whose report times are 1 s "too far apart" for the video (report lag jitter):
        let a = Anchor { video_s: 323.9, game_s: 309.0, label: "Tor 5".into(), tol_s: Some(5.0) };
        let b = Anchor { video_s: 393.8, game_s: 380.0, label: "Tor 6".into(), tol_s: Some(5.0) };
        must_new(vec![a, b], 600.0, DEFAULT_TOLERANCE); // no contradiction within the report tolerance
        assert!(TimeSync::new(vec![an(323.9, 309.0), an(393.8, 380.0)], 600.0, 0.0).is_err(), "contradiction not detected");
        // report lag widens the window towards earlier video times
        let ts = must_new(vec![an(100.0, 90.0), an(450.0, 392.0)], 600.0, 0.0);
        let w = ts.window(309.0, 3.0);
        assert!(w.earliest == 316.0 && w.latest == 367.0, "{w:?}");
    }
}
