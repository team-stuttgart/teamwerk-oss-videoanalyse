//! Digit templates learnt from the video itself: the digits of confident readings
//! (number font of this match) are cut out, normalised and averaged per digit. Small
//! crops, which the CRNN cannot read, are then compared with these templates.
//! Port of internal/jersey/digits.go.

use anyhow::Result;
use hb_cv::MatU8;
use hb_cv::ccl::{CC_STAT_HEIGHT, CC_STAT_LEFT, CC_STAT_TOP, CC_STAT_WIDTH};
use hb_stats::gomath;
use serde::{Deserialize, Serialize};

use crate::{Roster, region};
use crate::rect::Rectangle;

const TPL_W: usize = 10;
const TPL_H: usize = 16;
const TPL_N: usize = TPL_W * TPL_H;

/// Templates holds the summed normalised digit images per digit 0-9 (Go
/// `Sum [10][160]float64`, `N [10]int`; serde has no 160-element arrays, so `sum` is a
/// vector of 10 vectors of 160 values).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Templates {
    #[serde(default = "zero_sum")]
    pub sum: Vec<Vec<f64>>,
    #[serde(default)]
    pub n: [i64; 10],
}

fn zero_sum() -> Vec<Vec<f64>> {
    vec![vec![0.0; TPL_N]; 10]
}

impl Default for Templates {
    fn default() -> Self {
        Templates { sum: zero_sum(), n: [0; 10] }
    }
}

pub(crate) fn itoa(n: i64) -> String {
    n.to_string()
}

/// splitDigits cuts the white digit components of a binary digit crop, left to right,
/// and normalises each to TPL_W x TPL_H (values 0..1). One wide component (touching
/// digits) is split in the middle.
fn split_digits(bin: &MatU8) -> Vec<Vec<f64>> {
    let cc = hb_cv::connected_components_with_stats(bin);
    let hh = bin.rows() as i64;
    let mut rs: Vec<Rectangle> = Vec::new();
    for st in cc.stats.iter().take(cc.n).skip(1) {
        let (x, y) = (st[CC_STAT_LEFT] as i64, st[CC_STAT_TOP] as i64);
        let (w, h) = (st[CC_STAT_WIDTH] as i64, st[CC_STAT_HEIGHT] as i64);
        if h < hh / 2 {
            continue; // noise, not a digit
        }
        rs.push(Rectangle::new(x, y, x + w, y + h));
    }
    hb_gocompat::sort::slice(&mut rs, |a, b| a.min_x < b.min_x);
    if rs.len() == 1 && rs[0].dx() as f64 > 0.85 * rs[0].dy() as f64 {
        let r = rs[0];
        let mid = r.min_x + r.dx() / 2;
        rs = vec![Rectangle::new(r.min_x, r.min_y, mid, r.max_y), Rectangle::new(mid, r.min_y, r.max_x, r.max_y)];
    }
    let mut out = Vec::new();
    for r in &rs {
        let small = hb_cv::resize(&region(bin, r), TPL_W, TPL_H, hb_cv::Interp::Area);
        let mut v = vec![0f64; TPL_N];
        for y in 0..TPL_H {
            for x in 0..TPL_W {
                v[y * TPL_W + x] = small.at(y, x, 0) as f64 / 255.0;
            }
        }
        out.push(v);
    }
    out
}

/// ncc is the normalised cross-correlation of two vectors (Go on arm64 fuses the
/// products into the sums).
fn ncc(a: &[f64], b: &[f64], nb: i64) -> f64 {
    let (mut ma, mut mb) = (0.0, 0.0);
    for i in 0..a.len() {
        ma += a[i];
        mb += b[i] / nb as f64;
    }
    ma /= a.len() as f64;
    mb /= a.len() as f64;
    let (mut sab, mut saa, mut sbb) = (0.0f64, 0.0f64, 0.0f64);
    for i in 0..a.len() {
        let (x, y) = (a[i] - ma, b[i] / nb as f64 - mb);
        sab = x.mul_add(y, sab);
        saa = x.mul_add(x, saa);
        sbb = y.mul_add(y, sbb);
    }
    if saa == 0.0 || sbb == 0.0 {
        return 0.0;
    }
    sab / (saa * sbb).sqrt()
}

impl Templates {
    /// Merge adds the templates of o (from a parallel reader).
    pub fn merge(&mut self, o: &Templates) {
        for k in 0..self.sum.len() {
            for j in 0..self.sum[k].len() {
                self.sum[k][j] += o.sum[k][j];
            }
            self.n[k] += o.n[k];
        }
    }

    /// Complete reports whether a template exists for each digit of the numbers.
    pub fn complete(&self, numbers: &Roster) -> bool {
        numbers.iter().all(|&n| itoa(n).bytes().all(|c| self.n[(c - b'0') as usize] != 0))
    }

    /// Add learns the digits of a confidently read number from its binary digit crop; the
    /// number of components must match the number of digits.
    pub fn add(&mut self, bin: &MatU8, number: i64) {
        let ds = split_digits(bin);
        let s = itoa(number);
        if ds.len() != s.len() {
            return;
        }
        for (i, d) in ds.iter().enumerate() {
            let k = (s.as_bytes()[i] - b'0') as usize;
            for (j, v) in d.iter().enumerate() {
                self.sum[k][j] += v;
            }
            self.n[k] += 1;
        }
    }

    /// Classify returns the best roster number for a binary digit crop and its share among
    /// the roster numbers with the same digit count (softmax over summed correlations).
    /// Exact score ties go to the smaller number (Go: random map order).
    pub fn classify(&self, bin: &MatU8, roster: &Roster) -> Option<(i64, f64)> {
        let ds = split_digits(bin);
        if ds.is_empty() || ds.len() > 2 {
            return None;
        }
        // Only with templates for every roster number of this length: leaving out the
        // numbers with an unlearnt digit would pick among the rest with a confident share.
        let cand: Roster = roster.iter().copied().filter(|&n| itoa(n).len() == ds.len()).collect();
        if !self.complete(&cand) {
            return None;
        }
        let mut score: Vec<(i64, f64)> = Vec::new();
        for &n in &cand {
            let s = itoa(n);
            let mut total = 0.0;
            for (i, c) in s.bytes().enumerate() {
                let k = (c - b'0') as usize;
                total += ncc(&ds[i], &self.sum[k], self.n[k]);
            }
            score.push((n, total / s.len() as f64));
        }
        if score.is_empty() {
            return None;
        }
        const TEMP: f64 = 0.05; // correlation differences of ~0.05 are meaningful
        let (mut best, mut bs) = (0i64, f64::NEG_INFINITY);
        for &(n, s) in &score {
            if s > bs {
                (best, bs) = (n, s);
            }
        }
        let mut sum = 0.0;
        for &(_, s) in &score {
            sum += gomath::exp((s - bs) / TEMP);
        }
        if bs < 0.5 {
            return None; // does not look like any digit of this font
        }
        Some((best, 1.0 / sum))
    }

    /// Save stores the templates (digits.json in the run directory; Go json.Marshal).
    pub fn save(&self, path: &str) -> Result<()> {
        let b = hb_gocompat::json_marshal(self)?;
        std::fs::write(path, b)?;
        Ok(())
    }
}

/// LoadTemplates reads digits.json. Like Go's decoding into fixed arrays, missing values
/// stay 0 and extra ones are ignored.
pub fn load_templates(path: &str) -> Result<Templates> {
    let b = std::fs::read(path)?;
    let mut t: Templates = serde_json::from_slice(&b)?;
    t.sum.resize(10, Vec::new());
    for row in &mut t.sum {
        row.resize(TPL_N, 0.0);
    }
    Ok(t)
}
