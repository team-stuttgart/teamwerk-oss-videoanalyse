//! Package goalscmd implements `hb goals`: the pure goal search of package goals plus a
//! targeted number reading of each scorer in the video (all crops of the scorer's track
//! around the goal, also small ones, decoded against the scoring side's squad).

use std::collections::BTreeMap;

use anyhow::Result;
use hb_detections::Person;
use hb_goals::Goal;
use hb_identity::Rosters;
use hb_jersey::{PPReader, Reader, Roster};
use hb_rundir::Run;
use hb_stats::gomath;
use hb_tracks::Set;
use hb_vision::MatU8;

// Settings of the targeted reading.
/// seconds before and after the goal
pub const WINDOW_S: f64 = 15.0;
/// readings far from the goal count less (the track may switch)
pub const HALF_LIFE_S: f64 = 4.0;
/// pixels
pub const MIN_BOX_H: f64 = 50.0;
/// weighted share (lenient reading); many crops are summed
pub const MIN_SHARE: f64 = 0.1;
pub const JERSEY_PATH: &str = "models/text_recognition_CRNN_EN_2021sep.onnx";
pub const PP_PATH: &str = "models/ppocr_en_rec.onnx";

/// oneDigitConfirmed: a one-digit CRNN reading counts only if PP-OCR reads the same number
/// (CRNN alone reads stripes and arms as a digit, mostly "7"; as in `hb players`).
fn one_digit_confirmed(n: i64, pp: impl FnOnce() -> (i64, bool)) -> bool {
    if n >= 10 {
        return true;
    }
    let (pn, ok) = pp();
    ok && pn == n
}

/// Run executes `hb goals` with the given inference backend for the number reading.
pub fn run(run_dir: &str, backend: &str) -> Result<Vec<Goal>> {
    let f = |run: &Run, ts: &Set, gs: &mut [Goal], rosters: &Rosters| refine(run, ts, gs, rosters, backend);
    hb_goals::run_with(run_dir, Some(&f))
}

struct Job {
    goal: usize,
    bx: Person,
    /// index of the person within its frame (key of crops.bin)
    idx: i64,
}

struct Readers {
    rd: Reader,
    pp: PPReader,
}

impl Readers {
    fn read_gray(&mut self, gray: &MatU8) -> (i64, f64, bool) {
        let (n, p, ok) = self.rd.read_gray(gray);
        if ok {
            let rd = &self.rd;
            let pp = &mut self.pp;
            let confirmed = one_digit_confirmed(n, || {
                let empty = Roster::new();
                let (pn, _, pok, _) = pp.read_gray(gray, rd.roster.as_ref().unwrap_or(&empty));
                (pn, pok)
            });
            if !confirmed {
                return (0, 0.0, false);
            }
        }
        (n, p, ok)
    }
}

fn refine(run: &Run, ts: &Set, gs: &mut [Goal], rosters: &Rosters, backend: &str) -> Result<()> {
    let people = hb_detections::read_people(run.detections_csv())?;
    // Detection of a track row: same frame and foot point.
    let by_frame = hb_detections::by_frame(&people);
    // Go iterates a map here; the order only changes the float summation order of the
    // votes (last-ulp effects). Sorted by frame for determinism.
    let mut jobs: BTreeMap<i64, Vec<Job>> = BTreeMap::new();
    for (i, g) in gs.iter().enumerate() {
        if g.scorer_track < 0 || g.goal_s < 0.0 || g.method == hb_goals::METHOD_HAND {
            continue;
        }
        for r in ts.of(g.scorer_track) {
            if r.status != "gemessen" || (r.time_s - g.goal_s).abs() > WINDOW_S {
                continue;
            }
            let Some(ps) = by_frame.get(&r.frame) else { continue };
            for (k, p) in ps.iter().enumerate() {
                let (fu, fv) = p.foot();
                if (fu - r.u).abs() < 0.06 && (fv - r.v).abs() < 0.06 && p.height() >= MIN_BOX_H && !p.edge {
                    jobs.entry(r.frame).or_default().push(Job { goal: i, bx: *p, idx: k as i64 });
                }
            }
        }
    }
    if jobs.is_empty() {
        return Ok(());
    }
    let mut rd = Reader::new(JERSEY_PATH, backend)?;
    rd.dump_dir = std::env::var("HB_JERSEY_DUMP").unwrap_or_default();
    rd.lenient = true;
    if let Ok(t) = hb_jersey::load_templates(&format!("{}/digits.json", run.dir.to_string_lossy())) {
        rd.templates = Some(t);
    }
    let pp = PPReader::new(PP_PATH, backend)?;
    let mut readers = Readers { rd, pp };

    // Go: map[int]float64 per goal; BTreeMap gives the ascending-number order used below.
    let mut votes: Vec<BTreeMap<i64, f64>> = vec![BTreeMap::new(); gs.len()];
    let mut n = 0i64;
    let mut handle = |readers: &mut Readers, j: &Job, t: f64, read: &mut dyn FnMut(&mut Readers) -> (i64, f64, bool)| {
        readers.rd.roster = rosters.get(&gs[j.goal].side).cloned();
        let (num, p, ok) = read(readers);
        n += 1;
        if ok && p >= MIN_SHARE {
            // Readings close to the goal count more (the track may switch later).
            *votes[j.goal].entry(num).or_insert(0.0) +=
                p * gomath::exp(-(t - gs[j.goal].goal_s).abs() * std::f64::consts::LN_2 / HALF_LIFE_S);
        }
    };
    let (crops, have_crops) = hb_detections::read_crops(run.crops_bin())?;
    if have_crops {
        for (f, js) in &jobs {
            for j in js {
                let Some(cr) = crops.get(&(*f, j.idx)) else { continue };
                handle(&mut readers, j, j.bx.time_s, &mut |readers| {
                    if cr.w <= 0 || cr.h <= 0 || cr.pix.len() < (cr.w * cr.h) as usize {
                        return (0, 0.0, false);
                    }
                    let m = MatU8::from_slice(cr.h as usize, cr.w as usize, 1, &cr.pix[..(cr.w * cr.h) as usize]);
                    readers.read_gray(&m)
                });
            }
        }
    } else {
        println!(
            "Hinweis: {} fehlt (Run vor dieser Version), Torschützen werden aus dem Video gelesen",
            run.crops_bin().to_string_lossy()
        );
        let mut vr = hb_vision::open_reader(&run.video.path)?;
        let res = vr.frames(run.start_s, run.end_s, 1, |frame, t, img| {
            if let Some(js) = jobs.get(&frame) {
                for j in js {
                    handle(&mut readers, j, t, &mut |readers| {
                        let Some(gray) = hb_jersey::crop_gray(img, j.bx.x1, j.bx.y1, j.bx.x2, j.bx.y2) else {
                            return (0, 0.0, false);
                        };
                        readers.read_gray(&gray)
                    });
                }
            }
            Ok(())
        });
        res?;
    }
    for (i, g) in gs.iter_mut().enumerate() {
        // Go iterates a map: ties are nondeterministic there; ascending number here.
        let (mut best, mut bw) = (0i64, 0.0f64);
        for (&num, &w) in &votes[i] {
            if w > bw {
                (best, bw) = (num, w);
            }
        }
        if !votes[i].is_empty() {
            let mut all: Vec<(i64, f64)> = votes[i].iter().map(|(&n, &w)| (n, w)).collect();
            hb_gocompat::sort::slice(&mut all, |a, b| a.1 > b.1);
            all.truncate(5);
            let s: Vec<String> = all.iter().map(|(n, w)| format!("{{{} {}}}", n, hb_gocompat::format_g(*w))).collect();
            println!("  Tor {} (Bericht #{}): Stimmen [{}]", g.score, g.report_number, s.join(" "));
        }
        if best > 0 {
            g.scorer_number = best;
            g.method += "+nummer-gezielt";
        }
    }
    println!("Torschützen gezielt gelesen: {} Ausschnitte", n);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn one_digit_confirmed_cases() {
        let called = Cell::new(false);
        let pp = |n: i64, ok: bool| {
            let called = &called;
            move || {
                called.set(true);
                (n, ok)
            }
        };
        assert!(one_digit_confirmed(77, pp(0, false)) && !called.get(), "two digits need no second reader");
        assert!(!one_digit_confirmed(7, pp(0, false)), "7 without PP-OCR reading counted");
        assert!(!one_digit_confirmed(7, pp(1, true)), "7 with PP-OCR reading 1 counted");
        assert!(one_digit_confirmed(8, pp(8, true)), "8 read by both not counted");
    }
}
