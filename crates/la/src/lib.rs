//! Small fixed-size linear algebra: 2D/3D vectors and 3x3 matrices (row-major, `m[i]` is
//! row i). Port of internal/la.

pub type Vec2 = [f64; 2];
pub type Vec3 = [f64; 3];
pub type Mat3 = [Vec3; 3];

pub const IDENTITY: Mat3 = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

pub fn identity() -> Mat3 {
    IDENTITY
}

/// Vector operations on `[f64; 2]`.
pub trait V2 {
    fn add(self, b: Vec2) -> Vec2;
    fn sub(self, b: Vec2) -> Vec2;
    fn scale(self, s: f64) -> Vec2;
    fn norm(self) -> f64;
    fn div(self, b: Vec2) -> Vec2;
}

impl V2 for Vec2 {
    fn add(self, b: Vec2) -> Vec2 {
        [self[0] + b[0], self[1] + b[1]]
    }
    fn sub(self, b: Vec2) -> Vec2 {
        [self[0] - b[0], self[1] - b[1]]
    }
    fn scale(self, s: f64) -> Vec2 {
        [self[0] * s, self[1] * s]
    }
    fn norm(self) -> f64 {
        self[0].hypot(self[1])
    }
    fn div(self, b: Vec2) -> Vec2 {
        [self[0] / b[0], self[1] / b[1]]
    }
}

/// Vector operations on `[f64; 3]`.
pub trait V3 {
    fn add(self, b: Vec3) -> Vec3;
    fn sub(self, b: Vec3) -> Vec3;
    fn scale(self, s: f64) -> Vec3;
    fn dot(self, b: Vec3) -> f64;
    fn norm(self) -> f64;
    fn normalized(self) -> Vec3;
    fn xy(self) -> Vec2;
    fn cross(self, b: Vec3) -> Vec3;
}

impl V3 for Vec3 {
    fn add(self, b: Vec3) -> Vec3 {
        [self[0] + b[0], self[1] + b[1], self[2] + b[2]]
    }
    fn sub(self, b: Vec3) -> Vec3 {
        [self[0] - b[0], self[1] - b[1], self[2] - b[2]]
    }
    fn scale(self, s: f64) -> Vec3 {
        [self[0] * s, self[1] * s, self[2] * s]
    }
    fn dot(self, b: Vec3) -> f64 {
        self[0] * b[0] + self[1] * b[1] + self[2] * b[2]
    }
    fn norm(self) -> f64 {
        self.dot(self).sqrt()
    }
    fn normalized(self) -> Vec3 {
        self.scale(1.0 / self.norm())
    }
    fn xy(self) -> Vec2 {
        [self[0], self[1]]
    }
    fn cross(self, b: Vec3) -> Vec3 {
        [
            self[1] * b[2] - self[2] * b[1],
            self[2] * b[0] - self[0] * b[2],
            self[0] * b[1] - self[1] * b[0],
        ]
    }
}

/// Matrix operations on `[[f64; 3]; 3]`.
pub trait M3 {
    fn mul_vec(&self, v: Vec3) -> Vec3;
    fn t_mul_vec(&self, v: Vec3) -> Vec3;
    fn t(&self) -> Mat3;
    fn mul(&self, n: &Mat3) -> Mat3;
    fn madd(&self, n: &Mat3) -> Mat3;
    fn det(&self) -> f64;
    fn max_abs_diff(&self, n: &Mat3) -> f64;
    fn mscale(&self, s: f64) -> Mat3;
}

impl M3 for Mat3 {
    /// m v
    fn mul_vec(&self, v: Vec3) -> Vec3 {
        [self[0].dot(v), self[1].dot(v), self[2].dot(v)]
    }
    /// m^T v
    fn t_mul_vec(&self, v: Vec3) -> Vec3 {
        self[0].scale(v[0]).add(self[1].scale(v[1])).add(self[2].scale(v[2]))
    }
    fn t(&self) -> Mat3 {
        let mut t = [[0.0; 3]; 3];
        for i in 0..3 {
            for j in 0..3 {
                t[i][j] = self[j][i];
            }
        }
        t
    }
    fn mul(&self, n: &Mat3) -> Mat3 {
        let mut r = [[0.0; 3]; 3];
        for i in 0..3 {
            for j in 0..3 {
                r[i][j] = self[i][0] * n[0][j] + self[i][1] * n[1][j] + self[i][2] * n[2][j];
            }
        }
        r
    }
    fn madd(&self, n: &Mat3) -> Mat3 {
        [self[0].add(n[0]), self[1].add(n[1]), self[2].add(n[2])]
    }
    fn det(&self) -> f64 {
        self[0].dot(self[1].cross(self[2]))
    }
    fn max_abs_diff(&self, n: &Mat3) -> f64 {
        let mut d: f64 = 0.0;
        for i in 0..3 {
            for j in 0..3 {
                d = d.max((self[i][j] - n[i][j]).abs());
            }
        }
        d
    }
    fn mscale(&self, s: f64) -> Mat3 {
        [self[0].scale(s), self[1].scale(s), self[2].scale(s)]
    }
}

/// a b^T
pub fn outer(a: Vec3, b: Vec3) -> Mat3 {
    [b.scale(a[0]), b.scale(a[1]), b.scale(a[2])]
}

/// U, singular values (descending) and V with m = U diag(s) V^T.
pub fn svd3(m: &Mat3) -> (Mat3, Vec3, Mat3) {
    let d = nalgebra::Matrix3::new(
        m[0][0], m[0][1], m[0][2], m[1][0], m[1][1], m[1][2], m[2][0], m[2][1], m[2][2],
    );
    let svd = d.svd(true, true);
    let (Some(u), Some(vt)) = (svd.u, svd.v_t) else {
        return (IDENTITY, [0.0; 3], IDENTITY);
    };
    // sort descending (nalgebra's order is not guaranteed)
    let mut idx = [0usize, 1, 2];
    idx.sort_by(|&a, &b| svd.singular_values[b].total_cmp(&svd.singular_values[a]));
    let mut uo = [[0.0; 3]; 3];
    let mut vo = [[0.0; 3]; 3];
    let mut s = [0.0; 3];
    for (k, &c) in idx.iter().enumerate() {
        s[k] = svd.singular_values[c];
        for i in 0..3 {
            uo[i][k] = u[(i, c)];
            vo[i][k] = vt[(c, i)];
        }
    }
    (uo, s, vo)
}

/// Projects m onto SO(3): the rotation R maximising trace(R^T m).
pub fn nearest_rotation(m: &Mat3) -> Mat3 {
    let (u, _, v) = svd3(m);
    let mut d = IDENTITY;
    d[2][2] = sign(u.mul(&v.t()).det());
    u.mul(&d).mul(&v.t())
}

fn sign(x: f64) -> f64 {
    if x < 0.0 { -1.0 } else { 1.0 }
}

/// Median of a copy of xs (NaN for an empty slice).
pub fn median(xs: &[f64]) -> f64 {
    if xs.is_empty() {
        return f64::NAN;
    }
    let mut s = xs.to_vec();
    sort_floats(&mut s);
    let n = s.len();
    if n % 2 == 1 { s[n / 2] } else { (s[n / 2 - 1] + s[n / 2]) / 2.0 }
}

/// Sorts like Go's `slices.Sort` on float64 (NaNs first, then ascending).
pub fn sort_floats(s: &mut [f64]) {
    s.sort_by(|a, b| match (a.is_nan(), b.is_nan()) {
        (true, true) => std::cmp::Ordering::Equal,
        (true, false) => std::cmp::Ordering::Less,
        (false, true) => std::cmp::Ordering::Greater,
        _ => a.partial_cmp(b).unwrap(),
    });
}

pub fn mean(xs: &[f64]) -> f64 {
    if xs.is_empty() {
        return f64::NAN;
    }
    let mut t = 0.0;
    for x in xs {
        t += x;
    }
    t / xs.len() as f64
}

/// Rounds x to n decimals (like Go's math.Round(x*p)/p).
pub fn round(x: f64, n: i32) -> f64 {
    let p = 10f64.powf(n as f64);
    go_round(x * p) / p
}

/// Go's math.Round: half away from zero (same as f64::round).
pub fn go_round(x: f64) -> f64 {
    x.round()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn svd_reconstructs() {
        let m: Mat3 = [[2.0, 1.0, 0.5], [0.3, 3.0, -1.0], [1.0, 0.0, 4.0]];
        let (u, s, v) = svd3(&m);
        assert!(s[0] >= s[1] && s[1] >= s[2]);
        let mut d = [[0.0; 3]; 3];
        for i in 0..3 {
            d[i][i] = s[i];
        }
        let r = u.mul(&d).mul(&v.t());
        assert!(r.max_abs_diff(&m) < 1e-12);
    }

    #[test]
    fn nearest_rotation_is_rotation() {
        let m: Mat3 = [[0.9, -0.1, 0.0], [0.1, 1.1, 0.05], [0.0, 0.0, 0.95]];
        let r = nearest_rotation(&m);
        assert!((r.det() - 1.0).abs() < 1e-12);
        assert!(r.mul(&r.t()).max_abs_diff(&IDENTITY) < 1e-12);
    }

    #[test]
    fn median_mean() {
        assert_eq!(median(&[3.0, 1.0, 2.0]), 2.0);
        assert_eq!(median(&[4.0, 1.0, 2.0, 3.0]), 2.5);
        assert!(median(&[]).is_nan());
        assert_eq!(mean(&[1.0, 2.0]), 1.5);
        assert_eq!(round(1.23456, 2), 1.23);
    }
}
