//! Detection profiles and box propagation (port of profile.go).

use hb_cv::{LkParams, MatU8};
use hb_jersey::Rectangle;

use crate::Box;

// Profiles of hb detect (analysis-performance spec): chosen from the detector's measured
// time per frame so that the same pipeline runs on slow and fast machines.
pub const PROFILE_AUTO: &str = "auto";
pub const PROFILE_FAST: &str = "schnell"; // every frame, larger model
pub const PROFILE_MEDIUM: &str = "mittel"; // every frame
pub const PROFILE_SLOW: &str = "langsam"; // people every SLOW_STEP-th frame, propagated in between
pub const SLOW_STEP: i64 = 3;
/// YOLOX-M takes about three times as long as YOLOX-S (M2 Pro, CoreML on the GPU: 0.25
/// instead of 0.09 s per frame of the whole detect step). The whole analysis should take
/// at most twice the video, detect at most half of that: the larger model only where it
/// stays below half the frame duration at 30 fps (3 x 6 ms = 18 ms). Before, it was
/// chosen below 50 ms: exactly the fast Macs then needed the longest.
pub const FAST_MAX_MS: f64 = 6.0;
pub const MEDIUM_MAX_MS: f64 = 200.0;
pub const MEASURE_FRAMES: usize = 20;
pub const LARGE_MODEL_PATH: &str = "models/yolox_m.onnx";

/// Profiles lists the selectable profiles (for --profile).
pub const PROFILES: &[&str] = &[PROFILE_AUTO, PROFILE_FAST, PROFILE_MEDIUM, PROFILE_SLOW];

/// ChooseProfile maps the measured milliseconds per frame to a profile.
pub fn choose_profile(ms_per_frame: f64) -> &'static str {
    if ms_per_frame < FAST_MAX_MS {
        PROFILE_FAST
    } else if ms_per_frame <= MEDIUM_MAX_MS {
        PROFILE_MEDIUM
    } else {
        PROFILE_SLOW
    }
}

/// PersonStep is how often people are detected in a profile.
pub fn person_step(profile: &str) -> i64 {
    if profile == PROFILE_SLOW { SLOW_STEP } else { 1 }
}

/// propagate moves person boxes from the previous frame into the current one by the
/// median optical flow (KLT) of corners inside each box; this covers camera pans and
/// player motion. Boxes without enough tracked corners are dropped.
///
/// gocv runs goodFeaturesToTrack on an ROI of the frame, so OpenCV's Sobel sees the real
/// pixels just outside the box: `good_features_to_track_roi` reproduces that.
pub(crate) fn propagate(prev: &MatU8, cur: &MatU8, boxes: &[Box]) -> Vec<Box> {
    // corners of all boxes, then one optical flow call: the image pyramids are built once
    // instead of once per box (the points are tracked independently, same result)
    let mut spans: Vec<(usize, usize, usize)> = Vec::new(); // box, from, to
    let mut all: Vec<[f32; 2]> = Vec::new();
    let bounds = Rectangle::new(0, 0, prev.cols() as i64, prev.rows() as i64);
    for (bi, b) in boxes.iter().enumerate() {
        let r = Rectangle::new(b.x1 as i64, b.y1 as i64, b.x2 as i64, b.y2 as i64).intersect(&bounds);
        if r.dx() < 6 || r.dy() < 6 {
            continue;
        }
        let roi = (r.min_x as usize, r.min_y as usize, r.dx() as usize, r.dy() as usize);
        let corners = hb_cv::good_features_to_track_roi(prev, roi, 25, 0.01, 2.0, 3);
        if corners.len() < 3 {
            continue;
        }
        // Corners are relative to the ROI: shift to frame coordinates.
        let from = all.len();
        all.extend(corners.iter().map(|v| [v[0] + r.min_x as f32, v[1] + r.min_y as f32]));
        spans.push((bi, from, all.len()));
    }
    if all.is_empty() {
        return Vec::new();
    }
    let (next, status, _) = hb_cv::calc_optical_flow_pyr_lk(prev, cur, &all, &LkParams::default());
    let mut out = Vec::new();
    for (bi, from, to) in spans {
        let mut dx = Vec::new();
        let mut dy = Vec::new();
        for i in from..to {
            if status[i] == 0 {
                continue;
            }
            dx.push((next[i][0] - all[i][0]) as f64);
            dy.push((next[i][1] - all[i][1]) as f64);
        }
        if dx.len() < 3 {
            continue;
        }
        dx.sort_by(|a, b| a.total_cmp(b));
        dy.sort_by(|a, b| a.total_cmp(b));
        let (mx, my) = (dx[dx.len() / 2], dy[dy.len() / 2]);
        let b = &boxes[bi];
        out.push(Box { class: b.class, score: b.score, x1: b.x1 + mx, y1: b.y1 + my, x2: b.x2 + mx, y2: b.y2 + my });
    }
    out
}

pub(crate) fn profile_note(profile: &str, ms: f64, step: i64) -> String {
    format!("Profil {profile} ({ms:.0} ms je Frame gemessen): Personen in jedem {step}. Frame")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CLASS_PERSON;

    #[test]
    fn choose_profile_cases() {
        for (ms, want, step) in
            [(4.0, PROFILE_FAST, 1), (20.0, PROFILE_MEDIUM, 1), (120.0, PROFILE_MEDIUM, 1), (303.0, PROFILE_SLOW, SLOW_STEP)]
        {
            let p = choose_profile(ms);
            assert!(p == want && person_step(p) == step, "{ms:.0} ms -> {p} (Schritt {}), erwartet {want} ({step})", person_step(p));
        }
    }

    /// texture draws a textured "person" (random-ish blocks) at x0, y0.
    fn texture(img: &mut MatU8, x0: i32, y0: i32) {
        for y in (0..60).step_by(6) {
            for x in (0..30).step_by(6) {
                let v = ((x * 37 + y * 53) % 200) as u8;
                hb_cv::rectangle_rect(img, x0 + x, y0 + y, x0 + x + 6, y0 + y + 6, [v, v, v, 0], -1, hb_cv::draw::LINE_AA);
            }
        }
    }

    #[test]
    fn propagate_follows_motion() {
        let mut a = MatU8::filled(200, 300, 1, [128.0, 0.0, 0.0, 0.0]);
        let mut b = MatU8::filled(200, 300, 1, [128.0, 0.0, 0.0, 0.0]);
        texture(&mut a, 100, 60);
        texture(&mut b, 104, 63); // moved by (4, 3) px
        let out = propagate(&a, &b, &[Box { class: CLASS_PERSON, score: 0.9, x1: 100.0, y1: 60.0, x2: 130.0, y2: 120.0 }]);
        assert_eq!(out.len(), 1, "{} boxes, want 1", out.len());
        assert!(
            (out[0].x1 - 104.0).abs() <= 1.0 && (out[0].y1 - 63.0).abs() <= 1.0,
            "box moved to ({:.1}, {:.1}), want (104, 63)",
            out[0].x1,
            out[0].y1
        );
    }
}
