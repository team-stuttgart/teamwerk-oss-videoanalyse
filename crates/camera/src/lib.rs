//! The camera model: pinhole with radial distortion, fixed centre, one rotation per frame.
//! Port of internal/camera.
//!
//! ```text
//! x_cam = R (X - C)            R: court -> camera (OpenCV axes: x right, y down, z forward)
//! xn = x_cam[:2] / x_cam[2]
//! xd = xn * (1 + k1 r^2 + k2 r^4),  r^2 = |xn|^2
//! pixel = f * xd + (cx, cy)
//! ```
//!
//! The distortion model is identical to OpenCV's with (k1, k2, 0, 0).

use hb_la::{M3, Mat3, V2, V3, Vec2, Vec3};
use serde::{Deserialize, Serialize};

/// Intrinsics of the lens at a given image resolution.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Intrinsics {
    pub f: f64,
    pub cx: f64,
    pub cy: f64,
    pub k1: f64,
    pub k2: f64,
    pub width: i64,
    pub height: i64,
}

impl Intrinsics {
    /// A distortion-free lens with the given horizontal field of view.
    pub fn from_fov(width: i64, height: i64, hfov_deg: f64) -> Intrinsics {
        let f = width as f64 / 2.0 / (hfov_deg * std::f64::consts::PI / 180.0 / 2.0).tan();
        Intrinsics { f, cx: width as f64 / 2.0, cy: height as f64 / 2.0, k1: 0.0, k2: 0.0, width, height }
    }

    /// The same lens at another image resolution (distortion is resolution independent).
    pub fn scaled(&self, width: i64, height: i64) -> Intrinsics {
        let s = width as f64 / self.width as f64;
        Intrinsics { f: self.f * s, cx: self.cx * s, cy: self.cy * s, width, height, ..*self }
    }

    /// The largest normalised radius up to which the distortion is monotonic (and thus valid).
    pub fn max_radius(&self) -> f64 {
        // d/dr [r (1 + k1 r^2 + k2 r^4)] = 1 + 3 k1 r^2 + 5 k2 r^4, a quadratic in s = r^2.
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

    pub fn distort(&self, xn: Vec2) -> Vec2 {
        let r2 = xn[0] * xn[0] + xn[1] * xn[1];
        xn.scale(1.0 + self.k1 * r2 + self.k2 * r2 * r2)
    }

    /// Inverts the radial distortion by fixed-point iteration.
    pub fn undistort(&self, xd: Vec2) -> Vec2 {
        let mut xn = xd;
        for _ in 0..30 {
            let r2 = xn[0] * xn[0] + xn[1] * xn[1];
            xn = xd.scale(1.0 / (1.0 + self.k1 * r2 + self.k2 * r2 * r2));
        }
        xn
    }

    pub fn normalized_to_pixel(&self, xn: Vec2) -> Vec2 {
        let d = self.distort(xn);
        [d[0] * self.f + self.cx, d[1] * self.f + self.cy]
    }

    pub fn pixel_to_normalized(&self, uv: Vec2) -> Vec2 {
        self.undistort([(uv[0] - self.cx) / self.f, (uv[1] - self.cy) / self.f])
    }

    /// The unit viewing ray in camera coordinates.
    pub fn pixel_to_ray(&self, uv: Vec2) -> Vec3 {
        let xn = self.pixel_to_normalized(uv);
        [xn[0], xn[1], 1.0].normalized()
    }

    /// Projects a camera-frame direction; ok is false behind the camera or beyond the
    /// valid distortion radius.
    pub fn ray_to_pixel(&self, d: Vec3) -> (Vec2, bool) {
        self.ray_to_pixel_fast(d, self.max_radius())
    }

    /// ray_to_pixel with a precomputed max_radius (for loops).
    pub fn ray_to_pixel_fast(&self, d: Vec3, max_radius: f64) -> (Vec2, bool) {
        let mut ok = d[2] > 1e-9;
        let z = if ok { d[2] } else { 1.0 };
        let xn: Vec2 = [d[0] / z, d[1] / z];
        ok = ok && xn.norm() < max_radius;
        (self.normalized_to_pixel(xn), ok)
    }
}

// ---------------------------------------------------------------------------
// Full camera (intrinsics + centre + rotation of one frame)
// ---------------------------------------------------------------------------

/// Maps a court point to a pixel; ok is false behind the camera.
pub fn project(intr: &Intrinsics, c: Vec3, r: &Mat3, x: Vec3) -> (Vec2, bool) {
    intr.ray_to_pixel(r.mul_vec(x.sub(c)))
}

/// Projects several court points.
pub fn project_all(intr: &Intrinsics, c: Vec3, r: &Mat3, xs: &[Vec3]) -> (Vec<Vec2>, Vec<bool>) {
    let mr = intr.max_radius();
    xs.iter().map(|x| intr.ray_to_pixel_fast(r.mul_vec(x.sub(c)), mr)).unzip()
}

/// The unit viewing ray in court coordinates.
pub fn pixel_to_world_ray(intr: &Intrinsics, r: &Mat3, uv: Vec2) -> Vec3 {
    r.t_mul_vec(intr.pixel_to_ray(uv))
}

/// Intersects the ray C + t d with the horizontal plane at height z. ok is false if the
/// ray does not hit the plane in front of the camera.
pub fn intersect_plane(c: Vec3, d: Vec3, z: f64) -> (Vec3, bool) {
    let dz = d[2];
    if (z - c[2]) * dz <= 0.0 || dz.abs() < 1e-12 {
        return ([0.0; 3], false);
    }
    let t = (z - c[2]) / dz;
    (c.add(d.scale(t)), true)
}

/// Maps a pixel to the point on the plane at height z (0 = floor).
pub fn pixel_to_court(intr: &Intrinsics, c: Vec3, r: &Mat3, u: f64, v: f64, z: f64) -> (Vec3, bool) {
    intersect_plane(c, pixel_to_world_ray(intr, r, [u, v]), z)
}

// ---------------------------------------------------------------------------
// Rotation helpers
// ---------------------------------------------------------------------------

/// The court -> camera rotation of a level camera looking along +y.
pub const R_LEVEL: Mat3 = [[1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]];

/// A unit quaternion (w, x, y, z).
pub type Quat = [f64; 4];

/// The quaternion of a rotation matrix with w >= 0.
pub fn quat_from_matrix(r: &Mat3) -> Quat {
    let tr = r[0][0] + r[1][1] + r[2][2];
    let mut q: Quat = if tr > 0.0 {
        let s = (tr + 1.0).sqrt() * 2.0;
        [0.25 * s, (r[2][1] - r[1][2]) / s, (r[0][2] - r[2][0]) / s, (r[1][0] - r[0][1]) / s]
    } else if r[0][0] > r[1][1] && r[0][0] > r[2][2] {
        let s = (1.0 + r[0][0] - r[1][1] - r[2][2]).sqrt() * 2.0;
        [(r[2][1] - r[1][2]) / s, 0.25 * s, (r[0][1] + r[1][0]) / s, (r[0][2] + r[2][0]) / s]
    } else if r[1][1] > r[2][2] {
        let s = (1.0 + r[1][1] - r[0][0] - r[2][2]).sqrt() * 2.0;
        [(r[0][2] - r[2][0]) / s, (r[0][1] + r[1][0]) / s, 0.25 * s, (r[1][2] + r[2][1]) / s]
    } else {
        let s = (1.0 + r[2][2] - r[0][0] - r[1][1]).sqrt() * 2.0;
        [(r[1][0] - r[0][1]) / s, (r[0][2] + r[2][0]) / s, (r[1][2] + r[2][1]) / s, 0.25 * s]
    };
    let n = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    for v in q.iter_mut() {
        *v /= n;
    }
    if q[0] < 0.0 {
        for v in q.iter_mut() {
            *v = -*v;
        }
    }
    q
}

/// The rotation matrix of a (not necessarily normalised) quaternion.
pub fn matrix_from_quat(q: Quat) -> Mat3 {
    let n = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    let (w, x, y, z) = (q[0] / n, q[1] / n, q[2] / n, q[3] / n);
    [
        [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - z * w), 2.0 * (x * z + y * w)],
        [2.0 * (x * y + z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - x * w)],
        [2.0 * (x * z - y * w), 2.0 * (y * z + x * w), 1.0 - 2.0 * (x * x + y * y)],
    ]
}

/// Rodrigues' formula for an axis-angle vector.
pub fn matrix_from_rotvec(v: Vec3) -> Mat3 {
    let th = v.norm();
    if th < 1e-12 {
        // first order: I + [v]x
        return [[1.0, -v[2], v[1]], [v[2], 1.0, -v[0]], [-v[1], v[0], 1.0]];
    }
    let h = th / 2.0;
    let s = h.sin() / th;
    matrix_from_quat([h.cos(), v[0] * s, v[1] * s, v[2] * s])
}

/// The axis-angle vector of a rotation.
pub fn rotvec_from_matrix(r: &Mat3) -> Vec3 {
    let q = quat_from_matrix(r);
    let vn = (q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    if vn < 1e-15 {
        return [2.0 * q[1], 2.0 * q[2], 2.0 * q[3]];
    }
    let angle = 2.0 * vn.atan2(q[0]);
    [q[1], q[2], q[3]].scale(angle / vn)
}

fn deg(r: f64) -> f64 {
    r * 180.0 / std::f64::consts::PI
}

fn rad(d: f64) -> f64 {
    d * std::f64::consts::PI / 180.0
}

/// Pan, tilt, roll in degrees of a court -> camera rotation.
///
/// pan: rotation of the viewing direction about the court z axis, 0 = looking along +y,
/// positive towards +x (to the right); tilt: elevation of the viewing direction,
/// negative = looking down; roll: rotation about the viewing direction, positive =
/// image x axis turned towards up.
pub fn pan_tilt_roll(r: &Mat3) -> (f64, f64, f64) {
    let (right, fwd) = (r[0], r[2]);
    let pan = deg(fwd[0].atan2(fwd[1]));
    let tilt = deg((-1f64).max(1f64.min(fwd[2])).asin());
    let mut h = fwd.cross([0.0, 0.0, 1.0]);
    let n = h.norm();
    if n < 1e-9 {
        return (pan, tilt, 0.0);
    }
    h = h.scale(1.0 / n);
    let roll = deg(h.cross(right).dot(fwd).atan2(h.dot(right)));
    (pan, tilt, roll)
}

/// The inverse of pan_tilt_roll.
pub fn matrix_from_pan_tilt_roll(pan_deg: f64, tilt_deg: f64, roll_deg: f64) -> Mat3 {
    let (p, t, r) = (rad(pan_deg), rad(tilt_deg), rad(roll_deg));
    let fwd: Vec3 = [p.sin() * t.cos(), p.cos() * t.cos(), t.sin()];
    let h: Vec3 = [p.cos(), -p.sin(), 0.0]; // cross(fwd, z) normalised
    let right = h.scale(r.cos()).add(fwd.cross(h).scale(r.sin()));
    let down = fwd.cross(right);
    [right, down, fwd]
}

/// Interpolates spherically between two rotations; t in [0, 1].
pub fn slerp(r0: &Mat3, r1: &Mat3, t: f64) -> Mat3 {
    let (q0, mut q1) = (quat_from_matrix(r0), quat_from_matrix(r1));
    let mut dot = q0[0] * q1[0] + q0[1] * q1[1] + q0[2] * q1[2] + q0[3] * q1[3];
    if dot < 0.0 {
        for v in q1.iter_mut() {
            *v = -*v;
        }
        dot = -dot;
    }
    let mut q: Quat = [0.0; 4];
    if dot > 0.9999999 {
        for i in 0..4 {
            q[i] = q0[i] + t * (q1[i] - q0[i]);
        }
        return matrix_from_quat(q);
    }
    let th = 1f64.min(dot).acos();
    let s0 = ((1.0 - t) * th).sin() / th.sin();
    let s1 = (t * th).sin() / th.sin();
    for i in 0..4 {
        q[i] = s0 * q0[i] + s1 * q1[i];
    }
    matrix_from_quat(q)
}

/// The angle of the relative rotation R1 R0^T in degrees.
pub fn angle_between(r0: &Mat3, r1: &Mat3) -> f64 {
    let q = quat_from_matrix(&r1.mul(&r0.t()));
    let vn = (q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    deg(2.0 * vn.atan2(q[0].abs()))
}
