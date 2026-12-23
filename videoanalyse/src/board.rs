//! The hall's scoreboard for `hb scoreboard` (scoreboard.json), set while measuring the court:
//! its four corners on one keyframe, then three boxes on the rectified board – game clock,
//! home goals, guest goals – which are split into the digit cells. Or: no scoreboard in this
//! hall (match.json "scoreboard": "keine"), then reading the board and the goal search are
//! skipped.

use serde_json::{Value, json};
use std::path::Path;

/// Keys of scoreboard.json set by hand (see hb_scoreboard::Layout) that a save keeps.
const KEEP: [&str; 2] = ["slant", "lit_share"];

/// Corners in clicking order.
pub const CORNERS: [&str; 4] = ["oben links", "oben rechts", "unten rechts", "unten links"];
/// The boxes in drawing order.
pub const BOXES: [&str; 3] = ["die Spielzeit (alle vier Ziffern)", "die Tore Heim", "die Tore Gast"];

/// Digit cells as share of a box: start and width. The clock has a colon between minutes and
/// seconds (Leonberg: 0, 0.27, 0.58, 0.80 of the clock, each 0.2 wide).
const CLOCK: [(f64, f64); 4] = [(0.0, 0.2), (0.27, 0.2), (0.58, 0.2), (0.80, 0.2)];
const SCORE: [(f64, f64); 2] = [(0.0, 0.46), (0.54, 0.46)];

#[derive(Default, Clone, Debug, PartialEq)]
pub struct Board {
    /// no scoreboard in the hall
    pub none: bool,
    /// keyframe of the corners
    pub frame: Option<i64>,
    /// TL, TR, BR, BL in image pixels of `frame`
    pub corners: Vec<[f64; 2]>,
    /// clock, home, guest: x0, y0, x1, y1 as share of the rectified board
    pub boxes: Vec<[f64; 4]>,
}

impl Board {
    /// Size of the rectified board in reference pixels, as `hb scoreboard` takes it.
    pub fn size(&self) -> (f64, f64) {
        match self.corners.as_slice() {
            [tl, tr, _, bl] => ((tr[0] - tl[0]).abs().max(1.0), (bl[1] - tl[1]).abs().max(1.0)),
            _ => (1.0, 1.0),
        }
    }

    pub fn complete(&self) -> bool {
        self.frame.is_some() && self.corners.len() == 4 && self.boxes.len() == 3
    }

    /// Reads match.json ("scoreboard") and scoreboard.json.
    pub fn load(dir: &Path) -> Board {
        let read = |f: &str| {
            std::fs::read_to_string(dir.join(f))
                .ok()
                .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        };
        let mut b = Board {
            none: read("match.json").is_some_and(|v| v["scoreboard"] == "keine"),
            ..Board::default()
        };
        let Some(v) = read("scoreboard.json") else { return b };
        let corners: Vec<[f64; 2]> = v["corners"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|c| Some([c[0].as_f64()?, c[1].as_f64()?]))
            .collect();
        if corners.len() != 4 {
            return b;
        }
        b.frame = v["frame"].as_i64();
        b.corners = corners;
        let (w, h) = b.size();
        // a box around the cells of each group
        for key in ["clock", "home", "guest"] {
            let cells: Vec<[f64; 4]> = v[key]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|c| Some([c["X"].as_f64()?, c["Y"].as_f64()?, c["W"].as_f64()?, c["H"].as_f64()?]))
                .collect();
            if cells.is_empty() {
                b.boxes.clear();
                break;
            }
            let x0 = cells.iter().map(|c| c[0]).fold(f64::INFINITY, f64::min);
            let y0 = cells.iter().map(|c| c[1]).fold(f64::INFINITY, f64::min);
            let x1 = cells.iter().map(|c| c[0] + c[2]).fold(f64::NEG_INFINITY, f64::max);
            let y1 = cells.iter().map(|c| c[1] + c[3]).fold(f64::NEG_INFINITY, f64::max);
            b.boxes.push([x0 / w, y0 / h, x1 / w, y1 / h]);
        }
        b
    }

    /// The content of scoreboard.json (None until complete).
    pub fn layout(&self) -> Option<Value> {
        if !self.complete() {
            return None;
        }
        let (w, h) = self.size();
        let r1 = |x: f64| (x * 10.0).round() / 10.0;
        let cells = |b: &[f64; 4], split: &[(f64, f64)]| -> Value {
            let (bw, bh) = ((b[2] - b[0]) * w, (b[3] - b[1]) * h);
            split
                .iter()
                .map(|(s, cw)| json!({"X": r1(b[0] * w + s * bw), "Y": r1(b[1] * h), "W": r1(cw * bw), "H": r1(bh)}))
                .collect()
        };
        Some(json!({
            "frame": self.frame,
            "corners": self.corners.iter().map(|c| [r1(c[0]), r1(c[1])]).collect::<Vec<_>>(),
            "clock": cells(&self.boxes[0], &CLOCK),
            "home": cells(&self.boxes[1], &SCORE),
            "guest": cells(&self.boxes[2], &SCORE),
        }))
    }

    /// Writes scoreboard.json once complete.
    pub fn save(&self, dir: &Path) -> Result<(), String> {
        let Some(mut v) = self.layout() else { return Ok(()) };
        // settings of the reading that are not drawn here (italic digits, lit threshold) stay
        if let Some(old) = std::fs::read_to_string(dir.join("scoreboard.json"))
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        {
            for key in KEEP {
                if let Some(x) = old.get(key) {
                    v[key] = x.clone();
                }
            }
        }
        let mut out = serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?;
        out.push('\n');
        let p = dir.join("scoreboard.json");
        let tmp = p.with_extension("json.tmp");
        std::fs::write(&tmp, out)
            .and_then(|_| std::fs::rename(&tmp, &p))
            .map_err(|e| format!("{}: {e}", p.display()))
    }

    /// Removes scoreboard.json (start again or no board).
    pub fn remove(dir: &Path) -> Result<(), String> {
        match std::fs::remove_file(dir.join("scoreboard.json")) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("scoreboard.json: {e}")),
            _ => Ok(()),
        }
    }

    /// The digit cells as x0, y0, x1, y1 share of the rectified board (for drawing).
    pub fn cell_shares(&self) -> Vec<[f64; 4]> {
        let mut out = vec![];
        for (k, b) in self.boxes.iter().enumerate() {
            let split: &[(f64, f64)] = if k == 0 { &CLOCK } else { &SCORE };
            let bw = b[2] - b[0];
            for (s, w) in split {
                out.push([b[0] + s * bw, b[1], b[0] + (s + w) * bw, b[3]]);
            }
        }
        out
    }

    /// Image pixel of a point of the rectified board (fx, fy as share): bilinear between the
    /// corners (the board is small, perspective hardly matters).
    pub fn at(&self, fx: f64, fy: f64) -> [f64; 2] {
        let c = &self.corners;
        let top = [c[0][0] + (c[1][0] - c[0][0]) * fx, c[0][1] + (c[1][1] - c[0][1]) * fx];
        let bot = [c[3][0] + (c[2][0] - c[3][0]) * fx, c[3][1] + (c[2][1] - c[3][1]) * fx];
        [top[0] + (bot[0] - top[0]) * fy, top[1] + (bot[1] - top[1]) * fy]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_round_trip() {
        let dir = std::env::temp_dir().join(format!("spielwerk-board-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // Leonberg: board 79 x 68 px
        let b = Board {
            none: false,
            frame: Some(1200),
            corners: vec![[537.0, 107.0], [616.0, 107.0], [616.0, 175.0], [537.0, 175.0]],
            boxes: vec![[0.25, 0.0, 0.7, 0.2], [0.05, 0.4, 0.26, 0.58], [0.62, 0.4, 0.83, 0.58]],
        };
        b.save(&dir).unwrap();
        let v: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("scoreboard.json")).unwrap()).unwrap();
        assert_eq!(v["frame"], 1200);
        assert_eq!(v["clock"].as_array().unwrap().len(), 4);
        assert_eq!(v["home"].as_array().unwrap().len(), 2);
        // clock: 0.45 of 79 px wide, first digit at 0.25 * 79 = 19.75 → 19.8
        assert_eq!(v["clock"][0]["X"], 19.8);
        // hand settings of the reading survive a save
        let mut hand = v.clone();
        hand["slant"] = 0.12.into();
        hand["lit_share"] = 0.55.into();
        std::fs::write(dir.join("scoreboard.json"), hand.to_string()).unwrap();
        b.save(&dir).unwrap();
        let v: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("scoreboard.json")).unwrap()).unwrap();
        assert_eq!((v["slant"].as_f64(), v["lit_share"].as_f64()), (Some(0.12), Some(0.55)));
        let back = Board::load(&dir);
        assert_eq!(back.frame, b.frame);
        assert_eq!(back.corners, b.corners);
        for (x, y) in back.boxes.iter().zip(&b.boxes) {
            for i in 0..4 {
                assert!((x[i] - y[i]).abs() < 0.01, "{x:?} {y:?}");
            }
        }
        Board::remove(&dir).unwrap();
        assert_eq!(Board::load(&dir), Board::default());
        std::fs::write(dir.join("match.json"), r#"{"scoreboard":"keine"}"#).unwrap();
        assert!(Board::load(&dir).none);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn bilinear_corners() {
        let b = Board {
            corners: vec![[0.0, 0.0], [10.0, 0.0], [12.0, 8.0], [2.0, 8.0]],
            ..Board::default()
        };
        assert_eq!(b.at(0.0, 0.0), [0.0, 0.0]);
        assert_eq!(b.at(1.0, 1.0), [12.0, 8.0]);
        assert_eq!(b.at(0.5, 0.5), [6.0, 4.0]);
    }
}
