use hb_video::Capture;
use hb_video::capture::{CAP_PROP_POS_FRAMES, CAP_PROP_POS_MSEC};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut c = Capture::open(std::path::Path::new(&a[1])).unwrap();
    let mut img = hb_cv::MatU8::default();
    let mut n = 0;
    while c.read(&mut img) {
        if n < 5 { println!("{} {:.4}", c.get(CAP_PROP_POS_FRAMES), c.get(CAP_PROP_POS_MSEC) / 1000.0); }
        n += 1;
        if a.len() < 3 && n > 100 { break; }
    }
    println!("gelesen {n}");
}
