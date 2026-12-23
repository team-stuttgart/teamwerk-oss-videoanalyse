//! Runs the analysis chain step by step, measures the wall-clock time of every step and
//! writes it to timings.json in the run. No OpenCV. Port of internal/analyze.

use std::path::Path;
use std::time::Instant;

use anyhow::Result;
use serde::{Deserialize, Serialize};

/// Step is one stage of the chain.
pub struct Step<'a> {
    pub name: String,
    pub run: Box<dyn FnMut() -> Result<()> + 'a>,
    /// skipped (result already there or not wanted)
    pub skip: bool,
    /// reason for skipping
    pub why: String,
}

/// Timing of one step in timings.json.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Timing {
    pub name: String,
    pub seconds: f64,
    /// seconds per second of video
    pub factor: f64,
    #[serde(default, skip_serializing_if = "hb_gocompat::is_false")]
    pub skipped: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub error: String,
}

/// Report is timings.json.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Report {
    pub format_version: i64,
    pub started: String,
    pub machine: String,
    pub video_seconds: f64,
    #[serde(serialize_with = "hb_gocompat::nil_if_empty", deserialize_with = "hb_gocompat::null_as_empty")]
    pub steps: Vec<Timing>,
    pub total_seconds: f64,
}

/// Go's runtime.GOOS / runtime.GOARCH names.
pub fn go_os_arch() -> String {
    let os = match std::env::consts::OS {
        "macos" => "darwin",
        o => o,
    };
    let arch = match std::env::consts::ARCH {
        "aarch64" => "arm64",
        "x86_64" => "amd64",
        "x86" => "386",
        a => a,
    };
    format!("{os}/{arch}")
}

/// Run executes the steps in order; it stops at the first error (after writing the
/// report). video_s is the length of the analysed video range.
pub fn run(run_dir: impl AsRef<Path>, video_s: f64, machine: &str, steps: Vec<Step>) -> (Report, Result<()>) {
    let mut rep = Report {
        format_version: 1,
        started: chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        video_seconds: video_s,
        machine: format!("{} {}", machine, go_os_arch()),
        ..Default::default()
    };
    let mut run_err: Option<anyhow::Error> = None;
    for mut s in steps {
        if s.skip {
            println!("\n=== {}: übersprungen ({})", s.name, s.why);
            rep.steps.push(Timing { name: s.name, skipped: true, ..Default::default() });
            continue;
        }
        println!("\n=== {}", s.name);
        let t0 = Instant::now();
        let err = (s.run)().err();
        let d = t0.elapsed().as_secs_f64();
        let mut t = Timing { name: s.name.clone(), seconds: round(d), factor: round(d / video_s.max(1e-9)), ..Default::default() };
        let failed = err.is_some();
        if let Some(e) = err {
            t.error = format!("{e:#}");
            run_err = Some(e.context(s.name.clone()));
        }
        rep.steps.push(t);
        rep.total_seconds = round(rep.total_seconds + d);
        println!("=== {}: {}", s.name, dur(d));
        if failed {
            break;
        }
    }
    let mut b = hb_gocompat::json_marshal_indent(&rep, " ").unwrap_or_default();
    b.push(b'\n');
    if let Err(e) = std::fs::write(run_dir.as_ref().join("timings.json"), b)
        && run_err.is_none()
    {
        run_err = Some(e.into());
    }
    print!("{}", rep.table());
    let res = match run_err {
        Some(e) => Err(e),
        None => Ok(()),
    };
    (rep, res)
}

impl Report {
    /// Table renders the timings.
    pub fn table(&self) -> String {
        let mut s = format!("\nLaufzeit ({}, Video {}):\n", self.machine, dur(self.video_seconds));
        s += &format!("  {:<26} {:>10} {:>14}\n", "Schritt", "Zeit", "je s Video");
        for t in &self.steps {
            if t.skipped {
                s += &format!("  {:<26} {:>10}\n", t.name, "–");
            } else if !t.error.is_empty() {
                s += &format!("  {:<26} {:>10} {:>14}  FEHLER: {}\n", t.name, dur(t.seconds), format!("{:.2} s", t.factor), t.error);
            } else {
                s += &format!("  {:<26} {:>10} {:>14}\n", t.name, dur(t.seconds), format!("{:.2} s", t.factor));
            }
        }
        s += &format!(
            "  {:<26} {:>10} {:>14}\n",
            "gesamt",
            dur(self.total_seconds),
            format!("{:.2} s", self.total_seconds / self.video_seconds.max(1e-9))
        );
        s
    }
}

fn round(v: f64) -> f64 {
    (v * 100.0 + 0.5) as i64 as f64 / 100.0
}

fn dur(s: f64) -> String {
    if s < 60.0 {
        return format!("{s:.1} s");
    }
    let m = s as i64 / 60;
    if m < 60 {
        return format!("{} min {:02} s", m, s as i64 % 60);
    }
    format!("{} h {:02} min", m / 60, m % 60)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn run_measures_and_stops_at_error() {
        let dir = tempfile::tempdir().unwrap();
        let ran = RefCell::new(String::new());
        let step = |name: &str, skip: bool, why: &str, fail: bool| {
            let n = name.to_string();
            let ran = &ran;
            Step {
                name: name.into(),
                skip,
                why: why.into(),
                run: Box::new(move || {
                    ran.borrow_mut().push_str(&n);
                    if fail { Err(anyhow::anyhow!("kaputt")) } else { Ok(()) }
                }),
            }
        };
        let steps = vec![step("a", false, "", false), step("b", true, "vorhanden", false), step("c", false, "", true), step("d", false, "", false)];
        let (rep, err) = run(dir.path(), 120.0, "Test", steps);
        let err = err.unwrap_err();
        assert!(format!("{err:#}").contains("c: kaputt"), "error {err:#}");
        assert_eq!(*ran.borrow(), "ac");
        let b = std::fs::read(dir.path().join("timings.json")).unwrap();
        assert_eq!(*b.last().unwrap(), b'\n');
        let r: Report = serde_json::from_slice(&b).unwrap();
        assert!(r.steps.len() == 3 && r.steps[1].skipped && !r.steps[2].error.is_empty() && r.video_seconds == 120.0, "report {r:?}");
        assert!(rep.table().contains("FEHLER: kaputt"), "table:\n{}", rep.table());
    }

    #[test]
    fn json_and_table_format() {
        let rep = Report {
            format_version: 1,
            started: "2026-12-13T10:00:00+01:00".into(),
            machine: "M2 darwin/arm64".into(),
            video_seconds: 1800.0,
            steps: vec![
                Timing { name: "detect".into(), seconds: 3725.5, factor: 2.07, ..Default::default() },
                Timing { name: "teams".into(), skipped: true, ..Default::default() },
                Timing { name: "players".into(), seconds: 75.25, factor: 0.04, error: "x".into(), ..Default::default() },
            ],
            total_seconds: 3800.75,
        };
        let s = String::from_utf8(hb_gocompat::json_marshal_indent(&rep, " ").unwrap()).unwrap();
        // expected output of Go's json.MarshalIndent and Report.Table for the same report
        assert_eq!(s, "{\n \"format_version\": 1,\n \"started\": \"2026-12-13T10:00:00+01:00\",\n \"machine\": \"M2 darwin/arm64\",\n \"video_seconds\": 1800,\n \"steps\": [\n  {\n   \"name\": \"detect\",\n   \"seconds\": 3725.5,\n   \"factor\": 2.07\n  },\n  {\n   \"name\": \"teams\",\n   \"seconds\": 0,\n   \"factor\": 0,\n   \"skipped\": true\n  },\n  {\n   \"name\": \"players\",\n   \"seconds\": 75.25,\n   \"factor\": 0.04,\n   \"error\": \"x\"\n  }\n ],\n \"total_seconds\": 3800.75\n}");
        assert_eq!(rep.table(), GO_TABLE);
        let empty = Report::default();
        assert!(String::from_utf8(hb_gocompat::json_marshal(&empty).unwrap()).unwrap().contains("\"steps\":null"));
    }

    // printed by Go: fmt.Printf("%q", rep.Table())
    const GO_TABLE: &str = "\nLaufzeit (M2 darwin/arm64, Video 30 min 00 s):\n  Schritt                          Zeit     je s Video\n  detect                     1 h 02 min         2.07 s\n  teams                               –\n  players                    1 min 15 s         0.04 s  FEHLER: x\n  gesamt                     1 h 03 min         2.11 s\n";
}
