//! Renders the tracking results into the video (`hb tracking-video`): foot circles in role
//! colour with number or track id, a 2 s trail, the ball with its image trail, projected
//! 3D flights, and a court minimap with all measured players. Port of the Go package
//! `internal/trackviz`.
//!
//! The gocv drawing calls of the Go code use OpenCV's default line type LINE_8 (also
//! `PutText`), except `gocv.Rectangle`, which draws with LINE_AA.

use std::collections::HashMap;
use std::fs::File;
use std::io::BufReader;

use anyhow::Result;
use hb_cv::draw::{self, LINE_8};
use hb_geometry::CourtGeometry;
use hb_rundir::Run;
use hb_tracks::Row;
use hb_vision::{Color, MatU8};
use serde::Deserialize;

/// Role colours as `[b, g, r, 0]` (Go: `color.RGBA{r, g, b, 0}`); documented in docs/development/cli.md.
/// Home and guest follow the shirt colours of the test video (home yellow, guest black).
/// Unknown roles get the zero colour, like a missing Go map entry.
pub fn role_color(role: &str) -> Color {
    match role {
        "heim" => [0, 220, 255, 0],      // yellow
        "gast" => [40, 40, 40, 0],       // black
        "tw_heim" => [180, 255, 160, 0], // mint
        "tw_gast" => [0, 140, 255, 0],   // orange
        "schiri" => [255, 160, 60, 0],   // light blue
        "unbekannt" => [200, 200, 200, 0],
        _ => [0, 0, 0, 0],
    }
}

const WHITE: Color = [255, 255, 255, 0];
const BLACK: Color = [0, 0, 0, 0];
const MAGENTA: Color = [255, 0, 255, 0];
const RED: Color = [0, 0, 255, 0];
/// Ball holder and SAM ball sightings.
const HOLDER_COLOR: Color = [60, 255, 60, 0];
const GRAY: Color = [200, 200, 200, 0];

#[derive(Debug, Clone, Copy, Default)]
struct BallRow {
    #[allow(dead_code)]
    t: f64,
    u: f64,
    v: f64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct Flight {
    from_s: f64,
    to_s: f64,
    #[allow(dead_code)]
    from_frame: i64,
    #[allow(dead_code)]
    to_frame: i64,
    p0: [f64; 3],
    v0: [f64; 3],
    determined: bool,
    speed_kmh: f64,
}

impl Flight {
    fn at(&self, t: f64) -> [f64; 3] {
        let dt = t - self.from_s;
        [
            self.p0[0] + self.v0[0] * dt,
            self.p0[1] + self.v0[1] * dt,
            self.p0[2] + self.v0[2] * dt - 9.81 * dt * dt / 2.0,
        ]
    }
}

#[derive(Deserialize)]
struct FlightsFile {
    #[serde(default, alias = "Flights")]
    flights: Vec<Flight>,
}

#[derive(Debug, Clone, Default)]
struct PossRow {
    t: f64,
    state: String,
    track: i64,
    x: f64,
    y: f64,
}

struct Data {
    run: Run,
    geo: CourtGeometry,
    ts: hb_tracks::Set,
    ball: HashMap<i64, BallRow>,
    flights: Vec<Flight>,
    /// SAM 3.1 ball sightings (ball_sam3.csv), preferred over ball.
    sam: HashMap<i64, BallRow>,
    /// Ball location per step (possession.csv).
    poss: Vec<PossRow>,
}

/// Go `int(f)` passed on as a C int (image.Point → cv::Point).
fn ip(f: f64) -> i32 {
    f as i64 as i32
}

fn atoi(s: &str) -> i64 {
    s.parse().unwrap_or(0)
}

fn atof(s: &str) -> f64 {
    s.parse().unwrap_or(0.0)
}

/// All CSV records of a file (Go: `csv.NewReader(f).ReadAll()` with errors ignored);
/// None if the file cannot be opened.
fn read_csv(path: &str) -> Option<Vec<Vec<String>>> {
    let f = File::open(path).ok()?;
    Some(hb_gocompat::csv::Reader::new(BufReader::new(f)).read_all().unwrap_or_default())
}

fn field(r: &[String], i: usize) -> &str {
    r.get(i).map_or("", |s| s.as_str())
}

fn read_balls(path: &str) -> HashMap<i64, BallRow> {
    let mut m = HashMap::new();
    if let Some(recs) = read_csv(path) {
        for r in recs.iter().skip(1) {
            let fr = atoi(field(r, 0));
            m.insert(fr, BallRow { t: atof(field(r, 1)), u: atof(field(r, 2)), v: atof(field(r, 3)) });
        }
    }
    m
}

fn path_str(p: &std::path::Path) -> String {
    p.to_string_lossy().into_owned()
}

/// possAt on rows sorted by time: the nearest row within 0.15 s (Go `sort.Search` lower
/// bound, then the neighbours i-1 and i).
fn poss_at(poss: &[PossRow], t: f64) -> Option<&PossRow> {
    let i = poss.partition_point(|p| p.t < t) as i64;
    for k in [i - 1, i] {
        if k >= 0 && (k as usize) < poss.len() && (poss[k as usize].t - t).abs() <= 0.15 {
            return Some(&poss[k as usize]);
        }
    }
    None
}

impl Data {
    /// possAt returns the ball location at t (nearest row within 0.15 s).
    fn poss_at(&self, t: f64) -> Option<&PossRow> {
        poss_at(&self.poss, t)
    }

    fn load(run_dir: &str) -> Result<Data> {
        let run = hb_rundir::load(run_dir)?;
        let geo = hb_geometry::load_calibration(run_dir)?;
        let ts = hb_tracks::read(run.tracks_csv())?;
        let ball = read_balls(&path_str(&run.ball_csv()));
        let sam = read_balls(&hb_gocompat::join_path(run_dir, "ball_sam3.csv"));
        let mut poss = Vec::new();
        if let Some(recs) = read_csv(&hb_gocompat::join_path(run_dir, "possession.csv")) {
            for r in recs.iter().skip(1) {
                poss.push(PossRow {
                    t: atof(field(r, 0)),
                    state: field(r, 1).to_string(),
                    track: atoi(field(r, 2)),
                    x: atof(field(r, 5)),
                    y: atof(field(r, 6)),
                });
            }
            hb_gocompat::sort::slice(&mut poss, |a, b| a.t < b.t);
        }
        let mut flights = Vec::new();
        if let Ok(b) = std::fs::read(run.flights_json())
            && let Ok(ff) = serde_json::from_slice::<FlightsFile>(&b) {
                flights = ff.flights;
            }
        Ok(Data { run, geo, ts, ball, flights, sam, poss })
    }

    fn court_px(&self, frame: i64, x: f64, y: f64, z: f64) -> Option<(i32, i32)> {
        let (uv, ok) = self.geo.court_to_pixel(frame, x, y, z);
        ok.then(|| (ip(uv[0]), ip(uv[1])))
    }

    /// draw renders one frame in place.
    fn draw(&self, img: &mut MatU8, frame: i64, t: f64) {
        let rows = self.ts.at(frame);
        // Trails (last 2 s) from the smoothed positions.
        for r in &rows {
            let hist = self.ts.of(r.track);
            let col = role_color(&r.role);
            let mut prev = (0, 0);
            let mut have = false;
            let mut last_h: Option<&Row> = None;
            for h in &hist {
                if h.time_s > t || h.time_s < t - 2.0 {
                    continue;
                }
                // No line over gaps or jumps (track resumed elsewhere).
                let lh = last_h.map_or((0.0, 0.0, 0.0), |l| (l.time_s, l.xs, l.ys));
                if have && (h.time_s - lh.0 > 0.3 || (h.xs - lh.1).hypot(h.ys - lh.2) > 1.5) {
                    have = false;
                }
                last_h = Some(h);
                let Some(p) = self.court_px(frame, h.xs, h.ys, 0.0) else {
                    have = false;
                    continue;
                };
                if have {
                    draw::line(img, prev, p, col, 1, LINE_8);
                }
                (prev, have) = (p, true);
            }
        }
        let ps = self.poss_at(t);
        for r in &rows {
            let Some(c) = self.court_px(frame, r.xs, r.ys, 0.0) else {
                continue;
            };
            let col = role_color(&r.role);
            let th = if r.status != "gemessen" { 1 } else { 2 };
            if ps.is_some_and(|p| p.state == "halter" && p.track == r.track) {
                draw::ellipse(img, c, (22, 9), 0.0, 0.0, 360.0, HOLDER_COLOR, 3, LINE_8);
            }
            draw::ellipse(img, c, (14, 5), 0.0, 0.0, 360.0, col, th, LINE_8);
            let mut label = format!("W{}", r.track);
            if r.number > 0 {
                label = format!("#{}", r.number);
            }
            if r.role == "schiri" {
                label = "SR".to_string();
            }
            draw::put_text(img, &label, (c.0 - 12, c.1 + 18), 0.45, BLACK, 3, LINE_8);
            draw::put_text(img, &label, (c.0 - 12, c.1 + 18), 0.45, col, 1, LINE_8);
        }
        // Ball and its image trail (0.5 s, from the current frame's view of the past
        // positions is not possible in pixels across pans: only drawn while the camera is
        // still, i.e. the stored pixels are close to the present).
        if let Some(b) = self.sam.get(&frame) {
            draw::circle(img, (ip(b.u), ip(b.v)), 12, HOLDER_COLOR, 2, LINE_8);
        } else if let Some(b) = self.ball.get(&frame).filter(|_| self.sam.is_empty()) {
            draw::circle(img, (ip(b.u), ip(b.v)), 7, MAGENTA, 2, LINE_8);
        }
        if let Some(p) = ps.filter(|p| p.state == "frei")
            && let Some(q) = self.court_px(frame, p.x, p.y, 0.0) {
                hb_vision::draw_marker(img, q, HOLDER_COLOR, hb_vision::MARKER_TILTED_CROSS, 14, 2);
            }
        // 3D flights active now: the whole curve projected into the current view.
        for f in &self.flights {
            if !f.determined || t < f.from_s || t > f.to_s + 0.5 {
                continue;
            }
            let mut prev = (0, 0);
            let mut have = false;
            for k in 0..=30 {
                let tt = f.from_s + (f.to_s - f.from_s) * k as f64 / 30.0;
                let p = f.at(tt);
                let Some(q) = self.court_px(frame, p[0], p[1], p[2]) else {
                    have = false;
                    continue;
                };
                if have {
                    draw::line(img, prev, q, RED, 2, LINE_8);
                }
                (prev, have) = (q, true);
            }
            draw::put_text(img, &format!("{:.0} km/h", f.speed_kmh), prev, 0.5, RED, 1, LINE_8);
        }
        self.minimap(img, frame, &rows);
        let status = self.geo.status(frame);
        let mut info = format!("Frame {}  t = {:.2} s  {}", frame, t, status);
        if let Some(ps) = ps {
            match ps.state.as_str() {
                "halter" => {
                    let mut who = format!("W{}", ps.track);
                    let n = self.ts.number_at(ps.track, t);
                    if n > 0 {
                        who = format!("#{n}");
                    }
                    let (role, _) = self.ts.info(ps.track);
                    info += &format!("  Ball: {} ({})", who, role);
                }
                "frei" => info += "  Ball: frei",
                _ => {}
            }
        }
        // gocv.Rectangle draws with LINE_AA (unlike the other gocv calls).
        draw::rectangle_rect(img, 0, 0, 520, 26, BLACK, -1, draw::LINE_AA);
        draw::put_text(img, &info, (6, 18), 0.5, WHITE, 1, LINE_8);
    }

    /// frameTime is the time of a frame from the calibration (0 for unknown frames, like
    /// the Go map lookup).
    fn frame_time(&self, frame: i64) -> f64 {
        self.geo.poses.get(&frame).map_or(0.0, |p| p.time_s)
    }

    /// minimap draws the court from above in the bottom right corner.
    fn minimap(&self, img: &mut MatU8, frame: i64, rows: &[Row]) {
        const S: f64 = 7.0; // px per metre
        let (w, h) = (((hb_court::LENGTH + 2.0) * S) as i64, ((hb_court::WIDTH + 2.0) * S) as i64);
        let (x0, y0) = (img.cols() as i64 - w - 8, img.rows() as i64 - h - 8);
        let bg = MatU8::filled(h as usize, w as usize, 3, [40.0, 80.0, 120.0, 0.0]);
        hb_cv::add_weighted_roi(img, x0 as usize, y0 as usize, &bg, 0.25, 0.75, 0.0, false);
        let pt = |x: f64, y: f64| -> (i32, i32) {
            (
                (x0 + ((x + hb_court::HALF_X + 1.0) * S) as i64) as i32,
                (y0 + ((hb_court::HALF_Y - y + 1.0) * S) as i64) as i32,
            )
        };
        for g in hb_court::lines() {
            for pl in &g.lines {
                for i in 1..pl.len() {
                    if pl[i][2] > 0.01 || pl[i - 1][2] > 0.01 {
                        continue;
                    }
                    draw::line(img, pt(pl[i - 1][0], pl[i - 1][1]), pt(pl[i][0], pl[i][1]), WHITE, 1, LINE_8);
                }
            }
        }
        for r in rows {
            draw::circle(img, pt(r.xs, r.ys), 4, role_color(&r.role), -1, LINE_8);
            if r.number > 0 {
                draw::put_text(img, &r.number.to_string(), pt(r.xs + 0.6, r.ys + 0.6), 0.3, WHITE, 1, LINE_8);
            }
        }
        if let Some(p) = self.poss_at(self.frame_time(frame)) {
            let (bx, by) = (p.x, p.y);
            draw::circle(img, pt(bx, by), 3, HOLDER_COLOR, -1, LINE_8);
            draw::circle(img, pt(bx, by), 6, HOLDER_COLOR, 1, LINE_8);
        }
        // Camera view: where the image centre hits the floor.
        let (uv, ok) = self.geo.pixel_to_court(frame, img.cols() as f64 / 2.0, img.rows() as f64 * 0.6);
        if ok {
            let c = self.geo.c_at(frame);
            draw::line(img, pt(c[0], c[1].max(-hb_court::HALF_Y - 1.0)), pt(uv[0], uv[1]), GRAY, 1, LINE_8);
        }
    }
}

/// Renders RUN/tracking.mp4 for [start_s, end_s), or with frames only single images to
/// RUN/snapshots.
pub fn run(run_dir: &str, start_s: Option<f64>, end_s: Option<f64>, frames: &[i64]) -> Result<()> {
    let d = Data::load(run_dir)?;
    let mut r = hb_vision::open_reader(&d.run.video.path)?;
    if !frames.is_empty() {
        let _ = r.load_frame_times(&path_str(&d.run.poses_csv()));
        let dir = path_str(&d.run.snapshots_dir());
        std::fs::create_dir_all(&dir)?;
        for &f in frames {
            let (t, mut img) = r.read_at(f)?;
            d.draw(&mut img, f, t);
            let p = hb_gocompat::join_path(&dir, &format!("tracking_f{:06}.jpg", f));
            let _ = hb_vision::imwrite_jpeg(&p, &img, 95);
            println!("Gespeichert: {p}");
        }
        return Ok(());
    }
    let start_s = start_s.or(d.run.start_s);
    let end_s = end_s.or(d.run.end_s);
    let out = path_str(&d.run.tracking_mp4());
    let v = &d.run.video;
    let mut w = hb_vision::new_writer(&out, v.width, v.height, v.fps_nominal)?;
    let mut n = 0i64;
    let res = r.frames(start_s, end_s, 1, |frame, t, img| {
        let mut img = img.clone();
        d.draw(&mut img, frame, t);
        n += 1;
        w.write(&img)
    });
    if let Err(e) = res {
        w.abort();
        return Err(e);
    }
    w.close()?;
    println!("{n} Frames -> {out}");
    Ok(())
}

/// Renders one frame without the video (validation helper): reads the run's data and
/// draws into `img` as `hb tracking-video` does.
#[doc(hidden)]
pub fn render_frame(run_dir: &str, img: &mut MatU8, frame: i64, t: f64) -> Result<()> {
    let d = Data::load(run_dir)?;
    d.draw(img, frame, t);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn poss_at_nearest_within_window() {
        let mk = |t| PossRow { t, ..Default::default() };
        let poss = vec![mk(1.0), mk(1.2), mk(2.0)];
        let d_poss = |t: f64| poss_at(&poss, t).map(|p| p.t);
        assert_eq!(d_poss(1.1), Some(1.0));
        assert_eq!(d_poss(1.5), None);
        assert_eq!(d_poss(2.1), Some(2.0));
    }

    #[test]
    fn flight_at() {
        let f = Flight { from_s: 1.0, p0: [0.0, 0.0, 2.0], v0: [1.0, 2.0, 3.0], ..Default::default() };
        assert_eq!(f.at(2.0), [1.0, 2.0, 2.0 + 3.0 - 9.81 / 2.0]);
    }
}
