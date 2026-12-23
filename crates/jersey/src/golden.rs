//! Golden comparison with the Go implementation on real back-number crops of the Leonberg
//! fixture (crops.bin). The goldens `testdata/local/go_<backend>.txt` were dumped by a
//! temporary Go test (internal/jersey/zz_golden_test.go, see VALIDATION.md); they hold
//! per crop the free CRNN reading with checksums of the input blob and the raw logits, the
//! plain / roster / lenient CRNN readings, the PP-OCR reading with its tensor checksums,
//! and the templates learnt over all crops. Personal data: git-ignored, the test skips
//! without them.
//!
//! Roster and lenient readings sum the squad mass in map order in Go (random), so those
//! probabilities may differ in the last bits between Go runs; they are compared exactly
//! first and otherwise counted as "close" (relative 1e-12).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use hb_cv::MatU8;

use crate::{PPReader, Reader, Roster, load_templates, number_box};

fn local() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/local")
}

fn models() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../models")
}

fn fnv_f32(v: &[f32]) -> String {
    let mut h: u64 = 14695981039346656037; // hash/fnv offset basis
    for x in v {
        for b in x.to_le_bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(1099511628211);
        }
    }
    format!("{h:016x}")
}

fn hexf(x: f64) -> String {
    format!("{:016x}", x.to_bits())
}

fn parse(line: &str) -> HashMap<&str, &str> {
    line.split(' ').filter_map(|kv| kv.split_once('=')).collect()
}

#[derive(Default, Debug)]
struct Tally {
    same: usize,
    close: usize,
    diff: usize,
    notes: Vec<String>,
}

impl Tally {
    fn exact(&mut self, what: &str, got: String, want: &str) {
        if got == want {
            self.same += 1;
        } else {
            self.diff += 1;
            if self.notes.len() < 20 {
                self.notes.push(format!("{what}: got {got} want {want}"));
            }
        }
    }
    fn float(&mut self, what: &str, got: f64, want: &str, tol: f64) {
        let w = f64::from_bits(u64::from_str_radix(want, 16).unwrap());
        if got.to_bits() == w.to_bits() {
            self.same += 1;
        } else if ((got - w) / w).abs() <= tol {
            self.close += 1;
        } else {
            self.diff += 1;
            if self.notes.len() < 20 {
                self.notes.push(format!("{what}: got {got:e} want {w:e}"));
            }
        }
    }
}

/// Replays the Go dump for one backend; returns the tally (None if goldens are missing).
fn replay(backend: &str) -> Option<Tally> {
    let golden = std::fs::read_to_string(local().join(format!("go_{backend}.txt"))).ok()?;
    let run = hb_testutil::fixture_run()?;
    let crnn = models().join("text_recognition_CRNN_EN_2021sep.onnx");
    let ppm = models().join("ppocr_en_rec.onnx");
    if !crnn.exists() || !ppm.exists() {
        return None;
    }
    let (crops, _) = hb_detections::read_crops(run.join("crops.bin")).unwrap();
    let people = hb_detections::read_people(run.join("detections.csv")).unwrap();
    let crnn = crnn.to_str().unwrap();
    let open = || Reader::open_on(crnn, backend).unwrap();
    let (mut free, mut plain, mut rost, mut len) = (open(), open(), open(), open());
    let mut pp = PPReader::open_on(ppm.to_str().unwrap(), backend).unwrap();
    len.lenient = true;
    len.templates = Some(load_templates(run.join("digits.json").to_str().unwrap()).unwrap());
    rost.learn = Some(Default::default());
    let mut roster = Roster::new();
    let mut t = Tally::default();
    let mut boxes = Tally::default();
    let mut ncrops = 0;
    for line in golden.lines() {
        let (tag, rest) = line.split_once(' ').unwrap();
        match tag {
            "box" => {
                let v: Vec<i64> = rest.split(' ').map(|s| s.parse().unwrap()).collect();
                let i = v[0];
                let x1 = (i % 1280) as f64 + (i % 97) as f64 / 97.0;
                let y1 = (i % 720) as f64 + (i % 89) as f64 / 89.0;
                let x2 = x1 + 5.0 + (i % 331) as f64 / 3.0;
                let y2 = y1 + 7.0 + (i % 409) as f64 / 7.0;
                let r = number_box(x1, y1, x2, y2);
                boxes.exact(&format!("box {i}"), format!("{} {} {} {}", r.min_x, r.min_y, r.max_x, r.max_y), &rest[rest.find(' ').unwrap() + 1..]);
            }
            "pbox" => {
                let i: usize = rest.split(' ').next().unwrap().parse().unwrap();
                let p = &people[i];
                let r = number_box(p.x1, p.y1, p.x2, p.y2);
                boxes.exact(&format!("pbox {i}"), format!("{} {} {} {}", r.min_x, r.min_y, r.max_x, r.max_y), &rest[rest.find(' ').unwrap() + 1..]);
            }
            "roster" => {
                roster = rest.split(',').map(|s| s.parse().unwrap()).collect();
                rost.roster = Some(roster.clone());
                len.roster = Some(roster.clone());
            }
            "backend" => {
                assert_eq!(format!("{} {}", free.backend(), pp.backend()), rest);
            }
            "crop" => {
                ncrops += 1;
                let kv = parse(rest);
                let key: (i64, i64) = (kv["frame"].parse().unwrap(), kv["idx"].parse().unwrap());
                let id = format!("{key:?}");
                let cr = &crops[&key];
                let m = MatU8::from_slice(cr.h as usize, cr.w as usize, 1, &cr.pix);
                let (s, p) = free.read(&m);
                t.exact(&format!("{id} fin"), fnv_f32(&free.last_input()), kv["fin"]);
                t.exact(&format!("{id} fout"), fnv_f32(free.last_output()), kv["fout"]);
                t.exact(&format!("{id} free"), hb_gocompat::quote(&s), kv["free"]);
                t.exact(&format!("{id} fp"), hexf(p), kv["fp"]);
                let (n, p, ok) = plain.read_gray(&m);
                t.exact(&format!("{id} plain"), format!("{n} {ok}"), &format!("{} {}", kv["cn"], kv["cok"]));
                t.exact(&format!("{id} cp"), hexf(p), kv["cp"]);
                let (n, p, ok) = rost.read_gray(&m);
                t.exact(&format!("{id} roster"), format!("{n} {ok}"), &format!("{} {}", kv["rn"], kv["rok"]));
                t.float(&format!("{id} rp"), p, kv["rp"], 1e-12);
                let (n, p, ok, dig) = pp.read_gray(&m, &roster);
                t.exact(&format!("{id} pin"), fnv_f32(&pp.last_input()), kv["pin"]);
                t.exact(&format!("{id} pout"), fnv_f32(pp.last_output()), kv["pout"]);
                t.exact(&format!("{id} pp"), format!("{n} {ok} {dig}"), &format!("{} {} {}", kv["pn"], kv["pok"], kv["pdig"]));
                t.float(&format!("{id} ppp"), p, kv["pp"], 1e-12);
                let (n, p, ok) = len.read_gray(&m);
                t.exact(&format!("{id} lenient"), format!("{n} {ok}"), &format!("{} {}", kv["ln"], kv["lok"]));
                t.float(&format!("{id} lp"), p, kv["lp"], 1e-12);
            }
            "learn" => {
                let got = hb_gocompat::json_marshal(rost.learn.as_ref().unwrap()).unwrap();
                let got = String::from_utf8(got).unwrap();
                if got == rest {
                    t.same += 1;
                } else {
                    // tolerate last-bit differences only
                    let v = hb_testutil::compare_json(rest, &got, 1e-12);
                    t.notes.push(format!("learn: {v:?}"));
                    if matches!(v, hb_testutil::Verdict::Diff(_)) { t.diff += 1 } else { t.close += 1 }
                }
            }
            _ => panic!("unknown golden line {tag}"),
        }
    }
    eprintln!(
        "[{backend}] {ncrops} crops: values same {} close {} diff {}; number boxes same {} diff {}",
        t.same, t.close, t.diff, boxes.same, boxes.diff
    );
    for n in t.notes.iter().chain(&boxes.notes) {
        eprintln!("  {n}");
    }
    assert_eq!(boxes.diff, 0);
    Some(t)
}

#[test]
fn golden_ort_cpu() {
    let Some(t) = replay(hb_infer::ORT_CPU) else {
        eprintln!("skipped: goldens, fixture or models missing");
        return;
    };
    assert_eq!(t.diff, 0);
}

/// CoreML: Go and Rust use the same ONNX Runtime with the CoreML EP; differences are
/// reported, not asserted (CoreML's compute-unit placement is not under our control).
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
fn golden_coreml() {
    let Some(t) = replay(hb_infer::COREML) else {
        eprintln!("skipped: CoreML goldens, fixture or models missing");
        return;
    };
    if t.diff != 0 {
        eprintln!("CoreML: {} values differ from Go", t.diff);
    }
}
