//! `hb scenes` (Go run.go).

use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;

use anyhow::{Result, anyhow};
use serde::Serialize;

use super::*;

/// FormatVersion of scenes.json.
pub const FORMAT_VERSION: i64 = 1;

/// File is the content of scenes.json.
#[derive(Debug, Clone, Default, PartialEq, Serialize, serde::Deserialize)]
#[serde(default)]
pub struct File {
    pub format_version: i64,
    pub range_s: [f64; 2],
    #[serde(deserialize_with = "hb_gocompat::null_as_empty")]
    pub scenes: Vec<Scene>,
}

#[derive(serde::Deserialize, Default)]
#[serde(default)]
struct GoalsFile {
    #[serde(deserialize_with = "hb_gocompat::null_as_empty")]
    goals: Vec<Goal>,
}

/// corners.json of hb corners, the part read here.
#[derive(serde::Deserialize, Default)]
#[serde(default)]
struct CornersFile {
    goals: Vec<CornerGoal>,
}

#[derive(serde::Deserialize, Default)]
#[serde(default)]
struct CornerGoal {
    seq: i64,
    suggestion: Option<CornerSuggestion>,
}

#[derive(serde::Deserialize, Default)]
#[serde(default)]
struct CornerSuggestion {
    corner: i64,
}

#[derive(serde::Deserialize, Default)]
#[serde(default)]
struct PhasesFile {
    #[serde(deserialize_with = "hb_gocompat::null_as_empty")]
    attacks: Vec<AttackIn>,
}

/// Run executes `hb scenes`: scenes.json from events.csv and (if present) scoreboard.csv and
/// goals.json, plus a summary on the console.
pub fn run(run_dir: &str) -> Result<BuildResult> {
    let run = hb_rundir::load(run_dir)?;
    let m = hb_events::load_match(run_dir)?;
    // Without a scoreboard (none in the hall, or not marked) the report events have no
    // clock anchors; attacks, losses, patterns and retreats still come from the video.
    let board = hb_gocompat::join_path(run_dir, "scoreboard.csv");
    let clock = match fs::metadata(&board) {
        Err(e) if e.kind() == ErrorKind::NotFound => {
            println!("Hinweis: keine Anzeigetafel (scoreboard.csv), Spielbericht-Ereignisse ohne Spieluhr nur über goals.json im Video verortet");
            Vec::new()
        }
        _ => hb_boardtime::clock_anchors(&hb_boardtime::read_readings(&board)?, 0.05, 6.0),
    };
    let mut inp = Input {
        events: m.events,
        clock,
        start_s: run.start(),
        end_s: run.video.frame_count as f64 / run.video.fps,
        ..Default::default()
    };
    if let Some(e) = run.end_s {
        inp.end_s = e;
    }
    let gp = run.goals_json();
    match fs::read(&gp) {
        Ok(b) => {
            let gf: GoalsFile = serde_json::from_slice(&b).map_err(|e| anyhow!("{}: {e}", gp.display()))?;
            inp.goals = gf.goals;
        }
        Err(e) if e.kind() == ErrorKind::NotFound => {
            println!("Hinweis: goals.json fehlt, Tore werden nur über die Spieluhr verankert (hb goals für genauere Zeiten)");
        }
        Err(e) => return Err(e.into()),
    }
    // corner suggestions of hb corners (optional)
    let cp = std::path::Path::new(run_dir).join("corners.json");
    match fs::read(&cp) {
        Ok(b) => {
            let cf: CornersFile = serde_json::from_slice(&b).map_err(|e| anyhow!("{}: {e}", cp.display()))?;
            for g in cf.goals {
                if let Some(s) = g.suggestion.filter(|s| (1..=9).contains(&s.corner)) {
                    inp.corners.insert(g.seq, s.corner);
                }
            }
        }
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    let pp = run.phases_json();
    match fs::read(&pp) {
        Ok(b) => {
            let pf: PhasesFile = serde_json::from_slice(&b).map_err(|e| anyhow!("{}: {e}", pp.display()))?;
            inp.attacks = pf.attacks;
        }
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    let st = hb_shots::load(run.shots_json())?;
    for (k, v) in &st.shots {
        if let Ok(seq) = k.parse::<i64>() {
            inp.shots.insert(seq, v.clone());
        }
    }
    inp.formations = read_formations(hb_gocompat::join_path(&run.stats_dir().to_string_lossy(), "formations.csv"))?;
    if fs::metadata(run.tracks_csv()).is_ok() && !inp.attacks.is_empty() {
        let ts = hb_tracks::read(run.tracks_csv())?;
        let as_: Vec<hb_patterns::Attack> = inp
            .attacks
            .iter()
            .map(|a| hb_patterns::Attack { side: a.side.clone(), start_s: a.start_s, end_s: a.end_s })
            .collect();
        // per half: the teams change ends
        let hs = hb_goals::halves(&ts, inp.start_s, inp.end_s);
        let losses = goal_losses(&inp.goals);
        for (i, h) in hs.iter().enumerate() {
            let in_half = |t: f64| hb_goals::half_at(&hs, t).is_some_and(|x| std::ptr::eq(x, &hs[i]));
            let ha: Vec<_> = as_.iter().filter(|a| in_half(a.start_s)).cloned().collect();
            let hl: Vec<_> = losses.iter().filter(|l| in_half(l.at_s)).cloned().collect();
            inp.patterns.extend(hb_patterns::find(&ts, &ha, &h.goal_x));
            inp.retreats.extend(hb_patterns::retreats(&ts, &ha, &hl, &h.goal_x));
        }
        inp.patterns.sort_by(|a, b| a.at_s.total_cmp(&b.at_s));
        inp.retreats.sort_by(|a, b| a.at_s.total_cmp(&b.at_s));
        inp.goal_x = hs;
    }
    let mut res = build(inp.clone());
    clip_to_parts(&mut res.scenes, &run.part_boundary_times());
    let ef = load_edits_file(run.scene_edits_json())?;
    with_added(&mut res.scenes, &ef.added);
    let missing = apply_edits(&mut res.scenes, &ef.edits);
    // own scenes get their game time from the clock, as the automatic ones
    // (without a clock reading nearby, from the nearest attack as in the viewer)
    let times: Vec<(usize, String)> = res
        .scenes
        .iter()
        .enumerate()
        .filter(|(_, s)| s.own())
        .map(|(i, s)| {
            let g = crate::attacks::video_to_game(&inp.clock, s.anchor_s);
            (i, if g.is_empty() { game_time_near(&res.scenes, s.anchor_s) } else { g })
        })
        .collect();
    for (i, g) in times {
        res.scenes[i].game_time = g;
    }
    if !missing.is_empty() {
        println!("Hinweis: Entscheidungen ohne passende Szene (bleiben in scene_edits.json): [{}]", missing.join(" "));
    }
    // changed times move scenes: the list stays in order of the start
    renumber(&mut res.scenes);
    let f = File { format_version: FORMAT_VERSION, range_s: [inp.start_s, inp.end_s], scenes: res.scenes.clone() };
    hb_rundir::write_json(&run.scenes_json(), &f)?;
    print_summary(&res, &inp);
    Ok(res)
}

fn print_summary(res: &BuildResult, inp: &Input) {
    println!(
        "Szenen im Bereich {:.0}–{:.0} s: {} (Uhr-Anker: {} von {} stimmig)",
        inp.start_s,
        inp.end_s,
        res.scenes.len(),
        consistent_clock(&inp.clock).len(),
        inp.clock.len()
    );
    let mut count: BTreeMap<&str, i64> = BTreeMap::new();
    let mut review = 0;
    for s in &res.scenes {
        *count.entry(s.kind.as_str()).or_default() += 1;
        if s.needs_review {
            review += 1;
        }
    }
    for (k, n) in &count {
        println!("  {k:<10} {n}");
    }
    for s in &res.scenes {
        let mut mark = String::new();
        if s.needs_review {
            mark = "  prüfen".into();
        }
        if !s.note.is_empty() {
            mark += &format!("  ({})", s.note);
        }
        if !s.comment.is_empty() {
            mark += &format!("  · {}", s.comment);
        }
        println!("  #{:<3} {}  {:6.1}–{:6.1} s  {:<34} {:.2}{}", s.id, s.game_time, s.start_s, s.end_s, s.title, s.confidence, mark);
    }
    println!("Zu prüfen: {} von {}", review, res.scenes.len());
    let hand = res.scenes.iter().filter(|s| s.sources.iter().any(|x| x == SRC_HAND)).count();
    let changed = res.scenes.iter().filter(|s| s.auto.is_some()).count();
    if hand + changed > 0 {
        println!("Von Hand: {hand} eigene {}, {changed} geänderte", if hand == 1 { "Szene" } else { "Szenen" });
    }
    println!("Berichtsereignisse außerhalb des Bereichs: {}", res.outside);
}

/// clip_to_parts (change video-parts): a scene built by `hb scenes` ends at the part
/// boundary on its anchor's side; scenes edited or added by hand may span parts.
pub fn clip_to_parts(sc: &mut [Scene], cuts: &[f64]) {
    for s in sc.iter_mut() {
        for &b in cuts {
            if s.start_s < b && b < s.end_s {
                if s.anchor_s < b {
                    s.end_s = b;
                } else {
                    s.start_s = b;
                }
            }
        }
    }
}

#[cfg(test)]
mod parts_tests {
    use super::*;

    #[test]
    fn scenes_end_at_part_boundaries() {
        let mut sc = vec![
            Scene { start_s: 90.0, end_s: 103.0, anchor_s: 98.0, ..Default::default() },
            Scene { start_s: 95.0, end_s: 108.0, anchor_s: 101.0, ..Default::default() },
            Scene { start_s: 10.0, end_s: 20.0, anchor_s: 15.0, ..Default::default() },
        ];
        clip_to_parts(&mut sc, &[100.0]);
        assert_eq!((sc[0].start_s, sc[0].end_s), (90.0, 100.0));
        assert_eq!((sc[1].start_s, sc[1].end_s), (100.0, 108.0));
        assert_eq!((sc[2].start_s, sc[2].end_s), (10.0, 20.0));
    }
}
