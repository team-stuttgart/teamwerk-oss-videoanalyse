//! Fitting the digit cells to the board. The cells come from three boxes drawn by hand
//! (clock, home, guest), split by fixed shares; on a board whose digits sit differently, or
//! with a box drawn a little wide, the cells miss the digits and nothing is read. Over the
//! game every digit position lights up at some time: the pixels lit in a sample of frames
//! show where the digits are, and the cells are put on them.

use hb_cv::MatU8;

use crate::{Board, Cell, SCALE};

/// Frames sampled over the game.
pub const SAMPLES: usize = 60;

/// A sampled board: rectified image.
pub type Sample = MatU8;

/// Brightness of a pixel for finding the digits: the middle of B, G, R. The core of a lit
/// LED is near white in the video, its glow has the LED's colour only (red glow: high R,
/// low G and B) and would widen the digits.
fn lum(m: &MatU8, x: usize, y: usize) -> u8 {
    let c = m.channels();
    let p = &m.data()[(y * m.cols() + x) * c..(y * m.cols() + x) * c + 3];
    p[0].max(p[1]).min(p[0].max(p[2])).min(p[1].max(p[2]))
}

/// A pixel rectangle of the rectified board (x0, y0, x1, y1; exclusive ends).
type PxRect = [usize; 4];

fn group_rect(cells: &[Cell], w: usize, h: usize) -> Option<PxRect> {
    if cells.is_empty() {
        return None;
    }
    let x0 = cells.iter().map(|c| c.x).fold(f64::INFINITY, f64::min) * SCALE;
    let y0 = cells.iter().map(|c| c.y).fold(f64::INFINITY, f64::min) * SCALE;
    let x1 = cells.iter().map(|c| c.x + c.w).fold(f64::NEG_INFINITY, f64::max) * SCALE;
    let y1 = cells.iter().map(|c| c.y + c.h).fold(f64::NEG_INFINITY, f64::max) * SCALE;
    let r = [x0.max(0.0) as usize, y0.max(0.0) as usize, (x1.ceil() as usize).min(w), (y1.ceil() as usize).min(h)];
    (r[0] < r[2] && r[1] < r[3]).then_some(r)
}

/// Lit counts: for each pixel, in how many samples it is lit (brighter than the middle
/// between the dark and the lit level of the board in that sample).
pub fn lit_counts(samples: &[Sample]) -> Option<(Vec<u32>, usize, usize, usize)> {
    let first = samples.first()?;
    let (w, h) = (first.cols(), first.rows());
    let mut counts = vec![0u32; w * h];
    let mut used = 0;
    for s in samples.iter().filter(|s| s.cols() == w && s.rows() == h) {
        let mut ls: Vec<u8> = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| lum(s, x, y)).collect();
        let all = ls.clone();
        ls.sort_unstable();
        let (dark, lit) = (ls[ls.len() / 5] as f64, ls[ls.len() * 99 / 100] as f64);
        if lit - dark < 60.0 {
            continue;
        }
        let thr = dark + 0.55 * (lit - dark);
        used += 1;
        for (c, &l) in counts.iter_mut().zip(&all) {
            if l as f64 > thr {
                *c += 1;
            }
        }
    }
    Some((counts, w, h, used))
}

/// A digit found in a search region: pixel columns x0..x1, rows y0..y1.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Blob {
    x0: usize,
    x1: usize,
    y0: usize,
    y1: usize,
    mass: usize,
}

/// The digits in a region of the lit mask: runs of columns with lit pixels (gaps up to
/// `gap` merged), each with its rows; low blobs (a dot, the colon) are dropped.
fn blobs(mask: &[bool], w: usize, r: PxRect, gap: usize) -> Vec<Blob> {
    let col = |x: usize| (r[1]..r[3]).filter(|&y| mask[y * w + x]).count();
    let mut runs: Vec<(usize, usize)> = vec![];
    for x in r[0]..r[2] {
        if col(x) >= 2 {
            match runs.last_mut() {
                Some(last) if x <= last.1 + gap => last.1 = x + 1,
                _ => runs.push((x, x + 1)),
            }
        }
    }
    let mut out: Vec<Blob> = runs
        .into_iter()
        .filter_map(|(x0, x1)| {
            // the longest run of lit rows (a dot above the digit is not part of it)
            let lit = |y: usize| (x0..x1).any(|x| mask[y * w + x]);
            let mut best: Option<(usize, usize)> = None;
            let mut cur: Option<(usize, usize)> = None;
            for y in r[1]..r[3] {
                if lit(y) {
                    cur = Some(match cur {
                        Some((a, b)) if y <= b + 2 => (a, y + 1),
                        _ => (y, y + 1),
                    });
                    if best.is_none_or(|(a, b)| cur.is_some_and(|(c, d)| d - c > b - a)) {
                        best = cur;
                    }
                }
            }
            let (y0, y1) = best?;
            let mass = (x0..x1).map(col).sum();
            Some(Blob { x0, x1, y0, y1, mass })
        })
        .collect();
    let tallest = out.iter().map(|b| b.y1 - b.y0).max().unwrap_or(0);
    out.retain(|b| (b.y1 - b.y0) * 2 >= tallest && b.x1 - b.x0 >= 3);
    out
}

/// The cells of one group fitted to the lit counts, or None when its digits are not found.
/// A pixel belongs to a digit when lit in `min` samples and in a quarter of the samples of
/// the most often lit pixel of the region: the smear of a moving camera stays below.
fn fit_group(counts: &[u32], min: u32, w: usize, h: usize, cells: &[Cell]) -> Option<Vec<Cell>> {
    let k = cells.len();
    let r = group_rect(cells, w, h)?;
    let (rw, rh) = (r[2] - r[0], r[3] - r[1]);
    // search a little beyond the drawn box: boxes are often drawn a bit off
    let (mx, my) = (rw * 15 / 100, rh * 15 / 100);
    let s = [r[0].saturating_sub(mx), r[1].saturating_sub(my), (r[2] + mx).min(w), (r[3] + my).min(h)];
    let top = (s[1]..s[3]).flat_map(|y| (s[0]..s[2]).map(move |x| counts[y * w + x])).max().unwrap_or(0);
    let thr = min.max(top.div_ceil(4));
    let mask: Vec<bool> = counts.iter().map(|&c| c >= thr).collect();
    // a digit has no empty column (its horizontal segments join the sides): split at any gap
    let mut bs = blobs(&mask, w, s, 2);
    if bs.len() > k {
        bs.sort_by_key(|b| std::cmp::Reverse(b.mass));
        bs.truncate(k);
        bs.sort_by_key(|b| b.x0);
    }
    if bs.is_empty() {
        return None;
    }
    // two digits close together glow into each other: a blob far wider than the others is
    // split where the fewest pixels are lit in its middle
    let mut split = vec![false; bs.len()];
    while bs.len() < k {
        let (i, wide) = bs.iter().enumerate().max_by_key(|(_, b)| b.x1 - b.x0).map(|(i, b)| (i, *b))?;
        let mut others: Vec<usize> = bs.iter().enumerate().filter(|&(j, _)| j != i).map(|(_, b)| b.x1 - b.x0).collect();
        others.sort_unstable();
        // the width of a digit: from the others, else from the height (seven-segment digits
        // are about half as wide as high, italic ones a little wider)
        let typical = match others.last() {
            Some(&widest) => others[others.len() / 2].max(widest * 3 / 4),
            None => (wide.y1 - wide.y0) * 6 / 10,
        };
        if (wide.x1 - wide.x0) * 2 < typical * 3 {
            break;
        }
        let ww = wide.x1 - wide.x0;
        let lit = |x: usize| (wide.y0..wide.y1).filter(|&y| mask[y * w + x]).count();
        let cut = (wide.x0 + ww * 3 / 10..wide.x0 + ww * 7 / 10).min_by_key(|&x| lit(x))?;
        bs[i] = Blob { x1: cut, ..wide };
        bs.insert(i + 1, Blob { x0: cut + 1, ..wide });
        split[i] = true;
        split.insert(i + 1, true);
    }
    // one height for the group; digit width from the widest blob that was not split (a lone
    // 1 lights only its right side)
    let (y0, y1) = (bs.iter().map(|b| b.y0).min()?, bs.iter().map(|b| b.y1).max()?);
    let dw = bs
        .iter()
        .zip(&split)
        .filter(|(_, s)| !**s)
        .map(|(b, _)| b.x1 - b.x0)
        .max()
        .or_else(|| bs.iter().map(|b| b.x1 - b.x0).max())?;
    let mut xs: Vec<(f64, f64)> = bs.iter().map(|b| (b.x1.saturating_sub(dw) as f64, b.x1 as f64)).collect();
    if xs.len() < k {
        if k == 2 && xs.len() == 1 {
            // a score that never reached two digits: the other cell on the side with room in
            // the drawn box (boards align a one-digit score left or right)
            let (x0, x1) = xs[0];
            let pitch = (x1 - x0) * 1.2;
            let mid = (r[0] + r[2]) as f64 / 2.0;
            if (x0 + x1) / 2.0 > mid {
                xs.insert(0, (x0 - pitch, x1 - pitch));
            } else {
                xs.push((x0 + pitch, x1 + pitch));
            }
        } else if k == 4 && xs.len() == 3 {
            // the tens of the minutes never lit: left of the minutes at the seconds' pitch
            let pitch = xs[2].0 - xs[1].0;
            let (x0, x1) = xs[0];
            xs.insert(0, (x0 - pitch, x1 - pitch));
        } else {
            return None;
        }
    }
    Some(
        xs.into_iter()
            .map(|(x0, x1)| Cell {
                x: x0 / SCALE,
                y: y0 as f64 / SCALE,
                w: (x1 - x0) / SCALE,
                h: (y1 - y0) as f64 / SCALE,
            })
            .collect(),
    )
}

/// Moves each cell by up to a quarter of its width and a tenth of its height, and widens or
/// narrows it a little, to where it
/// decodes the surest digits over the samples: the lit pixels give the digits within the glow of
/// the LEDs, a cell a little off reads a lit side stroke as the middle segment.
pub fn refine(board: &mut Board, samples: &[Sample]) {
    let groups = [board.l.clock.len(), board.l.home.len(), board.l.guest.len()];
    let n: usize = groups.iter().sum();
    // dark and lit level of each sample from the cells as they are
    let levels: Vec<Option<(f64, f64)>> = samples.iter().map(|s| crate::dark_lit(&board.levels(s))).collect();
    for i in 0..n {
        let cell = |l: &crate::Layout| -> Cell {
            let all: Vec<&Cell> = l.clock.iter().chain(&l.home).chain(&l.guest).collect();
            *all[i]
        };
        let c = cell(&board.l);
        // sure digits: the gap between lit and unlit segments (a stroke of the glow read as
        // a segment gives a valid but unsure digit, a 0 seen as 8)
        let score = |c: &Cell| -> f64 {
            samples
                .iter()
                .zip(&levels)
                .filter_map(|(s, dl)| {
                    let (dark, lit) = (*dl)?;
                    let d = board.decode(&crate::seg_levels(s, c, board.l.slant, board.l.mid), dark, lit);
                    (d.v >= 0).then_some(d.conf.max(0.0))
                })
                .sum()
        };
        let mut best = (c, score(&c), 0.0f64);
        let (sx, sy) = (c.w / 16.0, c.h / 40.0);
        for jw in -2i32..=3 {
            for jy in -4i32..=4 {
                for jx in -4i32..=4 {
                    let dw = jw as f64 * c.w / 16.0;
                    let m = Cell { x: c.x + jx as f64 * sx - dw / 2.0, y: c.y + jy as f64 * sy, w: c.w + dw, ..c };
                    let (v, d) = (score(&m), (jx * jx + jy * jy + jw * jw) as f64);
                    if v > best.1 || (v == best.1 && d < best.2) {
                        best = (m, v, d);
                    }
                }
            }
        }
        let target = match i {
            i if i < groups[0] => &mut board.l.clock[i],
            i if i < groups[0] + groups[1] => &mut board.l.home[i - groups[0]],
            i => &mut board.l.guest[i - groups[0] - groups[1]],
        };
        *target = best.0;
    }
}

/// The scores of the match report (0:0 and every score after a goal); empty without a
/// report.
pub fn report_scores(run_dir: &str) -> std::collections::HashSet<(i64, i64)> {
    let Ok(m) = hb_events::load_match(run_dir) else { return Default::default() };
    let mut out: std::collections::HashSet<(i64, i64)> =
        m.events.iter().filter_map(|e| Some((e.score_home?, e.score_guest?))).collect();
    out.insert((0, 0));
    out
}

/// How well the samples read: with a match report the clock and the scores that occurred in
/// the match (a 0 read as 8 gives a score that never was), else how sure the readings are.
pub fn quality(board: &Board, samples: &[Sample], scores: &std::collections::HashSet<(i64, i64)>) -> f64 {
    if scores.len() <= 1 {
        return sureness(board, samples);
    }
    samples
        .iter()
        .map(|s| {
            let r = board.read(s);
            (r.clock_s >= 0) as usize as f64 + 2.0 * scores.contains(&(r.home, r.guest)) as usize as f64
        })
        .sum()
}

/// How sure the readings of the samples are: per sample the fields read (clock, home,
/// guest) times the confidence of its digits. A digit read from glow is unsure.
pub fn sureness(board: &Board, samples: &[Sample]) -> f64 {
    samples
        .iter()
        .map(|s| {
            let r = board.read(s);
            let n = (r.clock_s >= 0) as usize + (r.home >= 0) as usize + (r.guest >= 0) as usize;
            n as f64 * r.conf.clamp(0.0, 1.0)
        })
        .sum()
}

/// Fits the cells of the board to the samples; returns the fitted cells (clock, home,
/// guest; a group not found keeps its cells), or None without usable samples.
/// With `inside`, only pixels within the clicked board count (not its margin).
pub fn fit(board: &Board, samples: &[Sample], inside: bool) -> Option<[Vec<Cell>; 3]> {
    let (mut counts, w, h, used) = lit_counts(samples)?;
    if inside {
        let (x0, y0) = ((board.pad.0 * SCALE) as usize, (board.pad.1 * SCALE) as usize);
        let (x1, y1) = (w.saturating_sub(x0), h.saturating_sub(y0));
        for y in 0..h {
            for x in 0..w {
                if x < x0 || x >= x1 || y < y0 || y >= y1 {
                    counts[y * w + x] = 0;
                }
            }
        }
    }
    if used < 5 {
        return None;
    }
    // lit in a few samples at least: a digit position lights up now and then, a reflection
    // or a passing spot rarely
    let min = ((used as f64 * 0.04).ceil() as u32).max(2);
    let l = &board.l;
    let g = |cells: &Vec<Cell>| fit_group(&counts, min, w, h, cells).unwrap_or_else(|| cells.clone());
    Some([g(&l.clock), g(&l.home), g(&l.guest)])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lit counts: 10 in the rectangles (x0, y0, x1, y1), 0 elsewhere.
    fn mask(w: usize, h: usize, rects: &[[usize; 4]]) -> Vec<u32> {
        let mut m = vec![0; w * h];
        for r in rects {
            for y in r[1]..r[3] {
                for x in r[0]..r[2] {
                    m[y * w + x] = 10;
                }
            }
        }
        m
    }

    fn cell_px(x: f64, y: f64, w: f64, h: f64) -> Cell {
        Cell { x: x / SCALE, y: y / SCALE, w: w / SCALE, h: h / SCALE }
    }

    #[test]
    fn clock_cells_move_onto_the_digits() {
        // four digits and a colon (low), drawn cells shifted and split wrong
        let (w, h) = (600, 200);
        let m = mask(
            w,
            h,
            &[[100, 20, 160, 140], [180, 20, 240, 140], [255, 60, 262, 100], [280, 20, 340, 140], [360, 20, 420, 140]],
        );
        let drawn: Vec<Cell> = [(90.0, 60.0), (170.0, 60.0), (290.0, 60.0), (380.0, 60.0)]
            .iter()
            .map(|&(x, cw)| cell_px(x, 10.0, cw, 150.0))
            .collect();
        let got = fit_group(&m, 2, w, h, &drawn).unwrap();
        let px: Vec<(i64, i64)> =
            got.iter().map(|c| ((c.x * SCALE).round() as i64, ((c.x + c.w) * SCALE).round() as i64)).collect();
        assert_eq!(px, vec![(100, 160), (180, 240), (280, 340), (360, 420)]);
        assert_eq!(((got[0].y * SCALE).round(), (got[0].h * SCALE).round()), (20.0, 120.0));
    }

    #[test]
    fn one_digit_score_gets_its_tens_on_the_left() {
        // the drawn box spans 0..300, the only digit lit is right of its middle
        let (w, h) = (400, 200);
        let m = mask(w, h, &[[180, 30, 240, 150]]);
        let drawn = vec![cell_px(0.0, 20.0, 140.0, 160.0), cell_px(160.0, 20.0, 140.0, 160.0)];
        let got = fit_group(&m, 2, w, h, &drawn).unwrap();
        let px: Vec<i64> = got.iter().map(|c| (c.x * SCALE).round() as i64).collect();
        assert_eq!(px, vec![108, 180]);
    }

    #[test]
    fn nothing_lit_keeps_nothing() {
        let (w, h) = (100, 100);
        let m = vec![0; w * h];
        assert!(fit_group(&m, 2, w, h, &[cell_px(10.0, 10.0, 20.0, 40.0)]).is_none());
    }
}
