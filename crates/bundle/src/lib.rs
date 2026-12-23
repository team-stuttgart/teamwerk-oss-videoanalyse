//! The joint bundle adjustment of the rotating camera (Levenberg-Marquardt with a soft-L1
//! robust loss). Port of internal/bundle.
//!
//! Residuals:
//!
//! ```text
//! (a) feature matches between keyframes: ray of keyframe a rotated into keyframe b
//!     (R_b R_a^T) and projected; error = pixel distance. Independent of C.
//! (b) clicked court points (estimation points only): X projected with C, R_k, f, k1, k2;
//!     error = pixel distance to the click.
//! ```
//!
//! Parameters: f, k1, k2 (optional), C (only with (b)), one rotation per keyframe
//! (multiplicative axis-angle update). Without (b) ("panorama mode") the rotation of one
//! keyframe is held fixed (gauge).
//!
//! Numerics: gonum's `mat.Cholesky` (LAPACK dpotrf/dpotrs) is replaced by a plain upper
//! Cholesky factorisation and two triangular solves (same decomposition, possibly different
//! summation order); gonum's condition-number check (Condition error if cond > 1e16) is
//! reproduced with the exact 1-norm condition number instead of LAPACK's estimate.

mod pnp;

use anyhow::{Result, bail};
use hb_camera::Intrinsics;
use hb_la::{M3, Mat3, V2, V3, Vec2, Vec3};

pub use pnp::{initialize_from_clicks, pnp, pnp_rays};

/// Pixel pairs between keyframes ka[i] and kb[i].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FeatureMatches {
    pub ka: Vec<usize>,
    pub kb: Vec<usize>,
    pub pa: Vec<Vec2>,
    pub pb: Vec<Vec2>,
}

impl FeatureMatches {
    pub fn len(&self) -> usize {
        self.ka.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ka.is_empty()
    }

    /// Adds all matches of o.
    pub fn append(&mut self, o: &FeatureMatches) {
        self.ka.extend_from_slice(&o.ka);
        self.kb.extend_from_slice(&o.kb);
        self.pa.extend_from_slice(&o.pa);
        self.pb.extend_from_slice(&o.pb);
    }
}

/// Clicked court points X seen at pixel UV in keyframe K.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PointObservations {
    pub k: Vec<usize>,
    pub x: Vec<Vec3>,
    pub uv: Vec<Vec2>,
}

impl PointObservations {
    pub fn len(&self) -> usize {
        self.k.len()
    }

    pub fn is_empty(&self) -> bool {
        self.k.is_empty()
    }
}

/// Options of adjust.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Options {
    pub fix_k2: bool,
    /// keyframe whose rotation stays fixed; -1 = none (panorama mode defaults to 0)
    pub fixed_rotation: i64,
    /// soft-L1 scale in pixels (default 1.5)
    pub f_scale: f64,
    /// default 200
    pub max_iter: i64,
}

impl Default for Options {
    fn default() -> Self {
        Options { fix_k2: false, fixed_rotation: 0, f_scale: 0.0, max_iter: 0 }
    }
}

/// The options used by keyframes and solve.
pub fn default_options() -> Options {
    Options { fix_k2: false, fixed_rotation: -1, f_scale: 1.5, max_iter: 200 }
}

/// Result of adjust.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AdjustResult {
    pub intr: Intrinsics,
    /// court (or panorama) -> camera
    pub rotations: Vec<Mat3>,
    pub c: Option<Vec3>,
    pub cost: f64,
    pub success: bool,
    pub message: String,
    /// per match, px
    pub feature_residuals: Vec<f64>,
    /// per point, px
    pub point_residuals: Vec<f64>,
}

#[derive(Clone)]
struct State {
    f: f64,
    k1: f64,
    k2: f64,
    c: Vec3,
    rs: Vec<Mat3>,
}

struct Problem<'a> {
    cx: f64,
    cy: f64,
    m: &'a FeatureMatches,
    p: Option<&'a PointObservations>,
    fix_k2: bool,
    with_c: bool,
    n_intr: usize,
    c_off: usize,
    /// first parameter column of each keyframe's rotation, None if fixed
    rot_col: Vec<Option<usize>>,
    n_params: usize,
    fscale: f64,
}

pub(crate) fn project(f: f64, k1: f64, k2: f64, cx: f64, cy: f64, d: Vec3) -> Vec2 {
    let mut z = d[2];
    if z.abs() < 1e-9 {
        z = 1e-9;
    }
    let (x, y) = (d[0] / z, d[1] / z);
    let r2 = x * x + y * y;
    let s = (1.0 + k1 * r2 + k2 * r2 * r2) * f;
    [x * s + cx, y * s + cy]
}

fn ray(f: f64, k1: f64, k2: f64, cx: f64, cy: f64, uv: Vec2) -> Vec3 {
    let i = Intrinsics { f, cx, cy, k1, k2, width: 0, height: 0 };
    i.pixel_to_ray(uv)
}

const AXES: [Vec3; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

const H_ROT: f64 = 1e-6;

struct RotSteps {
    plus: [Mat3; 3],
    minus: [Mat3; 3],
}

fn rot_steps() -> &'static RotSteps {
    static S: std::sync::LazyLock<RotSteps> = std::sync::LazyLock::new(|| {
        let mut plus = [[[0.0; 3]; 3]; 3];
        let mut minus = plus;
        for c in 0..3 {
            plus[c] = hb_camera::matrix_from_rotvec(AXES[c].scale(H_ROT));
            minus[c] = hb_camera::matrix_from_rotvec(AXES[c].scale(-H_ROT));
        }
        RotSteps { plus, minus }
    });
    &S
}

/// The Jacobian of two residual rows restricted to at most 4 parameter blocks.
#[derive(Clone, Copy)]
struct RowBlock {
    cols: [usize; 12],
    vals: [[f64; 12]; 2],
    n: usize,
}

impl RowBlock {
    fn new() -> Self {
        RowBlock { cols: [0; 12], vals: [[0.0; 12]; 2], n: 0 }
    }

    fn add(&mut self, col0: usize, d: &[[f64; 3]; 2], k: usize) {
        for c in 0..k {
            self.cols[self.n] = col0 + c;
            self.vals[0][self.n] = d[0][c];
            self.vals[1][self.n] = d[1][c];
            self.n += 1;
        }
    }
}

impl Problem<'_> {
    fn n_points(&self) -> usize {
        self.p.map_or(0, |p| p.len())
    }

    /// Residual of a match for given intrinsics and the two rotations.
    #[allow(clippy::too_many_arguments)]
    fn match_res(&self, f: f64, k1: f64, k2: f64, a: Vec3, ra: &Mat3, rb: &Mat3, pb: Vec2) -> Vec2 {
        project(f, k1, k2, self.cx, self.cy, rb.mul_vec(ra.t_mul_vec(a))).sub(pb)
    }

    #[allow(clippy::too_many_arguments)]
    fn point_res(&self, f: f64, k1: f64, k2: f64, c: Vec3, r: &Mat3, x: Vec3, uv: Vec2) -> Vec2 {
        project(f, k1, k2, self.cx, self.cy, r.mul_vec(x.sub(c))).sub(uv)
    }

    /// All residuals (2 per match, then 2 per point).
    fn residuals(&self, s: &State) -> Vec<f64> {
        let mut out = Vec::with_capacity(2 * (self.m.len() + self.n_points()));
        for i in 0..self.m.len() {
            let a = ray(s.f, s.k1, s.k2, self.cx, self.cy, self.m.pa[i]);
            let r = self.match_res(s.f, s.k1, s.k2, a, &s.rs[self.m.ka[i]], &s.rs[self.m.kb[i]], self.m.pb[i]);
            out.push(r[0]);
            out.push(r[1]);
        }
        if let Some(p) = self.p {
            for j in 0..p.len() {
                let r = self.point_res(s.f, s.k1, s.k2, s.c, &s.rs[p.k[j]], p.x[j], p.uv[j]);
                out.push(r[0]);
                out.push(r[1]);
            }
        }
        out
    }

    fn cost(&self, r: &[f64]) -> f64 {
        let c2 = self.fscale * self.fscale;
        let mut t = 0.0;
        for &v in r {
            t += 2.0 * ((1.0 + v * v / c2).sqrt() - 1.0);
        }
        0.5 * c2 * t
    }

    /// Per-residual-pair blocks by central differences.
    fn jacobian(&self, s: &State) -> Vec<RowBlock> {
        let rot = rot_steps();
        let (nm, np) = (self.m.len(), self.n_points());
        let mut jac = vec![RowBlock::new(); nm + np];
        let hf = 1e-6 * s.f;
        const HK: f64 = 1e-7;
        let steps = [hf, HK, HK];
        let intr_at = |c: usize, sign: f64| -> (f64, f64, f64) {
            let (mut f, mut k1, mut k2) = (s.f, s.k1, s.k2);
            match c {
                0 => f += sign * steps[0],
                1 => k1 += sign * steps[1],
                2 => k2 += sign * steps[2],
                _ => {}
            }
            (f, k1, k2)
        };
        for i in 0..nm {
            let (ka, kb) = (self.m.ka[i], self.m.kb[i]);
            let (ra, rb) = (&s.rs[ka], &s.rs[kb]);
            let (pa, pb) = (self.m.pa[i], self.m.pb[i]);
            let blk = &mut jac[i];
            let mut d = [[0.0; 3]; 2];
            for c in 0..self.n_intr {
                let (f, k1, k2) = intr_at(c, 1.0);
                let rp = self.match_res(f, k1, k2, ray(f, k1, k2, self.cx, self.cy, pa), ra, rb, pb);
                let (f, k1, k2) = intr_at(c, -1.0);
                let rm = self.match_res(f, k1, k2, ray(f, k1, k2, self.cx, self.cy, pa), ra, rb, pb);
                d[0][c] = (rp[0] - rm[0]) / (2.0 * steps[c]);
                d[1][c] = (rp[1] - rm[1]) / (2.0 * steps[c]);
            }
            blk.add(0, &d, self.n_intr);
            let a = ray(s.f, s.k1, s.k2, self.cx, self.cy, pa);
            if let Some(col) = self.rot_col[ka] {
                for c in 0..3 {
                    let rp = self.match_res(s.f, s.k1, s.k2, a, &rot.plus[c].mul(ra), rb, pb);
                    let rm = self.match_res(s.f, s.k1, s.k2, a, &rot.minus[c].mul(ra), rb, pb);
                    d[0][c] = (rp[0] - rm[0]) / (2.0 * H_ROT);
                    d[1][c] = (rp[1] - rm[1]) / (2.0 * H_ROT);
                }
                blk.add(col, &d, 3);
            }
            if let Some(col) = self.rot_col[kb] {
                for c in 0..3 {
                    let rp = self.match_res(s.f, s.k1, s.k2, a, ra, &rot.plus[c].mul(rb), pb);
                    let rm = self.match_res(s.f, s.k1, s.k2, a, ra, &rot.minus[c].mul(rb), pb);
                    d[0][c] = (rp[0] - rm[0]) / (2.0 * H_ROT);
                    d[1][c] = (rp[1] - rm[1]) / (2.0 * H_ROT);
                }
                blk.add(col, &d, 3);
            }
        }
        const HC: f64 = 1e-6;
        if let Some(p) = self.p {
            for j in 0..np {
                let k = p.k[j];
                let (r, x, uv) = (&s.rs[k], p.x[j], p.uv[j]);
                let blk = &mut jac[nm + j];
                let mut d = [[0.0; 3]; 2];
                for c in 0..self.n_intr {
                    let (f, k1, k2) = intr_at(c, 1.0);
                    let rp = self.point_res(f, k1, k2, s.c, r, x, uv);
                    let (f, k1, k2) = intr_at(c, -1.0);
                    let rm = self.point_res(f, k1, k2, s.c, r, x, uv);
                    d[0][c] = (rp[0] - rm[0]) / (2.0 * steps[c]);
                    d[1][c] = (rp[1] - rm[1]) / (2.0 * steps[c]);
                }
                blk.add(0, &d, self.n_intr);
                for c in 0..3 {
                    let rp = self.point_res(s.f, s.k1, s.k2, s.c.add(AXES[c].scale(HC)), r, x, uv);
                    let rm = self.point_res(s.f, s.k1, s.k2, s.c.sub(AXES[c].scale(HC)), r, x, uv);
                    d[0][c] = (rp[0] - rm[0]) / (2.0 * HC);
                    d[1][c] = (rp[1] - rm[1]) / (2.0 * HC);
                }
                blk.add(self.c_off, &d, 3);
                if let Some(col) = self.rot_col[k] {
                    for c in 0..3 {
                        let rp = self.point_res(s.f, s.k1, s.k2, s.c, &rot.plus[c].mul(r), x, uv);
                        let rm = self.point_res(s.f, s.k1, s.k2, s.c, &rot.minus[c].mul(r), x, uv);
                        d[0][c] = (rp[0] - rm[0]) / (2.0 * H_ROT);
                        d[1][c] = (rp[1] - rm[1]) / (2.0 * H_ROT);
                    }
                    blk.add(col, &d, 3);
                }
            }
        }
        jac
    }

    fn apply(&self, s: &State, delta: &[f64]) -> State {
        let mut n = State { f: s.f + delta[0], k1: s.k1 + delta[1], k2: s.k2, c: s.c, rs: Vec::with_capacity(s.rs.len()) };
        if !self.fix_k2 {
            n.k2 = s.k2 + delta[2];
        }
        if self.with_c {
            n.c = s.c.add([delta[self.c_off], delta[self.c_off + 1], delta[self.c_off + 2]]);
        }
        for (k, r) in s.rs.iter().enumerate() {
            match self.rot_col[k] {
                Some(c) => n.rs.push(hb_camera::matrix_from_rotvec([delta[c], delta[c + 1], delta[c + 2]]).mul(r)),
                None => n.rs.push(*r),
            }
        }
        n
    }
}

/// gonum's `mat.ConditionTolerance`.
pub(crate) const CONDITION_TOLERANCE: f64 = 1e16;

/// Outcome of a linear solve with gonum's error semantics.
pub(crate) enum Solved {
    /// factorisation failed (gonum: Factorize returns false / singular LU)
    Failed,
    /// solved, but the condition number exceeds CONDITION_TOLERANCE (gonum: Condition error)
    IllConditioned,
    Ok(Vec<f64>),
}

/// 1-norm (maximum absolute column sum) of a row-major n x n matrix.
pub(crate) fn norm1(a: &[f64], n: usize) -> f64 {
    let mut best: f64 = 0.0;
    for j in 0..n {
        let mut s = 0.0;
        for i in 0..n {
            s += a[i * n + j].abs();
        }
        if s > best || s.is_nan() {
            best = s;
        }
    }
    best
}

fn chol_factor(a: &[f64], n: usize) -> Option<Vec<f64>> {
    // U overwrites the upper triangle (dpotf2, upper)
    let mut u = a.to_vec();
    for j in 0..n {
        let mut ajj = u[j * n + j];
        for k in 0..j {
            ajj -= u[k * n + j] * u[k * n + j];
        }
        if ajj <= 0.0 || ajj.is_nan() {
            return None;
        }
        let ajj = ajj.sqrt();
        u[j * n + j] = ajj;
        for i in j + 1..n {
            let mut v = u[j * n + i];
            for k in 0..j {
                v -= u[k * n + j] * u[k * n + i];
            }
            u[j * n + i] = v / ajj;
        }
    }
    Some(u)
}

fn chol_solve(u: &[f64], n: usize, b: &[f64]) -> Vec<f64> {
    // U^T y = b
    let mut x = b.to_vec();
    for i in 0..n {
        let mut v = x[i];
        for k in 0..i {
            v -= u[k * n + i] * x[k];
        }
        x[i] = v / u[i * n + i];
    }
    // U x = y
    for i in (0..n).rev() {
        let mut v = x[i];
        for k in i + 1..n {
            v -= u[i * n + k] * x[k];
        }
        x[i] = v / u[i * n + i];
    }
    x
}

/// Factorises the symmetric matrix a (row-major n x n) as U^T U and solves a x = b, with
/// the semantics of gonum's `Cholesky.Factorize` + `SolveVecTo`: Failed if a is not
/// positive definite, IllConditioned if cond_1(a) > 1e16. gonum estimates the condition
/// number (LAPACK dpocon); here it is computed exactly from the inverse, which can differ
/// from the estimate by a small factor (matters only for matrices right at the threshold).
pub(crate) fn cholesky_solve(a: &[f64], n: usize, b: &[f64]) -> Solved {
    let anorm = norm1(a, n);
    let Some(u) = chol_factor(a, n) else {
        return Solved::Failed;
    };
    let x = chol_solve(&u, n, b);
    let mut inv = vec![0.0; n * n];
    let mut e = vec![0.0; n];
    for j in 0..n {
        e.iter_mut().for_each(|v| *v = 0.0);
        e[j] = 1.0;
        let col = chol_solve(&u, n, &e);
        for i in 0..n {
            inv[i * n + j] = col[i];
        }
    }
    let cond = anorm * norm1(&inv, n);
    if cond > CONDITION_TOLERANCE {
        return Solved::IllConditioned;
    }
    Solved::Ok(x)
}

/// Refines f, k1, k2 (, C) and the keyframe rotations.
///
/// Panorama mode: pass points = None (fixed_rotation defaults to 0).
/// Joint mode: pass points and an initial C.
pub fn adjust(
    intr: &Intrinsics,
    rotations: &[Mat3],
    matches: &FeatureMatches,
    points: Option<&PointObservations>,
    c: Option<Vec3>,
    mut opt: Options,
) -> Result<AdjustResult> {
    if opt.f_scale == 0.0 {
        opt.f_scale = 1.5;
    }
    if opt.max_iter == 0 {
        opt.max_iter = 200;
    }
    let with_c = points.is_some_and(|p| p.len() > 0);
    if with_c && c.is_none() {
        bail!("joint mode needs an initial camera centre C");
    }
    if !with_c && opt.fixed_rotation < 0 {
        opt.fixed_rotation = 0;
    }
    let mut pr = Problem {
        cx: intr.cx,
        cy: intr.cy,
        m: matches,
        p: if with_c { points } else { None },
        fix_k2: opt.fix_k2,
        with_c,
        n_intr: if opt.fix_k2 { 2 } else { 3 },
        c_off: 0,
        rot_col: vec![None; rotations.len()],
        n_params: 0,
        fscale: opt.f_scale,
    };
    let mut col = pr.n_intr;
    if with_c {
        pr.c_off = col;
        col += 3;
    }
    for k in 0..rotations.len() {
        if k as i64 == opt.fixed_rotation {
            continue;
        }
        pr.rot_col[k] = Some(col);
        col += 3;
    }
    pr.n_params = col;

    let mut s = State { f: intr.f, k1: intr.k1, k2: intr.k2, c: c.unwrap_or([0.0; 3]), rs: rotations.to_vec() };
    if !with_c {
        s.c = [0.0; 3];
    }
    let mut r = pr.residuals(&s);
    let mut cost = pr.cost(&r);
    let mut lambda = 1e-3;
    let (mut success, mut msg) = (false, "maximum number of iterations reached".to_string());
    let np = pr.n_params;
    for it in 1..=opt.max_iter {
        let jac = pr.jacobian(&s);
        let mut h = vec![0.0; np * np];
        let mut g = vec![0.0; np];
        let c2 = opt.f_scale * opt.f_scale;
        for (i, b) in jac.iter().enumerate() {
            for row in 0..2 {
                let rv = r[2 * i + row];
                let w = 1.0 / (1.0 + rv * rv / c2).sqrt(); // IRLS weight of the soft-L1 loss
                for a in 0..b.n {
                    let (ca, va) = (b.cols[a], b.vals[row][a] * w);
                    g[ca] += va * rv;
                    for bb in 0..b.n {
                        h[ca * np + b.cols[bb]] += va * b.vals[row][bb];
                    }
                }
            }
        }
        let mut improved = false;
        while !improved {
            let mut a = vec![0.0; np * np];
            for i in 0..np {
                for j in i..np {
                    a[i * np + j] = h[i * np + j];
                    a[j * np + i] = h[i * np + j];
                }
                a[i * np + i] = h[i * np + i] * (1.0 + lambda) + 1e-12;
            }
            let rhs: Vec<f64> = g.iter().map(|v| -v).collect();
            let delta = match cholesky_solve(&a, np, &rhs) {
                Solved::Ok(d) => d,
                Solved::Failed => {
                    lambda *= 10.0;
                    if lambda > 1e16 {
                        break;
                    }
                    continue;
                }
                Solved::IllConditioned => {
                    // gonum returns a Condition error from SolveVecTo: retry without the
                    // lambda limit (as in Go)
                    lambda *= 10.0;
                    continue;
                }
            };
            let ns = pr.apply(&s, &delta);
            let nr = pr.residuals(&ns);
            let nc = pr.cost(&nr);
            if nc < cost {
                let dc = cost - nc;
                s = ns;
                r = nr;
                cost = nc;
                lambda = (lambda / 3.0).max(1e-12);
                improved = true;
                let mut step_norm = 0.0;
                for v in &delta {
                    step_norm += v * v;
                }
                if dc < 1e-12 * cost || f64::sqrt(step_norm) < 1e-12 {
                    success = true;
                    msg = format!("converged after {it} iterations");
                }
            } else {
                lambda *= 4.0;
                if lambda > 1e16 {
                    break;
                }
            }
        }
        if !improved {
            success = true;
            msg = format!("converged after {it} iterations (no further improvement)");
        }
        if success {
            break;
        }
    }

    let mut res = AdjustResult {
        intr: *intr,
        rotations: s.rs.clone(),
        cost,
        success,
        message: msg,
        ..Default::default()
    };
    res.intr.f = s.f;
    res.intr.k1 = s.k1;
    res.intr.k2 = s.k2;
    if with_c {
        res.c = Some(s.c);
    }
    let nm = matches.len();
    for i in 0..nm {
        res.feature_residuals.push(r[2 * i].hypot(r[2 * i + 1]));
    }
    for j in 0..pr.n_points() {
        res.point_residuals.push(r[2 * (nm + j)].hypot(r[2 * (nm + j) + 1]));
    }
    Ok(res)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cholesky_solves_spd_system() {
        let a = [4.0, 2.0, 0.6, 2.0, 5.0, 1.0, 0.6, 1.0, 3.0];
        let Solved::Ok(x) = cholesky_solve(&a, 3, &[1.0, 2.0, 3.0]) else { panic!() };
        for i in 0..3 {
            let bi: f64 = (0..3).map(|j| a[i * 3 + j] * x[j]).sum();
            assert!((bi - [1.0, 2.0, 3.0][i]).abs() < 1e-12);
        }
        assert!(matches!(cholesky_solve(&[1.0, 2.0, 2.0, 1.0], 2, &[1.0, 1.0]), Solved::Failed));
        assert!(matches!(cholesky_solve(&[1.0, 0.0, 0.0, 1e-17], 2, &[1.0, 1.0]), Solved::IllConditioned));
    }
}
