//! Implements `hb keyframes`: coarse pan track, keyframe selection, panorama bundle
//! adjustment. Port of internal/keyframes.
//!
//! Rotations here live in the *panorama frame*: a court-like frame in which the first
//! coarse frame is assumed level and looking along +y. `hb solve` later maps it onto the
//! real court frame.

use std::collections::BTreeMap;

use anyhow::Result;
use hb_bundle::AdjustResult;
use hb_camera::{Intrinsics, R_LEVEL, pan_tilt_roll, quat_from_matrix};
use hb_gocompat::{format_g, join_path};
use hb_gorand::Rand;
use hb_kfdata::{CoarseTrack, Coverage, Keyframe, Matching, Panorama};
use hb_kfgraph::{BuildResult, Pair};
use hb_la::{M3, Mat3, Vec2, Vec3};
use hb_registration::{Estimate, RansacOptions, estimate_rotation};
use hb_usererr::user_err;
use hb_vision::{Features, MatU8, TRACK_H, TRACK_W};
use serde::Deserialize;

/// Config holds the keyframe selection thresholds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Config {
    pub coarse_fps: f64,
    /// initial guess of the horizontal field of view
    pub hfov_deg: f64,
    /// design start value 8 deg gave only 14 keyframes on the test video
    pub bin_deg: f64,
    pub min_inliers: usize,
    pub min_inlier_ratio: f64,
    /// "high" inlier ratio for keyframe candidates
    pub keyframe_min_ratio: f64,
    /// at 640x360
    pub klt_thresh_px: f64,
    /// full resolution, before distortion is known
    pub sift_thresh_px: f64,
    /// coarse chain restarts after this long without a match
    pub reset_after_s: f64,
    pub min_pair_inliers: usize,
    pub max_matches_per_pair: usize,
    pub pair_consistency_deg: f64,
    /// less than this visible pan range -> hint
    pub full_coverage_deg: f64,
    pub panorama_max_width: usize,
    /// share of tracked coarse samples below which a second pass runs
    pub second_pass_below: f64,
    /// a game from several video parts is split into camera segments (change video-parts);
    /// off for the run of a segment itself
    pub segments: bool,
}

/// DefaultConfig are the values of the spike.
pub fn default_config() -> Config {
    Config {
        coarse_fps: 5.0,
        hfov_deg: 70.0,
        bin_deg: 6.0,
        min_inliers: 40,
        min_inlier_ratio: 0.4,
        keyframe_min_ratio: 0.6,
        klt_thresh_px: 1.0,
        sift_thresh_px: 3.0,
        reset_after_s: 2.0,
        min_pair_inliers: 40,
        max_matches_per_pair: 300,
        pair_consistency_deg: 2.0,
        full_coverage_deg: 90.0,
        panorama_max_width: 4000,
        second_pass_below: 0.9,
        segments: true,
    }
}

struct Candidate {
    frame: i64,
    time_s: f64,
    sharpness: f64,
    inlier_ratio: f64,
    /// coarse rotation (panorama frame -> camera)
    r: Mat3,
    image: MatU8,
    features: Option<Features>,
}

/// Init are start intrinsics from an earlier run (`hb keyframes --intrinsics`).
#[derive(Debug, Clone, PartialEq)]
pub struct Init {
    pub path: String,
    pub intr: Intrinsics,
}

/// LoadInit reads the intrinsics of a keyframes.json ("intrinsics") or calibration.json
/// ("camera"."intrinsics").
pub fn load_init(path: &str) -> Result<Init> {
    let b = std::fs::read(path).map_err(|e| user_err!("Startwerte nicht lesbar: {}", e))?;
    #[derive(Deserialize)]
    struct Cam {
        intrinsics: Option<Intrinsics>,
    }
    #[derive(Deserialize)]
    struct F {
        intrinsics: Option<Intrinsics>,
        camera: Option<Cam>,
    }
    let f: F = serde_json::from_slice(&b).map_err(|e| user_err!("Startwerte {}: {}", path, e))?;
    let mut inp = f.intrinsics;
    if inp.is_none()
        && let Some(c) = f.camera
    {
        inp = c.intrinsics;
    }
    match inp {
        Some(i) if i.f > 0.0 && i.width > 0 && i.height > 0 => Ok(Init { path: path.to_string(), intr: i }),
        _ => Err(user_err!(
            "{} enthält keine Kameraparameter (intrinsics); erwartet keyframes.json oder calibration.json",
            path
        )),
    }
}

macro_rules! logf {
    ($($a:tt)*) => { eprintln!($($a)*) };
}

pub mod segments;

// ---------------------------------------------------------------------------
// Pass 1: coarse track and candidate selection
// ---------------------------------------------------------------------------

struct CoarseState {
    cfg: Config,
    /// full resolution
    intr: Intrinsics,
    small: Intrinsics,
    best: BTreeMap<i64, Candidate>,
    fallback: BTreeMap<i64, Candidate>,
    ref_gray: Option<MatU8>,
    ref_r: Mat3,
    ref_t: f64,
    stats: CoarseTrack,
    /// first frames of the video parts after the first (change video-parts)
    cuts: Vec<i64>,
    part: usize,
}

impl CoarseState {
    fn step(&mut self, frame: i64, t: f64, img: &MatU8) {
        self.stats.samples += 1;
        let part = self.cuts.iter().filter(|&&c| c <= frame).count();
        if part != self.part {
            // a new video part: the chain never runs across; find the camera again in the
            // candidates so far, else this frame's rotation is unknown and gives no candidate
            self.part = part;
            self.ref_gray = None;
            match self.relocalise(img) {
                Some(rr) => {
                    self.ref_r = rr;
                    self.stats.relocalised += 1;
                }
                None => {
                    self.stats.resets += 1;
                    let small = hb_vision::resize_area(img, TRACK_W, TRACK_H);
                    (self.ref_gray, self.ref_t) = (Some(hb_vision::to_gray(&small)), t);
                    return;
                }
            }
        }
        let small = hb_vision::resize_area(img, TRACK_W, TRACK_H);
        let gray = hb_vision::to_gray(&small);
        drop(small);
        let sharp = hb_vision::sharpness(&gray);
        let r: Mat3;
        let mut ratio = 0.0;
        let ok;
        match self.ref_gray.take() {
            None => {
                self.ref_gray = Some(gray);
                self.ref_t = t;
                (r, ratio, ok) = (self.ref_r, 1.0, true);
            }
            Some(ref_gray) => {
                let (pa, pb) = hb_vision::klt_pairs(&ref_gray, &gray);
                let est = estimate_rotation(
                    &self.small,
                    &pa,
                    &self.small,
                    &pb,
                    self.cfg.klt_thresh_px,
                    RansacOptions::default(),
                );
                ok = est.as_ref().is_some_and(|e| {
                    e.n_inliers >= self.cfg.min_inliers && e.inlier_ratio >= self.cfg.min_inlier_ratio
                });
                if ok {
                    let e = est.unwrap();
                    r = e.r.mul(&self.ref_r);
                    ratio = e.inlier_ratio;
                    (self.ref_gray, self.ref_r, self.ref_t) = (Some(gray), r, t);
                } else {
                    r = self.ref_r;
                    if let Some(e) = &est {
                        ratio = e.inlier_ratio;
                    }
                    if t - self.ref_t > self.cfg.reset_after_s {
                        // Lost: restart the chain here. Relocalise against the candidates found so
                        // far; if that fails too, the rotation jump stays unknown.
                        if let Some(rr) = self.relocalise(img) {
                            self.ref_r = rr;
                            self.stats.relocalised += 1;
                        }
                        (self.ref_gray, self.ref_t) = (Some(gray), t);
                        self.stats.resets += 1;
                    } else {
                        self.ref_gray = Some(ref_gray);
                    }
                }
            }
        }
        if ok {
            self.stats.ok += 1;
            let (pan, _, _) = pan_tilt_roll(&r);
            let b = (pan / self.cfg.bin_deg).floor() as i64;
            let m = if ratio >= self.cfg.keyframe_min_ratio { &mut self.best } else { &mut self.fallback };
            let replace = match m.get(&b) {
                None => true,
                Some(old) => sharp > old.sharpness,
            };
            if replace {
                m.insert(
                    b,
                    Candidate {
                        frame,
                        time_s: t,
                        sharpness: sharp,
                        inlier_ratio: ratio,
                        r,
                        image: img.clone(),
                        features: None,
                    },
                );
            }
        }
        if self.stats.samples % 250 == 0 {
            logf!("  grobe Spur: {} Frames (t = {:.0} s), {} Abschnitte", self.stats.samples, t, self.best.len());
        }
    }

    /// relocalise is the absolute (panorama frame) rotation of img by SIFT matching against
    /// the candidates. Go iterates its candidate maps in random order (ties on the inlier
    /// count then pick a random candidate); here best then fallback, each by pan bin.
    fn relocalise(&mut self, img: &MatU8) -> Option<Mat3> {
        let gray = hb_vision::to_gray(img);
        let feats = hb_vision::sift_features(&gray, 2000);
        drop(gray);
        let mut best: Option<(Estimate, Mat3)> = None;
        for c in self.best.values_mut().chain(self.fallback.values_mut()) {
            if c.features.is_none() {
                let g = hb_vision::to_gray(&c.image);
                c.features = Some(hb_vision::sift_features(&g, 2000));
            }
            let (pa, pb) = hb_vision::match_sift(c.features.as_ref().unwrap(), &feats, 0.75);
            let est = estimate_rotation(
                &self.intr,
                &pa,
                &self.intr,
                &pb,
                self.cfg.sift_thresh_px,
                RansacOptions { min_inliers: self.cfg.min_pair_inliers, ..Default::default() },
            );
            if let Some(est) = est
                && best.as_ref().is_none_or(|(b, _)| est.n_inliers > b.n_inliers)
            {
                best = Some((est, c.r));
            }
        }
        match best {
            Some((b, cr)) if b.n_inliers >= self.cfg.min_pair_inliers => Some(b.r.mul(&cr)),
            _ => None,
        }
    }
}

/// coarseTrack chains KLT rotations over the sub-sampled frames and keeps the best
/// candidate per pan bin. Returns the candidates sorted by pan.
fn coarse_track(
    r: &mut hb_vision::Reader,
    start_s: Option<f64>,
    end_s: Option<f64>,
    step: i64,
    intr: &Intrinsics,
    cfg: &Config,
    step_s: f64,
) -> (Vec<Candidate>, CoarseTrack, Result<()>) {
    let mut s = CoarseState {
        cfg: *cfg,
        intr: *intr,
        small: intr.scaled(TRACK_W as i64, TRACK_H as i64),
        best: BTreeMap::new(),
        fallback: BTreeMap::new(),
        ref_gray: None,
        ref_r: R_LEVEL,
        ref_t: 0.0,
        stats: CoarseTrack::default(),
        cuts: r.part_boundaries(),
        part: 0,
    };
    let err = r.frames(start_s, end_s, step, |frame, t, img| {
        s.step(frame, t, img);
        Ok(())
    });
    for (b, c) in std::mem::take(&mut s.fallback) {
        s.best.entry(b).or_insert(c);
    }
    let cands: Vec<Candidate> = std::mem::take(&mut s.best).into_values().collect();
    s.stats.step_s = step_s;
    (cands, s.stats, err)
}

// ---------------------------------------------------------------------------
// Pass 2: SIFT graph between keyframes and panorama bundle adjustment
// ---------------------------------------------------------------------------

/// matchKeyframes matches all keyframe pairs with SIFT and builds the keyframe graph.
fn match_keyframes(grays: &[MatU8], intr: &Intrinsics, cfg: &Config, coarse_r: &[Mat3]) -> Result<BuildResult> {
    let mut rng = Rand::new_pcg(0, 0);
    let feats: Vec<Features> = grays.iter().map(|g| hb_vision::sift_features(g, 4000)).collect();
    let mut pairs = Vec::new();
    let n = grays.len();
    for i in 0..n {
        for j in i + 1..n {
            let (pa, pb) = hb_vision::match_sift(&feats[i], &feats[j], 0.75);
            let est = estimate_rotation(
                intr,
                &pa,
                intr,
                &pb,
                cfg.sift_thresh_px,
                RansacOptions { min_inliers: cfg.min_pair_inliers, ..Default::default() },
            );
            let Some(est) = est else { continue };
            if est.n_inliers < cfg.min_pair_inliers {
                continue;
            }
            let (mut ia, mut ib): (Vec<Vec2>, Vec<Vec2>) = (Vec::new(), Vec::new());
            for (m, &inl) in est.inliers.iter().enumerate() {
                if inl {
                    ia.push(pa[m]);
                    ib.push(pb[m]);
                }
            }
            let sel = hb_kfgraph::spread_subset(&ia, cfg.max_matches_per_pair, &mut rng);
            let mut p = Pair { i, j, r: est.r, n_inliers: est.n_inliers as i64, pa: Vec::new(), pb: Vec::new() };
            for k in sel {
                p.pa.push(ia[k]);
                p.pb.push(ib[k]);
            }
            pairs.push(p);
        }
    }
    if pairs.is_empty() {
        return Err(user_err!("Keine Schlüsselbilder überlappen ausreichend (zu wenige SIFT-Übereinstimmungen)."));
    }
    Ok(hb_kfgraph::build(n, &pairs, |i| coarse_r[i], cfg.pair_consistency_deg))
}

// ---------------------------------------------------------------------------
// Panorama
// ---------------------------------------------------------------------------

/// FOVDeg is the horizontal and vertical field of view.
pub fn fov_deg(intr: &Intrinsics) -> (f64, f64) {
    (
        2.0 * (intr.width as f64 / 2.0 / intr.f).atan() * 180.0 / std::f64::consts::PI,
        2.0 * (intr.height as f64 / 2.0 / intr.f).atan() * 180.0 / std::f64::consts::PI,
    )
}

/// renderPanorama renders an equirectangular pan/tilt raster; each pixel is sampled from
/// the keyframe whose projection is closest to its image centre.
fn render_panorama(images: &[&MatU8], rotations: &[Mat3], intr: &Intrinsics, max_width: usize) -> (MatU8, Panorama) {
    use std::f64::consts::PI;
    let (hf, vf) = fov_deg(intr);
    let (mut pan0, mut pan1) = (f64::INFINITY, f64::NEG_INFINITY);
    let (mut tilt0, mut tilt1) = (f64::INFINITY, f64::NEG_INFINITY);
    for r in rotations {
        let (p, t, _) = pan_tilt_roll(r);
        (pan0, pan1) = (go_min(pan0, p), go_max(pan1, p));
        (tilt0, tilt1) = (go_min(tilt0, t), go_max(tilt1, t));
    }
    (pan0, pan1, tilt0, tilt1) = (pan0 - hf / 2.0, pan1 + hf / 2.0, tilt0 - vf / 2.0, tilt1 + vf / 2.0);
    let step = go_max(1.0 / intr.f * 180.0 / PI, (pan1 - pan0) / max_width as f64);
    let w = ((pan1 - pan0) / step).ceil() as usize;
    let h = ((tilt1 - tilt0) / step).ceil() as usize;
    let mut dirs: Vec<Vec3> = vec![[0.0; 3]; w * h];
    for y in 0..h {
        let t = (tilt1 - (y as f64 + 0.5) * step) * PI / 180.0;
        for x in 0..w {
            let p = (pan0 + (x as f64 + 0.5) * step) * PI / 180.0;
            dirs[y * w + x] = [p.sin() * t.cos(), p.cos() * t.cos(), t.sin()];
        }
    }
    let mut best = vec![f64::INFINITY; w * h];
    let mut pano = vec![0u8; w * h * 3];
    let mut map_x = vec![0f32; w * h];
    let mut map_y = vec![0f32; w * h];
    let mut better = vec![false; w * h];
    let mr = intr.max_radius();
    for (k, img) in images.iter().enumerate() {
        let r = rotations[k];
        let mut found = false;
        for (i, d) in dirs.iter().enumerate() {
            let (uv, ok) = intr.ray_to_pixel_fast(r.mul_vec(*d), mr);
            let ok = ok
                && uv[0] >= 0.0
                && uv[0] <= (intr.width - 1) as f64
                && uv[1] >= 0.0
                && uv[1] <= (intr.height - 1) as f64;
            (map_x[i], map_y[i]) = (uv[0] as f32, uv[1] as f32);
            better[i] = false;
            if ok {
                let dist = ((uv[0] - intr.cx) / intr.cx).hypot((uv[1] - intr.cy) / intr.cy);
                if dist < best[i] {
                    (best[i], better[i], found) = (dist, true, true);
                }
            }
        }
        if !found {
            continue;
        }
        let warped = hb_vision::remap(img, &map_x, &map_y, w, h);
        let data = warped.data();
        for (i, &b) in better.iter().enumerate() {
            if b {
                pano[3 * i..3 * i + 3].copy_from_slice(&data[3 * i..3 * i + 3]);
            }
        }
    }
    let out = MatU8::from_vec(h, w, 3, pano);
    let info = Panorama {
        file: String::new(),
        pan_min_deg: hb_la::round(pan0, 2),
        pan_max_deg: hb_la::round(pan1, 2),
        tilt_min_deg: hb_la::round(tilt0, 2),
        tilt_max_deg: hb_la::round(tilt1, 2),
        deg_per_px: step,
        width: w as i64,
        height: h as i64,
    };
    (out, info)
}

/// Go's math.Min (NaN wins, -0 < +0); inputs here are finite.
fn go_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() { f64::NAN } else { a.min(b) }
}

/// Go's math.Max.
fn go_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() { f64::NAN } else { a.max(b) }
}

// ---------------------------------------------------------------------------
// Command
// ---------------------------------------------------------------------------

/// pass is one estimation: coarse track, pairwise matching and bundle adjustment from given
/// start intrinsics.
struct Pass {
    cands: Vec<Candidate>,
    /// indices into cands
    kept: Vec<usize>,
    stats: CoarseTrack,
    g: BuildResult,
    ba: AdjustResult,
}

impl Pass {
    /// okRatio is the share of coarse samples registered to their predecessor.
    fn ok_ratio(&self) -> f64 {
        ok_ratio(&self.stats)
    }
}

/// OKRatio is the share of coarse track samples registered to their predecessor.
pub fn ok_ratio(s: &CoarseTrack) -> f64 {
    if s.samples == 0 {
        return 0.0;
    }
    s.ok as f64 / s.samples as f64
}

/// NeedSecondPass: the coarse track, run with a distortion-free lens, lost the camera too
/// often; a strongly distorting lens is the usual cause (Change keyframes-distortion).
pub fn need_second_pass(first: &CoarseTrack, cfg: &Config) -> bool {
    ok_ratio(first) < cfg.second_pass_below
}

fn run_pass(
    video: &str,
    start_s: Option<f64>,
    end_s: Option<f64>,
    step: i64,
    fps: f64,
    intr0: &Intrinsics,
    cfg: &Config,
) -> Result<Pass> {
    logf!("Grobe Spur mit {:.1} FPS ...", fps / step as f64);
    let mut r = hb_vision::open_reader(video)?;
    let (cands, stats, err) = coarse_track(&mut r, start_s, end_s, step, intr0, cfg, step as f64 / fps);
    drop(r);
    err?;
    if stats.samples == 0 {
        return Err(user_err!(
            "Keine Frames im Zeitbereich {}–{} s: {}",
            fmt_opt(start_s),
            fmt_opt(end_s),
            video
        ));
    }
    if cands.len() < 2 {
        return Err(user_err!(
            "Zu wenige brauchbare Frames für Schlüsselbilder (Kamera bewegt sich nicht \
             oder die Registrierung scheitert durchgehend)."
        ));
    }
    logf!("  grobe Spur: {:.0} % der Schritte verfolgt", 100.0 * ok_ratio(&stats));
    if stats.resets > 0 {
        logf!(
            "  Hinweis: grobe Spur {}x neu gestartet (lange Verdeckung o. ä.), davon {}x per SIFT neu verortet.",
            stats.resets,
            stats.relocalised
        );
    }
    logf!("{} Kandidaten, SIFT-Abgleich aller Paare ...", cands.len());

    let grays: Vec<MatU8> = cands.iter().map(|c| hb_vision::to_gray(&c.image)).collect();
    let coarse_r: Vec<Mat3> = cands.iter().map(|c| c.r).collect();
    let g = match_keyframes(&grays, intr0, cfg, &coarse_r)?;
    drop(grays);
    if g.stats.unconnected > 0 {
        logf!("  Hinweis: {} Schlüsselbild(er) ohne Überlappung verworfen.", g.stats.unconnected);
    }
    let kept = g.kept.clone();
    logf!("Bündelausgleichung: {} Schlüsselbilder, {} Merkmalspaare ...", kept.len(), g.matches.len());
    let mut opt = hb_bundle::default_options();
    opt.fixed_rotation = g.root as i64;
    let ba = hb_bundle::adjust(intr0, &g.rotations, &g.matches, None, None, opt)?;
    Ok(Pass { cands, kept, stats, g, ba })
}

/// Run is `hb keyframes`. given, if set, gives the start intrinsics (from an earlier run);
/// otherwise the run starts from a distortion-free lens with cfg.hfov_deg and, if the
/// coarse track loses the camera too often, repeats with the intrinsics of the first pass.
pub fn run(
    video: &str,
    run_dir: &str,
    start_s: Option<f64>,
    end_s: Option<f64>,
    cfg: &Config,
    given: Option<&Init>,
) -> Result<()> {
    if cfg.segments && hb_rundir::is_parts(video) {
        return segments::run(video, run_dir, start_s, end_s, cfg, given);
    }
    run_one(video, run_dir, start_s, end_s, end_s, cfg, given)
}

/// [`run`] for one camera position; the keyframes come from frames before `track_end` (the
/// end of the first camera segment), run.json keeps the run's own range.
pub(crate) fn run_one(
    video: &str,
    run_dir: &str,
    start_s: Option<f64>,
    end_s: Option<f64>,
    track_end: Option<f64>,
    cfg: &Config,
    given: Option<&Init>,
) -> Result<()> {
    let info = hb_vision::probe(video)?; // fails before anything is written
    if let (Some(s), Some(e)) = (start_s, end_s)
        && e <= s
    {
        return Err(user_err!("Ende ({} s) muss nach dem Start ({} s) liegen.", format_g(e), format_g(s)));
    }
    hb_vision::warn_vfr(&info);
    let mut intr0 = Intrinsics::from_fov(info.width, info.height, cfg.hfov_deg);
    let mut init_name = "fov".to_string();
    if let Some(g) = given {
        if g.intr.width != info.width || g.intr.height != info.height {
            return Err(user_err!(
                "Startwerte aus {} gelten für {}x{}, das Video hat {}x{}.",
                g.path,
                g.intr.width,
                g.intr.height,
                info.width,
                info.height
            ));
        }
        (intr0, init_name) = (g.intr, g.path.clone());
        logf!("Startwerte aus {}: f = {:.1} px, k1 = {:+.4}, k2 = {:+.4}", g.path, intr0.f, intr0.k1, intr0.k2);
    }
    let step = 1i64.max((info.fps / cfg.coarse_fps).round() as i64);

    let mut p = run_pass(video, start_s, track_end, step, info.fps, &intr0, cfg)?;
    let mut stats = p.stats.clone();
    (stats.passes, stats.init) = (1, init_name);
    if given.is_none() && need_second_pass(&p.stats, cfg) {
        let first = p.ok_ratio();
        logf!(
            "Zweiter Durchgang: grobe Spur nur {:.0} % (< {:.0} %); Startwerte aus dem ersten Durchgang \
             f = {:.1} px, k1 = {:+.4}, k2 = {:+.4}",
            100.0 * first,
            100.0 * cfg.second_pass_below,
            p.ba.intr.f,
            p.ba.intr.k1,
            p.ba.intr.k2
        );
        let intr1 = p.ba.intr;
        match run_pass(video, start_s, track_end, step, info.fps, &intr1, cfg) {
            Err(e) => logf!("  zweiter Durchgang gescheitert ({:#}), erster bleibt", e),
            Ok(p2) if p2.ok_ratio() > first => {
                p = p2;
                stats = p.stats.clone();
                stats.init = "first_pass".to_string();
            }
            Ok(p2) => logf!("  zweiter Durchgang nicht besser ({:.0} %), erster bleibt", 100.0 * p2.ok_ratio()),
        }
        (stats.passes, stats.first_pass_ok_ratio) = (2, hb_la::round(first, 3));
    }
    let kept: Vec<&Candidate> = p.kept.iter().map(|&k| &p.cands[k]).collect();
    let (g, ba) = (&p.g, &p.ba);
    let intr = ba.intr;

    let run = hb_rundir::create(run_dir, info, start_s, end_s)?;
    let kdir = run.keyframes_dir();
    std::fs::create_dir_all(&kdir)?;
    if let Ok(rd) = std::fs::read_dir(&kdir) {
        for e in rd.flatten() {
            if e.file_name().to_string_lossy().ends_with(".jpg") {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    let kdir_s = kdir.to_string_lossy().to_string();
    let mut file = hb_kfdata::File { format_version: hb_kfdata::FORMAT_VERSION, intrinsics: intr, ..Default::default() };
    let mut pans = Vec::new();
    let mut images: Vec<&MatU8> = Vec::with_capacity(kept.len());
    for (i, c) in kept.iter().enumerate() {
        let name = format!("kf_{:02}_f{:06}.jpg", i, c.frame);
        hb_vision::imwrite_jpeg(&join_path(&kdir_s, &name), &c.image, 95)?;
        let r = ba.rotations[i];
        let (pan, tilt, roll) = pan_tilt_roll(&r);
        pans.push(pan);
        file.keyframes.push(Keyframe {
            index: i as i64,
            frame: c.frame,
            time_s: hb_la::round(c.time_s, 4),
            file: format!("keyframes/{name}"),
            sharpness: hb_la::round(c.sharpness, 2),
            inlier_ratio: hb_la::round(c.inlier_ratio, 3),
            quat_wxyz: quat_from_matrix(&r),
            pan_deg: hb_la::round(pan, 3),
            tilt_deg: hb_la::round(tilt, 3),
            roll_deg: hb_la::round(roll, 3),
        });
        images.push(&c.image);
    }
    hb_kfdata::write_matches(&run.keyframe_matches().to_string_lossy(), &g.matches)?;
    let (pano, mut pano_info) = render_panorama(&images, &ba.rotations, &intr, cfg.panorama_max_width);
    let pano_path = run.panorama().to_string_lossy().to_string();
    hb_vision::imwrite_jpeg(&pano_path, &pano, 90)?;
    drop(pano);
    pano_info.file = run.panorama().file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();

    let (hf, _) = fov_deg(&intr);
    let (pmin, pmax) = (slices_min(&pans), slices_max(&pans));
    let (v0, v1) = (pmin - hf / 2.0, pmax + hf / 2.0);
    let complete = v1 - v0 >= cfg.full_coverage_deg;
    file.coverage = Some(Coverage {
        keyframe_pan_min_deg: hb_la::round(pmin, 2),
        keyframe_pan_max_deg: hb_la::round(pmax, 2),
        visible_pan_min_deg: hb_la::round(v0, 2),
        visible_pan_max_deg: hb_la::round(v1, 2),
        visible_pan_range_deg: hb_la::round(v1 - v0, 2),
        complete,
    });
    file.panorama = Some(pano_info);
    file.coarse_track = Some(stats);
    let res = &ba.feature_residuals;
    file.matching = Some(Matching {
        pairs: g.stats.pairs as i64,
        pairs_dropped: g.stats.pairs_dropped as i64,
        unconnected: g.stats.unconnected as i64,
        matches: g.matches.len() as i64,
        median_residual_px: if res.is_empty() { None } else { Some(hb_la::round(hb_la::median(res), 3)) },
    });
    hb_rundir::write_json(&run.keyframes_json(), &file)?;

    logf!("Fertig: {} Schlüsselbilder in {}", kept.len(), kdir_s);
    logf!("  Brennweite f = {:.1} px (horizontaler Bildwinkel {:.1}°), k1 = {:+.4}, k2 = {:+.4}", intr.f, hf, intr.k1, intr.k2);
    if !res.is_empty() {
        logf!("  Restfehler Merkmalspaare: Median {:.2} px", hb_la::median(res));
    }
    logf!(
        "  Abgedeckter Schwenkbereich: Bildmitten {:+.1}° bis {:+.1}°, sichtbar ca. {:+.1}° bis {:+.1}° ({:.0}°)",
        pmin,
        pmax,
        v0,
        v1,
        v1 - v0
    );
    if !complete {
        logf!(
            "  Hinweis: Der sichtbare Schwenkbereich ist kleiner als {:.0}°. Vermutlich zeigt der Zeitbereich \
             nicht die ganze Halle; das Panorama deckt nur diesen Teil ab.",
            cfg.full_coverage_deg
        );
    }
    logf!("  Panorama: {}", pano_path);
    Ok(())
}

fn fmt_opt(v: Option<f64>) -> String {
    match v {
        None => "None".to_string(),
        Some(x) => format_g(x),
    }
}

fn slices_min(v: &[f64]) -> f64 {
    v.iter().fold(f64::INFINITY, |m, &x| go_min(m, x))
}

fn slices_max(v: &[f64]) -> f64 {
    v.iter().fold(f64::NEG_INFINITY, |m, &x| go_max(m, x))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn need_second_pass_cases() {
        let cfg = default_config();
        let cases = [
            (1476, 1478, false), // Leonberg 0-300 s
            (1170, 1499, true),  // Großwallstadt 0-300 s, distortion-free start
            (1350, 1500, false), // exactly 90 %
            (0, 0, true),
        ];
        for (ok, samples, want) in cases {
            let got = need_second_pass(&CoarseTrack { ok, samples, ..Default::default() }, &cfg);
            assert_eq!(got, want, "{ok} of {samples}");
        }
    }

    #[test]
    fn load_init_files() {
        let dir = std::env::temp_dir().join(format!("hb_keyframes_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let write = |name: &str, body: &str| {
            let p = dir.join(name);
            std::fs::write(&p, body).unwrap();
            p.to_string_lossy().to_string()
        };
        let kf = write(
            "keyframes.json",
            r#"{"format_version":1,"intrinsics":{"f":1445.8,"cx":960,"cy":540,"k1":-0.31,"k2":0.12,"width":1920,"height":1080},"keyframes":[]}"#,
        );
        let cal = write(
            "calibration.json",
            r#"{"format_version":1,"camera":{"intrinsics":{"f":1078.7,"cx":640,"cy":360,"k1":0.17,"k2":-0.33,"width":1280,"height":720}}}"#,
        );
        let bad = write("run.json", r#"{"format_version":1,"video":{"width":1920}}"#);
        let inp = load_init(&kf).unwrap();
        assert!(inp.intr.k1 == -0.31 && inp.intr.width == 1920, "keyframes.json: {inp:?}");
        let inp = load_init(&cal).unwrap();
        assert!(inp.intr.f == 1078.7 && inp.intr.height == 720, "calibration.json: {inp:?}");
        let e = load_init(&bad).unwrap_err();
        assert!(hb_usererr::is(&e), "run.json accepted as start intrinsics");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
