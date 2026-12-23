//! Links per-frame person detections to paths (tracks) in court coordinates
//! (ByteTrack-like two-stage assignment with a constant-velocity Kalman filter). Working
//! on the floor instead of the image makes camera pans irrelevant. No OpenCV.
//! Port of internal/mot.

mod hungarian;
mod kalman;

use std::collections::BTreeMap;

pub use hungarian::assign;
use kalman::Kalman;

// Point statuses.
pub const MEASURED: &str = "gemessen";
pub const PREDICTED: &str = "vorhergesagt";
/// Interpolated: filled in a short gap (player hidden, seen again shortly after).
pub const INTERPOLATED: &str = "interpoliert";

/// Obs is one detection in a frame.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Obs {
    /// index into the caller's detection list
    pub idx: i64,
    pub x: f64,
    pub y: f64,
    pub score: f64,
    /// position noise (m)
    pub sigma: f64,
    /// appearance (mean Lab of the torso)
    pub color: [f64; 3],
    /// colour group (role) of the detection; "" = unknown
    pub group: String,
    /// appearance embedding (L2-normalised), None = unknown
    pub emb: Option<Vec<f32>>,
}

/// Frame is the input of one video frame. measured=false: no camera pose, no detections.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Frame {
    pub frame: i64,
    pub time_s: f64,
    pub measured: bool,
    pub obs: Vec<Obs>,
}

/// Config of the tracker.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Config {
    /// max distance prediction <-> detection (m)
    pub gate: f64,
    /// metres per unit of colour distance / 100
    pub color_weight: f64,
    /// detections below are only used to continue tracks
    pub high_score: f64,
    /// predict hidden (but in view) players at most this long
    pub max_predict_s: f64,
    /// detections before a new track counts
    pub min_hits: i64,
    /// max speed (m/s) to continue a paused track
    pub revive_speed: f64,
    /// max colour distance to continue a paused track
    pub revive_color: f64,
    /// metres per unit of embedding cosine distance in the cost
    pub emb_weight: f64,
    /// larger embedding distance: never the same person
    pub emb_gate: f64,
    /// max embedding distance to continue a paused track
    pub revive_emb: f64,
    /// paused tracks older than this are not continued
    pub revive_max_s: f64,
    /// process noise (m/s^2)
    pub accel_noise: f64,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            gate: 1.5,
            color_weight: 1.0,
            high_score: 0.5,
            max_predict_s: 0.8,
            min_hits: 3,
            revive_speed: 6.0,
            revive_color: 25.0,
            revive_max_s: 12.0,
            accel_noise: 4.0,
            // From the re-ID spike: same player over 0.1 s median 0.07 / P90 0.18,
            // team mates median 0.25. No hard gate: turning or occluded players change
            // their embedding a lot, and a gate of 0.45 broke tracks (test excerpt: mean
            // track 37 s instead of 48 s, swaps 4.1 % vs 4.5 %, before re-ID 4.8 %).
            emb_weight: 6.0,
            emb_gate: f64::INFINITY,
            revive_emb: 0.30,
        }
    }
}

pub fn default_config() -> Config {
    Config::default()
}

/// Point is one position of a track.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Point {
    pub frame: i64,
    pub time_s: f64,
    pub x: f64,
    pub y: f64,
    pub status: &'static str,
    /// detection index, -1 if predicted
    pub obs_idx: i64,
}

/// Track is the path of one person.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Track {
    pub id: i64,
    pub points: Vec<Point>,
    color: [f64; 3],
    n_color: i64,
    kf: Kalman,
    /// time of the last detection
    last_t: f64,
    hits: i64,
    emb: Option<Vec<f32>>,
    groups: BTreeMap<String, i64>,
    paused: bool,
    dead: bool,
}

fn color_dist(a: &[f64; 3], b: &[f64; 3]) -> f64 {
    ((a[0] - b[0]) * (a[0] - b[0]) * 0.25
        + (a[1] - b[1]) * (a[1] - b[1])
        + (a[2] - b[2]) * (a[2] - b[2]))
        .sqrt()
}

impl Track {
    /// Color is the mean appearance of the track's detections.
    pub fn color(&self) -> [f64; 3] {
        self.color
    }

    /// group is the majority colour group of the track ("" while unknown). Go iterates a
    /// map here, so a tie between two groups is resolved randomly; here the
    /// alphabetically first wins.
    fn group(&self) -> &str {
        let (mut best, mut bn, mut total) = ("", 0, 0);
        for (g, &n) in &self.groups {
            total += n;
            if n > bn {
                best = g;
                bn = n;
            }
        }
        if total < 3 {
            return "";
        }
        best
    }

    fn add_group(&mut self, g: &str) {
        if g.is_empty() {
            return;
        }
        *self.groups.entry(g.to_string()).or_insert(0) += 1;
    }

    /// same_group: a detection of another colour group (other team, goalkeeper, referee)
    /// must not continue a track.
    fn same_group(&self, g: &str) -> bool {
        let tg = self.group();
        tg.is_empty() || g.is_empty() || tg == g
    }

    /// add_emb keeps a running mean of the track's embeddings (re-normalised), weighted
    /// towards the last ~2 s of measurements.
    fn add_emb(&mut self, e: Option<&Vec<f32>>) {
        let Some(e) = e else { return };
        let Some(emb) = self.emb.as_mut() else {
            self.emb = Some(e.clone());
            return;
        };
        const W: f64 = 0.05;
        let mut n = 0.0f64;
        for i in 0..emb.len() {
            emb[i] = ((1.0 - W) * emb[i] as f64 + W * e[i] as f64) as f32;
            n += emb[i] as f64 * emb[i] as f64;
        }
        n = n.sqrt();
        for x in emb.iter_mut() {
            *x /= n as f32;
        }
    }

    /// emb_dist is the cosine distance to the track's appearance (-1 if unknown).
    fn emb_dist(&self, e: Option<&Vec<f32>>) -> f64 {
        let (Some(emb), Some(e)) = (self.emb.as_ref(), e) else {
            return -1.0;
        };
        let mut s = 0.0f64;
        for i in 0..e.len() {
            s += emb[i] as f64 * e[i] as f64;
        }
        1.0 - s
    }

    fn add_color(&mut self, c: [f64; 3]) {
        self.n_color += 1;
        let w = 1.0 / self.n_color.min(50) as f64;
        for i in 0..3 {
            self.color[i] += w * (c[i] - self.color[i]);
        }
    }

    fn last_measured(&self) -> Point {
        for p in self.points.iter().rev() {
            if p.status == MEASURED {
                return *p;
            }
        }
        self.points[self.points.len() - 1]
    }
}

/// One assignment stage: matches tracks to detections (Hungarian on gated costs),
/// updates the matched tracks and returns the unused detections.
fn match_stage<'a>(
    all: &mut [Track],
    matched: &mut [bool],
    tracks: &[usize],
    obs: Vec<&'a Obs>,
    use_color: bool,
    cfg: &Config,
    fr: &Frame,
) -> Vec<&'a Obs> {
    if tracks.is_empty() || obs.is_empty() {
        return obs;
    }
    let mut cost = vec![vec![0.0f64; obs.len()]; tracks.len()];
    for (i, &ti) in tracks.iter().enumerate() {
        let t = &all[ti];
        for (j, o) in obs.iter().enumerate() {
            let (px, py) = t.kf.pos();
            let d = (o.x - px).hypot(o.y - py);
            let gate = cfg.gate + 2.0 * t.kf.pos_std();
            let ed = t.emb_dist(o.emb.as_ref());
            if d > gate || !t.same_group(&o.group) || ed > cfg.emb_gate {
                cost[i][j] = f64::INFINITY;
                continue;
            }
            let mut c = d;
            if use_color && t.n_color > 0 {
                c += cfg.color_weight * color_dist(&t.color, &o.color) / 100.0 * cfg.gate;
            }
            if ed >= 0.0 {
                c += cfg.emb_weight * ed / 6.0 * cfg.gate;
            }
            cost[i][j] = c;
        }
    }
    let res = assign(&cost);
    let mut used = vec![false; obs.len()];
    for (i, &j) in res.iter().enumerate() {
        if j < 0 {
            continue;
        }
        let j = j as usize;
        let (ti, o) = (tracks[i], obs[j]);
        used[j] = true;
        matched[ti] = true;
        let t = &mut all[ti];
        t.kf.update(o.x, o.y, o.sigma);
        t.add_color(o.color);
        t.add_group(&o.group);
        t.add_emb(o.emb.as_ref());
        t.last_t = fr.time_s;
        t.hits += 1;
        let (x, y) = t.kf.pos();
        t.points.push(Point {
            frame: fr.frame,
            time_s: fr.time_s,
            x,
            y,
            status: MEASURED,
            obs_idx: o.idx,
        });
    }
    obs.into_iter()
        .enumerate()
        .filter(|(j, _)| !used[*j])
        .map(|(_, o)| o)
        .collect()
}

/// Run tracks all frames (sorted by frame number). `vis` reports whether a floor
/// position is inside the image of a frame.
pub fn run(
    frames: &[Frame],
    mut vis: impl FnMut(i64, f64, f64) -> bool,
    cfg: Config,
) -> Vec<Track> {
    // all tracks live in `all`; active holds indices into it
    let mut all: Vec<Track> = Vec::new();
    let mut active: Vec<usize> = Vec::new();
    let mut next_id = 1;
    for fr in frames {
        // Predict.
        for &t in &active {
            all[t].kf.predict(fr.time_s, cfg.accel_noise);
        }
        if !fr.measured {
            continue;
        }
        let mut high: Vec<&Obs> = Vec::new();
        let mut low: Vec<&Obs> = Vec::new();
        for o in &fr.obs {
            if o.score >= cfg.high_score {
                high.push(o);
            } else {
                low.push(o);
            }
        }
        let mut matched = vec![false; all.len()];
        // Stage 1: confirmed tracks first, then tentative ones, with high-score detections.
        let mut confirmed = Vec::new();
        let mut tentative = Vec::new();
        for &t in &active {
            if all[t].hits >= cfg.min_hits {
                confirmed.push(t);
            } else {
                tentative.push(t);
            }
        }
        high = match_stage(&mut all, &mut matched, &confirmed, high, true, &cfg, fr);
        // Stage 2: low-score detections only continue confirmed tracks.
        let unmatched_conf: Vec<usize> =
            confirmed.iter().copied().filter(|&t| !matched[t]).collect();
        match_stage(
            &mut all,
            &mut matched,
            &unmatched_conf,
            low,
            false,
            &cfg,
            fr,
        );
        high = match_stage(&mut all, &mut matched, &tentative, high, true, &cfg, fr);
        // Unmatched tracks: predict while visible, otherwise pause.
        let mut next = Vec::new();
        for &ti in &active {
            if matched[ti] {
                next.push(ti);
                continue;
            }
            let t = &mut all[ti];
            if t.hits < cfg.min_hits {
                // Tentative track without detection: drop.
                t.dead = true;
                continue;
            }
            let (x, y) = t.kf.pos();
            if fr.time_s - t.last_t <= cfg.max_predict_s && vis(fr.frame, x, y) {
                // A hidden player rarely keeps running straight: let the velocity decay so
                // predictions do not fly across the court.
                t.kf.s[0][1] *= 0.9;
                t.kf.s[1][1] *= 0.9;
                t.points.push(Point {
                    frame: fr.frame,
                    time_s: fr.time_s,
                    x,
                    y,
                    status: PREDICTED,
                    obs_idx: -1,
                });
                next.push(ti);
                continue;
            }
            t.paused = true;
        }
        // New tracks, possibly continuing a paused one.
        for o in high {
            let mut best: Option<usize> = None;
            let mut best_c = f64::INFINITY;
            for (ti, t) in all.iter().enumerate() {
                if !t.paused || t.dead || fr.time_s - t.last_t > cfg.revive_max_s {
                    continue;
                }
                let lp = t.last_measured();
                let dt = fr.time_s - t.last_t;
                let d = (o.x - lp.x).hypot(o.y - lp.y);
                if d > cfg.revive_speed * dt + cfg.gate {
                    continue;
                }
                let cd = color_dist(&t.color, &o.color);
                let ed = t.emb_dist(o.emb.as_ref());
                if cd > cfg.revive_color || !t.same_group(&o.group) || ed > cfg.revive_emb {
                    continue;
                }
                // Prefer recent, near, similar tracks.
                let mut c = d / (cfg.revive_speed * dt + cfg.gate)
                    + cd / cfg.revive_color
                    + dt / cfg.revive_max_s;
                if ed >= 0.0 {
                    c += ed / cfg.revive_emb;
                }
                if c < best_c {
                    best = Some(ti);
                    best_c = c;
                }
            }
            if let Some(bi) = best {
                let b = &mut all[bi];
                b.paused = false;
                b.kf = Kalman::new(o.x, o.y, o.sigma, fr.time_s);
                b.add_color(o.color);
                b.add_group(&o.group);
                b.add_emb(o.emb.as_ref());
                b.last_t = fr.time_s;
                b.hits += 1;
                b.points.push(Point {
                    frame: fr.frame,
                    time_s: fr.time_s,
                    x: o.x,
                    y: o.y,
                    status: MEASURED,
                    obs_idx: o.idx,
                });
                next.push(bi);
                continue;
            }
            let mut t = Track {
                id: next_id,
                kf: Kalman::new(o.x, o.y, o.sigma, fr.time_s),
                last_t: fr.time_s,
                hits: 1,
                ..Default::default()
            };
            next_id += 1;
            t.add_color(o.color);
            t.add_group(&o.group);
            t.add_emb(o.emb.as_ref());
            t.points.push(Point {
                frame: fr.frame,
                time_s: fr.time_s,
                x: o.x,
                y: o.y,
                status: MEASURED,
                obs_idx: o.idx,
            });
            all.push(t);
            next.push(all.len() - 1);
        }
        active = next;
    }
    let mut out: Vec<Track> = Vec::new();
    for mut t in all {
        if t.hits >= cfg.min_hits && !t.dead {
            // Trailing predictions carry no information.
            while t.points.last().is_some_and(|p| p.status == PREDICTED) {
                t.points.pop();
            }
            out.push(t);
        }
    }
    hb_gocompat::sort::slice(&mut out, |a, b| a.id < b.id);
    for (i, t) in out.iter_mut().enumerate() {
        t.id = i as i64 + 1;
    }
    out
}

/// Smooth returns the positions smoothed with a centred moving average over ±half_s
/// seconds, within contiguous segments (no smoothing across gaps > max_gap_s).
pub fn smooth(pts: &[Point], half_s: f64, max_gap_s: f64) -> Vec<[f64; 2]> {
    let mut out = vec![[0.0; 2]; pts.len()];
    let mut start = 0;
    for i in 0..=pts.len() {
        if i == pts.len() || (i > 0 && pts[i].time_s - pts[i - 1].time_s > max_gap_s) {
            let mut lo = start;
            for j in start..i {
                while pts[j].time_s - pts[lo].time_s > half_s {
                    lo += 1;
                }
                let (mut sx, mut sy) = (0.0, 0.0);
                let mut n = 0;
                let mut k = lo;
                while k < i && pts[k].time_s - pts[j].time_s <= half_s {
                    sx += pts[k].x;
                    sy += pts[k].y;
                    n += 1;
                    k += 1;
                }
                out[j] = [sx / n as f64, sy / n as f64];
            }
            start = i;
        }
    }
    out
}

/// RobustSmooth smooths a track's positions and ignores outliers: a position that lies
/// more than outlier_m from the median of its neighbours within ±median_s is dropped (e.g.
/// a foot point hidden behind another player), the rest is averaged with Gaussian
/// weights (sigma sigma_s, window ±3 sigma). Smoothing never crosses gaps > max_gap_s.
/// Outliers get the smoothed position of their neighbours.
pub fn robust_smooth(
    pts: &[Point],
    median_s: f64,
    outlier_m: f64,
    sigma_s: f64,
    max_gap_s: f64,
) -> Vec<[f64; 2]> {
    let n = pts.len();
    let mut out = vec![[0.0; 2]; n];
    // Segments without gaps.
    let mut start = 0;
    for i in 0..=n {
        if i < n && (i == 0 || pts[i].time_s - pts[i - 1].time_s <= max_gap_s) {
            continue;
        }
        smooth_segment(
            &pts[start..i],
            &mut out[start..i],
            median_s,
            outlier_m,
            sigma_s,
        );
        start = i;
    }
    out
}

/// `sort.Float64s` (NaNs first, then ascending).
fn sort_float64s(s: &mut [f64]) {
    s.sort_by(|a, b| match (a.is_nan(), b.is_nan()) {
        (true, true) => std::cmp::Ordering::Equal,
        (true, false) => std::cmp::Ordering::Less,
        (false, true) => std::cmp::Ordering::Greater,
        _ => a.partial_cmp(b).unwrap(),
    });
}

fn smooth_segment(
    pts: &[Point],
    out: &mut [[f64; 2]],
    median_s: f64,
    outlier_m: f64,
    sigma_s: f64,
) {
    let n = pts.len();
    if n == 0 {
        return;
    }
    let mut ok = vec![false; n];
    let (mut lo, mut hi) = (0, 0);
    let mut xs: Vec<f64> = Vec::with_capacity(64);
    let mut ys: Vec<f64> = Vec::with_capacity(64);
    for i in 0..n {
        while pts[i].time_s - pts[lo].time_s > median_s {
            lo += 1;
        }
        while hi < n && pts[hi].time_s - pts[i].time_s <= median_s {
            hi += 1;
        }
        xs.clear();
        ys.clear();
        for p in &pts[lo..hi] {
            xs.push(p.x);
            ys.push(p.y);
        }
        sort_float64s(&mut xs);
        sort_float64s(&mut ys);
        let (mx, my) = (xs[xs.len() / 2], ys[ys.len() / 2]);
        ok[i] = (pts[i].x - mx).hypot(pts[i].y - my) <= outlier_m;
    }
    let (mut lo, mut hi) = (0, 0);
    let w3 = 3.0 * sigma_s;
    for i in 0..n {
        while pts[i].time_s - pts[lo].time_s > w3 {
            lo += 1;
        }
        while hi < n && pts[hi].time_s - pts[i].time_s <= w3 {
            hi += 1;
        }
        let (mut sx, mut sy, mut sw) = (0.0, 0.0, 0.0);
        for k in lo..hi {
            if !ok[k] {
                continue;
            }
            let dt = pts[k].time_s - pts[i].time_s;
            let w = (-dt * dt / (2.0 * sigma_s * sigma_s)).exp();
            sx += w * pts[k].x;
            sy += w * pts[k].y;
            sw += w;
        }
        out[i] = if sw > 0.0 {
            [sx / sw, sy / sw]
        } else {
            [pts[i].x, pts[i].y]
        };
    }
}

#[cfg(test)]
mod tests;
