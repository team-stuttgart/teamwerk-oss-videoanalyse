//! Splits video files into camera segments as `hb keyframes` does (change video-parts).
//! `cargo run --release -p hb_keyframes --example segments_check -- a.mp4 b.mp4 …`
fn main() -> anyhow::Result<()> {
    let files: Vec<String> = std::env::args().skip(1).collect();
    let parts = hb_vision::probe_parts(&files)?;
    let list = std::env::temp_dir().join(format!("segments_check_{}.ffconcat", std::process::id()));
    parts.save(&list)?;
    let info = hb_vision::probe(&files[0])?;
    let cfg = hb_keyframes::default_config();
    let intr = hb_camera::Intrinsics::from_fov(info.width, info.height, cfg.hfov_deg);
    let t = std::time::Instant::now();
    let segs = hb_keyframes::segments::detect(&list.to_string_lossy(), &parts, &intr, &cfg, &[])?;
    for s in &segs {
        println!("Abschnitt {}: Teile {:?}, Bilder {}–{}", s.cam, s.parts, s.first_frame, s.end_frame);
    }
    println!("{:.1} s", t.elapsed().as_secs_f64());
    let _ = std::fs::remove_file(&list);
    Ok(())
}
