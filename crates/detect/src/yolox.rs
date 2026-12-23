//! YOLOX detector (port of yolox.go).

use anyhow::{Result, bail};
use hb_cv::{Interp, MatU8, Rect};
use hb_infer::Session;
use hb_jersey::Rectangle;
use hb_usererr::user_err;

/// COCO class ids used.
pub const CLASS_PERSON: i64 = 0;
pub const CLASS_BALL: i64 = 32; // sports ball

/// Box is one detection in frame pixels.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Box {
    pub class: i64,
    pub score: f64,
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
}

/// Detector wraps a YOLOX ONNX model (official exports: BGR, 0..255, no normalisation,
/// letterbox padding 114, output 1 x N x 85 with grid offsets still to be decoded).
pub struct Detector {
    /// identical sessions; tile i runs on session i % len, all at once
    sessions: Vec<std::boxed::Box<dyn Session>>,
    size: usize,
    pub model: String,
    grid: Vec<[f64; 3]>, // per output row: grid x, grid y, stride
}

impl Detector {
    /// NewDetector loads the model; size is the (square) network input.
    pub fn new(path: &str, size: usize, backend: &str) -> Result<Detector> {
        let path = hb_modeldir::resolve(path).to_string_lossy().into_owned();
        if std::fs::metadata(&path).is_err() {
            return Err(user_err!("Modell fehlt: {} (make models bzw. hb setup)", path));
        }
        let mut n = 0;
        for s in [8, 16, 32] {
            n += (size / s) * (size / s);
        }
        let spec = hb_infer::Spec {
            path: path.clone(),
            in_shape: vec![1, 3, size as i64, size as i64],
            out_shapes: vec![vec![1, n as i64, 85]],
            coreml_gpu: true,
            ..Default::default()
        };
        let sess = hb_infer::open(&spec, backend).map_err(|e| user_err!("Modell nicht ladbar: {:#}", e))?;
        // CoreML: a second, identical session. While one computes on the GPU, the other
        // copies its input in and decodes its output on the CPU; with one session the GPU
        // waited for that (Instruments, M2 Pro: GPU 81 % busy, the detector thread always
        // in the detector). Same configuration, so the same results. HB_DET_SESSIONS=1:
        // one session.
        let mut sessions = vec![sess];
        if sessions[0].backend() == hb_infer::COREML && std::env::var("HB_DET_SESSIONS").map_or(true, |v| v != "1") {
            sessions.push(hb_infer::open(&spec, hb_infer::COREML).map_err(|e| user_err!("Modell nicht ladbar: {:#}", e))?);
        }
        let mut grid = Vec::with_capacity(n);
        for s in [8usize, 16, 32] {
            let n = size / s;
            for y in 0..n {
                for x in 0..n {
                    grid.push([x as f64, y as f64, s as f64]);
                }
            }
        }
        Ok(Detector { sessions, size, model: path, grid })
    }

    /// Reload replaces the model (e.g. the larger one for the fast profile); without the
    /// file the current model stays.
    pub fn reload(&mut self, path: &str, size: usize, backend: &str) -> Result<()> {
        let path = hb_modeldir::resolve(path).to_string_lossy().into_owned();
        if std::fs::metadata(&path).is_err() {
            println!("Hinweis: {} fehlt, bleibe bei {}", path, self.model);
            return Ok(());
        }
        *self = Detector::new(&path, size, backend)?;
        Ok(())
    }

    /// Backend is the inference backend in use.
    pub fn backend(&self) -> &'static str {
        self.sessions[0].backend()
    }

    /// Detect runs the net on the tiles and merges the results with per-class NMS. Boxes
    /// cut by an inner tile border are dropped when another tile sees them whole (NMS keeps
    /// the higher score, which is usually the uncut box).
    ///
    /// `min_score` is (class, minimum score); Go iterates a map here (random class order,
    /// only visible for exact score ties between classes), Rust uses the given order.
    pub fn detect(&mut self, img: &MatU8, tiles: &[Rectangle], min_score: &[(i64, f64)]) -> Result<Vec<Box>> {
        // The tiles are scaled in parallel; the net already runs on the first while the
        // others are still being prepared.
        let prepared = prepare_tiles(self.size, img, tiles);
        self.detect_prepared(&prepared, tiles, img.cols() as i64, img.rows() as i64, min_score)
    }

    /// The net input size (side of the square blob).
    pub fn size(&self) -> usize {
        self.size
    }

    /// detect_prepared is `detect` with the tiles already prepared by `prepare_tiles`
    /// (same size, same tiles); w and h are the image size. Same result as `detect`.
    pub fn detect_prepared(
        &mut self,
        prepared: &[(Vec<f32>, f64)],
        tiles: &[Rectangle],
        w: i64,
        h: i64,
        min_score: &[(i64, f64)],
    ) -> Result<Vec<Box>> {
        let ns = self.sessions.len();
        let grid = &self.grid;
        // session k runs tiles k, k + ns, ...; all sessions at once
        let per_session: Vec<Result<Vec<Vec<Box>>>> = std::thread::scope(|sc| {
            let hs: Vec<_> = self
                .sessions
                .iter_mut()
                .enumerate()
                .map(|(k, sess)| {
                    sc.spawn(move || -> Result<Vec<Vec<Box>>> {
                        let mut out = Vec::new();
                        for ((blob, scale), t) in prepared.iter().zip(tiles).skip(k).step_by(ns) {
                            out.push(infer_tile(sess.as_mut(), grid, blob, *scale, t, min_score)?);
                        }
                        Ok(out)
                    })
                })
                .collect();
            hs.into_iter().map(|h| h.join().expect("session")).collect()
        });
        let mut per_session = per_session.into_iter().map(|r| r.map(|v| v.into_iter())).collect::<Result<Vec<_>>>()?;
        let per_tile = (0..tiles.len()).map(|i| per_session[i % ns].next().expect("tile")).collect();
        Ok(finish(per_tile, tiles, w, h, min_score))
    }
}


/// infer_tile runs the net (one session) on a tile prepared by [`prepare_tile`] and returns
/// boxes in img coordinates with score >= minScore for the given classes.
fn infer_tile(
    sess: &mut dyn Session,
    grid: &[[f64; 3]],
    blob: &[f32],
    scale: f64,
    roi: &Rectangle,
    min_score: &[(i64, f64)],
) -> Result<Vec<Box>> {
    sess.input().copy_from_slice(blob);
    sess.run()?;
    let data = sess.output(0);
    const STRIDE: usize = 85;
    if data.len() != grid.len() * STRIDE {
        bail!("unerwartete Modellausgabe: {} Werte, erwartet {}", data.len(), grid.len() * STRIDE);
    }
    let (rx, ry) = (roi.min_x as f64, roi.min_y as f64);
    let mut boxes = Vec::new();
    for (i, g) in grid.iter().enumerate() {
        let row = &data[i * STRIDE..(i + 1) * STRIDE];
        let obj = row[4] as f64;
        if obj < 0.01 {
            continue;
        }
        for &(cls, ms) in min_score {
            let sc = obj * row[5 + cls as usize] as f64;
            if sc < ms {
                continue;
            }
            let cx = (row[0] as f64 + g[0]) * g[2];
            let cy = (row[1] as f64 + g[1]) * g[2];
            let w = hb_stats::gomath::exp(row[2] as f64) * g[2];
            let h = hb_stats::gomath::exp(row[3] as f64) * g[2];
            boxes.push(Box {
                class: cls,
                score: sc,
                x1: rx + (cx - w / 2.0) / scale,
                y1: ry + (cy - h / 2.0) / scale,
                x2: rx + (cx + w / 2.0) / scale,
                y2: ry + (cy + h / 2.0) / scale,
            });
        }
    }
    Ok(boxes)
}

/// prepare_tiles scales the tiles of `img` to the net input (`size`), in parallel: the
/// blobs for `Detector::detect_prepared`. Lets a caller prepare the next frame while the
/// net still works on the current one.
pub fn prepare_tiles(size: usize, img: &MatU8, tiles: &[Rectangle]) -> Vec<(Vec<f32>, f64)> {
    std::thread::scope(|sc| {
        let hs: Vec<_> = tiles.iter().map(|t| sc.spawn(move || prepare_tile(size, img, t))).collect();
        hs.into_iter().map(|h| h.join().expect("tile")).collect()
    })
}

/// finish merges the boxes of the tiles: boxes cut by an inner tile border are dropped,
/// then NMS per class, sorted by score.
fn finish(per_tile: Vec<Vec<Box>>, tiles: &[Rectangle], w: i64, h: i64, min_score: &[(i64, f64)]) -> Vec<Box> {
    let mut all = Vec::new();
    let mut from = Vec::new();
    for (ti, bs) in per_tile.into_iter().enumerate() {
        from.extend(std::iter::repeat_n(ti, bs.len()));
        all.extend(bs);
    }
    let all = drop_cut_boxes(all, &from, tiles, w, h);
    let mut out = Vec::new();
    for &(cls, ms) in min_score {
        let mut rects = Vec::new();
        let mut scores = Vec::new();
        let mut idx = Vec::new();
        for (i, b) in all.iter().enumerate() {
            if b.class != cls {
                continue;
            }
            rects.push(Rect::from_corners(b.x1 as i64 as i32, b.y1 as i64 as i32, b.x2 as i64 as i32, b.y2 as i64 as i32));
            scores.push(b.score as f32);
            idx.push(i);
        }
        if rects.is_empty() {
            continue;
        }
        for k in hb_cv::nms_boxes(&rects, &scores, ms as f32, 0.5) {
            out.push(all[idx[k]]);
        }
    }
    hb_gocompat::sort::slice(&mut out, |a, b| a.score > b.score);
    out
}

/// prepare_tile scales one square region of `img` to the net input (`size`, padded with
/// grey 114) and returns the input blob and the scale.
fn prepare_tile(size: usize, img: &MatU8, roi: &Rectangle) -> (Vec<f32>, f64) {
    let tile = img.roi(roi.min_x as usize, roi.min_y as usize, roi.dx() as usize, roi.dy() as usize);
    let scale = size as f64 / roi.dx().max(roi.dy()) as f64;
    let nw = (roi.dx() as f64 * scale).round() as usize;
    let nh = (roi.dy() as f64 * scale).round() as usize;
    let resized = hb_cv::resize(&tile, nw, nh, Interp::Linear);
    let mut padded = MatU8::filled(size, size, 3, [114.0, 114.0, 114.0, 0.0]);
    padded.paste(&resized, 0, 0);
    (hb_cv::blob_from_image(&padded, 1.0, (size, size), [0.0; 4], false), scale)
}

/// Pixels from an inner tile border within which a box counts as cut by it.
const CUT_PX: f64 = 3.0;
/// A cut box is dropped when another tile's box covers this share of it.
const CUT_COVER: f64 = 0.6;

/// drop_cut_boxes removes person boxes cut by an inner border of their tile (a border
/// that is not the image border) when a larger box from another tile covers most of
/// them: overlapping tile rows see a far player whole in the upper and only up to the
/// hips in the lower tile, and the two boxes overlap too little for the NMS.
fn drop_cut_boxes(all: Vec<Box>, from: &[usize], tiles: &[Rectangle], w: i64, h: i64) -> Vec<Box> {
    let cut = |b: &Box, t: &Rectangle| -> bool {
        (t.min_y > 0 && b.y1 - t.min_y as f64 <= CUT_PX)
            || (t.max_y < h && t.max_y as f64 - b.y2 <= CUT_PX)
            || (t.min_x > 0 && b.x1 - t.min_x as f64 <= CUT_PX)
            || (t.max_x < w && t.max_x as f64 - b.x2 <= CUT_PX)
    };
    let area = |b: &Box| (b.x2 - b.x1).max(0.0) * (b.y2 - b.y1).max(0.0);
    let keep: Vec<bool> = all
        .iter()
        .enumerate()
        .map(|(i, b)| {
            if b.class != CLASS_PERSON || !cut(b, &tiles[from[i]]) {
                return true;
            }
            let a = area(b);
            !all.iter().enumerate().any(|(j, c)| {
                if j == i || from[j] == from[i] || c.class != CLASS_PERSON || area(c) <= a {
                    return false;
                }
                let iw = (b.x2.min(c.x2) - b.x1.max(c.x1)).max(0.0);
                let ih = (b.y2.min(c.y2) - b.y1.max(c.y1)).max(0.0);
                a > 0.0 && iw * ih / a >= CUT_COVER
            })
        })
        .collect();
    all.into_iter().zip(keep).filter(|(_, k)| *k).map(|(b, _)| b).collect()
}

/// Tiles covers the rows [top, h) of a w x h image with square tiles of side `side`
/// (or less), overlapping horizontally.
pub fn tiles(w: i64, h: i64, top: i64, side: i64) -> Vec<Rectangle> {
    let side = side.min(h - top).min(w);
    let mut n = ((w - side) as f64 / side as f64 * 1.15).ceil() as i64 + 1;
    if w <= side {
        n = 1;
    }
    let mut out = Vec::new();
    for i in 0..n {
        let mut x = 0;
        if n > 1 {
            x = (i as f64 * (w - side) as f64 / (n - 1) as f64).round() as i64;
        }
        let y = h - side;
        out.push(Rectangle::new(x, y, x + side, y + side));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn person(x1: f64, y1: f64, x2: f64, y2: f64) -> Box {
        Box { class: CLASS_PERSON, score: 0.8, x1, y1, x2, y2 }
    }

    #[test]
    fn cut_box_dropped_when_other_tile_sees_it_whole() {
        // Lower row from y 376, upper row from y 0.
        let tiles = [Rectangle::new(0, 376, 704, 1080), Rectangle::new(0, 0, 704, 704)];
        let legs = person(100.0, 377.0, 140.0, 450.0); // lower tile: cut at its top
        let whole = person(98.0, 330.0, 142.0, 452.0); // upper tile: the whole player
        let alone = person(400.0, 377.5, 430.0, 420.0); // cut, nobody covers it
        let near = person(300.0, 600.0, 400.0, 900.0); // inside the lower tile
        let all = vec![legs, whole, alone, near];
        let from = [0, 1, 0, 0];
        let kept = drop_cut_boxes(all, &from, &tiles, 1920, 1080);
        assert_eq!(kept, vec![whole, alone, near]);
    }
}
