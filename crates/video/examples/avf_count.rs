use hb_video::Capture;
use hb_video::capture::CAP_PROP_POS_MSEC;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let t0 = std::time::Instant::now();
    let mut c = Capture::open(std::path::Path::new(&a[1])).unwrap();
    let (mut n, mut last) = (0, 0.0);
    while c.grab() { n += 1; last = c.get(CAP_PROP_POS_MSEC); }
    println!("{n} Bilder, letztes {:.4} s, {:.1} s", last / 1000.0, t0.elapsed().as_secs_f64());
}
