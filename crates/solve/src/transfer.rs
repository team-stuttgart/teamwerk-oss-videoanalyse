//! Transfer of a calibration from another game: if the camera stood at the same place (same
//! hall, same tripod spot), a keyframe of this run and one of the reference show the hall
//! from the same centre, so they differ only by a rotation Q (ray_new = Q ray_ref). With the
//! reference's court rotation R_ref this gives the court rotation of the new keyframe,
//! Q R_ref, and with the panorama rotation P of the new keyframe the panorama-to-court
//! rotation M = P^T Q R_ref. M is averaged over all well matched pairs; the camera centre is
//! the reference's. A different camera position only shifts the proposals somewhat: the user
//! corrects a few points and the next round comes from the clicks.
//!
//! Determinism: Go matches the pairs on goroutines; FLANN's random state is per OS thread
//! and never reseeded, so Go's matches depend on the thread a pair lands on, and Go visits
//! the probe keyframes in map order. Here every pair is matched on a fresh thread (FLANN
//! state as at program start) and the probe keyframes are visited in ascending order.

use std::collections::BTreeSet;

use anyhow::Result;
use hb_cv::vision::Features;
use hb_kfdata::Set;
use hb_la::{M3, Mat3};
use hb_rundir::Run;
use hb_usererr::user_err;

use crate::propose::{Model, ProposeInfo};

const TRANSFER_FEATURES: i32 = 3000;
const TRANSFER_THRESH_PX: f64 = 4.0;
const TRANSFER_MIN_INLIERS: usize = 60;
const TRANSFER_MIN_PAIRS: i64 = 2;
/// pairs whose M deviates more from the consensus are dropped
const TRANSFER_MAX_DEV_DEG: f64 = 1.5;
/// keyframes matched against the whole reference first
const TRANSFER_PROBE: usize = 5;
/// then only views closer than this (the field of view is ~60°)
const TRANSFER_OVERLAP_DEG: f64 = 30.0;

fn workers() -> usize {
    std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1)
}

/// Runs f(i) for i in 0..n on up to workers() threads at a time, each call on its own
/// fresh thread; results in index order.
fn parallel<T: Send, F: Fn(usize) -> T + Sync>(n: usize, f: F) -> Vec<T> {
    let mut out = Vec::with_capacity(n);
    let w = workers();
    let mut lo = 0;
    while lo < n {
        let hi = usize::min(n, lo + w);
        let f = &f;
        let got: Vec<T> = std::thread::scope(|sc| {
            let hs: Vec<_> = (lo..hi).map(|i| sc.spawn(move || f(i))).collect();
            hs.into_iter().map(|h| h.join().expect("transfer worker")).collect()
        });
        out.extend(got);
        lo = hi;
    }
    out
}

fn keyframe_features(dir: &str, kfs: &Set) -> Result<Vec<Features>> {
    let got = parallel(kfs.keyframes.len(), |i| {
        let p = hb_gocompat::join_path(dir, &kfs.keyframes[i].file);
        match hb_cv::imread(&p, hb_cv::ReadMode::Color) {
            Ok(img) if !img.is_empty() => {
                let g = hb_cv::vision::to_gray(&img);
                Ok(hb_cv::vision::sift_features_vision(&g, TRANSFER_FEATURES))
            }
            _ => Err(p),
        }
    });
    let mut out = Vec::with_capacity(got.len());
    for r in got {
        match r {
            Ok(f) => out.push(f),
            Err(p) => return Err(user_err!("Schlüsselbild fehlt: {}", p)),
        }
    }
    Ok(out)
}

fn angle_deg(a: &Mat3, b: &Mat3) -> f64 {
    let d = a.t().mul(b);
    let c = (d[0][0] + d[1][1] + d[2][2] - 1.0) / 2.0;
    f64::acos(f64::max(-1.0, f64::min(1.0, c))) * 180.0 / std::f64::consts::PI
}

#[derive(Debug, Clone, Copy)]
struct PairM {
    m: Mat3,
    n: usize,
    i: usize,
}

/// match_all runs match on all pairs in parallel; the result keeps the order of todo.
fn match_all<F: Fn(usize, usize) -> Option<PairM> + Sync>(todo: &[(usize, usize)], m: F) -> Vec<PairM> {
    parallel(todo.len(), |k| m(todo[k].0, todo[k].1)).into_iter().flatten().collect()
}

/// consensus is the weighted mean of the pairs that agree with the best supported pair,
/// and their number.
fn consensus(pairs: &[PairM]) -> (Mat3, i64) {
    if pairs.is_empty() {
        return (hb_la::identity(), 0);
    }
    let (mut best, mut best_w) = (0, -1i64);
    for a in 0..pairs.len() {
        let mut w = 0i64;
        for b in pairs {
            if angle_deg(&pairs[a].m, &b.m) <= TRANSFER_MAX_DEV_DEG {
                w += b.n as i64;
            }
        }
        if w > best_w {
            (best, best_w) = (a, w);
        }
    }
    let mut s: Mat3 = [[0.0; 3]; 3];
    let mut used = 0;
    for p in pairs {
        if angle_deg(&pairs[best].m, &p.m) <= TRANSFER_MAX_DEV_DEG {
            s = s.madd(&p.m.mscale(p.n as f64));
            used += 1;
        }
    }
    (hb_la::nearest_rotation(&s), used)
}

/// filepath.Abs: the path joined to the working directory and cleaned.
fn go_abs(p: &str) -> String {
    if p.starts_with('/') {
        return hb_gocompat::clean_path(p);
    }
    let wd = std::env::current_dir().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default();
    hb_gocompat::join_path(&wd, p)
}

/// model_from_reference transfers the calibration of the game in ref_dir to the keyframes
/// of run.
pub fn model_from_reference(run: &Run, kfs: &Set, feats: &[Features], ref_dir: &str) -> Result<(Model, ProposeInfo)> {
    let mut info = ProposeInfo { source: ref_dir.to_string(), ..Default::default() };
    let rf = hb_rundir::load(ref_dir)?;
    if go_abs(ref_dir) == run.dir.to_string_lossy() {
        return Err(user_err!("{} ist das Spiel selbst", ref_dir));
    }
    let calib = hb_geometry::read_calibration(&rf.calibration_json())?;
    if calib.intr.width != kfs.intr.width || calib.intr.height != kfs.intr.height {
        return Err(user_err!("{}: anderes Bildformat ({}x{})", ref_dir, calib.intr.width, calib.intr.height));
    }
    let ref_kfs = hb_kfdata::load(&rf)?;
    let ref_feats = keyframe_features(&rf.dir.to_string_lossy(), &ref_kfs)?;

    let matcher = |i: usize, j: usize| -> Option<PairM> {
        let r_ref = calib.keyframe_rotations.get(&ref_kfs.keyframes[j].frame)?;
        let (pr, pn) = hb_cv::vision::match_sift(&ref_feats[j], &feats[i], 0.75);
        if pr.len() < TRANSFER_MIN_INLIERS {
            return None;
        }
        let est = hb_registration::estimate_rotation(
            &calib.intr,
            &pr,
            &kfs.intr,
            &pn,
            TRANSFER_THRESH_PX,
            hb_registration::RansacOptions { min_inliers: TRANSFER_MIN_INLIERS, ..Default::default() },
        )?;
        if est.n_inliers < TRANSFER_MIN_INLIERS {
            return None;
        }
        Some(PairM { m: kfs.rotations[i].t().mul(&est.r).mul(r_ref), n: est.n_inliers, i })
    };
    // Stage 1: a few keyframes spread over the pan range against all of the reference.
    let n = kfs.keyframes.len();
    let mut order: Vec<usize> = (0..n).collect();
    hb_gocompat::sort::slice(&mut order, |&a, &b| kfs.keyframes[a].pan_deg < kfs.keyframes[b].pan_deg);
    let mut first: BTreeSet<usize> = BTreeSet::new();
    for s in 0..TRANSFER_PROBE {
        first.insert(order[s * (n - 1) / usize::max(1, TRANSFER_PROBE - 1)]);
    }
    let mut todo: Vec<(usize, usize)> = Vec::new();
    for &i in &first {
        for j in 0..ref_kfs.keyframes.len() {
            todo.push((i, j));
        }
    }
    let mut pairs = match_all(&todo, matcher);
    let (m, used) = consensus(&pairs);
    if used < TRANSFER_MIN_PAIRS {
        return Err(user_err!(
            "{}: Schlüsselbilder passen nicht zu diesem Spiel (andere Halle oder Kameraposition?)",
            ref_dir
        ));
    }
    // Stage 2: the other keyframes only against reference views that overlap.
    todo.clear();
    for i in 0..n {
        if first.contains(&i) {
            continue;
        }
        let ri = kfs.rotations[i].mul(&m);
        for (j, rk) in ref_kfs.keyframes.iter().enumerate() {
            if let Some(r_ref) = calib.keyframe_rotations.get(&rk.frame) {
                if angle_deg(&ri, r_ref) <= TRANSFER_OVERLAP_DEG {
                    todo.push((i, j));
                }
            }
        }
    }
    pairs.extend(match_all(&todo, matcher));
    let (m, used) = consensus(&pairs);
    info.pairs = used;
    info.mean_residual_px = calib.median_residual_px;
    // Per keyframe the directly measured rotation of its best pair (no drift of the
    // panorama); keyframes without a consistent pair follow the panorama.
    let mut model = Model { intr: kfs.intr, c: calib.c, rs: kfs.rotations.iter().map(|p| p.mul(&m)).collect() };
    let mut best_n = vec![0usize; n];
    for p in &pairs {
        if p.n > best_n[p.i] && angle_deg(&m, &p.m) <= TRANSFER_MAX_DEV_DEG {
            best_n[p.i] = p.n;
            model.rs[p.i] = kfs.rotations[p.i].mul(&p.m);
        }
    }
    Ok((model, info))
}

/// model_from_references tries every reference and keeps the one with the most matching
/// pairs.
pub fn model_from_references(run: &Run, kfs: &Set, refs: &[String]) -> Result<(Model, ProposeInfo)> {
    let feats = keyframe_features(&run.dir.to_string_lossy(), kfs)?;
    let mut best = Model::default();
    let mut best_info = ProposeInfo::default();
    let mut msgs: Vec<String> = Vec::new();
    for r in refs {
        match model_from_reference(run, kfs, &feats, r) {
            Ok((m, info)) => {
                if info.pairs > best_info.pairs {
                    (best, best_info) = (m, info);
                }
            }
            Err(e) => {
                if !hb_usererr::is(&e) {
                    return Err(e);
                }
                msgs.push(format!("{e:#}"));
            }
        }
    }
    if best_info.pairs == 0 {
        let mut msg = "Kein kalibriertes Spiel passt zu diesem.".to_string();
        for s in &msgs {
            msg += "\n  ";
            msg += s;
        }
        return Err(user_err!("{}", msg));
    }
    Ok((best, best_info))
}
