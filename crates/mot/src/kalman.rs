/// kalman is a constant-velocity filter for (x, y) with independent axes; state per axis
/// is (position, velocity) with a 2x2 covariance.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Kalman {
    pub(crate) t: f64,
    /// per axis: pos, vel
    pub(crate) s: [[f64; 2]; 2],
    /// per axis covariance
    pub(crate) p: [[[f64; 2]; 2]; 2],
    pub(crate) init: bool,
}

impl Kalman {
    pub(crate) fn new(x: f64, y: f64, sigma: f64, t: f64) -> Kalman {
        let mut k = Kalman {
            t,
            init: true,
            ..Default::default()
        };
        k.s[0] = [x, 0.0];
        k.s[1] = [y, 0.0];
        for a in 0..2 {
            k.p[a] = [[sigma * sigma, 0.0], [0.0, 4.0]]; // velocity unknown: ~2 m/s std
        }
        k
    }

    pub(crate) fn predict(&mut self, t: f64, q: f64) {
        let dt = t - self.t;
        if dt <= 0.0 {
            return;
        }
        self.t = t;
        for a in 0..2 {
            let s = &mut self.s[a];
            let p = &mut self.p[a];
            s[0] += dt * s[1];
            // P = F P F' + Q (white acceleration noise)
            let p00 = p[0][0] + dt * (p[1][0] + p[0][1]) + dt * dt * p[1][1];
            let p01 = p[0][1] + dt * p[1][1];
            let p10 = p[1][0] + dt * p[1][1];
            let p11 = p[1][1];
            let q2 = q * q;
            p[0][0] = p00 + q2 * dt * dt * dt * dt / 4.0;
            p[0][1] = p01 + q2 * dt * dt * dt / 2.0;
            p[1][0] = p10 + q2 * dt * dt * dt / 2.0;
            p[1][1] = p11 + q2 * dt * dt;
            // Players rarely run faster than 9 m/s.
            if s[1].abs() > 9.0 {
                s[1] = 9.0f64.copysign(s[1]);
            }
        }
    }

    pub(crate) fn update(&mut self, x: f64, y: f64, sigma: f64) {
        let z = [x, y];
        let r = sigma * sigma;
        for a in 0..2 {
            let s = &mut self.s[a];
            let p = &mut self.p[a];
            let s_inn = p[0][0] + r;
            let (k0, k1) = (p[0][0] / s_inn, p[1][0] / s_inn);
            let inn = z[a] - s[0];
            s[0] += k0 * inn;
            s[1] += k1 * inn;
            let (p00, p01) = (p[0][0], p[0][1]);
            p[0][0] -= k0 * p00;
            p[0][1] -= k0 * p01;
            p[1][0] -= k1 * p00;
            p[1][1] -= k1 * p01;
        }
    }

    pub(crate) fn pos(&self) -> (f64, f64) {
        (self.s[0][0], self.s[1][0])
    }

    #[allow(dead_code)]
    pub(crate) fn vel(&self) -> (f64, f64) {
        (self.s[0][1], self.s[1][1])
    }

    pub(crate) fn pos_std(&self) -> f64 {
        ((self.p[0][0][0] + self.p[1][0][0]) / 2.0).sqrt()
    }
}
