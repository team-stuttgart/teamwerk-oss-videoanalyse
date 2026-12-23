//! Per-step ball location from sparse sightings. Port of internal/possession/timeline.go.

use crate::eval::Estimate;
use crate::gt::{FREE, HOLDER};

/// Obs is one ball sighting resolved to the court: the player holding the ball (State
/// Holder, Track) or a free ball (State Free) at floor position X, Y.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Obs {
    pub time_s: f64,
    pub state: String,
    pub track: i64,
    pub x: f64,
    pub y: f64,
}

/// TimelineConfig of the per-second ball location.
#[derive(Clone, Copy)]
pub struct TimelineConfig<'a> {
    /// sightings further away than this give no answer
    pub max_gap_s: f64,
    /// a single sighting this close decides alone
    pub near_s: f64,
    /// spacing of the output
    pub step_s: f64,
    pub from_s: f64,
    pub to_s: f64,
    pub player_at: Option<&'a dyn Fn(i64, f64) -> Option<(f64, f64)>>,
}

/// Timeline estimates where the ball is at FromS, FromS+StepS, ... < ToS from sparse
/// sightings: between two sightings of the same holder he keeps the ball; between two
/// different holders (a pass) the first one holds it until the middle, the second after;
/// a free ball between two sightings is interpolated. Times with no sighting within
/// MaxGapS stay without answer. obs is sorted in place (as in Go).
pub fn timeline(obs: &mut [Obs], cfg: &TimelineConfig) -> Vec<Estimate> {
    hb_gocompat::sort::slice(obs, |a, b| a.time_s < b.time_s);
    let mut out = Vec::new();
    let mut t = cfg.from_s;
    while t < cfg.to_s - 1e-9 {
        let i = obs.partition_point(|o| !(o.time_s > t));
        let a = if i > 0 && t - obs[i - 1].time_s <= cfg.max_gap_s { Some(&obs[i - 1]) } else { None };
        let b = if i < obs.len() && obs[i].time_s - t <= cfg.max_gap_s { Some(&obs[i]) } else { None };
        let src = match (a, b) {
            (None, None) => None,
            (None, Some(b)) => Some(b),
            (Some(a), None) => Some(a),
            (Some(a), Some(b)) => {
                if a.state == HOLDER && b.state == HOLDER && a.track == b.track {
                    Some(a)
                } else if t - a.time_s <= cfg.near_s && t - a.time_s <= b.time_s - t {
                    Some(a)
                } else if b.time_s - t <= cfg.near_s {
                    Some(b)
                } else if a.state == FREE && b.state == FREE {
                    let f = (t - a.time_s) / (b.time_s - a.time_s);
                    out.push(Estimate {
                        time_s: t,
                        state: FREE.into(),
                        track: 0,
                        x: a.x + f * (b.x - a.x),
                        y: a.y + f * (b.y - a.y),
                    });
                    None
                } else if t - a.time_s <= b.time_s - t {
                    Some(a)
                } else {
                    Some(b)
                }
            }
        };
        if let Some(src) = src {
            let mut e = Estimate { time_s: t, state: src.state.clone(), track: src.track, x: src.x, y: src.y };
            if src.state == HOLDER {
                if let Some(pa) = cfg.player_at {
                    if let Some((x, y)) = pa(src.track, t) {
                        e.x = x;
                        e.y = y;
                    }
                }
            }
            out.push(e);
        }
        t += cfg.step_s;
    }
    out
}

/// Coverage is the share of estimates among the output times of cfg.
pub fn coverage(est: &[Estimate], cfg: &TimelineConfig) -> f64 {
    let n = ((cfg.to_s - cfg.from_s) / cfg.step_s).ceil();
    if n <= 0.0 {
        return 0.0;
    }
    est.len() as f64 / n
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(est: &[Estimate], t: f64) -> Option<&Estimate> {
        est.iter().find(|e| e.time_s > t - 1e-6 && e.time_s < t + 1e-6)
    }
    fn ob(time_s: f64, state: &str, track: i64, x: f64) -> Obs {
        Obs { time_s, state: state.into(), track, x, y: 0.0 }
    }
    fn cfg(from_s: f64, to_s: f64) -> TimelineConfig<'static> {
        TimelineConfig { max_gap_s: 4.0, near_s: 0.3, step_s: 1.0, from_s, to_s, player_at: None }
    }

    #[test]
    fn timeline_holder_between_sightings() {
        let mut obs = vec![ob(10.0, HOLDER, 7, 0.0), ob(12.0, HOLDER, 7, 0.0)];
        let pa = |_tr: i64, t: f64| Some((t, 0.0));
        let c = TimelineConfig { player_at: Some(&pa), ..cfg(10.0, 13.0) };
        let est = timeline(&mut obs, &c);
        for s in [10.0, 11.0, 12.0] {
            let e = at(&est, s);
            assert!(e.is_some_and(|e| e.state == HOLDER && e.track == 7), "t={s}: {e:?}, want holder 7");
        }
        assert_eq!(at(&est, 11.0).unwrap().x, 11.0, "holder position not taken from the player");
    }

    #[test]
    fn timeline_pass_switches_in_the_middle() {
        let mut obs = vec![ob(10.0, HOLDER, 7, 0.0), ob(14.0, HOLDER, 11, 0.0)];
        let est = timeline(&mut obs, &cfg(10.0, 15.0));
        for (s, tr) in [(10.0, 7), (11.0, 7), (12.0, 7), (13.0, 11), (14.0, 11)] {
            let e = at(&est, s);
            assert!(e.is_some_and(|e| e.track == tr), "t={s}: {e:?}, want {tr}");
        }
    }

    #[test]
    fn timeline_gap_and_free_ball() {
        let mut obs = vec![ob(0.0, FREE, 0, 0.0), ob(2.0, FREE, 0, 10.0), ob(20.0, HOLDER, 3, 0.0)];
        let c = cfg(0.0, 21.0);
        let est = timeline(&mut obs, &c);
        let e = at(&est, 1.0);
        assert!(e.is_some_and(|e| e.state == FREE && e.x == 5.0), "t=1: {e:?}, want free ball interpolated to x=5");
        assert!(at(&est, 10.0).is_none(), "t=10: want no answer (gap)");
        let cv = coverage(&est, &c);
        assert!(cv > 0.0 && cv < 1.0, "coverage {cv:.2}");
    }
}
