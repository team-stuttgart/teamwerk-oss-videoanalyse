//! match.json read/write with lineup and events.csv writing (Go internal/events/file.go).

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use super::{COLUMNS, Event};

/// MatchFile is the content of match.json. Older files have only home, guest, half_minutes
/// and roster; date, source and lineup come with the game library (change game-library).
/// Unknown fields are kept when the file is rewritten.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MatchFile {
    #[serde(default)]
    pub home: String,
    #[serde(default)]
    pub guest: String,
    /// 2006-01-02
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub date: String,
    /// age group of the club team, e.g. mB2
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub team: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub half_minutes: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<Source>,
    /// heim | gast
    #[serde(default, skip_serializing_if = "empty_map")]
    pub lineup: Option<BTreeMap<String, Vec<LineupPlayer>>>,
    /// numbers per side, from Lineup
    #[serde(default, skip_serializing_if = "empty_map")]
    pub roster: Option<BTreeMap<String, Option<Vec<i64>>>>,
    /// side line with the substitution zone as seen by the camera ("nah" or "fern",
    /// hb_court::BENCH_NEAR/BENCH_FAR); "" = not set (hb players detects it)
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub bench_side: String,
    #[serde(skip)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

/// Source tells where a game comes from; None for games created locally.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Source {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub teamwerk: Option<TeamWerkSource>,
}

/// TeamWerkSource identifies a game in a TeamWERK instance.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TeamWerkSource {
    #[serde(default)]
    pub server: String,
    #[serde(default)]
    pub game_id: i64,
    /// the TeamWERK video the analysis belongs to (set when the video is loaded or chosen)
    #[serde(default, skip_serializing_if = "hb_gocompat::is_zero_i64")]
    pub video_id: i64,
    /// a game from several videos (change video-parts): the TeamWERK video of each part, in
    /// order (the first is video_id)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub video_ids: Vec<i64>,
    /// sha256 of the analysis archive last put to or loaded from TeamWERK
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub analysis_sha256: String,
    /// when that happened (RFC 3339, UTC); later changes of the files mean "lokal geändert"
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub analysis_synced: String,
}

/// LineupPlayer is a line of a team list: back number (0 unknown), name and the counters of
/// the match report.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LineupPlayer {
    #[serde(default)]
    pub number: i64,
    #[serde(default)]
    pub name: String,
    #[serde(default, skip_serializing_if = "hb_gocompat::is_zero_i64")]
    pub goals: i64,
    #[serde(
        default,
        rename = "seven_m_attempts",
        skip_serializing_if = "hb_gocompat::is_zero_i64"
    )]
    pub seven_m_att: i64,
    #[serde(default, rename = "seven_m_goals", skip_serializing_if = "hb_gocompat::is_zero_i64")]
    pub seven_m_goals: i64,
    #[serde(default, skip_serializing_if = "hb_gocompat::is_zero_i64")]
    pub two_min: i64,
    #[serde(default, skip_serializing_if = "hb_gocompat::is_zero_i64")]
    pub warnings: i64,
    #[serde(default, skip_serializing_if = "hb_gocompat::is_zero_i64")]
    pub disq: i64,
}

/// omitempty on a Go map: nil or empty.
fn empty_map<K, V>(m: &Option<BTreeMap<K, V>>) -> bool {
    m.as_ref().is_none_or(|m| m.is_empty())
}

const MATCH_KEYS: &[&str] = &[
    "home",
    "guest",
    "date",
    "team",
    "half_minutes",
    "source",
    "lineup",
    "roster",
    "bench_side",
];

impl MatchFile {
    /// Parses match.json, keeping fields this version does not know.
    pub fn from_json(b: &[u8]) -> Result<MatchFile> {
        let mut m: MatchFile = serde_json::from_slice(b)?;
        let all: BTreeMap<String, serde_json::Value> = serde_json::from_slice(b)?;
        m.extra = all
            .into_iter()
            .filter(|(k, _)| !MATCH_KEYS.contains(&k.as_str()))
            .collect();
        Ok(m)
    }

    /// The JSON value Go's MarshalJSON produces: struct field order without unknown
    /// fields; with unknown fields a map (sorted keys) of known and kept fields.
    pub fn to_value(&self) -> serde_json::Value {
        let known = serde_json::to_value(self).expect("match file");
        if self.extra.is_empty() {
            return known;
        }
        let mut all: BTreeMap<String, serde_json::Value> = match known {
            serde_json::Value::Object(o) => o.into_iter().collect(),
            _ => unreachable!(),
        };
        for (k, v) in &self.extra {
            all.entry(k.clone()).or_insert_with(|| v.clone());
        }
        serde_json::Value::Object(all.into_iter().collect())
    }

    /// SetLineup sets the team lists and derives Roster (sorted numbers > 0, without duplicates).
    pub fn set_lineup(&mut self, lineup: BTreeMap<String, Vec<LineupPlayer>>) {
        let mut roster = BTreeMap::new();
        for (side, ps) in &lineup {
            let mut ns: Vec<i64> = Vec::new();
            for p in ps {
                if p.number > 0 && !ns.contains(&p.number) {
                    ns.push(p.number);
                }
            }
            ns.sort();
            roster.insert(side.clone(), if ns.is_empty() { None } else { Some(ns) });
        }
        self.lineup = Some(lineup);
        self.roster = Some(roster);
    }
}

/// ReadMatchFile reads match.json of a run.
pub fn read_match_file(run_dir: impl AsRef<Path>) -> Result<MatchFile> {
    let p = run_dir.as_ref().join("match.json");
    let b = fs::read(&p)?;
    MatchFile::from_json(&b).with_context(|| p.display().to_string())
}

/// WriteMatchFile writes match.json of a run atomically.
pub fn write_match_file(run_dir: impl AsRef<Path>, m: &MatchFile) -> Result<()> {
    let mut b = hb_gocompat::json_marshal_indent(&m.to_value(), "  ")?;
    b.push(b'\n');
    write_atomic(&run_dir.as_ref().join("match.json"), &b)
}

/// WriteEvents writes events.csv of a run atomically (columns as COLUMNS). It does not check
/// the scores; load_match does.
pub fn write_events(run_dir: impl AsRef<Path>, evs: &[Event]) -> Result<()> {
    let mut w = hb_gocompat::csv::Writer::new(Vec::new());
    w.write(COLUMNS)?;
    let opt = |p: Option<i64>| p.map(|v| v.to_string()).unwrap_or_default();
    for e in evs {
        w.write(&[
            e.seq.to_string(),
            e.clock_time.clone(),
            e.game_time(),
            e.game_second.to_string(),
            e.kind.clone(),
            e.side.clone(),
            opt(e.number),
            e.name.clone(),
            e.team.clone(),
            opt(e.score_home),
            opt(e.score_guest),
        ])?;
    }
    w.flush()?;
    write_atomic(&run_dir.as_ref().join("events.csv"), &w.into_inner())
}

fn write_atomic(path: &Path, b: &[u8]) -> Result<()> {
    let tmp = format!("{}.tmp", path.display());
    fs::write(&tmp, b)?;
    fs::rename(&tmp, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::load_match;

    #[test]
    fn match_file_old_and_new() {
        let dir = tempfile::tempdir().unwrap();
        let old = r#"{"home":"Heimteam","guest":"Gastteam","half_minutes":25,"roster":{"heim":[7]},"note":"x"}"#;
        fs::write(dir.path().join("match.json"), old).unwrap();
        let mut m = read_match_file(dir.path()).unwrap();
        assert_eq!(m.home, "Heimteam");
        assert_eq!(m.half_minutes, Some(25));
        assert!(m.lineup.is_none());
        assert_eq!(m.roster.as_ref().unwrap()["heim"].as_ref().unwrap()[0], 7);
        m.date = "2026-09-20".into();
        m.source = Some(Source {
            teamwerk: Some(TeamWerkSource {
                server: "https://tw.example.org".into(),
                game_id: 12,
                ..Default::default()
            }),
        });
        let lp = |n: i64, name: &str, g: i64| LineupPlayer {
            number: n,
            name: name.into(),
            goals: g,
            ..Default::default()
        };
        m.set_lineup(BTreeMap::from([
            (
                "heim".to_string(),
                vec![lp(7, "Spieler A", 3), lp(0, "Spieler B", 0), lp(3, "Spieler C", 0)],
            ),
            ("gast".to_string(), vec![lp(11, "Spieler D", 0)]),
        ]));
        write_match_file(dir.path(), &m).unwrap();
        let b = fs::read_to_string(dir.path().join("match.json")).unwrap();
        assert!(b.contains(r#""note": "x""#), "unknown field lost: {b}");
        let m2 = read_match_file(dir.path()).unwrap();
        assert_eq!(m2.source.unwrap().teamwerk.unwrap().game_id, 12);
        let lu = m2.lineup.unwrap();
        assert_eq!(lu["heim"].len(), 3);
        assert_eq!(lu["heim"][0].goals, 3);
        assert_eq!(m2.roster.unwrap()["heim"], Some(vec![3, 7]));
    }

    #[test]
    fn write_events_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        write_match_file(
            dir.path(),
            &MatchFile {
                home: "H".into(),
                guest: "G".into(),
                ..Default::default()
            },
        )
        .unwrap();
        let evs = vec![
            Event {
                seq: 1,
                clock_time: "16:02:10".into(),
                game_second: 95,
                kind: "tor".into(),
                side: "heim".into(),
                number: Some(7),
                name: "Spieler A".into(),
                team: "H".into(),
                score_home: Some(1),
                score_guest: Some(0),
            },
            Event {
                seq: 2,
                game_second: 130,
                kind: "auszeit".into(),
                side: "gast".into(),
                team: "G".into(),
                ..Default::default()
            },
        ];
        write_events(dir.path(), &evs).unwrap();
        let m = load_match(dir.path()).unwrap();
        assert_eq!(m.events.len(), 2);
        assert_eq!(m.events[0].number, Some(7));
        assert_eq!(m.events[0].game_time(), "01:35");
        assert_eq!(m.events[1].number, None);
        write_events(dir.path(), &[]).unwrap();
        assert_eq!(load_match(dir.path()).unwrap().events.len(), 0);
    }
}
