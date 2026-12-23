use super::*;
use hb_la::Mat3;
use hb_mathrand::Rand;

/// Minimal copy of internal/camera and internal/synth for the tests (hb_camera / hb_synth
/// are ported separately; the formulas are identical).
mod cam {
    use hb_la::{M3, Mat3, V2, V3, Vec2, Vec3};

    #[derive(Clone, Copy)]
    pub struct Intr {
        pub f: f64,
        pub cx: f64,
        pub cy: f64,
        pub k1: f64,
        pub k2: f64,
    }

    pub fn intr() -> Intr {
        Intr { f: 900.0, cx: 640.0, cy: 360.0, k1: -0.12, k2: 0.03 }
    }

    pub const TRUE_C: Vec3 = [1.5, -17.0, 6.0];

    impl Intr {
        fn max_radius(&self) -> f64 {
            let mut best = f64::INFINITY;
            let mut try_ = |s: f64| {
                if s > 0.0 {
                    best = best.min(s.sqrt());
                }
            };
            let (a, b) = (5.0 * self.k2, 3.0 * self.k1);
            if a != 0.0 {
                let disc = b * b - 4.0 * a;
                if disc >= 0.0 {
                    let q = disc.sqrt();
                    try_((-b + q) / (2.0 * a));
                    try_((-b - q) / (2.0 * a));
                }
            } else if b != 0.0 {
                try_(-1.0 / b);
            }
            best
        }
        fn distort(&self, xn: Vec2) -> Vec2 {
            let r2 = xn[0] * xn[0] + xn[1] * xn[1];
            xn.scale(1.0 + self.k1 * r2 + self.k2 * r2 * r2)
        }
        fn undistort(&self, xd: Vec2) -> Vec2 {
            let mut xn = xd;
            for _ in 0..30 {
                let r2 = xn[0] * xn[0] + xn[1] * xn[1];
                xn = xd.scale(1.0 / (1.0 + self.k1 * r2 + self.k2 * r2 * r2));
            }
            xn
        }
        fn ray_to_pixel(&self, d: Vec3) -> Option<Vec2> {
            let ok = d[2] > 1e-9;
            let z = if ok { d[2] } else { 1.0 };
            let xn = [d[0] / z, d[1] / z];
            let ok = ok && xn.norm() < self.max_radius();
            let dd = self.distort(xn);
            ok.then_some([dd[0] * self.f + self.cx, dd[1] * self.f + self.cy])
        }
        fn pixel_to_ray(&self, uv: Vec2) -> Vec3 {
            let xn = self.undistort([(uv[0] - self.cx) / self.f, (uv[1] - self.cy) / self.f]);
            [xn[0], xn[1], 1.0].normalized()
        }
    }

    pub fn project(i: &Intr, c: Vec3, r: &Mat3, x: Vec3) -> Option<Vec2> {
        i.ray_to_pixel(r.mul_vec(x.sub(c)))
    }

    pub fn pixel_to_world_ray(i: &Intr, r: &Mat3, uv: Vec2) -> Vec3 {
        r.t_mul_vec(i.pixel_to_ray(uv))
    }

    fn rad(d: f64) -> f64 {
        d * std::f64::consts::PI / 180.0
    }

    fn matrix_from_pan_tilt_roll(pan: f64, tilt: f64, roll: f64) -> Mat3 {
        let (p, t, r) = (rad(pan), rad(tilt), rad(roll));
        let fwd = [p.sin() * t.cos(), p.cos() * t.cos(), t.sin()];
        let h = [p.cos(), -p.sin(), 0.0];
        let right = h.scale(r.cos()).add(fwd.cross(h).scale(r.sin()));
        let down = fwd.cross(right);
        [right, down, fwd]
    }

    pub fn look_at(c: Vec3, target: Vec3, roll: f64) -> Mat3 {
        let d = target.sub(c);
        let pan = d[0].atan2(d[1]) * 180.0 / std::f64::consts::PI;
        let tilt = d[2].atan2(d[0].hypot(d[1])) * 180.0 / std::f64::consts::PI;
        matrix_from_pan_tilt_roll(pan, tilt, roll)
    }
}

type Proj = Box<dyn Fn(i64, Vec3) -> Option<Vec2>>;

/// throw simulates a throw seen by the synthetic camera (fixed orientation) and returns
/// observations with pixel noise.
fn throw(p0: Vec3, v0: Vec3, n: usize, noise: f64) -> (Vec<Obs>, Proj, Vec3) {
    let intr = cam::intr();
    let c = cam::TRUE_C;
    let r: Mat3 = cam::look_at(c, [p0[0] + v0[0] * 0.3, p0[1], 1.0], 0.0);
    let proj: Proj = Box::new(move |_, x| cam::project(&intr, c, &r, x));
    let truth = FitResult { p0, v0, ..Default::default() };
    let mut rng = Rand::new(3);
    let mut obs = Vec::new();
    for i in 0..n {
        let t = i as f64 / 30.0;
        // Go ignores ok here (the zero pixel when not visible)
        let uv = proj(i as i64, truth.at(t)).unwrap_or([0.0, 0.0]);
        let uv = [uv[0] + rng.norm_float64() * noise, uv[1] + rng.norm_float64() * noise];
        obs.push(Obs { t, frame: i as i64, u: uv[0], v: uv[1], ray: cam::pixel_to_world_ray(&intr, &r, uv) });
    }
    (obs, proj, c)
}

#[test]
fn throw_across_camera() {
    // Throw from the 9 m line towards the right goal: 80 km/h, slightly downwards.
    let (p0, v0) = ([10.0, 2.0, 2.0], [21.0, -2.5, 1.0]);
    let (obs, proj, c) = throw(p0, v0, 14, 1.0);
    // The thrower's floor position is known from the tracks (±0.5 m, release height ±0.5 m).
    let prior = [Prior { t: 0.0, x: [p0[0] + 0.3, p0[1] - 0.3, 1.8], sigma: 0.5, plane_x: None }];
    let r = fit(c, &obs, &prior, &proj, default_config());
    assert!(r.determined, "not determined: {} (rms {:.2}, depth {:.2})", r.reason, r.rms_px, r.depth_std_m);
    let want = v0.norm() * 3.6;
    assert!((r.speed_kmh(0.0) - want).abs() / want <= 0.05, "speed {:.1} km/h, want {want:.1} ±5%", r.speed_kmh(0.0));
    let end = FitResult { p0, v0, ..Default::default() }.at(obs[obs.len() - 1].t);
    // The prior is off by ~0.5 m; the end point may inherit that.
    let d = r.at(obs[obs.len() - 1].t).sub(end).norm();
    assert!(d <= 0.6, "end point off by {d:.2} m");
}

#[test]
fn too_few_points() {
    let (obs, proj, c) = throw([0.0, 0.0, 2.0], [10.0, 0.0, 2.0], 3, 1.0);
    assert!(!fit(c, &obs, &[], &proj, default_config()).determined, "3 points must be undetermined");
}

#[test]
fn throw_towards_camera_undetermined() {
    // Ball flies straight at the camera (along the viewing ray), short and slow.
    let c = cam::TRUE_C;
    let p0 = [1.5, 0.0, 2.0];
    let dir = c.sub(p0).normalized();
    let (obs, proj, c) = throw(p0, dir.scale(6.0), 6, 2.0);
    let r = fit(c, &obs, &[], &proj, default_config());
    assert!(!r.determined, "throw along the viewing ray should be undetermined (depth std {:.2} m)", r.depth_std_m);
}

#[derive(serde::Deserialize)]
struct GCase {
    obs: Vec<(f64, [f64; 3], f64, f64, i64)>,
    priors: Vec<(f64, [f64; 3], f64, Option<f64>)>,
    look: [f64; 3],
    result: GResult,
}

#[derive(serde::Deserialize, serde::Serialize)]
struct GResult {
    p0: [f64; 3],
    v0: [f64; 3],
    t0: f64,
    rms_px: f64,
    depth_std_m: f64,
    determined: bool,
    reason: String,
}

/// Golden cross-check: the observations of three synthetic throws (Go camera model, Go
/// math/rand noise) and the Go fit results, dumped into testdata/ballistics_go.json by a
/// throwaway Go test. The Rust fit on the same observations must agree (CLOSE expected:
/// gonum's LAPACK vs the dense module, FMA on arm64).
#[test]
fn golden_synthetic() {
    let Some(go) = hb_testutil::golden(env!("CARGO_MANIFEST_DIR"), "ballistics_go.json") else {
        eprintln!("golden missing, skipped");
        return;
    };
    let cases: Vec<GCase> = serde_json::from_str(&go).unwrap();
    let intr = cam::intr();
    let c = cam::TRUE_C;
    let mut go_out = Vec::new();
    let mut rust_out = Vec::new();
    for cs in &cases {
        let r: Mat3 = cam::look_at(c, cs.look, 0.0);
        let proj = move |_: i64, x: Vec3| cam::project(&intr, c, &r, x);
        let obs: Vec<Obs> = cs.obs.iter().map(|&(t, ray, u, v, frame)| Obs { t, ray, u, v, frame }).collect();
        let priors: Vec<Prior> = cs.priors.iter().map(|&(t, x, sigma, plane_x)| Prior { t, x, sigma, plane_x }).collect();
        let res = fit(c, &obs, &priors, proj, default_config());
        rust_out.push(GResult {
            p0: res.p0,
            v0: res.v0,
            t0: res.t0,
            rms_px: res.rms_px,
            depth_std_m: res.depth_std_m,
            determined: res.determined,
            reason: res.reason,
        });
        go_out.push(&cs.result);
    }
    let g = String::from_utf8(hb_gocompat::json_marshal_indent(&go_out, " ").unwrap()).unwrap();
    let r = String::from_utf8(hb_gocompat::json_marshal_indent(&rust_out, " ").unwrap()).unwrap();
    // Gauss-Newton stops on a relative cost change of 1e-9: allow 1e-6 relative here
    let v = hb_testutil::compare_json(&g, &r, 1e-6);
    eprintln!("golden ballistics: {v:?}");
    assert!(!matches!(v, hb_testutil::Verdict::Diff(_)), "{v:?}\ngo {g}\nrust {r}");
}
