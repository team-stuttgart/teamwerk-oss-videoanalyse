//! `getPerspectiveTransform` and `warpPerspective` (INTER_LINEAR, BORDER_CONSTANT).

use crate::mat::MatU8;
use crate::remap::{INTER_BITS, INTER_TAB_SIZE, sample_fixed};
use crate::sat;

/// `cv::getPerspectiveTransform(src, dst)` for 4 point pairs (float points as gocv's
/// `Point2fVector`): solves the 8x8 system with OpenCV's LU decomposition (partial
/// pivoting). Returns the row-major 3x3 matrix with m[8] = 1.
pub fn get_perspective_transform(src: &[[f32; 2]; 4], dst: &[[f32; 2]; 4]) -> [f64; 9] {
    let mut a = [[0f64; 8]; 8];
    let mut b = [0f64; 8];
    for i in 0..4 {
        let (sx, sy) = (src[i][0], src[i][1]);
        let (dx, dy) = (dst[i][0], dst[i][1]);
        a[i][0] = sx as f64;
        a[i + 4][3] = sx as f64;
        a[i][1] = sy as f64;
        a[i + 4][4] = sy as f64;
        a[i][2] = 1.0;
        a[i + 4][5] = 1.0;
        // products are computed in float (Point2f) before widening
        a[i][6] = (-sx * dx) as f64;
        a[i][7] = (-sy * dx) as f64;
        a[i + 4][6] = (-sx * dy) as f64;
        a[i + 4][7] = (-sy * dy) as f64;
        b[i] = dx as f64;
        b[i + 4] = dy as f64;
    }
    let ok = lu_solve(&mut a, &mut b);
    assert!(ok, "getPerspectiveTransform: singular system");
    // (OpenCV falls back to an SVD solution when the residual is large; hb's quads are
    // well conditioned.)
    [b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7], 1.0]
}

/// OpenCV `LUImpl<double>` with eps = DBL_EPSILON * 100 (contracted multiply-adds).
fn lu_solve(a: &mut [[f64; 8]; 8], b: &mut [f64; 8]) -> bool {
    let m = 8;
    let eps = f64::EPSILON * 100.0;
    for i in 0..m {
        let mut k = i;
        for j in i + 1..m {
            if a[j][i].abs() > a[k][i].abs() {
                k = j;
            }
        }
        if a[k][i].abs() < eps {
            return false;
        }
        if k != i {
            for j in i..m {
                let t = a[i][j];
                a[i][j] = a[k][j];
                a[k][j] = t;
            }
            b.swap(i, k);
        }
        let d = -1.0 / a[i][i];
        for j in i + 1..m {
            let alpha = a[j][i] * d;
            for k in i + 1..m {
                a[j][k] = alpha.mul_add(a[i][k], a[j][k]);
            }
            b[j] = alpha.mul_add(b[i], b[j]);
        }
    }
    for i in (0..m).rev() {
        let mut s = b[i];
        for k in i + 1..m {
            s = (-a[i][k]).mul_add(b[k], s);
        }
        b[i] = s / a[i][i];
    }
    true
}

/// `cv::invert` of a 3x3 double matrix (DECOMP_LU: explicit cofactor formula).
pub fn invert3(m: &[f64; 9]) -> Option<[f64; 9]> {
    let s = |y: usize, x: usize| m[y * 3 + x];
    // a*b - c*d contracted to fma(a, b, -(c*d))
    let dm = |a: f64, b: f64, c: f64, d: f64| a.mul_add(b, -(c * d));
    let det = {
        // ((m00*A) - (m01*B)) + (m02*C): fma(m02, C, fma(m00, A, -(m01*B)))
        let a = dm(s(1, 1), s(2, 2), s(1, 2), s(2, 1));
        let b = dm(s(1, 0), s(2, 2), s(1, 2), s(2, 0));
        let c = dm(s(1, 0), s(2, 1), s(1, 1), s(2, 0));
        let t = s(0, 0).mul_add(a, -(s(0, 1) * b));
        s(0, 2).mul_add(c, t)
    };
    if det == 0.0 {
        return None;
    }
    let d = 1.0 / det;
    Some([
        dm(s(1, 1), s(2, 2), s(1, 2), s(2, 1)) * d,
        dm(s(0, 2), s(2, 1), s(0, 1), s(2, 2)) * d,
        dm(s(0, 1), s(1, 2), s(0, 2), s(1, 1)) * d,
        dm(s(1, 2), s(2, 0), s(1, 0), s(2, 2)) * d,
        dm(s(0, 0), s(2, 2), s(0, 2), s(2, 0)) * d,
        dm(s(0, 2), s(1, 0), s(0, 0), s(1, 2)) * d,
        dm(s(1, 0), s(2, 1), s(1, 1), s(2, 0)) * d,
        dm(s(0, 1), s(2, 0), s(0, 0), s(2, 1)) * d,
        dm(s(0, 0), s(1, 1), s(0, 1), s(1, 0)) * d,
    ])
}

/// `cv::warpPerspective(src, dst, M, Size(w, h))` with the defaults gocv uses
/// (INTER_LINEAR, BORDER_CONSTANT, border 0, M maps source to destination). For images
/// with 2+ channels (hb: BGR) this is OpenCV's generic path; KleidiCV would take over for
/// 1-channel images (not implemented here).
pub fn warp_perspective(src: &MatU8, m: &[f64; 9], w: usize, h: usize) -> MatU8 {
    assert!(
        src.channels() != 1,
        "warp_perspective: 1-channel images take KleidiCV's path (not ported)"
    );
    let mi = invert3(m).unwrap_or([0.0; 9]);
    let cn = src.channels();
    let cval = vec![0u8; cn];
    let mut out = MatU8::new(h, w, cn);
    // block layout of WarpPerspectiveInvoker (X0 is evaluated at each block start)
    let bh0 = 16.min(h);
    let bw0 = (1024 / bh0).min(w);
    let bh0 = (1024 / bw0).min(h);
    let _ = bh0;
    for y in 0..h {
        let mut x = 0;
        while x < w {
            let bw = bw0.min(w - x);
            let (xf, yf) = (x as f64, y as f64);
            let x0 = mi[0].mul_add(xf, mi[1] * yf) + mi[2];
            let y0 = mi[3].mul_add(xf, mi[4] * yf) + mi[5];
            let w0 = mi[6].mul_add(xf, mi[7] * yf) + mi[8];
            for x1 in 0..bw {
                let x1f = x1 as f64;
                let ww = mi[6].mul_add(x1f, w0);
                let ww = if ww != 0.0 {
                    INTER_TAB_SIZE as f64 / ww
                } else {
                    0.0
                };
                let fx = (mi[0].mul_add(x1f, x0) * ww).clamp(i32::MIN as f64, i32::MAX as f64);
                let fy = (mi[3].mul_add(x1f, y0) * ww).clamp(i32::MIN as f64, i32::MAX as f64);
                let xi = sat::round_f64(fx);
                let yi = sat::round_f64(fy);
                let sx = sat::i16_from_i32(xi >> INTER_BITS) as i32;
                let sy = sat::i16_from_i32(yi >> INTER_BITS) as i32;
                let a = ((yi & (INTER_TAB_SIZE - 1)) * INTER_TAB_SIZE + (xi & (INTER_TAB_SIZE - 1)))
                    as usize;
                let i = y * w + x + x1;
                sample_fixed(
                    src,
                    sx,
                    sy,
                    a,
                    &cval,
                    &mut out.data_mut()[i * cn..(i + 1) * cn],
                );
            }
            x += bw0;
        }
    }
    out
}
