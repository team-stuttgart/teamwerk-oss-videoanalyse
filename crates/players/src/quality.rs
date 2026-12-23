//! Evaluation of the back numbers against a hand labelling (quality.go).

use std::collections::BTreeMap;
use std::fmt;

use anyhow::{Result, anyhow};
use hb_tracks::{Row, Set};

/// GroundTruthCSV is the optional hand labelling of back numbers in a run: one row per
/// labelled position (frame, time_s, team, u, v, number); team "x" marks a person who is
/// not a field player (referee, spectator).
pub const GROUND_TRUTH_CSV: &str = "gt_numbers.csv";

/// NumberQuality is the share of field-player positions with a number and, if a hand
/// labelling exists, how its labelled positions came out.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct NumberQuality {
    pub field: i64,
    pub numbered: i64,
    pub labelled: bool,
    pub right: i64,
    pub wrong: i64,
    pub none: i64,
    /// labelled player not found as field player
    pub lost: i64,
    /// Jumps: a player's position moving faster than JUMP_SPEED between samples
    /// JUMP_STEP_S apart (a number on a wrong track piece); seconds: time covered by
    /// field players.
    pub jumps: i64,
    pub seconds: f64,
}

/// Identity jump measure (change identity-continuity): m/s, faster than any player.
pub const JUMP_SPEED: f64 = 15.0;
pub const JUMP_STEP_S: f64 = 0.2;

/// count_jumps counts jumps per player (team, number) on the smoothed positions. (Go
/// iterates the players in map order; the count does not depend on it.)
pub(crate) fn count_jumps(rows: &[Row]) -> (i64, f64) {
    let mut by: BTreeMap<(String, i64), Vec<&Row>> = BTreeMap::new();
    let (mut t0, mut t1) = (f64::INFINITY, f64::NEG_INFINITY);
    for r in rows {
        if !field_role(&r.role) {
            continue;
        }
        t0 = crate::go_min(t0, r.time_s);
        t1 = crate::go_max(t1, r.time_s);
        if r.number != 0 {
            by.entry((r.role.clone(), r.number)).or_default().push(r);
        }
    }
    let mut jumps = 0;
    for rs in by.values_mut() {
        hb_gocompat::sort::slice(rs, |a, b| a.time_s < b.time_s);
        let mut last = rs[0];
        for &r in &rs[1..] {
            let dt = r.time_s - last.time_s;
            if dt < JUMP_STEP_S {
                continue;
            }
            if dt <= 2.5 * JUMP_STEP_S && crate::go_hypot(r.xs - last.xs, r.ys - last.ys) > JUMP_SPEED * dt {
                jumps += 1;
            }
            last = r;
        }
    }
    let seconds = if t1 > t0 { t1 - t0 } else { 0.0 };
    (jumps, seconds)
}


fn atoi(s: &str) -> i64 {
    s.parse().unwrap_or(0)
}

fn parse_float(s: &str) -> f64 {
    s.parse().unwrap_or(0.0)
}

/// MeasureNumbers evaluates the numbers in a tracks.csv against the run's hand labelling.
pub fn measure_numbers(run_dir: &str, ts: &Set) -> Result<NumberQuality> {
    let mut q = NumberQuality::default();
    (q.jumps, q.seconds) = count_jumps(&ts.rows);
    for r in &ts.rows {
        if field_role(&r.role) {
            q.field += 1;
            if r.number != 0 {
                q.numbered += 1;
            }
        }
    }
    let path = format!("{run_dir}/{GROUND_TRUTH_CSV}");
    let f = match std::fs::File::open(&path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(q),
        Err(e) => return Err(anyhow!("open {}: {}", path, hb_detections::go_io_msg(&e))),
    };
    let recs = hb_gocompat::csv::Reader::new(std::io::BufReader::new(f))
        .read_all()
        .map_err(|e| anyhow!("{}: {:#}", GROUND_TRUTH_CSV, e))?;
    q.labelled = true;
    for rec in recs.iter().skip(1) {
        if rec.len() < 6 || rec[2] == "x" {
            continue;
        }
        let frame = atoi(&rec[0]);
        let u = parse_float(&rec[3]);
        let v = parse_float(&rec[4]);
        let want = atoi(&rec[5]);
        let mut hit: Option<Row> = None;
        for r in ts.at(frame) {
            if (r.u - u).abs() < 1.5 && (r.v - v).abs() < 1.5 {
                hit = Some(r);
            }
        }
        match hit {
            Some(h) if field_role(&h.role) => {
                if h.number == 0 {
                    q.none += 1;
                } else if h.number == want {
                    q.right += 1;
                } else {
                    q.wrong += 1;
                }
            }
            _ => q.lost += 1,
        }
    }
    Ok(q)
}

fn field_role(role: &str) -> bool {
    !role.is_empty() && hb_teams::team_of(role) == role
}

impl fmt::Display for NumberQuality {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Feldspieler-Positionen mit Nummer: {:.1} %",
            100.0 * self.numbered as f64 / f64::max(1.0, self.field as f64)
        )?;
        if self.seconds > 0.0 {
            write!(
                f,
                "\nIdentitätssprünge (> {:.0} m/s): {} in {:.0} s, {:.1} je Minute",
                JUMP_SPEED,
                self.jumps,
                self.seconds,
                60.0 * self.jumps as f64 / self.seconds
            )?;
        }
        if self.labelled {
            let n = f64::max(1.0, (self.right + self.wrong + self.none + self.lost) as f64);
            write!(
                f,
                "\nHandbeschriftung ({}): {} richtig ({:.0} %), {} falsch ({:.0} %), {} ohne Nummer, {} nicht als Feldspieler",
                GROUND_TRUTH_CSV,
                self.right,
                100.0 * self.right as f64 / n,
                self.wrong,
                100.0 * self.wrong as f64 / n,
                self.none,
                self.lost
            )?;
        }
        Ok(())
    }
}
