//! Runs the neural detectors (YOLOX for people and ball) and computes the per-person
//! colour features and motion-based ball candidates for `hb detect`. Port of
//! internal/detect.

use std::path::Path;
use std::time::Instant;

use anyhow::Result;
use hb_detections::{BallCandidate, Crop, Person};
use hb_jersey::Rectangle;
use hb_rundir::DetectInfo;

mod courttiles;
mod features;
mod keyframes;
mod profile;
mod reid;
mod yolox;

pub use courttiles::{HEAD_Z, court_tiles, court_tiles_r};
pub use features::{Candidate, Motion, colors};
pub use keyframes::{KeyframePeople, NEIGHBOURS, keyframe_people};
pub use profile::{
    FAST_MAX_MS, LARGE_MODEL_PATH, MEASURE_FRAMES, MEDIUM_MAX_MS, PROFILE_AUTO, PROFILE_FAST, PROFILE_MEDIUM,
    PROFILE_SLOW, PROFILES, SLOW_STEP, choose_profile, person_step,
};
pub use reid::ReID;
pub use yolox::{Box, CLASS_BALL, CLASS_PERSON, Detector, tiles};

use features::{COLOR_BLUE, COLOR_GREEN, COLOR_RED};
use profile::{profile_note, propagate};

/// MinCropH: people at least this tall (pixels) get a stored back-number crop (the
/// targeted scorer reading in hb goals uses boxes from 50 px).
pub const MIN_CROP_H: f64 = 50.0;

/// Config of `hb detect`.
#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub model: String,
    /// network input
    pub size: usize,
    /// square tile side in frame pixels
    pub tile_side: i64,
    /// keep people from this score (low ones only continue tracks)
    pub person_score: f64,
    /// keep detector ball candidates from this score
    pub ball_score: f64,
    pub motion_scale: f64,
    /// infer backend (auto, coreml, ort-cpu, directml)
    pub backend: String,
    /// "" = no embeddings
    pub reid_model: String,
    /// auto, schnell, mittel, langsam
    pub profile: String,
}

pub fn default_config() -> Config {
    Config {
        model: "models/yolox_s.onnx".into(),
        size: 640,
        tile_side: 704,
        person_score: 0.25,
        ball_score: 0.05,
        motion_scale: 0.5,
        backend: "auto".into(),
        reid_model: "models/osnet_x0_25_msmt17.onnx".into(),
        profile: PROFILE_AUTO.into(),
    }
}

fn base(p: &str) -> String {
    Path::new(p).file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| p.to_string())
}

/// Writers whose Go `defer`s print a summary when Run returns (in LIFO order).
#[derive(Default)]
struct Deferred {
    w: Option<hb_detections::Writer>,
    ew: Option<(hb_detections::EmbeddingWriter, String)>,
    reid: Option<ReID>,
    cw: Option<(hb_detections::CropWriter, String)>,
}

/// Run detects people and ball candidates for every frame of the run's range (or
/// [startS, endS)). An aborted run continues after the last complete frame.
pub fn run(run_dir: &str, start_s: Option<f64>, end_s: Option<f64>, cfg: &Config) -> Result<()> {
    run_with(run_dir, start_s, end_s, cfg, None)
}

/// [`run`] over the run's range beside `hb track`: the poses come from `feed` (in frame
/// order, as `hb_tracker::track_frames` hands them on) instead of poses.csv; a frame
/// waits for its pose. The channel closing before a frame's pose arrived is an error (the
/// tracking failed).
pub fn run_feed(run_dir: &str, cfg: &Config, feed: std::sync::mpsc::Receiver<hb_geometry::Pose>) -> Result<()> {
    run_with(run_dir, None, None, cfg, Some(PoseFeed { rx: feed, pending: None }))
}

/// The poses of a run arriving while `hb track` still runs.
struct PoseFeed {
    rx: std::sync::mpsc::Receiver<hb_geometry::Pose>,
    /// received, for a later frame
    pending: Option<hb_geometry::Pose>,
}

impl PoseFeed {
    /// The camera rotation of `frame` as [`hb_geometry::CourtGeometry::rotation`] gives it
    /// from poses.csv (None: no pose or failed); waits until the pose is there. Frames come
    /// in increasing order.
    fn rotation(&mut self, frame: i64) -> Result<Option<hb_la::Mat3>> {
        loop {
            let p = match self.pending.take() {
                Some(p) => p,
                None => self.rx.recv().map_err(|_| anyhow::anyhow!("Erkennung: Ausrichtung vor Frame {frame} beendet"))?,
            };
            if p.frame < frame {
                continue;
            }
            if p.frame > frame {
                self.pending = Some(p);
                return Ok(None);
            }
            // as poses.csv gives it (rounded): the same results as `hb detect` after `hb track`
            let p = hb_geometry::stored_pose(&p);
            return Ok(if p.status == hb_geometry::STATUS_FAILED { None } else { p.r });
        }
    }
}

fn run_with(run_dir: &str, start_s: Option<f64>, end_s: Option<f64>, cfg: &Config, feed: Option<PoseFeed>) -> Result<()> {
    let mut d = Deferred::default();
    let res = run_inner(run_dir, start_s, end_s, cfg, &mut d, feed);
    // deferred closes (LIFO): crops, embeddings, detections
    if let Some((cw, path)) = d.cw.take() {
        let bytes = cw.bytes;
        let _ = cw.close();
        println!("Ausschnitte für Rückennummern: {} ({:.0} MB)", path, bytes as f64 / 1e6);
    }
    if let Some((ew, path)) = d.ew.take() {
        let bytes = ew.bytes;
        let _ = ew.close();
        if let Some(reid) = &d.reid {
            if reid.n > 0 {
                println!(
                    "Embeddings: {} ({:.1} ms je Person) -> {} ({:.0} MB)",
                    reid.n,
                    reid.spent.as_secs_f64() * 1000.0 / reid.n as f64,
                    path,
                    bytes as f64 / 1e6
                );
            }
        }
    }
    if let Some(w) = d.w.take() {
        let _ = w.close();
    }
    res
}

fn run_inner(
    run_dir: &str,
    start_s: Option<f64>,
    end_s: Option<f64>,
    cfg: &Config,
    d: &mut Deferred,
    mut feed: Option<PoseFeed>,
) -> Result<()> {
    let mut run = hb_rundir::load(run_dir)?;
    let geo = match feed {
        // poses.csv is still being made: only the calibration
        Some(_) => hb_geometry::load_cameras(run_dir)?,
        None => hb_geometry::load_calibration(run_dir)?,
    };
    let start_s = start_s.or(run.start_s);
    let end_s = end_s.or(run.end_s);
    let mut det = Detector::new(&cfg.model, cfg.size, &cfg.backend)?;
    println!("Inferenz-Backend: {}", det.backend());
    let progress = run.detect_progress();
    let resume = hb_detections::read_marker(&progress);
    if resume >= 0 {
        // Drop what was written after the marker (frame begun but not finished).
        let trimmed = hb_detections::trim_csv(&run.detections_csv(), resume)
            .and_then(|_| hb_detections::trim_csv(&run.ball_candidates_csv(), resume))
            .and_then(|_| hb_detections::trim_crops(&run.crops_bin(), resume))
            .and_then(|_| hb_detections::trim_embeddings(&run.embeddings_bin(), resume));
        trimmed.map_err(|e| anyhow::anyhow!("Fortsetzen vorbereiten: {e:#}"))?;
    }
    d.w = Some(hb_detections::create(&run.detections_csv(), &run.ball_candidates_csv(), resume >= 0)?);
    if !cfg.reid_model.is_empty() {
        d.reid = Some(ReID::new(&cfg.reid_model, &cfg.backend)?);
        let p = run.embeddings_bin();
        d.ew = Some((hb_detections::create_embeddings(&p, resume >= 0)?, p.to_string_lossy().into_owned()));
    }
    let p = run.crops_bin();
    d.cw = Some((hb_detections::create_crops(&p, resume >= 0)?, p.to_string_lossy().into_owned()));
    if resume >= 0 {
        println!("Setze nach Frame {resume} fort.");
    }
    let mut reader = hb_vision::open_reader(&run.video.path)?;
    let (vw, vh, fps) = (run.video.width, run.video.height, run.video.fps);
    let mut motion = Motion::new(geo.intr(), geo.c(), vw, vh, cfg.motion_scale);
    let mut motion_seg = 0usize;
    let t0 = Instant::now();
    let mut total = 0i64;
    if let (Some(s), Some(e)) = (start_s, end_s) {
        total = ((e - s) * fps) as i64;
    }
    let mut n = 0i64;
    // Profile: given, kept from an aborted run, or chosen after MeasureFrames frames.
    let mut profile = if cfg.profile.is_empty() { PROFILE_AUTO.to_string() } else { cfg.profile.clone() };
    if resume >= 0 && profile == PROFILE_AUTO {
        if let Some(di) = &run.detect {
            profile = di.profile.clone();
        }
    }
    let mut step = person_step(&profile);
    let mut spent: Vec<f64> = Vec::new();
    let mut k = 0i64; // processed frames (with pose)
    let mut gray = hb_cv::MatU8::default();
    let mut prev_gray = hb_cv::MatU8::default();
    let mut last_persons: Vec<Box> = Vec::new();
    let save_profile = |run: &mut hb_rundir::Run, det: &Detector, profile: &str, step: i64, ms: f64| -> Result<()> {
        run.detect = Some(DetectInfo {
            backend: det.backend().to_string(),
            profile: profile.to_string(),
            person_step: step,
            ms_per_frame: ms.round(),
            model: base(&det.model),
        });
        run.save()
    };
    if profile != PROFILE_AUTO {
        println!("{}", profile_note(&profile, 0.0, step));
        if profile == PROFILE_FAST && cfg.model != LARGE_MODEL_PATH {
            det.reload(LARGE_MODEL_PATH, cfg.size, &cfg.backend)?;
        }
        save_profile(&mut run, &det, &profile, step, 0.0)?;
    }
    let min_score = [(CLASS_PERSON, cfg.person_score), (CLASS_BALL, cfg.ball_score)];
    let edge_y = vh as f64 - 3.0;
    let (det_csv, ball_csv) = (run.detections_csv(), run.ball_candidates_csv());
    // Two stages: this thread reads the frames and runs the detector (stage A); a second
    // thread computes colours, court positions, motion ball candidates, back crops and
    // embeddings and writes everything (stage B), in frame order. While the detector
    // works on frame t+1 (mostly waiting for the GPU), stage B finishes frame t. The
    // channel holds at most two frames, so stage A runs at the pace of the slower stage.
    let (tx, rx) = std::sync::mpsc::sync_channel::<Job>(2);
    let geo_b = &geo;
    let (w_b, cw_b, ew_b, reid_b) = (&mut d.w, &mut d.cw, &mut d.ew, &mut d.reid);
    let progress_b = &progress;
    let stage_b = move || -> Result<()> {
        let (mut n_people, mut n_ball) = (0usize, 0usize);
        for job in rx {
            let w = w_b.as_mut().unwrap();
            let Some(r) = job.rotation else {
                motion.reset();
                w.write_frame(&[], &[])?;
                hb_detections::write_marker(progress_b, job.frame)?;
                continue;
            };
            let (frame, t, img) = (job.frame, job.t, &job.img);
            // Motion candidates need only the image, the rotation and the person boxes: they
            // are found in a second thread while this one computes colours and embeddings.
            let pboxes: Vec<Box> = job.boxes.iter().filter(|b| b.class != CLASS_BALL).copied().collect();
            if geo_b.segment_of(frame) != motion_seg {
                // another camera segment (change video-parts): its camera centre and lens
                motion_seg = geo_b.segment_of(frame);
                motion = Motion::new(geo_b.intr_at(frame), geo_b.c_at(frame), vw, vh, cfg.motion_scale);
            }
            let motion = &mut motion;
            let (people, balls, embeddings) = std::thread::scope(|sc| -> Result<_> {
                let moving = sc.spawn(|| motion.step(img, &r, &pboxes));
                let mut people: Vec<Person> = Vec::new();
                let mut balls: Vec<BallCandidate> = Vec::new();
                for b in &job.boxes {
                    if b.class == CLASS_BALL {
                        balls.push(BallCandidate {
                            frame,
                            time_s: t,
                            src: hb_detections::SRC_DETECTOR.into(),
                            score: b.score,
                            u: (b.x1 + b.x2) / 2.0,
                            v: (b.y1 + b.y2) / 2.0,
                            r: (b.x2 - b.x1).max(b.y2 - b.y1) / 2.0,
                        });
                        continue;
                    }
                    let (xy, ok) = geo_b.pixel_to_court_r(frame, &r, (b.x1 + b.x2) / 2.0, b.y2);
                    if !ok || !hb_detections::on_court(xy[0], xy[1], hb_detections::OFF_COURT_MARGIN) {
                        continue;
                    }
                    let (torso, shorts) = colors(img, b);
                    people.push(Person {
                        frame,
                        time_s: t,
                        score: b.score,
                        x1: b.x1,
                        y1: b.y1,
                        x2: b.x2,
                        y2: b.y2,
                        x: xy[0],
                        y: xy[1],
                        edge: b.y2 >= edge_y,
                        torso,
                        shorts,
                    });
                }
                let mut embeddings = Vec::new();
                if let Some(reid) = reid_b.as_mut() {
                    if !people.is_empty() && job.detect_now {
                        let rects: Vec<Rectangle> = people
                            .iter()
                            .map(|p| Rectangle::new(p.x1 as i64, p.y1 as i64, p.x2 as i64, p.y2 as i64))
                            .collect();
                        embeddings = reid.embed(img, &rects);
                    }
                }
                for c in moving.join().expect("motion thread") {
                    balls.push(BallCandidate {
                        frame,
                        time_s: t,
                        src: hb_detections::SRC_MOTION.into(),
                        score: c.score * 0.3,
                        u: c.u,
                        v: c.v,
                        r: c.r,
                    });
                }
                Ok((people, balls, embeddings))
            })?;
            n_people += people.len();
            n_ball += balls.len();
            w.write_frame(&people, &balls)?;
            // Back-number crops of people large enough to read (index = order in the CSV).
            let cw = &mut cw_b.as_mut().unwrap().0;
            for (i, p) in people.iter().enumerate() {
                if p.height() < MIN_CROP_H || p.edge {
                    continue;
                }
                let Some(g) = hb_jersey::crop_gray(img, p.x1, p.y1, p.x2, p.y2) else {
                    continue;
                };
                cw.write(&Crop { frame, index: i as i64, w: g.cols() as i64, h: g.rows() as i64, pix: g.into_vec() })?;
            }
            cw.flush()?;
            if !embeddings.is_empty() {
                let ew = &mut ew_b.as_mut().unwrap().0;
                for (i, v) in embeddings.into_iter().enumerate() {
                    if let Some(v) = v {
                        ew.write(frame, i as i64, &v)?;
                    }
                }
                ew.flush()?;
            }
            hb_detections::write_marker(progress_b, frame)?;
            let n = job.n;
            if n % 250 == 0 {
                let el = t0.elapsed().as_secs_f64();
                let mut rest = String::new();
                if total > 0 {
                    rest = format!(", Rest ca. {:.0} min", el / n as f64 * (total - n) as f64 / 60.0);
                }
                println!(
                    "  {} Frames (t = {:.0} s): {:.2} s/Frame, Personen/Frame {:.1}, Ballkandidaten/Frame {:.1}{}",
                    n,
                    t,
                    el / n as f64,
                    n_people as f64 / n as f64,
                    n_ball as f64 / n as f64,
                    rest
                );
            }
        }
        Ok(())
    };
    // Stage A itself runs in two threads: the reader (this thread) reads the frames,
    // computes the tiles and scales them to the net input while the detector thread runs
    // the net on the previous frame. Whether a frame needs the detector is decided by the
    // detector thread (profile, propagation); the reader prepares ahead only while every
    // frame is detected (prepared tiles of other frames are dropped).
    let (tx_a, rx_a) = std::sync::mpsc::sync_channel::<Pre>(1);
    let ahead = std::sync::atomic::AtomicBool::new(step == 1);
    let size = det.size();
    let (geo_a, ahead_a) = (&geo, &ahead);
    let stage_a = move || -> Result<()> {
        for pre in rx_a {
            let (n, frame, t) = (pre.n, pre.frame, pre.t);
            let Some(r) = pre.rotation else {
                k = 0; // after a gap people are detected again (the flow has no reference)
                let job = Job { n, frame, t, img: hb_cv::MatU8::default(), rotation: None, boxes: Vec::new(), detect_now: false };
                tx.send(job).map_err(|_| anyhow::anyhow!("Erkennung: Stufe B beendet"))?;
                continue;
            };
            let img = pre.img;
            let detect_now = k % step == 0;
            k += 1;
            if step > 1 {
                gray = hb_cv::bgr2gray(&img);
            }
            let boxes: Vec<Box>;
            if detect_now {
                let started = Instant::now();
                boxes = match &pre.blobs {
                    Some(blobs) => {
                        det.detect_prepared(blobs, &pre.tiles, img.cols() as i64, img.rows() as i64, &min_score)?
                    }
                    None => det.detect(&img, &pre.tiles, &min_score)?,
                };
                if profile == PROFILE_AUTO {
                    spent.push(started.elapsed().as_secs_f64() * 1000.0);
                }
                last_persons.clear();
                last_persons.extend(boxes.iter().filter(|b| b.class == CLASS_PERSON).copied());
            } else {
                // Slow profile: people follow the optical flow since the last frame.
                last_persons = propagate(&prev_gray, &gray, &last_persons);
                boxes = last_persons.clone();
            }
            if step > 1 {
                prev_gray = gray.clone();
            }
            let job = Job { n, frame, t, img, rotation: Some(r), boxes, detect_now };
            tx.send(job).map_err(|_| anyhow::anyhow!("Erkennung: Stufe B beendet"))?;
            // Profile: the detector's time per frame. (The time between frames measured
            // the stages' queues filling up rather than the pace: 20 instead of 48 ms.)
            if profile == PROFILE_AUTO && spent.len() == MEASURE_FRAMES {
                let ms = median(&spent[2..]); // the first runs include warm-up
                profile = choose_profile(ms).to_string();
                step = person_step(&profile);
                ahead_a.store(step == 1, std::sync::atomic::Ordering::Relaxed);
                println!("{}", profile_note(&profile, ms, step));
                if profile == PROFILE_FAST && cfg.model != LARGE_MODEL_PATH {
                    det.reload(LARGE_MODEL_PATH, cfg.size, &cfg.backend)?;
                }
                save_profile(&mut run, &det, &profile, step, ms)?;
            }
        }
        Ok(())
    };
    let res_b = std::thread::scope(|sc| -> Result<()> {
        let hb = sc.spawn(stage_b);
        let ha = sc.spawn(stage_a);
        let res_r = reader.frames(start_s, end_s, 1, |frame, t, img| {
            n += 1;
            if frame <= resume {
                return Ok(());
            }
            let rotation = match feed.as_mut() {
                Some(f) => f.rotation(frame)?,
                None => geo_a.rotation(frame),
            };
            let (mut tiles, mut blobs) = (Vec::new(), None);
            if rotation.is_some() {
                // Tiles follow the court: the camera pans and tilts.
                tiles = court_tiles_r(geo_a, frame, rotation.as_ref(), vw, vh, cfg.tile_side);
                if ahead_a.load(std::sync::atomic::Ordering::Relaxed) {
                    blobs = Some(yolox::prepare_tiles(size, img, &tiles));
                }
            }
            let img = if rotation.is_some() { img.clone() } else { hb_cv::MatU8::default() };
            let pre = Pre { n, frame, t, img, rotation, tiles, blobs };
            tx_a.send(pre).map_err(|_| anyhow::anyhow!("Erkennung: Stufe A beendet"))
        });
        drop(tx_a);
        let res_a = ha.join().unwrap_or_else(|_| Err(anyhow::anyhow!("Erkennung: Stufe A abgestürzt")));
        let res_b = hb.join().unwrap_or_else(|_| Err(anyhow::anyhow!("Erkennung: Stufe B abgestürzt")));
        // An error of a later stage also ends the earlier ones (send fails); report the
        // cause first.
        res_b.and(res_a).and(res_r)
    });
    res_b?;
    println!(
        "Fertig: {} Frames in {:.1} min -> {}, {}",
        n,
        t0.elapsed().as_secs_f64() / 60.0,
        det_csv.display(),
        ball_csv.display()
    );
    Ok(())
}

/// One frame handed from the reader to the detector (stage A) of `run_inner`.
struct Pre {
    n: i64,
    frame: i64,
    t: f64,
    /// empty without pose
    img: hb_cv::MatU8,
    rotation: Option<hb_la::Mat3>,
    tiles: Vec<Rectangle>,
    /// the tiles scaled to the net input, if prepared ahead
    blobs: Option<Vec<(Vec<f32>, f64)>>,
}

/// One frame handed from the detector (stage A) to the writer (stage B) of `run_inner`.
struct Job {
    /// frames read so far (for the progress line)
    n: i64,
    frame: i64,
    t: f64,
    img: hb_cv::MatU8,
    /// camera rotation; None: no pose (gap), nothing detected
    rotation: Option<hb_la::Mat3>,
    boxes: Vec<Box>,
    /// the detector ran on this frame (embeddings only then)
    detect_now: bool,
}

fn median(xs: &[f64]) -> f64 {
    let mut c = xs.to_vec();
    c.sort_by(|a, b| a.total_cmp(b));
    c[c.len() / 2]
}

/// Snapshot draws the detections of single frames for a visual check.
pub fn snapshot(run_dir: &str, frames: &[i64], cfg: &Config, out_dir: &str) -> Result<()> {
    let run = hb_rundir::load(run_dir)?;
    let mut det = Detector::new(&cfg.model, cfg.size, &cfg.backend)?;
    let mut reader = hb_vision::open_reader(&run.video.path)?;
    let _ = reader.load_frame_times(&run.poses_csv().to_string_lossy());
    let geo = hb_geometry::load_calibration(run_dir)?;
    std::fs::create_dir_all(out_dir)?;
    let min_score = [(CLASS_PERSON, cfg.person_score), (CLASS_BALL, cfg.ball_score)];
    for &f in frames {
        let (_, mut img) = reader.read_at(f)?;
        let tiles = court_tiles(&geo, f, run.video.width, run.video.height, cfg.tile_side);
        let t = Instant::now();
        let boxes = det.detect(&img, &tiles, &min_score)?;
        let dt = t.elapsed();
        use hb_cv::draw::{LINE_8, LINE_AA};
        for b in &boxes {
            let col = if b.class == CLASS_BALL { COLOR_RED } else { COLOR_GREEN };
            let r = Rectangle::new(b.x1 as i64, b.y1 as i64, b.x2 as i64, b.y2 as i64);
            let (x0, y0, x1, y1) = (r.min_x as i32, r.min_y as i32, r.max_x as i32, r.max_y as i32);
            hb_cv::rectangle_rect(&mut img, x0, y0, x1, y1, col, 1, LINE_AA);
            hb_cv::put_text(&mut img, &format!("{:.2}", b.score), (x0, y0 - 2), 0.35, col, 1, LINE_8);
        }
        for tl in &tiles {
            hb_cv::rectangle_rect(
                &mut img,
                tl.min_x as i32,
                tl.min_y as i32,
                tl.max_x as i32,
                tl.max_y as i32,
                COLOR_BLUE,
                1,
                LINE_AA,
            );
        }
        let path = format!("{out_dir}/detect_f{f:06}.jpg");
        let _ = hb_cv::imwrite(&path, &img);
        println!("Frame {}: {} Kästen in {:.0} ms -> {}", f, boxes.len(), dt.as_secs_f64() * 1000.0, path);
    }
    Ok(())
}
