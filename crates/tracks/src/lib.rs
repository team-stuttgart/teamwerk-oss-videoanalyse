//! Reads tracks.csv (written by `hb players`) for the later steps (ball, goals,
//! statistics). No OpenCV. Port of internal/tracks.

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, ErrorKind};
use std::path::Path;

use anyhow::{Result, anyhow};
use hb_detections::Person;
use hb_usererr::user_err;

mod flicker;
pub use flicker::{Flicker, SHORT_PIECE_S, flicker};

/// Row is one track position.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Row {
    pub frame: i64,
    pub time_s: f64,
    pub track: i64,
    pub role: String,
    /// 0 unknown
    pub number: i64,
    pub x: f64,
    pub y: f64,
    /// smoothed
    pub xs: f64,
    pub ys: f64,
    /// foot point, NaN if predicted
    pub u: f64,
    pub v: f64,
    pub status: String,
}

/// Set is all rows, indexed.
#[derive(Debug, Clone, Default)]
pub struct Set {
    pub rows: Vec<Row>,
    /// row indices sorted by frame
    by_track: HashMap<i64, Vec<usize>>,
    by_frame: HashMap<i64, Vec<usize>>,
}

/// strconv.Atoi with the error ignored (0).
fn atoi0(s: &str) -> i64 {
    let d = s.strip_prefix(['+', '-']).unwrap_or(s);
    if d.is_empty() || !d.bytes().all(|b| b.is_ascii_digit()) {
        return 0;
    }
    s.parse().unwrap_or(0)
}

/// Read loads tracks.csv.
pub fn read(path: impl AsRef<Path>) -> Result<Set> {
    let path = path.as_ref();
    let f = match File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == ErrorKind::NotFound => {
            return Err(user_err!("{} fehlt: zuerst `hb players` ausführen", path.display()));
        }
        Err(e) => return Err(anyhow!("open {}: {}", path.display(), hb_detections::go_io_msg(&e))),
    };
    let recs = hb_gocompat::csv::Reader::new(BufReader::new(f)).read_all()?;
    let num = |x: &str| -> f64 {
        if x.is_empty() {
            return f64::NAN;
        }
        hb_cliutil::parse_float(x).unwrap_or(0.0)
    };
    let mut rows = Vec::with_capacity(recs.len());
    for r in recs.iter().skip(1) {
        rows.push(Row {
            frame: atoi0(&r[0]),
            time_s: num(&r[1]),
            track: atoi0(&r[2]),
            role: r[3].clone(),
            number: atoi0(&r[4]),
            x: num(&r[5]),
            y: num(&r[6]),
            xs: num(&r[7]),
            ys: num(&r[8]),
            u: num(&r[9]),
            v: num(&r[10]),
            status: r[11].clone(),
        });
    }
    Ok(from_rows(rows))
}

/// FromRows builds a set from rows (tests, synthetic data).
pub fn from_rows(rows: Vec<Row>) -> Set {
    let mut s = Set { rows, ..Default::default() };
    s.index();
    s
}

impl Set {
    fn index(&mut self) {
        self.by_track.clear();
        self.by_frame.clear();
        for (i, r) in self.rows.iter().enumerate() {
            self.by_track.entry(r.track).or_default().push(i);
            self.by_frame.entry(r.frame).or_default().push(i);
        }
        let rows = &self.rows;
        for idx in self.by_track.values_mut() {
            hb_gocompat::sort::slice(idx, |a, b| rows[*a].frame < rows[*b].frame);
        }
    }

    /// Tracks returns the track ids.
    pub fn tracks(&self) -> Vec<i64> {
        let mut out: Vec<i64> = self.by_track.keys().copied().collect();
        out.sort_unstable();
        out
    }

    /// Of returns the rows of one track (sorted by frame).
    pub fn of(&self, track: i64) -> Vec<Row> {
        self.by_track.get(&track).map(|idx| idx.iter().map(|&i| self.rows[i].clone()).collect()).unwrap_or_default()
    }

    /// Row indices of one track (sorted by frame), without copying.
    pub fn of_idx(&self, track: i64) -> &[usize] {
        self.by_track.get(&track).map(|v| v.as_slice()).unwrap_or(&[])
    }

    /// At returns the rows of one frame.
    pub fn at(&self, frame: i64) -> Vec<Row> {
        self.by_frame.get(&frame).map(|idx| idx.iter().map(|&i| self.rows[i].clone()).collect()).unwrap_or_default()
    }

    /// Row indices of one frame, without copying.
    pub fn at_idx(&self, frame: i64) -> &[usize] {
        self.by_frame.get(&frame).map(|v| v.as_slice()).unwrap_or(&[])
    }

    /// Info returns role and number of a track.
    pub fn info(&self, track: i64) -> (String, i64) {
        match self.by_track.get(&track).and_then(|idx| idx.first()) {
            None => (String::new(), 0),
            Some(&i) => (self.rows[i].role.clone(), self.rows[i].number),
        }
    }

    /// Role of a track ("" if unknown), without copying.
    pub fn role(&self, track: i64) -> &str {
        match self.by_track.get(&track).and_then(|idx| idx.first()) {
            None => "",
            Some(&i) => &self.rows[i].role,
        }
    }

    /// PositionAt returns the smoothed position of a track at a frame (or the nearest row
    /// within 5 frames).
    pub fn position_at(&self, track: i64, frame: i64) -> Option<[f64; 2]> {
        let idx = self.of_idx(track);
        let k = idx.partition_point(|&i| self.rows[i].frame < frame) as i64;
        let (mut best, mut bd) = (None, 6);
        for j in [k - 1, k] {
            if j >= 0 && (j as usize) < idx.len() {
                let d = (self.rows[idx[j as usize]].frame - frame).abs();
                if d < bd {
                    best = Some(idx[j as usize]);
                    bd = d;
                }
            }
        }
        best.map(|b| [self.rows[b].xs, self.rows[b].ys])
    }

    /// ByFrameDetection returns a lookup from a detection to its track (matched by frame
    /// and foot point).
    pub fn by_frame_detection(&self, _people: &[Person]) -> impl Fn(&Person) -> Option<i64> + '_ {
        move |p: &Person| {
            let (fu, fv) = p.foot();
            for &i in self.at_idx(p.frame) {
                let r = &self.rows[i];
                if (r.u - fu).abs() < 0.06 && (r.v - fv).abs() < 0.06 {
                    return Some(r.track);
                }
            }
            None
        }
    }

    /// NumberAt returns the number of a track at (or within 0.5 s of) a time, 0 if unknown.
    pub fn number_at(&self, track: i64, t: f64) -> i64 {
        let (mut best, mut bd) = (0, 0.5);
        for &i in self.of_idx(track) {
            let r = &self.rows[i];
            let d = (r.time_s - t).abs();
            if d <= bd {
                best = r.number;
                bd = d;
            }
        }
        best
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_and_lookups() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("tracks.csv");
        std::fs::write(
            &p,
            "frame,time_s,track,role,number,x,y,x_smooth,y_smooth,u,v,status\n\
             2,0.1,5,heim,7,1,2,1.1,2.1,10,20,gemessen\n\
             1,0.0,5,heim,7,1,2,1.0,2.0,,,praediziert\n\
             1,0.0,6,gast,,3,4,3,4,30,40,gemessen\n",
        )
        .unwrap();
        let s = read(&p).unwrap();
        assert_eq!(s.tracks(), vec![5, 6]);
        assert_eq!(s.of(5).iter().map(|r| r.frame).collect::<Vec<_>>(), vec![1, 2]);
        assert!(s.of(5)[0].u.is_nan());
        assert_eq!(s.info(6), ("gast".to_string(), 0));
        assert_eq!(s.position_at(5, 8), None);
        assert_eq!(s.position_at(5, 7), Some([1.1, 2.1]));
        assert_eq!(s.number_at(5, 0.4), 7);
        assert_eq!(s.number_at(5, 0.7), 0);
        let look = s.by_frame_detection(&[]);
        let p = Person { frame: 1, x1: 29.0, x2: 31.0, y2: 40.0, ..Default::default() };
        assert_eq!(look(&p), Some(6));
        assert!(hb_usererr::is(&read(d.path().join("x.csv")).unwrap_err()));
    }
}
