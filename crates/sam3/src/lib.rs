//! Runs the SAM 3.1 helper hb-sam3 (Swift + MLX, Apple Silicon) and reads its detections.
//! The helper comes embedded in the Apple-Silicon build of hb (crate hb_assets); $HB_SAM3
//! overrides its path (tests use a fake helper). No OpenCV. Port of internal/sam3.

use std::collections::BTreeSet;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Command, ExitStatus, Stdio};

use anyhow::{Result, anyhow};

use hb_usererr::user_err;

/// Det is one detection: frame (decode order from 0), time, box in image pixels, score.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Det {
    pub frame: i64,
    pub time_s: f64,
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
    pub score: f64,
}

impl Det {
    /// Center of the box.
    pub fn center(&self) -> (f64, f64) {
        ((self.x1 + self.x2) / 2.0, (self.y1 + self.y2) / 2.0)
    }
}

fn env_nonempty(k: &str) -> Option<String> {
    std::env::var(k).ok().filter(|v| !v.is_empty())
}

/// Helper returns the path of hb-sam3.
pub fn helper() -> Result<PathBuf> {
    if let Some(p) = env_nonempty("HB_SAM3") {
        return Ok(PathBuf::from(p));
    }
    match hb_assets::dir()? {
        None => Err(user_err!("SAM 3.1 gibt es nur in der Apple-Silicon-Datei von hb (make m2)")),
        Some(dir) => Ok(dir.join("hb-sam3")),
    }
}

/// Weights is the directory of the SAM 3.1 weights (filled by `hb setup`).
pub fn weights() -> PathBuf {
    hb_modeldir::dir().join("sam3.1")
}

/// Query describes one detection pass over a frame range.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Query {
    pub video: String,
    /// frame range (to < 0: to the end)
    pub from: i64,
    pub to: i64,
    pub step: i64,
    pub text: String,
    pub threshold: f64,
    /// Only: these frames instead of from, to and step (an ai-connector only, package
    /// detectapi; None: the range).
    pub only: Option<BTreeSet<i64>>,
}

/// Go's `(*exec.ExitError).Error()` text of a failed process.
fn exit_text(st: ExitStatus) -> String {
    if let Some(c) = st.code() {
        return format!("exit status {c}");
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(s) = st.signal() {
            return format!("signal: {}", signal_name(s));
        }
    }
    st.to_string()
}

#[cfg(unix)]
fn signal_name(s: i32) -> String {
    match s {
        1 => "hangup".into(),
        2 => "interrupt".into(),
        6 => "abort trap".into(),
        9 => "killed".into(),
        11 => "segmentation fault".into(),
        13 => "broken pipe".into(),
        15 => "terminated".into(),
        n => format!("signal {n}"),
    }
}

/// Detect runs the helper and calls f for every detection as it arrives; the helper's
/// progress goes to stderr.
pub fn detect(q: &Query, mut f: impl FnMut(Det) -> Result<()>) -> Result<()> {
    let helper = helper()?;
    if std::fs::metadata(weights().join("model.safetensors")).is_err() && env_nonempty("HB_SAM3").is_none() {
        return Err(user_err!("SAM-3.1-Gewichte fehlen in {} (hb setup)", weights().display()));
    }
    let mut args: Vec<String> = vec![
        "detect".into(),
        "--weights".into(),
        weights().display().to_string(),
        "--video".into(),
        q.video.clone(),
        "--from".into(),
        q.from.to_string(),
        "--step".into(),
        q.step.max(1).to_string(),
        "--text".into(),
        q.text.clone(),
        "--threshold".into(),
        format!("{:.3}", q.threshold),
    ];
    if q.to >= 0 {
        args.push("--to".into());
        args.push(q.to.to_string());
    }
    let mut child = Command::new(&helper)
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .map_err(|e| anyhow!("hb-sam3 nicht startbar: {e}"))?;
    let out = child.stdout.take().expect("stdout piped");
    let mut ferr: Option<anyhow::Error> = None;
    let mut serr: Option<anyhow::Error> = None;
    for line in BufReader::new(out).lines() {
        let line = match line {
            Ok(l) => l,
            Err(e) => {
                serr = Some(e.into());
                break;
            }
        };
        let line = line.trim();
        if line.is_empty() || line.starts_with("frame,") || ferr.is_some() {
            continue;
        }
        match parse(line) {
            Ok(d) => {
                if let Err(e) = f(d) {
                    ferr = Some(e);
                }
            }
            Err(e) => ferr = Some(e),
        }
    }
    let werr = child.wait();
    if let Some(e) = ferr {
        return Err(e);
    }
    match werr {
        Err(e) => return Err(anyhow!("hb-sam3: {e}")),
        Ok(st) if !st.success() => return Err(anyhow!("hb-sam3: {}", exit_text(st))),
        Ok(_) => {}
    }
    match serr {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

fn parse(line: &str) -> Result<Det> {
    let bad = || anyhow!("hb-sam3: unerwartete Zeile {}", hb_gocompat::quote(line));
    let f: Vec<&str> = line.split(',').collect();
    if f.len() != 7 {
        return Err(bad());
    }
    let mut v = [0.0f64; 7];
    for (i, s) in f.iter().enumerate() {
        v[i] = s.parse::<f64>().map_err(|_| bad())?;
    }
    Ok(Det { frame: v[0] as i64, time_s: v[1], x1: v[2], y1: v[3], x2: v[4], y2: v[5], score: v[6] })
}

/// Bench runs the helper's benchmark on a few frames and returns its result line.
pub fn bench(video: &str, from: i64, frames: i64) -> Result<String> {
    let helper = helper()?;
    let out = Command::new(&helper)
        .args(["bench", "--weights", &weights().display().to_string(), "--video", video, "--from", &from.to_string(), "--frames", &frames.to_string()])
        .stdin(Stdio::null())
        .stderr(Stdio::inherit())
        .output()
        .map_err(|e| anyhow!("hb-sam3 bench: {e}"))?;
    if !out.status.success() {
        return Err(anyhow!("hb-sam3 bench: {}", exit_text(out.status)));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::sync::Mutex;

    // the tests set HB_SAM3 for the whole process
    static ENV: Mutex<()> = Mutex::new(());

    fn write_exec(p: &std::path::Path, body: &str) {
        std::fs::write(p, body).unwrap();
        std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[test]
    fn detect_with_fake_helper() {
        let _g = ENV.lock().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path().display().to_string();
        let fake = dir.path().join("hb-sam3");
        // prints its arguments to a file and two detections
        write_exec(
            &fake,
            &format!(
                "#!/bin/sh\necho \"$@\" > {d}/args\necho \"frame,time_s,x1,y1,x2,y2,score\"\necho \"10,0.4000,100.0,200.0,120.0,220.0,0.812\"\necho \"15,0.6000,300.0,400.0,330.0,428.0,0.550\"\necho \"progress\" >&2\n"
            ),
        );
        unsafe { std::env::set_var("HB_SAM3", &fake) };
        let mut got = Vec::new();
        let q = Query { video: "v.mp4".into(), from: 5, to: -1, step: 5, text: "ball".into(), threshold: 0.5, only: None };
        detect(&q, |det| {
            got.push(det);
            Ok(())
        })
        .unwrap();
        assert!(got.len() == 2 && got[0].frame == 10 && got[1].score == 0.55, "detections {got:?}");
        assert_eq!(got[0].center(), (110.0, 210.0));
        let args = std::fs::read_to_string(dir.path().join("args")).unwrap();
        let want = format!("detect --weights {} --video v.mp4 --from 5 --step 5 --text ball --threshold 0.500\n", weights().display());
        assert_eq!(args, want);
    }

    #[test]
    fn detect_helper_failure() {
        let _g = ENV.lock().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let fake = dir.path().join("hb-sam3");
        write_exec(&fake, "#!/bin/sh\necho kaputt >&2\nexit 1\n");
        unsafe { std::env::set_var("HB_SAM3", &fake) };
        let q = Query { video: "v".into(), to: -1, step: 1, text: "ball".into(), ..Default::default() };
        let e = detect(&q, |_| Ok(())).unwrap_err();
        assert_eq!(e.to_string(), "hb-sam3: exit status 1");
    }

    #[test]
    fn parse_rejects() {
        assert_eq!(parse("1,2").unwrap_err().to_string(), "hb-sam3: unerwartete Zeile \"1,2\"");
        assert!(parse("1,2,3,4,5,6,x").is_err());
    }
}
