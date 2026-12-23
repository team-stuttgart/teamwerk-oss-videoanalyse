//! Continuity of a player's identity (change identity-continuity): after the global
//! assignment a number may sit briefly on a track piece the player cannot have reached (a
//! jump across the court and back). Per player (team, number) the chain of number pieces
//! with the largest total duration in which every piece is reachable from the previous one
//! is kept; short pieces outside the chain lose the number.

use std::collections::{BTreeMap, HashMap};

use crate::numbers::{NResult, NTrack};

/// CConfig of continuity.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CConfig {
    /// m/s a player can run
    pub max_speed: f64,
    /// position noise added to the reachable distance
    pub slack_m: f64,
    /// a pause longer than this ends a piece
    pub max_gap_s: f64,
    /// only pieces up to this long are dropped
    pub max_drop_s: f64,
    /// predecessors further back are not considered
    pub look_back_s: f64,
}

impl Default for CConfig {
    fn default() -> Self {
        CConfig { max_speed: 9.0, slack_m: 1.0, max_gap_s: 0.5, max_drop_s: 1.0, look_back_s: 30.0 }
    }
}

/// PIECE_WEIGHT_S: a piece of one point still has a duration (one frame) in the chain.
const PIECE_WEIGHT_S: f64 = 0.04;

/// Span is a run of points of one track with the same number.
#[derive(Clone, Copy)]
struct Span {
    track: i64,
    from: usize, // point indices, inclusive
    to: usize,
    from_s: f64,
    to_s: f64,
}

/// continuity clears the number of short unreachable pieces in res.point_number and
/// returns the number of pieces cleared. (Go iterates the players in map order; players
/// are independent, so the order does not change the result.)
pub fn continuity(tracks: &[NTrack], res: &mut NResult, cfg: CConfig) -> i64 {
    let mut by_id: HashMap<i64, &NTrack> = HashMap::new();
    let mut spans: BTreeMap<String, Vec<Span>> = BTreeMap::new(); // "team/number"
    for t in tracks {
        by_id.insert(t.id, t);
        let Some(nums) = res.point_number.get(&t.id) else { continue };
        if t.team.is_empty() || nums.len() != t.points.len() {
            continue;
        }
        let mut i = 0;
        while i < nums.len() {
            let n = nums[i];
            if n == 0 {
                i += 1;
                continue;
            }
            let mut j = i;
            while j + 1 < nums.len() && nums[j + 1] == n && t.points[j + 1].time_s - t.points[j].time_s <= cfg.max_gap_s {
                j += 1;
            }
            let key = format!("{}/{}", t.team, n);
            spans.entry(key).or_default().push(Span {
                track: t.id,
                from: i,
                to: j,
                from_s: t.points[i].time_s,
                to_s: t.points[j].time_s,
            });
            i = j + 1;
        }
    }
    let mut cleared = 0;
    for ss in spans.values_mut() {
        hb_gocompat::sort::slice(ss, |a, b| a.from_s < b.from_s);
        let keep = chain(ss, &by_id, cfg);
        for (k, s) in ss.iter().enumerate() {
            if keep[k] || s.to_s - s.from_s > cfg.max_drop_s || hand_in(by_id[&s.track], s) {
                continue;
            }
            let nums = res.point_number.get_mut(&s.track).unwrap();
            for v in &mut nums[s.from..=s.to] {
                *v = 0;
            }
            cleared += 1;
        }
    }
    cleared
}

/// hand_in: a span holding a hand reading is never dropped.
fn hand_in(t: &NTrack, s: &Span) -> bool {
    t.readings.iter().any(|r| r.hand && r.time_s >= s.from_s - 0.05 && r.time_s <= s.to_s + 0.05)
}

/// chain marks the pieces of the longest reachable chain (dynamic programming over pieces
/// sorted by start).
fn chain(ss: &[Span], by_id: &HashMap<i64, &NTrack>, cfg: CConfig) -> Vec<bool> {
    let n = ss.len();
    let mut dp = vec![0.0; n];
    let mut back = vec![-1i64; n];
    let mut best: i64 = -1;
    for j in 0..n {
        back[j] = -1;
        let pj = &by_id[&ss[j].track].points[ss[j].from];
        for i in (0..j).rev() {
            if ss[i].to_s > ss[j].from_s {
                continue; // overlap
            }
            let dt = ss[j].from_s - ss[i].to_s;
            if dt > cfg.look_back_s {
                continue;
            }
            let pi = &by_id[&ss[i].track].points[ss[i].to];
            // Go on arm64 fuses MaxSpeed*dt+SlackM.
            if go_hypot(pj.x - pi.x, pj.y - pi.y) <= cfg.max_speed.mul_add(dt, cfg.slack_m)
                && (back[j] < 0 || dp[i] > dp[back[j] as usize])
            {
                back[j] = i as i64;
            }
        }
        dp[j] = ss[j].to_s - ss[j].from_s + PIECE_WEIGHT_S;
        if back[j] >= 0 {
            dp[j] += dp[back[j] as usize];
        }
        if best < 0 || dp[j] > dp[best as usize] {
            best = j as i64;
        }
    }
    let mut keep = vec![false; n];
    let mut j = best;
    while j >= 0 {
        keep[j as usize] = true;
        j = back[j as usize];
    }
    keep
}

/// math.Hypot as Go computes it on arm64 (`p * Sqrt(1+q*q)`, `1+q*q` fused).
fn go_hypot(p: f64, q: f64) -> f64 {
    let (mut p, mut q) = (p.abs(), q.abs());
    if p.is_infinite() || q.is_infinite() {
        return f64::INFINITY;
    }
    if p.is_nan() || q.is_nan() {
        return f64::NAN;
    }
    if p < q {
        std::mem::swap(&mut p, &mut q);
    }
    if p == 0.0 {
        return 0.0;
    }
    q /= p;
    p * q.mul_add(q, 1.0).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::numbers::NPoint;

    /// ctrack builds a track at 10 Hz from t0 to t1 s at x(t), y = 0, all with number n.
    fn ctrack(id: i64, t0: f64, t1: f64, x: impl Fn(f64) -> f64, n: i64) -> (NTrack, Vec<i64>) {
        let mut t = NTrack { id, team: "heim".to_string(), ..Default::default() };
        let mut nums = Vec::new();
        let mut s = t0;
        while s <= t1 + 1e-9 {
            t.points.push(NPoint { time_s: s, x: x(s), ..Default::default() });
            nums.push(n);
            s += 0.1;
        }
        (t, nums)
    }

    fn run(ts: &[NTrack], nums: Vec<Vec<i64>>) -> (NResult, i64) {
        let mut res = NResult::default();
        for (t, n) in ts.iter().zip(nums) {
            res.point_number.insert(t.id, n);
        }
        let c = continuity(ts, &mut res, CConfig::default());
        (res, c)
    }

    fn all_zero(v: &[i64]) -> bool {
        v.iter().all(|&n| n == 0)
    }

    #[test]
    fn continuity_flicker() {
        let (a, na) = ctrack(1, 10.0, 20.0, |_| 0.0, 8);
        let (b, nb) = ctrack(2, 14.0, 14.4, |_| 10.0, 8);
        let (res, n) = run(&[a, b], vec![na, nb]);
        assert!(n == 1 && all_zero(&res.point_number[&2]) && res.point_number[&1][0] == 8, "cleared {n}, B {:?}", res.point_number[&2]);
    }

    #[test]
    fn continuity_reachable_switch() {
        let (a, na) = ctrack(1, 10.0, 12.0, |_| 0.0, 8);
        let (b, nb) = ctrack(2, 12.2, 12.8, |_| 1.0, 8);
        let (res, n) = run(&[a, b], vec![na, nb]);
        assert!(n == 0 && !all_zero(&res.point_number[&2]), "reachable switch cleared: {n}");
    }

    #[test]
    fn continuity_flicker_between_short_pieces() {
        // a short piece far away between two short reachable ones: the far one goes
        let (a, na) = ctrack(1, 10.0, 10.8, |_| 0.0, 8);
        let (b, nb) = ctrack(2, 10.9, 11.2, |_| 15.0, 8);
        let (c, nc) = ctrack(3, 11.3, 12.0, |_| 0.5, 8);
        let (res, n) = run(&[a, b, c], vec![na, nb, nc]);
        assert!(
            n == 1 && all_zero(&res.point_number[&2]) && !all_zero(&res.point_number[&1]) && !all_zero(&res.point_number[&3]),
            "cleared {n}"
        );
    }

    #[test]
    fn continuity_long_piece_stays() {
        let (a, na) = ctrack(1, 10.0, 20.0, |_| 0.0, 8);
        let (b, nb) = ctrack(2, 14.0, 16.0, |_| 10.0, 8); // 2 s: outside the chain, but long
        let (res, n) = run(&[a.clone(), b], vec![na.clone(), nb]);
        assert!(n == 0 && !all_zero(&res.point_number[&2]), "long piece cleared: {n}");
        // other teams and other numbers are independent
        let (c, nc) = ctrack(3, 14.0, 14.4, |_| 10.0, 9);
        let (res, n) = run(&[a, c], vec![na, nc]);
        assert!(n == 0 && !all_zero(&res.point_number[&3]), "other number cleared: {n}");
    }
}
