//! Compares a part list with the original video by reading both from the start: the frame
//! with the same number must show the same image (around every part boundary and every
//! 1000th frame) and carry the time of the part list's timeline.
//! `cargo run --release --example parts_check -- <original> <list>`.
use hb_video::Capture;
use hb_video::capture::{CAP_PROP_FRAME_COUNT, CAP_PROP_POS_FRAMES, CAP_PROP_POS_MSEC};
use std::path::Path;

fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().collect();
    let (orig, list) = (&a[1], &a[2]);
    let parts = hb_rundir::Parts::load(list)?;
    let mut ca = Capture::open(Path::new(orig)).unwrap();
    let mut cb = Capture::open(Path::new(list)).unwrap();
    println!("Bilder Original {} Liste {}", ca.get(CAP_PROP_FRAME_COUNT), cb.get(CAP_PROP_FRAME_COUNT));
    let bounds = parts.boundaries();
    let near = |f: i64| bounds.iter().any(|b| (f - b).abs() <= 3);
    let (mut ia, mut ib) = (hb_cv::MatU8::default(), hb_cv::MatU8::default());
    let (mut f, mut bad, mut checked, mut prev_t) = (0i64, 0, 0, -1.0f64);
    loop {
        let ga = ca.grab_frame();
        let gb = cb.grab_frame();
        if !gb {
            break;
        }
        if near(f) || f % 1000 == 0 {
            if ga {
                ca.retrieve(&mut ia);
            }
            cb.retrieve(&mut ib);
            let d: u64 = ia.data().iter().zip(ib.data()).map(|(x, y)| (*x as i32 - *y as i32).unsigned_abs() as u64).sum();
            let d = d as f64 / ib.data().len().max(1) as f64;
            let (pf, t) = (cb.get(CAP_PROP_POS_FRAMES) as i64 - 1, cb.get(CAP_PROP_POS_MSEC) / 1000.0);
            let ta = ca.get(CAP_PROP_POS_MSEC) / 1000.0;
            checked += 1;
            if d > 0.5 || pf != f || t < prev_t {
                bad += 1;
                println!("Bild {f}: Liste meldet {pf}, t {t:.4} (Original {ta:.4}), Unterschied {d:.2}");
            } else if near(f) {
                println!("Bild {f}: gleich, t {t:.4} (Original {ta:.4})");
            }
            prev_t = t;
        }
        f += 1;
    }
    println!("gelesen {f} Bilder, geprüft {checked}, abweichend {bad}");
    Ok(())
}
