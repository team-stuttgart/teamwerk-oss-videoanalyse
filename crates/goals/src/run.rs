//! `hb goals` without the video part: goals.json and a comparison with the report. Port
//! of internal/goals/run.go.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::Path;

use anyhow::Result;
use hb_identity::Rosters;
use hb_rundir::Run;
use hb_tracks::Set;
use serde::{Deserialize, Serialize};

use crate::{Flight, Goal, Input, find};

/// FormatVersion of goal_edits.json.
pub const GOAL_EDITS_VERSION: i64 = 1;

/// goal_edits.json: shot moments of report goals set by hand in the viewer (a goal moved
/// in the scene list). Written by the viewer, read by `hb goals`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GoalEdits {
    pub format_version: i64,
    #[serde(deserialize_with = "hb_gocompat::null_as_empty")]
    pub goals: Vec<GoalEdit>,
}

/// One moment: report line and video second.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GoalEdit {
    pub seq: i64,
    pub goal_s: f64,
}

/// load_goal_edits reads goal_edits.json as report line -> moment; a missing file means
/// none.
pub fn load_goal_edits(path: &Path) -> Result<BTreeMap<i64, f64>> {
    let b = match fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(BTreeMap::new()),
        Err(e) => return Err(e.into()),
    };
    let f: GoalEdits = serde_json::from_slice(&b).map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))?;
    let mut out = BTreeMap::new();
    for g in f.goals {
        if g.seq <= 0 || !g.goal_s.is_finite() || g.goal_s < 0.0 {
            anyhow::bail!("{}: Zeile {} mit Moment {}", path.display(), g.seq, g.goal_s);
        }
        out.insert(g.seq, g.goal_s);
    }
    Ok(out)
}

#[derive(Deserialize, Default)]
struct FlightFile {
    #[serde(default, deserialize_with = "hb_gocompat::null_as_empty")]
    flights: Vec<FlightRec>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct FlightRec {
    from_s: f64,
    to_s: f64,
    to_frame: i64,
    from_track: i64,
    end: [f64; 3],
    determined: bool,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct JReading {
    t: f64,
    n: i64,
    p: f64,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct JTrack {
    track: i64,
    #[serde(deserialize_with = "hb_gocompat::null_as_empty")]
    readings: Vec<JReading>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct JerseyFile {
    #[serde(deserialize_with = "hb_gocompat::null_as_empty")]
    tracks: Vec<JTrack>,
}

fn read_jerseys(path: &Path) -> Option<JerseyFile> {
    let b = fs::read(path).ok()?;
    serde_json::from_slice(&b).ok()
}

/// NumberHalfLifeS: number readings count less the further they are from the goal
/// (a track may switch to another player at a crossing).
pub const NUMBER_HALF_LIFE_S: f64 = 10.0;

/// NumberNear returns a lookup of a track's number around a time: readings from
/// jerseys.json weighted by probability and exp(-|dt|·ln2/halfLife); falls back to the
/// track's overall number.
///
/// Go picks the best vote in map order (random for exactly equal weights); here the
/// smallest number wins such a tie.
pub fn number_near<'a>(path: &Path, ts: &'a Set, half_life: f64) -> impl Fn(i64, f64, Option<&BTreeSet<i64>>) -> i64 + 'a {
    let jf = read_jerseys(path).unwrap_or_default();
    // Tracks owning a number (from hb players' exclusive assignment) and their spans.
    let mut owner: HashMap<i64, Vec<(i64, f64, f64)>> = HashMap::new();
    for id in ts.tracks() {
        let idx = ts.of_idx(id);
        let (_, n) = ts.info(id);
        if n > 0 {
            owner.entry(n).or_default().push((id, ts.rows[idx[0]].time_s, ts.rows[idx[idx.len() - 1]].time_s));
        }
    }
    move |track: i64, t: f64, roster: Option<&BTreeSet<i64>>| -> i64 {
        let owned_by_other = |n: i64| -> bool {
            owner.get(&n).is_some_and(|os| os.iter().any(|&(tr, from, to)| tr != track && from <= t && t <= to))
        };
        let mut votes: BTreeMap<i64, f64> = BTreeMap::new();
        for tr in &jf.tracks {
            if tr.track != track {
                continue;
            }
            for r in &tr.readings {
                if !owned_by_other(r.n) && roster.is_none_or(|ro| ro.contains(&r.n)) {
                    *votes.entry(r.n).or_insert(0.0) += r.p * (-(r.t - t).abs() * std::f64::consts::LN_2 / half_life).exp();
                }
            }
        }
        let (mut best, mut bw) = (0, 0.05); // ignore votes that are only far away
        for (&n, &w) in &votes {
            if w > bw {
                best = n;
                bw = w;
            }
        }
        if best == 0 {
            let (_, n) = ts.info(track);
            if roster.is_none_or(|ro| ro.contains(&n)) {
                best = n;
            }
        }
        best
    }
}

fn load_readings(path: &Path) -> Vec<hb_identity::Reading> {
    let Some(jf) = read_jerseys(path) else { return Vec::new() };
    let mut out = Vec::new();
    for t in &jf.tracks {
        for r in &t.readings {
            out.push(hb_identity::Reading { track: t.track, time_s: r.t, number: r.n, p: r.p });
        }
    }
    out
}

fn load_rosters(run_dir: &Path) -> Rosters {
    #[derive(Deserialize)]
    struct M {
        #[serde(default)]
        roster: Option<BTreeMap<String, Option<Vec<i64>>>>,
    }
    let Ok(b) = fs::read(run_dir.join("match.json")) else { return Rosters::new() };
    let Ok(m) = serde_json::from_slice::<M>(&b) else { return Rosters::new() };
    m.roster
        .unwrap_or_default()
        .into_iter()
        .map(|(side, ns)| (side, ns.unwrap_or_default().into_iter().collect()))
        .collect()
}

/// Refine may improve the scorer numbers (e.g. by reading the scorer's crops in the
/// video); it gets the goals after Find and the squad numbers per side.
pub type Refine<'a> = &'a dyn Fn(&Run, &Set, &mut [Goal], &Rosters) -> Result<()>;

/// The board counts as in view up to the end of the range when it was read this close to it.
pub const BOARD_END_GAP_S: f64 = 60.0;

/// Run executes `hb goals`: goals.json and a comparison with the report.
pub fn run(run_dir: &str) -> Result<Vec<Goal>> {
    run_with(run_dir, None)
}

#[derive(Serialize)]
struct GoalsFile<'a> {
    format_version: i64,
    #[serde(serialize_with = "hb_gocompat::nil_if_empty")]
    goals: &'a [Goal],
}

/// RunWith is Run with an optional refinement step.
pub fn run_with(run_dir: &str, refine: Option<Refine>) -> Result<Vec<Goal>> {
    let run = hb_rundir::load(run_dir)?;
    let m = hb_events::load_match(run_dir)?;
    let rs = hb_boardtime::read_readings(Path::new(run_dir).join("scoreboard.csv"))?;
    // The board's scores aligned to the report's score sequence; without a usable report
    // (or a board that shows too few of its scores) the confirmed states alone.
    let scores: Vec<(i64, i64)> = m.goals().iter().filter_map(|e| Some((e.score_home?, e.score_guest?))).collect();
    let (states, changes, aligned) = match hb_boardtime::align_to_report(&rs, &scores, 0.05) {
        Some(a) => {
            println!(
                "Spielstand an den Bericht angelehnt: {} von {} Ständen auf der Tafel gesehen, {} von {} Ablesungen widersprechen (Fehllesungen, Flackern)",
                a.seen, a.total, a.contradicting, a.readings
            );
            (a.states, a.changes, true)
        }
        None => {
            let (st, ch) = hb_boardtime::timeline(&rs, 0.05, 2, 3.0);
            (st, ch, false)
        }
    };
    let clock = hb_boardtime::consistent_clock(&hb_boardtime::clock_anchors(&rs, 0.0, 6.0));
    let ts = hb_tracks::read(run.tracks_csv())?;
    let mut flights = Vec::new();
    if let Ok(b) = fs::read(run.flights_json()) {
        if let Ok(ff) = serde_json::from_slice::<FlightFile>(&b) {
            for f in ff.flights {
                flights.push(Flight {
                    from_s: f.from_s,
                    to_s: f.to_s,
                    from_track: f.from_track,
                    end: f.end,
                    determined: f.determined,
                    end_frame: f.to_frame,
                    ..Default::default()
                });
            }
        }
    }
    let mut start = 0.0;
    let mut end = run.video.frame_count as f64 / run.video.fps;
    if let Some(s) = run.start_s {
        start = s;
    }
    if let Some(e) = run.end_s {
        end = e;
    }
    // The highest score seen limits the goals in the video (a clip of the game). Aligned to
    // the report, that only holds where the board was in view up to the end of the range:
    // goals after its last sighting are located by the clock (Frid/Mühl 19.12.: the board out
    // of view for the last 160 s with two goals).
    let last_read =
        rs.iter().filter(|r| r.home >= 0 && r.guest >= 0).map(|r| r.time_s).fold(f64::NEG_INFINITY, f64::max);
    let states = if aligned && last_read < end - BOARD_END_GAP_S { Vec::new() } else { states };
    let near = number_near(&run.jerseys_json(), &ts, NUMBER_HALF_LIFE_S);
    let rosters = load_rosters(Path::new(run_dir));
    let ids = hb_identity::assign(&ts, &load_readings(&run.jerseys_json()), &rosters, hb_identity::Config::default());
    let number_of = |track: i64, t: f64, roster: Option<&BTreeSet<i64>>| -> i64 {
        let n = ts.number_at(track, t);
        if n > 0 && roster.is_none_or(|r| r.contains(&n)) {
            return n;
        }
        let n = ids.number_at(track, t);
        if n > 0 && roster.is_none_or(|r| r.contains(&n)) {
            return n;
        }
        near(track, t, roster)
    };
    let (mut anch, mut linked) = (0, 0);
    for tl in &ids.tracklets {
        match tl.source.as_str() {
            "anker" => anch += 1,
            "verknuepft" => linked += 1,
            _ => {}
        }
    }
    println!("Identitäten: {} Wegstücke, {} mit Nummer aus Lesung, {} über Verknüpfung", ids.tracklets.len(), anch, linked);
    let hand = load_goal_edits(&run.goal_edits_json())?;
    let report: BTreeSet<i64> = m.goals().iter().map(|e| e.seq).collect();
    let unknown: Vec<String> = hand.keys().filter(|s| !report.contains(s)).map(|s| s.to_string()).collect();
    if !unknown.is_empty() {
        println!("Hinweis: Torzeitpunkte von Hand ohne Tor im Bericht (bleiben in goal_edits.json): Zeile {}", unknown.join(", "));
    }
    if hand.len() > unknown.len() {
        println!("Torzeitpunkte von Hand: {}", hand.len() - unknown.len());
    }
    let mut gs = find(&Input {
        hand: &hand,
        rosters: &rosters,
        match_: &m,
        states: &states,
        changes: &changes,
        clock: &clock,
        tracks: &ts,
        flights: &flights,
        start_s: start,
        end_s: end,
        number_of: Some(&number_of),
    });
    if let Some(refine) = refine {
        refine(&run, &ts, &mut gs, &rosters)?;
        for g in gs.iter_mut() {
            g.is_match = g.scorer_number != 0 && g.scorer_number == g.report_number;
        }
    }
    println!("Anzeigetafel: {} bestätigte Spielstände, {} Wechsel, {} Uhr-Anker", states.len(), changes.len(), clock.len());
    for s in &states {
        println!("  {:2}:{:<2}  {:6.1}–{:6.1} s ({} Lesungen)", s.home, s.guest, s.first_s, s.last_s, s.n);
    }
    println!("Tore im Bereich {start:.0}–{end:.0} s:");
    let (mut ok, mut located, mut plausible) = (0, 0, 0);
    for g in &gs {
        if g.report_track >= 0 {
            located += 1;
        }
        if g.report_plausible {
            plausible += 1;
        }
        let mut mark = "FALSCH";
        if g.is_match {
            mark = "ok";
            ok += 1;
        }
        let got = if g.scorer_number > 0 { g.scorer_number.to_string() } else { "?".to_string() };
        println!(
            "  {} {:<5} {:<6} Bericht #{:<2} | Video {:6.1} s (Fenster {:.1}–{:.1}, {}) Weg {} -> #{}  {} {}",
            g.game_time,
            g.score,
            g.side,
            g.report_number,
            g.goal_s,
            g.window_from,
            g.window_to,
            g.method,
            g.scorer_track,
            got,
            mark,
            g.note
        );
        if g.report_track >= 0 {
            let note = if !g.report_plausible { "  unplausibel" } else { "" };
            println!(
                "        Schütze laut Bericht: Weg {} bei {:.1} s, ({:.1}, {:.1}) m, {:.1} m vor dem Tor{}",
                g.report_track, g.report_shot_s, g.report_shot[0], g.report_shot[1], g.report_dist_m, note
            );
        }
    }
    println!("Torschützen passend: {} von {}", ok, gs.len());
    println!("Schütze laut Bericht im Video gefunden: {} von {}, davon {} an plausibler Wurfposition", located, gs.len(), plausible);
    let mut b = hb_gocompat::json_marshal_indent(&GoalsFile { format_version: 1, goals: &gs }, " ")?;
    b.push(b'\n');
    fs::write(run.goals_json(), b)?;
    Ok(gs)
}
