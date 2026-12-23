//! Turns per-frame rotation measurements into poses (status ok / interpoliert /
//! fehlgeschlagen). The measuring tracker (OpenCV) lives in package tracker.
//! Port of internal/track.

use std::collections::BTreeMap;

use hb_geometry::{Pose, STATUS_FAILED, STATUS_INTERPOLATED, STATUS_OK};
use hb_la::Mat3;

/// The tracking thresholds (documented in docs/development/detection.md).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Config {
    pub min_inliers: i64,
    pub min_inlier_ratio: f64,
    /// SIFT matches vs. a keyframe taken at another time
    pub anchor_min_inlier_ratio: f64,
    pub anchor_every: i64,
    pub anchor_keyframes: i64,
    pub max_gap_s: f64,
    /// A frame is blurry if its sharpness is below blur_fraction x the median sharpness of
    /// the frames within +-blur_window_s (relative to the scene currently in view).
    pub blur_fraction: f64,
    pub blur_window_s: f64,
    /// at work resolution
    pub klt_thresh_px: f64,
    /// at full resolution
    pub sift_thresh_px: f64,
    pub lost_full_search_every: i64,
    pub sift_features: i64,
}

impl Default for Config {
    /// The thresholds of the spike.
    fn default() -> Self {
        Config {
            min_inliers: 40,
            min_inlier_ratio: 0.4,
            anchor_min_inlier_ratio: 0.25,
            anchor_every: 15,
            anchor_keyframes: 2,
            max_gap_s: 3.0,
            blur_fraction: 0.5,
            blur_window_s: 2.0,
            klt_thresh_px: 1.0,
            sift_thresh_px: 2.0,
            lost_full_search_every: 10,
            sift_features: 4000,
        }
    }
}

/// The thresholds of the spike.
pub fn default_config() -> Config {
    Config::default()
}

/// The raw estimate of one frame.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Measurement {
    pub frame: i64,
    pub time_s: f64,
    pub r: Option<Mat3>,
    pub inliers: i64,
    /// inlier count and ratio thresholds met
    pub meets: bool,
    pub sharpness: f64,
    /// "chain", "anchor" or ""
    pub source: String,
    /// video part of the frame (change video-parts): no interpolation across parts
    pub part: usize,
}

/// Go `sort.Search(n, f)`: the smallest i in [0, n) with f(i) true (n if none).
fn search(n: usize, f: impl Fn(usize) -> bool) -> usize {
    let (mut i, mut j) = (0, n);
    while i < j {
        let h = (i + j) / 2;
        if !f(h) {
            i = h + 1;
        } else {
            j = h;
        }
    }
    i
}

/// Flags frames whose sharpness is below blur_fraction x the rolling median
/// (+-blur_window_s). times must be sorted.
pub fn blurry_frames(times: &[f64], sharpness: &[f64], cfg: &Config) -> Vec<bool> {
    times
        .iter()
        .enumerate()
        .map(|(i, &t)| {
            let lo = search(times.len(), |j| times[j] >= t - cfg.blur_window_s);
            let hi = search(times.len(), |j| times[j] > t + cfg.blur_window_s);
            sharpness[i] < cfg.blur_fraction * hb_la::median(&sharpness[lo..hi])
        })
        .collect()
}

/// Assigns the status per frame: ok / interpoliert (slerp over gaps up to max_gap_s) /
/// fehlgeschlagen.
pub fn finalize(meas: &[Measurement], cfg: &Config) -> Vec<Pose> {
    if meas.is_empty() {
        return Vec::new();
    }
    let times: Vec<f64> = meas.iter().map(|m| m.time_s).collect();
    let sharp: Vec<f64> = meas.iter().map(|m| m.sharpness).collect();
    let blurry = blurry_frames(&times, &sharp, cfg);
    let good: Vec<bool> = meas.iter().enumerate().map(|(i, m)| m.r.is_some() && m.meets && !blurry[i]).collect();
    let ok_idx: Vec<usize> = (0..meas.len()).filter(|&i| good[i]).collect();
    let mut poses = Vec::with_capacity(meas.len());
    for (i, m) in meas.iter().enumerate() {
        if good[i] {
            poses.push(Pose { frame: m.frame, time_s: m.time_s, r: m.r, status: STATUS_OK.into(), inliers: m.inliers });
            continue;
        }
        let j = search(ok_idx.len(), |k| ok_idx[k] >= i);
        let mut p = Pose { frame: m.frame, time_s: m.time_s, r: None, status: STATUS_FAILED.into(), inliers: m.inliers };
        if j > 0 && j < ok_idx.len() {
            let (pv, nx) = (&meas[ok_idx[j - 1]], &meas[ok_idx[j]]);
            if nx.time_s - pv.time_s <= cfg.max_gap_s + 1e-9 && pv.part == nx.part {
                let a = (m.time_s - pv.time_s) / (nx.time_s - pv.time_s);
                p.r = Some(hb_camera::slerp(&pv.r.unwrap(), &nx.r.unwrap(), a));
                p.status = STATUS_INTERPOLATED.into();
            }
        }
        poses.push(p);
    }
    poses
}

/// Lead of the latest measurement over a frame (s) beyond which later measurements no
/// longer change its pose; besides max_gap_s and blur_window_s a margin for the rounding of
/// the frame times.
const STREAM_MARGIN_S: f64 = 0.5;
/// Frames handed on by [`Stream::ready`] at once at least (one finalize over the window each
/// time).
const STREAM_CHUNK: usize = 30;

/// Hands on the poses of [`finalize`] while the measurements still arrive, in frame order:
/// a frame's pose depends only on the frames within max_gap_s (the frames around a gap)
/// and their sharpness within blur_window_s, so once the measurements reach further, the
/// pose is final. [`Stream::ready`] computes it with finalize over a window that covers
/// all of that; the result is the one of finalize over all measurements.
#[derive(Debug, Default)]
pub struct Stream {
    /// frames handed on so far
    next: usize,
}

impl Stream {
    pub fn new() -> Stream {
        Stream::default()
    }

    /// The poses that became final since the last call (`meas`: all measurements so far,
    /// in frame order).
    pub fn ready(&mut self, meas: &[Measurement], cfg: &Config) -> Vec<Pose> {
        let Some(last) = meas.last() else {
            return Vec::new();
        };
        let reach = cfg.max_gap_s + cfg.blur_window_s + STREAM_MARGIN_S;
        let end = search(meas.len(), |i| meas[i].time_s + reach >= last.time_s);
        if end < self.next + STREAM_CHUNK {
            return Vec::new();
        }
        // Back far enough for the last ok frame before a gap and its sharpness window.
        let from = meas[self.next].time_s - reach;
        let lo = search(meas.len(), |i| meas[i].time_s >= from);
        let poses = finalize(&meas[lo..], cfg);
        let out = poses[self.next - lo..end - lo].to_vec();
        self.next = end;
        out
    }

    /// After the last measurement: the rest of `all` (finalize over all measurements).
    pub fn rest<'a>(&self, all: &'a [Pose]) -> &'a [Pose] {
        &all[self.next.min(all.len())..]
    }
}

/// The share of each status.
pub fn status_summary(poses: &[Pose]) -> BTreeMap<String, f64> {
    let mut out: BTreeMap<String, f64> =
        [STATUS_OK, STATUS_INTERPOLATED, STATUS_FAILED].iter().map(|s| (s.to_string(), 0.0)).collect();
    for p in poses {
        *out.entry(p.status.clone()).or_insert(0.0) += 1.0;
    }
    let n = 1.max(poses.len()) as f64;
    for v in out.values_mut() {
        *v /= n;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const FPS: f64 = 30.0;

    #[test]
    fn blur_rule_is_relative_to_rolling_median() {
        let mut times = vec![0.0; 900];
        let mut sharp = vec![0.0; 900];
        for i in 0..900 {
            times[i] = i as f64 / FPS;
            sharp[i] = 800.0; // scene changes from detailed to plain
            if times[i] < 15.0 {
                sharp[i] = 3000.0;
            }
        }
        (sharp[100], sharp[101], sharp[600]) = (900.0, 1000.0, 300.0); // motion blur in each scene
        let b = blurry_frames(&times, &sharp, &default_config());
        for (i, &v) in b.iter().enumerate() {
            let want = i == 100 || i == 101 || i == 600;
            assert_eq!(v, want, "frame {i} blurry={v}");
        }
    }

    #[test]
    fn stream_hands_on_the_poses_of_finalize() {
        // Uneven frame times, gaps of every length and blurry frames: the poses handed on
        // while the measurements arrive equal finalize over all of them.
        for seed in [7u64, 11, 23, 42, 99] {
            stream_case(seed);
        }
    }

    fn stream_case(mut seed: u64) {
        let mut rnd = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as f64 / (1u64 << 31) as f64
        };
        let cfg = default_config();
        let mut meas = Vec::new();
        let mut t = 0.0;
        let mut gap = 0;
        for i in 0..6000 {
            t += 1.0 / FPS * (0.5 + rnd());
            if gap == 0 && rnd() < 0.01 {
                gap = (rnd() * 200.0) as i64; // up to 6 s
            }
            let lost = gap > 0;
            gap = (gap - 1).max(0);
            let r = if lost && rnd() < 0.7 { None } else { Some(rot(i)) };
            meas.push(Measurement {
                frame: i,
                time_s: t,
                r,
                inliers: 100,
                meets: !lost || rnd() < 0.02,
                sharpness: if rnd() < 0.05 { 200.0 } else { 1000.0 + 500.0 * rnd() },
                ..Default::default()
            });
        }
        let want = finalize(&meas, &cfg);
        let mut st = Stream::new();
        let mut got = Vec::new();
        for n in 1..=meas.len() {
            got.extend(st.ready(&meas[..n], &cfg));
        }
        assert!(got.len() > 5000, "{} handed on early", got.len());
        got.extend_from_slice(st.rest(&want));
        assert_eq!(got, want);
        assert!(want.iter().any(|p| p.status == STATUS_INTERPOLATED));
        assert!(want.iter().any(|p| p.status == STATUS_FAILED));
    }

    fn rot(i: i64) -> Mat3 {
        hb_camera::matrix_from_pan_tilt_roll(i as f64 * 0.5, -12.0, 0.4)
    }

    #[test]
    fn finalize_interpolates_short_gaps_and_fails_long_ones() {
        let mut meas = Vec::new();
        for i in 0..300 {
            let mut m = Measurement {
                frame: i,
                time_s: i as f64 / FPS,
                r: Some(rot(i)),
                inliers: 100,
                meets: true,
                sharpness: 1000.0,
                ..Default::default()
            };
            if (50..56).contains(&i) || (100..220).contains(&i) {
                // short gap / 4 s: longer than max_gap_s
                m.r = None;
                m.meets = false;
            } else if i == 250 {
                m.sharpness = 100.0; // blurry frame with an estimate
            }
            meas.push(m);
        }
        let poses = finalize(&meas, &default_config());
        for (i, p) in poses.iter().enumerate() {
            let i = i as i64;
            if (50..56).contains(&i) || i == 250 {
                assert!(
                    p.status == STATUS_INTERPOLATED && hb_camera::angle_between(&p.r.unwrap(), &rot(i)) <= 1e-6,
                    "frame {i}: {}",
                    p.status
                );
            } else if (100..220).contains(&i) {
                assert!(p.status == STATUS_FAILED && p.r.is_none(), "frame {i}: {}", p.status);
            } else {
                assert_eq!(p.status, STATUS_OK, "frame {i}");
            }
        }
        let s = status_summary(&poses);
        assert_eq!(s[STATUS_FAILED], 120.0 / 300.0, "summary {s:?}");
    }
}
