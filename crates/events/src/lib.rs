//! The match events (Spielverlauf) of one game: events.csv + match.json in the run
//! directory. Port of internal/events.
//!
//! The columns follow the event model of teamwerk (internal/bwhv) so that a later
//! report import can write the same file.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result, anyhow};
use serde::Deserialize;

use hb_usererr::user_err;

pub const KINDS: &[&str] = &[
    "tor",
    "7m_tor",
    "7m_kein_tor",
    "zeitstrafe",
    "verwarnung",
    "disqualifikation",
    "auszeit",
];
pub const GOAL_KINDS: &[&str] = &["tor", "7m_tor"];
pub const SIDE_NAMES: &[&str] = &["heim", "gast"];
pub const COLUMNS: &[&str] = &[
    "seq",
    "clock_time",
    "game_time",
    "game_second",
    "kind",
    "side",
    "number",
    "name",
    "team",
    "score_home",
    "score_guest",
];

/// Event is one line of events.csv.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Event {
    pub seq: i64,
    /// wall clock hh:mm:ss as printed in the report
    pub clock_time: String,
    /// game clock, running over both halves
    pub game_second: i64,
    pub kind: String,
    /// heim | gast
    pub side: String,
    pub number: Option<i64>,
    pub name: String,
    pub team: String,
    pub score_home: Option<i64>,
    pub score_guest: Option<i64>,
}

impl Event {
    pub fn is_goal(&self) -> bool {
        GOAL_KINDS.contains(&self.kind.as_str())
    }
    pub fn game_time(&self) -> String {
        format_game_time(self.game_second)
    }
    pub fn score(&self) -> String {
        opt_int(self.score_home) + ":" + &opt_int(self.score_guest)
    }
    pub fn number_str(&self) -> String {
        opt_int(self.number)
    }
}

/// opt_int formats like Python's str() of an int-or-None.
fn opt_int(p: Option<i64>) -> String {
    match p {
        None => "None".into(),
        Some(v) => v.to_string(),
    }
}

/// Match is match.json plus the events.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Match {
    pub home: String,
    pub guest: String,
    pub half_minutes: i64,
    pub events: Vec<Event>,
}

impl Match {
    pub fn goals(&self) -> Vec<Event> {
        self.events.iter().filter(|e| e.is_goal()).cloned().collect()
    }

    /// BySeq returns the event with the given sequence number.
    pub fn by_seq(&self, seq: i64) -> Option<Event> {
        self.events.iter().find(|e| e.seq == seq).cloned()
    }

    /// ScoreBefore is the score (home, guest) before event seq.
    pub fn score_before(&self, seq: i64) -> (i64, i64) {
        let (mut h, mut g) = (0, 0);
        for e in &self.events {
            if e.seq >= seq {
                break;
            }
            if e.is_goal() {
                h = e.score_home.unwrap_or(0);
                g = e.score_guest.unwrap_or(0);
            }
        }
        (h, g)
    }
}

/// `strconv.Atoi` with Go's error text.
pub fn atoi(s: &str) -> Result<i64> {
    let ok = !s.is_empty() && {
        let d = s.strip_prefix(['+', '-']).unwrap_or(s);
        !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit())
    };
    if !ok {
        return Err(anyhow!(
            "strconv.Atoi: parsing {}: invalid syntax",
            hb_gocompat::quote(s)
        ));
    }
    s.parse::<i64>()
        .map_err(|_| anyhow!("strconv.Atoi: parsing {}: value out of range", hb_gocompat::quote(s)))
}

/// ParseGameTime parses '6:32' / '06:32' / '632' into seconds.
pub fn parse_game_time(s: &str) -> Result<i64> {
    let s = s.trim();
    let bad = || anyhow!("Spielzeit nicht lesbar: '{}'", s);
    let (ms, ss);
    if s.contains(':') {
        let parts: Vec<&str> = s.split(':').collect();
        if parts.len() != 2 {
            return Err(bad());
        }
        ms = parts[0];
        ss = parts[1];
    } else {
        if s.len() < 3 || !s.bytes().all(|b| b.is_ascii_digit()) {
            return Err(bad());
        }
        ms = &s[..s.len() - 2];
        ss = &s[s.len() - 2..];
    }
    let m = atoi(ms.trim());
    let sec = atoi(ss.trim());
    match (m, sec) {
        (Ok(m), Ok(sec)) if (0..60).contains(&sec) => Ok(m * 60 + sec),
        _ => Err(bad()),
    }
}

/// FormatGameTime formats seconds as mm:ss.
pub fn format_game_time(sec: i64) -> String {
    let (m, s) = (sec / 60, sec % 60);
    format!("{}:{}", pad2(m), pad2(s))
}

/// `%02d` (Go pads negative numbers after the sign: -5 -> "-5").
fn pad2(v: i64) -> String {
    if v < 0 {
        format!("-{:01}", -v)
    } else {
        format!("{v:02}")
    }
}

fn int_or_nil(v: &str) -> Result<Option<i64>> {
    let v = v.trim();
    if v.is_empty() {
        return Ok(None);
    }
    Ok(Some(atoi(v)?))
}

#[derive(Deserialize)]
struct MatchMeta {
    #[serde(default)]
    home: String,
    #[serde(default)]
    guest: String,
    #[serde(default)]
    half_minutes: Option<i64>,
}

/// LoadMatch reads match.json and events.csv of a run directory and checks the scores.
pub fn load_match(run_dir: impl AsRef<Path>) -> Result<Match> {
    let run_dir = run_dir.as_ref();
    let mpath = run_dir.join("match.json");
    let epath = run_dir.join("events.csv");
    for p in [&mpath, &epath] {
        if let Err(e) = fs::metadata(p)
            && e.kind() == std::io::ErrorKind::NotFound
        {
            return Err(user_err!("Spielverlauf fehlt: {}", p.display()));
        }
    }
    let data = fs::read(&mpath)?;
    let meta: MatchMeta = serde_json::from_slice(&data).with_context(|| mpath.display().to_string())?;
    let fh = fs::File::open(&epath)?;
    let mut r = hb_gocompat::csv::Reader::new(std::io::BufReader::new(fh));
    r.fields_per_record = -1;
    let ep = epath.display().to_string();
    let header = match r.read().with_context(|| ep.clone())? {
        Some(h) => h,
        None => return Err(anyhow!("EOF")).with_context(|| ep.clone()),
    };
    let mut col = std::collections::HashMap::new();
    for (i, h) in header.iter().enumerate() {
        col.insert(h.clone(), i);
    }
    let mut missing: Vec<&str> = COLUMNS.iter().copied().filter(|c| !col.contains_key(*c)).collect();
    if !missing.is_empty() {
        missing.sort();
        return Err(user_err!("Spalten fehlen in {}: {}", ep, missing.join(", ")));
    }
    let mut evs = Vec::new();
    while let Some(row) = r.read().with_context(|| ep.clone())? {
        let get = |c: &str| -> String {
            let i = col.get(c).copied().unwrap_or(0);
            if i < row.len() { row[i].clone() } else { String::new() }
        };
        let kind = get("kind").trim().to_string();
        let side = get("side").trim().to_string();
        if !KINDS.contains(&kind.as_str()) {
            return Err(user_err!("Unbekannte Ereignisart '{}' (Ereignis {})", kind, get("seq")));
        }
        if !SIDE_NAMES.contains(&side.as_str()) {
            return Err(user_err!(
                "Unbekannte Mannschaftsseite '{}' (Ereignis {})",
                side,
                get("seq")
            ));
        }
        let seq = atoi(get("seq").trim()).with_context(|| format!("{ep}: seq"))?;
        let gs_s = get("game_second");
        let gs = if !gs_s.trim().is_empty() {
            atoi(gs_s.trim()).with_context(|| format!("{ep}: game_second"))?
        } else {
            parse_game_time(&get("game_time"))?
        };
        let mut e = Event {
            seq,
            clock_time: get("clock_time").trim().to_string(),
            game_second: gs,
            kind,
            side,
            name: get("name").trim().to_string(),
            team: get("team").trim().to_string(),
            ..Default::default()
        };
        let e1 = int_or_nil(&get("number"));
        let e2 = int_or_nil(&get("score_home"));
        let e3 = int_or_nil(&get("score_guest"));
        // errors.Join: messages joined by newlines
        let errs: Vec<String> = [&e1, &e2, &e3]
            .iter()
            .filter_map(|r| r.as_ref().err().map(|e| e.to_string()))
            .collect();
        if !errs.is_empty() {
            return Err(anyhow!("{}: Ereignis {}: {}", ep, seq, errs.join("\n")));
        }
        e.number = e1?;
        e.score_home = e2?;
        e.score_guest = e3?;
        evs.push(e);
    }
    evs.sort_by(|a, b| a.seq.cmp(&b.seq));
    check_scores(&evs)?;
    Ok(Match {
        home: meta.home,
        guest: meta.guest,
        half_minutes: meta.half_minutes.unwrap_or(30),
        events: evs,
    })
}

/// CheckScores verifies that each goal raises the scoring side's count by exactly one.
pub fn check_scores(evs: &[Event]) -> Result<()> {
    let (mut h, mut g) = (0i64, 0i64);
    for e in evs {
        if !e.is_goal() {
            continue;
        }
        let (eh, eg) = if e.side == "heim" { (h + 1, g) } else { (h, g + 1) };
        if e.score_home != Some(eh) || e.score_guest != Some(eg) {
            return Err(user_err!(
                "Spielstand widersprüchlich bei Ereignis {} (Spielzeit {}): {}:{} statt erwartet {}:{}.",
                e.seq,
                e.game_time(),
                opt_int(e.score_home),
                opt_int(e.score_guest),
                eh,
                eg
            ));
        }
        h = eh;
        g = eg;
    }
    Ok(())
}

mod file;
pub use file::*;

#[cfg(test)]
mod tests;
