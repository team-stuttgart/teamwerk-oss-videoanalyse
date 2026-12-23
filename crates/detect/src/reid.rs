//! Re-ID embeddings (port of reid.go).

use std::time::{Duration, Instant};

use anyhow::Result;
use hb_cv::{Interp, MatU8};
use hb_infer::Session;
use hb_jersey::Rectangle;
use hb_usererr::user_err;

/// ReID computes appearance embeddings (OSNet, 256x128 RGB, ImageNet normalisation,
/// fixed batch of 16) that tell players in the same shirt apart.
pub struct ReID {
    sess: Box<dyn Session>,
    /// inference time (for the timing report)
    pub spent: Duration,
    /// embeddings computed
    pub n: i64,
}

const REID_W: usize = 128;
const REID_H: usize = 256;
const REID_BATCH: usize = 16;
const REID_MEAN: [f32; 3] = [0.485, 0.456, 0.406];
const REID_STD: [f32; 3] = [0.229, 0.224, 0.225];

impl ReID {
    /// NewReID loads the model.
    pub fn new(path: &str, backend: &str) -> Result<ReID> {
        let spec = hb_infer::Spec {
            path: path.to_string(),
            in_shape: vec![REID_BATCH as i64, 3, REID_H as i64, REID_W as i64],
            out_shapes: vec![vec![REID_BATCH as i64, 512]],
            ..Default::default()
        };
        let sess = hb_infer::open(&spec, backend).map_err(|e| user_err!("Re-ID-Modell nicht ladbar: {:#}", e))?;
        Ok(ReID { sess, spent: Duration::ZERO, n: 0 })
    }

    /// Embed returns one L2-normalised embedding per box of a BGR frame.
    pub fn embed(&mut self, img: &MatU8, boxes: &[Rectangle]) -> Vec<Option<Vec<f32>>> {
        let mut out = vec![None; boxes.len()];
        let bounds = Rectangle::new(0, 0, img.cols() as i64, img.rows() as i64);
        let plane = REID_H * REID_W;
        let mut start = 0;
        while start < boxes.len() {
            let end = (start + REID_BATCH).min(boxes.len());
            {
                // Slots of empty boxes keep the previous input (as in Go).
                let input = self.sess.input();
                for k in start..end {
                    let b = boxes[k].intersect(&bounds);
                    if b.empty() {
                        continue;
                    }
                    let reg = img.roi(b.min_x as usize, b.min_y as usize, b.dx() as usize, b.dy() as usize);
                    let small = hb_cv::resize(&reg, REID_W, REID_H, Interp::Linear);
                    let rgb = hb_cv::bgr2rgb(&small);
                    let pix = rgb.data();
                    let off = (k - start) * 3 * plane;
                    for y in 0..REID_H {
                        for x in 0..REID_W {
                            let p = (y * REID_W + x) * 3;
                            for c in 0..3 {
                                input[off + c * plane + y * REID_W + x] =
                                    (pix[p + c] as f32 / 255.0 - REID_MEAN[c]) / REID_STD[c];
                            }
                        }
                    }
                }
            }
            let t = Instant::now();
            if self.sess.run().is_err() {
                start += REID_BATCH;
                continue;
            }
            self.spent += t.elapsed();
            let o = self.sess.output(0);
            for k in start..end {
                let mut v = o[(k - start) * 512..(k - start + 1) * 512].to_vec();
                let mut n = 0f64;
                for &x in &v {
                    n = (x as f64).mul_add(x as f64, n); // Go fuses on arm64
                }
                n = n.sqrt();
                if n > 0.0 {
                    for x in v.iter_mut() {
                        *x /= n as f32;
                    }
                }
                out[k] = Some(v);
                self.n += 1;
            }
            start += REID_BATCH;
        }
        out
    }
}
