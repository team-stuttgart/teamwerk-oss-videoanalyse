//! Flicker figures of a track set: short track pieces (a ring that appears and vanishes)
//! and back-and-forth switches between two tracks of one person.

use std::collections::HashSet;

use crate::{Row, Set};

/// A piece shorter than this (seconds from first to last frame) counts as short.
pub const SHORT_PIECE_S: f64 = 0.5;
/// A short piece is a switch when another track of the role ended at most this many
/// frames before it starts, at most SWITCH_M away.
pub const SWITCH_FRAMES: i64 = 3;
pub const SWITCH_M: f64 = 3.0;

/// Flicker counts, within a frame range.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Flicker {
    /// all pieces (runs of consecutive frames of one track)
    pub pieces: usize,
    /// short pieces: [without number, with number] × [only estimated, measured]
    pub short: [[usize; 2]; 2],
    /// short pieces that take over from another track of the role
    pub switches: usize,
    /// positions of field players, and those with a number
    pub positions: usize,
    pub numbered: usize,
}

impl Flicker {
    pub fn short_total(&self) -> usize {
        self.short.iter().flatten().sum()
    }

    /// Two lines for reports.
    pub fn lines(&self, minutes: f64) -> String {
        let n = self.short_total();
        let pct = |a: usize, b: usize| if b == 0 { 0.0 } else { 100.0 * a as f64 / b as f64 };
        let per_min = if minutes > 0.0 { format!(", {:.0} je Minute", n as f64 / minutes) } else { String::new() };
        format!(
            "  kurze Wegstücke (< {SHORT_PIECE_S} s): {n} von {} Stücken{per_min}; ohne Nummer {:.0} %, nur geschätzt {:.0} %\n  \
             Hin-und-her-Wechsel (kurzes Stück übernimmt ≤ {SWITCH_FRAMES} Bilder nach einem anderen Weg, ≤ {SWITCH_M} m): {}\n  \
             Positionen mit Nummer (Feldspieler): {:.1} %\n",
            self.pieces,
            pct(self.short[0][0] + self.short[0][1], n),
            pct(self.short[0][0] + self.short[1][0], n),
            self.switches,
            pct(self.numbered, self.positions),
        )
    }
}

fn field_player(role: &str) -> bool {
    role == "heim" || role == "gast"
}

/// Counts the flicker of the rows within frames from..=to.
pub fn flicker(set: &Set, from: i64, to: i64) -> Flicker {
    let mut out = Flicker::default();
    let present: HashSet<(i64, i64)> =
        set.rows.iter().filter(|r| r.frame >= from && r.frame <= to).map(|r| (r.frame, r.track)).collect();
    for r in set.rows.iter().filter(|r| r.frame >= from && r.frame <= to && field_player(&r.role)) {
        out.positions += 1;
        out.numbered += (r.number > 0) as usize;
    }
    for id in set.tracks() {
        let rows: Vec<&Row> =
            set.of_idx(id).iter().map(|&i| &set.rows[i]).filter(|r| r.frame >= from && r.frame <= to).collect();
        let mut start = 0;
        for i in 1..=rows.len() {
            if i < rows.len() && rows[i].frame == rows[i - 1].frame + 1 {
                continue;
            }
            let piece = &rows[start..i];
            start = i;
            out.pieces += 1;
            let (a, b) = (piece[0], piece[piece.len() - 1]);
            if b.time_s - a.time_s >= SHORT_PIECE_S - 1e-9 {
                continue;
            }
            let numbered = piece.iter().any(|r| r.number > 0) as usize;
            let measured = piece.iter().any(|r| r.status == "gemessen") as usize;
            out.short[numbered][measured] += 1;
            // takes over from a track of the role that just ended nearby
            let switch = (a.frame - SWITCH_FRAMES..a.frame).rev().any(|f| {
                set.at_idx(f).iter().map(|&k| &set.rows[k]).any(|o| {
                    o.track != id
                        && o.role == a.role
                        && !present.contains(&(f + 1, o.track))
                        && (o.x - a.x).hypot(o.y - a.y) <= SWITCH_M
                })
            });
            out.switches += switch as usize;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::from_rows;

    fn row(frame: i64, track: i64, x: f64, number: i64, status: &str) -> Row {
        Row {
            frame,
            time_s: frame as f64 / 25.0,
            track,
            role: "gast".into(),
            number,
            x,
            status: status.into(),
            ..Default::default()
        }
    }

    #[test]
    fn counts_short_pieces_and_switches() {
        let mut rows = Vec::new();
        // track 1: long, numbered
        rows.extend((0..50).map(|f| row(f, 1, 0.0, 7, "gemessen")));
        // tracks 2 and 3 take turns at one spot: 2 in 0-4, 3 in 5-9, 2 in 10-14
        rows.extend((0..5).map(|f| row(f, 2, 5.0, 0, "gemessen")));
        rows.extend((5..10).map(|f| row(f, 3, 5.2, 0, "gemessen")));
        rows.extend((10..15).map(|f| row(f, 2, 5.1, 0, "gemessen")));
        // track 4: a short estimate far away
        rows.extend((20..23).map(|f| row(f, 4, 20.0, 0, "interpoliert")));
        let fl = flicker(&from_rows(rows), 0, i64::MAX);
        assert_eq!(fl.pieces, 5);
        assert_eq!(fl.short, [[1, 3], [0, 0]]);
        // 3 takes over from 2 at frame 5, 2 from 3 at frame 10; not the first piece of 2
        assert_eq!(fl.switches, 2);
        assert_eq!(fl.positions, 50 + 15 + 3);
        assert_eq!(fl.numbered, 50);
        // a range cuts the pieces
        assert_eq!(flicker(&from_rows(vec![row(0, 1, 0.0, 0, "gemessen")]), 1, 5).pieces, 0);
    }
}
