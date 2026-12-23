//! Links ball candidates to one ball position per frame and splits the result into
//! sections (at a player, free flight). Candidates are compared as viewing directions
//! (azimuth/elevation of the world ray), so camera pans do not disturb the motion model.
//! No OpenCV. Port of internal/ball.

use std::collections::{BTreeMap, HashMap};

/// Cand is one ball candidate.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Cand {
    pub frame: i64,
    pub t: f64,
    /// viewing direction (radians)
    pub az: f64,
    pub el: f64,
    pub u: f64,
    pub v: f64,
    pub score: f64,
    pub src: String,
}

/// Point is the chosen ball position of a frame.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Point {
    pub frame: i64,
    pub t: f64,
    pub az: f64,
    pub el: f64,
    pub u: f64,
    pub v: f64,
    pub score: f64,
    /// tracklet id
    pub track: i64,
}

/// Config of the linker.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Config {
    /// max distance prediction <-> candidate (radians)
    pub gate_rad: f64,
    /// frames without candidate before a tracklet ends
    pub max_miss: i64,
    /// tracklets shorter than this are dropped
    pub min_len: usize,
    /// a tracklet that hardly moves for longer is a resting ball
    pub max_still_s: f64,
    pub still_rad: f64,
    /// score bonus for detector candidates
    pub det_bonus: f64,
}

impl Default for Config {
    fn default() -> Self {
        Config { gate_rad: 0.03, max_miss: 4, min_len: 5, max_still_s: 2.0, still_rad: 0.01, det_bonus: 1.0 }
    }
}

pub fn default_config() -> Config {
    Config::default()
}

struct Tracklet {
    id: i64,
    pts: Vec<Point>,
    miss: i64,
    score: f64,
}

impl Tracklet {
    fn predict(&self, t: f64) -> (f64, f64) {
        let n = self.pts.len();
        let last = self.pts[n - 1];
        if n == 1 {
            return (last.az, last.el);
        }
        let prev = self.pts[n - 2];
        let dt = last.t - prev.t;
        if dt <= 0.0 {
            return (last.az, last.el);
        }
        let k = (t - last.t) / dt;
        (last.az + k * (last.az - prev.az), last.el + k * (last.el - prev.el))
    }
}

/// Link builds tracklets and picks at most one ball per frame (best tracklets first).
pub fn link(cands: &[Cand], cfg: Config) -> Vec<Point> {
    let mut by_frame: HashMap<i64, Vec<&Cand>> = HashMap::new();
    let mut frames = Vec::new();
    for c in cands {
        by_frame
            .entry(c.frame)
            .or_insert_with(|| {
                frames.push(c.frame);
                Vec::new()
            })
            .push(c);
    }
    frames.sort();
    // tracklets live in `pool`; active/done hold indices
    let mut pool: Vec<Tracklet> = Vec::new();
    let mut active: Vec<usize> = Vec::new();
    let mut done: Vec<usize> = Vec::new();
    let mut next_id = 1;
    for f in frames {
        let cs = &by_frame[&f];
        let mut used = vec![false; cs.len()];
        // Greedy matching: closest (tracklet, candidate) pairs first.
        struct Pair {
            t: usize,
            j: usize,
            d: f64,
        }
        let mut pairs = Vec::new();
        for &t in &active {
            let tr = &pool[t];
            let (pa, pe) = tr.predict(cs[0].t);
            let gate = cfg.gate_rad * (1 + tr.miss) as f64;
            for (j, c) in cs.iter().enumerate() {
                let d = (c.az - pa).hypot(c.el - pe);
                if d <= gate {
                    pairs.push(Pair { t, j, d });
                }
            }
        }
        hb_gocompat::sort::slice(&mut pairs, |a, b| a.d < b.d);
        let mut got = vec![false; pool.len()];
        for p in &pairs {
            if got[p.t] || used[p.j] {
                continue;
            }
            got[p.t] = true;
            used[p.j] = true;
            let c = cs[p.j];
            let tr = &mut pool[p.t];
            tr.pts.push(Point { frame: c.frame, t: c.t, az: c.az, el: c.el, u: c.u, v: c.v, score: c.score, track: tr.id });
            tr.miss = 0;
        }
        let mut next = Vec::new();
        for &t in &active {
            if !got[t] {
                pool[t].miss += 1;
                if pool[t].miss > cfg.max_miss {
                    done.push(t);
                    continue;
                }
            }
            next.push(t);
        }
        for (j, c) in cs.iter().enumerate() {
            if !used[j] {
                pool.push(Tracklet {
                    id: next_id,
                    pts: vec![Point { frame: c.frame, t: c.t, az: c.az, el: c.el, u: c.u, v: c.v, score: c.score, track: next_id }],
                    miss: 0,
                    score: 0.0,
                });
                next_id += 1;
                next.push(pool.len() - 1);
            }
        }
        active = next;
    }
    done.extend(active);
    // Score tracklets: length, detector support and movement; drop resting balls.
    let mut keep = Vec::new();
    for t in done {
        let tr = &mut pool[t];
        if tr.pts.len() < cfg.min_len {
            continue;
        }
        let (mut path, mut s) = (0.0, 0.0);
        for (i, p) in tr.pts.iter().enumerate() {
            s += p.score;
            if i > 0 {
                path += (p.az - tr.pts[i - 1].az).hypot(p.el - tr.pts[i - 1].el);
            }
        }
        let dur = tr.pts[tr.pts.len() - 1].t - tr.pts[0].t;
        if dur > cfg.max_still_s && path < cfg.still_rad * dur {
            continue;
        }
        tr.score = s * cfg.det_bonus + tr.pts.len() as f64 * 0.2 + (path / 0.02).min(5.0);
        keep.push(t);
    }
    hb_gocompat::sort::slice(&mut keep, |&a, &b| pool[a].score > pool[b].score);
    let mut taken: BTreeMap<i64, Point> = BTreeMap::new();
    for &t in &keep {
        let tr = &pool[t];
        let overlap = tr.pts.iter().filter(|p| taken.contains_key(&p.frame)).count();
        if overlap > tr.pts.len() / 4 {
            continue;
        }
        for p in &tr.pts {
            taken.entry(p.frame).or_insert(*p);
        }
    }
    // sorted by frame (frames are unique keys)
    taken.into_values().collect()
}

// Section kinds.
pub const AT_PLAYER: &str = "am_spieler";
pub const FLIGHT: &str = "flug";

/// Section is a run of frames with the ball at one player or in free flight.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Section {
    pub kind: &'static str,
    /// first and last frame
    pub from: i64,
    pub to: i64,
    /// player track at the ball (AtPlayer), -1 otherwise
    pub holder: i64,
    /// Flight: player before, -1 if unknown
    pub from_holder: i64,
    /// Flight: player after, -1 if unknown
    pub to_holder: i64,
    pub points: Vec<Point>,
}

/// Sections splits the ball positions into "at player" and "flight" sections. Gaps
/// longer than max_gap frames end a section. `holder` reports which player (track id)
/// holds the ball at a frame, if any.
pub fn sections(pts: &[Point], mut holder: impl FnMut(i64, f64, f64) -> Option<i64>, max_gap: i64) -> Vec<Section> {
    let mut out: Vec<Section> = Vec::new();
    let mut cur: Option<Section> = None;
    for (i, p) in pts.iter().enumerate() {
        if i > 0 && p.frame - pts[i - 1].frame > max_gap
            && let Some(c) = cur.take()
        {
            out.push(c);
        }
        let (kind, h) = match holder(p.frame, p.u, p.v) {
            Some(h) => (AT_PLAYER, h),
            None => (FLIGHT, -1),
        };
        let new = match &cur {
            None => true,
            Some(c) => c.kind != kind || (kind == AT_PLAYER && c.holder != h),
        };
        if new {
            if let Some(c) = cur.take() {
                out.push(c);
            }
            cur = Some(Section { kind, from: p.frame, holder: h, from_holder: -1, to_holder: -1, ..Default::default() });
        }
        let c = cur.as_mut().unwrap();
        c.to = p.frame;
        c.points.push(*p);
    }
    if let Some(c) = cur.take() {
        out.push(c);
    }
    // Flights: holder before and after.
    for i in 0..out.len() {
        if out[i].kind != FLIGHT {
            continue;
        }
        if i > 0 && out[i - 1].kind == AT_PLAYER && out[i].from - out[i - 1].to <= max_gap {
            out[i].from_holder = out[i - 1].holder;
        }
        if i + 1 < out.len() && out[i + 1].kind == AT_PLAYER && out[i + 1].from - out[i].to <= max_gap {
            out[i].to_holder = out[i + 1].holder;
        }
    }
    out
}

#[cfg(test)]
mod tests;
