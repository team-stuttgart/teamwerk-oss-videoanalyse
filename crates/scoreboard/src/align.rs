//! Aligning rectified boards. The board is rectified from the camera pose of each frame;
//! the pose is good to a few pixels, which on the board is a third of a digit: fixed digit
//! cells then miss the digits in many frames. Each rectified board is shifted onto the
//! board of the reference frame (normalized cross-correlation of the brightness, coarse at
//! one pixel per reference pixel, then finer).

use hb_cv::MatU8;

use crate::SCALE;

/// Brightness (max of B, G, R) averaged over f×f blocks.
fn small(m: &MatU8, f: usize) -> (Vec<f32>, usize, usize) {
    let (w, h, ch) = (m.cols() / f, m.rows() / f, m.channels());
    let d = m.data();
    let mut out = vec![0f32; w * h];
    for by in 0..h {
        for bx in 0..w {
            let mut s = 0u32;
            for y in by * f..by * f + f {
                let row = &d[(y * m.cols() + bx * f) * ch..(y * m.cols() + bx * f + f) * ch];
                for p in row.chunks_exact(ch) {
                    s += p[0].max(p[1]).max(p[2]) as u32;
                }
            }
            out[by * w + bx] = s as f32 / (f * f) as f32;
        }
    }
    (out, w, h)
}

/// Normalized cross-correlation of t and a shifted by (dx, dy): a(x+dx, y+dy) against
/// t(x, y) over their overlap.
fn ncc(t: &[f32], a: &[f32], w: usize, h: usize, dx: i64, dy: i64) -> f32 {
    let (x0, x1) = (0.max(-dx) as usize, (w as i64).min(w as i64 - dx) as usize);
    let (y0, y1) = (0.max(-dy) as usize, (h as i64).min(h as i64 - dy) as usize);
    if x1 <= x0 + 4 || y1 <= y0 + 4 {
        return f32::NEG_INFINITY;
    }
    let n = ((x1 - x0) * (y1 - y0)) as f32;
    let (mut st, mut sa, mut stt, mut saa, mut sta) = (0f32, 0f32, 0f32, 0f32, 0f32);
    for y in y0..y1 {
        let ya = (y as i64 + dy) as usize;
        for x in x0..x1 {
            let xa = (x as i64 + dx) as usize;
            let (p, q) = (t[y * w + x], a[ya * w + xa]);
            st += p;
            sa += q;
            stt += p * p;
            saa += q * q;
            sta += p * q;
        }
    }
    let cov = sta - st * sa / n;
    let var = ((stt - st * st / n) * (saa - sa * sa / n)).max(1e-6);
    cov / var.sqrt()
}

/// The shift in [-rx, rx] × [-ry, ry] around (cx, cy) with the best correlation.
fn best(t: &[f32], a: &[f32], w: usize, h: usize, c: (i64, i64), rx: i64, ry: i64) -> (i64, i64) {
    let mut b = (c, f32::NEG_INFINITY);
    for dy in c.1 - ry..=c.1 + ry {
        for dx in c.0 - rx..=c.0 + rx {
            let v = ncc(t, a, w, h, dx, dy);
            if v > b.1 {
                b = ((dx, dy), v);
            }
        }
    }
    b.0
}

/// The reference board to align to.
pub struct Template {
    coarse: (Vec<f32>, usize, usize),
    fine: (Vec<f32>, usize, usize),
    cols: usize,
    rows: usize,
}

/// Coarse: one pixel per reference pixel; fine: three per reference pixel.
const COARSE: usize = SCALE as usize;
const FINE: usize = SCALE as usize / 3;

impl Template {
    pub fn new(reference: &MatU8) -> Template {
        Template {
            coarse: small(reference, COARSE),
            fine: small(reference, FINE),
            cols: reference.cols(),
            rows: reference.rows(),
        }
    }

    /// The shift (pixels of the rectified board) that puts `rect` onto the reference:
    /// rect(x + dx, y + dy) shows what the reference shows at (x, y). Searches up to a
    /// sixth of the board width and a fifth of its height.
    pub fn shift(&self, rect: &MatU8) -> (i64, i64) {
        if rect.cols() != self.cols || rect.rows() != self.rows {
            return (0, 0);
        }
        let (t, w, h) = (&self.coarse.0, self.coarse.1, self.coarse.2);
        let (a, ..) = small(rect, COARSE);
        let c = best(t, &a, w, h, (0, 0), (w / 6).max(1) as i64, (h / 5).max(1) as i64);
        let k = (COARSE / FINE) as i64;
        let (t, w, h) = (&self.fine.0, self.fine.1, self.fine.2);
        let (a, ..) = small(rect, FINE);
        let f = best(t, &a, w, h, (c.0 * k, c.1 * k), k, k);
        (f.0 * FINE as i64, f.1 * FINE as i64)
    }
}

/// `rect` shifted by (dx, dy): out(x, y) = rect(x + dx, y + dy), black outside.
pub fn shifted(rect: &MatU8, dx: i64, dy: i64) -> MatU8 {
    if dx == 0 && dy == 0 {
        return rect.clone();
    }
    let (w, h, ch) = (rect.cols(), rect.rows(), rect.channels());
    let mut out = MatU8::new(h, w, ch);
    let src = rect.data();
    let dst = out.data_mut();
    for y in 0..h {
        let ys = y as i64 + dy;
        if ys < 0 || ys >= h as i64 {
            continue;
        }
        for x in 0..w {
            let xs = x as i64 + dx;
            if xs < 0 || xs >= w as i64 {
                continue;
            }
            let (o, i) = ((y * w + x) * ch, (ys as usize * w + xs as usize) * ch);
            dst[o..o + ch].copy_from_slice(&src[i..i + ch]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A board of 96×48 with a few bright blocks, shifted by (sx, sy).
    fn board(sx: i64, sy: i64) -> MatU8 {
        let (w, h) = (96usize, 48usize);
        let mut m = MatU8::new(h, w, 3);
        let blocks = [[20, 10, 30, 30], [34, 10, 44, 30], [60, 30, 80, 40], [50, 12, 56, 18]];
        let d = m.data_mut();
        for b in blocks {
            for y in b[1]..b[3] {
                for x in b[0]..b[2] {
                    let (xs, ys) = (x as i64 + sx, y as i64 + sy);
                    if (0..w as i64).contains(&xs) && (0..h as i64).contains(&ys) {
                        let o = (ys as usize * w + xs as usize) * 3;
                        d[o..o + 3].copy_from_slice(&[40, 200, 250]);
                    }
                }
            }
        }
        m
    }

    #[test]
    fn finds_the_shift() {
        let t = Template::new(&board(0, 0));
        assert_eq!(t.shift(&board(0, 0)), (0, 0));
        assert_eq!(t.shift(&board(8, -4)), (8, -4));
        assert_eq!(t.shift(&board(-12, 6)), (-12, 6));
        // shifting back gives the reference
        let back = shifted(&board(-12, 6), -12, 6);
        assert_eq!(back.data(), board(0, 0).data());
    }
}
