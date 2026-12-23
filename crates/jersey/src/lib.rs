//! Reads back numbers with the CRNN text recogniser (OpenCV model zoo, greyscale 100x32
//! input, CTC over 0-9a-z) and votes per track. Port of internal/jersey (jersey.go,
//! digits.go, ppocr.go) on hb_cv (pixel-exact OpenCV replacement) and hb_infer (ONNX
//! Runtime 1.23.2, the version the Go build uses).
//!
//! Deviations from Go:
//! - Backend: the OpenCV-DNN backend is gone (see hb_infer). Go's `readerBackend` falls
//!   back to OpenCV-DNN when the ONNX Runtime library is missing; ONNX Runtime is linked
//!   into the Rust binary, so Auto (and CoreML) always mean ONNX Runtime on the CPU here.
//! - Squads (`map[int]bool` in Go) are [`BTreeSet`]s and are iterated in ascending order.
//!   Go iterates the maps in random order, which decides exact ties (equal posteriors)
//!   and the summation order of the squad mass (last-bit differences between Go runs);
//!   Rust is deterministic.
//! - `Decide` breaks exact ties of the summed probability by the smaller number (Go: random
//!   map order); `Vote.all` is a sorted map.

mod digits;
mod ppocr;
mod rect;

#[cfg(test)]
mod golden;

use std::collections::{BTreeMap, BTreeSet};

use anyhow::Result;
use hb_cv::MatU8;
use hb_cv::ccl::{CC_STAT_AREA, CC_STAT_HEIGHT, CC_STAT_LEFT, CC_STAT_TOP, CC_STAT_WIDTH};
use hb_cv::{Interp, ThreshType};
use hb_infer::Session;
use hb_stats::gomath;
use hb_usererr::user_err;
use serde::{Deserialize, Serialize};

pub use digits::{Templates, load_templates};
pub use ppocr::{PPReader, calibrated};
pub use rect::Rectangle;

const VOCAB: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";

/// MinRosterMass: below this posterior mass of all squad numbers a crop is not read.
pub const MIN_ROSTER_MASS: f64 = 0.05;

/// A squad: the numbers of a team (Go `map[int]bool` with true values).
pub type Roster = BTreeSet<i64>;

/// Per time step the probabilities of blank and the digits 0-9.
pub type Steps = Vec<[f64; 11]>;

/// Reader wraps the recogniser.
pub struct Reader {
    sess: Box<dyn Session>,
    /// if set, every crop is written there with its reading (debugging)
    pub dump_dir: String,
    /// Roster: if set, crops are decoded as the most probable of these numbers (squad
    /// list of the player's team) and the probability is the posterior over 2-99.
    pub roster: Option<Roster>,
    /// Lenient: weak readings (little squad-number mass, blank free reading) are kept;
    /// the returned probability is then share × mass, for summing many crops.
    pub lenient: bool,
    /// Learn: if set, digits of confident readings are added as templates.
    pub learn: Option<Templates>,
    /// Templates: if set (lenient mode), small crops are classified against them.
    pub templates: Option<Templates>,
    dumped: i64,
}

/// readerBackend is the backend the digit readers run on. CoreML is never used for them:
/// on the M2 (Leonberg 0–300 s) the readers under CoreML gave 76 right / 9 wrong / 29
/// without number on the hand-labelled positions, on the CPU 109 / 5 / 1 – with the
/// same detections – and `hb players` took 14 instead of 8 min. Auto therefore means
/// ONNX Runtime on the CPU here (Go: OpenCV-DNN without the ONNX Runtime library; ONNX
/// Runtime is always built in here).
pub(crate) fn reader_backend(backend: &str) -> &str {
    match backend {
        "" | hb_infer::AUTO | hb_infer::COREML => hb_infer::ORT_CPU,
        b => b,
    }
}

/// Resolves the model path and opens it on `backend` (no reader_backend mapping).
pub(crate) fn open_session(
    path: &str,
    backend: &str,
    in_shape: Vec<i64>,
    out_shape: Vec<i64>,
    threads: usize,
) -> Result<Box<dyn Session>> {
    let path = hb_modeldir::resolve(path).to_string_lossy().into_owned();
    if std::fs::metadata(&path).is_err() {
        return Err(user_err!("Modell fehlt: {} (make models bzw. hb setup)", path));
    }
    let spec = hb_infer::Spec { path, in_shape, out_shapes: vec![out_shape], threads, ..Default::default() };
    hb_infer::open(&spec, backend).map_err(|e| user_err!("Modell nicht ladbar: {:#}", e))
}

impl Reader {
    /// NewReader loads the model.
    pub fn new(path: &str, backend: &str) -> Result<Reader> {
        Self::with_threads(path, backend, 0)
    }

    /// NewReader with Go's `ReaderThreads` set: ONNX Runtime threads of the reader (0 = all
    /// cores). The crops are tiny: one thread per reader and several readers side by side
    /// is much faster than one reader spread over all cores (hb players).
    pub fn with_threads(path: &str, backend: &str, threads: usize) -> Result<Reader> {
        Self::open_threads(path, reader_backend(backend), threads)
    }

    /// Opens the model on exactly this backend (also CoreML; for the golden comparison).
    #[cfg(test)]
    pub(crate) fn open_on(path: &str, backend: &str) -> Result<Reader> {
        Self::open_threads(path, backend, 0)
    }

    fn open_threads(path: &str, backend: &str, threads: usize) -> Result<Reader> {
        let sess = open_session(path, backend, vec![1, 1, 32, 100], vec![24, 1, 37], threads)?;
        Ok(Reader {
            sess,
            dump_dir: String::new(),
            roster: None,
            lenient: false,
            learn: None,
            templates: None,
            dumped: 0,
        })
    }

    /// The backend the session runs on.
    pub fn backend(&self) -> &'static str {
        self.sess.backend()
    }

    /// The input tensor of the last run (golden tests).
    #[cfg(test)]
    pub(crate) fn last_input(&mut self) -> Vec<f32> {
        self.sess.input().to_vec()
    }

    /// The output tensor of the last run (golden tests).
    #[cfg(test)]
    pub(crate) fn last_output(&self) -> &[f32] {
        self.sess.output(0)
    }

    /// Read recognises the text in a greyscale crop; returns the string and the mean
    /// probability of its characters.
    pub fn read(&mut self, gray: &MatU8) -> (String, f64) {
        let (s, p, _) = self.read_steps(gray);
        (s, p)
    }

    /// Go `read`: also returns the per-time-step probabilities of blank and the digits 0-9
    /// (softmax over these 11 classes) for constrained decoding; None if the model failed.
    pub(crate) fn read_steps(&mut self, gray: &MatU8) -> (String, f64, Option<Steps>) {
        // Keep the aspect ratio: pad the crop to 100:32 with its border colour instead of
        // stretching it (numbers are about square).
        let w = (gray.rows() as f64 * 100.0 / 32.0).ceil() as usize;
        let padded;
        let mut gray = gray;
        if w > gray.cols() {
            let pad = (w - gray.cols()) / 2;
            let bg = mean_u8(&gray.roi(0, 0, 2, gray.rows()));
            let v = bg as u8 as f64; // Go uint8(bg): truncation
            padded = hb_cv::copy_make_border_constant(gray, 0, 0, pad, w - gray.cols() - pad, [v, v, v, 0.0]);
            gray = &padded;
        }
        let blob = hb_cv::blob_from_image(gray, 1.0 / 127.5, (100, 32), [127.5, 0.0, 0.0, 0.0], false);
        self.sess.input().copy_from_slice(&blob);
        if self.sess.run().is_err() {
            return (String::new(), 0.0, None);
        }
        let data = self.sess.output(0);
        let t_n = data.len() / 37;
        let mut s = String::new();
        let mut prev: i64 = -1;
        let mut probs: Vec<f64> = Vec::new();
        let mut steps = vec![[0f64; 11]; t_n];
        for t in 0..t_n {
            let row = &data[t * 37..(t + 1) * 37];
            // Only blank and digits (classes 0..10): a "1" must not become "i" or "l".
            let mut best = 0usize;
            let mut mx = row[0] as f64;
            for (k, &v) in row.iter().enumerate().take(11).skip(1) {
                if v as f64 > mx {
                    best = k;
                    mx = v as f64;
                }
            }
            // Softmax probability of the best class.
            let mut sum = 0.0;
            for &v in &row[..11] {
                sum += gomath::exp(v as f64 - mx);
            }
            for k in 0..=10 {
                steps[t][k] = gomath::exp(row[k] as f64 - mx) / sum;
            }
            if best as i64 != prev && best != 0 {
                s.push(VOCAB[best - 1] as char);
                probs.push(1.0 / sum);
            }
            prev = best as i64;
        }
        if probs.is_empty() {
            return (String::new(), 0.0, Some(steps));
        }
        let mut p = 0.0;
        for v in &probs {
            p += v;
        }
        (s, p / probs.len() as f64, Some(steps))
    }

    /// ReadPerson reads the number in a person box of a BGR frame: inside the torso it
    /// looks for digit-shaped blobs that contrast with the shirt (bright on dark shirts,
    /// dark on light ones), crops them tightly and recognises them. Returns a valid
    /// reading (1-99) or ok=false.
    pub fn read_person(&mut self, img: &MatU8, x1: f64, y1: f64, x2: f64, y2: f64) -> (i64, f64, bool) {
        match crop_gray(img, x1, y1, x2, y2) {
            Some(gray) => self.read_gray(&gray),
            None => (0, 0.0, false),
        }
    }

    /// ReadGray reads the number in a greyscale back-number crop (see crop_gray).
    pub fn read_gray(&mut self, src: &MatU8) -> (i64, f64, bool) {
        let mut gray = src.clone();
        // Small crops: enlarge first, so thresholding keeps the digit strokes apart.
        if gray.rows() < 40 {
            let f = 40.0 / gray.rows() as f64;
            gray = hb_cv::resize(&gray, (gray.cols() as f64 * f) as usize, 40, Interp::Cubic);
        }
        // Digits may be bright on a dark shirt or dark on a light one; the crop also shows
        // floor and other players, so both polarities are tried and the more confident
        // valid reading wins.
        let (mut best, mut best_p, mut found) = (0, 0.0, false);
        for bright in [true, false] {
            let (n, p, ok) = self.read_polarity(&gray, bright);
            if ok && p > best_p {
                (best, best_p, found) = (n, p, true);
            }
        }
        (best, best_p, found)
    }

    fn dump_png(&mut self, name: String, img: &MatU8) {
        self.dumped += 1;
        let _ = hb_cv::imwrite(format!("{}/{:05}_{}", self.dump_dir, self.dumped, name), img);
    }

    fn read_polarity(&mut self, gray: &MatU8, bright: bool) -> (i64, f64, bool) {
        let typ = if bright { ThreshType::Binary } else { ThreshType::BinaryInv };
        let (bin, _) = hb_cv::threshold(gray, 0.0, 255.0, typ, true);
        // Thin bridges (digit touching an arm or the shirt edge) would merge components.
        let bin = hb_cv::morphology_open(&bin, hb_cv::structuring_rect(2, 2));
        let (digits, ok) = digit_box(&bin);
        if !self.dump_dir.is_empty() {
            self.dump_png(format!("bin_{bright}.png"), &bin);
        }
        if !ok {
            if !self.dump_dir.is_empty() {
                println!("    polarity bright={bright}: keine Ziffern gefunden");
                self.dump_png("bin.png".to_string(), &bin);
            }
            return (0, 0.0, false);
        }
        let digits = Rectangle::new(digits.min_x - 2, digits.min_y - 2, digits.max_x + 2, digits.max_y + 2)
            .intersect(&Rectangle::new(0, 0, gray.cols() as i64, gray.rows() as i64));
        let crop = region(gray, &digits);
        let text = if bright {
            hb_cv::bitwise_not(&crop) // the recogniser expects dark text on light ground
        } else {
            crop
        };
        if let Some(roster) = self.roster.clone() {
            // Constrained decoding on the grey crop and on the clean binary crop (digits
            // black on white); the input with more squad-number mass wins.
            let bin_crop = region(&bin, &digits);
            let bin_text = hb_cv::bitwise_not(&bin_crop);
            let (mut best_n, mut best_p, mut best_mass) = (0i64, 0.0f64, 0.0f64);
            let mut free0 = String::new();
            for (k, inp) in [&text, &bin_text].into_iter().enumerate() {
                let (s, _, steps) = self.read_steps(inp);
                if k == 0 {
                    free0 = s.clone();
                }
                let Some(steps) = steps else { continue };
                let post = number_posterior(&steps);
                let (mut bn, mut bp, mut mass) = (0i64, 0.0f64, 0.0f64);
                for &n in &roster {
                    let pn = post_of(&post, n);
                    mass += pn;
                    if pn > bp {
                        (bn, bp) = (n, pn);
                    }
                }
                if !self.dump_dir.is_empty() {
                    println!(
                        "    polarity bright={bright} input={k} box={digits} free={} best={bn} mass={mass:.3}",
                        hb_gocompat::quote(&s)
                    );
                    let share = bp / gomath::max(mass, 1e-9);
                    self.dump_png(format!("{s}_r{bn}_{share:.2}.png"), inp);
                }
                if self.lenient {
                    if mass < MIN_ROSTER_MASS / 10.0 || (!s.is_empty() && !compatible(&s, bn)) || mass <= best_mass {
                        continue;
                    }
                    (best_n, best_p, best_mass) = (bn, bp / mass * gomath::min(1.0, mass / MIN_ROSTER_MASS), mass);
                    continue;
                }
                if mass < MIN_ROSTER_MASS || !compatible(&s, bn) || mass <= best_mass {
                    continue;
                }
                (best_n, best_p, best_mass) = (bn, bp / mass, mass);
            }
            if !self.lenient && best_n > 0 && best_p >= 0.95 && free0 == digits::itoa(best_n) {
                if let Some(learn) = self.learn.as_mut() {
                    learn.add(&bin_crop, best_n);
                }
            }
            if self.lenient {
                if let Some(tpl) = &self.templates {
                    if let Some((n, p)) = tpl.classify(&bin_crop, &roster) {
                        if p > best_p {
                            if !self.dump_dir.is_empty() {
                                println!("    vorlage: {n} ({p:.2})");
                            }
                            return (n, p, true);
                        }
                    }
                }
            }
            return (best_n, best_p, best_n > 0);
        }
        let (s, p, _) = self.read_steps(&text);
        if !self.dump_dir.is_empty() {
            self.dump_png(format!("{s}_{p:.2}.png"), &text);
        }
        // A lone "1" is mostly a stripe, an arm or a shirt edge read as a digit; the only
        // number 1 is usually a goalkeeper, whom the shirt colour already identifies.
        let n = match s.parse::<i64>() {
            Ok(n) if s.len() <= 2 && (2..=99).contains(&n) && !(s.len() == 2 && s.as_bytes()[0] == b'0') => n,
            _ => return (0, 0.0, false),
        };
        (n, p, true)
    }
}

/// `cv::mean` of an 8-bit 1-channel image (integer sum times 1/n, like OpenCV).
fn mean_u8(m: &MatU8) -> f64 {
    let n = m.data().len();
    let s: u64 = m.data().iter().map(|&v| v as u64).sum();
    s as f64 * if n > 0 { 1.0 / n as f64 } else { 0.0 }
}

/// `img.Region(r)` (copied).
fn region(img: &MatU8, r: &Rectangle) -> MatU8 {
    img.roi(r.min_x as usize, r.min_y as usize, r.dx() as usize, r.dy() as usize)
}

/// ctcProb is the probability of a digit string under the CTC output (forward
/// algorithm over the blank-extended label).
pub(crate) fn ctc_prob(steps: &[[f64; 11]], label: &str) -> f64 {
    let mut ext = vec![0usize];
    for c in label.bytes() {
        ext.push((c - b'0') as usize + 1);
        ext.push(0);
    }
    let s_n = ext.len();
    let mut alpha = vec![0f64; s_n];
    alpha[0] = steps[0][0];
    if s_n > 1 {
        alpha[1] = steps[0][ext[1]];
    }
    for st in &steps[1..] {
        let mut next = vec![0f64; s_n];
        for s in 0..s_n {
            let mut a = alpha[s];
            if s > 0 {
                a += alpha[s - 1];
            }
            if s > 1 && ext[s] != 0 && ext[s] != ext[s - 2] {
                a += alpha[s - 2];
            }
            next[s] = a * st[ext[s]];
        }
        alpha = next;
    }
    let mut p = alpha[s_n - 1];
    if s_n > 1 {
        p += alpha[s_n - 2];
    }
    p
}

/// compatible: the constrained reading must agree with the free reading. Single-digit
/// numbers must match exactly (noise is easily read as one digit); two-digit numbers may
/// be read as any two digits (e.g. an italic "77" read as "17" or "11").
pub(crate) fn compatible(free: &str, n: i64) -> bool {
    let want = n.to_string();
    if free.len() != want.len() {
        return false;
    }
    let diff = free.bytes().zip(want.bytes()).filter(|(a, b)| a != b).count();
    if want.len() == 1 {
        return diff == 0;
    }
    // Two digits: the free reading only has to show two digits; italic digits are
    // often confused (77 -> 11/17), the squad decoding picks the number.
    true
}

/// numberPosterior: probability of each number 2..99 (index = number) given the output,
/// normalised over all of them (the crop is assumed to show one number).
pub(crate) fn number_posterior(steps: &[[f64; 11]]) -> [f64; 100] {
    let mut out = [0f64; 100];
    let mut sum = 0.0;
    for n in 2..=99 {
        let p = ctc_prob(steps, &n.to_string());
        out[n] = p;
        sum += p;
    }
    if sum > 0.0 {
        for v in out.iter_mut().skip(2) {
            *v /= sum;
        }
    }
    out
}

/// `post[n]` of the Go map (0 for numbers outside 2..99).
fn post_of(post: &[f64; 100], n: i64) -> f64 {
    if (2..=99).contains(&n) { post[n as usize] } else { 0.0 }
}

/// NumberBox is the back-number region of a person box (x1, y1, x2, y2). Go on arm64
/// fuses `x1+0.08*w` etc. into FMA.
pub fn number_box(x1: f64, y1: f64, x2: f64, y2: f64) -> Rectangle {
    let (w, h) = (x2 - x1, y2 - y1);
    Rectangle::new(
        0.08f64.mul_add(w, x1) as i64,
        0.14f64.mul_add(h, y1) as i64,
        (-0.08f64).mul_add(w, x2) as i64,
        0.48f64.mul_add(h, y1) as i64,
    )
}

/// CropGray cuts the back-number region of a person box out of a BGR frame as a
/// greyscale image (stored by `hb detect` so that the number can be read later without
/// the video). None if the region is too small.
pub fn crop_gray(img: &MatU8, x1: f64, y1: f64, x2: f64, y2: f64) -> Option<MatU8> {
    let b = number_box(x1, y1, x2, y2).intersect(&Rectangle::new(0, 0, img.cols() as i64, img.rows() as i64));
    if b.dx() < 10 || b.dy() < 10 {
        return None;
    }
    Some(hb_cv::bgr2gray(&region(img, &b)))
}

/// centreMedian is the median grey value of the central part (x 25-75 %, y 15-85 %).
/// (Unused in Go as well; kept for completeness.)
#[allow(dead_code)]
fn centre_median(gray: &MatU8) -> f64 {
    let (c, r) = (gray.cols() as i64, gray.rows() as i64);
    let rr = Rectangle::new(c / 4, r * 15 / 100, c * 3 / 4, r * 85 / 100);
    if rr.empty() {
        return mean_u8(gray);
    }
    let mut vs: Vec<u8> = region(gray, &rr).data().to_vec();
    vs.sort_unstable();
    vs[vs.len() / 2] as f64
}

/// digitBox finds one or two digit-shaped components of similar height side by side in
/// a binary image (digits white) and returns their joint bounding box.
pub(crate) fn digit_box(bin: &MatU8) -> (Rectangle, bool) {
    let cc = hb_cv::connected_components_with_stats(bin);
    let hh = bin.rows() as f64;
    let ww = bin.cols() as f64;
    let mut cs: Vec<Rectangle> = Vec::new();
    for st in cc.stats.iter().take(cc.n).skip(1) {
        let (x, y) = (st[CC_STAT_LEFT] as i64, st[CC_STAT_TOP] as i64);
        let (w, h) = (st[CC_STAT_WIDTH] as i64, st[CC_STAT_HEIGHT] as i64);
        let area = st[CC_STAT_AREA] as f64;
        let ar = h as f64 / w as f64;
        if (h as f64) < 0.2 * hh || h as f64 > 0.9 * hh || ar < 0.5 || ar > 5.0 || area / ((w * h) as f64) < 0.2 {
            continue;
        }
        // Digits do not touch the left/right border of the torso crop.
        if x == 0 || x + w >= ww as i64 {
            continue;
        }
        cs.push(Rectangle::new(x, y, x + w, y + h));
    }
    let (mut best, mut best_score) = (Rectangle::default(), f64::INFINITY);
    for (i, a) in cs.iter().enumerate() {
        let cx = (a.min_x + a.max_x) as f64 / 2.0;
        let score = (cx - ww / 2.0).abs() / ww;
        if score < best_score {
            (best, best_score) = (*a, score);
        }
        for (j, b) in cs.iter().enumerate() {
            if j == i || b.min_x <= a.min_x {
                continue;
            }
            let (ha, hb) = (a.dy() as f64, b.dy() as f64);
            if (ha - hb).abs() > 0.3 * gomath::max(ha, hb)
                || b.min_x - a.max_x > (0.6 * ha) as i64
                || ((a.min_y - b.min_y) as f64).abs() > 0.3 * ha
            {
                continue;
            }
            let u = a.union(b);
            let sc = ((u.min_x + u.max_x) as f64 / 2.0 - ww / 2.0).abs() / ww - 0.2; // prefer pairs
            if sc < best_score {
                (best, best_score) = (u, sc);
            }
        }
    }
    (best, best_score < 0.35)
}

/// Vote is the result per track.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Vote {
    /// 0 = unknown
    pub number: i64,
    /// share of the votes for Number
    pub share: f64,
    pub votes: i64,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty", serialize_with = "go_int_map")]
    pub all: BTreeMap<i64, f64>,
}

/// encoding/json writes the keys of a `map[int]T` sorted as strings ("10" < "2").
fn go_int_map<S: serde::Serializer>(m: &BTreeMap<i64, f64>, s: S) -> Result<S::Ok, S::Error> {
    use serde::ser::SerializeMap;
    let mut keys: Vec<(String, f64)> = m.iter().map(|(k, v)| (k.to_string(), *v)).collect();
    keys.sort_by(|a, b| a.0.cmp(&b.0));
    let mut map = s.serialize_map(Some(keys.len()))?;
    for (k, v) in &keys {
        map.serialize_entry(k, v)?;
    }
    map.end()
}

/// Decide picks the number with the highest summed probability; it needs at least
/// min_votes readings of that number. With a roster, numbers not in it are ignored.
pub fn decide(numbers: &[i64], probs: &[f64], min_votes: i64, roster: Option<&Roster>) -> Vote {
    let mut sum: BTreeMap<i64, f64> = BTreeMap::new();
    let mut cnt: BTreeMap<i64, i64> = BTreeMap::new();
    let mut total = 0.0;
    for (i, &n) in numbers.iter().enumerate() {
        if let Some(r) = roster {
            if !r.contains(&n) {
                continue;
            }
        }
        *sum.entry(n).or_insert(0.0) += probs[i];
        *cnt.entry(n).or_insert(0) += 1;
        total += probs[i];
    }
    let mut keys: Vec<i64> = sum.keys().copied().collect();
    hb_gocompat::sort::slice(&mut keys, |a, b| sum[a] > sum[b]);
    let mut v = Vote { all: sum.clone(), ..Default::default() };
    if keys.is_empty() || cnt[&keys[0]] < min_votes {
        return v;
    }
    (v.number, v.share, v.votes) = (keys[0], sum[&keys[0]] / total, cnt[&keys[0]]);
    v
}

#[cfg(test)]
mod tests;
