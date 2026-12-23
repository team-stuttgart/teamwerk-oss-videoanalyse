//! Playlists for the team meeting (`playlists.json` in the run): named, ordered scenes with a
//! note per entry. Scenes are referenced by key, so a new run of the analysis keeps them.

use serde::{Deserialize, Serialize};
use std::path::Path;

pub const FILE: &str = "playlists.json";

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub key: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Playlist {
    pub name: String,
    #[serde(default)]
    pub entries: Vec<Entry>,
}

#[derive(Serialize, Deserialize)]
struct File {
    format_version: u32,
    playlists: Vec<Playlist>,
}

/// The playlists of the run in `dir`; none without the file.
pub fn load(dir: &Path) -> Result<Vec<Playlist>, String> {
    let Ok(text) = std::fs::read_to_string(dir.join(FILE)) else {
        return Ok(vec![]);
    };
    serde_json::from_str::<File>(&text)
        .map(|f| f.playlists)
        .map_err(|e| format!("{FILE}: {e}"))
}

/// Writes the playlists (via a temporary file, so a crash leaves the old file).
pub fn save(dir: &Path, pls: &[Playlist]) -> Result<(), String> {
    let f = File {
        format_version: 1,
        playlists: pls.to_vec(),
    };
    let text = serde_json::to_string_pretty(&f).map_err(|e| e.to_string())?;
    let tmp = dir.join(format!("{FILE}.tmp"));
    std::fs::write(&tmp, text + "\n").map_err(|e| format!("{FILE}: {e}"))?;
    std::fs::rename(&tmp, dir.join(FILE)).map_err(|e| format!("{FILE}: {e}"))
}

/// A free name "Playlist n".
pub fn new_name(pls: &[Playlist]) -> String {
    (1..)
        .map(|n| format!("Playlist {n}"))
        .find(|n| !pls.iter().any(|p| &p.name == n))
        .unwrap_or_default()
}

/// Moves entry `i` of `p` by `d` (−1 up, +1 down); false at the ends.
pub fn shift(p: &mut Playlist, i: usize, d: i32) -> bool {
    let j = i as i64 + d as i64;
    if j < 0 || j as usize >= p.entries.len() || i >= p.entries.len() {
        return false;
    }
    p.entries.swap(i, j as usize);
    true
}

/// The entry after `i` that still has its scene (`has`), for playing on.
pub fn next_entry(p: &Playlist, i: usize, has: impl Fn(&str) -> bool) -> Option<usize> {
    (i + 1..p.entries.len()).find(|&j| has(&p.entries[j].key))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pl() -> Playlist {
        Playlist {
            name: "Besprechung Di".into(),
            entries: ["a", "b", "c"]
                .iter()
                .map(|k| Entry {
                    key: k.to_string(),
                    note: String::new(),
                })
                .collect(),
        }
    }

    #[test]
    fn roundtrip_and_missing_file() {
        let dir = std::env::temp_dir().join(format!("pl-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(load(&dir).unwrap().is_empty());
        let mut p = pl();
        p.entries[1].note = "Sperre zu früh".into();
        save(&dir, std::slice::from_ref(&p)).unwrap();
        assert_eq!(load(&dir).unwrap(), vec![p]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn order_and_play_on() {
        let mut p = pl();
        assert!(shift(&mut p, 2, -1));
        assert!(!shift(&mut p, 0, -1));
        let keys: Vec<&str> = p.entries.iter().map(|e| e.key.as_str()).collect();
        assert_eq!(keys, vec!["a", "c", "b"]);
        // a missing scene is skipped
        assert_eq!(next_entry(&p, 0, |k| k != "c"), Some(2));
        assert_eq!(next_entry(&p, 2, |_| true), None);
        assert_eq!(
            new_name(&[Playlist {
                name: "Playlist 1".into(),
                entries: vec![]
            }]),
            "Playlist 2"
        );
    }
}
