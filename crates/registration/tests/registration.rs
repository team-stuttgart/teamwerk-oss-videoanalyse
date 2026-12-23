//! Port of internal/registration/registration_test.go.

use hb_la::{M3, V3, Vec2, Vec3};
use hb_registration::*;

#[test]
fn ransac_rotation_with_50_percent_outliers() {
    let mut rng = hb_synth::rng(5);
    let r_true = hb_camera::matrix_from_pan_tilt_roll(7.0, 2.0, 1.0).mul(&hb_camera::R_LEVEL.t());
    let mut a = vec![[0.0; 3]; 200];
    let mut b = vec![[0.0; 3]; 200];
    for i in 0..a.len() {
        let mut v: Vec3 = [rng.norm_float64(), rng.norm_float64(), rng.norm_float64()];
        if v[2] < 0.0 {
            v[2] = -v[2];
        }
        v[2] += 1.5;
        a[i] = v.normalized();
        // 0.5 px noise at f = 900
        let n: Vec3 = [rng.norm_float64(), rng.norm_float64(), rng.norm_float64()];
        b[i] = r_true.mul_vec(a[i]).add(n.scale(0.5 / 900.0)).normalized();
    }
    for &i in &rng.perm(200)[..100] {
        let v: Vec3 = [rng.norm_float64(), rng.norm_float64(), rng.norm_float64()];
        b[i] = v.normalized();
    }
    let est = ransac_rotation(&a, &b, 2.0 / 900.0, RansacOptions::default()).expect("no estimate");
    let ang = hb_camera::angle_between(&r_true, &est.r);
    assert!(ang < 0.05, "rotation off by {ang:.3} deg");
    assert!(est.inlier_ratio >= 0.45 && est.inlier_ratio <= 0.55, "inlier ratio {:.2}", est.inlier_ratio);
}

#[test]
fn kabsch_exact() {
    let r = hb_camera::matrix_from_rotvec([0.3, -0.2, 0.1]);
    let a: Vec<Vec3> = vec![[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.3, 0.2, 1.0]];
    let b: Vec<Vec3> = a.iter().map(|&v| r.mul_vec(v)).collect();
    let d = kabsch(&a, &b, None).max_abs_diff(&r);
    assert!(d <= 1e-12, "off by {d}");
}

#[test]
fn estimate_rotation_from_pixels() {
    let intr = hb_synth::intr();
    let rrel = hb_camera::matrix_from_rotvec([0.01, 0.2, -0.005]);
    let mut rng = hb_synth::rng(9);
    let (mut pa, mut pb): (Vec<Vec2>, Vec<Vec2>) = (vec![], vec![]);
    for _ in 0..300 {
        let x = -0.5 + rng.float64();
        let y = -0.3 + 0.6 * rng.float64();
        let d: Vec3 = [x, y, 1.0];
        let (u, ok1) = intr.ray_to_pixel(d);
        let (v, ok2) = intr.ray_to_pixel(rrel.mul_vec(d));
        if ok1 && ok2 {
            pa.push(u);
            pb.push(v);
        }
    }
    let est = estimate_rotation(&intr, &pa, &intr, &pb, 1.0, RansacOptions::default());
    let good = est.as_ref().is_some_and(|e| hb_camera::angle_between(&rrel, &e.r) <= 1e-6 && e.inlier_ratio >= 0.999);
    assert!(good, "estimate {:?}", est.map(|e| e.inlier_ratio));
}
