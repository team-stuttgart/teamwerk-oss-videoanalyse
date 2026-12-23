use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::io::{BufReader, BufWriter, Write};
use std::path::Path;

use anyhow::{Context, Result};
use serde::Deserialize;

use hb_gocompat::join_path;
use hb_teams as teams;

use crate::gomath::{self, fmt_f};
use crate::*;

fn f1(v: f64) -> String {
    fmt_f(v, 1)
}
fn f2(v: f64) -> String {
    fmt_f(v, 2)
}

fn write_csv(path: &str, head: &[&str], rows: &[Vec<String>]) -> Result<()> {
    let f = File::create(path).map_err(|e| anyhow::anyhow!("open {}: {}", path, go_io_msg(&e)))?;
    let mut w = hb_gocompat::csv::Writer::new(BufWriter::new(f));
    w.write(head)?;
    w.write_all(rows)?;
    w.flush()?;
    w.into_inner().flush()?;
    Ok(())
}

fn go_io_msg(e: &std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::NotFound => "no such file or directory".into(),
        std::io::ErrorKind::PermissionDenied => "permission denied".into(),
        _ => e.to_string(),
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct FlightEntry {
    id: i64,
    from_s: f64,
    to_s: f64,
    from_track: i64,
    to_track: i64,
    determined: bool,
    p0: [f64; 3],
    end: [f64; 3],
    speed_kmh: f64,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct FlightJson {
    #[serde(deserialize_with = "hb_gocompat::null_as_empty")]
    flights: Vec<FlightEntry>,
}

/// Go's `%v` of a map[string]int: `map[a:1 b:2]` (sorted keys).
fn go_map(m: Option<&BTreeMap<String, i64>>) -> String {
    let inner: Vec<String> = m.map(|m| m.iter().map(|(k, v)| format!("{k}:{v}")).collect()).unwrap_or_default();
    format!("map[{}]", inner.join(" "))
}

/// Run executes `hb stats`: CSV files and images in RUN/stats.
pub fn run(run_dir: &str) -> Result<()> {
    let run = hb_rundir::load(run_dir)?;
    let ts = hb_tracks::read(run.tracks_csv())?;
    let dir = run.stats_dir().to_string_lossy().into_owned();
    std::fs::create_dir_all(&dir).with_context(|| format!("mkdir {dir}"))?;
    let (mut t0, mut t1) = (f64::INFINITY, f64::NEG_INFINITY);
    for r in &ts.rows {
        t0 = gomath::min(t0, r.time_s);
        t1 = gomath::max(t1, r.time_s);
    }
    // Running.
    let mut rows: Vec<Vec<String>> = Vec::new();
    for r in running_stats(&ts) {
        rows.push(vec![
            r.key.team.clone(),
            num_str(r.key.number),
            r.key.track.to_string(),
            r.key.role.clone(),
            f1(r.measured_s),
            f1(r.distance_m),
            f2(r.mean_speed()),
            f2(r.max_speed),
            f1(r.band_s[0]),
            f1(r.band_s[1]),
            f1(r.band_s[2]),
            f1(r.band_s[3]),
            r.sprints.to_string(),
        ]);
    }
    write_csv(
        &join_path(&dir, "players.csv"),
        &[
            "team",
            "number",
            "track",
            "role",
            "measured_s",
            "distance_m",
            "mean_speed_ms",
            "max_speed_ms",
            "walk_s",
            "trot_s",
            "run_s",
            "sprint_s",
            "sprints",
        ],
        &rows,
    )?;
    // Defended goal per team and half -> formations.
    let hs = hb_goals::halves(&ts, t0, t1);
    rows = Vec::new();
    let mut count: HashMap<String, BTreeMap<String, i64>> = HashMap::new();
    for f in formations_by(&ts, |team, t| Some(-hb_goals::goal_x_at(&hs, team, t))) {
        let ds: Vec<String> = f.depths.iter().map(|&d| f1(d)).collect();
        rows.push(vec![
            f.team.clone(),
            f1(f.from_s),
            f1(f.to_s),
            f.name.clone(),
            f.defenders.to_string(),
            ds.join(" "),
            f2(f.share),
            f1(f.front_m),
            num_str(f.tip),
        ]);
        *count.entry(f.team.clone()).or_default().entry(f.name.clone()).or_insert(0) += 1;
    }
    write_csv(
        &join_path(&dir, "formations.csv"),
        &["defending_team", "from_s", "to_s", "formation", "defenders", "depths_m", "share", "front_m", "tip"],
        &rows,
    )?;
    // Ball: possession and passes. `hb possession` (part of `hb analyze`) gives the holder per
    // step; `hb ball` the ball track and its flights.
    let mut ball_at = Vec::new();
    let poss = read_possession_csv(&join_path(run_dir, hb_possession::POSSESSION_CSV));
    let from_possession = poss.is_ok();
    match poss {
        Ok(b) => ball_at = b,
        Err(_) => {
            if let Ok(b) = read_ball_csv(&run.ball_csv()) {
                ball_at = b;
            }
        }
    }
    let pos = possession_stats(&ts, &mut ball_at, 0.5, 3.0);
    // Team possession from the attack phases when present (change ball-possession: 83 %
    // right seconds at Leonberg against 13–48 % from the ball sightings).
    let (team_s, team_src): (BTreeMap<String, f64>, &str) = match hb_phases::read(run.phases_json())? {
        Some(pf) => (phase_team_s(&pf.attacks, t0, t1), "Angriffsphasen"),
        None => (pos.team_s.iter().map(|(k, v)| (k.clone(), *v)).collect(), "Ballfunde"),
    };
    let team_of = |t: &str| team_s.get(t).copied().unwrap_or(0.0);
    rows = Vec::new();
    for team in [teams::HOME, teams::GUEST] {
        rows.push(vec![team.into(), String::new(), f1(team_of(team)), String::new()]);
    }
    let mut keys: Vec<&PlayerKey> = pos.contacts.keys().collect();
    // Go sorts map keys by String() (sort.Slice); ties (same text) keep a sorted order here.
    keys.sort();
    let mut keyed: Vec<(String, &PlayerKey)> = keys.into_iter().map(|k| (k.to_string(), k)).collect();
    hb_gocompat::sort::slice(&mut keyed, |a, b| a.0 < b.0);
    for (s, k) in &keyed {
        rows.push(vec![
            k.team.clone(),
            s.clone(),
            f1(pos.player_s.get(*k).copied().unwrap_or(0.0)),
            pos.contacts[*k].to_string(),
        ]);
    }
    write_csv(&join_path(&dir, "possession.csv"), &["team", "player", "possession_s", "contacts"], &rows)?;
    let mut flights = FlightJson::default();
    if let Ok(b) = std::fs::read(run.flights_json()) {
        if let Ok(f) = serde_json::from_slice::<FlightJson>(&b) {
            flights = f;
        }
    }
    let mut pf = Vec::new();
    rows = Vec::new();
    for f in &flights.flights {
        pf.push(PassFlight { from_s: f.from_s, to_s: f.to_s, from_track: f.from_track, to_trk: f.to_track });
        if f.determined {
            rows.push(vec![
                f.id.to_string(),
                f1(f.from_s),
                f1(f.to_s),
                f.from_track.to_string(),
                f.to_track.to_string(),
                f2(f.p0[0]),
                f2(f.p0[1]),
                f2(f.p0[2]),
                f2(f.end[0]),
                f2(f.end[1]),
                f2(f.end[2]),
                f1(f.speed_kmh),
            ]);
        }
    }
    write_csv(
        &join_path(&dir, "flights.csv"),
        &["flight", "from_s", "to_s", "from_track", "to_track", "x0", "y0", "z0", "x1", "y1", "z1", "speed_kmh"],
        &rows,
    )?;
    if flights.flights.is_empty() && from_possession {
        pf = holder_changes(&ball_at, MIN_HOLDER_S);
    }
    let (passes, turnovers) = passes(&ts, &pf);
    rows = Vec::new();
    for p in &passes {
        rows.push(vec![p.from.team.clone(), p.from.to_string(), p.to.to_string(), f1(p.from_s)]);
    }
    write_csv(&join_path(&dir, "passes.csv"), &["team", "from", "to", "time_s"], &rows)?;
    // Images.
    for team in [teams::HOME, teams::GUEST] {
        heatmap(join_path(&dir, &format!("heatmap_{team}.png")), &ts, |r| r.role == team)?;
        pass_network(join_path(&dir, &format!("passnet_{team}.png")), &ts, team, &passes)?;
    }
    // Goals: scorer from the report, shot position from the video (`hb goals`).
    let shots = read_shots(run.goals_json());
    let have_shots = shots.is_ok();
    let (shots, skipped) = shots.unwrap_or_default();
    if have_shots {
        rows = Vec::new();
        #[derive(Default)]
        struct Agg {
            n: i64,
            seven_m: i64,
            dist: f64,
            zones: HashMap<String, i64>,
        }
        let mut by: HashMap<PlayerKey, Agg> = HashMap::new();
        let mut order: Vec<PlayerKey> = Vec::new();
        for s in &shots {
            rows.push(vec![
                s.team.clone(),
                s.number.to_string(),
                s.game_time.clone(),
                s.score.clone(),
                s.kind.clone(),
                s.zone.clone(),
                f1(s.x),
                f1(s.y),
                f1(s.dist_m),
            ]);
            let k = PlayerKey { team: s.team.clone(), number: s.number, ..Default::default() };
            if !by.contains_key(&k) {
                order.push(k.clone());
            }
            let a = by.entry(k).or_default();
            a.n += 1;
            *a.zones.entry(s.zone.clone()).or_insert(0) += 1;
            if s.kind == "7m_tor" {
                a.seven_m += 1;
            } else {
                a.dist += s.dist_m;
            }
        }
        write_csv(
            &join_path(&dir, "shots.csv"),
            &["team", "number", "game_time", "score", "kind", "zone", "x", "y", "dist_m"],
            &rows,
        )?;
        // The comparison is a total order (team, number unique): Go's random map order does
        // not matter.
        let mut keys = order;
        hb_gocompat::sort::slice(&mut keys, |a, b| {
            if a.team != b.team {
                return a.team < b.team;
            }
            by[a].n > by[b].n || (by[a].n == by[b].n && a.number < b.number)
        });
        rows = Vec::new();
        for k in &keys {
            let a = &by[k];
            let mut mean = String::new();
            if a.n > a.seven_m {
                mean = f1(a.dist / (a.n - a.seven_m) as f64);
            }
            let z = |name: &str| a.zones.get(name).copied().unwrap_or(0).to_string();
            rows.push(vec![
                k.team.clone(),
                k.number.to_string(),
                a.n.to_string(),
                a.seven_m.to_string(),
                mean,
                z(ZONE_SIX),
                z(ZONE_BACK),
                z(ZONE_WING),
            ]);
        }
        write_csv(
            &join_path(&dir, "scorers.csv"),
            &["team", "number", "goals", "seven_m", "mean_dist_m", "kreis", "rueckraum", "aussen"],
            &rows,
        )?;
        for team in [teams::HOME, teams::GUEST] {
            shot_map(join_path(&dir, &format!("shots_{team}.png")), &shots, team)?;
        }
    }
    let retreat = write_retreats(&run, &ts, &dir, t0, t1)?;
    println!("Statistik {}–{} s -> {}", fmt_f(t0, 0), fmt_f(t1, 0), dir);
    if have_shots {
        println!("  Tore mit Wurfposition: {} (ohne plausible Position: {})", shots.len(), skipped);
    }
    println!("  Ballbesitz ({}): heim {} s, gast {} s", team_src, fmt_f(team_of(teams::HOME), 0), fmt_f(team_of(teams::GUEST), 0));
    println!("  Ballhalter (Ballfunde): {} Wechsel; Pässe {}, Ballverluste {}", pos.changes, passes.len(), turnovers);
    println!("  Formationen: heim {}, gast {}", go_map(count.get(teams::HOME)), go_map(count.get(teams::GUEST)));
    if let Some((n_retreat, n_late)) = retreat {
        println!(
            "  Rückzug: {} Ballverluste gemessen, {} Spieler zu spät (ab {} s noch vorn gesehen)",
            n_retreat,
            n_late,
            fmt_f(hb_patterns::RETREAT_LATE_S, 0)
        );
    }
    Ok(())
}

fn num_str(n: i64) -> String {
    if n == 0 { String::new() } else { n.to_string() }
}

/// strconv.ParseFloat with the error ignored (0).
fn atof(s: &str) -> f64 {
    hb_gocompat_parse_float(s).unwrap_or(0.0)
}

fn hb_gocompat_parse_float(s: &str) -> Option<f64> {
    // Go accepts what Rust's parser accepts for the numbers in these files; "inf"/"nan"
    // spellings differ only in case handling.
    s.parse::<f64>().ok()
}

/// strconv.Atoi with the error ignored (0).
fn atoi(s: &str) -> i64 {
    let d = s.strip_prefix(['+', '-']).unwrap_or(s);
    if d.is_empty() || !d.bytes().all(|b| b.is_ascii_digit()) {
        return 0;
    }
    s.parse().unwrap_or(0)
}

fn read_csv_all(path: &Path) -> Result<Vec<Vec<String>>> {
    let f = File::open(path)?;
    hb_gocompat::csv::Reader::new(BufReader::new(f)).read_all()
}

/// readPossessionCSV reads possession.csv of `hb possession` (time_s, state, track, ...);
/// free ball and pause have no holder.
fn read_possession_csv(path: &str) -> Result<Vec<BallAt>> {
    let recs = read_csv_all(Path::new(path))?;
    let mut out = Vec::new();
    for r in recs.iter().skip(1) {
        if r.len() < 3 {
            continue;
        }
        let t = atof(&r[0]);
        let mut h = -1;
        if r[1] == hb_possession::HOLDER {
            h = atoi(&r[2]);
        }
        out.push(BallAt { frame: -1, time_s: t, holder: h });
    }
    Ok(out)
}

fn read_ball_csv(path: &Path) -> Result<Vec<BallAt>> {
    let recs = read_csv_all(path)?;
    let mut out = Vec::new();
    for r in recs.iter().skip(1) {
        let fr = atoi(&r[0]);
        let t = atof(&r[1]);
        let mut h = -1;
        if !r[6].is_empty() && r[5] == "am_spieler" {
            h = atoi(&r[6]);
        }
        out.push(BallAt { frame: fr, time_s: t, holder: h });
    }
    Ok(out)
}

#[cfg(test)]
pub(crate) fn read_possession_csv_for_test(path: &str) -> Result<Vec<BallAt>> {
    read_possession_csv(path)
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct GoalsOnly {
    #[serde(deserialize_with = "hb_gocompat::null_as_empty")]
    goals: Vec<hb_goals::Goal>,
}

/// write_retreats writes stats/retreat.csv (change retreat): one row per ball loss with the
/// team time and the time each numbered player was last seen in the opponent half. Needs
/// phases.json; goals.json adds the goals. Returns the number of losses and of late players,
/// None without phases.json.
fn write_retreats(run: &hb_rundir::Run, ts: &hb_tracks::Set, dir: &str, t0: f64, t1: f64) -> Result<Option<(usize, usize)>> {
    let Some(pf) = hb_phases::read(run.phases_json())? else { return Ok(None) };
    let as_: Vec<hb_patterns::Attack> =
        pf.attacks.iter().map(|a| hb_patterns::Attack { side: a.side.clone(), start_s: a.start_s, end_s: a.end_s }).collect();
    let mut losses = Vec::new();
    let gp = run.goals_json();
    if let Ok(b) = std::fs::read(&gp) {
        let gf: GoalsOnly = serde_json::from_slice(&b).map_err(|e| anyhow::anyhow!("{}: {e}", gp.display()))?;
        for g in gf.goals {
            if g.goal_s >= 0.0 {
                losses.push(hb_patterns::Loss { side: g.side, at_s: g.goal_s, trigger: g.kind });
            }
        }
    }
    // per half: the teams change ends
    let hs = hb_goals::halves(ts, t0, t1);
    let mut rs = Vec::new();
    for (i, h) in hs.iter().enumerate() {
        let in_half = |t: f64| hb_goals::half_at(&hs, t).is_some_and(|x| std::ptr::eq(x, &hs[i]));
        let ha: Vec<_> = as_.iter().filter(|a| in_half(a.start_s)).cloned().collect();
        let hl: Vec<_> = losses.iter().filter(|l| in_half(l.at_s)).cloned().collect();
        rs.extend(hb_patterns::retreats(ts, &ha, &hl, &h.goal_x));
    }
    let mut rows = Vec::new();
    let mut late = 0;
    for r in &rs {
        let team = if r.team_s >= 0.0 { f1(r.team_s) } else { String::new() };
        let seen: Vec<String> = r.players.iter().map(|p| format!("{}:{}", p.number, f1(p.seen_s))).collect();
        let lt: Vec<String> = r.late().iter().map(|p| p.number.to_string()).collect();
        late += lt.len();
        rows.push(vec![r.side.clone(), r.trigger.clone(), f2(r.at_s), team, r.unseen.to_string(), lt.join(" "), seen.join(" ")]);
    }
    write_csv(
        &join_path(dir, "retreat.csv"),
        &["team", "trigger", "loss_s", "team_s", "unseen", "late", "seen_ahead_s"],
        &rows,
    )?;
    Ok(Some((rs.len(), late)))
}
