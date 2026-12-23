//! `hb phases` (Go run.go).

use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use anyhow::{Result, anyhow};
use hb_usererr::user_err;

use super::*;

/// FormatVersion of phases.json.
pub const FORMAT_VERSION: i64 = 1;

/// File is the content of phases.json.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct File {
    pub format_version: i64,
    pub range_s: [f64; 2],
    pub step_s: f64,
    pub gross_s: f64,
    pub net_s: f64,
    #[serde(deserialize_with = "hb_gocompat::null_as_empty")]
    pub attacks: Vec<Attack>,
    #[serde(deserialize_with = "hb_gocompat::null_as_empty")]
    pub pauses: Vec<Pause>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct GoalsFile {
    #[serde(deserialize_with = "hb_gocompat::null_as_empty")]
    goals: Vec<hb_goals::Goal>,
}

/// Run executes `hb phases`.
pub fn run(run_dir: &str, cfg: &Config) -> Result<File> {
    let run = hb_rundir::load(run_dir)?;
    let ts = hb_tracks::read(run.tracks_csv()).map_err(|e| {
        user_err!("{} fehlt oder ist unlesbar (erst hb players ausführen): {:#}", run.tracks_csv().display(), e)
    })?;
    let from = run.start();
    let to = run.end_s.unwrap_or(run.video.frame_count as f64 / run.video.fps);
    let ss = samples(&ts, from, to, cfg);
    let board = hb_gocompat::join_path(run_dir, "scoreboard.csv");
    let mut anchors = match fs::metadata(&board) {
        Err(e) if e.kind() == ErrorKind::NotFound => {
            println!("Hinweis: keine Anzeigetafel (scoreboard.csv), Pausen werden nicht erkannt");
            Vec::new()
        }
        _ => hb_scenes::consistent_clock(&hb_boardtime::clock_anchors(&hb_boardtime::read_readings(&board)?, 0.05, 6.0)),
    };
    let mut pauses = pauses(&mut anchors, &ss, from, to, cfg);
    // part boundaries (change video-parts): pauses without length
    for t in run.part_boundary_times().into_iter().filter(|&t| t > from && t < to) {
        pauses.push(Pause { start_s: round2(t), end_s: round2(t), source: "teil".into(), confidence: 1.0 });
    }
    pauses.sort_by(|a, b| a.start_s.total_cmp(&b.start_s));
    let mut attacks = attacks(&ss, &pauses, cfg);
    let n = move_to_losses(&run, &ts, &mut attacks, from, to)?;
    if n > 0 {
        println!("Angriffsenden auf den Ballverlust gesetzt (Tor oder Kehrtmachen): {n}");
    }
    let f = File {
        format_version: FORMAT_VERSION,
        range_s: [from, to],
        step_s: cfg.step_s,
        gross_s: round2(to - from),
        net_s: round2(net(&pauses, from, to)),
        attacks,
        pauses,
    };
    hb_rundir::write_json(&run.phases_json(), &f)?;
    print_summary(&f, &anchors);
    Ok(f)
}

/// move_to_losses: ball losses from goals.json (if present) and the turnarounds, see at_losses.
fn move_to_losses(run: &hb_rundir::Run, ts: &Set, attacks: &mut [Attack], from: f64, to: f64) -> Result<i64> {
    let mut gl = Vec::new();
    let gp = run.goals_json();
    if let Ok(b) = fs::read(&gp) {
        let gf: GoalsFile = serde_json::from_slice(&b).map_err(|e| anyhow!("{}: {e}", gp.display()))?;
        for g in gf.goals {
            if g.goal_s >= 0.0 {
                gl.push(Loss { side: g.side, at_s: g.goal_s, trigger: g.kind });
            }
        }
    }
    let as_: Vec<hb_patterns::Attack> =
        attacks.iter().map(|a| hb_patterns::Attack { side: a.side.clone(), start_s: a.start_s, end_s: a.end_s }).collect();
    // per half: the teams change ends
    let hs = hb_goals::halves(ts, from, to);
    for h in hs.iter().skip(1) {
        println!("Seitenwechsel bei {:.0} s (Feldspieler)", h.from_s);
    }
    let mut moments = Vec::new();
    for (i, h) in hs.iter().enumerate() {
        let in_half = |t: f64| hb_goals::half_at(&hs, t).is_some_and(|x| std::ptr::eq(x, &hs[i]));
        let ha: Vec<_> = as_.iter().filter(|a| in_half(a.start_s)).cloned().collect();
        let hl: Vec<_> = gl.iter().filter(|l| in_half(l.at_s)).cloned().collect();
        moments.extend(hb_patterns::loss_moments(ts, &ha, &hl, &h.goal_x));
    }
    Ok(at_losses(attacks, &moments))
}

/// Read loads phases.json; None when the file does not exist.
pub fn read(path: impl AsRef<Path>) -> Result<Option<File>> {
    let path = path.as_ref();
    let b = match fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let f: File = serde_json::from_slice(&b).map_err(|e| anyhow!("{}: {e}", path.display()))?;
    Ok(Some(f))
}

fn print_summary(f: &File, anchors: &[ClockAnchor]) {
    let mmss = |s: f64| format!("{}:{:02}", s as i64 / 60, s as i64 % 60);
    println!(
        "Bereich {:.0}–{:.0} s: brutto {}, netto {} ({} Pausen, {} Uhr-Anker)",
        f.range_s[0],
        f.range_s[1],
        mmss(f.gross_s),
        mmss(f.net_s),
        f.pauses.len(),
        anchors.len()
    );
    for p in &f.pauses {
        println!("  Pause   {:6.1}–{:6.1} s  {:<8} {:.2}", p.start_s, p.end_s, p.source, p.confidence);
    }
    let mut sum: BTreeMap<&str, f64> = BTreeMap::new();
    let mut review = 0;
    for a in &f.attacks {
        let mut mark = "";
        if a.needs_review {
            mark = "  prüfen";
            review += 1;
        }
        *sum.entry(a.side.as_str()).or_default() += a.end_s - a.start_s;
        println!(
            "  #{:<3} {:<4} {:6.1}–{:6.1} s  {:5.1} s  {:.2}{}",
            a.seq,
            a.side,
            a.start_s,
            a.end_s,
            a.end_s - a.start_s,
            a.confidence,
            mark
        );
    }
    println!(
        "Angriffe: {} (heim {}, gast {}), zu prüfen: {}",
        f.attacks.len(),
        mmss(sum.get(HOME).copied().unwrap_or(0.0)),
        mmss(sum.get(GUEST).copied().unwrap_or(0.0)),
        review
    );
}
