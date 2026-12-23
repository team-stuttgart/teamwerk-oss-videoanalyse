//! Reader / Probe / FrameSource / Writer tests. The fixture-based ones use the local
//! goldens of golden.rs (skipped when missing); the writer and probe-vs-ffprobe tests make
//! their own clips with ffmpeg (skipped when ffmpeg is not installed).

#![allow(dead_code, unused_imports)] // helpers used by the macOS-only tests

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use hb_cv::MatU8;
use hb_video::{Capture, FrameSource, Reader, Writer, mp4};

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

fn tmpdir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("hb_video_{tag}_{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn have_ffmpeg() -> bool {
    Command::new("ffprobe").arg("-version").output().is_ok() && Command::new("ffmpeg").arg("-version").output().is_ok()
}

fn ffprobe_rates(path: &Path) -> (String, String) {
    let out = Command::new("ffprobe")
        .args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=r_frame_rate,avg_frame_rate", "-of", "csv=p=0"])
        .arg(path)
        .output()
        .unwrap();
    let s = String::from_utf8(out.stdout).unwrap();
    let f: Vec<&str> = s.trim().split(',').collect();
    (f[0].to_string(), f[1].to_string())
}

/// Go Reader.readAtTime on the frame times of poses.csv (goldens: op=readattime).
#[cfg(target_os = "macos")]
#[test]
fn read_at_time_matches_go() {
    let Some(path) = video("main") else { return };
    let ops = std::fs::read_to_string(local().join("main.ops")).unwrap();
    let cases: Vec<HashMap<&str, &str>> =
        ops.lines().map(parse).filter(|kv| kv["op"] == "readattime").collect();
    assert!(!cases.is_empty());
    let dir = tmpdir("poses");
    let csv = dir.join("poses.csv");
    let mut s = String::from("frame,time_s\n");
    for kv in &cases {
        s += &format!("{},{}\n", kv["frame"], kv["t"]);
    }
    std::fs::write(&csv, s).unwrap();
    let mut r = Reader::open(path.to_str().unwrap()).unwrap();
    r.load_frame_times(csv.to_str().unwrap()).unwrap();
    for kv in &cases {
        let frame: i64 = kv["frame"].parse().unwrap();
        let res = r.read_at(frame);
        assert_eq!(res.is_ok(), kv["ok"] == "1", "frame {frame}");
        if let Ok((t, img)) = res {
            assert_eq!(t, kv["ft"].parse::<f64>().unwrap(), "frame {frame}");
            assert_eq!(format!("{:016x}", fnv(&img)), kv["hash"], "frame {frame}");
        }
    }
    // without frame times: seek by frame number (AVFoundation positions by time x mean rate)
    let mut r = Reader::open(path.to_str().unwrap()).unwrap();
    let (t, _) = r.read_at(1).unwrap();
    assert_eq!(t, 34.482758620689658 / 1000.0);
    let e = r.read_at(1740).unwrap_err();
    assert_eq!(e.to_string(), format!("Frame 1740 konnte nicht exakt angesteuert werden: {}", path.display()));
    assert!(hb_usererr::is(&e));
    // read_span: first frame exact, then sequential
    let (ts, imgs) = r.read_span(0, 3).unwrap();
    assert_eq!(ts, vec![0.0, 0.044, 0.077333333333333323]);
    assert_eq!(imgs.len(), 3);
}

/// Reader.frames: sequential frame numbers / times / pixels as in the goldens.
#[cfg(target_os = "macos")]
#[test]
fn frames_sequential() {
    let Some(path) = video("main") else { return };
    let ops = std::fs::read_to_string(local().join("main.ops")).unwrap();
    // the first 40 op=read lines are frames 0..39
    let want: Vec<HashMap<&str, &str>> = ops.lines().map(parse).filter(|kv| kv["op"] == "read").take(40).collect();
    let mut r = Reader::open(path.to_str().unwrap()).unwrap();
    let mut got = vec![];
    r.frames(Some(0.3), Some(1.0), 2, |f, t, img| {
        got.push((f, t, fnv(img)));
        Ok(())
    })
    .unwrap();
    // frames with 0.3 <= t < 1.0, every 2nd from the first one
    let exp: Vec<(i64, f64, u64)> = want
        .iter()
        .enumerate()
        .map(|(i, kv)| (i as i64, kv["msec"].parse::<f64>().unwrap() / 1000.0, u64::from_str_radix(kv["hash"], 16).unwrap()))
        .filter(|e| e.1 >= 0.3 - 1e-6 && e.1 < 1.0 - 1e-6)
        .collect();
    let exp: Vec<_> = exp.iter().step_by(2).copied().collect();
    assert_eq!(got, exp);
    // an error from the callback stops the iteration
    let mut r = Reader::open(path.to_str().unwrap()).unwrap();
    let mut n = 0;
    let err = r.frames(None, None, 1, |_, _, _| {
        n += 1;
        if n == 3 { anyhow::bail!("stop") } else { Ok(()) }
    });
    assert_eq!(err.unwrap_err().to_string(), "stop");
}

#[cfg(target_os = "macos")]
#[test]
fn frame_source() {
    let Some(path) = video("main") else { return };
    let ops = std::fs::read_to_string(local().join("main.ops")).unwrap();
    let want: Vec<HashMap<&str, &str>> = ops.lines().map(parse).filter(|kv| kv["op"] == "read").take(40).collect();
    let mut fs = FrameSource::new(path.to_str().unwrap(), 10).unwrap();
    assert_eq!(fs.frame_count, 51753);
    for f in [35i64, 30, 39, 12] {
        let (t, img) = fs.get(f).unwrap();
        let kv = &want[f as usize];
        assert_eq!(t * 1000.0, kv["msec"].parse::<f64>().unwrap(), "frame {f}");
        assert_eq!(format!("{:016x}", fnv(img)), kv["hash"], "frame {f}");
    }
    // 12 was evicted (cache 10, sequential reads 0..39) and needed a seek
    assert_eq!(fs.seeks, 1);
    assert_eq!(fs.frame_at_time(1.0, 30.0), 30);
}

/// Probe gives what the Go tool stored in run.json for the fixture.
#[cfg(target_os = "macos")]
#[test]
fn probe_fixture() {
    let Some(path) = video("main") else { return };
    let run = std::env::var("HOME").unwrap() + "/hb/m2/runs/leonberg-2026-09-20-h1/run.json";
    let Ok(run) = hb_rundir::load(Path::new(&run).parent().unwrap()) else { return };
    let info = hb_video::probe(path.to_str().unwrap()).unwrap();
    assert_eq!(info, run.video);
}

/// Container rates against ffprobe on the fixtures and on generated clips.
#[test]
fn rates_vs_ffprobe() {
    if !have_ffmpeg() {
        return;
    }
    let dir = tmpdir("rates");
    let mut files: Vec<PathBuf> = ["main", "tracking"].iter().filter_map(|n| video(n)).collect();
    let mk = |name: &str, args: &[&str]| -> PathBuf {
        let p = dir.join(name);
        let st = Command::new("ffmpeg")
            .args(["-y", "-v", "error"])
            .args(args)
            .arg(&p)
            .status()
            .unwrap();
        assert!(st.success(), "{name}");
        p
    };
    let src = ["-f", "lavfi", "-i", "testsrc2=size=320x240:rate=30000/1001:duration=4"];
    files.push(mk("ntsc.mp4", &[&src[..], &["-c:v", "libx264", "-pix_fmt", "yuv420p"]].concat()));
    files.push(mk("pal.mp4", &["-f", "lavfi", "-i", "testsrc2=size=320x240:rate=25:duration=3", "-c:v", "libx264", "-pix_fmt", "yuv420p"]));
    files.push(mk("ntsc.mov", &[&src[..], &["-c:v", "mpeg4"]].concat()));
    // variable frame rate: drop 2 of every 50 frames, keep timestamps
    files.push(mk(
        "vfr.mp4",
        &["-f", "lavfi", "-i", "testsrc2=size=320x240:rate=30:duration=10", "-vf", "select='lt(mod(n\\,50)\\,48)'", "-fps_mode", "vfr", "-c:v", "libx264", "-pix_fmt", "yuv420p"],
    ));
    files.push(mk(
        "vfr_bframes.mp4",
        &["-f", "lavfi", "-i", "testsrc2=size=320x240:rate=60:duration=6", "-vf", "select='not(mod(n\\,7))+not(mod(n\\,3))'", "-fps_mode", "vfr", "-c:v", "libx264", "-bf", "3", "-pix_fmt", "yuv420p"],
    ));
    files.push(mk(
        "vfr_ntsc_90k.mp4",
        &["-f", "lavfi", "-i", "testsrc2=size=320x240:rate=30000/1001:duration=10", "-vf", "select='lt(mod(n\\,61)\\,59)'", "-fps_mode", "vfr", "-video_track_timescale", "90000", "-c:v", "libx264", "-pix_fmt", "yuv420p"],
    ));
    // jittered timestamps (no common duration), 1/90000 time base
    files.push(mk(
        "jitter.mp4",
        &["-f", "lavfi", "-i", "testsrc2=size=320x240:rate=25:duration=8", "-vf", "setpts='(N/25+0.003*sin(N*1.7))/TB'", "-fps_mode", "vfr", "-video_track_timescale", "90000", "-c:v", "libx264", "-pix_fmt", "yuv420p"],
    ));
    let mut bad = vec![];
    for f in &files {
        let (r, a) = mp4::rates(f).expect("mp4 rates");
        let (fr, fa) = ffprobe_rates(f);
        let line = format!("{}: r {r} (ffprobe {fr}), avg {a} (ffprobe {fa})", f.file_name().unwrap().to_string_lossy());
        eprintln!("{line}");
        if r.to_string() != fr || a.to_string() != fa {
            bad.push(line.clone());
        }
        // Go's vfr decision with our rates and with ffprobe's
        let parse = |s: &str| {
            let (n, d) = s.split_once('/').unwrap();
            n.parse::<f64>().unwrap() / d.parse::<f64>().unwrap()
        };
        let vfr = |r: f64, a: f64| (r - a).abs() / r > 1e-3;
        assert_eq!(vfr(r.to_f64(), a.to_f64()), vfr(parse(&fr), parse(&fa)), "{line}");
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert!(bad.is_empty(), "{bad:#?}");
}

fn psnr(a: &MatU8, b: &MatU8) -> f64 {
    let mse: f64 = a.data().iter().zip(b.data()).map(|(x, y)| (*x as f64 - *y as f64).powi(2)).sum::<f64>()
        / a.data().len() as f64;
    10.0 * (255.0f64 * 255.0 / mse.max(1e-12)).log10()
}

fn synthetic(w: usize, h: usize, i: usize) -> MatU8 {
    let mut m = MatU8::new(h, w, 3);
    let d = m.data_mut();
    for y in 0..h {
        for x in 0..w {
            let p = (y * w + x) * 3;
            d[p] = ((x + 2 * i) * 255 / w) as u8;
            d[p + 1] = (y * 255 / h) as u8;
            let v = ((x as f64 + 3.0 * i as f64) / 23.0).sin() * ((y as f64) / 17.0).cos();
            d[p + 2] = (128.0 + 90.0 * v) as u8;
        }
    }
    m
}

/// Writes a short clip and reads it back: frame count, size, timing, PSNR.
#[test]
fn writer_round_trip() {
    let dir = tmpdir("writer");
    let out = dir.join("clip.mp4");
    let (w, h, n) = (320usize, 240usize, 45usize);
    let mut wr = Writer::new(out.to_str().unwrap(), w as i64, h as i64, 30.0).unwrap();
    // wrong size is rejected
    assert_eq!(
        wr.write(&MatU8::new(10, 10, 3)).unwrap_err().to_string(),
        "frame size 10x10 != 320x240"
    );
    for i in 0..n {
        wr.write(&synthetic(w, h, i)).unwrap();
    }
    assert_eq!(wr.count, n as i64);
    wr.close().unwrap();

    let mut cap = Capture::open(&out).expect("read back");
    assert_eq!(cap.get(3), w as f64);
    assert_eq!(cap.get(4), h as f64);
    assert_eq!(cap.get(5), 30.0);
    assert_eq!(cap.get(7), n as f64);
    let mut img = MatU8::default();
    let mut i = 0;
    let mut min_psnr = f64::INFINITY;
    while cap.read(&mut img) {
        assert_eq!((img.cols(), img.rows()), (w, h));
        let t = cap.get(0);
        assert!((t - i as f64 * 1000.0 / 30.0).abs() < 1e-6, "frame {i}: {t} ms");
        let want = synthetic(w, h, i);
        min_psnr = min_psnr.min(psnr(&img, &want));
        if i == 10 {
            let mut mean = [0f64; 3];
            for (k, (a, b)) in img.data().iter().zip(want.data()).enumerate() {
                mean[k % 3] += *a as f64 - *b as f64;
            }
            let np = (w * h) as f64;
            eprintln!("mean diff B/G/R: {:.2} {:.2} {:.2}", mean[0] / np, mean[1] / np, mean[2] / np);
        }
        i += 1;
    }
    eprintln!("writer round trip: {i} frames, min PSNR {min_psnr:.1} dB");
    assert_eq!(i, n);
    assert!(min_psnr > 30.0, "PSNR {min_psnr}");
    if have_ffmpeg() {
        let (r, a) = ffprobe_rates(&out);
        eprintln!("ffprobe on written clip: r {r} avg {a}");
        assert_eq!(r, "30/1");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The ffmpeg fallback backend (used outside macOS/Windows) on the fixture: compares its
/// capture semantics with the OpenCV goldens. Pixels differ (other decoder/conversion),
/// so only timestamps / frame counters / ok flags are counted. Informational.
#[cfg(target_os = "macos")]
#[test]
fn ffmpeg_backend_smoke() {
    if !have_ffmpeg() {
        return;
    }
    for name in ["tracking", "main"] {
        let Some(path) = video(name) else { continue };
        let ops = std::fs::read_to_string(local().join(format!("{name}.ops"))).unwrap();
        let mut cap = hb_video::ffmpeg::Capture::open(&path).expect("open");
        let mut img = MatU8::default();
        let (mut same, mut total, mut px_close, mut px_total) = (0, 0, 0, 0);
        let num = |s: &str| if s == "nan" { f64::NAN } else { s.parse::<f64>().unwrap() };
        let eq = |a: f64, b: f64| (a - b).abs() < 1e-6 || (a.is_nan() && b.is_nan());
        for line in ops.lines() {
            let kv = parse(line);
            let ok = match kv["op"] {
                "get" => true,
                "read" => {
                    let ok = cap.read(&mut img);
                    if ok && kv.contains_key("raw") {
                        let g = std::fs::read(local().join(kv["raw"])).unwrap();
                        let gm = MatU8::from_vec(img.rows(), img.cols(), 3, g);
                        px_total += 1;
                        if psnr(&gm, &img) > 30.0 {
                            px_close += 1;
                        }
                    }
                    ok
                }
                "grab" => cap.grab(),
                "retrieve" => cap.retrieve(&mut img),
                "set" => cap.set(num(kv["prop"]) as i32, num(kv["val"])),
                _ => continue,
            };
            total += 1;
            let mut s = kv.get("ok").is_none_or(|o| (*o == "1") == ok);
            if let (Some(ms), Some(pos)) = (kv.get("msec"), kv.get("pos")) {
                s &= eq(cap.get(0), num(ms)) && eq(cap.get(1), num(pos));
            }
            if s {
                same += 1;
            } else if std::env::var("HB_VIDEO_DEBUG").is_ok() {
                eprintln!("  {line}\n    got ok={ok} msec={} pos={}", cap.get(0), cap.get(1));
            }
        }
        eprintln!("ffmpeg backend {name}: {same}/{total} ops with OpenCV's ok/POS_MSEC/POS_FRAMES; {px_close}/{px_total} frames PSNR > 30 dB vs AVFoundation");
    }
}

/// Round trip of 90 real frames (720p) through the writer: PSNR of the re-encoded video.
#[cfg(target_os = "macos")]
#[test]
fn writer_round_trip_fixture() {
    let Some(path) = video("main") else { return };
    let mut cap = Capture::open(&path).unwrap();
    cap.set(1, 3000.0);
    let mut frames = vec![];
    let mut img = MatU8::default();
    while frames.len() < 90 && cap.read(&mut img) {
        frames.push(img.clone());
    }
    let dir = tmpdir("writer_fixture");
    let out = dir.join("clip.mp4");
    let mut wr = Writer::new(out.to_str().unwrap(), 1280, 720, 30.0).unwrap();
    for f in &frames {
        wr.write(f).unwrap();
    }
    wr.close().unwrap();
    let size = std::fs::metadata(&out).unwrap().len();
    let mut cap = Capture::open(&out).unwrap();
    let (mut i, mut min_psnr, mut sum) = (0, f64::INFINITY, 0.0);
    while cap.read(&mut img) {
        let p = psnr(&img, &frames[i]);
        min_psnr = min_psnr.min(p);
        sum += p;
        i += 1;
    }
    // reference: the Go tool's ffmpeg/libx264 -crf 20 pipe on the same frames
    if have_ffmpeg() {
        let ref_out = dir.join("ref.mp4");
        let mut fw = hb_video::ffmpeg::Writer::new(&ref_out, 1280, 720, 30, 1).unwrap();
        for f in &frames {
            fw.write(f.data()).unwrap();
        }
        fw.finish().unwrap();
        let rsize = std::fs::metadata(&ref_out).unwrap().len();
        let mut rc = Capture::open(&ref_out).unwrap();
        let (mut k, mut rsum) = (0, 0.0);
        let mut m = MatU8::default();
        while rc.read(&mut m) {
            rsum += psnr(&m, &frames[k]);
            k += 1;
        }
        eprintln!("ffmpeg libx264 crf 20 reference: {k} frames, {:.1} kB, PSNR mean {:.1} dB", rsize as f64 / 1000.0, rsum / k as f64);
    }
    eprintln!(
        "writer fixture round trip: {i} frames, {:.1} kB ({:.2} Mbit/s), PSNR mean {:.1} dB, min {min_psnr:.1} dB",
        size as f64 / 1000.0,
        size as f64 * 8.0 / 3.0 / 1e6,
        sum / i as f64
    );
    assert_eq!(i, frames.len());
    assert!(min_psnr > 30.0);
    let _ = std::fs::remove_dir_all(&dir);
}

