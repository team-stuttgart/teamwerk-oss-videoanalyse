//! Port of the Go package `internal/tracker`: `hb track`, camera rotation for every frame
//! (poses.csv).
//!
//! Frame-to-frame chaining (KLT + RANSAC at 640x360) gives a fast estimate; every
//! AnchorEvery frames, whenever the chain is weak, and always after a gap the frame is
//! registered against the 1-2 nearest keyframes (SIFT, full resolution), which replaces
//! the chained estimate and removes drift.

use std::path::Path;

use anyhow::Result;
use hb_camera::Intrinsics;
use hb_geometry::{Pose, STATUS_FAILED, STATUS_INTERPOLATED, STATUS_OK};
use hb_la::{M3, Mat3, V3};
use hb_registration::{Estimate, RansacOptions, estimate_rotation};
use hb_track::{Config, Measurement};
use hb_usererr::user_err;
use hb_vision::{Features, KltFrame, MatU8};

/// A keyframe used for anchoring.
pub struct KeyframeRef {
    /// court -> camera
    pub r: Mat3,
    pub features: Features,
}

fn forward_angle(ra: &Mat3, rb: &Mat3) -> f64 {
    (-1f64).max(1f64.min(ra[2].dot(rb[2]))).acos()
}

/// Measures the rotation of consecutive frames.
pub struct Tracker {
    intr: Intrinsics,
    small: Intrinsics,
    work_w: usize,
    work_h: usize,
    kfs: Vec<KeyframeRef>,
    cfg: Config,
    /// the previous frame, if it got a rotation (the chain starts from it)
    ref_klt: Option<KltFrame>,
    ref_r: Mat3,
    last_r: Option<Mat3>,
    since_anchor: i64,
    lost: i64,
    /// first frames of the video parts after the first (change video-parts)
    cuts: Vec<i64>,
}

struct AnchorResult {
    r: Mat3,
    inliers: i64,
    ok: bool,
}

impl Tracker {
    /// Creates a tracker working at work_w x work_h for the frame-to-frame chain.
    pub fn new(intr: Intrinsics, kfs: Vec<KeyframeRef>, cfg: Config, work_w: usize, work_h: usize) -> Tracker {
        let small = intr.scaled(work_w as i64, work_h as i64);
        Tracker {
            intr,
            small,
            work_w,
            work_h,
            kfs,
            cfg,
            ref_klt: None,
            ref_r: Mat3::default(),
            last_r: None,
            since_anchor: 0,
            lost: 0,
            cuts: Vec::new(),
        }
    }

    /// anchor registers the frame (its SIFT features at full resolution) against the
    /// keyframes nearest to `guess`, or all of them.
    fn anchor(&self, feats: &Features, guess: Option<&Mat3>) -> Option<AnchorResult> {
        let cands: Vec<usize> = match guess {
            Some(g) if !(self.lost > 0 && self.lost % self.cfg.lost_full_search_every == 0) => {
                let mut n = self.cfg.anchor_keyframes;
                if self.lost > 0 {
                    n += 1;
                }
                let mut idx: Vec<usize> = (0..self.kfs.len()).collect();
                // sort.SliceStable with a strict less: equal elements keep their order.
                idx.sort_by(|&a, &b| {
                    let (fa, fb) = (forward_angle(&self.kfs[a].r, g), forward_angle(&self.kfs[b].r, g));
                    if fa < fb {
                        std::cmp::Ordering::Less
                    } else if fb < fa {
                        std::cmp::Ordering::Greater
                    } else {
                        std::cmp::Ordering::Equal
                    }
                });
                idx.truncate((n.max(0) as usize).min(idx.len()));
                idx
            }
            _ => (0..self.kfs.len()).collect(),
        };
        let mut best: Option<(Estimate, usize)> = None;
        for i in cands {
            let (pa, pb) = hb_vision::match_sift(&self.kfs[i].features, feats, 0.75);
            let est = estimate_rotation(
                &self.intr,
                &pa,
                &self.intr,
                &pb,
                self.cfg.sift_thresh_px,
                RansacOptions { min_inliers: 8, ..Default::default() },
            );
            if let Some(est) = est
                && best.as_ref().is_none_or(|(b, _)| est.n_inliers > b.n_inliers)
            {
                best = Some((est, i));
            }
        }
        let (best, best_i) = best?;
        let ok = best.n_inliers as i64 >= self.cfg.min_inliers && best.inlier_ratio >= self.cfg.anchor_min_inlier_ratio;
        Some(AnchorResult { r: best.r.mul(&self.kfs[best_i].r), inliers: best.n_inliers as i64, ok })
    }

    /// Measures one frame.
    pub fn step(&mut self, frame: i64, t: f64, img: &MatU8) -> Measurement {
        let p = prepare(img, self.work_w, self.work_h);
        self.step_prepared(frame, t, p)
    }

    /// Measures one frame prepared by [`prepare`].
    pub fn step_prepared(&mut self, frame: i64, t: f64, p: Prepared) -> Measurement {
        let Prepared { gray_full, klt, sharp } = p;
        if self.cuts.contains(&frame) {
            // a new video part: the camera may have moved, the chain starts from an anchor
            self.ref_klt = None;
            self.last_r = None;
            self.since_anchor = self.cfg.anchor_every;
        }
        let part = self.cuts.iter().filter(|&&c| c <= frame).count();
        let mut r: Option<Mat3> = None;
        let (mut inl, mut meets, mut src) = (0i64, false, "");
        // An anchor due anyway: its SIFT features are computed beside the chain.
        let due = self.since_anchor + 1 >= self.cfg.anchor_every;
        let nfeat = self.cfg.sift_features as i32;
        let (chain, mut feats) = std::thread::scope(|sc| {
            let sift = due.then(|| sc.spawn(|| hb_vision::sift_features(&gray_full, nfeat)));
            // previous frame was valid
            let chain = self.ref_klt.as_ref().map(|ref_klt| {
                let (pa, pb) = hb_vision::klt_pairs_frames(ref_klt, &klt);
                estimate_rotation(&self.small, &pa, &self.small, &pb, self.cfg.klt_thresh_px, RansacOptions::default())
            });
            (chain, sift.map(|h| h.join().expect("sift")))
        });
        if let Some(Some(est)) = chain {
            inl = est.n_inliers as i64;
            meets = est.n_inliers as i64 >= self.cfg.min_inliers && est.inlier_ratio >= self.cfg.min_inlier_ratio;
            if meets {
                r = Some(est.r.mul(&self.ref_r));
                src = "chain";
            }
        }
        self.since_anchor += 1;
        if r.is_none() || self.since_anchor >= self.cfg.anchor_every {
            let guess = r.or(self.last_r);
            let feats = feats.get_or_insert_with(|| hb_vision::sift_features(&gray_full, nfeat));
            match self.anchor(feats, guess.as_ref()) {
                Some(anc) if anc.ok => {
                    r = Some(anc.r);
                    inl = anc.inliers;
                    meets = true;
                    src = "anchor";
                    self.since_anchor = 0;
                }
                Some(anc) if r.is_none() => inl = inl.max(anc.inliers),
                _ => {}
            }
        }
        if let Some(rr) = r {
            self.ref_klt = Some(klt);
            self.ref_r = rr;
            self.last_r = Some(rr);
            self.lost = 0;
        } else {
            // Gap: the chain restarts only through an anchor.
            self.ref_klt = None;
            self.lost += 1;
        }
        Measurement {
            frame,
            time_s: t,
            r,
            inliers: inl,
            meets: meets && r.is_some(),
            sharpness: sharp,
            source: src.into(),
            part,
        }
    }
}

/// A frame prepared for [`Tracker::step_prepared`]: everything that depends on the image
/// alone, so it can be computed ahead in another thread.
pub struct Prepared {
    /// greyscale, full resolution (SIFT for anchors)
    gray_full: MatU8,
    /// the chain's frame at work size (pyramid and corners)
    klt: KltFrame,
    sharp: f64,
}

/// prepare converts a frame for [`Tracker::step_prepared`] (work size work_w x work_h).
pub fn prepare(img: &MatU8, work_w: usize, work_h: usize) -> Prepared {
    let gray_full = hb_vision::to_gray(img);
    let gray = if gray_full.cols() != work_w || gray_full.rows() != work_h {
        hb_vision::resize_area(&gray_full, work_w, work_h)
    } else {
        gray_full.clone()
    };
    let sharp = hb_vision::sharpness(&gray);
    Prepared { gray_full, klt: hb_vision::klt_frame(&gray), sharp }
}

/// A frame callback as passed to the frame source of [`track_frames`].
pub type FrameFn<'a> = dyn FnMut(i64, f64, &MatU8) -> Result<()> + 'a;

/// Measures all frames delivered by `each` and finalises the poses. With `feed` every pose
/// is also sent there in frame order as soon as it is final (see [`hb_track::Stream`]), for a
/// step that runs beside the tracking; the channel closes when all are sent.
#[allow(clippy::too_many_arguments)]
pub fn track_frames(
    each: impl FnOnce(&mut FrameFn) -> Result<()>,
    intr: Intrinsics,
    kfs: Vec<KeyframeRef>,
    cfg: Config,
    work_w: usize,
    work_h: usize,
    progress: bool,
    feed: Option<std::sync::mpsc::Sender<Pose>>,
    cuts: Vec<i64>,
) -> (Vec<Pose>, Result<()>) {
    let mut tr = Tracker::new(intr, kfs, cfg.clone(), work_w, work_h);
    tr.cuts = cuts;
    // Two threads: the frame source's thread converts each frame (greyscale, work size,
    // KLT pyramid and corners) while the tracker measures the previous one.
    // The anchors' FLANN matching draws from a per-thread random state (as OpenCV does):
    // the tracker thread continues the state of this thread and hands it back.
    let (tx, rx) = std::sync::mpsc::sync_channel::<(i64, f64, Prepared)>(2);
    let flann = hb_cv::flann::thread_state();
    let feed_t = feed.clone();
    let (meas, stream, err) = std::thread::scope(|sc| {
        let tracker = sc.spawn(move || {
            hb_cv::flann::set_thread_state(flann);
            let mut meas: Vec<Measurement> = Vec::new();
            let mut stream = hb_track::Stream::new();
            let (mut n_anchor, mut n_none) = (0, 0);
            for (frame, t, p) in rx {
                let m = tr.step_prepared(frame, t, p);
                if m.source == "anchor" {
                    n_anchor += 1;
                }
                if m.r.is_none() {
                    n_none += 1;
                }
                meas.push(m);
                if let Some(f) = &feed_t {
                    for p in stream.ready(&meas, &cfg) {
                        // the receiver gone (its step failed): measure on, its error counts
                        let _ = f.send(p);
                    }
                }
                if progress && meas.len() % 500 == 0 {
                    eprintln!("  {} Frames (t = {:.0} s), Verankerungen {}, ohne Schätzung {}", meas.len(), t, n_anchor, n_none);
                }
            }
            (meas, stream, hb_cv::flann::thread_state())
        });
        let err = each(&mut |frame, t, img| {
            let p = prepare(img, work_w, work_h);
            tx.send((frame, t, p)).map_err(|_| anyhow::anyhow!("Ausrichtung: Tracker beendet"))
        });
        drop(tx);
        let (meas, stream, flann) = tracker.join().expect("tracker");
        hb_cv::flann::set_thread_state(flann);
        (meas, stream, err)
    });
    let poses = hb_track::finalize(&meas, &cfg);
    if let Some(f) = feed {
        for p in stream.rest(&poses) {
            let _ = f.send(p.clone());
        }
    }
    (poses, err)
}

/// `hb track`.
pub fn run(run_dir: &str, cfg: Config) -> Result<Vec<Pose>> {
    run_feed(run_dir, cfg, None)
}

/// [`run`], sending every pose to `feed` as soon as it is final (see [`track_frames`]).
pub fn run_feed(run_dir: &str, cfg: Config, feed: Option<std::sync::mpsc::Sender<Pose>>) -> Result<Vec<Pose>> {
    let run = hb_rundir::load(run_dir)?;
    if let Some(segs) = hb_rundir::Segments::load(run_dir)? {
        return run_segments(&run, &segs, cfg, feed);
    }
    let calib = hb_geometry::read_calibration(&run.calibration_json())?;
    let kfs = keyframe_refs(&run.dir, &calib, &cfg)?;
    hb_vision::warn_vfr(&run.video);
    let end = match run.end_s {
        Some(e) => format!("{e:.0}"),
        None => "Ende".to_string(),
    };
    eprintln!("Ausrichtung pro Frame ({:.0}–{} s) ...", run.start(), end);
    let mut r = hb_vision::open_reader(&run.video.path)?;
    let (start_s, end_s) = (run.start_s, run.end_s);
    let each = |f: &mut FrameFn| r.frames(start_s, end_s, 1, |i, t, img| f(i, t, img));
    let cuts = run.part_boundaries();
    let (poses, err) = track_frames(
        each,
        calib.intr,
        kfs,
        cfg,
        hb_vision::TRACK_W,
        hb_vision::TRACK_H,
        true,
        feed,
        cuts,
    );
    err?;
    finish(&run, poses)
}

/// [`run_feed`] for a game with several camera segments (change video-parts): each segment is
/// followed with the keyframes and the camera of its own run (`cam<k>/`); the rotations are
/// court -> camera in all of them, so poses.csv is one file over all frames.
fn run_segments(
    run: &hb_rundir::Run,
    segs: &hb_rundir::Segments,
    cfg: Config,
    feed: Option<std::sync::mpsc::Sender<Pose>>,
) -> Result<Vec<Pose>> {
    hb_vision::warn_vfr(&run.video);
    let cuts = run.part_boundaries();
    let mut all: Vec<Pose> = Vec::new();
    for s in &segs.segments {
        let dir = hb_rundir::cam_dir(&run.dir, s.cam);
        let first = s.parts.first().copied().unwrap_or(1);
        let calib = hb_geometry::read_calibration(&dir.join("calibration.json")).map_err(|_| {
            user_err!("Feldpunkte für Teil {} fehlen (Kamera-Abschnitt {}, {})", first, s.cam, dir.display())
        })?;
        let kfs = keyframe_refs(&dir, &calib, &cfg)?;
        let a = run.start_s.map_or(s.start_s, |x| x.max(s.start_s));
        let b = run.end_s.map_or(s.end_s, |x| x.min(s.end_s));
        if b <= a {
            continue;
        }
        eprintln!("Ausrichtung pro Frame, Kamera-Abschnitt {} (Teil {:?}, {:.0}–{:.0} s) ...", s.cam, s.parts, a, b);
        let mut r = hb_vision::open_reader(&run.video.path)?;
        let each = |f: &mut FrameFn| r.frames(Some(a), Some(b), 1, |i, t, img| f(i, t, img));
        let (poses, err) = track_frames(
            each,
            calib.intr,
            kfs,
            cfg,
            hb_vision::TRACK_W,
            hb_vision::TRACK_H,
            true,
            feed.clone(),
            cuts.clone(),
        );
        err?;
        all.extend(poses);
    }
    drop(feed);
    finish(run, all)
}

/// The keyframes of a run (or camera segment) with their court rotations and SIFT features.
fn keyframe_refs(dir: &Path, calib: &hb_geometry::Calibration, cfg: &Config) -> Result<Vec<KeyframeRef>> {
    let kdata: hb_kfdata::File = hb_rundir::read_json(&dir.join("keyframes.json"), "keyframes.json")?;
    let mut kfs = Vec::new();
    for k in &kdata.keyframes {
        let Some(r) = calib.keyframe_rotations.get(&k.frame) else {
            return Err(user_err!(
                "Schlüsselbild Frame {} fehlt in calibration.json \
                 (Schlüsselbilder neu erzeugt? Dann `hb solve` erneut ausführen).",
                k.frame
            ));
        };
        let p = hb_gocompat::join_path(&dir.to_string_lossy(), &k.file);
        let img = match hb_cv::imread(Path::new(&p), hb_cv::ReadMode::Gray) {
            Ok(img) if !img.is_empty() => img,
            _ => return Err(user_err!("Schlüsselbild fehlt: {}", p)),
        };
        kfs.push(KeyframeRef { r: *r, features: hb_vision::sift_features(&img, cfg.sift_features as i32) });
    }
    Ok(kfs)
}

/// Writes poses.csv and reports.
fn finish(run: &hb_rundir::Run, poses: Vec<Pose>) -> Result<Vec<Pose>> {
    if poses.is_empty() {
        return Err(user_err!("Keine Frames im Zeitbereich des Runs."));
    }
    hb_geometry::write_poses(&run.poses_csv(), &poses)?;
    let s = hb_track::status_summary(&poses);
    println!(
        "{} Frames: ok {:.1}%, interpoliert {:.1}%, fehlgeschlagen {:.1}%",
        poses.len(),
        100.0 * s[STATUS_OK],
        100.0 * s[STATUS_INTERPOLATED],
        100.0 * s[STATUS_FAILED]
    );
    println!("Gespeichert: {}", run.poses_csv().display());
    Ok(poses)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forward_angle_clamps() {
        let i: Mat3 = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        assert_eq!(forward_angle(&i, &i), 0.0);
        let flip: Mat3 = [[1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, -1.0]];
        assert!((forward_angle(&i, &flip) - std::f64::consts::PI).abs() < 1e-15);
        let over: Mat3 = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0 + 1e-12]];
        assert_eq!(forward_angle(&i, &over), 0.0);
    }
}
