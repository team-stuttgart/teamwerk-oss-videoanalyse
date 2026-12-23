//! `hb ball`: one ball position per frame from the stored candidates, sections (at a
//! player / flight) and a 3D trajectory per flight (ball.csv, flights.json). Port of
//! internal/ballcmd.

use std::collections::HashMap;
use std::fs;
use std::io::BufWriter;
use std::path::Path;

use anyhow::Result;
use hb_ball::{Cand, Point, Section};
use hb_ballistics::{Obs, Prior};
use hb_la::{Vec3, round};
use serde::Serialize;

/// One free flight with its 3D trajectory (flights.json).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Flight {
    pub id: i64,
    pub from_frame: i64,
    pub to_frame: i64,
    pub from_s: f64,
    pub to_s: f64,
    pub points: i64,
    /// -1 unknown
    pub from_track: i64,
    pub to_track: i64,
    pub determined: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub reason: String,
    /// position at from_s (m)
    pub p0: [f64; 3],
    /// velocity at from_s (m/s)
    pub v0: [f64; 3],
    pub end: [f64; 3],
    pub speed_kmh: f64,
    pub rms_px: f64,
    pub depth_std_m: f64,
}

/// Result of `hb ball`.
#[derive(Debug, Clone, Default)]
pub struct BallResult {
    pub points: Vec<Point>,
    pub sections: Vec<Section>,
    pub flights: Vec<Flight>,
}

#[derive(Serialize)]
struct FlightsFile<'a> {
    // Go marshals a map: keys sorted.
    #[serde(serialize_with = "hb_gocompat::nil_if_empty")]
    flights: &'a [Flight],
    format_version: i64,
}

/// Executes `hb ball`.
pub fn run(run_dir: &str) -> Result<BallResult> {
    let run = hb_rundir::load(run_dir)?;
    let geo = hb_geometry::load_calibration(run_dir)?;
    let cands = hb_detections::read_balls(run.ball_candidates_csv())?;
    let people = hb_detections::read_people(run.detections_csv())?;
    let tr = hb_tracks::read(run.tracks_csv())?;
    // Candidates as viewing directions (pan independent).
    let mut bc: Vec<Cand> = Vec::new();
    for c in &cands {
        let Some(r) = geo.rotation(c.frame) else { continue };
        let d = hb_camera::pixel_to_world_ray(&geo.intr_at(c.frame), &r, [c.u, c.v]);
        let mut score = c.score;
        if c.src == hb_detections::SRC_DETECTOR {
            score = 0.5 + c.score; // detector hits are much more reliable than motion blobs
        }
        bc.push(Cand {
            frame: c.frame,
            t: c.time_s,
            az: d[1].atan2(d[0]),
            el: d[2].asin(),
            u: c.u,
            v: c.v,
            score,
            src: c.src.clone(),
        });
    }
    // Every video part on its own (change video-parts): no tracklet and no flight runs
    // across a part boundary.
    let cuts = run.part_boundaries();
    let part_of = |f: i64| cuts.iter().filter(|&&c| c <= f).count();
    let mut pts: Vec<Point> = Vec::new();
    for i in 0..=cuts.len() {
        let part: Vec<Cand> = bc.iter().filter(|c| part_of(c.frame) == i).cloned().collect();
        let next = pts.iter().map(|p| p.track).max().unwrap_or(0);
        pts.extend(hb_ball::link(&part, hb_ball::default_config()).into_iter().map(|mut p| {
            p.track += next;
            p
        }));
    }
    // Holder: the ball is inside an (enlarged) person box that belongs to a track.
    let track_at = tr.by_frame_detection(&people);
    let by_frame = hb_detections::by_frame(&people);
    let holder = |frame: i64, u: f64, v: f64| -> Option<i64> {
        let (mut best, mut best_d) = (-1i64, f64::INFINITY);
        for p in by_frame.get(&frame).map(|v| v.as_slice()).unwrap_or(&[]) {
            let (w, h) = (p.x2 - p.x1, p.y2 - p.y1);
            if u < p.x1 - 0.25 * w || u > p.x2 + 0.25 * w || v < p.y1 - 0.1 * h || v > p.y2 {
                continue;
            }
            let d = (u - (p.x1 + p.x2) / 2.0).hypot(v - (p.y1 + p.y2) / 2.0);
            if let Some(id) = track_at(p)
                && d < best_d
            {
                best = id;
                best_d = d;
            }
        }
        (best >= 0).then_some(best)
    };
    let mut holder = holder;
    let mut secs = Vec::new();
    for part in pts.chunk_by(|a, b| part_of(a.frame) == part_of(b.frame)) {
        secs.extend(hb_ball::sections(part, &mut holder, 5));
    }
    let mut flights: Vec<Flight> = Vec::new();
    // 3D per flight.
    let cfg = hb_ballistics::default_config();
    let proj = |frame: i64, x: Vec3| -> Option<hb_la::Vec2> {
        let (uv, ok) = geo.court_to_pixel(frame, x[0], x[1], x[2]);
        ok.then_some(uv)
    };
    for s in &secs {
        if s.kind != hb_ball::FLIGHT || s.points.len() < 3 {
            continue;
        }
        let mut obs: Vec<Obs> = Vec::new();
        for p in &s.points {
            let Some(r) = geo.rotation(p.frame) else { continue };
            obs.push(Obs {
                t: p.t,
                frame: p.frame,
                u: p.u,
                v: p.v,
                ray: hb_camera::pixel_to_world_ray(&geo.intr_at(p.frame), &r, [p.u, p.v]),
            });
        }
        let mut priors: Vec<Prior> = Vec::new();
        let first = &s.points[0];
        let last = &s.points[s.points.len() - 1];
        if s.from_holder >= 0
            && let Some(pos) = tr.position_at(s.from_holder, first.frame)
        {
            priors.push(Prior { t: first.t, x: [pos[0], pos[1], 1.6], sigma: 0.7, plane_x: None });
        }
        if s.to_holder >= 0
            && let Some(pos) = tr.position_at(s.to_holder, last.frame)
        {
            priors.push(Prior { t: last.t, x: [pos[0], pos[1], 1.3], sigma: 0.9, plane_x: None });
        }
        if obs.is_empty() {
            continue;
        }
        let r = hb_ballistics::fit(geo.c_at(obs[0].frame), &obs, &priors, proj, cfg);
        let mut f = Flight {
            id: flights.len() as i64 + 1,
            from_frame: s.from,
            to_frame: s.to,
            from_s: first.t,
            to_s: last.t,
            points: obs.len() as i64,
            from_track: s.from_holder,
            to_track: s.to_holder,
            determined: r.determined,
            reason: r.reason.clone(),
            rms_px: round(r.rms_px, 2),
            depth_std_m: round(r.depth_std_m, 2),
            ..Default::default()
        };
        if r.reason != "zu wenige Ballpositionen" && r.reason != "nicht lösbar" {
            f.p0 = r3(r.p0);
            f.v0 = r3(r.v0);
            f.end = r3(r.at(f.to_s));
            f.speed_kmh = round(r.speed_kmh(f.from_s), 1);
        }
        flights.push(f);
    }
    write_ball(&run.ball_csv(), &mut pts, &secs)?;
    let mut b = hb_gocompat::json_marshal_indent(&FlightsFile { flights: &flights, format_version: 1 }, " ")?;
    b.push(b'\n');
    fs::write(run.flights_json(), b)?;
    let det = flights.iter().filter(|f| f.determined).count();
    println!(
        "Ball: in {} Frames gefunden, {} Abschnitte, {} Flüge ({} mit 3D-Bahn) -> {}, {}",
        pts.len(),
        secs.len(),
        flights.len(),
        det,
        run.ball_csv().display(),
        run.flights_json().display()
    );
    Ok(BallResult { points: pts, sections: secs, flights })
}

fn r3(v: Vec3) -> [f64; 3] {
    [round(v[0], 2), round(v[1], 2), round(v[2], 2)]
}

fn write_ball(path: &Path, pts: &mut [Point], secs: &[Section]) -> Result<()> {
    let mut kind: HashMap<i64, &str> = HashMap::new();
    let mut holder: HashMap<i64, i64> = HashMap::new();
    for s in secs {
        for p in &s.points {
            kind.insert(p.frame, s.kind);
            holder.insert(p.frame, s.holder);
        }
    }
    let f = fs::File::create(path)?;
    let mut w = hb_gocompat::csv::Writer::new(BufWriter::new(f));
    w.write(&["frame", "time_s", "u", "v", "score", "section", "holder_track"])?;
    hb_gocompat::sort::slice(pts, |a, b| a.frame < b.frame);
    for p in pts.iter() {
        // Go map lookup of a missing frame gives 0 -> "0".
        let hv = holder.get(&p.frame).copied().unwrap_or(0);
        let h = if hv >= 0 { hv.to_string() } else { String::new() };
        w.write(&[
            p.frame.to_string(),
            format!("{:.4}", p.t),
            format!("{:.1}", p.u),
            format!("{:.1}", p.v),
            format!("{:.3}", p.score),
            kind.get(&p.frame).copied().unwrap_or("").to_string(),
            h,
        ])?;
    }
    w.flush()?;
    Ok(())
}
