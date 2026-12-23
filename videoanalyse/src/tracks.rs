//! Player tracks of a run (`tracks.csv`), camera per frame (`poses.csv`) and lens
//! (`calibration.json`), with the projection of court points into the image (as in hb's
//! `camera.Project`).

use std::collections::HashMap;
use std::path::Path;

/// Role of a track.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Role {
    Home,
    Guest,
    KeeperHome,
    KeeperGuest,
    Referee,
    Unknown,
}

impl Role {
    fn parse(s: &str) -> Role {
        match s {
            "heim" => Role::Home,
            "gast" => Role::Guest,
            "tw_heim" => Role::KeeperHome,
            "tw_gast" => Role::KeeperGuest,
            "schiri" => Role::Referee,
            _ => Role::Unknown,
        }
    }

    /// Team side ("heim"/"gast") of players and keepers.
    pub fn side(self) -> Option<&'static str> {
        match self {
            Role::Home | Role::KeeperHome => Some("heim"),
            Role::Guest | Role::KeeperGuest => Some("gast"),
            _ => None,
        }
    }

    pub fn keeper(self) -> bool {
        matches!(self, Role::KeeperHome | Role::KeeperGuest)
    }
}

/// The person to follow: a player by side and back number (across track changes), or a
/// track without number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Who {
    Player(String, u32),
    Track(u32),
}

impl Who {
    pub fn matches(&self, r: &Row) -> bool {
        match self {
            Who::Player(side, n) => r.number == *n && r.role.side() == Some(side.as_str()),
            Who::Track(t) => r.track == *t,
        }
    }
}

/// Fastest plausible run of a player (m/s) and slack (m): a trail is broken where two
/// positions are further apart, e.g. where a number changes persons.
const TRAIL_MAX_SPEED: f64 = 9.0;
const TRAIL_SLACK_M: f64 = 1.0;

/// One track in one frame.
#[derive(Debug, Clone, Copy)]
pub struct Row {
    pub track: u32,
    pub role: Role,
    /// 0 = unknown
    pub number: u32,
    /// Court position (smoothed), metres.
    pub x: f64,
    pub y: f64,
    /// Measured foot point in video pixels, NaN when predicted.
    pub u: f64,
    pub v: f64,
}

/// Rotation world → camera.
pub type Rot = [[f64; 3]; 3];

/// Lens and camera centre (fixed for the run).
#[derive(Debug, Clone, Copy)]
pub struct Camera {
    pub f: f64,
    pub cx: f64,
    pub cy: f64,
    pub k1: f64,
    pub k2: f64,
    pub c: [f64; 3],
}

impl Camera {
    /// Projects court point `p` (metres, z up) with rotation `r` to video pixels; None behind
    /// the camera or far outside the lens model.
    /// Distance of court point `p` in front of the camera (along the viewing axis), metres.
    pub fn depth(&self, r: &Rot, p: [f64; 3]) -> f64 {
        let d = [p[0] - self.c[0], p[1] - self.c[1], p[2] - self.c[2]];
        r[2][0] * d[0] + r[2][1] * d[1] + r[2][2] * d[2]
    }

    pub fn project(&self, r: &Rot, p: [f64; 3]) -> Option<(f64, f64)> {
        let d = [p[0] - self.c[0], p[1] - self.c[1], p[2] - self.c[2]];
        let q: Vec<f64> = (0..3)
            .map(|i| r[i][0] * d[0] + r[i][1] * d[1] + r[i][2] * d[2])
            .collect();
        if q[2] <= 1e-9 {
            return None;
        }
        let (xn, yn) = (q[0] / q[2], q[1] / q[2]);
        let r2 = xn * xn + yn * yn;
        if r2 > 1.0 {
            return None; // the radial model folds back beyond this
        }
        let k = 1.0 + self.k1 * r2 + self.k2 * r2 * r2;
        Some((xn * k * self.f + self.cx, yn * k * self.f + self.cy))
    }
}

/// Rotation matrix of a (not necessarily normalised) quaternion w, x, y, z.
pub fn rot_from_quat(w: f64, x: f64, y: f64, z: f64) -> Rot {
    let n = (w * w + x * x + y * y + z * z).sqrt();
    let (w, x, y, z) = (w / n, x / n, y / n, z / n);
    [
        [
            1.0 - 2.0 * (y * y + z * z),
            2.0 * (x * y - z * w),
            2.0 * (x * z + y * w),
        ],
        [
            2.0 * (x * y + z * w),
            1.0 - 2.0 * (x * x + z * z),
            2.0 * (y * z - x * w),
        ],
        [
            2.0 * (x * z - y * w),
            2.0 * (y * z + x * w),
            1.0 - 2.0 * (x * x + y * y),
        ],
    ]
}

/// One video frame of the tracks.
#[derive(Debug, Clone)]
pub struct Frame {
    pub t: f64,
    pub rows: std::ops::Range<usize>,
    pub rot: Option<Rot>,
}

/// All tracks of a run.
#[derive(Clone)]
pub struct Tracks {
    pub camera: Camera,
    /// Sorted by time.
    pub frames: Vec<Frame>,
    pub rows: Vec<Row>,
    /// Per track: (time, du, dv) = measured foot point − projected court position, sorted by
    /// time; its running median corrects the projection without the jitter of the measurement.
    pub offsets: HashMap<u32, Vec<(f64, f64, f64)>>,
}

/// Hand labels (number_edits.json, read by `hb players` too): a label is applied to a track
/// at most LABEL_MAX_M from its position, in the frame at most LABEL_MAX_DT_S from its time;
/// the number runs along the track across gaps up to LABEL_GAP_S.
pub const LABEL_FILE: &str = "number_edits.json";
const LABEL_MAX_M: f64 = 1.5;
const LABEL_MAX_DT_S: f64 = 0.1;
const LABEL_GAP_S: f64 = 1.0;

/// A back number set by hand: at `time_s` the field player of `side` at (x, y) wears `number`.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Label {
    pub side: String,
    pub number: u32,
    pub time_s: f64,
    pub x: f64,
    pub y: f64,
    #[serde(default)]
    pub track: u32,
}

/// Labels of the run in `dir`; none without the file.
pub fn load_labels(dir: &Path) -> Result<Vec<Label>, String> {
    let p = dir.join(LABEL_FILE);
    let Ok(text) = std::fs::read_to_string(&p) else {
        return Ok(vec![]);
    };
    #[derive(serde::Deserialize)]
    struct F {
        labels: Vec<Label>,
    }
    serde_json::from_str::<F>(&text)
        .map(|f| f.labels)
        .map_err(|e| format!("{LABEL_FILE}: {e}"))
}

/// Writes all labels (replacing the file atomically).
pub fn save_labels(dir: &Path, labels: &[Label]) -> Result<(), String> {
    let p = dir.join(LABEL_FILE);
    let tmp = p.with_extension("json.tmp");
    let v = serde_json::json!({"format_version": 1, "labels": labels});
    let mut text = serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?;
    text.push('\n');
    std::fs::write(&tmp, text)
        .and_then(|_| std::fs::rename(&tmp, &p))
        .map_err(|e| format!("{}: {e}", p.display()))
}

/// Window of the running median of the foot offset (± seconds).
pub const OFFSET_WINDOW_S: f64 = 1.0;

impl Tracks {
    /// Loads the three files; `Ok(None)` when one of them is missing.
    pub fn load(dir: &Path) -> Result<Option<Tracks>, String> {
        let read = |name: &str| std::fs::read_to_string(dir.join(name)).ok();
        let (Some(tr), Some(po), Some(ca)) = (read("tracks.csv"), read("poses.csv"), read("calibration.json")) else {
            return Ok(None);
        };
        let camera = parse_camera(&ca).map_err(|e| format!("calibration.json: {e}"))?;
        let poses = parse_poses(&po).map_err(|e| format!("poses.csv: {e}"))?;
        let (frames, rows) = parse_tracks(&tr, &poses).map_err(|e| format!("tracks.csv: {e}"))?;
        let (frames, rows) = calm(frames, rows);
        let mut offsets: HashMap<u32, Vec<(f64, f64, f64)>> = HashMap::new();
        for f in &frames {
            for r in &rows[f.rows.clone()] {
                if let (Some(rot), false) = (&f.rot, r.u.is_nan())
                    && let Some((u, v)) = camera.project(rot, [r.x, r.y, 0.0])
                {
                    offsets.entry(r.track).or_default().push((f.t, r.u - u, r.v - v));
                }
            }
        }
        Ok(Some(Tracks {
            camera,
            frames,
            rows,
            offsets,
        }))
    }

    /// Index of the frame nearest to `t`, at most `tol` away.
    pub fn frame_at(&self, t: f64, tol: f64) -> Option<usize> {
        let i = self.frames.partition_point(|f| f.t < t);
        let mut best = None;
        for j in [i.wrapping_sub(1), i] {
            if let Some(f) = self.frames.get(j) {
                let d = (f.t - t).abs();
                if d <= tol && best.is_none_or(|(_, bd)| d < bd) {
                    best = Some((j, d));
                }
            }
        }
        best.map(|(j, _)| j)
    }

    pub fn rows_of(&self, frame: usize) -> &[Row] {
        &self.rows[self.frames[frame].rows.clone()]
    }

    /// Median offset (du, dv) of the measured foot point of `track` within ±OFFSET_WINDOW_S of
    /// `t`; zero without measurements.
    pub fn foot_offset(&self, track: u32, t: f64) -> (f64, f64) {
        let Some(o) = self.offsets.get(&track) else {
            return (0.0, 0.0);
        };
        let a = o.partition_point(|q| q.0 < t - OFFSET_WINDOW_S);
        let b = o.partition_point(|q| q.0 <= t + OFFSET_WINDOW_S);
        if a >= b {
            return (0.0, 0.0);
        }
        let med = |k: fn(&(f64, f64, f64)) -> f64| {
            let mut v: Vec<f64> = o[a..b].iter().map(k).collect();
            v.sort_by(f64::total_cmp);
            v[v.len() / 2]
        };
        (med(|q| q.1), med(|q| q.2))
    }

    /// The row of `who` in `frame`; with several rows (a number on two tracks) the one of
    /// track `prev`, else the first.
    pub fn row_of(&self, frame: usize, who: &Who, prev: Option<u32>) -> Option<Row> {
        let mut c = self.rows_of(frame).iter().filter(|r| who.matches(r)).peekable();
        let first = **c.peek()?;
        Some(c.find(|r| Some(r.track) == prev).copied().unwrap_or(first))
    }

    /// Court positions of `who` in (t − secs, t], as pieces: following the person across
    /// tracks (nearest row when a number is on two tracks), broken where the step is faster
    /// than a player runs.
    pub fn person_trail(&self, who: &Who, t: f64, secs: f64) -> Vec<Vec<(f64, f64)>> {
        let a = self.frames.partition_point(|f| f.t <= t - secs);
        let b = self.frames.partition_point(|f| f.t <= t);
        let mut out: Vec<Vec<(f64, f64)>> = Vec::new();
        let mut last: Option<(f64, f64, f64)> = None;
        for f in &self.frames[a..b] {
            let rows = &self.rows[f.rows.clone()];
            let near = |r: &&Row| last.map_or(0.0, |(_, x, y)| (r.x - x).hypot(r.y - y));
            let Some(r) = rows
                .iter()
                .filter(|r| who.matches(r))
                .min_by(|p, q| near(p).total_cmp(&near(q)))
            else {
                continue;
            };
            let jump =
                last.is_none_or(|(lt, x, y)| (r.x - x).hypot(r.y - y) > TRAIL_MAX_SPEED * (f.t - lt) + TRAIL_SLACK_M);
            if jump {
                out.push(Vec::new());
            }
            out.last_mut().expect("piece").push((r.x, r.y));
            last = Some((f.t, r.x, r.y));
        }
        out.retain(|p| p.len() > 1);
        out
    }

    /// Sets `number` on `track` from the frame nearest `t` forwards and backwards while the
    /// track keeps the number it has there and is missing at most LABEL_GAP_S; in those
    /// frames other tracks of the side lose `number`. Returns the frames changed.
    pub fn set_number(&mut self, track: u32, t: f64, number: u32) -> usize {
        let find = |s: &Tracks, fi: usize| s.frames[fi].rows.clone().find(|&k| s.rows[k].track == track);
        let Some(start) = self.frame_at(t, LABEL_MAX_DT_S).filter(|&fi| find(self, fi).is_some()) else {
            return 0;
        };
        let k0 = find(self, start).expect("row");
        let (old, side) = (self.rows[k0].number, self.rows[k0].role.side());
        let mut changed = Vec::new();
        for dir in [1isize, -1] {
            let mut fi = start as isize;
            let mut seen = self.frames[start].t;
            while fi >= 0 && (fi as usize) < self.frames.len() {
                let f = fi as usize;
                if dir == -1 && f == start {
                    fi += dir;
                    continue;
                }
                match find(self, f) {
                    Some(k) if self.rows[k].number == old => {
                        self.rows[k].number = number;
                        changed.push(f);
                        seen = self.frames[f].t;
                    }
                    Some(_) => break,
                    None if (self.frames[f].t - seen).abs() > LABEL_GAP_S => break,
                    None => {}
                }
                fi += dir;
            }
        }
        for &f in &changed {
            for k in self.frames[f].rows.clone() {
                let r = &mut self.rows[k];
                if r.track != track && r.number == number && r.role.side() == side {
                    r.number = 0;
                }
            }
        }
        changed.len()
    }

    /// Applies a hand label: on its track if that is at the spot, else on the nearest
    /// field player of the side within LABEL_MAX_M. Returns the frames changed.
    pub fn apply_label(&mut self, l: &Label) -> usize {
        let Some(fi) = self.frame_at(l.time_s, LABEL_MAX_DT_S) else {
            return 0;
        };
        let near = |r: &Row| (r.x - l.x).hypot(r.y - l.y);
        let cands: Vec<&Row> = self
            .rows_of(fi)
            .iter()
            .filter(|r| matches!(r.role, Role::Home | Role::Guest) && r.role.side() == Some(l.side.as_str()))
            .filter(|r| near(r) <= LABEL_MAX_M)
            .collect();
        let track = cands
            .iter()
            .find(|r| r.track == l.track)
            .or_else(|| cands.iter().min_by(|a, b| near(a).total_cmp(&near(b))))
            .map(|r| r.track);
        match track {
            Some(tr) => self.set_number(tr, l.time_s, l.number),
            None => 0,
        }
    }

    /// Back numbers per side seen in at least `min_frames` frames, sorted.
    pub fn numbers(&self, min_frames: usize) -> Vec<(String, u32)> {
        let mut n: HashMap<(&str, u32), usize> = HashMap::new();
        for r in &self.rows {
            if let (Some(side), true) = (r.role.side(), r.number > 0) {
                *n.entry((side, r.number)).or_default() += 1;
            }
        }
        let mut out: Vec<(String, u32)> = n
            .into_iter()
            .filter(|(_, c)| *c >= min_frames)
            .map(|((s, num), _)| (s.to_string(), num))
            .collect();
        out.sort();
        out
    }
}

pub fn parse_camera(text: &str) -> Result<Camera, String> {
    let v: serde_json::Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let cam = &v["camera"];
    let i = &cam["intrinsics"];
    let num = |x: &serde_json::Value, k: &str| x[k].as_f64().ok_or(format!("{k} fehlt"));
    let c = cam["C"].as_array().filter(|a| a.len() == 3).ok_or("C fehlt")?;
    let c: Vec<f64> = c.iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect();
    Ok(Camera {
        f: num(i, "f")?,
        cx: num(i, "cx")?,
        cy: num(i, "cy")?,
        k1: num(i, "k1")?,
        k2: num(i, "k2")?,
        c: [c[0], c[1], c[2]],
    })
}

/// Column indices of a CSV header.
fn header<'a>(line: &'a str, names: &[&str]) -> Result<Vec<usize>, String> {
    let cols: Vec<&'a str> = line.split(',').collect();
    names
        .iter()
        .map(|n| cols.iter().position(|c| c == n).ok_or(format!("Spalte {n} fehlt")))
        .collect()
}

fn parse_poses(text: &str) -> Result<HashMap<u32, Rot>, String> {
    let mut lines = text.lines();
    let h = header(lines.next().unwrap_or(""), &["frame", "qw", "qx", "qy", "qz", "status"])?;
    let mut out = HashMap::new();
    for l in lines {
        let f: Vec<&str> = l.split(',').collect();
        if f.get(h[5]) != Some(&"ok") {
            continue;
        }
        let q: Vec<f64> = h[1..5].iter().filter_map(|&i| f.get(i)?.parse().ok()).collect();
        if let (Ok(frame), 4) = (f[h[0]].parse::<u32>(), q.len()) {
            out.insert(frame, rot_from_quat(q[0], q[1], q[2], q[3]));
        }
    }
    Ok(out)
}

/// A track piece without a number shorter than this is not drawn (a ring that appears and
/// vanishes); a gap in a track up to this long is bridged at the interpolated position.
pub const CALM_S: f64 = 0.5;

/// Calm rings: bridges gaps up to CALM_S inside a track (linear court position, no foot
/// point, the number only where both sides agree), then leaves out pieces without a number
/// shorter than CALM_S. Pieces are runs of consecutive frames.
fn calm(frames: Vec<Frame>, rows: Vec<Row>) -> (Vec<Frame>, Vec<Row>) {
    // per track: (frame index, row), in frame order
    let mut by_track: HashMap<u32, Vec<(usize, Row)>> = HashMap::new();
    for (fi, f) in frames.iter().enumerate() {
        for r in &rows[f.rows.clone()] {
            by_track.entry(r.track).or_default().push((fi, *r));
        }
    }
    let mut per_frame: Vec<Vec<Row>> = vec![Vec::new(); frames.len()];
    let eps = 1e-6;
    let mut ids: Vec<u32> = by_track.keys().copied().collect();
    ids.sort_unstable();
    for id in ids {
        let pts = &by_track[&id];
        // bridged pieces
        let mut pieces: Vec<Vec<(usize, Row)>> = Vec::new();
        for &(fi, r) in pts {
            let Some(cur) = pieces.last_mut() else {
                pieces.push(vec![(fi, r)]);
                continue;
            };
            let (li, lr) = *cur.last().unwrap();
            if fi == li + 1 {
                cur.push((fi, r));
            } else if frames[fi].t - frames[li].t <= CALM_S + eps {
                let span = frames[fi].t - frames[li].t;
                for k in li + 1..fi {
                    let w = if span > 0.0 {
                        (frames[k].t - frames[li].t) / span
                    } else {
                        0.5
                    };
                    cur.push((
                        k,
                        Row {
                            x: lr.x + w * (r.x - lr.x),
                            y: lr.y + w * (r.y - lr.y),
                            u: f64::NAN,
                            v: f64::NAN,
                            number: if lr.number == r.number { r.number } else { 0 },
                            ..lr
                        },
                    ));
                }
                cur.push((fi, r));
            } else {
                pieces.push(vec![(fi, r)]);
            }
        }
        for p in pieces {
            let dur = frames[p[p.len() - 1].0].t - frames[p[0].0].t;
            if dur < CALM_S - eps && p.iter().all(|(_, r)| r.number == 0) {
                continue;
            }
            for (fi, r) in p {
                per_frame[fi].push(r);
            }
        }
    }
    let mut out_rows = Vec::with_capacity(rows.len());
    let out_frames = frames
        .into_iter()
        .zip(per_frame)
        .map(|(f, rs)| {
            let a = out_rows.len();
            out_rows.extend(rs);
            Frame {
                rows: a..out_rows.len(),
                ..f
            }
        })
        .collect();
    (out_frames, out_rows)
}

fn parse_tracks(text: &str, poses: &HashMap<u32, Rot>) -> Result<(Vec<Frame>, Vec<Row>), String> {
    let mut lines = text.lines();
    let h = header(
        lines.next().unwrap_or(""),
        &[
            "frame", "time_s", "track", "role", "number", "x_smooth", "y_smooth", "u", "v",
        ],
    )?;
    let mut by_frame: Vec<(u32, f64, Row)> = Vec::new();
    for l in lines {
        let f: Vec<&str> = l.split(',').collect();
        if f.len() < h.iter().max().map_or(0, |m| m + 1) {
            continue;
        }
        let p = |i: usize| f[h[i]].parse::<f64>().unwrap_or(f64::NAN);
        let (Ok(frame), Ok(track)) = (f[h[0]].parse::<u32>(), f[h[2]].parse::<u32>()) else {
            continue;
        };
        let row = Row {
            track,
            role: Role::parse(f[h[3]]),
            number: f[h[4]].parse().unwrap_or(0),
            x: p(5),
            y: p(6),
            u: p(7),
            v: p(8),
        };
        if row.x.is_nan() || row.y.is_nan() {
            continue;
        }
        by_frame.push((frame, p(1), row));
    }
    by_frame.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
    let mut frames: Vec<Frame> = Vec::new();
    let mut rows = Vec::with_capacity(by_frame.len());
    let mut last = None;
    for (frame, t, row) in by_frame {
        if last != Some(frame) {
            frames.push(Frame {
                t,
                rows: rows.len()..rows.len(),
                rot: poses.get(&frame).copied(),
            });
            last = Some(frame);
        }
        rows.push(row);
        if let Some(f) = frames.last_mut() {
            f.rows.end = rows.len();
        }
    }
    Ok((frames, rows))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quat_identity_and_projection() {
        let r = rot_from_quat(1.0, 0.0, 0.0, 0.0);
        let cam = Camera {
            f: 1000.0,
            cx: 640.0,
            cy: 360.0,
            k1: 0.0,
            k2: 0.0,
            c: [0.0, 0.0, -10.0],
        };
        assert_eq!(cam.project(&r, [0.0, 0.0, 0.0]), Some((640.0, 360.0)));
        assert_eq!(cam.project(&r, [1.0, 0.0, 0.0]), Some((740.0, 360.0)));
        assert_eq!(cam.project(&r, [0.0, 0.0, -20.0]), None); // behind
    }

    #[test]
    fn calm_hides_short_anonymous_pieces_and_bridges_gaps() {
        let row = |track, number, x| Row {
            track,
            role: Role::Guest,
            number,
            x,
            y: 0.0,
            u: 1.0,
            v: 1.0,
        };
        // 25 frames at 25 fps; track 1 numbered with a gap of 4 frames, track 2 anonymous
        // for 5 frames (0.16 s), track 3 anonymous for 20 frames, track 4 numbered for 2
        let mut rows = Vec::new();
        let mut frames = Vec::new();
        for k in 0..25usize {
            let a = rows.len();
            if !(10..14).contains(&k) {
                rows.push(row(1, 7, k as f64));
            }
            if (3..8).contains(&k) {
                rows.push(row(2, 0, 50.0));
            }
            if k < 20 {
                rows.push(row(3, 0, 30.0));
            }
            if k < 2 {
                rows.push(row(4, 9, 40.0));
            }
            frames.push(Frame {
                t: k as f64 / 25.0,
                rows: a..rows.len(),
                rot: None,
            });
        }
        let (frames, rows) = calm(frames, rows);
        let of = |fi: usize| -> Vec<u32> { rows[frames[fi].rows.clone()].iter().map(|r| r.track).collect() };
        assert_eq!(of(5), vec![1, 3]); // track 2 is hidden
        assert_eq!(of(1), vec![1, 3, 4]); // short but numbered: kept
        // the gap of track 1 is filled on the line, without a foot point, with its number
        let r = rows[frames[11].rows.clone()][0];
        assert_eq!((r.track, r.number, r.x), (1, 7, 11.0));
        assert!(r.u.is_nan());
        // a gap longer than CALM_S stays open
        let mut rows2 = Vec::new();
        let mut frames2 = Vec::new();
        for k in [0usize, 1, 30, 31] {
            let a = rows2.len();
            rows2.push(row(1, 7, 0.0));
            frames2.push(Frame {
                t: k as f64 / 25.0,
                rows: a..rows2.len(),
                rot: None,
            });
        }
        // (frames without any row are missing from the list; the time decides)
        let (_, rows2) = calm(frames2, rows2);
        assert_eq!(rows2.len(), 4);
    }

    /// Rings that appear per minute in a real run, raw and calm (HB_CALM_RUN=<run dir>,
    /// HB_CALM_FROM/TO seconds): `cargo test --release calm_on_a_run -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn calm_on_a_run() {
        let dir = std::path::PathBuf::from(std::env::var("HB_CALM_RUN").unwrap());
        let env = |k: &str, d: f64| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
        let (a, b) = (env("HB_CALM_FROM", 0.0), env("HB_CALM_TO", 1e9));
        let tr = std::fs::read_to_string(dir.join("tracks.csv")).unwrap();
        let (frames, rows) = parse_tracks(&tr, &HashMap::new()).unwrap();
        let appear = |frames: &[Frame], rows: &[Row]| {
            let mut n = 0;
            let mut prev: std::collections::HashSet<u32> = Default::default();
            for f in frames.iter().filter(|f| f.t >= a && f.t <= b) {
                let cur: std::collections::HashSet<u32> = rows[f.rows.clone()].iter().map(|r| r.track).collect();
                n += cur.difference(&prev).count();
                prev = cur;
            }
            n
        };
        let raw = appear(&frames, &rows);
        let (cf, cr) = calm(frames, rows);
        println!("Ringe tauchen auf: roh {raw}, ruhig {}", appear(&cf, &cr));
    }

    #[test]
    fn frames_and_trail() {
        let csv = "frame,time_s,track,role,number,x,y,x_smooth,y_smooth,u,v,status\n\
                   2,0.077,1,heim,8,1,1,1.0,1.0,,,vorhergesagt\n\
                   1,0.044,1,heim,8,0,0,0.5,0.5,100,200,gemessen\n\
                   1,0.044,2,schiri,,0,0,3,3,10,20,gemessen\n";
        let (frames, rows) = parse_tracks(csv, &HashMap::new()).unwrap();
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[0].rows, 0..2);
        assert!(rows[2].u.is_nan());
        let t = Tracks {
            camera: Camera {
                f: 1.0,
                cx: 0.0,
                cy: 0.0,
                k1: 0.0,
                k2: 0.0,
                c: [0.0; 3],
            },
            frames,
            rows,
            offsets: HashMap::from([(1, vec![(0.0, 2.0, -1.0), (0.5, 4.0, -1.0), (0.9, 100.0, 5.0)])]),
        };
        assert_eq!(t.frame_at(0.05, 0.034), Some(0));
        assert_eq!(t.frame_at(0.07, 0.034), Some(1));
        assert_eq!(t.frame_at(0.5, 0.034), None);
        let who = Who::Player("heim".into(), 8);
        assert_eq!(t.person_trail(&who, 0.077, 4.0), vec![vec![(0.5, 0.5), (1.0, 1.0)]]);
        assert!(t.person_trail(&who, 0.05, 4.0).is_empty()); // a single point is no line
        assert_eq!(t.row_of(0, &Who::Track(2), None).map(|r| r.role), Some(Role::Referee));
        assert_eq!(t.numbers(1), vec![("heim".to_string(), 8)]);
        // running median: the outlier at 0.9 s does not move the ring at 0.2 s
        assert_eq!(t.foot_offset(1, 0.2), (4.0, -1.0));
        assert_eq!(t.foot_offset(1, 5.0), (0.0, 0.0));
        assert_eq!(t.foot_offset(2, 0.2), (0.0, 0.0));
    }

    /// The projection reproduces the measured foot points of the test run (median < 5 px).
    #[test]
    fn projection_matches_measured_feet() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../runs/leonberg-2026-09-20-h1");
        let Ok(Some(t)) = Tracks::load(&dir) else {
            eprintln!("Testlauf fehlt, übersprungen");
            return;
        };
        let mut err: Vec<f64> = Vec::new();
        for f in t.frames.iter().step_by(7) {
            let Some(r) = f.rot else { continue };
            for row in &t.rows[f.rows.clone()] {
                if row.u.is_nan() {
                    continue;
                }
                if let Some((u, v)) = t.camera.project(&r, [row.x, row.y, 0.0]) {
                    err.push((u - row.u).hypot(v - row.v));
                }
            }
        }
        err.sort_by(f64::total_cmp);
        let median = err[err.len() / 2];
        assert!(err.len() > 1000 && median < 5.0, "n={} median={median:.2}", err.len());
    }

    #[test]
    fn person_trail_follows_the_number() {
        // #8 on track 1, then on track 3 nearby (handover), in frame 4 also on track 5 far
        // away (a wrong reading: the nearer row wins), then only on track 5: a jump, new piece
        let csv = "frame,time_s,track,role,number,x,y,x_smooth,y_smooth,u,v,status\n\
                   1,0.1,1,heim,8,0,0,0,0,,,gemessen\n\
                   2,0.2,1,heim,8,0,0,0.5,0,,,gemessen\n\
                   3,0.3,3,heim,8,0,0,1.0,0,,,gemessen\n\
                   4,0.4,3,heim,8,0,0,1.5,0,,,gemessen\n\
                   4,0.4,5,heim,8,0,0,15,0,,,gemessen\n\
                   5,0.5,5,heim,8,0,0,15.5,0,,,gemessen\n\
                   6,0.6,5,heim,8,0,0,16,0,,,gemessen\n";
        let (frames, rows) = parse_tracks(csv, &HashMap::new()).unwrap();
        let t = Tracks {
            camera: Camera {
                f: 1.0,
                cx: 0.0,
                cy: 0.0,
                k1: 0.0,
                k2: 0.0,
                c: [0.0; 3],
            },
            frames,
            rows,
            offsets: HashMap::new(),
        };
        let who = Who::Player("heim".into(), 8);
        assert_eq!(
            t.person_trail(&who, 0.6, 4.0),
            vec![
                vec![(0.0, 0.0), (0.5, 0.0), (1.0, 0.0), (1.5, 0.0)],
                vec![(15.5, 0.0), (16.0, 0.0)]
            ]
        );
        // duplicate number: the previous track wins
        assert_eq!(t.row_of(3, &who, Some(5)).map(|r| r.track), Some(5));
        assert_eq!(t.row_of(3, &who, None).map(|r| r.track), Some(3));
        assert!(t.row_of(3, &Who::Player("gast".into(), 8), None).is_none());
    }

    #[test]
    fn hand_number_runs_along_the_track() {
        // track 1 (gast, no number) in frames 1-5 and 8 (gap 0.08 s), 38 from frame 9;
        // track 2 (gast) wears 77 in frames 1-3; track 3 (heim) wears 77 too.
        let mut csv = String::from("frame,time_s,track,role,number,x,y,x_smooth,y_smooth,u,v,status\n");
        for f in 1..=10 {
            let t = f as f64 * 0.04;
            if f != 6 && f != 7 {
                let n = if f >= 9 { "38" } else { "" };
                csv += &format!("{f},{t},1,gast,{n},0,0,1,1,,,gemessen\n");
            }
            if f <= 3 {
                csv += &format!("{f},{t},2,gast,77,0,0,5,5,,,gemessen\n");
                csv += &format!("{f},{t},3,heim,77,0,0,6,6,,,gemessen\n");
            }
        }
        let (frames, rows) = parse_tracks(&csv, &HashMap::new()).unwrap();
        let cam = Camera {
            f: 1.0,
            cx: 0.0,
            cy: 0.0,
            k1: 0.0,
            k2: 0.0,
            c: [0.0; 3],
        };
        let mut t = Tracks {
            camera: cam,
            frames,
            rows,
            offsets: HashMap::new(),
        };
        let l = Label {
            side: "gast".into(),
            number: 77,
            time_s: 0.12,
            x: 1.2,
            y: 1.0,
            track: 99,
        };
        assert_eq!(t.apply_label(&l), 6); // frames 1-5 and 8, not the 38 from frame 9 on
        let num = |t: &Tracks, f: usize, tr: u32| t.rows_of(f).iter().find(|r| r.track == tr).map(|r| r.number);
        assert_eq!(num(&t, 0, 1), Some(77));
        assert_eq!(num(&t, 5, 1), Some(77)); // frame 8, behind the gap
        assert_eq!(num(&t, 6, 1), Some(38));
        assert_eq!(num(&t, 0, 2), Some(0)); // the other guest loses 77
        assert_eq!(num(&t, 0, 3), Some(77)); // the home player keeps it
        let far = Label { x: 9.0, ..l.clone() };
        assert_eq!(t.apply_label(&far), 0);
        let dir = std::env::temp_dir().join(format!("spielwerk-labels-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(load_labels(&dir).unwrap().is_empty());
        save_labels(&dir, std::slice::from_ref(&l)).unwrap();
        assert_eq!(load_labels(&dir).unwrap(), vec![l]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
