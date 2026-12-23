//! PP-OCR reader and the calibrated combination of both readers. Port of
//! internal/jersey/ppocr.go.

use anyhow::Result;
use hb_cv::MatU8;
use hb_infer::Session;
use hb_stats::gomath;

use crate::{Roster, Steps, ctc_prob, open_session, reader_backend};

/// PPReader reads back numbers with the PP-OCR text recogniser (English, ONNX export of
/// PaddleOCR): input 3×48×W, output per time step the probabilities of blank, the dict
/// characters (digits first) and space. Only blank and the digits are used.
pub struct PPReader {
    sess: Box<dyn Session>,
}

// PP_W is the fixed input width; crops are scaled to height 48 and padded on the right.
const PP_H: usize = 48;
const PP_W: usize = 160;
const PP_CLASSES: usize = 438;

impl PPReader {
    /// NewPPReader loads the model.
    pub fn new(path: &str, backend: &str) -> Result<PPReader> {
        Self::with_threads(path, backend, 0)
    }

    /// NewPPReader with Go's `ReaderThreads` set (see Reader::with_threads).
    pub fn with_threads(path: &str, backend: &str, threads: usize) -> Result<PPReader> {
        Self::open_threads(path, reader_backend(backend), threads)
    }

    /// Opens the model on exactly this backend (also CoreML; for the golden comparison).
    #[cfg(test)]
    pub(crate) fn open_on(path: &str, backend: &str) -> Result<PPReader> {
        Self::open_threads(path, backend, 0)
    }

    fn open_threads(path: &str, backend: &str, threads: usize) -> Result<PPReader> {
        let sess = open_session(
            path,
            backend,
            vec![1, 3, PP_H as i64, PP_W as i64],
            vec![1, (PP_W / 8) as i64, PP_CLASSES as i64],
            threads,
        )?;
        Ok(PPReader { sess })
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

    /// steps runs the recogniser on a greyscale crop and returns per time step the
    /// probabilities of blank and the digits 0-9, renormalised over these 11 classes.
    pub(crate) fn steps(&mut self, gray: &MatU8) -> Result<Steps> {
        let w = gomath::min(PP_W as f64, (PP_H as f64 * gray.cols() as f64 / gray.rows() as f64).ceil()) as usize;
        let rs = hb_cv::resize(gray, w, PP_H, hb_cv::Interp::Linear);
        let inp = self.sess.input();
        inp.fill(0.0);
        for y in 0..PP_H {
            for x in 0..w {
                let v = (rs.at(y, x, 0) as f32 / 255.0 - 0.5) / 0.5;
                for c in 0..3 {
                    inp[c * PP_H * PP_W + y * PP_W + x] = v;
                }
            }
        }
        self.sess.run()?;
        let out = self.sess.output(0);
        let t_n = out.len() / PP_CLASSES;
        let mut st = vec![[0f64; 11]; t_n];
        for t in 0..t_n {
            let row = &out[t * PP_CLASSES..(t + 1) * PP_CLASSES];
            let mut sum = 0.0;
            for &v in &row[..11] {
                sum += v as f64;
            }
            for k in 0..=10 {
                st[t][k] = row[k] as f64 / gomath::max(sum, 1e-12);
            }
        }
        Ok(st)
    }

    /// ReadGray reads the number in a greyscale back-number crop (see crop_gray) as the
    /// most probable number of the squad; the probability is its share among all squad
    /// numbers. The free reading must show as many digits as the number, otherwise
    /// ok=false. `digits` reports whether the free reading shows any digit at all.
    /// Returns (n, p, ok, digits).
    pub fn read_gray(&mut self, gray: &MatU8, squad: &Roster) -> (i64, f64, bool, bool) {
        let st = match self.steps(gray) {
            Ok(st) if !st.is_empty() => st,
            _ => return (0, 0.0, false, false),
        };
        let free = greedy_digits(&st);
        if free.is_empty() {
            return (0, 0.0, false, false);
        }
        let (mut best, mut bp, mut mass) = (0i64, 0.0f64, 0.0f64);
        for &n in squad {
            let p = ctc_prob(&st, &n.to_string());
            mass += p;
            if p > bp || (p == bp && n < best) {
                (best, bp) = (n, p);
            }
        }
        if best == 0 || mass < 1e-9 || free.len() != best.to_string().len() {
            return (0, 0.0, false, true);
        }
        (best, bp / mass, true, true)
    }
}

/// greedyDigits is the best-path decoding over blank and digits.
pub(crate) fn greedy_digits(st: &[[f64; 11]]) -> String {
    let mut s = String::new();
    let mut prev: i64 = -1;
    for row in st {
        let mut b = 0usize;
        for k in 1..=10 {
            if row[k] > row[b] {
                b = k;
            }
        }
        if b as i64 != prev && b != 0 {
            s.push((b'0' + b as u8 - 1) as char);
        }
        prev = b as i64;
    }
    s
}

/// Calibrated is the share of right readings measured on the hand-labelled test excerpt
/// (0-300 s, 3173 crops around 118 labelled positions) for a reading of the PP-OCR reader
/// (pp, pp_ok) and of the CRNN reader (cr, cr_ok), both decoded against the own squad.
/// Returns the combined number and its probability; ok=false if there is no usable
/// reading or the two readers disagree confidently. Single-digit numbers need both
/// readers: a stripe or a print on the shirt is easily read as one digit.
///
/// ```text
/// both agree: 236 right, 1 wrong
/// PP-OCR >= 0.99: 322/2, 0.95-0.99: 102/15, below: < 50 %
/// CRNN >= 0.99: 161/0, 0.95-0.99: 73/5, 0.9-0.95: 20/2, 0.5-0.9: 25/4
/// ```
pub fn calibrated(pp_n: i64, pp: f64, pp_ok: bool, cr_n: i64, cr: f64, cr_ok: bool) -> (i64, f64, bool) {
    let pp_cal = if !pp_ok {
        0.0
    } else if pp >= 0.99 {
        0.98
    } else if pp >= 0.95 {
        0.87
    } else {
        0.0
    };
    let cr_cal = if !cr_ok {
        0.0
    } else if cr >= 0.99 {
        0.99
    } else if cr >= 0.95 {
        0.93
    } else if cr >= 0.9 {
        0.9
    } else if cr >= 0.5 {
        0.85
    } else {
        0.0
    };
    if pp_ok && cr_ok && pp_n == cr_n && (pp >= 0.5 || cr >= 0.5) {
        return (pp_n, 0.995, true);
    }
    if (pp_ok && pp_n < 10) || (cr_ok && cr_n < 10) {
        return (0, 0.0, false);
    }
    if pp_cal > 0.0 && cr_cal > 0.0 {
        return (0, 0.0, false); // confident disagreement
    }
    if pp_cal > 0.0 {
        return (pp_n, pp_cal, true);
    }
    if cr_cal > 0.0 {
        return (cr_n, cr_cal, true);
    }
    (0, 0.0, false)
}
