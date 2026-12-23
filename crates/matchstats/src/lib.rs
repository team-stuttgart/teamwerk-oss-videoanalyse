//! The usual figures of a handball match, computed in one place for the viewer's
//! „Statistik“ tab and the HTML report (`hb report`): the course of the score, efficiency
//! per team, a table per player and the goalkeepers. Inputs are plain values the callers
//! read from events.csv (the match report), scenes.json (what the video adds: attacks, ball
//! losses, misses marked by hand, shot zones) and stats/players.csv (distance run). Players
//! appear by number only. No dependencies, so the viewer can use it without the hb crates.

use std::collections::BTreeMap;

pub const HOME: &str = "heim";
pub const GUEST: &str = "gast";

/// One line of the match report (events.csv).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Event {
    /// game clock over both halves
    pub second: f64,
    /// tor, 7m_tor, 7m_kein_tor, zeitstrafe, verwarnung, disqualifikation, auszeit
    pub kind: String,
    pub side: String,
    /// 0 unknown
    pub number: i64,
}

/// What the statistics need of a scene (scenes.json).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Scene {
    pub kind: String,
    pub side: String,
    /// attack: result (tor, 7m, strafe, ohne_tor); ball loss: fehlwurf, technischer_fehler,
    /// stuermerfoul or "" (not marked)
    pub detail: String,
    /// attack: type first (positionsangriff, konter, zweite_welle), then ueberzahl/unterzahl
    pub categories: Vec<String>,
    /// goal: the scorer; miss: the shooter (0 unknown)
    pub number: i64,
    /// shot zone of a goal or miss ("" unknown)
    pub zone: String,
    /// rejected while reviewing: does not count
    pub rejected: bool,
}

/// Distance run by one player (stats/players.csv).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Running {
    pub side: String,
    pub number: i64,
    pub distance_m: f64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Input {
    pub events: Vec<Event>,
    pub scenes: Vec<Scene>,
    pub running: Vec<Running>,
    /// squad numbers per side (match.json lineup), so players without a goal are listed too
    pub roster: BTreeMap<String, Vec<i64>>,
    /// length of a half in minutes
    pub half_minutes: f64,
}

/// The score after a goal.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ScorePoint {
    pub second: f64,
    pub home: i64,
    pub guest: i64,
    /// the side that scored: true home
    pub by_home: bool,
}

/// Goals per stretch of play.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Stretch {
    pub from_min: f64,
    pub to_min: f64,
    pub home: i64,
    pub guest: i64,
}

/// A run of goals by one side without a goal of the other.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Run {
    pub goals: i64,
    pub from_s: f64,
    pub to_s: f64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Player {
    pub number: i64,
    pub goals: i64,
    pub seven_m_goals: i64,
    pub seven_m_attempts: i64,
    /// goals + misses marked in the video + missed 7m
    pub shots: i64,
    pub two_min: i64,
    pub warnings: i64,
    pub disqualified: bool,
    /// None: not measured
    pub distance_km: Option<f64>,
}

impl Player {
    /// goals per shot in percent (None without shots)
    pub fn shot_rate(&self) -> Option<f64> {
        pct(self.goals, self.shots)
    }
}

/// The goalkeepers of a side, from the other side's shots.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Keeper {
    pub conceded: i64,
    /// shots of the other side marked as miss: saved, wide or blocked
    pub misses_against: i64,
    pub seven_m_conceded: i64,
    pub seven_m_against: i64,
    /// conceded goals per zone, in the order of ZONES
    pub conceded_by_zone: [i64; 10],
}

impl Keeper {
    /// share of the other side's shots that did not go in (percent; only misses marked in the
    /// video count, so it is a lower bound)
    pub fn stop_rate(&self) -> Option<f64> {
        pct(self.misses_against, self.misses_against + self.conceded)
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Team {
    pub side: String,
    pub goals: i64,
    pub seven_m_goals: i64,
    pub seven_m_attempts: i64,
    /// attacks seen in the video
    pub attacks: i64,
    pub attack_goals: i64,
    pub counters: i64,
    pub counter_goals: i64,
    pub second_waves: i64,
    pub second_wave_goals: i64,
    pub power_play: i64,
    pub power_play_goals: i64,
    pub short_handed: i64,
    pub short_handed_goals: i64,
    /// misses marked in the video
    pub misses: i64,
    /// ball losses seen in the video, and how far they are marked
    pub losses: i64,
    pub technical: i64,
    pub offensive_fouls: i64,
    pub unmarked_losses: i64,
    pub two_min: i64,
    pub warnings: i64,
    pub disqualifications: i64,
    pub timeouts: i64,
    pub max_lead: i64,
    pub max_lead_s: f64,
    pub best_run: Run,
    pub keeper: Keeper,
    pub players: Vec<Player>,
}

impl Team {
    /// goals + marked misses + missed 7m
    pub fn shots(&self) -> i64 {
        self.goals + self.misses + (self.seven_m_attempts - self.seven_m_goals)
    }
    pub fn shot_rate(&self) -> Option<f64> {
        pct(self.goals, self.shots())
    }
    pub fn attack_rate(&self) -> Option<f64> {
        pct(self.attack_goals, self.attacks)
    }
    pub fn seven_m_rate(&self) -> Option<f64> {
        pct(self.seven_m_goals, self.seven_m_attempts)
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Stats {
    pub half_minutes: f64,
    pub timeline: Vec<ScorePoint>,
    pub half_time: (i64, i64),
    pub full_time: (i64, i64),
    pub stretches: Vec<Stretch>,
    pub lead_changes: i64,
    pub equalisers: i64,
    /// home, guest
    pub teams: [Team; 2],
}

/// Shot zones in the order of the shot chart.
pub const ZONES: [(&str, &str); 10] = [
    ("aussen_links", "Außen links"),
    ("6m_links", "6 m links"),
    ("6m_mitte", "6 m Mitte"),
    ("6m_rechts", "6 m rechts"),
    ("aussen_rechts", "Außen rechts"),
    ("rueckraum_links", "Rückraum links"),
    ("rueckraum_mitte", "Rückraum Mitte"),
    ("rueckraum_rechts", "Rückraum rechts"),
    ("fernwurf", "Fernwurf"),
    ("7m", "7m"),
];

/// Distance below this (km) is not shown: the number was on court for moments only.
pub const MIN_KM: f64 = 0.05;

/// Stretches of play: 10 minutes each, restarting at half time (2×25: 0–10, 10–20, 20–25,
/// 25–35, …).
pub const STRETCH_MIN: f64 = 10.0;

fn pct(a: i64, b: i64) -> Option<f64> {
    if b > 0 { Some(100.0 * a as f64 / b as f64) } else { None }
}

/// "mm:ss" of a game second.
pub fn game_time(second: f64) -> String {
    let s = second.max(0.0).round() as i64;
    format!("{:02}:{:02}", s / 60, s % 60)
}

fn idx(side: &str) -> usize {
    usize::from(side != HOME)
}

pub fn compute(inp: &Input) -> Stats {
    let half = if inp.half_minutes > 0.0 { inp.half_minutes } else { 30.0 };
    let mut st = Stats { half_minutes: half, ..Default::default() };
    st.teams[0].side = HOME.into();
    st.teams[1].side = GUEST.into();
    let mut events: Vec<&Event> = inp.events.iter().collect();
    events.sort_by(|a, b| a.second.total_cmp(&b.second));

    // Course of the score (from the report: complete, also outside the video).
    let (mut h, mut g) = (0i64, 0i64);
    let mut half_time = None;
    let mut lead = 0i64; // sign of the last lead
    let mut run: (usize, Run) = (2, Run::default()); // side index, run
    for e in events.iter().filter(|e| e.kind == "tor" || e.kind == "7m_tor") {
        if half_time.is_none() && e.second >= half * 60.0 {
            half_time = Some((h, g));
        }
        let home = e.side == HOME;
        if home {
            h += 1;
        } else {
            g += 1;
        }
        st.timeline.push(ScorePoint { second: e.second, home: h, guest: g, by_home: home });
        let diff = h - g;
        if diff == 0 {
            st.equalisers += 1;
        } else {
            if lead != 0 && diff.signum() != lead {
                st.lead_changes += 1;
            }
            lead = diff.signum();
        }
        for (i, d) in [(0, diff), (1, -diff)] {
            if d > st.teams[i].max_lead {
                st.teams[i].max_lead = d;
                st.teams[i].max_lead_s = e.second;
            }
        }
        let i = idx(&e.side);
        if run.0 == i {
            run.1.goals += 1;
            run.1.to_s = e.second;
        } else {
            run = (i, Run { goals: 1, from_s: e.second, to_s: e.second });
        }
        if run.1.goals > st.teams[i].best_run.goals {
            st.teams[i].best_run = run.1;
        }
    }
    st.half_time = half_time.unwrap_or((h, g));
    st.full_time = (h, g);

    // Goals per stretch.
    let last_s = events.last().map_or(0.0, |e| e.second);
    let end_min = (2.0 * half).max((last_s / 60.0).ceil());
    for hf in 0..2 {
        let (start, stop) = (hf as f64 * half, if hf == 0 { half } else { end_min });
        let mut a = start;
        while a < stop - 1e-9 {
            let b = (a + STRETCH_MIN).min(stop);
            st.stretches.push(Stretch { from_min: a, to_min: b, ..Default::default() });
            a = b;
        }
    }
    for p in &st.timeline {
        let m = p.second / 60.0;
        let last = st.stretches.len() - 1;
        let k = st.stretches.iter().position(|s| m >= s.from_min && m < s.to_min).unwrap_or(last);
        if p.by_home {
            st.stretches[k].home += 1;
        } else {
            st.stretches[k].guest += 1;
        }
    }

    // Players: squad, then everyone who appears.
    let mut players: [BTreeMap<i64, Player>; 2] = Default::default();
    for (side, ns) in &inp.roster {
        if side == HOME || side == GUEST {
            for &n in ns {
                players[idx(side)].entry(n).or_insert(Player { number: n, ..Default::default() });
            }
        }
    }
    fn player<'a>(ps: &'a mut [BTreeMap<i64, Player>; 2], side: &str, n: i64) -> Option<&'a mut Player> {
        if n <= 0 || (side != HOME && side != GUEST) {
            return None;
        }
        Some(ps[idx(side)].entry(n).or_insert(Player { number: n, ..Default::default() }))
    }

    // The report: goals, 7m, penalties, timeouts.
    for e in &events {
        if e.side != HOME && e.side != GUEST {
            continue;
        }
        let i = idx(&e.side);
        let t = &mut st.teams[i];
        match e.kind.as_str() {
            "tor" => t.goals += 1,
            "7m_tor" => {
                t.goals += 1;
                t.seven_m_goals += 1;
                t.seven_m_attempts += 1;
            }
            "7m_kein_tor" => t.seven_m_attempts += 1,
            "zeitstrafe" => t.two_min += 1,
            "verwarnung" => t.warnings += 1,
            "disqualifikation" => t.disqualifications += 1,
            "auszeit" => t.timeouts += 1,
            _ => {}
        }
        match e.kind.as_str() {
            "tor" | "7m_tor" | "7m_kein_tor" => {
                let k = &mut st.teams[1 - i].keeper;
                if e.kind != "7m_kein_tor" {
                    k.conceded += 1;
                }
                if e.kind != "tor" {
                    k.seven_m_against += 1;
                    if e.kind == "7m_tor" {
                        k.seven_m_conceded += 1;
                    }
                }
            }
            _ => {}
        }
        if let Some(p) = player(&mut players, &e.side, e.number) {
            match e.kind.as_str() {
                "tor" => {
                    p.goals += 1;
                    p.shots += 1;
                }
                "7m_tor" => {
                    p.goals += 1;
                    p.shots += 1;
                    p.seven_m_goals += 1;
                    p.seven_m_attempts += 1;
                }
                "7m_kein_tor" => {
                    p.shots += 1;
                    p.seven_m_attempts += 1;
                }
                "zeitstrafe" => p.two_min += 1,
                "verwarnung" => p.warnings += 1,
                "disqualifikation" => p.disqualified = true,
                _ => {}
            }
        }
    }

    // The video: attacks, ball losses, misses, zones of the goals.
    for s in inp.scenes.iter().filter(|s| !s.rejected && (s.side == HOME || s.side == GUEST)) {
        let i = idx(&s.side);
        let t = &mut st.teams[i];
        match s.kind.as_str() {
            "angriff" => {
                let goal = s.detail == "tor";
                t.attacks += 1;
                t.attack_goals += i64::from(goal);
                let has = |c: &str| s.categories.iter().any(|x| x == c);
                match s.categories.first().map(String::as_str) {
                    Some("konter") => {
                        t.counters += 1;
                        t.counter_goals += i64::from(goal);
                    }
                    Some("zweite_welle") => {
                        t.second_waves += 1;
                        t.second_wave_goals += i64::from(goal);
                    }
                    _ => {}
                }
                if has("ueberzahl") {
                    t.power_play += 1;
                    t.power_play_goals += i64::from(goal);
                }
                if has("unterzahl") {
                    t.short_handed += 1;
                    t.short_handed_goals += i64::from(goal);
                }
            }
            "ballverlust" => {
                t.losses += 1;
                match s.detail.as_str() {
                    "fehlwurf" => {
                        t.misses += 1;
                        st.teams[1 - i].keeper.misses_against += 1;
                        if let Some(p) = player(&mut players, &s.side, s.number) {
                            p.shots += 1;
                        }
                    }
                    "technischer_fehler" => t.technical += 1,
                    "stuermerfoul" => t.offensive_fouls += 1,
                    _ => t.unmarked_losses += 1,
                }
            }
            "tor" => {
                if let Some(z) = ZONES.iter().position(|(z, _)| *z == s.zone) {
                    st.teams[1 - i].keeper.conceded_by_zone[z] += 1;
                }
            }
            _ => {}
        }
    }

    for r in &inp.running {
        if let Some(p) = player(&mut players, &r.side, r.number) {
            // several rows of one number (tracks) add up
            p.distance_km = Some(p.distance_km.unwrap_or(0.0) + r.distance_m / 1000.0);
        }
    }
    for (i, ps) in players.into_iter().enumerate() {
        // a number seen for moments only (bench, misread) has no distance worth showing
        st.teams[i].players = ps
            .into_values()
            .map(|p| Player { distance_km: p.distance_km.filter(|k| *k >= MIN_KM), ..p })
            .collect();
    }
    st
}

/// Value of one row of the team table.
type TeamValue = fn(&Team) -> String;

/// The team table as label and value per team (home, guest), the same in viewer and report.
/// Shots and rates need misses marked in the video; without them they read „–“.
pub fn team_rows(st: &Stats) -> Vec<(&'static str, [String; 2])> {
    let rows: [(&'static str, TeamValue); 17] = [
        ("Tore", |t| t.goals.to_string()),
        ("Würfe · Quote", |t| {
            if t.misses > 0 { format!("{} · {}", t.shots(), fmt_pct(t.shot_rate())) } else { "–".into() }
        }),
        ("7m", |t| fmt_of(t.seven_m_goals, t.seven_m_attempts)),
        ("Angriffe · mit Tor", |t| format!("{} · {}", t.attacks, fmt_pct(t.attack_rate()))),
        ("Gegenstöße (Tore)", |t| fmt_of(t.counter_goals, t.counters)),
        ("2. Welle (Tore)", |t| fmt_of(t.second_wave_goals, t.second_waves)),
        ("Überzahl (Tore)", |t| fmt_of(t.power_play_goals, t.power_play)),
        ("Unterzahl (Tore)", |t| fmt_of(t.short_handed_goals, t.short_handed)),
        ("Ballverluste", |t| t.losses.to_string()),
        ("– Fehlwurf", |t| t.misses.to_string()),
        ("– Techn. Fehler", |t| t.technical.to_string()),
        ("– Stürmerfoul", |t| t.offensive_fouls.to_string()),
        ("– nicht markiert", |t| t.unmarked_losses.to_string()),
        ("Zeitstrafen", |t| t.two_min.to_string()),
        ("Verwarnungen", |t| t.warnings.to_string()),
        ("Disqualifikationen", |t| t.disqualifications.to_string()),
        ("Auszeiten", |t| t.timeouts.to_string()),
    ];
    rows.iter().map(|(l, f)| (*l, [f(&st.teams[0]), f(&st.teams[1])])).collect()
}

/// Percent for display: "62 %", "–" without a base.
pub fn fmt_pct(p: Option<f64>) -> String {
    p.map_or("–".to_string(), |v| format!("{:.0} %", v))
}

/// "a/b" with the rate: "3/4 (75 %)", "–" without attempts.
pub fn fmt_of(a: i64, b: i64) -> String {
    if b == 0 { "–".to_string() } else { format!("{a}/{b} ({})", fmt_pct(pct(a, b))) }
}

/// Parses events.csv (the columns of hb_events): game_second, kind, side, number. Fields
/// may be quoted; lines that do not parse are skipped.
pub fn parse_events_csv(text: &str) -> Vec<Event> {
    let mut lines = text.lines();
    let Some(head) = lines.next() else { return Vec::new() };
    let cols = split_csv(head);
    let col = |n: &str| cols.iter().position(|c| c == n);
    let (Some(cs), Some(ck), Some(cd), Some(cn)) = (col("game_second"), col("kind"), col("side"), col("number")) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for l in lines {
        let f = split_csv(l);
        let get = |i: usize| f.get(i).map(String::as_str).unwrap_or("");
        let Ok(second) = get(cs).parse::<f64>() else { continue };
        out.push(Event {
            second,
            kind: get(ck).to_string(),
            side: get(cd).to_string(),
            number: get(cn).parse().unwrap_or(0),
        });
    }
    out
}

/// Parses stats/players.csv: team, number, distance_m.
pub fn parse_players_csv(text: &str) -> Vec<Running> {
    let mut lines = text.lines();
    let Some(head) = lines.next() else { return Vec::new() };
    let cols = split_csv(head);
    let col = |n: &str| cols.iter().position(|c| c == n);
    let (Some(ct), Some(cn), Some(cd)) = (col("team"), col("number"), col("distance_m")) else { return Vec::new() };
    let mut out = Vec::new();
    for l in lines {
        let f = split_csv(l);
        let get = |i: usize| f.get(i).map(String::as_str).unwrap_or("");
        let (Ok(number), Ok(distance_m)) = (get(cn).parse::<i64>(), get(cd).parse::<f64>()) else { continue };
        out.push(Running { side: get(ct).to_string(), number, distance_m });
    }
    out
}

/// One CSV line: commas, double quotes with "" inside.
fn split_csv(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, quoted) {
            ('"', true) if chars.peek() == Some(&'"') => {
                cur.push('"');
                chars.next();
            }
            ('"', _) => quoted = !quoted,
            (',', false) => out.push(std::mem::take(&mut cur)),
            _ => cur.push(c),
        }
    }
    out.push(cur);
    out
}

#[cfg(test)]
mod tests;
