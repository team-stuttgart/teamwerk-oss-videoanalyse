//! The hb_vision video wrappers keep hb_video's semantics: frames read through
//! `open_reader` / `new_frame_source` (with the fixture's real poses.csv for exact
//! seeking) give the frame numbers, times and pixel hashes the Go tool's
//! cv::VideoCapture gave. Goldens: hb_video's local goldens (`../video/testdata/local`,
//! git-ignored, dumped from OpenCV) and the Leonberg fixture; skipped when missing.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use hb_vision::MatU8;

fn video_local() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../video/testdata/local")
}

fn fixture() -> Option<(PathBuf, PathBuf, String)> {
    let p = std::fs::read_to_string(video_local().join("main.path")).ok()?;
    let p = PathBuf::from(p.trim());
    let run = hb_testutil::fixture_run()?;
    let ops = std::fs::read_to_string(video_local().join("main.ops")).ok()?;
    (p.exists() && run.join("poses.csv").exists()).then_some((p, run.join("poses.csv"), ops))
}

fn fnv(m: &MatU8) -> String {
    let mut h: u64 = 1469598103934665603;
    for &b in m.data() {
        h ^= b as u64;
        h = h.wrapping_mul(1099511628211);
    }
    format!("{h:016x}")
}

fn parse(line: &str) -> HashMap<&str, &str> {
    line.split(' ').filter_map(|kv| kv.split_once('=')).collect()
}

#[test]
fn reader_matches_go() {
    let Some((path, poses, ops)) = fixture() else {
        eprintln!("skipped: Leonberg fixture or hb_video goldens missing");
        return;
    };
    let path = path.to_str().unwrap();
    let ops: Vec<HashMap<&str, &str>> = ops.lines().map(parse).collect();

    // read_at with the frame times of the real poses.csv (Go Reader.readAtTime)
    let mut r = hb_vision::open_reader(path).unwrap();
    r.load_frame_times(poses.to_str().unwrap()).unwrap();
    let mut n = 0;
    for kv in ops.iter().filter(|kv| kv["op"] == "readattime" && kv["ok"] == "1") {
        let frame: i64 = kv["frame"].parse().unwrap();
        let (t, img) = r.read_at(frame).unwrap();
        assert_eq!(t, kv["ft"].parse::<f64>().unwrap(), "frame {frame}");
        assert_eq!(fnv(&img), kv["hash"], "frame {frame}");
        n += 1;
    }
    assert!(n >= 5);

    // frames(): sequential from the start; the first op=read lines are frames 0, 1, ...
    let want: Vec<&HashMap<&str, &str>> = ops.iter().filter(|kv| kv["op"] == "read").take(40).collect();
    let mut r = hb_vision::open_reader(path).unwrap();
    let mut got = Vec::new();
    r.frames(None, Some(1.2), 3, |f, t, img| {
        got.push((f, t, fnv(img)));
        Ok(())
    })
    .unwrap();
    let exp: Vec<(i64, f64, String)> = want
        .iter()
        .enumerate()
        .map(|(i, kv)| (i as i64, kv["msec"].parse::<f64>().unwrap() / 1000.0, kv["hash"].to_string()))
        .filter(|e| e.1 < 1.2 - 1e-6)
        .step_by(3)
        .collect();
    assert!(exp.len() >= 10);
    assert_eq!(got, exp);

    // FrameSource: random access through the cache
    let mut fs = hb_vision::new_frame_source(path, 8).unwrap();
    for f in [20i64, 5, 33, 6] {
        let (t, img) = fs.get(f).unwrap();
        assert_eq!(t * 1000.0, want[f as usize]["msec"].parse::<f64>().unwrap(), "frame {f}");
        assert_eq!(fnv(img), want[f as usize]["hash"], "frame {f}");
    }

    // FrameSource with the frame times: seeks by time land on the same frames as read_at
    let mut fs = hb_vision::new_frame_source(path, 8).unwrap();
    fs.load_frame_times(poses.to_str().unwrap()).unwrap();
    for kv in ops.iter().filter(|kv| kv["op"] == "readattime" && kv["ok"] == "1") {
        let frame: i64 = kv["frame"].parse().unwrap();
        let (t, img) = fs.get(frame).unwrap();
        assert_eq!(t, kv["ft"].parse::<f64>().unwrap(), "frame {frame}");
        assert_eq!(fnv(img), kv["hash"], "frame {frame}");
    }

    // probe = run.json video block
    let run = hb_testutil::fixture_run().unwrap();
    if let Ok(rd) = hb_rundir::load(&run) {
        assert_eq!(hb_vision::probe(path).unwrap(), rd.video);
    }
}

/// A real video with a variable frame rate (HB_VFR_RUN = run dir): FrameSource seeks with
/// the frame times return the frames a sequential read numbers so.
#[test]
fn frame_source_seeks_vfr_runs() {
    let Ok(dir) = std::env::var("HB_VFR_RUN") else { return };
    let run = hb_rundir::load(&dir).unwrap();
    let poses = run.poses_csv().to_string_lossy().to_string();
    let n = run.video.frame_count;
    let want: Vec<i64> = [0.1, 0.45, 0.499, 0.501, 0.8, 0.997].iter().map(|x| (x * n as f64) as i64).collect();
    let mut seq = HashMap::new();
    let mut r = hb_vision::open_reader(&run.video.path).unwrap();
    r.frames(None, None, 1, |f, t, img| {
        if want.contains(&f) {
            seq.insert(f, (t, fnv(img)));
        }
        Ok(())
    })
    .unwrap();
    let mut fs = hb_vision::new_frame_source(&run.video.path, 4).unwrap();
    fs.load_frame_times(&poses).unwrap();
    assert_eq!(fs.frame_count, n);
    for &f in want.iter().rev() {
        let (t, img) = fs.get(f).unwrap();
        assert_eq!((t, fnv(img)), seq[&f], "frame {f}");
    }
    // the last frame of the last part is readable
    fs.get(n - 1).unwrap();
}
