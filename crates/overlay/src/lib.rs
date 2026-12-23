//! `hb overlay` and `hb snapshot`: court lines drawn over the original video. Port of the
//! Go package `internal/overlay` (overlay.go, lines.go).

use std::collections::HashMap;
use std::path::Path;

use anyhow::Result;
use hb_camera::Intrinsics;
use hb_geometry::{Pose, STATUS_FAILED, STATUS_INTERPOLATED, STATUS_OK};
use hb_la::{M3, Mat3, V3, Vec2, Vec3};
use hb_rundir::Run;
use hb_usererr::user_err;
use hb_vision::{Color, MatU8, bgr};

// ---------------------------------------------------------------------------
// lines.go
// ---------------------------------------------------------------------------

/// SampleStepM is the sampling distance of the court lines.
pub const SAMPLE_STEP_M: f64 = 0.05;

fn resample(poly: &[Vec3], step: f64) -> Vec<Vec3> {
    let mut s = vec![0.0; poly.len()];
    for i in 1..poly.len() {
        s[i] = s[i - 1] + poly[i].sub(poly[i - 1]).norm();
    }
    let total = s[s.len() - 1];
    let n = 2usize.max(((total / step).ceil() as i64 + 1) as usize);
    let mut out = Vec::with_capacity(n);
    let mut j = 1;
    for i in 0..n {
        let t = total * i as f64 / (n - 1) as f64;
        while j < s.len() - 1 && t > s[j] {
            j += 1;
        }
        let mut f = 0.0;
        if s[j] > s[j - 1] {
            f = (t - s[j - 1]) / (s[j] - s[j - 1]);
        }
        f = 0f64.max(1f64.min(f));
        out.push(poly[j - 1].add(poly[j].sub(poly[j - 1]).scale(f)));
    }
    out
}

/// SampledLines returns all court polylines sampled every 5 cm.
pub fn sampled_lines() -> Vec<Vec<Vec3>> {
    let mut out = Vec::new();
    for g in hb_court::lines() {
        for p in &g.lines {
            out.push(resample(p, SAMPLE_STEP_M));
        }
    }
    out
}

/// ProjectPolylines projects sampled 3D polylines; it splits them at points behind the
/// camera or more than margin (fraction of the image size) outside the image.
pub fn project_polylines(intr: &Intrinsics, c: Vec3, r: &Mat3, lines: &[Vec<Vec3>], margin: f64) -> Vec<Vec<Vec2>> {
    let mut out = Vec::new();
    let (w, h) = (intr.width as f64, intr.height as f64);
    let mr = intr.max_radius();
    for pts in lines {
        let mut run: Vec<Vec2> = Vec::new();
        for x in pts {
            let (uv, ok) = intr.ray_to_pixel_fast(r.mul_vec(x.sub(c)), mr);
            let ok = ok
                && uv[0] > -margin * w
                && uv[0] < (1.0 + margin) * w
                && uv[1] > -margin * h
                && uv[1] < (1.0 + margin) * h;
            if ok {
                run.push(uv);
            } else {
                if run.len() >= 2 {
                    out.push(std::mem::take(&mut run));
                }
                run.clear();
            }
        }
        if run.len() >= 2 {
            out.push(run);
        }
    }
    out
}

/// nearestFrame is the tracked frame whose time is closest to t, or -1 if t lies outside
/// the tracked range (more than 0.1 s from any frame).
fn nearest_frame(poses: &HashMap<i64, Pose>, t: f64) -> i64 {
    if poses.is_empty() {
        return -1;
    }
    let mut frames: Vec<i64> = poses.keys().copied().collect();
    frames.sort();
    let (mut best, mut best_d) = (-1, f64::INFINITY);
    for f in frames {
        let d = (poses[&f].time_s - t).abs();
        if d < best_d {
            (best, best_d) = (f, d);
        }
    }
    if best_d > 0.1 {
        return -1;
    }
    best
}

// ---------------------------------------------------------------------------
// overlay.go
// ---------------------------------------------------------------------------

/// NoPose is the status of a frame that was not tracked.
pub const NO_POSE: &str = "keine Ausrichtung";

// Colours per status (BGR); documented in README.md ("Farblegende").
fn line_color(status: &str) -> Option<Color> {
    match status {
        STATUS_OK => Some(bgr(0, 210, 0)),            // green
        STATUS_INTERPOLATED => Some(bgr(0, 220, 255)), // yellow
        _ => None,
    }
}

fn text_color(status: &str) -> Option<Color> {
    match status {
        STATUS_OK => Some(bgr(0, 210, 0)),
        STATUS_INTERPOLATED => Some(bgr(0, 220, 255)),
        STATUS_FAILED => Some(bgr(60, 60, 255)), // red text only; no lines
        _ => None,
    }
}

const WHITE: Color = [255, 255, 255, 0];

/// DrawOverlay draws the court lines (colour by status, none if failed) and the info box
/// into a copy of img. pose None means the frame was not tracked.
pub fn draw_overlay(img: &MatU8, intr: &Intrinsics, c: Vec3, pose: Option<&Pose>, lines: &[Vec<Vec3>]) -> MatU8 {
    let mut out = img.clone();
    let status = pose.map_or(NO_POSE, |p| p.status.as_str());
    if let (Some(col), Some(p)) = (line_color(status), pose) {
        if let Some(r) = &p.r {
            hb_vision::polylines_aa(&mut out, &project_polylines(intr, c, r, lines, 0.5), false, col, 2);
        }
    }
    let text = match pose {
        Some(p) => format!("Frame {}   t = {:8.3} s   Status: {}", p.frame, p.time_s, status),
        None => format!("Status: {status}"),
    };
    let (tw, th, base) = hb_vision::text_size(&text, 0.6, 1);
    hb_vision::rectangle(&mut out, (8, 8), (8 + tw + 16, 8 + th + base + 12), [0, 0, 0, 0], -1);
    let tc = text_color(status).unwrap_or(WHITE);
    hb_vision::text(&mut out, &text, 16, 8 + th + 6, tc, 0.6, 1);
    out
}

/// The run, its cameras (one per camera segment, change video-parts) and the poses.
fn load(run_dir: &str) -> Result<(Run, hb_geometry::CourtGeometry, HashMap<i64, Pose>)> {
    let run = hb_rundir::load(run_dir)?;
    let mut geo = hb_geometry::load_calibration(run_dir)?;
    let poses = std::mem::take(&mut geo.poses);
    Ok((run, geo, poses))
}

fn range_text(start_s: Option<f64>, end_s: Option<f64>) -> String {
    let s = start_s.unwrap_or(0.0);
    let e = match end_s {
        Some(e) => format!("{e:.0}"),
        None => "Ende".to_string(),
    };
    format!("{s:.0}–{e} s")
}

fn path_str(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// RunOverlay is `hb overlay`: writes the check video (default RUN/overlay.mp4) and
/// returns its path.
pub fn run_overlay(run_dir: &str, start_s: Option<f64>, end_s: Option<f64>, output: &str) -> Result<String> {
    let (run, calib, poses) = load(run_dir)?;
    let start_s = start_s.or(run.start_s);
    let end_s = end_s.or(run.end_s);
    let out_path = if output.is_empty() { path_str(&run.overlay_mp4()) } else { output.to_string() };
    let lines = sampled_lines();
    let v = &run.video;
    eprintln!("Overlay {} -> {}", range_text(start_s, end_s), out_path);
    let mut r = hb_vision::open_reader(&v.path)?;
    let mut w = hb_vision::new_writer(&out_path, v.width, v.height, v.fps_nominal)?;
    let mut n = 0i64;
    let res = r.frames(start_s, end_s, 1, |frame, t, img| {
        let pose = poses
            .get(&frame)
            .cloned()
            .unwrap_or_else(|| Pose { frame, time_s: t, status: NO_POSE.to_string(), ..Default::default() });
        let out = draw_overlay(img, &calib.intr_at(frame), calib.c_at(frame), Some(&pose), &lines);
        w.write(&out)?;
        n += 1;
        if n % 1000 == 0 {
            eprintln!("  {} Frames (t = {:.0} s)", n, t);
        }
        Ok(())
    });
    if let Err(e) = res {
        w.abort();
        return Err(e);
    }
    w.close()?;
    if n == 0 {
        return Err(user_err!("Keine Frames im angegebenen Zeitbereich."));
    }
    println!("{} Frames geschrieben: {}", n, out_path);
    Ok(out_path)
}

/// RunSnapshot is `hb snapshot`: overlay stills of frames selected by time or number.
pub fn run_snapshot(run_dir: &str, times_s: &[f64], frames: &[i64]) -> Result<Vec<String>> {
    if times_s.is_empty() && frames.is_empty() {
        return Err(user_err!(
            "Bitte mindestens einen Zeitstempel (--at) oder eine Frame-Nummer (--frame) angeben."
        ));
    }
    let (run, calib, poses) = load(run_dir)?;
    let lines = sampled_lines();
    std::fs::create_dir_all(run.snapshots_dir())?;
    let mut targets = Vec::new();
    for &t in times_s {
        let f = nearest_frame(&poses, t);
        if f < 0 {
            return Err(user_err!(
                "Zeitstempel {} s liegt nicht im verfolgten Bereich (poses.csv).",
                hb_gocompat::format_g(t)
            ));
        }
        targets.push(f);
    }
    targets.extend_from_slice(frames);
    let mut r = hb_vision::open_reader(&run.video.path)?;
    // exact seeking; without poses ReadAt falls back to frame numbers
    let _ = r.load_frame_times(&path_str(&run.poses_csv()));
    let snap_dir = path_str(&run.snapshots_dir());
    let mut out = Vec::new();
    for f in targets {
        let (t, img) = r.read_at(f)?;
        let pose = poses
            .get(&f)
            .cloned()
            .unwrap_or_else(|| Pose { frame: f, time_s: t, status: NO_POSE.to_string(), ..Default::default() });
        let path = hb_gocompat::join_path(&snap_dir, &format!("frame{:06}_t{:08.3}s.jpg", f, pose.time_s));
        let drawn = draw_overlay(&img, &calib.intr_at(pose.frame), calib.c_at(pose.frame), Some(&pose), &lines);
        hb_vision::imwrite_jpeg(&path, &drawn, 92)?;
        println!("Gespeichert: {}  (Status: {})", path, pose.status);
        out.push(path);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resample_endpoints_and_step() {
        let p = resample(&[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0]], 0.05);
        assert_eq!(p.len(), 41);
        assert_eq!(p[0], [0.0, 0.0, 0.0]);
        assert_eq!(p[40], [1.0, 1.0, 0.0]);
        assert_eq!(p[20], [1.0, 0.0, 0.0]);
    }

    #[test]
    fn nearest_frame_range() {
        let mut poses = HashMap::new();
        for f in 0..3 {
            poses.insert(f, Pose { frame: f, time_s: f as f64 * 0.04, ..Default::default() });
        }
        assert_eq!(nearest_frame(&poses, 0.05), 1);
        assert_eq!(nearest_frame(&poses, 0.2), -1);
        assert_eq!(nearest_frame(&HashMap::new(), 0.0), -1);
    }

    #[test]
    fn range_texts() {
        assert_eq!(range_text(None, None), "0–Ende s");
        assert_eq!(range_text(Some(10.4), Some(20.6)), "10–21 s");
    }
}
