//! The hand-labelled ground truth possession_gt.csv. Port of internal/possession/gt.go.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{BufReader, BufWriter, ErrorKind, Write};
use std::path::{Path, PathBuf};

use anyhow::{Result, anyhow};

/// States of a labelled second.
pub const HOLDER: &str = "halter"; // a player has the ball
pub const FREE: &str = "frei"; // ball free (flight, floor) at a point
pub const PAUSE: &str = "pause"; // play interrupted (time-out, waiting for throw-off, before/after)
pub const UNCLEAR: &str = "unklar"; // not counted

/// Label is the ground truth of one second.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Label {
    pub time_s: f64,
    pub frame: i64,
    pub state: String,
    /// holder track (0 otherwise)
    pub track: i64,
    /// clicked image point (holder: the click on the player)
    pub u: f64,
    pub v: f64,
}

/// GT is the ground truth file possession_gt.csv of a run.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GT {
    pub path: PathBuf,
    /// key: second index (round(TimeS))
    pub labels: BTreeMap<i64, Label>,
}

pub(crate) fn atoi0(s: &str) -> i64 {
    let d = s.strip_prefix(['+', '-']).unwrap_or(s);
    if d.is_empty() || !d.bytes().all(|b| b.is_ascii_digit()) {
        return 0;
    }
    s.parse().unwrap_or(0)
}

pub(crate) fn atof0(s: &str) -> f64 {
    hb_cliutil::parse_float(s).unwrap_or(0.0)
}

/// LoadGT reads the file; a missing file gives an empty set.
pub fn load_gt(path: impl AsRef<Path>) -> Result<GT> {
    let path = path.as_ref();
    let mut g = GT { path: path.to_path_buf(), labels: BTreeMap::new() };
    let f = match File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(g),
        Err(e) => return Err(anyhow!("open {}: {}", path.display(), crate::go_io_msg(&e))),
    };
    let recs = hb_gocompat::csv::Reader::new(BufReader::new(f))
        .read_all()
        .map_err(|e| anyhow!("{}: {:#}", path.display(), e))?;
    for (i, r) in recs.iter().enumerate() {
        if i == 0 || r.len() < 6 {
            continue;
        }
        let l = Label {
            time_s: atof0(&r[0]),
            frame: atoi0(&r[1]),
            state: r[2].clone(),
            track: atoi0(&r[3]),
            u: atof0(&r[4]),
            v: atof0(&r[5]),
        };
        g.labels.insert(key(l.time_s), l);
    }
    Ok(g)
}

/// Key is the second index of a time.
pub fn key(t: f64) -> i64 {
    t.round() as i64
}

impl GT {
    /// Set stores a label and writes the file at once.
    pub fn set(&mut self, l: Label) -> Result<()> {
        self.labels.insert(key(l.time_s), l);
        self.save()
    }

    /// Save writes all labels sorted by time.
    pub fn save(&self) -> Result<()> {
        let mut tmp = self.path.as_os_str().to_owned();
        tmp.push(".tmp");
        let tmp = PathBuf::from(tmp);
        let f = File::create(&tmp).map_err(|e| anyhow!("open {}: {}", tmp.display(), crate::go_io_msg(&e)))?;
        let mut w = hb_gocompat::csv::Writer::new(BufWriter::new(f));
        w.write(&["time_s", "frame", "state", "track", "u", "v"])?;
        for l in self.labels.values() {
            w.write(&[
                format!("{:.3}", l.time_s),
                l.frame.to_string(),
                l.state.clone(),
                l.track.to_string(),
                format!("{:.1}", l.u),
                format!("{:.1}", l.v),
            ])?;
        }
        w.flush()?;
        let mut bw = w.into_inner();
        bw.flush()?;
        drop(bw);
        fs::rename(&tmp, &self.path)?;
        Ok(())
    }

    /// FirstOpen returns the index of the first second in seconds without a label (len if
    /// all are labelled).
    pub fn first_open(&self, seconds: &[f64]) -> usize {
        for (i, &t) in seconds.iter().enumerate() {
            if !self.labels.contains_key(&key(t)) {
                return i;
            }
        }
        seconds.len()
    }
}

/// Point is an integer image point (Go image.Point).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Point {
    pub x: i64,
    pub y: i64,
}

/// pt is image.Pt.
pub fn pt(x: i64, y: i64) -> Point {
    Point { x, y }
}

impl Point {
    /// In reports whether p is in r (Go image.Point.In).
    pub fn is_in(&self, r: &Rect) -> bool {
        r.min.x <= self.x && self.x < r.max.x && r.min.y <= self.y && self.y < r.max.y
    }
}

/// Rect is an integer rectangle (Go image.Rectangle), max exclusive.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Rect {
    pub min: Point,
    pub max: Point,
}

/// rect is image.Rect (canonical: min <= max).
pub fn rect(mut x0: i64, mut y0: i64, mut x1: i64, mut y1: i64) -> Rect {
    if x0 > x1 {
        std::mem::swap(&mut x0, &mut x1);
    }
    if y0 > y1 {
        std::mem::swap(&mut y0, &mut y1);
    }
    Rect { min: pt(x0, y0), max: pt(x1, y1) }
}

impl Rect {
    pub fn dx(&self) -> i64 {
        self.max.x - self.min.x
    }
    pub fn dy(&self) -> i64 {
        self.max.y - self.min.y
    }
}

/// Person is a field player's box in a frame with its track.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Person {
    pub track: i64,
    pub bbox: Rect,
}

/// HolderAt returns the player clicked at p: the person whose box (widened by 30 % of its
/// height to each side and upwards, for arms and a ball held high) contains p, the one
/// with the nearest box centre if several do. None: the click is on no player.
pub fn holder_at(people: &[Person], p: Point) -> Option<i64> {
    let (mut best, mut bd) = (0, f64::INFINITY);
    for q in people {
        let h = q.bbox.dy();
        let m = h * 3 / 10;
        let r = rect(q.bbox.min.x - m, q.bbox.min.y - m, q.bbox.max.x + m, q.bbox.max.y);
        if !p.is_in(&r) {
            continue;
        }
        let c = pt((q.bbox.min.x + q.bbox.max.x) / 2, (q.bbox.min.y + q.bbox.max.y) / 2);
        let d = ((p.x - c.x) as f64).hypot((p.y - c.y) as f64);
        if d < bd {
            best = q.track;
            bd = d;
        }
    }
    if bd == f64::INFINITY { None } else { Some(best) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gt_write_and_resume() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("possession_gt.csv");
        let mut g = load_gt(&path).unwrap();
        g.set(Label { time_s: 60.02, frame: 1774, state: HOLDER.into(), track: 12, u: 500.0, v: 400.0 }).unwrap();
        g.set(Label { time_s: 61.01, frame: 1803, state: PAUSE.into(), ..Default::default() }).unwrap();
        // overwrite second 60
        g.set(Label { time_s: 59.98, frame: 1773, state: FREE.into(), u: 640.0, v: 480.0, ..Default::default() }).unwrap();
        let g2 = load_gt(&path).unwrap();
        assert_eq!(g2.labels.len(), 2, "{} labels, want 2", g2.labels.len());
        let l = &g2.labels[&60];
        assert!(l.state == FREE && l.u == 640.0 && l.frame == 1773, "second 60 = {l:?}, want the overwritten free ball");
        let got = g2.first_open(&[60.0, 61.0, 62.0, 63.0]);
        assert_eq!(got, 2, "first open index {got}, want 2");
    }

    #[test]
    fn holder_at_cases() {
        let people = [Person { track: 1, bbox: rect(100, 100, 130, 200) }, Person { track: 2, bbox: rect(140, 110, 170, 210) }];
        let cases = [
            (pt(115, 150), 1, true), // on the body
            (pt(95, 80), 1, true),   // ball held high and to the side
            (pt(135, 150), 1, true), // between both, nearer to 1's centre
            (pt(160, 150), 2, true), // on player 2
            (pt(300, 150), 0, false), // free ball
        ];
        for (p, want, want_ok) in cases {
            let got = holder_at(&people, p);
            assert_eq!((got.unwrap_or(0), got.is_some()), (want, want_ok), "click {p:?}");
        }
    }
}
