//! Run time estimates of the steps. A step takes about factor × video seconds; the factor starts
//! from a rough default and is learned from the steps run on this machine (`hb step` measures
//! them), so the estimates follow the speed of the computer and the detection backend.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use anyhow::Result;
use serde::{Deserialize, Serialize};

use hb_gocompat::join_path;
use hb_rundir::Run;

use super::{AUTO, Status, gotime};

/// guess: fixed seconds plus seconds per video second, before anything was measured.
struct Guess {
    fixed: f64,
    factor: f64,
}

/// Measured on an Intel i5-8500B (CPU detection, profile mittel), 5 min of video; Apple Silicon
/// is faster, the learned factors take over after the first run.
fn default_time(name: &str) -> Option<Guess> {
    let (fixed, factor) = match name {
        "keyframes" => (20.0, 0.05),
        "solve" => (10.0, 0.0),
        "track" => (10.0, 0.1),
        "detect" => (30.0, 4.3),
        "players" => (20.0, 0.75),
        "ball" => (2.0, 0.005),
        "scoreboard" => (10.0, 0.1),
        "goals" => (5.0, 0.16),
        // SAM 3.1 on ~40 frames per goal, about 1 s per frame (M6)
        "corners" => (10.0, 0.6),
        "phases" => (1.0, 0.001),
        "stats" => (1.0, 0.006),
        "scenes" => (1.0, 0.001),
        _ => return None,
    };
    Some(Guess { fixed, factor })
}

/// learned is the measured factor of a step (EWMA over the last runs).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Learned {
    /// seconds per video second
    #[serde(default, deserialize_with = "gotime::null_default")]
    pub factor: f64,
    /// number of measurements
    #[serde(default, deserialize_with = "gotime::null_default")]
    pub n: i64,
}

/// os.UserConfigDir.
fn user_config_dir() -> Option<String> {
    if cfg!(windows) {
        return std::env::var("AppData").ok().filter(|s| !s.is_empty());
    }
    let home = std::env::var("HOME").ok().filter(|s| !s.is_empty());
    if cfg!(target_os = "macos") {
        return home.map(|h| format!("{h}/Library/Application Support"));
    }
    if let Ok(x) = std::env::var("XDG_CONFIG_HOME")
        && !x.is_empty()
    {
        if !Path::new(&x).is_absolute() {
            return None;
        }
        return Some(x);
    }
    home.map(|h| format!("{h}/.config"))
}

#[cfg(test)]
thread_local! {
    /// SPIELWERK_TIMES for one test thread (setting the environment races with parallel tests).
    pub(crate) static TIMES_OVERRIDE: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// timesFile: per machine, next to the viewer settings; SPIELWERK_TIMES overrides it (tests).
fn times_file() -> String {
    #[cfg(test)]
    if let Some(p) = TIMES_OVERRIDE.with(|t| t.borrow().clone()) {
        return p;
    }
    if let Ok(p) = std::env::var("SPIELWERK_TIMES")
        && !p.is_empty()
    {
        return p;
    }
    match user_config_dir() {
        Some(dir) => join_path(&join_path(&dir, "TeamWERK-VideoAnalyse"), "laufzeiten.json"),
        None => String::new(),
    }
}

pub(crate) fn load_times() -> BTreeMap<String, Learned> {
    let p = times_file();
    if !p.is_empty()
        && let Ok(b) = fs::read(&p)
        && let Ok(m) = serde_json::from_slice::<Option<BTreeMap<String, Learned>>>(&b)
    {
        return m.unwrap_or_default();
    }
    BTreeMap::new()
}

/// Estimate: seconds a step takes for video_s seconds of video; the bool tells whether it comes
/// from measurements on this machine.
pub fn estimate(name: &str, video_s: f64, times: &BTreeMap<String, Learned>) -> (f64, bool) {
    if let Some(l) = times.get(name)
        && l.n > 0
    {
        return (go_max(1.0, l.factor * video_s), true);
    }
    match default_time(name) {
        Some(g) => (g.fixed + g.factor * video_s, false),
        None => (0.0, false),
    }
}

/// Go's builtin max for floats (NaN wins).
fn go_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() { f64::NAN } else { a.max(b) }
}

fn go_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() { f64::NAN } else { a.min(b) }
}

/// learn adds a measurement: seconds for video_s seconds of video.
fn learn(name: &str, seconds: f64, video_s: f64) -> Result<()> {
    let p = times_file();
    if p.is_empty() || video_s < 1.0 || seconds <= 0.0 {
        return Ok(());
    }
    let mut m = load_times();
    let f = seconds / video_s;
    let mut l = m.get(name).cloned().unwrap_or_default();
    if l.n == 0 {
        l.factor = f;
    } else {
        l.factor = 0.5 * l.factor + 0.5 * f; // recent runs count most (backend, machine load)
    }
    l.n += 1;
    m.insert(name.to_string(), l);
    let mut b = hb_gocompat::json_marshal_indent(&m, "  ")?;
    b.push(b'\n');
    if let Some(parent) = Path::new(&p).parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    let tmp = format!("{p}.tmp");
    fs::write(&tmp, b)?;
    fs::rename(&tmp, &p)?;
    Ok(())
}

/// VideoSeconds: length of the analysed range of a run.
pub fn video_seconds(run: &Run) -> f64 {
    let mut end = 0.0;
    if run.video.fps > 0.0 {
        end = run.video.frame_count as f64 / run.video.fps;
    }
    if let Some(e) = run.end_s
        && e < end
    {
        end = e;
    }
    go_max(0.0, end - run.start())
}

/// FinishStep is called after a step ran successfully through `hb step`: it remembers the inputs
/// and the run time, and learns the speed. progress0 is the part done before (detect resumes).
pub fn finish_step(dir: &str, name: &str, seconds: f64, progress0: f64) -> Result<()> {
    let run = hb_rundir::load(dir)?;
    super::graph::record_step_secs(dir, &run.video.path, name, seconds)?;
    learn(name, seconds, video_seconds(&run) * (1.0 - go_min(progress0, 0.99)))
}

/// addEstimates fills the estimates of the steps still to do and the sum.
pub(crate) fn add_estimates(dir: &str, run: &Run, st: &mut Status) {
    let times = load_times();
    let recs = super::graph::load_records(dir);
    let video_s = video_seconds(run);
    st.video_s = video_s;
    for s in st.steps.iter_mut() {
        if let Some(r) = recs.get(&s.name)
            && r.seconds > 0.0
        {
            s.took_s = r.seconds;
        }
        if s.skip || s.kind != AUTO || (s.done && !s.stale) {
            continue;
        }
        let (mut e, l) = estimate(&s.name, video_s, &times);
        if !s.stale {
            e *= 1.0 - s.progress;
        }
        s.estimate_s = e;
        s.learned = l;
        st.remaining_s += e;
    }
}
