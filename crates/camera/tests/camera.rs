//! Port of internal/camera/camera_test.go.

use hb_camera::*;
use hb_la::{M3, Mat3, V3, Vec2};

#[test]
fn court_pixel_court_roundtrip() {
    let (intr, c) = (hb_synth::intr(), hb_synth::TRUE_C);
    let r = hb_synth::look_at(c, [-12.0, 0.0, 0.0], 0.7);
    let mut rng = hb_synth::rng(1);
    let mut inside = 0;
    for _ in 0..500 {
        let x0 = -20.0 * rng.float64();
        let x1 = -10.0 + 20.0 * rng.float64();
        let x = [x0, x1, 0.0];
        let (uv, ok) = project(&intr, c, &r, x);
        if !ok || uv[0] < 0.0 || uv[0] >= 1280.0 || uv[1] < 0.0 || uv[1] >= 720.0 {
            continue;
        }
        inside += 1;
        let (p, ok) = pixel_to_court(&intr, c, &r, uv[0], uv[1], 0.0);
        assert!(ok && p.sub(x).norm() < 1e-3, "roundtrip {x:?} -> {p:?}");
    }
    assert!(inside > 50, "only {inside} points inside the image");
}

#[test]
fn ceiling_pixel_has_no_position() {
    let (intr, c) = (hb_synth::intr(), hb_synth::TRUE_C);
    // camera tilted up so that the top of the image shows the ceiling
    assert!(!pixel_to_court(&intr, c, &matrix_from_pan_tilt_roll(0.0, 10.0, 0.0), 640.0, 10.0, 0.0).1, "ceiling pixel hits the floor");
    assert!(pixel_to_court(&intr, c, &hb_synth::look_at(c, [0.0; 3], 0.0), 640.0, 360.0, 0.0).1, "centre pixel misses the floor");
}

#[test]
fn undistort_inverts_distort() {
    let intr = hb_synth::intr();
    let mut rng = hb_synth::rng(0);
    for _ in 0..200 {
        let a = -0.7 + 1.4 * rng.float64();
        let b = -0.7 + 1.4 * rng.float64();
        let xn: Vec2 = [a, b];
        let u = intr.undistort(intr.distort(xn));
        let d = (u[0] - xn[0]).hypot(u[1] - xn[1]);
        assert!(d <= 1e-9, "{xn:?}: {d}");
    }
}

#[test]
fn level_rotation_and_pan_tilt_roll() {
    let d = matrix_from_pan_tilt_roll(0.0, 0.0, 0.0).max_abs_diff(&R_LEVEL);
    assert!(d <= 1e-12, "level rotation off by {d}");
    let mut rng = hb_synth::rng(2);
    for _ in 0..50 {
        let pan = -90.0 + 180.0 * rng.float64();
        let tilt = -45.0 + 65.0 * rng.float64();
        let roll = -10.0 + 20.0 * rng.float64();
        let r = matrix_from_pan_tilt_roll(pan, tilt, roll);
        let d = r.mul(&r.t()).max_abs_diff(&hb_la::identity());
        assert!(d <= 1e-12 && r.det() > 0.0, "not a rotation: {d}");
        let (p, ti, ro) = pan_tilt_roll(&r);
        assert!(
            (p - pan).abs() <= 1e-9 && (ti - tilt).abs() <= 1e-9 && (ro - roll).abs() <= 1e-9,
            "({pan} {tilt} {roll}) -> ({p} {ti} {ro})"
        );
    }
    // pan to the right looks towards +x
    let r = matrix_from_pan_tilt_roll(90.0, 0.0, 0.0);
    assert!(r[2].sub([1.0, 0.0, 0.0]).norm() <= 1e-12, "forward {:?}", r[2]);
}

fn random_rotation(rng: &mut hb_gorand::Rand) -> Mat3 {
    let q = [rng.norm_float64(), rng.norm_float64(), rng.norm_float64(), rng.norm_float64()];
    matrix_from_quat(q)
}

#[test]
fn quaternion_and_rotvec_roundtrip() {
    let mut rng = hb_synth::rng(3);
    for _ in 0..20 {
        let r = random_rotation(&mut rng);
        let q = quat_from_matrix(&r);
        assert!(q[0] >= 0.0, "w < 0");
        let d = matrix_from_quat(q).max_abs_diff(&r);
        assert!(d <= 1e-12, "quat roundtrip {d}");
        let d = matrix_from_rotvec(rotvec_from_matrix(&r)).max_abs_diff(&r);
        assert!(d <= 1e-12, "rotvec roundtrip {d}");
    }
}

#[test]
fn slerp_test() {
    let r0 = matrix_from_pan_tilt_roll(-30.0, -20.0, 0.0);
    let r1 = matrix_from_pan_tilt_roll(30.0, -20.0, 0.0);
    assert!(slerp(&r0, &r1, 0.0).max_abs_diff(&r0) <= 1e-12 && slerp(&r0, &r1, 1.0).max_abs_diff(&r1) <= 1e-12, "end points");
    let rm = slerp(&r0, &r1, 0.5);
    let (a0, a1) = (angle_between(&r0, &rm), angle_between(&rm, &r1));
    assert!((a0 - a1).abs() <= 1e-9 && (a0 - angle_between(&r0, &r1) / 2.0).abs() <= 1e-9, "midpoint angles {a0} {a1}");
    // the midpoint of a symmetric pan is pan 0
    let (p, _, _) = pan_tilt_roll(&rm);
    assert!(p.abs() <= 1e-9, "pan {p}");
}

#[test]
fn catalog_projects() {
    let (intr, c) = (hb_synth::intr(), hb_synth::TRUE_C);
    let r = hb_synth::look_at(c, [0.0; 3], 0.0);
    for p in hb_court::CATALOG.iter() {
        assert!(project(&intr, c, &r, p.xyz).1, "{} not projectable", p.name);
    }
}

#[test]
fn max_radius() {
    // k1 < 0, k2 = 0: 1 + 3 k1 r^2 = 0
    let i = Intrinsics { k1: -0.12, ..Default::default() };
    let r = i.max_radius();
    assert!((r - (1.0f64 / 0.36).sqrt()).abs() <= 1e-12, "max radius {r}");
    let r = Intrinsics { k1: 0.1, ..Default::default() }.max_radius();
    assert!(r.is_infinite() && r > 0.0, "monotonic lens has max radius {r}");
    let i = Intrinsics { k1: 0.172, k2: -0.330, ..Default::default() }; // test video
    let r = i.max_radius();
    let d = 1.0 + 3.0 * i.k1 * r * r + 5.0 * i.k2 * r * r * r * r;
    assert!(d.abs() <= 1e-9, "derivative at max radius {d}");
}
