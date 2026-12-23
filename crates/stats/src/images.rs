use std::collections::HashMap;
use std::path::Path;

use anyhow::Result;

use hb_court as court;
use hb_tracks::{Row, Set};

use crate::gomath;
use crate::{Pass, PlayerKey, key_of};

// Court drawing: 20 px per metre plus a 1 m border.
const PX_PER_M: f64 = 20.0;
const BORDER: f64 = 1.0;

/// One RGBA pixel (image/color.RGBA).
pub type Rgba = [u8; 4];

/// An RGBA image (image.RGBA with origin 0, 0).
#[derive(Debug, Clone, PartialEq)]
pub struct Image {
    pub width: i64,
    pub height: i64,
    /// 4 bytes per pixel, row by row
    pub pix: Vec<u8>,
}

impl Image {
    pub fn new(width: i64, height: i64) -> Image {
        Image { width, height, pix: vec![0; (width * height * 4) as usize] }
    }
    pub fn at(&self, x: i64, y: i64) -> Rgba {
        let i = ((y * self.width + x) * 4) as usize;
        [self.pix[i], self.pix[i + 1], self.pix[i + 2], self.pix[i + 3]]
    }
    pub fn set(&mut self, x: i64, y: i64, c: Rgba) {
        let i = ((y * self.width + x) * 4) as usize;
        self.pix[i..i + 4].copy_from_slice(&c);
    }
}

fn court_size() -> (i64, i64) {
    (((court::LENGTH + 2.0 * BORDER) * PX_PER_M) as i64, ((court::WIDTH + 2.0 * BORDER) * PX_PER_M) as i64)
}

/// toPx maps court metres to image pixels (y up = far side at the top).
pub(crate) fn to_px(x: f64, y: f64) -> (i64, i64) {
    (((x + court::HALF_X + BORDER) * PX_PER_M) as i64, ((court::HALF_Y - y + BORDER) * PX_PER_M) as i64)
}

pub(crate) fn set_px(img: &mut Image, x: i64, y: i64, c: Rgba) {
    if x >= 0 && y >= 0 && x < img.width && y < img.height {
        img.set(x, y, c);
    }
}

fn line(img: &mut Image, x0: f64, y0: f64, x1: f64, y1: f64, c: Rgba, w: i64) {
    let n = (gomath::max((x1 - x0).abs(), (y1 - y0).abs()) * PX_PER_M) as i64 + 1;
    for i in 0..=n {
        let t = i as f64 / n as f64;
        // Go fuses x0+t*(x1-x0) (FMADD).
        let (px, py) = to_px(t.mul_add(x1 - x0, x0), t.mul_add(y1 - y0, y0));
        for dx in -w / 2..=w / 2 {
            for dy in -w / 2..=w / 2 {
                set_px(img, px + dx, py + dy, c);
            }
        }
    }
}

/// drawCourt draws the court lines (2D polylines of the court model at z = 0).
pub(crate) fn draw_court(img: &mut Image) {
    let white = [255, 255, 255, 255];
    for g in court::lines() {
        for pl in &g.lines {
            for i in 1..pl.len() {
                let (a, b) = (pl[i - 1], pl[i]);
                if a[2] > 0.01 || b[2] > 0.01 {
                    continue;
                }
                line(img, a[0], a[1], b[0], b[1], white, 1);
            }
        }
    }
}

pub(crate) fn new_court_image() -> Image {
    let (w, h) = court_size();
    let mut img = Image::new(w, h);
    let bg = [60, 90, 140, 255];
    for p in img.pix.chunks_exact_mut(4) {
        p.copy_from_slice(&bg);
    }
    img
}

pub(crate) fn save_png(path: impl AsRef<Path>, img: &Image) -> Result<()> {
    let b = crate::gopng::encode(img);
    std::fs::write(path.as_ref(), b).map_err(|e| anyhow::anyhow!("open {}: {}", path.as_ref().display(), go_io_msg(&e)))
}

fn go_io_msg(e: &std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::NotFound => "no such file or directory".into(),
        std::io::ErrorKind::PermissionDenied => "permission denied".into(),
        _ => e.to_string(),
    }
}

/// Heatmap draws the time density of the rows accepted by keep (Gaussian, 1 m),
/// normalised to the maximum, as a colour map over the court.
pub fn heatmap(path: impl AsRef<Path>, ts: &Set, keep: impl Fn(&Row) -> bool) -> Result<()> {
    let (w, h) = court_size();
    let mut grid = vec![0.0f64; (w * h) as usize];
    const SIG: f64 = 1.0 * PX_PER_M;
    let rad = (3.0 * SIG) as i64;
    let kw = 2 * rad + 1;
    let mut kernel = vec![0.0f64; (kw * kw) as usize];
    for dy in -rad..=rad {
        for dx in -rad..=rad {
            kernel[((dy + rad) * kw + dx + rad) as usize] = gomath::exp(-((dx * dx + dy * dy) as f64) / (2.0 * SIG * SIG));
        }
    }
    for (i, r) in ts.rows.iter().enumerate() {
        if i % 3 != 0 || !keep(r) {
            // every 3rd row is plenty
            continue;
        }
        let (cx, cy) = to_px(r.xs, r.ys);
        for dy in -rad..=rad {
            for dx in -rad..=rad {
                let (x, y) = (cx + dx, cy + dy);
                if x >= 0 && y >= 0 && x < w && y < h {
                    grid[(y * w + x) as usize] += kernel[((dy + rad) * kw + dx + rad) as usize];
                }
            }
        }
    }
    let mut img = new_court_image();
    let mut mx = 0.0;
    for &v in &grid {
        mx = gomath::max(mx, v);
    }
    if mx > 0.0 {
        for y in 0..h {
            for x in 0..w {
                let v = grid[(y * w + x) as usize] / mx;
                if v < 0.02 {
                    continue;
                }
                let c = heat_color(v);
                let bg = img.at(x, y);
                let a = gomath::min(1.0, v * 1.5);
                img.set(x, y, [blend(bg[0], c[0], a), blend(bg[1], c[1], a), blend(bg[2], c[2], a), 255]);
            }
        }
    }
    draw_court(&mut img);
    save_png(path, &img)
}

/// Go: uint8(float64(a)*(1-t) + float64(b)*t), with a*(1-t) fused (FMADD).
fn blend(a: u8, b: u8, t: f64) -> u8 {
    (a as f64).mul_add(1.0 - t, b as f64 * t) as u8
}

/// heatColor: blue -> green -> yellow -> red.
fn heat_color(v: f64) -> Rgba {
    const STOPS: [Rgba; 4] = [[0, 80, 255, 255], [0, 200, 120, 255], [255, 230, 0, 255], [230, 30, 30, 255]];
    let vc = gomath::max(0.0, gomath::min(1.0, v));
    let v = vc * (STOPS.len() - 1) as f64;
    let i = gomath::min(v, (STOPS.len() - 2) as f64) as usize;
    // Go fuses vc*3 - float64(i) (FNMSUB).
    let t = vc.mul_add((STOPS.len() - 1) as f64, -(i as f64));
    let (a, b) = (STOPS[i], STOPS[i + 1]);
    [blend(a[0], b[0], t), blend(a[1], b[1], t), blend(a[2], b[2], t), 255]
}

/// PassNetwork draws mean positions of the players of one team and lines between
/// passers, width by number of passes.
pub fn pass_network(path: impl AsRef<Path>, ts: &Set, team: &str, passes: &[Pass]) -> Result<()> {
    let mut img = new_court_image();
    draw_court(&mut img);
    let mut pos: HashMap<PlayerKey, [f64; 3]> = HashMap::new();
    let mut order: Vec<PlayerKey> = Vec::new();
    for id in ts.tracks() {
        let idx = ts.of_idx(id);
        let r0 = &ts.rows[idx[0]];
        let k = key_of(&r0.role, r0.number, id);
        if k.team != team {
            continue;
        }
        if !pos.contains_key(&k) {
            order.push(k.clone());
        }
        let p = pos.entry(k).or_insert([0.0; 3]);
        for &i in idx {
            let r = &ts.rows[i];
            p[0] += r.xs;
            p[1] += r.ys;
            p[2] += 1.0;
        }
    }
    // Go iterates maps here; every line and dot has one colour, so the order does not
    // change the picture.
    let mut cnt: Vec<((PlayerKey, PlayerKey), i64)> = Vec::new();
    for p in passes {
        if p.from.team == team {
            let k = (p.from.clone(), p.to.clone());
            match cnt.iter_mut().find(|e| e.0 == k) {
                Some(e) => e.1 += 1,
                None => cnt.push((k, 1)),
            }
        }
    }
    let yellow = [255, 220, 0, 255];
    for ((ka, kb), n) in &cnt {
        let a = pos.get(ka).copied().unwrap_or([0.0; 3]);
        let b = pos.get(kb).copied().unwrap_or([0.0; 3]);
        if a[2] == 0.0 || b[2] == 0.0 {
            continue;
        }
        line(&mut img, a[0] / a[2], a[1] / a[2], b[0] / b[2], b[1] / b[2], yellow, 1 + 2 * n);
    }
    let red = [230, 40, 40, 255];
    for k in &order {
        let p = pos[k];
        if p[2] < 30.0 {
            continue;
        }
        let (cx, cy) = to_px(p[0] / p[2], p[1] / p[2]);
        for dy in -6..=6i64 {
            for dx in -6..=6i64 {
                if dx * dx + dy * dy <= 36 {
                    set_px(&mut img, cx + dx, cy + dy, red);
                }
            }
        }
    }
    save_png(path, &img)
}
