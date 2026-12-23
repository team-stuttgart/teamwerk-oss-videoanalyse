//! Estimates the 3D flight of the ball from one fixed camera: a parabola
//! p(t) = p0 + v0 t + g t²/2 with known gravity. Because g is known, the depth along the
//! viewing rays is observable even with a single camera. No OpenCV.
//! Port of internal/ballistics (gonum/mat replaced by the small `dense` module).

pub mod dense;

use dense::Dense;
use hb_la::{V3, Vec2, Vec3};

/// G is gravity (m/s²), pointing down (-z).
pub const G: f64 = 9.81;

/// Obs is one ball position: time, viewing ray from the camera centre (world, unit) and
/// the pixel it was seen at.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Obs {
    pub t: f64,
    pub ray: Vec3,
    pub u: f64,
    pub v: f64,
    pub frame: i64,
}

/// Prior is a soft constraint: the ball passes x at time t (sigma in metres), or, with
/// plane_x set, crosses the plane x = plane_x at (y, z) = (x[1], x[2]) at any time.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Prior {
    pub t: f64,
    pub x: Vec3,
    pub sigma: f64,
    pub plane_x: Option<f64>,
}

/// Result of a fit.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FitResult {
    /// at time t0 (first observation)
    pub p0: Vec3,
    pub v0: Vec3,
    pub t0: f64,
    /// mean image error (pixels)
    pub rms_px: f64,
    /// largest position uncertainty along a viewing ray (m)
    pub depth_std_m: f64,
    pub determined: bool,
    pub reason: String,
}

impl FitResult {
    /// At is the position at time t.
    pub fn at(&self, t: f64) -> Vec3 {
        let dt = t - self.t0;
        self.p0.add(self.v0.scale(dt)).add([0.0, 0.0, -G * dt * dt / 2.0])
    }

    /// SpeedKMH is the speed at time t in km/h.
    pub fn speed_kmh(&self, t: f64) -> f64 {
        let dt = t - self.t0;
        self.v0.add([0.0, 0.0, -G * dt]).norm() * 3.6
    }
}

/// Config of the fit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Config {
    pub min_obs: usize,
    pub max_rms_px: f64,
    pub max_depth_std: f64,
    pub pixel_sigma: f64,
}

impl Default for Config {
    fn default() -> Self {
        Config { min_obs: 5, max_rms_px: 4.0, max_depth_std: 1.0, pixel_sigma: 2.0 }
    }
}

pub fn default_config() -> Config {
    Config::default()
}

/// Fit estimates the trajectory: linear least squares on the ray constraints for a start
/// value, then Gauss-Newton on the pixel error (plus priors). `proj` maps a world point
/// to a pixel for a frame.
pub fn fit(c: Vec3, obs: &[Obs], priors: &[Prior], proj: impl Fn(i64, Vec3) -> Option<Vec2>, cfg: Config) -> FitResult {
    if obs.len() < cfg.min_obs {
        return FitResult { reason: "zu wenige Ballpositionen".into(), ..Default::default() };
    }
    let t0 = obs[0].t;
    let Some(x) = linear_init(c, obs, priors, t0) else {
        return FitResult { t0, reason: "nicht lösbar".into(), ..Default::default() };
    };
    let res = |p: &[f64]| -> Vec<f64> {
        let r = FitResult { p0: [p[0], p[1], p[2]], v0: [p[3], p[4], p[5]], t0, ..Default::default() };
        let mut out = Vec::new();
        for o in obs {
            match proj(o.frame, r.at(o.t)) {
                None => {
                    out.push(50.0);
                    out.push(50.0);
                }
                Some(uv) => {
                    out.push((uv[0] - o.u) / cfg.pixel_sigma);
                    out.push((uv[1] - o.v) / cfg.pixel_sigma);
                }
            }
        }
        for pr in priors {
            out.extend(prior_res(&r, pr));
        }
        out
    };
    let (x, j) = gauss_newton(&res, x, 30);
    let mut r = FitResult { p0: [x[0], x[1], x[2]], v0: [x[3], x[4], x[5]], t0, ..Default::default() };
    // Pixel RMS without priors.
    let mut s = 0.0;
    for o in obs {
        match proj(o.frame, r.at(o.t)) {
            None => s += 1e4,
            Some(uv) => s += (uv[0] - o.u) * (uv[0] - o.u) + (uv[1] - o.v) * (uv[1] - o.v),
        }
    }
    r.rms_px = (s / obs.len() as f64).sqrt();
    // Covariance (J'J)^-1 of the parameters; propagate to positions along the rays.
    let jtj = j.t_mul_self();
    let Ok((cov, _)) = dense::inverse(&jtj) else {
        r.reason = "Bahn nicht bestimmbar (singulär)".into();
        return r;
    };
    let mut worst: f64 = 0.0;
    for o in obs {
        let dt = o.t - t0;
        // d position / d params = [I, dt I]; variance along the ray.
        let mut v = 0.0;
        for a in 0..3 {
            for b in 0..3 {
                let c = cov.at(a, b) + dt * (cov.at(a, 3 + b) + cov.at(3 + a, b)) + dt * dt * cov.at(3 + a, 3 + b);
                v += o.ray[a] * c * o.ray[b];
            }
        }
        worst = worst.max(v.max(0.0).sqrt());
    }
    r.depth_std_m = worst;
    if r.rms_px > cfg.max_rms_px {
        r.reason = "Bildfehler zu groß".into();
    } else if r.depth_std_m > cfg.max_depth_std {
        r.reason = "Tiefe entlang des Sichtstrahls unbestimmt".into();
    } else if r.at(obs[obs.len() - 1].t)[2] < -0.5 || r.p0[2] < -0.5 {
        r.reason = "Bahn unter dem Boden".into();
    } else {
        r.determined = true;
    }
    r
}

fn prior_res(r: &FitResult, pr: &Prior) -> Vec<f64> {
    if let Some(plane_x) = pr.plane_x {
        // Time when the parabola crosses x = PlaneX.
        if r.v0[0].abs() < 1e-6 {
            return vec![10.0, 10.0];
        }
        let t = r.t0 + (plane_x - r.p0[0]) / r.v0[0];
        let p = r.at(t);
        return vec![(p[1] - pr.x[1]) / pr.sigma, (p[2] - pr.x[2]) / pr.sigma];
    }
    let p = r.at(pr.t);
    vec![(p[0] - pr.x[0]) / pr.sigma, (p[1] - pr.x[1]) / pr.sigma, (p[2] - pr.x[2]) / pr.sigma]
}

/// linear_init solves (p0 + v0 dt + g dt²/2 - C) × d = 0 for all rays in least squares.
fn linear_init(c: Vec3, obs: &[Obs], priors: &[Prior], t0: f64) -> Option<Vec<f64>> {
    let mut rows: Vec<[f64; 6]> = Vec::new();
    let mut rhs = Vec::new();
    for o in obs {
        let dt = o.t - t0;
        let d = o.ray;
        // cross(q, d) for q = p0 + v0 dt + c, c = g-term - C.
        let cv: Vec3 = [-c[0], -c[1], -G * dt * dt / 2.0 - c[2]];
        // cross(a, d) = [a1 d2 - a2 d1, a2 d0 - a0 d2, a0 d1 - a1 d0]
        let cx = [[0.0, d[2], -d[1]], [-d[2], 0.0, d[0]], [d[1], -d[0], 0.0]];
        let cc = cv.cross(d);
        for i in 0..3 {
            let mut row = [0.0; 6];
            for j in 0..3 {
                row[j] = cx[i][j];
                row[3 + j] = cx[i][j] * dt;
            }
            rows.push(row);
            rhs.push(-cc[i]);
        }
    }
    for pr in priors {
        if pr.plane_x.is_some() {
            continue;
        }
        let dt = pr.t - t0;
        let w = 0.3 / pr.sigma; // weak relative to rays (which are in metres-ish units)
        for i in 0..3 {
            let mut row = [0.0; 6];
            row[i] = w;
            row[3 + i] = w * dt;
            rows.push(row);
            let g = if i == 2 { -G * dt * dt / 2.0 } else { 0.0 };
            rhs.push(w * (pr.x[i] - g));
        }
    }
    let mut a = Dense::zeros(rows.len(), 6);
    for (i, r) in rows.iter().enumerate() {
        a.data[i * 6..i * 6 + 6].copy_from_slice(r);
    }
    let x = match rows.len() {
        n if n == 6 => dense::solve_square(&a, &rhs),
        n if n > 6 => dense::solve_least_squares(&a, &rhs),
        // gonum solves underdetermined systems with LQ (minimum norm); cannot happen
        // here with at least MinObs (>= 2) rays
        _ => Err(()),
    };
    x.ok()
}

/// gauss_newton minimises |res(x)|² with damping; returns x and the Jacobian at x.
fn gauss_newton(res: &dyn Fn(&[f64]) -> Vec<f64>, mut x: Vec<f64>, iters: usize) -> (Vec<f64>, Dense) {
    let n = x.len();
    let mut lambda: f64 = 1e-3;
    let cost = |r: &[f64]| -> f64 { r.iter().map(|v| v * v).sum::<f64>() };
    let jac = |x: &[f64], r0: &[f64]| -> Dense {
        let mut j = Dense::zeros(r0.len(), n);
        for jj in 0..n {
            let h = 1e-5 * x[jj].abs().max(1.0);
            let mut xp = x.to_vec();
            xp[jj] += h;
            let rp = res(&xp);
            for i in 0..r0.len() {
                j.set(i, jj, (rp[i] - r0[i]) / h);
            }
        }
        j
    };
    let mut r = res(&x);
    let mut c = cost(&r);
    let mut j = jac(&x, &r);
    for _ in 0..iters {
        let mut jtj = j.t_mul_self();
        for i in 0..n {
            let v = jtj.at(i, i) * (1.0 + lambda);
            jtj.set(i, i, v);
        }
        let g = j.t_mul_vec(&r);
        let Ok(step) = dense::solve_square(&jtj, &g) else { break };
        let xn: Vec<f64> = (0..n).map(|i| x[i] - step[i]).collect();
        let rn = res(&xn);
        let cn = cost(&rn);
        if cn < c {
            let done = c - cn < 1e-9 * c;
            x = xn;
            r = rn;
            c = cn;
            j = jac(&x, &r);
            lambda = (lambda / 10.0).max(1e-9);
            if done {
                break;
            }
        } else {
            lambda *= 10.0;
            if lambda > 1e8 {
                break;
            }
        }
    }
    (x, j)
}

#[cfg(test)]
mod tests;
