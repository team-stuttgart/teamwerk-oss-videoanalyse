//! The per-frame output of `hb detect`: people (detections.csv) and ball candidates
//! (ball_candidates.csv). No OpenCV, so tracking and statistics can be tested without it.
//! Port of internal/detections.

use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{BufReader, BufWriter, ErrorKind};
use std::path::Path;

use anyhow::{Result, anyhow};
use hb_gocompat::csv;
use hb_usererr::user_err;

mod crops;
mod embeddings;
mod presence;
mod resume;

pub use crops::{Crop, CropWriter, create_crops, read_crops};
pub use embeddings::{
    EMBEDDING_DIM, EmbeddingWriter, cosine_distance, create_embeddings, decode_embedding, encode_embedding, read_embeddings,
};
pub use presence::{HEAD_M, MIN_STANDING_M, Presence, presence};
pub use resume::{trim_crops, trim_csv, trim_embeddings};

/// OffCourtMargin: people further than this outside the court are dropped (bench, stands).
pub const OFF_COURT_MARGIN: f64 = 1.0;

/// Person is one detected person with the floor position of the foot point.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Person {
    pub frame: i64,
    pub time_s: f64,
    pub score: f64,
    /// box in pixels
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
    /// floor position (m)
    pub x: f64,
    pub y: f64,
    /// box touches the bottom image border: feet possibly cut off
    pub edge: bool,
    /// mean Lab colour (OpenCV 8 bit scale) of torso and shorts
    pub torso: [f64; 3],
    pub shorts: [f64; 3],
}

impl Person {
    /// Foot is the foot point in pixels (centre of the bottom box edge).
    pub fn foot(&self) -> (f64, f64) {
        ((self.x1 + self.x2) / 2.0, self.y2)
    }

    /// Height of the box in pixels.
    pub fn height(&self) -> f64 {
        self.y2 - self.y1
    }
}

/// Ball candidate sources.
pub const SRC_DETECTOR: &str = "det";
pub const SRC_MOTION: &str = "motion";

/// BallCandidate is a possible ball position in the image.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BallCandidate {
    pub frame: i64,
    pub time_s: f64,
    pub src: String,
    pub score: f64,
    pub u: f64,
    pub v: f64,
    /// radius in pixels
    pub r: f64,
}

/// Distance in pixels from (u, v) to the nearest person box (0 inside one; infinite
/// without boxes).
pub fn box_distance(people: &[Person], u: f64, v: f64) -> f64 {
    let mut best = f64::INFINITY;
    for p in people {
        let dx = (p.x1 - u).max(0.0).max(u - p.x2);
        let dy = (p.y1 - v).max(0.0).max(v - p.y2);
        best = best.min(dx.hypot(dy));
    }
    best
}

/// OnCourt reports whether a floor position is on the court (plus margin). The goals
/// and the area behind the goal line up to the margin count as on court.
pub fn on_court(x: f64, y: f64, margin: f64) -> bool {
    x.abs() <= hb_court::HALF_X + margin && y.abs() <= hb_court::HALF_Y + margin
}

const PERSON_COLS: &[&str] = &[
    "frame", "time_s", "score", "x1", "y1", "x2", "y2", "x", "y", "edge", "torso_l", "torso_a", "torso_b", "shorts_l",
    "shorts_a", "shorts_b",
];
const BALL_COLS: &[&str] = &["frame", "time_s", "src", "score", "u", "v", "r"];

fn ff(v: f64, p: usize) -> String {
    format!("{v:.p$}")
}

/// Go's os error text of an io error ("open PATH: no such file or directory").
pub fn go_io_msg(e: &std::io::Error) -> String {
    match e.kind() {
        ErrorKind::NotFound => "no such file or directory".into(),
        ErrorKind::PermissionDenied => "permission denied".into(),
        _ => {
            let s = e.to_string();
            match s.find(" (os error") {
                Some(i) => s[..i].to_lowercase(),
                None => s,
            }
        }
    }
}

/// Opens a file for writing like os.OpenFile with O_CREATE|O_WRONLY and O_TRUNC or
/// O_APPEND.
pub(crate) fn open_write(path: &Path, append_mode: bool) -> Result<File> {
    let mut o = OpenOptions::new();
    o.create(true).write(true);
    if append_mode {
        o.append(true);
    } else {
        o.truncate(true);
    }
    o.open(path).map_err(|e| anyhow!("open {}: {}", path.display(), go_io_msg(&e)))
}

/// Writer appends people and ball candidates to the two CSV files.
pub struct Writer {
    pw: csv::Writer<BufWriter<File>>,
    bw: csv::Writer<BufWriter<File>>,
}

/// Create opens both files; with append_mode the files are continued (resume) and no
/// header is written.
pub fn create(person_path: &Path, ball_path: &Path, append_mode: bool) -> Result<Writer> {
    let pf = open_write(person_path, append_mode)?;
    let bf = open_write(ball_path, append_mode)?;
    let mut w = Writer { pw: csv::Writer::new(BufWriter::new(pf)), bw: csv::Writer::new(BufWriter::new(bf)) };
    if !append_mode {
        w.pw.write(PERSON_COLS)?;
        w.bw.write(BALL_COLS)?;
    }
    Ok(w)
}

impl Writer {
    /// WriteFrame writes all results of one frame and flushes, so an aborted run can
    /// resume after the last complete frame.
    pub fn write_frame(&mut self, people: &[Person], balls: &[BallCandidate]) -> Result<()> {
        for p in people {
            let e = if p.edge { "1" } else { "0" };
            self.pw.write(&[
                p.frame.to_string(),
                ff(p.time_s, 4),
                ff(p.score, 3),
                ff(p.x1, 1),
                ff(p.y1, 1),
                ff(p.x2, 1),
                ff(p.y2, 1),
                ff(p.x, 3),
                ff(p.y, 3),
                e.to_string(),
                ff(p.torso[0], 1),
                ff(p.torso[1], 1),
                ff(p.torso[2], 1),
                ff(p.shorts[0], 1),
                ff(p.shorts[1], 1),
                ff(p.shorts[2], 1),
            ])?;
        }
        for b in balls {
            self.bw.write(&[
                b.frame.to_string(),
                ff(b.time_s, 4),
                b.src.clone(),
                ff(b.score, 3),
                ff(b.u, 1),
                ff(b.v, 1),
                ff(b.r, 1),
            ])?;
        }
        self.pw.flush()?;
        self.bw.flush()?;
        Ok(())
    }

    /// Close closes both files.
    pub fn close(mut self) -> Result<()> {
        let e1 = self.pw.flush();
        let e2 = self.bw.flush();
        e1?;
        e2?;
        Ok(())
    }
}

/// WriteMarker records the last fully processed frame (resume point), because frames
/// without any detection leave no line in the CSV files.
/// Written via a temporary file, so an abort never leaves a half-written marker.
pub fn write_marker(path: &Path, frame: i64) -> Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = std::path::PathBuf::from(tmp);
    fs::write(&tmp, format!("{frame}\n")).map_err(|e| anyhow!("open {}: {}", tmp.display(), go_io_msg(&e)))?;
    fs::rename(&tmp, path).map_err(|e| anyhow!("rename {}: {}", tmp.display(), go_io_msg(&e)))
}

/// ReadMarker returns the last fully processed frame or -1.
pub fn read_marker(path: &Path) -> i64 {
    let Ok(b) = fs::read(path) else { return -1 };
    let s = String::from_utf8_lossy(&b);
    let s = s.trim_end_matches(['\n', '\r']);
    atoi(s).unwrap_or(-1)
}

/// strconv.Atoi (decimal, optional sign).
fn atoi(s: &str) -> Option<i64> {
    let d = s.strip_prefix(['+', '-']).unwrap_or(s);
    if d.is_empty() || !d.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

fn read_csv(
    path: &Path,
    what: &str,
    cols: &[&str],
    mut row: impl FnMut(&[String], &mut dyn FnMut(usize) -> f64) -> Result<()>,
) -> Result<()> {
    let f = match File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == ErrorKind::NotFound => {
            return Err(user_err!("{} fehlt ({}). Zuerst `hb detect` ausführen.", what, path.display()));
        }
        Err(e) => return Err(anyhow!("open {}: {}", path.display(), go_io_msg(&e))),
    };
    let mut r = csv::Reader::new(BufReader::new(f));
    let head = match r.read() {
        Ok(Some(h)) => h,
        Ok(None) => return Err(anyhow!("{}: EOF", path.display())),
        Err(e) => return Err(anyhow!("{}: {:#}", path.display(), e)),
    };
    if head.len() != cols.len() {
        return Err(user_err!("{}: unerwartete Spalten", path.display()));
    }
    let mut line = 1;
    loop {
        let rec = r.read();
        line += 1;
        let rec = match rec {
            Ok(None) => return Ok(()),
            Ok(Some(rec)) => rec,
            Err(e) => return Err(anyhow!("{} Zeile {}: {:#}", path.display(), line, e)),
        };
        let mut perr: Option<anyhow::Error> = None;
        let mut num = |i: usize| -> f64 {
            match hb_cliutil::parse_float(&rec[i]) {
                Some(v) => v,
                None => {
                    if perr.is_none() {
                        perr = Some(anyhow!(
                            "{} Zeile {} Spalte {}: strconv.ParseFloat: parsing {}: invalid syntax",
                            path.display(),
                            line,
                            cols[i],
                            hb_gocompat::quote(&rec[i])
                        ));
                    }
                    0.0
                }
            }
        };
        row(&rec, &mut num)?;
        if let Some(e) = perr {
            return Err(e);
        }
    }
}

/// ReadPeople reads detections.csv.
pub fn read_people(path: impl AsRef<Path>) -> Result<Vec<Person>> {
    let mut out = Vec::new();
    read_csv(path.as_ref(), "Personenerkennung", PERSON_COLS, |rec, n| {
        out.push(Person {
            frame: n(0) as i64,
            time_s: n(1),
            score: n(2),
            x1: n(3),
            y1: n(4),
            x2: n(5),
            y2: n(6),
            x: n(7),
            y: n(8),
            edge: rec[9] == "1",
            torso: [n(10), n(11), n(12)],
            shorts: [n(13), n(14), n(15)],
        });
        Ok(())
    })?;
    Ok(out)
}

/// ReadBalls reads ball_candidates.csv.
pub fn read_balls(path: impl AsRef<Path>) -> Result<Vec<BallCandidate>> {
    let mut out = Vec::new();
    read_csv(path.as_ref(), "Ballkandidaten", BALL_COLS, |rec, n| {
        out.push(BallCandidate {
            frame: n(0) as i64,
            time_s: n(1),
            src: rec[2].clone(),
            score: n(3),
            u: n(4),
            v: n(5),
            r: n(6),
        });
        Ok(())
    })?;
    Ok(out)
}

/// ByFrame groups people by frame.
pub fn by_frame(ps: &[Person]) -> HashMap<i64, Vec<Person>> {
    let mut m: HashMap<i64, Vec<Person>> = HashMap::new();
    for p in ps {
        m.entry(p.frame).or_default().push(*p);
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_read_roundtrip() {
        let d = tempfile::tempdir().unwrap();
        let (pp, bp) = (d.path().join("d.csv"), d.path().join("b.csv"));
        let mut w = create(&pp, &bp, false).unwrap();
        let p = Person { frame: 3, time_s: 0.1, score: 0.9, x1: 1.0, y1: 2.0, x2: 3.0, y2: 4.0, x: 1.5, y: -2.25, edge: true, ..Default::default() };
        w.write_frame(&[p], &[BallCandidate { frame: 3, src: SRC_MOTION.into(), ..Default::default() }]).unwrap();
        w.close().unwrap();
        let ps = read_people(&pp).unwrap();
        assert_eq!(ps, vec![p]);
        assert_eq!(read_balls(&bp).unwrap()[0].src, "motion");
        let e = read_people(d.path().join("x.csv")).unwrap_err();
        assert!(hb_usererr::is(&e));
        write_marker(&d.path().join("m"), 42).unwrap();
        assert_eq!(read_marker(&d.path().join("m")), 42);
        assert_eq!(read_marker(&d.path().join("n")), -1);
    }

    /// Golden cross-check against Go on the Leonberg fixture: all four readers, checksums.
    /// Golden (temporary Go test) in testdata/local, not in git.
    #[test]
    fn golden_leonberg() {
        let (Some(run), Some(go)) =
            (hb_testutil::fixture_run(), hb_testutil::golden(env!("CARGO_MANIFEST_DIR"), "local/leonberg_detections.json"))
        else {
            eprintln!("fixture or golden missing, skipped");
            return;
        };
        let ps = read_people(run.join("detections.csv")).unwrap();
        let bs = read_balls(run.join("ball_candidates.csv")).unwrap();
        let (cs, _) = read_crops(run.join("crops.bin")).unwrap();
        let (es, _) = read_embeddings(run.join("embeddings.bin")).unwrap();
        let (mut sp, mut sb, mut onc) = (0.0, 0.0, 0);
        for p in &ps {
            sp += p.x1 + p.y2 * 2.0 + p.x * 3.0 + p.torso[1] + p.shorts[2] + p.time_s;
            if on_court(p.x, p.y, OFF_COURT_MARGIN) {
                onc += 1;
            }
        }
        for b in &bs {
            sb += b.u + b.v * 2.0 + b.r * 3.0 + b.score;
        }
        let mut keys: Vec<_> = cs.keys().copied().collect();
        keys.sort();
        let (mut pix, mut dims) = (0i64, 0i64);
        for k in &keys {
            pix += cs[k].pix.iter().map(|&v| v as i64).sum::<i64>();
            dims += cs[k].w * 1000 + cs[k].h;
        }
        let mut ek: Vec<_> = es.keys().copied().collect();
        ek.sort();
        let mut se = 0.0;
        for k in &ek {
            for (i, &v) in es[k].iter().enumerate() {
                se += v as f64 * (i % 7 + 1) as f64;
            }
        }
        let d = cosine_distance(&es[&ek[0]], &es[&ek[ek.len() - 1]]);
        #[derive(serde::Serialize)]
        struct Out {
            balls: usize,
            balls_sum: f64,
            cos: f64,
            crop_dims: i64,
            crop_pix: i64,
            crops: usize,
            emb_sum: f64,
            embs: usize,
            frames: usize,
            on_court: i64,
            people: usize,
            people_sum: f64,
        }
        let out = Out {
            balls: bs.len(),
            balls_sum: sb,
            cos: d,
            crop_dims: dims,
            crop_pix: pix,
            crops: cs.len(),
            emb_sum: se,
            embs: es.len(),
            frames: by_frame(&ps).len(),
            on_court: onc,
            people: ps.len(),
            people_sum: sp,
        };
        let rust = String::from_utf8(hb_gocompat::json_marshal_indent(&out, " ").unwrap()).unwrap();
        hb_testutil::assert_matches_go("detections", &go, &rust);
    }
}
