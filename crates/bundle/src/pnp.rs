//! Camera pose from point correspondences (port of internal/bundle/pnp.go).
//!
//! Numerics: gonum's SVD (`mat.SVD`, SVDFull) is replaced by nalgebra's SVD (rows padded
//! with zeros to at least the column count so that the full V is available; the singular
//! vector of the smallest singular value is taken), gonum's `VecDense.SolveVec` (LU with
//! partial pivoting) by nalgebra's LU. Sign ambiguities of the null vector are resolved by
//! the depth checks as in Go.

use anyhow::{Result, anyhow, bail};
use hb_camera::Intrinsics;
use hb_la::{M3, Mat3, V3, Vec2, Vec3};
use nalgebra::{DMatrix, DVector};

use crate::{AXES, PointObservations, project};

/// The camera centre C and the court -> camera rotation R from >= 4 point
/// correspondences. Start values come from linear methods (floor homography with >= 4
/// floor points, DLT with >= 6 points) and from a grid of plausible camera positions
/// around the court looking at the points (covers degenerate configurations such as
/// collinear floor points); each is refined by Levenberg-Marquardt on the pixel
/// reprojection error and the best one is returned.
pub fn pnp(intr: &Intrinsics, x: &[Vec3], uv: &[Vec2]) -> Result<(Vec3, Mat3)> {
    if x.len() < 4 {
        bail!("zu wenige Punkte für die Initialisierung ({}, mindestens 4)", x.len());
    }
    let xn: Vec<Vec2> = uv.iter().map(|&p| intr.pixel_to_normalized(p)).collect();
    let mut floor = Vec::new();
    let mut centroid: Vec3 = [0.0; 3];
    for (i, p) in x.iter().enumerate() {
        centroid = centroid.add(p.scale(1.0 / x.len() as f64));
        if p[2].abs() < 1e-9 {
            floor.push(i);
        }
    }
    let mut starts = Vec::new();
    if floor.len() >= 4 {
        if let Ok(s) = homography_pose(x, &xn, &floor) {
            starts.push(s);
        }
    }
    if x.len() >= 6 {
        if let Ok(s) = dlt_pose(x, &xn) {
            starts.push(s);
        }
    }
    starts.extend(grid_starts(centroid));
    let res = pixel_residual(intr, x, uv);
    best_pose(&starts, &res, |c, r| in_front(x, c, r))
}

type Start = (Vec3, Mat3);

/// Plausible camera positions around and above the court looking at target.
fn grid_starts(target: Vec3) -> Vec<Start> {
    let mut out = Vec::new();
    for y in [-30.0, -20.0, -14.0, 14.0, 20.0, 30.0] {
        for x in [-30.0, -15.0, 0.0, 15.0, 30.0] {
            for z in [2.0, 6.0, 12.0] {
                let c = [x, y, z];
                out.push((c, look_at(c, target)));
            }
        }
    }
    out
}

fn best_pose(
    starts: &[Start],
    res: &dyn Fn(Vec3, &Mat3) -> Vec<f64>,
    valid: impl Fn(Vec3, &Mat3) -> bool,
) -> Result<(Vec3, Mat3)> {
    let mut best_cost = f64::INFINITY;
    let mut best_c = [0.0; 3];
    let mut best_r = [[0.0; 3]; 3];
    for s in starts {
        let (c, r, cost) = refine(res, s.0, s.1);
        if cost < best_cost && valid(c, &r) {
            best_cost = cost;
            best_c = c;
            best_r = r;
        }
    }
    if best_cost == f64::INFINITY {
        bail!("keine Kameraposition gefunden");
    }
    Ok((best_c, best_r))
}

/// PnP for viewing rays d (unit vectors in the camera frame) instead of pixels: it
/// minimises the angle between d_i and R (X_i - C). Rays may come from several views of
/// the rotating camera rotated into one camera frame, so they need not be projectable.
pub fn pnp_rays(x: &[Vec3], d: &[Vec3]) -> Result<(Vec3, Mat3)> {
    if x.len() < 4 {
        bail!("zu wenige Punkte für die Initialisierung ({}, mindestens 4)", x.len());
    }
    let mut centroid: Vec3 = [0.0; 3];
    for p in x {
        centroid = centroid.add(p.scale(1.0 / x.len() as f64));
    }
    let res = |c: Vec3, r: &Mat3| -> Vec<f64> {
        let mut out = Vec::with_capacity(3 * x.len());
        for (i, p) in x.iter().enumerate() {
            let v = r.mul_vec(p.sub(c));
            let mut n = v.norm();
            if n < 1e-9 {
                n = 1e-9;
            }
            // scaled to roughly pixels so that the termination thresholds behave as for PnP
            let e = v.scale(1.0 / n).sub(d[i]).scale(1000.0);
            out.extend_from_slice(&e);
        }
        out
    };
    // each point must lie on its ray, not behind the camera centre
    let same_side = |c: Vec3, r: &Mat3| x.iter().enumerate().all(|(i, p)| r.mul_vec(p.sub(c)).dot(d[i]) > 0.0);
    best_pose(&grid_starts(centroid), &res, same_side)
}

fn look_at(c: Vec3, target: Vec3) -> Mat3 {
    let d = target.sub(c);
    let pan = d[0].atan2(d[1]) * 180.0 / std::f64::consts::PI;
    let tilt = d[2].atan2(d[0].hypot(d[1])) * 180.0 / std::f64::consts::PI;
    hb_camera::matrix_from_pan_tilt_roll(pan, tilt, 0.0)
}

fn in_front(x: &[Vec3], c: Vec3, r: &Mat3) -> bool {
    x.iter().all(|p| r.mul_vec(p.sub(c))[2] > 0.0)
}

/// The right singular vector of the smallest singular value of A.
fn solve_null(rows: &[Vec<f64>]) -> Option<Vec<f64>> {
    let n = rows[0].len();
    let m = rows.len().max(n);
    let mut a = DMatrix::<f64>::zeros(m, n);
    for (i, r) in rows.iter().enumerate() {
        for (j, &v) in r.iter().enumerate() {
            a[(i, j)] = v;
        }
    }
    let svd = a.svd(false, true);
    let vt = svd.v_t?;
    let mut k = 0;
    for i in 1..svd.singular_values.len() {
        if svd.singular_values[i] < svd.singular_values[k] {
            k = i;
        }
    }
    Some((0..n).map(|j| vt[(k, j)]).collect())
}

/// Normalisation (Hartley) of 2D points: translate to centroid, scale to mean distance sqrt(2).
fn normalisation(p: &[Vec2]) -> (f64, f64, f64) {
    let (mut cx, mut cy) = (0.0, 0.0);
    for q in p {
        cx += q[0];
        cy += q[1];
    }
    cx /= p.len() as f64;
    cy /= p.len() as f64;
    let mut d = 0.0;
    for q in p {
        d += (q[0] - cx).hypot(q[1] - cy);
    }
    d /= p.len() as f64;
    if d < 1e-12 {
        d = 1.0;
    }
    (cx, cy, std::f64::consts::SQRT_2 / d)
}

fn homography_pose(x: &[Vec3], xn: &[Vec2], idx: &[usize]) -> Result<Start> {
    let src: Vec<Vec2> = idx.iter().map(|&k| x[k].xy()).collect();
    let dst: Vec<Vec2> = idx.iter().map(|&k| xn[k]).collect();
    let (sx, sy, ss) = normalisation(&src);
    let (dx, dy, ds) = normalisation(&dst);
    let mut rows = Vec::new();
    for i in 0..src.len() {
        let (x, y) = ((src[i][0] - sx) * ss, (src[i][1] - sy) * ss);
        let (u, v) = ((dst[i][0] - dx) * ds, (dst[i][1] - dy) * ds);
        rows.push(vec![-x, -y, -1.0, 0.0, 0.0, 0.0, u * x, u * y, u]);
        rows.push(vec![0.0, 0.0, 0.0, -x, -y, -1.0, v * x, v * y, v]);
    }
    let h = solve_null(&rows).ok_or_else(|| anyhow!("Homographie nicht bestimmbar"))?;
    let hn: Mat3 = [[h[0], h[1], h[2]], [h[3], h[4], h[5]], [h[6], h[7], h[8]]];
    // H = Td^-1 Hn Ts
    let ts: Mat3 = [[ss, 0.0, -ss * sx], [0.0, ss, -ss * sy], [0.0, 0.0, 1.0]];
    let td_inv: Mat3 = [[1.0 / ds, 0.0, dx], [0.0, 1.0 / ds, dy], [0.0, 0.0, 1.0]];
    let hm = td_inv.mul(&hn).mul(&ts);
    let h1: Vec3 = [hm[0][0], hm[1][0], hm[2][0]];
    let h2: Vec3 = [hm[0][1], hm[1][1], hm[2][1]];
    let h3: Vec3 = [hm[0][2], hm[1][2], hm[2][2]];
    let mut lam = 2.0 / (h1.norm() + h2.norm());
    // points must lie in front of the camera
    let mut depth = 0.0;
    for p in &src {
        depth += hm[2][0] * p[0] + hm[2][1] * p[1] + hm[2][2];
    }
    if depth < 0.0 {
        lam = -lam;
    }
    let (r1, r2, t) = (h1.scale(lam), h2.scale(lam), h3.scale(lam));
    let r3 = r1.cross(r2);
    let m: Mat3 = [[r1[0], r2[0], r3[0]], [r1[1], r2[1], r3[1]], [r1[2], r2[2], r3[2]]];
    let r = hb_la::nearest_rotation(&m);
    Ok((r.t_mul_vec(t).scale(-1.0), r))
}

fn dlt_pose(x: &[Vec3], xn: &[Vec2]) -> Result<Start> {
    let mut rows = Vec::new();
    for (i, p) in x.iter().enumerate() {
        let (u, v) = (xn[i][0], xn[i][1]);
        rows.push(vec![p[0], p[1], p[2], 1.0, 0.0, 0.0, 0.0, 0.0, -u * p[0], -u * p[1], -u * p[2], -u]);
        rows.push(vec![0.0, 0.0, 0.0, 0.0, p[0], p[1], p[2], 1.0, -v * p[0], -v * p[1], -v * p[2], -v]);
    }
    let mut p = solve_null(&rows).ok_or_else(|| anyhow!("DLT nicht bestimmbar"))?;
    let mut depth = 0.0;
    for q in x {
        depth += p[8] * q[0] + p[9] * q[1] + p[10] * q[2] + p[11];
    }
    if depth < 0.0 {
        for v in p.iter_mut() {
            *v = -*v;
        }
    }
    let m: Mat3 = [[p[0], p[1], p[2]], [p[4], p[5], p[6]], [p[8], p[9], p[10]]];
    let p4: Vec3 = [p[3], p[7], p[11]];
    let (_, s, _) = hb_la::svd3(&m);
    let scale = (s[0] + s[1] + s[2]) / 3.0;
    let r = hb_la::nearest_rotation(&m.mscale(1.0 / scale));
    let t = p4.scale(1.0 / scale);
    Ok((r.t_mul_vec(t).scale(-1.0), r))
}

fn pixel_residual<'a>(intr: &'a Intrinsics, x: &'a [Vec3], uv: &'a [Vec2]) -> impl Fn(Vec3, &Mat3) -> Vec<f64> + 'a {
    move |c: Vec3, r: &Mat3| {
        let mut out = Vec::with_capacity(2 * x.len());
        for (i, p) in x.iter().enumerate() {
            let q = project(intr.f, intr.k1, intr.k2, intr.cx, intr.cy, r.mul_vec(p.sub(c)));
            out.push(q[0] - uv[i][0]);
            out.push(q[1] - uv[i][1]);
        }
        out
    }
}

/// Minimises the residual over C and a rotation update (Levenberg-Marquardt).
fn refine(res: &dyn Fn(Vec3, &Mat3) -> Vec<f64>, mut c: Vec3, mut r: Mat3) -> (Vec3, Mat3, f64) {
    let sq = |v: &[f64]| {
        let mut t = 0.0;
        for x in v {
            t += x * x;
        }
        t
    };
    let mut rv = res(c, &r);
    let mut cost = sq(&rv);
    let mut lambda = 1e-3;
    const H: f64 = 1e-6;
    for _ in 0..100 {
        let n = rv.len();
        let mut jac = DMatrix::<f64>::zeros(n, 6);
        for col in 0..6 {
            let (rp, rm) = if col < 3 {
                (
                    res(c, &hb_camera::matrix_from_rotvec(AXES[col].scale(H)).mul(&r)),
                    res(c, &hb_camera::matrix_from_rotvec(AXES[col].scale(-H)).mul(&r)),
                )
            } else {
                (res(c.add(AXES[col - 3].scale(H)), &r), res(c.sub(AXES[col - 3].scale(H)), &r))
            };
            for i in 0..n {
                jac[(i, col)] = (rp[i] - rm[i]) / (2.0 * H);
            }
        }
        // J^T J and J^T r, summed over the rows in order
        let mut jtj = [[0.0; 6]; 6];
        let mut g = [0.0; 6];
        for a in 0..6 {
            for b in 0..6 {
                let mut t = 0.0;
                for k in 0..n {
                    t += jac[(k, a)] * jac[(k, b)];
                }
                jtj[a][b] = t;
            }
            let mut t = 0.0;
            for k in 0..n {
                t += jac[(k, a)] * rv[k];
            }
            g[a] = t;
        }
        let mut improved = false;
        while !improved && lambda < 1e16 {
            let mut a = DMatrix::<f64>::zeros(6, 6);
            for i in 0..6 {
                for j in 0..6 {
                    a[(i, j)] = jtj[i][j];
                }
                a[(i, i)] = jtj[i][i] * (1.0 + lambda) + 1e-12;
            }
            let Some(d) = a.lu().solve(&DVector::from_column_slice(&g)) else {
                lambda *= 10.0;
                continue;
            };
            let n_r = hb_camera::matrix_from_rotvec([-d[0], -d[1], -d[2]]).mul(&r);
            let n_c = c.sub([d[3], d[4], d[5]]);
            let nr = res(n_c, &n_r);
            let nc = sq(&nr);
            if nc < cost {
                let done = cost - nc < 1e-14 * cost;
                c = n_c;
                r = n_r;
                rv = nr;
                cost = nc;
                lambda = (lambda / 3.0).max(1e-12);
                improved = true;
                if done {
                    return (c, r, cost);
                }
            } else {
                lambda *= 4.0;
            }
        }
        if !improved {
            break;
        }
    }
    (c, r, cost)
}

/// The initial C and court -> camera rotations of all keyframes.
///
/// PnP on all clicks, carried into the keyframe with the most clicks, gives C and that
/// keyframe's rotation; the other keyframes follow via their rotations relative to it
/// (panorama). Returns (C, rotations, index of the PnP keyframe).
pub fn initialize_from_clicks(
    intr: &Intrinsics,
    pano: &[Mat3],
    points: &PointObservations,
) -> Result<(Vec3, Vec<Mat3>, usize)> {
    let mut counts = vec![0usize; pano.len()];
    for &k in &points.k {
        counts[k] += 1;
    }
    let mut k0 = 0;
    for k in 0..pano.len() {
        if counts[k] > counts[k0] {
            k0 = k;
        }
    }
    if points.len() < 4 {
        bail!("weniger als 4 zugeordnete Feldpunkte ({})", points.len());
    }
    // The camera only rotates: every click is a viewing ray that the panorama rotations
    // carry into the frame of keyframe k0, so all clicks constrain the pose together.
    let rays: Vec<Vec3> = points
        .k
        .iter()
        .enumerate()
        .map(|(i, &k)| pano[k0].mul_vec(pano[k].t_mul_vec(intr.pixel_to_ray(points.uv[i]))))
        .collect();
    let (c, r0) = pnp_rays(&points.x, &rays)?;
    // R_k = R_k^P M with M = (R_k0^P)^T R_k0 (court -> panorama frame).
    let m = pano[k0].t().mul(&r0);
    let rs = pano.iter().map(|p| p.mul(&m)).collect();
    Ok((c, rs, k0))
}
