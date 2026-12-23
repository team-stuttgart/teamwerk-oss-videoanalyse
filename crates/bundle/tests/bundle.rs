//! Port of internal/bundle/bundle_test.go.

use hb_bundle::*;
use hb_camera::Intrinsics;
use hb_la::{M3, Mat3, V3, Vec2, Vec3};

fn perturb(rs: &[Mat3], deg: f64, seed: u64) -> Vec<Mat3> {
    let mut rng = hb_synth::rng(seed);
    rs.iter()
        .map(|r| {
            let v: Vec3 = [rng.norm_float64(), rng.norm_float64(), rng.norm_float64()];
            hb_camera::matrix_from_rotvec(v.normalized().scale(deg * std::f64::consts::PI / 180.0)).mul(r)
        })
        .collect()
}

fn max_angle(a: &[Mat3], b: &[Mat3]) -> f64 {
    let mut m: f64 = 0.0;
    for i in 0..a.len() {
        m = m.max(hb_camera::angle_between(&a[i], &b[i]));
    }
    m
}

fn check(res: &AdjustResult, intr: &Intrinsics, rs: &[Mat3], c: Vec3) {
    let d = (res.intr.f / intr.f - 1.0).abs();
    assert!(d <= 0.005, "f = {:.2}, want {:.2}", res.intr.f, intr.f);
    let d = res.c.unwrap().sub(c).norm();
    assert!(d <= 0.05, "C off by {d:.3} m");
    let a = max_angle(rs, &res.rotations);
    assert!(a <= 0.05, "rotation error {a:.3} deg");
}

#[test]
fn joint_bundle_adjustment_recovers_camera() {
    let (intr, c) = (hb_synth::intr(), hb_synth::TRUE_C);
    let sc = hb_synth::default_scene(&intr, c, 0);
    assert!(
        sc.points.len() >= 20 && sc.matches.len() >= 2000,
        "scene too small: {} points, {} matches",
        sc.points.len(),
        sc.matches.len()
    );
    let mut init = intr;
    init.f = intr.f * 1.08;
    init.k1 = 0.0;
    init.k2 = 0.0;
    let c0 = c.add([1.0, -1.0, 0.5]);
    let res = adjust(&init, &perturb(&sc.rs, 1.0, 1), &sc.matches, Some(&sc.points), Some(c0), default_options()).unwrap();
    check(&res, &intr, &sc.rs, c);
    let m = hb_la::median(&res.point_residuals);
    assert!(m <= 1.0, "median point residual {m:.2} px");
}

#[test]
fn panorama_mode_recovers_intrinsics_and_relative_rotations() {
    let (intr, c) = (hb_synth::intr(), hb_synth::TRUE_C);
    let sc = hb_synth::default_scene(&intr, c, 0);
    let mut init = intr;
    init.f = intr.f * 0.93;
    init.k1 = 0.0;
    init.k2 = 0.0;
    let mut r0 = perturb(&sc.rs, 1.0, 2);
    r0[0] = sc.rs[0];
    let mut opt = default_options();
    opt.fixed_rotation = 0;
    let res = adjust(&init, &r0, &sc.matches, None, None, opt).unwrap();
    assert!(res.c.is_none(), "panorama mode must not estimate C");
    let d = (res.intr.f / intr.f - 1.0).abs();
    assert!(d <= 0.005, "f = {:.2}, want {:.2}", res.intr.f, intr.f);
    let a = max_angle(&sc.rs, &res.rotations);
    assert!(a <= 0.05, "rotation error {a:.3} deg");
}

#[test]
fn joint_bundle_adjustment_from_click_initialisation() {
    let (intr, c) = (hb_synth::intr(), hb_synth::TRUE_C);
    let sc = hb_synth::default_scene(&intr, c, 0);
    // Panorama rotations live in an arbitrary frame and come from panorama-mode BA.
    let m = hb_camera::matrix_from_rotvec([0.1, -0.2, 0.7]);
    let pano0: Vec<Mat3> = sc.rs.iter().map(|r| r.mul(&m.t())).collect();
    let mut pinit = intr;
    pinit.f = intr.f * 0.95;
    pinit.k1 = 0.0;
    pinit.k2 = 0.0;
    let mut opt = default_options();
    opt.fixed_rotation = 0;
    let pano = adjust(&pinit, &perturb(&pano0, 1.0, 3), &sc.matches, None, None, opt).unwrap();
    let (c0, rinit, _) = initialize_from_clicks(&pano.intr, &pano.rotations, &sc.points).unwrap();
    let res = adjust(&pano.intr, &rinit, &sc.matches, Some(&sc.points), Some(c0), default_options()).unwrap();
    check(&res, &intr, &sc.rs, c);
}

#[test]
fn pnp_from_floor_points() {
    let (intr, c) = (hb_synth::intr(), hb_synth::TRUE_C);
    let r = hb_synth::look_at(c, [-12.0, 0.0, 0.0], 0.7);
    let x: Vec<Vec3> = vec![
        [-20.0, -1.5, 0.0],
        [-20.0, 1.5, 0.0],
        [-13.0, 0.0, 0.0],
        [-16.0, 0.0, 0.0],
        [-20.0, 7.5, 0.0],
        [-20.0, -1.5, 2.0],
    ];
    let uv: Vec<Vec2> = x
        .iter()
        .map(|&p| {
            let (q, ok) = hb_camera::project(&intr, c, &r, p);
            assert!(ok, "point not visible");
            q
        })
        .collect();
    let (c_est, r_est) = pnp(&intr, &x, &uv).unwrap();
    let d = c_est.sub(c).norm();
    assert!(d <= 1e-4, "C off by {d}");
    let a = hb_camera::angle_between(&r, &r_est);
    assert!(a <= 1e-4, "R off by {a} deg");
}
