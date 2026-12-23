//! Package scoreboard reads game clock and score from the hall's seven-segment
//! scoreboard. The camera only rotates, so the board always lies in the same viewing
//! directions: its corners, clicked once in one frame (scoreboard.json), are projected
//! into every frame, the board is rectified and the segments are sampled.
//!
//! Port of Go `internal/scoreboard` (scoreboard.go, run.go).

use std::fs;
use std::io::{BufWriter, ErrorKind};

use anyhow::Result;
use hb_geometry::CourtGeometry;
use hb_gocompat::join_path;
use hb_la::{M3, Vec2, Vec3};
use hb_usererr::user_err;
use hb_vision::MatU8;
use serde::Deserialize;

pub mod align;
pub mod fit;
pub mod place;

/// Scale of the rectified board: pixels per pixel of the reference frame.
pub const SCALE: f64 = 6.0;

/// Cell is a seven-segment digit cell in reference-frame pixels relative to the
/// board's top-left corner.
#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(default)]
pub struct Cell {
    #[serde(rename = "X", alias = "x")]
    pub x: f64,
    #[serde(rename = "Y", alias = "y")]
    pub y: f64,
    #[serde(rename = "W", alias = "w")]
    pub w: f64,
    #[serde(rename = "H", alias = "h")]
    pub h: f64,
}

/// Layout of the board (scoreboard.json).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Layout {
    /// reference frame
    pub frame: i64,
    /// TL, TR, BR, BL in pixels of the reference frame
    pub corners: [[f64; 2]; 4],
    /// minutes tens, minutes ones, seconds tens, seconds ones
    #[serde(deserialize_with = "hb_gocompat::null_as_empty")]
    pub clock: Vec<Cell>,
    /// tens, ones
    #[serde(deserialize_with = "hb_gocompat::null_as_empty")]
    pub home: Vec<Cell>,
    /// tens, ones
    #[serde(deserialize_with = "hb_gocompat::null_as_empty")]
    pub guest: Vec<Cell>,
    /// italic digits: horizontal shift of a segment per unit of height above the cell
    /// centre (0 upright; 0.12 ≈ 7°)
    pub slant: f64,
    /// a segment is lit at this share of the brightest segment of its cell (0: 0.78)
    pub lit_share: f64,
    /// brightness of a pixel: the middle of B, G, R instead of the brightest (LEDs whose
    /// core is overexposed to white and whose glow fills the unlit segments); chosen by
    /// `hb scoreboard` from a sample of frames, not stored
    #[serde(skip)]
    pub mid: bool,
}

/// Board is a layout bound to a calibrated run.
pub struct Board<'a> {
    pub l: Layout,
    geo: &'a CourtGeometry,
    /// world directions of the corners
    dirs: [Vec3; 4],
    /// size of the rectified area in reference pixels: the board plus a margin on every side
    w: f64,
    h: f64,
    /// margin around the board in reference pixels (x, y)
    pad: (f64, f64),
    /// the corners in the hall (`place`), for frames of other camera segments (change
    /// video-parts); None: the board is read in the segment of its reference frame only
    pub world: Option<[Vec3; 4]>,
}

/// Margin rectified around the clicked board, as a share of its width and height. Digits
/// often reach beyond the clicked corners (Frid/Mühl 19.12.: the top of the clock; Mössingen
/// 05.12.: the scores at the top edge), and a pose a few pixels off shifts them out; the
/// cells are fitted inside the larger area.
pub const PAD_X: f64 = 0.1;
pub const PAD_Y: f64 = 0.3;

/// Paths in the run directory.
pub fn layout_path(run_dir: &str) -> String {
    join_path(run_dir, "scoreboard.json")
}
pub fn readings_path(run_dir: &str) -> String {
    join_path(run_dir, "scoreboard.csv")
}

/// Load reads scoreboard.json.
pub fn load<'a>(path: &str, geo: &'a CourtGeometry) -> Result<Board<'a>> {
    let b = match fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == ErrorKind::NotFound => {
            return Err(user_err!("{} fehlt: Ecken der Anzeigetafel in einem Frame angeben", path));
        }
        Err(e) => return Err(e.into()),
    };
    let l: Layout = serde_json::from_slice(&b).map_err(|e| user_err!("{}: {}", path, e))?;
    // Corners set on a keyframe while measuring the court (before `hb track`) have no pose
    // yet: then the keyframe's rotation from the calibration.
    let Some(r) = geo.rotation(l.frame).or_else(|| geo.calibration.keyframe_rotations.get(&l.frame).copied()) else {
        return Err(user_err!("{}: Frame {} hat keine Kameraausrichtung", path, l.frame));
    };
    let intr = geo.intr_at(l.frame);
    let mut dirs = [[0.0; 3]; 4];
    for (i, c) in l.corners.iter().enumerate() {
        dirs[i] = hb_camera::pixel_to_world_ray(&intr, &r, [c[0], c[1]]);
    }
    let w = l.corners[1][0] - l.corners[0][0];
    let h = l.corners[3][1] - l.corners[0][1];
    let pad = ((w * PAD_X).round(), (h * PAD_Y).round());
    let mut l = l;
    for c in l.clock.iter_mut().chain(l.home.iter_mut()).chain(l.guest.iter_mut()) {
        c.x += pad.0;
        c.y += pad.1;
    }
    Ok(Board { l, geo, dirs, w: w + 2.0 * pad.0, h: h + 2.0 * pad.1, pad, world: None })
}

impl Board<'_> {
    /// Quad returns the board corners in a frame; None if the frame has no pose or the
    /// board is not fully inside the image.
    pub fn quad(&self, frame: i64, w: i64, h: i64) -> Option<[Vec2; 4]> {
        // another camera segment (change video-parts): the directions from its camera centre
        // to the board's place in the hall
        let dirs = if self.geo.segment_of(frame) == self.geo.segment_of(self.l.frame) {
            self.dirs
        } else {
            let c = self.geo.c_at(frame);
            self.world?.map(|p| [p[0] - c[0], p[1] - c[1], p[2] - c[2]])
        };
        let r = self.geo.rotation(frame)?;
        let intr = self.geo.intr_at(frame);
        let mut q = [[0.0; 2]; 4];
        for (i, d) in dirs.iter().enumerate() {
            let (uv, ok) = intr.ray_to_pixel(r.mul_vec(*d));
            if !ok || uv[0] < 2.0 || uv[1] < 2.0 || uv[0] > (w - 3) as f64 || uv[1] > (h - 3) as f64 {
                return None;
            }
            q[i] = uv;
        }
        Some(q)
    }

    /// Rectify warps the board and its margin into a frontal image of size (w·Scale) x (h·Scale).
    pub fn rectify(&self, img: &MatU8, frame: i64) -> Option<MatU8> {
        let q = self.quad(frame, img.cols() as i64, img.rows() as i64)?;
        let (ww, hh) = ((self.w * SCALE) as i64, (self.h * SCALE) as i64);
        let src = q.map(|p| [p[0] as f32, p[1] as f32]);
        let (x0, y0) = ((self.pad.0 * SCALE) as f32, (self.pad.1 * SCALE) as f32);
        let (x1, y1) = (ww as f32 - x0, hh as f32 - y0);
        let dst = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
        let m = hb_cv::get_perspective_transform(&src, &dst);
        Some(hb_cv::warp_perspective(img, &m, ww as usize, hh as usize))
    }

    /// Read decodes a rectified board.
    pub fn read(&self, rect: &MatU8) -> Reading {
        self.read_levels(&self.levels(rect))
    }

    fn decode(&self, lv: &[f64; 7], dark: f64, lit: f64) -> Digit {
        decode_share(lv, dark, lit, if self.l.lit_share > 0.0 { self.l.lit_share } else { LIT_SHARE })
    }

    /// The segment levels of all cells (clock, home, guest) of a rectified board.
    pub fn levels(&self, rect: &MatU8) -> Vec<[f64; 7]> {
        let (slant, mid) = (self.l.slant, self.l.mid);
        self.l.clock.iter().chain(&self.l.home).chain(&self.l.guest).map(|c| seg_levels(rect, c, slant, mid)).collect()
    }

    /// The decoded digits of all cells as text ("17:30 12 11"; "_" blank, "?" no digit).
    pub fn digits_text(&self, levels: &[[f64; 7]]) -> String {
        let Some((dark, lit)) = dark_lit(levels) else { return "(dunkel)".into() };
        let ds: Vec<String> = levels
            .iter()
            .map(|lv| match self.decode(lv, dark, lit).v {
                -1 => "_".to_string(),
                -2 => "?".to_string(),
                v => v.to_string(),
            })
            .collect();
        let (nc, nh) = (self.l.clock.len(), self.l.home.len());
        let mut out = String::new();
        for (i, d) in ds.iter().enumerate() {
            if i == nc || i == nc + nh {
                out.push(' ');
            } else if nc == 4 && i == 2 {
                out.push(':');
            }
            out += d;
        }
        out
    }

    /// Decodes the segment levels of all cells (see `levels`).
    pub fn read_levels(&self, levels: &[[f64; 7]]) -> Reading {
        let mut all: Vec<f64> = levels.iter().flatten().copied().collect();
        all.sort_by(|a, b| a.total_cmp(b));
        // Dark = low quantile (unlit segments), lit = high quantile.
        let dark = all[all.len() / 5];
        let lit = all[all.len() * 95 / 100];
        if lit - dark < 40.0 {
            return Reading { clock_s: -1, home: -1, guest: -1, ..Default::default() };
        }
        let nc = self.l.clock.len();
        let mut digits = Vec::with_capacity(levels.len());
        let mut conf = f64::INFINITY;
        for lv in levels {
            let d = self.decode(lv, dark, lit);
            conf = conf.min(d.conf);
            digits.push(d);
        }
        // Blank cells may lead or trail: boards align a one-digit score right (clock
        // minutes) or left (Leonberg's home score: 9 sits where 12 has its 1).
        let num = |ds: &[Digit]| -> i64 {
            let mut v = 0;
            let (mut seen, mut ended) = (false, false);
            for d in ds {
                match d.v {
                    -2 => return -1,
                    -1 => ended = seen,
                    _ => {
                        if ended {
                            return -1;
                        }
                        v = v * 10 + d.v;
                        seen = true;
                    }
                }
            }
            if !seen {
                return -1;
            }
            v
        };
        let mut r = Reading { conf, clock_s: -1, home: -1, guest: -1, ..Default::default() };
        if nc == 4 {
            let (m, s) = (num(&digits[0..2]), num(&digits[2..4]));
            if m >= 0 && (0..60).contains(&s) {
                r.clock_s = m * 60 + s;
            }
        }
        let nh = self.l.home.len();
        r.home = num(&digits[nc..nc + nh]);
        r.guest = num(&digits[nc + nh..]);
        // the sides read: a multiplexed board often shows only one of them in a frame
        let side_conf = |ds: &[Digit]| ds.iter().map(|d| d.conf).fold(f64::INFINITY, f64::min);
        r.score_conf = match (r.home >= 0, r.guest >= 0) {
            (true, true) => side_conf(&digits[nc..]),
            (true, false) => side_conf(&digits[nc..nc + nh]),
            (false, true) => side_conf(&digits[nc + nh..]),
            (false, false) => 0.0,
        };
        r
    }

    /// Debug lists the segment levels of all cells (for calibrating the layout).
    pub fn debug(&self, rect: &MatU8) -> String {
        let mut s = String::new();
        for group in [&self.l.clock, &self.l.home, &self.l.guest] {
            for c in group {
                let lv = seg_levels(rect, c, self.l.slant, self.l.mid);
                s += &format!(
                    "[{:3.0} {:3.0} {:3.0} {:3.0} {:3.0} {:3.0} {:3.0}] ",
                    lv[0], lv[1], lv[2], lv[3], lv[4], lv[5], lv[6]
                );
            }
            s += "| ";
        }
        s
    }
}

/// Dark (unlit) and lit level of a board: low and high quantile of all segment levels; None
/// when the board shows no contrast.
fn dark_lit(levels: &[[f64; 7]]) -> Option<(f64, f64)> {
    let mut all: Vec<f64> = levels.iter().flatten().copied().collect();
    if all.is_empty() {
        return None;
    }
    all.sort_by(|a, b| a.total_cmp(b));
    let (dark, lit) = (all[all.len() / 5], all[all.len() * 95 / 100]);
    (lit - dark >= 40.0).then_some((dark, lit))
}

/// Segments a..g as rectangles in unit cell coordinates (x0, y0, x1, y1).
const SEG_BOXES: [[f64; 4]; 7] = [
    [0.25, 0.00, 0.75, 0.14], // a top
    [0.78, 0.10, 1.00, 0.45], // b top right
    [0.78, 0.55, 1.00, 0.90], // c bottom right
    [0.25, 0.86, 0.75, 1.00], // d bottom
    [0.00, 0.55, 0.22, 0.90], // e bottom left
    [0.00, 0.10, 0.22, 0.45], // f top left
    [0.25, 0.43, 0.75, 0.57], // g middle
];

/// Digit patterns (segments a..g lit).
fn pattern(on: &[bool; 7]) -> Option<i64> {
    const T: bool = true;
    const F: bool = false;
    Some(match on {
        [T, T, T, T, T, T, F] => 0,
        [F, T, T, F, F, F, F] => 1,
        [T, T, F, T, T, F, T] => 2,
        [T, T, T, T, F, F, T] => 3,
        [F, T, T, F, F, T, T] => 4,
        [T, F, T, T, F, T, T] => 5,
        [T, F, T, T, T, T, T] => 6,
        [T, T, T, F, F, F, F] => 7,
        [T, T, T, T, T, T, T] => 8,
        [T, T, T, T, F, T, T] => 9,
        _ => return None,
    })
}

/// seg_levels samples the brightness of the 7 segments of a cell (max of R, G, B, i.e.
/// lit LEDs of any colour) in the rectified board.
fn seg_levels(bgr: &MatU8, c: &Cell, slant: f64, mid: bool) -> [f64; 7] {
    let mut out = [0.0; 7];
    for (i, s) in SEG_BOXES.iter().enumerate() {
        // italic: segments above the centre lie further right
        let dx = slant * c.h * (0.5 - (s[1] + s[3]) / 2.0);
        let mut x0 = ((c.x + dx + s[0] * c.w) * SCALE) as i64;
        let mut y0 = ((c.y + s[1] * c.h) * SCALE) as i64;
        let mut x1 = ((c.x + dx + s[2] * c.w) * SCALE).ceil() as i64;
        let mut y1 = ((c.y + s[3] * c.h) * SCALE).ceil() as i64;
        // image.Rect canonicalizes, Intersect with the image bounds
        if x0 > x1 {
            std::mem::swap(&mut x0, &mut x1);
        }
        if y0 > y1 {
            std::mem::swap(&mut y0, &mut y1);
        }
        let (rx0, ry0) = (x0.max(0), y0.max(0));
        let (rx1, ry1) = (x1.min(bgr.cols() as i64), y1.min(bgr.rows() as i64));
        if rx0 >= rx1 || ry0 >= ry1 {
            continue;
        }
        let reg = bgr.roi(rx0 as usize, ry0 as usize, (rx1 - rx0) as usize, (ry1 - ry0) as usize);
        out[i] = if mid {
            mean_mid(&reg)
        } else {
            let m = mean(&reg);
            m[0].max(m[1].max(m[2]))
        };
    }
    out
}

/// Mean over the pixels of the middle of B, G, R.
fn mean_mid(m: &MatU8) -> f64 {
    let mut s = 0u64;
    for p in m.data().chunks_exact(m.channels()) {
        s += p[0].max(p[1]).min(p[0].max(p[2])).min(p[1].max(p[2])) as u64;
    }
    let n = m.rows() * m.cols();
    if n > 0 { s as f64 / n as f64 } else { 0.0 }
}

/// `cv::mean` of a 3-channel 8-bit image: integer sums times 1/n.
fn mean(m: &MatU8) -> [f64; 3] {
    let mut s = [0u64; 3];
    for p in m.data().chunks_exact(m.channels()) {
        for c in 0..3 {
            s[c] += p[c] as u64;
        }
    }
    let n = m.rows() * m.cols();
    let scale = if n > 0 { 1.0 / n as f64 } else { 0.0 };
    s.map(|v| v as f64 * scale)
}

/// Digit is a decoded cell: value (-1 = blank) and a confidence (gap between the darkest
/// lit and the brightest unlit segment, relative).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Digit {
    pub v: i64,
    pub conf: f64,
}

/// decode classifies one cell given the dark level of the board and the lit level.
#[cfg(test)]
fn decode(lv: &[f64; 7], dark: f64, lit: f64) -> Digit {
    decode_share(lv, dark, lit, LIT_SHARE)
}

/// LIT_SHARE: a segment counts as lit at this share of the brightest segment of its cell.
const LIT_SHARE: f64 = 0.78;

/// decode_share is decode with the share of the brightest segment a lit one needs.
fn decode_share(lv: &[f64; 7], dark: f64, lit: f64, share: f64) -> Digit {
    // LEDs glow into neighbouring segments: a segment counts as lit only if it is
    // close to the brightest segment of the cell.
    let mut cell_max = 0.0f64;
    for &v in lv {
        cell_max = cell_max.max(v);
    }
    let thr = ((dark + lit) / 2.0).max(share * cell_max);
    let mut on = [false; 7];
    let (mut min_on, mut max_off) = (f64::INFINITY, f64::NEG_INFINITY);
    let mut n = 0;
    for (i, &v) in lv.iter().enumerate() {
        on[i] = v > thr;
        if on[i] {
            n += 1;
            min_on = min_on.min(v);
        } else {
            max_off = max_off.max(v);
        }
    }
    let span = (lit - dark).max(1.0);
    if n == 0 {
        return Digit { v: -1, conf: (thr - max_off) / span };
    }
    let Some(d) = pattern(&on) else {
        return Digit { v: -2, conf: 0.0 };
    };
    if max_off < 0.0 {
        max_off = dark;
    }
    Digit { v: d, conf: (min_on - max_off) / span }
}

/// Reading of one frame.
pub type Reading = hb_boardtime::Reading;

/// Run reads the scoreboard in every step-th frame where it is visible and the camera
/// pose is ok, and writes scoreboard.csv. dump_every_s > 0 also writes rectified boards
/// (for calibrating the cell layout) to RUN/scoreboard_dump.
pub fn run(run_dir: &str, step: i64, dump_every_s: f64) -> Result<()> {
    run_with(run_dir, &Options { step, dump_every_s, ..Default::default() })
}

/// Options of a reading run.
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// every n-th frame
    pub step: i64,
    /// > 0: write a rectified board every so many seconds to RUN/scoreboard_dump
    pub dump_every_s: f64,
    /// video range (default: the run's range)
    pub from_s: Option<f64>,
    pub to_s: Option<f64>,
    /// Above 1: each segment is the brightest of the last `pool` read frames. Multiplexed LED
    /// boards light only some digits in each video frame; over a few frames every digit
    /// shows up. 0: chosen from a probe (see `auto_pool`).
    pub pool: usize,
    /// print the digits of every read frame (raw and pooled)
    pub debug: bool,
}

/// For a game whose camera was moved between video parts (change video-parts): places the
/// board in the hall from the first other camera segment where it is found, so that it is read
/// in all segments.
fn place_in_segments(board: &mut Board, run: &hb_rundir::Run) -> Result<()> {
    let geo = board.geo;
    if geo.segments.is_empty() {
        return Ok(());
    }
    let own = geo.segment_of(board.l.frame);
    let Some(r0) = geo.rotation(board.l.frame).or_else(|| geo.calibration.keyframe_rotations.get(&board.l.frame).copied())
    else {
        return Ok(());
    };
    let mut reader = hb_vision::open_reader(&run.video.path)?;
    // the frame times: seeking by frame number is not exact with a variable frame rate
    let _ = reader.load_frame_times(&run.poses_csv().to_string_lossy());
    let n_seg = geo.segments.len() + 1;
    for k in (0..n_seg).filter(|&k| k != own) {
        let mut frames: Vec<i64> = geo.poses.keys().copied().filter(|&f| geo.segment_of(f) == k).collect();
        frames.sort_unstable();
        let first = frames.first().copied().unwrap_or(0);
        match place::place(geo, &mut reader, board.l.frame, &r0, &board.l.corners, &frames)? {
            Some(p) => {
                println!(
                    "Anzeigetafel im Kamera-Abschnitt ab Bild {first} wiedergefunden: {:.1} m von der Kamera (Übereinstimmung {:.2}, {} Bilder), wird in allen Abschnitten gelesen",
                    p.depth_m, p.ncc, p.n
                );
                board.world = Some(p.points);
                return Ok(());
            }
            None => println!("Anzeigetafel im Kamera-Abschnitt ab Bild {first} nicht wiedergefunden"),
        }
    }
    println!("Anzeigetafel nur im Kamera-Abschnitt ihres Bezugsbilds gelesen");
    Ok(())
}

/// Run_with reads the board with options; the readings go to scoreboard.csv.
pub fn run_with(run_dir: &str, o: &Options) -> Result<()> {
    let (step, dump_every_s) = (o.step.max(1), o.dump_every_s);
    let run = hb_rundir::load(run_dir)?;
    let geo = hb_geometry::load_calibration(run_dir)?;
    let mut board = load(&layout_path(run_dir), &geo)?;
    place_in_segments(&mut board, &run)?;
    let mut src = hb_vision::new_frame_source(&run.video.path, 1)?;
    // the frame times: seeking by frame number is not exact with a variable frame rate
    let _ = src.load_frame_times(&run.poses_csv().to_string_lossy());
    let template = template(&board, &mut src)?;
    let align = |rect: MatU8| match &template {
        Some(t) => {
            let (dx, dy) = t.shift(&rect);
            align::shifted(&rect, dx, dy)
        }
        None => rect,
    };
    fit_cells(&mut board, run_dir, &run, &mut src, &align)?;
    let (step, pool) = match o.pool {
        0 => auto_pool(&board, &run, &mut src, &align, step)?,
        p => (step, p),
    };
    drop(src);
    let mut reader = hb_vision::open_reader(&run.video.path)?;
    let dump_dir = join_path(run_dir, "scoreboard_dump");
    if dump_every_s > 0.0 {
        fs::create_dir_all(&dump_dir)?;
    }
    let f = fs::File::create(readings_path(run_dir))?;
    let mut w = hb_gocompat::csv::Writer::new(BufWriter::new(f));
    let _ = w.write(&["frame", "time_s", "clock_s", "home", "guest", "conf", "score_conf"]);
    let mut last_dump = -1e9;
    let (mut n, mut seen) = (0, 0);
    let mut recent: std::collections::VecDeque<(i64, Vec<[f64; 7]>)> = Default::default();
    reader.frames(o.from_s.or(run.start_s), o.to_s.or(run.end_s), step, |frame, t, img| {
        n += 1;
        if geo.status(frame) != hb_geometry::STATUS_OK {
            return Ok(());
        }
        let Some(rect) = board.rectify(img, frame) else {
            return Ok(());
        };
        let rect = align(rect);
        seen += 1;
        let lv = board.levels(&rect);
        // pool only over consecutive reads (no gap where the board was out of view)
        if recent.back().is_some_and(|(f, _)| frame - f > step) {
            recent.clear();
        }
        recent.push_back((frame, lv.clone()));
        while recent.len() > pool {
            recent.pop_front();
        }
        let pooled = pool_levels(recent.iter().map(|(_, l)| l));
        if o.debug {
            println!("{t:8.2} f{frame:6}  {}   gepoolt {}", board.digits_text(&lv), board.digits_text(&pooled));
        }
        let r = board.read_levels(&pooled);
        let _ = w.write(&[
            frame.to_string(),
            format!("{:.3}", t),
            r.clock_s.to_string(),
            r.home.to_string(),
            r.guest.to_string(),
            format!("{:.2}", r.conf),
            format!("{:.2}", r.score_conf),
        ]);
        if dump_every_s > 0.0 && t - last_dump >= dump_every_s {
            last_dump = t;
            // Go ignores IMWrite's result
            let _ = hb_vision::imwrite_png(&join_path(&dump_dir, &format!("t{:07.2}_f{:06}.png", t, frame)), &rect);
        }
        Ok(())
    })?;
    let res = w.flush();
    println!("Anzeigetafel in {} von {} Frames sichtbar -> {}", seen, n, readings_path(run_dir));
    res?;
    Ok(())
}

/// The board of the reference frame (where its corners were set) to align every frame to;
/// None when that frame has no pose or the board is not in view there.
fn template(board: &Board, src: &mut hb_vision::FrameSource) -> Result<Option<align::Template>> {
    let frame = board.l.frame;
    if board.geo.status(frame) != hb_geometry::STATUS_OK {
        return Ok(None);
    }
    let (_, img) = src.get(frame)?;
    Ok(board.rectify(img, frame).map(|r| align::Template::new(&r)))
}

/// Pool of `auto_pool` for a flickering board: at the default step of 3 the brightest of 18
/// frames (0.7 s), longer than the beat of a multiplexed board against the camera
/// (Mössingen 05.12.: the digit groups take turns every ~15 frames).
pub const AUTO_POOL: usize = 6;
/// Probe of `auto_pool`: PROBE_SPOTS stretches of PROBE_READS readings, spread over the frames
/// with the board in view.
pub const PROBE_READS: i64 = 20;
pub const PROBE_SPOTS: usize = 8;
/// A steady board reads nearly all of its fields in a frame (Frid/Mühl, Mössingen 15.11.:
/// 2.7 of 3), a multiplexed one about one (05.12.).
pub const FLICKER_FIELDS: f64 = 2.0;

/// Fields (clock, home, guest) read in a frame.
fn fields(r: &Reading) -> usize {
    (r.clock_s >= 0) as usize + (r.home >= 0) as usize + (r.guest >= 0) as usize
}

/// auto_pool reads a few stretches of the board at `step`, once frame by frame and once
/// pooled over AUTO_POOL readings. A multiplexed LED board lights only some digits in each
/// video frame: it reads fewer than FLICKER_FIELDS fields per frame. Then the board is read
/// pooled (05.12., 10 minutes: clock +13 %, scores +30–70 %), unless pooling reads clearly
/// less in the probe (a board read badly for another reason). The probe alone cannot show
/// the gain: its few spots often fall on camera pans, where pooling smears. A steady board
/// is read without: pooling only adds the smear of a moving camera (19.12.: clock −15 %).
fn auto_pool(
    board: &Board,
    run: &hb_rundir::Run,
    src: &mut hb_vision::FrameSource,
    align: &dyn Fn(MatU8) -> MatU8,
    step: i64,
) -> Result<(i64, usize)> {
    let (vw, vh) = (run.video.width, run.video.height);
    let fps = if run.video.fps > 0.0 { run.video.fps } else { 25.0 };
    let first = (run.start_s.unwrap_or(0.0) * fps).max(0.0) as i64;
    let last = run.end_s.map_or(src.frame_count - 1, |t| (t * fps) as i64).min(src.frame_count - 1);
    let visible: Vec<i64> = (first..=last.max(first))
        .step_by(25)
        .filter(|&f| board.geo.status(f) == hb_geometry::STATUS_OK && board.quad(f, vw, vh).is_some())
        .collect();
    if visible.is_empty() {
        return Ok((step, 1));
    }
    let (mut raw, mut pooled, mut frames) = (0, 0, 0);
    for q in 0..PROBE_SPOTS {
        let start = visible[visible.len() * (2 * q + 1) / (2 * PROBE_SPOTS)];
        let mut recent: std::collections::VecDeque<Vec<[f64; 7]>> = Default::default();
        for f in (start..(start + PROBE_READS * step).min(src.frame_count)).step_by(step as usize) {
            let (_, img) = src.get(f)?;
            let Some(rect) = board.rectify(img, f) else {
                recent.clear();
                continue;
            };
            let lv = board.levels(&align(rect));
            frames += 1;
            raw += fields(&board.read_levels(&lv));
            recent.push_back(lv);
            while recent.len() > AUTO_POOL {
                recent.pop_front();
            }
            pooled += fields(&board.read_levels(&pool_levels(&recent)));
        }
    }
    if frames > 0 && (raw as f64) < FLICKER_FIELDS * frames as f64 && pooled * 10 >= raw * 9 {
        println!(
            "Tafel flackert (Multiplex): je Segment das hellste aus {AUTO_POOL} Ablesungen ({:.1} → {:.1} von 3 Feldern je Frame in der Probe)",
            raw as f64 / frames as f64,
            pooled as f64 / frames as f64
        );
        return Ok((step, AUTO_POOL));
    }
    Ok((step, 1))
}

/// Per segment the brightest of the given levels.
fn pool_levels<'a>(recent: impl IntoIterator<Item = &'a Vec<[f64; 7]>>) -> Vec<[f64; 7]> {
    let mut out: Vec<[f64; 7]> = Vec::new();
    for l in recent {
        if out.is_empty() {
            out = l.clone();
            continue;
        }
        for (p, c) in out.iter_mut().zip(l) {
            for k in 0..7 {
                p[k] = p[k].max(c[k]);
            }
        }
    }
    out
}

/// Puts the digit cells on the digits the board shows over the game (see `fit`), when that
/// reads more of a sample of frames than the drawn cells.
fn fit_cells(
    board: &mut Board,
    run_dir: &str,
    run: &hb_rundir::Run,
    src: &mut hb_vision::FrameSource,
    align: &dyn Fn(MatU8) -> MatU8,
) -> Result<()> {
    let fps = if run.video.fps > 0.0 { run.video.fps } else { 25.0 };
    // the whole game, also when only a part is read: every digit lights up at some time
    let first = (run.start_s.unwrap_or(0.0) * fps).max(0.0) as i64;
    let last = run.end_s.map_or(src.frame_count - 1, |t| (t * fps) as i64).min(src.frame_count - 1);
    if last <= first {
        return Ok(());
    }
    // frames with the board in view (from the camera pose alone, nothing decoded), spread
    // evenly over them
    let (vw, vh) = (run.video.width, run.video.height);
    let visible: Vec<i64> = (first..=last)
        .step_by(5)
        .filter(|&f| board.geo.status(f) == hb_geometry::STATUS_OK && board.quad(f, vw, vh).is_some())
        .collect();
    let mut samples = vec![];
    for i in 0..fit::SAMPLES.min(visible.len()) {
        let frame = visible[visible.len() * (2 * i + 1) / (2 * fit::SAMPLES.min(visible.len()))];
        let (_, img) = src.get(frame)?;
        if let Some(r) = board.rectify(img, frame) {
            samples.push(align(r));
        }
    }
    let scores = fit::report_scores(run_dir);
    let before = fit::quality(board, &samples, &scores);
    let drawn = board.l.clone();
    // Fitted twice: within the clicked board and within its margin. The margin keeps digits
    // that reach beyond the corners (Frid/Mühl 19.12.: the top of the clock), but a bright
    // frame or background next to the board can stretch the cells there (Mössingen 15.11.:
    // the frame line above the clock); the variant that reads more wins.
    let mut best: Option<(f64, Layout)> = None;
    for inside in [true, false] {
        board.l = drawn.clone();
        if let Some((n, l)) = fit_variant(board, &samples, &scores, inside)
            && best.as_ref().is_none_or(|(b, _)| n > *b)
        {
            best = Some((n, l));
        }
    }
    let Some((after, l)) = best else {
        board.l = drawn;
        return Ok(());
    };
    board.l = l;
    if after > before {
        println!(
            "Ziffernfelder auf die Ziffern der Tafel gelegt ({} Stichproben, Güte {before:.0} -> {after:.0})",
            samples.len()
        );
    } else {
        board.l = drawn;
    }
    Ok(())
}

/// One fit of the cells (see `fit_cells`): cells on the lit digits, slant and channel, one-digit
/// scores left or right; the quality reached and the layout.
fn fit_variant(
    board: &mut Board,
    samples: &[fit::Sample],
    scores: &std::collections::HashSet<(i64, i64)>,
    inside: bool,
) -> Option<(f64, Layout)> {
    let [clock, home, guest] = fit::fit(board, samples, inside)?;
    (board.l.clock, board.l.home, board.l.guest) = (clock, home, guest);
    let fitted = (board.l.clock.clone(), board.l.home.clone(), board.l.guest.clone());
    // italic digits: the slant that reads best (the cells found include the lean, the
    // segments are sampled on the upright cell in their middle); brightness from the
    // brightest or the middle channel; each judged after refining its cells
    let mut best: Option<(f64, Layout)> = None;
    for (slant, mid) in [0.0, 0.05, 0.1, 0.15, 0.2, 0.25].into_iter().flat_map(|s| [(s, false), (s, true)]) {
        let upright = |cells: &Vec<Cell>| -> Vec<Cell> {
            cells
                .iter()
                .map(|c| {
                    let lean = (slant * c.h).min(c.w * 0.4);
                    Cell { x: c.x + lean / 2.0, w: c.w - lean, ..*c }
                })
                .collect()
        };
        (board.l.clock, board.l.home, board.l.guest) = (upright(&fitted.0), upright(&fitted.1), upright(&fitted.2));
        (board.l.slant, board.l.mid) = (slant, mid);
        fit::refine(board, samples);
        let n = fit::quality(board, samples, scores);
        if best.as_ref().is_none_or(|(b, _)| n > *b) {
            best = Some((n, board.l.clone()));
        }
    }
    if let Some((_, l)) = best {
        board.l = l;
    }
    // a score shown with one digit the whole sample long: its other cell was guessed; try
    // the other side as well (boards align a one-digit score left or right)
    for g in [1, 2] {
        let cells = if g == 1 { board.l.home.clone() } else { board.l.guest.clone() };
        let [a, b] = cells[..] else { continue };
        let p = b.x - a.x;
        let mut best = (fit::quality(board, samples, scores), cells.clone());
        for alt in [vec![Cell { x: a.x - p, ..a }, a], vec![b, Cell { x: b.x + p, ..b }]] {
            *(if g == 1 { &mut board.l.home } else { &mut board.l.guest }) = alt.clone();
            let n = fit::quality(board, samples, scores);
            if n > best.0 {
                best = (n, alt);
            }
        }
        *(if g == 1 { &mut board.l.home } else { &mut board.l.guest }) = best.1;
    }
    fit::refine(board, samples);
    Some((fit::quality(board, samples, scores), board.l.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_digits() {
        // 7: a, b, c lit
        let lv = [200.0, 200.0, 200.0, 10.0, 10.0, 20.0, 10.0];
        let d = decode(&lv, 10.0, 200.0);
        assert_eq!(d.v, 7);
        assert!((d.conf - 180.0 / 190.0).abs() < 1e-12);
        // blank
        let d = decode(&[10.0; 7], 10.0, 200.0);
        assert_eq!(d.v, -1);
        // invalid pattern
        let d = decode(&[200.0, 10.0, 10.0, 10.0, 10.0, 10.0, 10.0], 10.0, 200.0);
        assert_eq!(d, Digit { v: -2, conf: 0.0 });
    }

    #[test]
    fn layout_json() {
        let l: Layout = serde_json::from_str(
            r#"{"frame": 5, "corners": [[1,2],[3,2],[3,4],[1,4]], "clock": [{"X":1,"Y":2,"W":3,"H":4}], "home": null}"#,
        )
        .unwrap();
        assert_eq!(l.frame, 5);
        assert_eq!(l.clock[0].h, 4.0);
        assert!(l.home.is_empty() && l.guest.is_empty());
    }
}
