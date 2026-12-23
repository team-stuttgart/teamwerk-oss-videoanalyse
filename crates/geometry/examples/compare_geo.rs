//! Court positions of the same pixels under two runs' geometry (change video-parts check):
//! frames [from, to) of run A against frame + offset of run B, every `step` frames.
//! `cargo run --release -p hb_geometry --example compare_geo -- A B offset from to step`
fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().collect();
    let ga = hb_geometry::load_calibration(&a[1])?;
    let gb = hb_geometry::load_calibration(&a[2])?;
    let p = |i: usize| a[i].parse::<i64>().unwrap();
    let (off, from, to, step) = (p(3), p(4), p(5), p(6));
    let mut d = Vec::new();
    let mut f = from;
    while f < to {
        for u in (200..=1720).step_by(380) {
            for v in (560..=1000).step_by(110) {
                let (pa, oka) = ga.pixel_to_court(f, u as f64, v as f64);
                let (pb, okb) = gb.pixel_to_court(f + off, u as f64, v as f64);
                if oka && okb && pb[0].abs() < 22.0 && pb[1].abs() < 12.0 {
                    d.push((pa[0] - pb[0]).hypot(pa[1] - pb[1]));
                }
            }
        }
        f += step;
    }
    d.sort_by(|x, y| x.total_cmp(y));
    let q = |x: f64| d[((d.len() - 1) as f64 * x) as usize];
    println!(
        "Segment {}: {} Punkte, Abstand Median {:.2} m, P90 {:.2} m, max {:.2} m (Kamera A {:?}, B {:?})",
        ga.segment_of(from),
        d.len(),
        q(0.5),
        q(0.9),
        q(1.0),
        ga.c_at(from).map(|x| (x * 100.0).round() / 100.0),
        gb.c_at(from + off).map(|x| (x * 100.0).round() / 100.0)
    );
    Ok(())
}
