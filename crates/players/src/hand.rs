//! Hand corrections of back numbers, written by the viewer (spielwerk) to
//! number_edits.json (hand.go).

use anyhow::{Result, anyhow};
use hb_identity::{NReading, NTrack, Rosters};
use serde::{Deserialize, Serialize};

use crate::go_hypot;

pub const HAND_FILE: &str = "number_edits.json";
/// a label belongs to the nearest track of the team up to this far away
pub const HAND_MAX_M: f64 = 1.5;
/// ... with a position this close in time
pub const HAND_MAX_DT_S: f64 = 0.1;

/// HandLabel is one correction: at time_s the player of side at (x, y) wears number.
/// track is the viewer's track id and only a hint for it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct HandLabel {
    #[serde(default)]
    pub side: String,
    #[serde(default)]
    pub number: i64,
    #[serde(default)]
    pub time_s: f64,
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub y: f64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub track: i64,
}

fn is_zero(v: &i64) -> bool {
    *v == 0
}

/// load_hand_labels reads number_edits.json of run_dir; none without the file.
pub fn load_hand_labels(run_dir: &str) -> Result<Vec<HandLabel>> {
    let path = hb_gocompat::join_path(run_dir, HAND_FILE);
    let b = match std::fs::read(&path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(anyhow!("open {}: {}", path, hb_detections::go_io_msg(&e))),
    };
    #[derive(Deserialize)]
    struct F {
        #[serde(default, deserialize_with = "hb_gocompat::null_as_empty")]
        labels: Vec<HandLabel>,
    }
    let f: F = serde_json::from_slice(&b).map_err(|e| anyhow!("{}: {}", HAND_FILE, e))?;
    Ok(f.labels)
}

/// apply_hand_labels gives each label's track a hand reading at the label's moment: the
/// field player track of the side nearest to the position (see HAND_MAX_M,
/// HAND_MAX_DT_S). Returns one line per label.
pub(crate) fn apply_hand_labels(tracks: &mut [NTrack], labels: &[HandLabel], rosters: &Rosters) -> Vec<String> {
    let mut notes = Vec::new();
    for l in labels {
        let head = format!("{:.1} s {} #{}: ", l.time_s, l.side, l.number);
        if l.number <= 0 || rosters.get(&l.side).is_some_and(|r| !r.contains(&l.number)) {
            notes.push(head + "nicht im Kader");
            continue;
        }
        let (mut best_t, mut best_p, mut bd) = (None, 0, HAND_MAX_M);
        for (ti, t) in tracks.iter().enumerate() {
            if t.team != l.side {
                continue;
            }
            for (pi, p) in t.points.iter().enumerate() {
                if (p.time_s - l.time_s).abs() > HAND_MAX_DT_S {
                    continue;
                }
                let d = go_hypot(p.x - l.x, p.y - l.y);
                if d < bd {
                    (best_t, best_p, bd) = (Some(ti), pi, d);
                }
            }
        }
        let Some(bt) = best_t else {
            notes.push(head + &format!("kein Spieler näher als {:.1} m", HAND_MAX_M));
            continue;
        };
        let t = &mut tracks[bt];
        let time_s = t.points[best_p].time_s;
        t.readings.push(NReading { time_s, number: l.number, p: 0.99, anchor: false, hand: true });
        notes.push(head + &format!("Weg {} ({:.1} m)", t.id, bd));
    }
    notes
}

#[cfg(test)]
mod tests {
    use super::*;
    use hb_identity::NPoint;
    use std::collections::{BTreeMap, BTreeSet};

    fn standing(id: i64, team: &str, x: f64, y: f64) -> NTrack {
        let mut t = NTrack { id, team: team.to_string(), ..Default::default() };
        for k in 0..=100 {
            t.points.push(NPoint { time_s: k as f64 / 10.0, x, y, emb: None });
        }
        t
    }

    #[test]
    fn apply_hand_labels_cases() {
        let dir = std::env::temp_dir().join(format!("hb_players_hand_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join(HAND_FILE),
            r#"{"format_version":1,"labels":[
		{"side":"gast","number":77,"time_s":5.02,"x":3.2,"y":1,"track":9},
		{"side":"gast","number":77,"time_s":5,"x":10,"y":10},
		{"side":"gast","number":5,"time_s":5,"x":3,"y":1}]}"#,
        )
        .unwrap();
        let labels = load_hand_labels(&dir.to_string_lossy());
        std::fs::remove_dir_all(&dir).ok();
        let labels = labels.unwrap();
        assert_eq!(labels.len(), 3, "labels = {labels:?}");
        let mut ts = vec![standing(1, "heim", 3.0, 1.0), standing(2, "gast", 3.0, 1.5), standing(3, "gast", 0.0, 0.0)];
        let rosters: Rosters = BTreeMap::from([("gast".to_string(), BTreeSet::from([77]))]);
        let notes = apply_hand_labels(&mut ts, &labels, &rosters);
        assert!(
            ts[1].readings.len() == 1
                && ts[1].readings[0].hand
                && ts[1].readings[0].number == 77
                && ts[0].readings.len() + ts[2].readings.len() == 0,
            "readings = {:?} / {:?} / {:?}, want one hand reading 77 on the guest track 2",
            ts[0].readings,
            ts[1].readings,
            ts[2].readings
        );
        assert!(
            notes[0].contains("Weg 2") && notes[1].contains("kein Spieler") && notes[2].contains("nicht im Kader"),
            "notes = {notes:?}"
        );
        let empty = std::env::temp_dir().join(format!("hb_players_hand_none_{}", std::process::id()));
        std::fs::create_dir_all(&empty).unwrap();
        let l = load_hand_labels(&empty.to_string_lossy());
        std::fs::remove_dir_all(&empty).ok();
        assert!(l.unwrap().is_empty(), "without file");
    }
}
