//! Triangulates the scoreboard corners of two calibrated games in the same hall (change
//! video-parts check): `-- RUN_A RUN_B` → distance of each corner from camera A.
fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().collect();
    let load = |d: &str| -> anyhow::Result<(hb_geometry::CourtGeometry, serde_json::Value)> {
        let g = hb_geometry::load_calibration(d)?;
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(format!("{d}/scoreboard.json"))?)?;
        Ok((g, v))
    };
    let (ga, va) = load(&a[1])?;
    let (gb, vb) = load(&a[2])?;
    let ray = |g: &hb_geometry::CourtGeometry, v: &serde_json::Value, i: usize| {
        let f = v["frame"].as_i64().unwrap();
        let r = g.rotation(f).or_else(|| g.calibration.keyframe_rotations.get(&f).copied()).unwrap();
        let c = &v["corners"][i];
        let d = hb_camera::pixel_to_world_ray(&g.intr_at(f), &r, [c[0].as_f64().unwrap(), c[1].as_f64().unwrap()]);
        let n = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        (g.c_at(f), [d[0] / n, d[1] / n, d[2] / n])
    };
    for i in 0..4 {
        let ((c1, d1), (c2, d2)) = (ray(&ga, &va, i), ray(&gb, &vb, i));
        let w = [c1[0] - c2[0], c1[1] - c2[1], c1[2] - c2[2]];
        let dt = |x: [f64; 3], y: [f64; 3]| x[0] * y[0] + x[1] * y[1] + x[2] * y[2];
        let (b, d, e) = (dt(d1, d2), dt(d1, w), dt(d2, w));
        let den = 1.0 - b * b;
        let (s, t) = ((b * e - d) / den, (e - b * d) / den);
        let p1 = [c1[0] + s * d1[0], c1[1] + s * d1[1], c1[2] + s * d1[2]];
        let p2 = [c2[0] + t * d2[0], c2[1] + t * d2[1], c2[2] + t * d2[2]];
        let gap = (dt([p1[0] - p2[0], p1[1] - p2[1], p1[2] - p2[2]], [p1[0] - p2[0], p1[1] - p2[1], p1[2] - p2[2]])).sqrt();
        println!("Ecke {i}: {s:.2} m von Kamera A, {t:.2} m von Kamera B, Strahlabstand {gap:.3} m, Punkt {:?}", p1.map(|x| (x * 100.0).round() / 100.0));
    }
    Ok(())
}
