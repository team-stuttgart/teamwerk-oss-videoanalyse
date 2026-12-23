//! `hb inspect`: checks the detections and player tracks of a run, as figures and as
//! annotated frames.
//!
//! - Summary: coverage per court zone, boxes cut at a tile border, presence verdicts
//!   (court / outside / seated) with apparent heights, track fragmentation, short gaps
//!   inside tracks (and whether the per-frame cap caused them), ghost points
//!   (interpolated positions on empty floor).
//! - Frames: court lines, detector tiles, every detection (colour by presence, with
//!   apparent height) and every track (role colour; interpolated as a foot marker).
//! - Track: the life of one track in sections (status, role, number, gaps).

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;

use anyhow::Result;
use hb_detections::{Person, Presence};
use hb_geometry::CourtGeometry;
use hb_tracks::Row;
use hb_usererr::user_err;
use hb_vision::Color;

/// Foot points of a track row and a detection match within this (pixels; both are
/// written with one decimal).
const FOOT_MATCH_PX: f64 = 0.06;
use hb_players::{GHOST_MIN_DETS, GHOST_PX};

/// Loaded run data.
pub struct Data {
    pub run: hb_rundir::Run,
    pub geo: CourtGeometry,
    pub dets: HashMap<i64, Vec<Person>>,
    pub tracks: Option<hb_tracks::Set>,
}

pub fn load(run_dir: &str) -> Result<Data> {
    let run = hb_rundir::load(run_dir)?;
    let geo = hb_geometry::load_calibration(run_dir)?;
    let people = hb_detections::read_people(run.detections_csv())?;
    let dets = hb_detections::by_frame(&people);
    let tracks = if run.tracks_csv().exists() { Some(hb_tracks::read(run.tracks_csv())?) } else { None };
    Ok(Data { run, geo, dets, tracks })
}

fn zone(y: f64) -> usize {
    if y < -3.0 {
        0
    } else if y < 3.0 {
        1
    } else {
        2
    }
}
const ZONES: [&str; 3] = ["nah (y < -3)", "mitte", "fern (y >= 3)"];

fn foot_match(p: &Person, u: f64, v: f64) -> bool {
    ((p.x1 + p.x2) / 2.0 - u).abs() < FOOT_MATCH_PX && (p.y2 - v).abs() < FOOT_MATCH_PX
}

/// The pixel of a track row's foot point: measured rows carry it, interpolated ones are
/// projected from their court position.
pub fn foot_pixel(geo: &CourtGeometry, r: &Row) -> Option<[f64; 2]> {
    if r.u.is_finite() && r.v.is_finite() {
        return Some([r.u, r.v]);
    }
    let (uv, ok) = geo.court_to_pixel(r.frame, r.x, r.y, 0.0);
    ok.then_some(uv)
}

/// is_ghost: an interpolated point whose foot lies on empty floor (no person box near it)
/// in a frame where the detector worked.
pub fn is_ghost(geo: &CourtGeometry, dets: &[Person], r: &Row) -> bool {
    if r.status == "gemessen" || dets.len() < GHOST_MIN_DETS {
        return false;
    }
    match foot_pixel(geo, r) {
        Some([u, v]) => hb_detections::box_distance(dets, u, v) > GHOST_PX,
        None => false,
    }
}

fn pct(a: usize, b: usize) -> f64 {
    100.0 * a as f64 / b.max(1) as f64
}

fn quantiles(v: &mut [f64], qs: &[f64]) -> Vec<f64> {
    v.sort_by(|a, b| a.total_cmp(b));
    qs.iter().map(|q| if v.is_empty() { f64::NAN } else { v[((v.len() - 1) as f64 * q) as usize] }).collect()
}

/// summary computes the figures for the frames in [from, to].
pub fn summary(d: &Data, from: i64, to: i64) -> String {
    let mut s = String::new();
    let h = d.run.video.height as f64;
    let in_range = |f: i64| f >= from && f <= to;
    let lower_row_top = (d.run.video.height - hb_detect::default_config().tile_side) as f64;
    let mut frames: Vec<i64> = d.dets.keys().copied().filter(|&f| in_range(f)).collect();
    frames.sort_unstable();
    let (mut n_det, mut n_cut) = ([0usize; 3], [0usize; 3]);
    let mut pres: BTreeMap<(usize, &'static str), usize> = BTreeMap::new();
    let mut heights: [Vec<f64>; 3] = Default::default();
    for f in &frames {
        for p in &d.dets[f] {
            let z = zone(p.y);
            n_det[z] += 1;
            if lower_row_top > 0.0 && (p.y1 - lower_row_top).abs() < 1.5 {
                n_cut[z] += 1;
            }
            let (v, ht) = hb_detections::presence(&d.geo, p, h);
            *pres.entry((z, v.label())).or_default() += 1;
            if let Some(ht) = ht {
                heights[z].push(ht);
            }
        }
    }
    let _ = writeln!(
        s,
        "Frames {}–{}: {} mit Erkennungen",
        from,
        to.min(frames.last().copied().unwrap_or(0)),
        frames.len()
    );
    let _ =
        writeln!(s, "\nErkennungen je Zone, oben an der alten Kachelkante (Zeile {lower_row_top:.0}) abgeschnitten:");
    for z in 0..3 {
        let _ = writeln!(s, "  {:14} {:8}  abgeschnitten {:5.1} %", ZONES[z], n_det[z], pct(n_cut[z], n_det[z]));
    }
    let _ = writeln!(
        s,
        "\nAuf dem Feld? (scheinbare Standhöhe; sitzt/verdeckt unter {:.2} m):",
        hb_detections::MIN_STANDING_M
    );
    for z in 0..3 {
        let q = quantiles(&mut heights[z], &[0.02, 0.1, 0.5, 0.9]);
        let line: Vec<String> = ["Feld", "außerhalb", "sitzt/verdeckt"]
            .iter()
            .map(|l| format!("{} {:.1} %", l, pct(*pres.get(&(z, *l)).unwrap_or(&0), n_det[z])))
            .collect();
        let _ = writeln!(
            s,
            "  {:14} {}   Höhe p2 {:.2} p10 {:.2} p50 {:.2} p90 {:.2} m",
            ZONES[z],
            line.join(", "),
            q[0],
            q[1],
            q[2],
            q[3]
        );
    }
    let Some(ts) = &d.tracks else {
        let _ = writeln!(s, "\n(tracks.csv fehlt: keine Track-Kennzahlen)");
        return s;
    };
    // Tracks.
    let mut used = [0usize; 3];
    let mut used_off = [0usize; 3];
    let mut per_frame: Vec<usize> = Vec::new();
    let mut role_rows: BTreeMap<String, usize> = BTreeMap::new();
    let (mut interp, mut ghosts) = (0usize, 0usize);
    // Estimated points in gaps of at least GHOST_MIN_GAP_S (shorter ones are kept by
    // hb players: the detector missed a visible player for a moment).
    let mut long_gap: std::collections::HashSet<(i64, i64)> = std::collections::HashSet::new();
    for id in ts.tracks() {
        let rows = ts.of(id);
        let mut i = 0;
        while i < rows.len() {
            if rows[i].status == "gemessen" {
                i += 1;
                continue;
            }
            let mut j = i;
            while j < rows.len() && rows[j].status != "gemessen" {
                j += 1;
            }
            let a = rows[i.saturating_sub(1)].time_s;
            let b = rows[j.min(rows.len() - 1)].time_s;
            if b - a >= hb_players::GHOST_MIN_GAP_S {
                long_gap.extend(rows[i..j].iter().map(|r| (r.track, r.frame)));
            }
            i = j;
        }
    }
    for f in &frames {
        let rows = ts.at(*f);
        per_frame.push(rows.len());
        let dets = &d.dets[f];
        for p in dets {
            if rows.iter().any(|r| r.status == "gemessen" && foot_match(p, r.u, r.v)) {
                used[zone(p.y)] += 1;
                if hb_detections::presence(&d.geo, p, h).0 != Presence::Court {
                    used_off[zone(p.y)] += 1;
                }
            }
        }
        for r in &rows {
            *role_rows.entry(r.role.clone()).or_default() += 1;
            if r.status != "gemessen" {
                interp += 1;
                if long_gap.contains(&(r.track, r.frame)) && is_ghost(&d.geo, dets, r) {
                    ghosts += 1;
                }
            }
        }
    }
    let _ = writeln!(s, "\nErkennungen, die ein Track nutzt (und davon nicht auf dem Feld laut Prüfung):");
    for z in 0..3 {
        let _ = writeln!(
            s,
            "  {:14} {:5.1} %   davon nicht Feld {:5.1} %",
            ZONES[z],
            pct(used[z], n_det[z]),
            pct(used_off[z], used[z])
        );
    }
    let mut pf: Vec<f64> = per_frame.iter().map(|&n| n as f64).collect();
    let q = quantiles(&mut pf, &[0.1, 0.5, 0.9]);
    let _ = writeln!(s, "\nTracks je Frame: p10 {:.0}, Median {:.0}, p90 {:.0}", q[0], q[1], q[2]);
    let roles: Vec<String> = role_rows.iter().map(|(k, v)| format!("{k} {v}")).collect();
    let _ = writeln!(s, "Zeilen je Rolle: {}", roles.join(", "));
    let _ = writeln!(
        s,
        "Interpoliert: {} Punkte, davon Geister (in Lücken ab 0,5 s, Fußpunkt > {:.0} px neben jedem Personenkasten): {} ({:.1} %)",
        interp,
        GHOST_PX,
        ghosts,
        pct(ghosts, interp)
    );
    // Gaps (flicker) and the cap.
    let (mut gaps, mut at_cap, mut n_tracks, mut short) = (0usize, 0usize, 0usize, 0usize);
    let mut role_count: HashMap<(i64, String), usize> = HashMap::new();
    for f in &frames {
        for r in ts.at(*f) {
            *role_count.entry((*f, r.role.clone())).or_default() += 1;
        }
    }
    for id in ts.tracks() {
        let rows: Vec<Row> = ts.of(id).into_iter().filter(|r| in_range(r.frame)).collect();
        if rows.is_empty() {
            continue;
        }
        n_tracks += 1;
        if rows.len() < 25 {
            short += 1;
        }
        let cap = hb_players::max_per_frame(&rows[0].role);
        for w in rows.windows(2) {
            let g = w[1].frame - w[0].frame - 1;
            if (1..=5).contains(&g) {
                for f in w[0].frame + 1..w[1].frame {
                    gaps += 1;
                    if cap.is_some_and(|c| role_count.get(&(f, w[0].role.clone())).copied().unwrap_or(0) >= c) {
                        at_cap += 1;
                    }
                }
            }
        }
    }
    let _ = writeln!(s, "Tracks: {} (davon unter 1 s: {})", n_tracks, short);
    let _ = writeln!(
        s,
        "Flackern: {} fehlende Frames in Lücken von 1–5 Frames, davon {:.1} % mit voller Rolle (Obergrenze je Frame)",
        gaps,
        pct(at_cap, gaps)
    );
    s
}

/// off_court_examples: tracked detections the presence check rejects, per track (the
/// most frequent first), skipping boxes cut at the old tile border. For checking the
/// check: coaches and the timekeeper are wanted here, players are false alarms.
pub fn off_court_examples(d: &Data, from: i64, to: i64, n: usize) -> String {
    let Some(ts) = &d.tracks else { return String::new() };
    let h = d.run.video.height as f64;
    let lower_row_top = (d.run.video.height - hb_detect::default_config().tile_side) as f64;
    // track -> (count, total, first frame, role, mean y, min height)
    let mut per: BTreeMap<i64, (usize, usize, i64, String, f64, f64)> = BTreeMap::new();
    let mut frames: Vec<i64> = d.dets.keys().copied().filter(|&f| f >= from && f <= to).collect();
    frames.sort_unstable();
    for f in frames {
        let dets = &d.dets[&f];
        for r in ts.at(f) {
            if r.status != "gemessen" {
                continue;
            }
            let Some(p) = dets.iter().find(|p| foot_match(p, r.u, r.v)) else {
                continue;
            };
            let e = per.entry(r.track).or_insert((0, 0, -1, r.role.clone(), 0.0, f64::INFINITY));
            e.1 += 1;
            if (p.y1 - lower_row_top).abs() < 1.5 {
                continue;
            }
            let (v, ht) = hb_detections::presence(&d.geo, p, h);
            if v != Presence::Court {
                if e.2 < 0 {
                    e.2 = f;
                }
                e.0 += 1;
                e.4 += p.y;
                e.5 = e.5.min(ht.unwrap_or(f64::NAN));
            }
        }
    }
    let mut v: Vec<_> = per.into_iter().filter(|(_, e)| e.0 > 0).collect();
    v.sort_by(|a, b| b.1.0.cmp(&a.1.0));
    let mut s = String::from("Getrackte Erkennungen, die die Prüfung nicht aufs Feld lässt (je Weg):\n");
    for (id, (c, tot, f0, role, sy, mh)) in v.into_iter().take(n) {
        let _ = writeln!(
            s,
            "  Weg {:5} {:9} {:5} von {:5} Punkten, ȳ {:6.2} m, min. Höhe {:.2} m, erstes Mal Frame {}",
            id,
            role,
            c,
            tot,
            sy / c as f64,
            mh,
            f0
        );
    }
    s
}

/// flicker_report: for every frame missing inside a track (gaps of 1-5 frames), who is
/// missing and who holds the role's places in that frame. Shows whether the per-frame
/// cap drops identified players (with number) in favour of anonymous or duplicate ones.
pub fn flicker_report(d: &Data, from: i64, to: i64, examples: usize) -> String {
    let Some(ts) = &d.tracks else { return String::new() };
    let fl = hb_tracks::flicker(ts, from, to);
    let times: Vec<f64> = ts.rows.iter().filter(|r| r.frame >= from && r.frame <= to).map(|r| r.time_s).collect();
    let minutes = match (times.iter().copied().reduce(f64::min), times.iter().copied().reduce(f64::max)) {
        (Some(a), Some(b)) => (b - a) / 60.0,
        _ => 0.0,
    };
    let mut s = format!("\nKurze Stücke und Wechsel:\n{}", fl.lines(minutes));
    s.push_str("\nFlackern im Einzelnen (fehlende Frames in Lücken von 1–5 Frames):\n");
    let (mut n, mut at_cap, mut missing_num, mut missing_meas_both) = (0usize, 0usize, 0usize, 0usize);
    // at cap: occupants
    let (mut occ_interp, mut occ_anon, mut occ_dup, mut displaced_by_worse) = (0usize, 0usize, 0usize, 0usize);
    let mut ex: Vec<String> = Vec::new();
    for id in ts.tracks() {
        let rows: Vec<Row> = ts.of(id).into_iter().filter(|r| r.frame >= from && r.frame <= to).collect();
        for w in rows.windows(2) {
            let g = w[1].frame - w[0].frame - 1;
            if !(1..=5).contains(&g) {
                continue;
            }
            let num = if w[0].number > 0 { w[0].number } else { w[1].number };
            let both_meas = w[0].status == "gemessen" && w[1].status == "gemessen";
            for f in w[0].frame + 1..w[1].frame {
                n += 1;
                if num > 0 {
                    missing_num += 1;
                }
                if both_meas {
                    missing_meas_both += 1;
                }
                let others: Vec<Row> = ts.at(f).into_iter().filter(|r| r.role == w[0].role).collect();
                let Some(cap) = hb_players::max_per_frame(&w[0].role) else { continue };
                if others.len() < cap {
                    continue;
                }
                at_cap += 1;
                let interp = others.iter().filter(|r| r.status != "gemessen").count();
                let anon = others.iter().filter(|r| r.number == 0).count();
                let mut nums: Vec<i64> = others.iter().filter(|r| r.number > 0).map(|r| r.number).collect();
                nums.sort_unstable();
                let dups = nums.windows(2).filter(|p| p[0] == p[1]).count() + others.iter().filter(|r| num > 0 && r.number == num).count();
                occ_interp += (interp > 0) as usize;
                occ_anon += (anon > 0) as usize;
                occ_dup += (dups > 0) as usize;
                // A numbered player missing while an anonymous or interpolated one or a
                // duplicate number holds a place.
                let worse = num > 0 && (anon > 0 || dups > 0 || (both_meas && interp > 0));
                displaced_by_worse += worse as usize;
                if worse && ex.len() < examples {
                    let occ: Vec<String> = others
                        .iter()
                        .map(|r| format!("{}{}{}", r.track, if r.number > 0 { format!("#{}", r.number) } else { String::new() }, if r.status == "gemessen" { "" } else { "~" }))
                        .collect();
                    ex.push(format!("  Frame {f}: fehlt Weg {id} {}#{num}, Plätze: {}", w[0].role, occ.join(" ")));
                }
            }
        }
    }
    let _ = writeln!(s, "  fehlende Frames: {n}, davon Spieler mit Nummer: {:.1} %, zwischen zwei gemessenen Punkten: {:.1} %", pct(missing_num, n), pct(missing_meas_both, n));
    let _ = writeln!(s, "  Rolle voll (Obergrenze): {:.1} %. Wer dann die Plätze belegt:", pct(at_cap, n));
    let _ = writeln!(s, "    mindestens ein geschätzter Punkt:        {:.1} %", pct(occ_interp, at_cap));
    let _ = writeln!(s, "    mindestens ein Weg ohne Nummer:          {:.1} %", pct(occ_anon, at_cap));
    let _ = writeln!(s, "    eine Nummer doppelt (auch die fehlende): {:.1} %", pct(occ_dup, at_cap));
    let _ = writeln!(s, "  Spieler mit Nummer verdrängt von Weg ohne Nummer, doppelter Nummer oder Schätzung: {} ({:.1} % aller fehlenden Frames)", displaced_by_worse, pct(displaced_by_worse, n));
    for e in ex {
        let _ = writeln!(s, "{e}");
    }
    s
}

/// track_report lists the sections of one track.
pub fn track_report(d: &Data, id: i64) -> Result<String> {
    let ts = d.tracks.as_ref().ok_or_else(|| user_err!("tracks.csv fehlt"))?;
    let rows = ts.of(id);
    if rows.is_empty() {
        return Err(user_err!("Track {} nicht gefunden", id));
    }
    let mut s = String::new();
    let _ = writeln!(s, "Track {}: Frames {}–{}, {} Punkte", id, rows[0].frame, rows[rows.len() - 1].frame, rows.len());
    let mut start = 0;
    for i in 1..=rows.len() {
        let brk = i == rows.len()
            || rows[i].frame - rows[i - 1].frame > 1
            || rows[i].status != rows[start].status
            || rows[i].role != rows[start].role
            || rows[i].number != rows[start].number;
        if !brk {
            continue;
        }
        let (a, b) = (&rows[start], &rows[i - 1]);
        let gap = if i < rows.len() && rows[i].frame - b.frame > 1 {
            format!("  LÜCKE {}", rows[i].frame - b.frame - 1)
        } else {
            String::new()
        };
        let _ = writeln!(
            s,
            "  {:6}–{:6} {:12} {:9} #{:<3} ({:6.2},{:6.2}) -> ({:6.2},{:6.2}){}",
            a.frame,
            b.frame,
            a.status,
            a.role,
            if a.number > 0 { a.number.to_string() } else { "-".into() },
            a.x,
            a.y,
            b.x,
            b.y,
            gap
        );
        start = i;
    }
    Ok(s)
}

fn role_color(role: &str) -> Color {
    // [b, g, r, 0]
    match role {
        "heim" => [40, 40, 230, 0],
        "gast" => [240, 90, 40, 0],
        "tw_heim" => [150, 150, 255, 0],
        "tw_gast" => [255, 200, 140, 0],
        "schiri" => [0, 0, 0, 0],
        _ => [255, 255, 255, 0],
    }
}

fn label(img: &mut hb_vision::MatU8, s: &str, cx: i32, bottom: i32, bg: Color) {
    let (tw, th, base) = hb_vision::text_size(s, 0.55, 1);
    let (x0, y0) = (cx - tw / 2 - 3, bottom - th - base - 4);
    hb_vision::rectangle(img, (x0, y0), (x0 + tw + 6, bottom), bg, -1);
    let fg = if bg[0] as u32 + bg[1] as u32 + bg[2] as u32 > 500 { [0, 0, 0, 0] } else { [255, 255, 255, 0] };
    hb_vision::text(img, s, x0 + 3, bottom - base - 2, fg, 0.55, 1);
}

/// render draws one frame and writes it to out_dir; returns the path.
pub fn render(d: &Data, reader: &mut hb_vision::Reader, frame: i64, out_dir: &str) -> Result<String> {
    let (t, img) = reader.read_at(frame)?;
    let pose = d.geo.poses.get(&frame);
    let mut img = hb_overlay::draw_overlay(&img, &d.geo.intr_at(frame), d.geo.c_at(frame), pose, &hb_overlay::sampled_lines());
    let (w, h) = (d.run.video.width, d.run.video.height);
    for tl in hb_detect::court_tiles(&d.geo, frame, w, h, hb_detect::default_config().tile_side) {
        hb_vision::rectangle(
            &mut img,
            (tl.min_x as i32 + 1, tl.min_y as i32 + 1),
            (tl.max_x as i32 - 2, tl.max_y as i32 - 2),
            [200, 120, 0, 0],
            1,
        );
    }
    let empty = Vec::new();
    let dets = d.dets.get(&frame).unwrap_or(&empty);
    let rows = d.tracks.as_ref().map(|ts| ts.at(frame)).unwrap_or_default();
    let mut n_ghost = 0;
    for p in dets {
        if rows.iter().any(|r| r.status == "gemessen" && foot_match(p, r.u, r.v)) {
            continue;
        }
        let (v, ht) = hb_detections::presence(&d.geo, p, h as f64);
        let col: Color = match v {
            Presence::Court => [170, 170, 170, 0],
            Presence::Outside => [255, 0, 255, 0],
            Presence::Seated => [0, 140, 255, 0],
        };
        hb_vision::rectangle(&mut img, (p.x1 as i32, p.y1 as i32), (p.x2 as i32, p.y2 as i32), col, 2);
        let txt = match (v, ht) {
            (Presence::Court, Some(ht)) => format!("{ht:.2}m"),
            (Presence::Seated, Some(ht)) => format!("sitzt {ht:.2}m"),
            (Presence::Outside, _) => "aussen".into(),
            _ => String::new(),
        };
        hb_vision::text(&mut img, &txt, p.x1 as i32, p.y2 as i32 + 14, col, 0.45, 1);
    }
    for r in &rows {
        let col = role_color(&r.role);
        let num = if r.number > 0 { format!("#{}", r.number) } else { String::new() };
        let short_role: String = r.role.chars().take(2).collect();
        if r.status == "gemessen" {
            let Some(p) = dets.iter().find(|p| foot_match(p, r.u, r.v)) else {
                continue;
            };
            hb_vision::rectangle(&mut img, (p.x1 as i32, p.y1 as i32), (p.x2 as i32, p.y2 as i32), col, 3);
            let ht = match hb_detections::presence(&d.geo, p, h as f64) {
                (_, Some(x)) => format!(" {x:.2}m"),
                (v, None) => {
                    let (xy, _) = d.geo.pixel_to_court_at(frame, (p.x1 + p.x2) / 2.0, p.y1, hb_detections::HEAD_M);
                    format!(" Rand y{:.1}{}", xy[1], if v == Presence::Court { "" } else { " aussen" })
                }
            };
            label(
                &mut img,
                &format!("{} {}{}{}", r.track, short_role, num, ht),
                ((p.x1 + p.x2) / 2.0) as i32,
                p.y1 as i32,
                col,
            );
        } else if let Some([u, v]) = foot_pixel(&d.geo, r) {
            let ghost = is_ghost(&d.geo, dets, r);
            n_ghost += ghost as usize;
            let (u, v) = (u as i32, v as i32);
            hb_vision::circle_aa(&mut img, (u, v), 9, col, 2);
            hb_vision::line(&mut img, (u, v), (u, v - 80), col, 2);
            let tag = if ghost { " GEIST" } else { " ~" };
            label(&mut img, &format!("{} {}{}{}", r.track, short_role, num, tag), u, v - 80, col);
        }
    }
    let head = format!(
        "t = {:.2} s   Erkennungen {}   Tracks {} (interpoliert {}, Geister {})",
        t,
        dets.len(),
        rows.len(),
        rows.iter().filter(|r| r.status != "gemessen").count(),
        n_ghost
    );
    let (tw, th, base) = hb_vision::text_size(&head, 0.6, 1);
    hb_vision::rectangle(&mut img, (8, 44), (8 + tw + 16, 44 + th + base + 12), [0, 0, 0, 0], -1);
    hb_vision::text(&mut img, &head, 16, 44 + th + 6, [255, 255, 255, 0], 0.6, 1);
    std::fs::create_dir_all(out_dir)?;
    let path = format!("{out_dir}/inspect_f{frame:06}.jpg");
    hb_vision::imwrite_jpeg(&path, &img, 90)?;
    Ok(path)
}

/// render_frames draws the given frames (exact seeking via poses.csv).
pub fn render_frames(d: &Data, frames: &[i64], out_dir: &str) -> Result<Vec<String>> {
    let mut reader = hb_vision::open_reader(&d.run.video.path)?;
    let _ = reader.load_frame_times(&d.run.poses_csv().to_string_lossy());
    frames.iter().map(|&f| render(d, &mut reader, f, out_dir)).collect()
}
