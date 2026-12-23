//! Golden tests against OpenCV 4.13's cv::VideoCapture (AVFoundation backend, as linked by
//! the Go tool) on the real fixture video. Goldens: `testdata/local/` (git-ignored, video
//! of minors), made by `golden/gen.sh`. Skipped when they are missing.
//!
//! `<name>.ops` is a script of capture operations with OpenCV's results; the test replays
//! it against hb_video::Capture and compares every value exactly (frames by FNV-1a hash,
//! raw BGR for selected ones). `<name>.seq` is a grab-only pass over the whole video.

#![cfg(target_os = "macos")]

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use hb_cv::MatU8;
use hb_video::Capture;

fn local() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/local")
}

fn video(name: &str) -> Option<PathBuf> {
    let p = std::fs::read_to_string(local().join(format!("{name}.path"))).ok()?;
    let p = PathBuf::from(p.trim());
    p.exists().then_some(p)
}

fn fnv(m: &MatU8) -> u64 {
    let mut h: u64 = 1469598103934665603;
    for &b in m.data() {
        h ^= b as u64;
        h = h.wrapping_mul(1099511628211);
    }
    h
}

fn parse(line: &str) -> HashMap<&str, &str> {
    line.split(' ').filter_map(|kv| kv.split_once('=')).collect()
}

fn num(s: &str) -> f64 {
    if s == "nan" { f64::NAN } else { s.parse().unwrap() }
}

fn same(a: f64, b: f64) -> bool {
    a == b || (a.is_nan() && b.is_nan())
}

struct Cmp {
    errors: Vec<String>,
    checked: usize,
    frames: usize,
}

impl Cmp {
    fn val(&mut self, line: usize, what: &str, got: f64, want: &str) {
        self.checked += 1;
        if !same(got, num(want)) {
            self.errors.push(format!("line {line}: {what} = {got:?}, OpenCV {want}"));
        }
    }

    fn frame(&mut self, line: usize, kv: &HashMap<&str, &str>, ok: bool, m: &MatU8) {
        if !ok {
            if !m.is_empty() {
                self.errors.push(format!("line {line}: frame not empty after failed read"));
            }
            return;
        }
        self.frames += 1;
        let (w, h) = (num(kv["w"]) as usize, num(kv["h"]) as usize);
        if m.cols() != w || m.rows() != h || m.channels() != 3 {
            self.errors.push(format!("line {line}: size {}x{}x{} != {w}x{h}x3", m.cols(), m.rows(), m.channels()));
            return;
        }
        let want = u64::from_str_radix(kv["hash"], 16).unwrap();
        if fnv(m) != want {
            let mut msg = format!("line {line}: frame hash {:016x} != {want:016x}", fnv(m));
            if let Some(raw) = kv.get("raw") {
                let g = std::fs::read(local().join(raw)).unwrap();
                let diff: Vec<u8> = g.iter().zip(m.data()).map(|(a, b)| a.abs_diff(*b)).collect();
                let n = diff.iter().filter(|&&d| d != 0).count();
                let max = diff.iter().max().copied().unwrap_or(0);
                msg += &format!(" ({n} of {} values differ, max {max})", diff.len());
            }
            self.errors.push(msg);
        }
    }
}

fn replay(name: &str) {
    let Some(path) = video(name) else {
        eprintln!("skipped: no goldens/video for {name} (run golden/gen.sh)");
        return;
    };
    let ops = std::fs::read_to_string(local().join(format!("{name}.ops"))).unwrap();
    let mut cap = Capture::open(&path).expect("open");
    let mut c = Cmp { errors: vec![], checked: 0, frames: 0 };
    let mut img = MatU8::default();
    for (i, line) in ops.lines().enumerate() {
        let n = i + 1;
        let kv = parse(line);
        match kv["op"] {
            "get" => {
                c.val(n, "fps", cap.get(5), kv["fps"]);
                c.val(n, "count", cap.get(7), kv["count"]);
                c.val(n, "width", cap.get(3), kv["width"]);
                c.val(n, "height", cap.get(4), kv["height"]);
            }
            "read" => {
                let ok = cap.read(&mut img);
                c.val(n, "ok", ok as i32 as f64, kv["ok"]);
                c.frame(n, &kv, ok, &img);
            }
            "grab" => {
                let ok = cap.grab();
                c.val(n, "ok", ok as i32 as f64, kv["ok"]);
            }
            "retrieve" => {
                let mut m = MatU8::default();
                let ok = cap.retrieve(&mut m);
                c.val(n, "ok", ok as i32 as f64, kv["ok"]);
                c.frame(n, &kv, ok, &m);
            }
            "set" => {
                let ok = cap.set(num(kv["prop"]) as i32, num(kv["val"]));
                c.val(n, "ok", ok as i32 as f64, kv["ok"]);
            }
            "readattime" => continue, // Reader level, see reader.rs
            op => panic!("unknown op {op}"),
        }
        if let (Some(ms), Some(pos)) = (kv.get("msec"), kv.get("pos")) {
            c.val(n, "POS_MSEC", cap.get(0), ms);
            c.val(n, "POS_FRAMES", cap.get(1), pos);
        }
    }
    eprintln!(
        "{name}: {} values, {} frames compared, {} mismatches",
        c.checked,
        c.frames,
        c.errors.len()
    );
    for e in c.errors.iter().take(30) {
        eprintln!("  {e}");
    }
    assert!(c.errors.is_empty());
}

fn seq(name: &str) {
    let Some(path) = video(name) else {
        eprintln!("skipped: no goldens/video for {name}");
        return;
    };
    let want = std::fs::read_to_string(local().join(format!("{name}.seq"))).unwrap();
    let mut cap = Capture::open(&path).expect("open");
    let mut errors = 0;
    let mut n = 0;
    for line in want.lines() {
        let f: Vec<&str> = line.split(' ').collect();
        let ok = cap.grab();
        let got = (ok as i32 as f64, cap.get(0), cap.get(1));
        if !(same(got.0, num(f[0])) && same(got.1, num(f[1])) && same(got.2, num(f[2]))) {
            if errors < 20 {
                eprintln!("  grab {n}: got {got:?}, OpenCV {line}");
            }
            errors += 1;
        }
        n += 1;
        if !ok {
            break;
        }
    }
    eprintln!("{name}.seq: {n} grabs, {errors} mismatches");
    assert_eq!(n, want.lines().count());
    assert_eq!(errors, 0);
}

#[test]
fn main_ops() {
    replay("main");
}

#[test]
fn tracking_ops() {
    replay("tracking");
}

#[test]
fn main_seq() {
    seq("main");
}

#[test]
fn tracking_seq() {
    seq("tracking");
}
