//! Estimates the relative rotation between two views of a rotating camera.
//! Port of internal/registration.
//!
//! Feature pixels are converted into unit viewing rays; the rotation R with
//! ray_b = R ray_a is estimated with RANSAC (minimal sample: 2 ray pairs) and refined by
//! Kabsch/SVD on the inliers. Players, spectators and the nearby railing do not move like
//! the distant static background and end up as outliers.

use hb_camera::Intrinsics;
use hb_gorand::Rand;
use hb_la::{M3, Mat3, V3, Vec2, Vec3};

/// A robust rotation estimate.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Estimate {
    /// ray_b = R ray_a
    pub r: Mat3,
    pub inliers: Vec<bool>,
    pub n_inliers: usize,
    pub inlier_ratio: f64,
}

/// The rotation R minimising sum w_i |b_i - R a_i|^2 (w None = 1).
pub fn kabsch(a: &[Vec3], b: &[Vec3], w: Option<&[f64]>) -> Mat3 {
    let mut h: Mat3 = [[0.0; 3]; 3];
    for i in 0..a.len() {
        let wi = w.map_or(1.0, |w| w[i]);
        h = h.madd(&hb_la::outer(a[i].scale(wi), b[i]));
    }
    let (u, _, v) = hb_la::svd3(&h);
    let mut d = hb_la::identity();
    if v.mul(&u.t()).det() < 0.0 {
        d[2][2] = -1.0;
    }
    v.mul(&d).mul(&u.t())
}

fn inlier_mask(r: &Mat3, a: &[Vec3], b: &[Vec3], cos_thresh: f64, mask: &mut [bool]) -> usize {
    let mut n = 0;
    for i in 0..a.len() {
        let inl = r.mul_vec(a[i]).dot(b[i]) > cos_thresh;
        mask[i] = inl;
        if inl {
            n += 1;
        }
    }
    n
}

fn selected(a: &[Vec3], mask: &[bool]) -> Vec<Vec3> {
    a.iter().zip(mask).filter(|(_, m)| **m).map(|(v, _)| *v).collect()
}

/// Tuning of ransac_rotation; zero values select the defaults.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct RansacOptions {
    /// default 500
    pub max_iter: i64,
    /// default 0.999
    pub confidence: f64,
    /// default 3
    pub min_inliers: usize,
    /// RNG seed (default 0: deterministic)
    pub seed: u64,
}

/// A robust rotation between unit rays a and b. None if no consensus is found.
pub fn ransac_rotation(a: &[Vec3], b: &[Vec3], thresh_rad: f64, mut opt: RansacOptions) -> Option<Estimate> {
    if opt.max_iter == 0 {
        opt.max_iter = 500;
    }
    if opt.confidence == 0.0 {
        opt.confidence = 0.999;
    }
    if opt.min_inliers == 0 {
        opt.min_inliers = 3;
    }
    let n = a.len();
    if n < 2.max(opt.min_inliers) {
        return None;
    }
    let mut rng = Rand::new_pcg(opt.seed, 0x9e3779b97f4a7c15);
    let cos_thresh = thresh_rad.cos();
    let mut mask = vec![false; n];
    let mut best: Option<Vec<bool>> = None;
    let mut best_count = 0;
    let mut needed = opt.max_iter;
    let mut it = 1;
    while it <= needed {
        let i = rng.int_n(n);
        let mut j = rng.int_n(n - 1);
        if j >= i {
            j += 1;
        }
        // Degenerate if the two rays are nearly parallel.
        if a[i].cross(a[j]).norm() < 1e-3 {
            it += 1;
            continue;
        }
        let r = kabsch(&[a[i], a[j]], &[b[i], b[j]], None);
        let cnt = inlier_mask(&r, a, b, cos_thresh, &mut mask);
        if cnt > best_count {
            best_count = cnt;
            best = Some(mask.clone());
            let w = cnt as f64 / n as f64;
            let p_fail = 1.0 - w * w;
            if p_fail <= 1e-12 {
                needed = it;
            } else {
                needed = opt.max_iter.min(((1.0 - opt.confidence).ln() / p_fail.ln()).ceil() as i64);
            }
        }
        it += 1;
    }
    let best = best?;
    if best_count < opt.min_inliers {
        return None;
    }
    // Refine: Kabsch on inliers, recompute inliers, a few times.
    let mut cur = best;
    let mut next = vec![false; n];
    for _ in 0..3 {
        let r = kabsch(&selected(a, &cur), &selected(b, &cur), None);
        let cnt = inlier_mask(&r, a, b, cos_thresh, &mut next);
        if cnt < opt.min_inliers || next == cur {
            break;
        }
        std::mem::swap(&mut cur, &mut next);
    }
    let r = kabsch(&selected(a, &cur), &selected(b, &cur), None);
    let cnt = cur.iter().filter(|m| **m).count();
    Some(Estimate { r, n_inliers: cnt, inlier_ratio: cnt as f64 / n as f64, inliers: cur })
}

/// The rotation between two images from matched pixels; the threshold is in pixels of
/// image b.
pub fn estimate_rotation(
    in_a: &Intrinsics,
    pa: &[Vec2],
    in_b: &Intrinsics,
    pb: &[Vec2],
    thresh_px: f64,
    opt: RansacOptions,
) -> Option<Estimate> {
    if pa.len() < 2 {
        return None;
    }
    let a: Vec<Vec3> = pa.iter().map(|&p| in_a.pixel_to_ray(p)).collect();
    let b: Vec<Vec3> = pb.iter().map(|&p| in_b.pixel_to_ray(p)).collect();
    ransac_rotation(&a, &b, thresh_px / in_b.f, opt)
}
