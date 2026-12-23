//! Drawing functions of OpenCV 4.13 `imgproc/src/drawing.cpp` for 8-bit images:
//! `line`, `rectangle`, `circle`, `ellipse`, `polylines`, `drawMarker`, `putText` and
//! `getTextSize` (FONT_HERSHEY_SIMPLEX).
//!
//! This is a line-by-line port of the integer rasterisers (Bresenham `Line`, fixed point
//! `Line2`, antialiased `LineAA`, `FillConvexPoly`, `FillEdgeCollection`, `Circle`,
//! `EllipseEx`, `ThickLine`, `PolyLine`), so the output is pixel-identical. Coordinates
//! use OpenCV's 16-bit fixed point (`XY_SHIFT`).
//!
//! Colours are given as a raw pixel `[b, g, r, a]` (`scalarToRawData` of an 8-bit image
//! just rounds and saturates the scalar; hb's colours are already bytes); only the first
//! `channels` entries are used.

// Shifts and masks are written as in drawing.cpp.
#![allow(clippy::precedence)]

use crate::hershey;
use crate::mat::MatU8;
use crate::sat::round_f64;

const XY_SHIFT: i64 = 16;
const XY_ONE: i64 = 1 << XY_SHIFT;

/// `cv::LINE_4`.
pub const LINE_4: i32 = 4;
/// `cv::LINE_8`.
pub const LINE_8: i32 = 8;
/// `cv::LINE_AA`.
pub const LINE_AA: i32 = 16;

/// `cv::MARKER_CROSS`.
pub const MARKER_CROSS: i32 = 0;
/// `cv::MARKER_TILTED_CROSS`.
pub const MARKER_TILTED_CROSS: i32 = 1;
/// `cv::MARKER_STAR`.
pub const MARKER_STAR: i32 = 2;
/// `cv::MARKER_DIAMOND`.
pub const MARKER_DIAMOND: i32 = 3;
/// `cv::MARKER_SQUARE`.
pub const MARKER_SQUARE: i32 = 4;
/// `cv::MARKER_TRIANGLE_UP`.
pub const MARKER_TRIANGLE_UP: i32 = 5;
/// `cv::MARKER_TRIANGLE_DOWN`.
pub const MARKER_TRIANGLE_DOWN: i32 = 6;

type P = [i64; 2];

struct Canvas<'a> {
    img: &'a mut MatU8,
    color: [u8; 4],
    w: i64,
    h: i64,
    cn: usize,
}

impl<'a> Canvas<'a> {
    fn new(img: &'a mut MatU8, color: [u8; 4]) -> Self {
        let (w, h, cn) = (img.cols() as i64, img.rows() as i64, img.channels());
        assert!(cn <= 4, "drawing: at most 4 channels");
        Canvas {
            img,
            color,
            w,
            h,
            cn,
        }
    }

    /// Sets one pixel (caller guarantees it is inside).
    #[inline]
    fn put(&mut self, x: i64, y: i64) {
        let cn = self.cn;
        let o = (y as usize * self.w as usize + x as usize) * cn;
        self.img.data_mut()[o..o + cn].copy_from_slice(&self.color[..cn]);
    }

    /// `ICV_HLINE`: fills `xl..=xr` of row `y`.
    #[inline]
    fn hline(&mut self, y: i64, xl: i64, xr: i64) {
        if xr < xl {
            return;
        }
        let cn = self.cn;
        let row = y as usize * self.w as usize * cn;
        let d = self.img.data_mut();
        for x in xl..=xr {
            let o = row + x as usize * cn;
            d[o..o + cn].copy_from_slice(&self.color[..cn]);
        }
    }

    /// Antialiased blend of one pixel with weight `a` (`ICV_PUT_POINT` of `LineAA`).
    #[inline]
    fn blend(&mut self, x: i64, y: i64, a: i32) {
        let cn = self.cn;
        let o = (y as usize * self.w as usize + x as usize) * cn;
        let d = self.img.data_mut();
        for c in 0..cn {
            let cc = self.color[c] as i32;
            let mut v = d[o + c] as i32;
            v += ((cc - v) * a + 127) >> 8;
            v += ((cc - v) * a + 127) >> 8;
            d[o + c] = v as u8;
        }
    }
}

/// `clipLine(Size2l, Point2l&, Point2l&)`.
fn clip_line(w: i64, h: i64, pt1: &mut P, pt2: &mut P) -> bool {
    let right = w - 1;
    let bottom = h - 1;
    if w <= 0 || h <= 0 {
        return false;
    }
    let [mut x1, mut y1] = *pt1;
    let [mut x2, mut y2] = *pt2;
    let code = |x: i64, y: i64| -> i32 {
        (x < 0) as i32 + (x > right) as i32 * 2 + (y < 0) as i32 * 4 + (y > bottom) as i32 * 8
    };
    let mut c1 = code(x1, y1);
    let mut c2 = code(x2, y2);
    if (c1 & c2) == 0 && (c1 | c2) != 0 {
        if c1 & 12 != 0 {
            let a = if c1 < 8 { 0 } else { bottom };
            x1 += ((a - y1) as f64 * (x2 - x1) as f64 / (y2 - y1) as f64) as i64;
            y1 = a;
            c1 = (x1 < 0) as i32 + (x1 > right) as i32 * 2;
        }
        if c2 & 12 != 0 {
            let a = if c2 < 8 { 0 } else { bottom };
            x2 += ((a - y2) as f64 * (x2 - x1) as f64 / (y2 - y1) as f64) as i64;
            y2 = a;
            c2 = (x2 < 0) as i32 + (x2 > right) as i32 * 2;
        }
        if (c1 & c2) == 0 && (c1 | c2) != 0 {
            if c1 != 0 {
                let a = if c1 == 1 { 0 } else { right };
                y1 += ((a - x1) as f64 * (y2 - y1) as f64 / (x2 - x1) as f64) as i64;
                x1 = a;
                c1 = 0;
            }
            if c2 != 0 {
                let a = if c2 == 1 { 0 } else { right };
                y2 += ((a - x2) as f64 * (y2 - y1) as f64 / (x2 - x1) as f64) as i64;
                x2 = a;
                c2 = 0;
            }
        }
    }
    *pt1 = [x1, y1];
    *pt2 = [x2, y2];
    (c1 | c2) == 0
}

/// `clipLine(Size, Point&, Point&)`: the int64 version, results truncated to int.
fn clip_line_i32(w: i64, h: i64, pt1: &mut P, pt2: &mut P) -> bool {
    let r = clip_line(w, h, pt1, pt2);
    for p in [pt1, pt2] {
        p[0] = p[0] as i32 as i64;
        p[1] = p[1] as i32 as i64;
    }
    r
}

/// `Line`: Bresenham through `LineIterator` (connectivity 8 or 4, left to right).
fn line_bresenham(cv: &mut Canvas, pt1: P, pt2: P, line_type: i32) {
    let connectivity = match line_type {
        0 => 8,
        1 => 4,
        t => t,
    };
    // Point2l -> Point conversion of the callers
    let mut pt1 = [pt1[0] as i32 as i64, pt1[1] as i32 as i64];
    let mut pt2 = [pt2[0] as i32 as i64, pt2[1] as i32 as i64];
    let (w, h) = (cv.w, cv.h);
    // (unsigned) compares on the int coordinates
    let outside = |v: i64, n: i64| (v as i32 as u32) >= n as u32;
    if (outside(pt1[0], w) || outside(pt2[0], w) || outside(pt1[1], h) || outside(pt2[1], h))
        && !clip_line_i32(w, h, &mut pt1, &mut pt2)
    {
        return;
    }
    let (mut delta_x, mut delta_y) = (1i64, 1i64);
    let mut dx = pt2[0] - pt1[0];
    let mut dy = pt2[1] - pt1[1];
    if dx < 0 {
        // leftToRight
        dx = -dx;
        dy = -dy;
        pt1 = pt2;
    }
    if dy < 0 {
        dy = -dy;
        delta_y = -1;
    }
    let vert = dy > dx;
    if vert {
        std::mem::swap(&mut dx, &mut dy);
        std::mem::swap(&mut delta_x, &mut delta_y);
    }
    let (
        mut err,
        plus_delta,
        minus_delta,
        mut minus_shift,
        mut plus_shift,
        mut minus_step,
        mut plus_step,
        count,
    );
    if connectivity == 8 {
        err = dx - (dy + dy);
        plus_delta = dx + dx;
        minus_delta = -(dy + dy);
        minus_shift = delta_x;
        plus_shift = 0;
        minus_step = 0;
        plus_step = delta_y;
        count = dx + 1;
    } else {
        err = 0;
        plus_delta = (dx + dx) + (dy + dy);
        minus_delta = -(dy + dy);
        minus_shift = delta_x;
        plus_shift = -delta_x;
        minus_step = 0;
        plus_step = delta_y;
        count = dx + dy + 1;
    }
    if vert {
        std::mem::swap(&mut plus_step, &mut plus_shift);
        std::mem::swap(&mut minus_step, &mut minus_shift);
    }
    let (mut x, mut y) = (pt1[0], pt1[1]);
    for _ in 0..count {
        cv.put(x, y);
        let mask = if err < 0 { -1i64 } else { 0 };
        err += minus_delta + (plus_delta & mask);
        x += minus_shift + (plus_shift & mask);
        y += minus_step + (plus_step & mask);
    }
}

static SLOPE_CORR_TABLE: [i32; 32] = [
    181, 181, 181, 182, 182, 183, 184, 185, 187, 188, 190, 192, 194, 196, 198, 201, 203, 206, 209,
    211, 214, 218, 221, 224, 227, 231, 235, 238, 242, 246, 250, 254,
];

static FILTER_TABLE: [i32; 64] = [
    168, 177, 185, 194, 202, 210, 218, 224, 231, 236, 241, 246, 249, 252, 254, 254, 254, 254, 252,
    249, 246, 241, 236, 231, 224, 218, 210, 202, 194, 185, 177, 168, 158, 149, 140, 131, 122, 114,
    105, 97, 89, 82, 75, 68, 62, 56, 50, 45, 40, 36, 32, 28, 25, 22, 19, 16, 14, 12, 11, 9, 8, 7,
    5, 5,
];

/// `LineAA`: antialiased line between fixed point (`XY_SHIFT`) end points.
fn line_aa(cv: &mut Canvas, mut pt1: P, mut pt2: P) {
    let (w0, h0) = (cv.w, cv.h);
    if !clip_line(w0 << XY_SHIFT, h0 << XY_SHIFT, &mut pt1, &mut pt2) {
        return;
    }
    let mut dx = pt2[0] - pt1[0];
    let mut dy = pt2[1] - pt1[1];
    let mut j: i64 = if dx < 0 { -1 } else { 0 };
    let ax = (dx ^ j) - j;
    let mut i: i64 = if dy < 0 { -1 } else { 0 };
    let ay = (dy ^ i) - i;
    let (x_step, y_step, mut ecount, mut slope);
    if ax > ay {
        dy = (dy ^ j) - j;
        pt1[0] ^= pt2[0] & j;
        pt2[0] ^= pt1[0] & j;
        pt1[0] ^= pt2[0] & j;
        pt1[1] ^= pt2[1] & j;
        pt2[1] ^= pt1[1] & j;
        pt1[1] ^= pt2[1] & j;

        x_step = XY_ONE;
        y_step = ((dy as u64) << XY_SHIFT) as i64 / (ax | 1);
        pt2[0] += XY_ONE;
        ecount = ((pt2[0] >> XY_SHIFT) - (pt1[0] >> XY_SHIFT)) as i32;
        j = -(pt1[0] & (XY_ONE - 1));
        pt1[1] += ((y_step * j) >> XY_SHIFT) + (XY_ONE >> 1);
        slope = ((y_step >> (XY_SHIFT - 5)) & 0x3f) as i32;
        slope ^= if y_step < 0 { 0x3f } else { 0 };
        i = (pt1[0] >> (XY_SHIFT - 7)) & 0x78;
        j = (pt2[0] >> (XY_SHIFT - 7)) & 0x78;
    } else {
        dx = (dx ^ i) - i;
        pt1[0] ^= pt2[0] & i;
        pt2[0] ^= pt1[0] & i;
        pt1[0] ^= pt2[0] & i;
        pt1[1] ^= pt2[1] & i;
        pt2[1] ^= pt1[1] & i;
        pt1[1] ^= pt2[1] & i;

        x_step = ((dx as u64) << XY_SHIFT) as i64 / (ay | 1);
        y_step = XY_ONE;
        pt2[1] += XY_ONE;
        ecount = ((pt2[1] >> XY_SHIFT) - (pt1[1] >> XY_SHIFT)) as i32;
        j = -(pt1[1] & (XY_ONE - 1));
        pt1[0] += ((x_step * j) >> XY_SHIFT) + (XY_ONE >> 1);
        slope = ((x_step >> (XY_SHIFT - 5)) & 0x3f) as i32;
        slope ^= if x_step < 0 { 0x3f } else { 0 };
        i = (pt1[1] >> (XY_SHIFT - 7)) & 0x78;
        j = (pt2[1] >> (XY_SHIFT - 7)) & 0x78;
    }
    slope = if slope & 0x20 != 0 {
        0x100
    } else {
        SLOPE_CORR_TABLE[slope as usize]
    };
    let (i, j) = (i as i32, j as i32);
    let mut ep = [0i32; 9];
    {
        let t0 = slope << 7;
        let t1 = ((0x78 - i) | 4) * slope;
        let t2 = (j | 4) * slope;
        ep[0] = 0;
        ep[8] = slope;
        ep[1] = ((((j - i) & 0x78) | 4) * slope >> 8) & 0x1ff;
        ep[3] = ep[1];
        ep[2] = (t1 >> 8) & 0x1ff;
        ep[4] = ((((j - i) + 0x80) | 4) * slope >> 8) & 0x1ff;
        ep[5] = ((t1 + t0) >> 8) & 0x1ff;
        ep[6] = (t2 >> 8) & 0x1ff;
        ep[7] = ((t2 + t0) >> 8) & 0x1ff;
    }
    let mut scount: i32 = 0;
    let epi = |scount: i32, ecount: i32| -> usize {
        ((((scount >= 2) as i32 + 1) & (scount | 2)) * 3
            + (((ecount >= 2) as i32 + 1) & (ecount | 2))) as usize
    };
    if ax > ay {
        let mut x = pt1[0] >> XY_SHIFT;
        while ecount >= 0 {
            if (x as u64) < w0 as u64 {
                let y = (pt1[1] >> XY_SHIFT) - 1;
                let ep_corr = ep[epi(scount, ecount)];
                let dist = ((pt1[1] >> (XY_SHIFT - 5)) & 31) as usize;
                let a = (ep_corr * FILTER_TABLE[dist + 32] >> 8) & 0xff;
                if (y as u64) < h0 as u64 {
                    cv.blend(x, y, a);
                }
                let a = (ep_corr * FILTER_TABLE[dist] >> 8) & 0xff;
                if ((y + 1) as u64) < h0 as u64 {
                    cv.blend(x, y + 1, a);
                }
                let a = (ep_corr * FILTER_TABLE[63 - dist] >> 8) & 0xff;
                if ((y + 2) as u64) < h0 as u64 {
                    cv.blend(x, y + 2, a);
                }
            }
            x += 1;
            pt1[1] += y_step;
            scount += 1;
            ecount -= 1;
        }
    } else {
        let mut y = pt1[1] >> XY_SHIFT;
        while ecount >= 0 {
            if (y as u64) < h0 as u64 {
                let x = (pt1[0] >> XY_SHIFT) - 1;
                let ep_corr = ep[epi(scount, ecount)];
                let dist = ((pt1[0] >> (XY_SHIFT - 5)) & 31) as usize;
                let a = (ep_corr * FILTER_TABLE[dist + 32] >> 8) & 0xff;
                if (x as u64) < w0 as u64 {
                    cv.blend(x, y, a);
                }
                let a = (ep_corr * FILTER_TABLE[dist] >> 8) & 0xff;
                if ((x + 1) as u64) < w0 as u64 {
                    cv.blend(x + 1, y, a);
                }
                let a = (ep_corr * FILTER_TABLE[63 - dist] >> 8) & 0xff;
                if ((x + 2) as u64) < w0 as u64 {
                    cv.blend(x + 2, y, a);
                }
            }
            y += 1;
            pt1[0] += x_step;
            scount += 1;
            ecount -= 1;
        }
    }
}

/// `Line2`: non-antialiased line between fixed point end points.
fn line2(cv: &mut Canvas, mut pt1: P, mut pt2: P) {
    let (w, h) = (cv.w, cv.h);
    if !clip_line(w << XY_SHIFT, h << XY_SHIFT, &mut pt1, &mut pt2) {
        return;
    }
    let mut dx = pt2[0] - pt1[0];
    let mut dy = pt2[1] - pt1[1];
    let j: i64 = if dx < 0 { -1 } else { 0 };
    let ax = (dx ^ j) - j;
    let i: i64 = if dy < 0 { -1 } else { 0 };
    let ay = (dy ^ i) - i;
    let (x_step, y_step, mut ecount);
    if ax > ay {
        dy = (dy ^ j) - j;
        pt1[0] ^= pt2[0] & j;
        pt2[0] ^= pt1[0] & j;
        pt1[0] ^= pt2[0] & j;
        pt1[1] ^= pt2[1] & j;
        pt2[1] ^= pt1[1] & j;
        pt1[1] ^= pt2[1] & j;
        x_step = XY_ONE;
        y_step = dy * (1 << XY_SHIFT) / (ax | 1);
        ecount = ((pt2[0] - pt1[0]) >> XY_SHIFT) as i32;
    } else {
        dx = (dx ^ i) - i;
        pt1[0] ^= pt2[0] & i;
        pt2[0] ^= pt1[0] & i;
        pt1[0] ^= pt2[0] & i;
        pt1[1] ^= pt2[1] & i;
        pt2[1] ^= pt1[1] & i;
        pt1[1] ^= pt2[1] & i;
        x_step = dx * (1 << XY_SHIFT) / (ay | 1);
        y_step = XY_ONE;
        ecount = ((pt2[1] - pt1[1]) >> XY_SHIFT) as i32;
    }
    pt1[0] += XY_ONE >> 1;
    pt1[1] += XY_ONE >> 1;
    let put = |cv: &mut Canvas, x: i64, y: i64| {
        let (x, y) = (x as i32 as i64, y as i32 as i64);
        if 0 <= x && x < w && 0 <= y && y < h {
            cv.put(x, y);
        }
    };
    put(
        cv,
        (pt2[0] + (XY_ONE >> 1)) >> XY_SHIFT,
        (pt2[1] + (XY_ONE >> 1)) >> XY_SHIFT,
    );
    if ax > ay {
        pt1[0] >>= XY_SHIFT;
        while ecount >= 0 {
            put(cv, pt1[0], pt1[1] >> XY_SHIFT);
            pt1[0] += 1;
            pt1[1] += y_step;
            ecount -= 1;
        }
    } else {
        pt1[1] >>= XY_SHIFT;
        while ecount >= 0 {
            put(cv, pt1[0] >> XY_SHIFT, pt1[1]);
            pt1[0] += x_step;
            pt1[1] += 1;
            ecount -= 1;
        }
    }
}

#[rustfmt::skip]
#[allow(clippy::excessive_precision, clippy::approx_constant)] // verbatim from drawing.cpp
static SIN_TABLE: [f32; 451] = [
    0.0000000_f32, 0.0174524_f32, 0.0348995_f32, 0.0523360_f32, 0.0697565_f32, 0.0871557_f32,
    0.1045285_f32, 0.1218693_f32, 0.1391731_f32, 0.1564345_f32, 0.1736482_f32, 0.1908090_f32,
    0.2079117_f32, 0.2249511_f32, 0.2419219_f32, 0.2588190_f32, 0.2756374_f32, 0.2923717_f32,
    0.3090170_f32, 0.3255682_f32, 0.3420201_f32, 0.3583679_f32, 0.3746066_f32, 0.3907311_f32,
    0.4067366_f32, 0.4226183_f32, 0.4383711_f32, 0.4539905_f32, 0.4694716_f32, 0.4848096_f32,
    0.5000000_f32, 0.5150381_f32, 0.5299193_f32, 0.5446390_f32, 0.5591929_f32, 0.5735764_f32,
    0.5877853_f32, 0.6018150_f32, 0.6156615_f32, 0.6293204_f32, 0.6427876_f32, 0.6560590_f32,
    0.6691306_f32, 0.6819984_f32, 0.6946584_f32, 0.7071068_f32, 0.7193398_f32, 0.7313537_f32,
    0.7431448_f32, 0.7547096_f32, 0.7660444_f32, 0.7771460_f32, 0.7880108_f32, 0.7986355_f32,
    0.8090170_f32, 0.8191520_f32, 0.8290376_f32, 0.8386706_f32, 0.8480481_f32, 0.8571673_f32,
    0.8660254_f32, 0.8746197_f32, 0.8829476_f32, 0.8910065_f32, 0.8987940_f32, 0.9063078_f32,
    0.9135455_f32, 0.9205049_f32, 0.9271839_f32, 0.9335804_f32, 0.9396926_f32, 0.9455186_f32,
    0.9510565_f32, 0.9563048_f32, 0.9612617_f32, 0.9659258_f32, 0.9702957_f32, 0.9743701_f32,
    0.9781476_f32, 0.9816272_f32, 0.9848078_f32, 0.9876883_f32, 0.9902681_f32, 0.9925462_f32,
    0.9945219_f32, 0.9961947_f32, 0.9975641_f32, 0.9986295_f32, 0.9993908_f32, 0.9998477_f32,
    1.0000000_f32, 0.9998477_f32, 0.9993908_f32, 0.9986295_f32, 0.9975641_f32, 0.9961947_f32,
    0.9945219_f32, 0.9925462_f32, 0.9902681_f32, 0.9876883_f32, 0.9848078_f32, 0.9816272_f32,
    0.9781476_f32, 0.9743701_f32, 0.9702957_f32, 0.9659258_f32, 0.9612617_f32, 0.9563048_f32,
    0.9510565_f32, 0.9455186_f32, 0.9396926_f32, 0.9335804_f32, 0.9271839_f32, 0.9205049_f32,
    0.9135455_f32, 0.9063078_f32, 0.8987940_f32, 0.8910065_f32, 0.8829476_f32, 0.8746197_f32,
    0.8660254_f32, 0.8571673_f32, 0.8480481_f32, 0.8386706_f32, 0.8290376_f32, 0.8191520_f32,
    0.8090170_f32, 0.7986355_f32, 0.7880108_f32, 0.7771460_f32, 0.7660444_f32, 0.7547096_f32,
    0.7431448_f32, 0.7313537_f32, 0.7193398_f32, 0.7071068_f32, 0.6946584_f32, 0.6819984_f32,
    0.6691306_f32, 0.6560590_f32, 0.6427876_f32, 0.6293204_f32, 0.6156615_f32, 0.6018150_f32,
    0.5877853_f32, 0.5735764_f32, 0.5591929_f32, 0.5446390_f32, 0.5299193_f32, 0.5150381_f32,
    0.5000000_f32, 0.4848096_f32, 0.4694716_f32, 0.4539905_f32, 0.4383711_f32, 0.4226183_f32,
    0.4067366_f32, 0.3907311_f32, 0.3746066_f32, 0.3583679_f32, 0.3420201_f32, 0.3255682_f32,
    0.3090170_f32, 0.2923717_f32, 0.2756374_f32, 0.2588190_f32, 0.2419219_f32, 0.2249511_f32,
    0.2079117_f32, 0.1908090_f32, 0.1736482_f32, 0.1564345_f32, 0.1391731_f32, 0.1218693_f32,
    0.1045285_f32, 0.0871557_f32, 0.0697565_f32, 0.0523360_f32, 0.0348995_f32, 0.0174524_f32,
    0.0000000_f32, -0.0174524_f32, -0.0348995_f32, -0.0523360_f32, -0.0697565_f32, -0.0871557_f32,
    -0.1045285_f32, -0.1218693_f32, -0.1391731_f32, -0.1564345_f32, -0.1736482_f32, -0.1908090_f32,
    -0.2079117_f32, -0.2249511_f32, -0.2419219_f32, -0.2588190_f32, -0.2756374_f32, -0.2923717_f32,
    -0.3090170_f32, -0.3255682_f32, -0.3420201_f32, -0.3583679_f32, -0.3746066_f32, -0.3907311_f32,
    -0.4067366_f32, -0.4226183_f32, -0.4383711_f32, -0.4539905_f32, -0.4694716_f32, -0.4848096_f32,
    -0.5000000_f32, -0.5150381_f32, -0.5299193_f32, -0.5446390_f32, -0.5591929_f32, -0.5735764_f32,
    -0.5877853_f32, -0.6018150_f32, -0.6156615_f32, -0.6293204_f32, -0.6427876_f32, -0.6560590_f32,
    -0.6691306_f32, -0.6819984_f32, -0.6946584_f32, -0.7071068_f32, -0.7193398_f32, -0.7313537_f32,
    -0.7431448_f32, -0.7547096_f32, -0.7660444_f32, -0.7771460_f32, -0.7880108_f32, -0.7986355_f32,
    -0.8090170_f32, -0.8191520_f32, -0.8290376_f32, -0.8386706_f32, -0.8480481_f32, -0.8571673_f32,
    -0.8660254_f32, -0.8746197_f32, -0.8829476_f32, -0.8910065_f32, -0.8987940_f32, -0.9063078_f32,
    -0.9135455_f32, -0.9205049_f32, -0.9271839_f32, -0.9335804_f32, -0.9396926_f32, -0.9455186_f32,
    -0.9510565_f32, -0.9563048_f32, -0.9612617_f32, -0.9659258_f32, -0.9702957_f32, -0.9743701_f32,
    -0.9781476_f32, -0.9816272_f32, -0.9848078_f32, -0.9876883_f32, -0.9902681_f32, -0.9925462_f32,
    -0.9945219_f32, -0.9961947_f32, -0.9975641_f32, -0.9986295_f32, -0.9993908_f32, -0.9998477_f32,
    -1.0000000_f32, -0.9998477_f32, -0.9993908_f32, -0.9986295_f32, -0.9975641_f32, -0.9961947_f32,
    -0.9945219_f32, -0.9925462_f32, -0.9902681_f32, -0.9876883_f32, -0.9848078_f32, -0.9816272_f32,
    -0.9781476_f32, -0.9743701_f32, -0.9702957_f32, -0.9659258_f32, -0.9612617_f32, -0.9563048_f32,
    -0.9510565_f32, -0.9455186_f32, -0.9396926_f32, -0.9335804_f32, -0.9271839_f32, -0.9205049_f32,
    -0.9135455_f32, -0.9063078_f32, -0.8987940_f32, -0.8910065_f32, -0.8829476_f32, -0.8746197_f32,
    -0.8660254_f32, -0.8571673_f32, -0.8480481_f32, -0.8386706_f32, -0.8290376_f32, -0.8191520_f32,
    -0.8090170_f32, -0.7986355_f32, -0.7880108_f32, -0.7771460_f32, -0.7660444_f32, -0.7547096_f32,
    -0.7431448_f32, -0.7313537_f32, -0.7193398_f32, -0.7071068_f32, -0.6946584_f32, -0.6819984_f32,
    -0.6691306_f32, -0.6560590_f32, -0.6427876_f32, -0.6293204_f32, -0.6156615_f32, -0.6018150_f32,
    -0.5877853_f32, -0.5735764_f32, -0.5591929_f32, -0.5446390_f32, -0.5299193_f32, -0.5150381_f32,
    -0.5000000_f32, -0.4848096_f32, -0.4694716_f32, -0.4539905_f32, -0.4383711_f32, -0.4226183_f32,
    -0.4067366_f32, -0.3907311_f32, -0.3746066_f32, -0.3583679_f32, -0.3420201_f32, -0.3255682_f32,
    -0.3090170_f32, -0.2923717_f32, -0.2756374_f32, -0.2588190_f32, -0.2419219_f32, -0.2249511_f32,
    -0.2079117_f32, -0.1908090_f32, -0.1736482_f32, -0.1564345_f32, -0.1391731_f32, -0.1218693_f32,
    -0.1045285_f32, -0.0871557_f32, -0.0697565_f32, -0.0523360_f32, -0.0348995_f32, -0.0174524_f32,
    -0.0000000_f32, 0.0174524_f32, 0.0348995_f32, 0.0523360_f32, 0.0697565_f32, 0.0871557_f32,
    0.1045285_f32, 0.1218693_f32, 0.1391731_f32, 0.1564345_f32, 0.1736482_f32, 0.1908090_f32,
    0.2079117_f32, 0.2249511_f32, 0.2419219_f32, 0.2588190_f32, 0.2756374_f32, 0.2923717_f32,
    0.3090170_f32, 0.3255682_f32, 0.3420201_f32, 0.3583679_f32, 0.3746066_f32, 0.3907311_f32,
    0.4067366_f32, 0.4226183_f32, 0.4383711_f32, 0.4539905_f32, 0.4694716_f32, 0.4848096_f32,
    0.5000000_f32, 0.5150381_f32, 0.5299193_f32, 0.5446390_f32, 0.5591929_f32, 0.5735764_f32,
    0.5877853_f32, 0.6018150_f32, 0.6156615_f32, 0.6293204_f32, 0.6427876_f32, 0.6560590_f32,
    0.6691306_f32, 0.6819984_f32, 0.6946584_f32, 0.7071068_f32, 0.7193398_f32, 0.7313537_f32,
    0.7431448_f32, 0.7547096_f32, 0.7660444_f32, 0.7771460_f32, 0.7880108_f32, 0.7986355_f32,
    0.8090170_f32, 0.8191520_f32, 0.8290376_f32, 0.8386706_f32, 0.8480481_f32, 0.8571673_f32,
    0.8660254_f32, 0.8746197_f32, 0.8829476_f32, 0.8910065_f32, 0.8987940_f32, 0.9063078_f32,
    0.9135455_f32, 0.9205049_f32, 0.9271839_f32, 0.9335804_f32, 0.9396926_f32, 0.9455186_f32,
    0.9510565_f32, 0.9563048_f32, 0.9612617_f32, 0.9659258_f32, 0.9702957_f32, 0.9743701_f32,
    0.9781476_f32, 0.9816272_f32, 0.9848078_f32, 0.9876883_f32, 0.9902681_f32, 0.9925462_f32,
    0.9945219_f32, 0.9961947_f32, 0.9975641_f32, 0.9986295_f32, 0.9993908_f32, 0.9998477_f32,
    1.0000000_f32,
];

fn sincos(angle: i32) -> (f32, f32) {
    let angle = angle + if angle < 0 { 360 } else { 0 };
    (SIN_TABLE[(450 - angle) as usize], SIN_TABLE[angle as usize])
}

/// `ellipse2Poly(Point2d, Size2d, ...)`: polygon of an elliptic arc in double coordinates.
fn ellipse2poly_f64(
    center: [f64; 2],
    axes: [f64; 2],
    mut angle: i32,
    mut arc_start: i32,
    mut arc_end: i32,
    delta: i32,
) -> Vec<[f64; 2]> {
    assert!(0 < delta && delta <= 180);
    while angle < 0 {
        angle += 360;
    }
    while angle > 360 {
        angle -= 360;
    }
    if arc_start > arc_end {
        std::mem::swap(&mut arc_start, &mut arc_end);
    }
    while arc_start < 0 {
        arc_start += 360;
        arc_end += 360;
    }
    while arc_end > 360 {
        arc_end -= 360;
        arc_start -= 360;
    }
    if arc_end - arc_start > 360 {
        arc_start = 0;
        arc_end = 360;
    }
    let (alpha, beta) = sincos(angle);
    let (alpha, beta) = (alpha as f64, beta as f64);
    let mut pts = Vec::new();
    let mut i = arc_start;
    while i < arc_end + delta {
        let mut a = i;
        if a > arc_end {
            a = arc_end;
        }
        if a < 0 {
            a += 360;
        }
        let x = axes[0] * SIN_TABLE[(450 - a) as usize] as f64;
        let y = axes[1] * SIN_TABLE[a as usize] as f64;
        // center + x*alpha - y*beta, contracted by clang into two fused multiply-adds
        let px = (-y).mul_add(beta, x.mul_add(alpha, center[0]));
        let py = y.mul_add(alpha, x.mul_add(beta, center[1]));
        pts.push([px, py]);
        i += delta;
    }
    if pts.len() == 1 {
        pts = vec![center, center];
    }
    pts
}

/// `cv::ellipse2Poly(Point, Size, angle, arcStart, arcEnd, delta)` (integer points).
pub fn ellipse2poly(
    center: (i32, i32),
    axes: (i32, i32),
    angle: i32,
    arc_start: i32,
    arc_end: i32,
    delta: i32,
) -> Vec<(i32, i32)> {
    let v = ellipse2poly_f64(
        [center.0 as f64, center.1 as f64],
        [axes.0 as f64, axes.1 as f64],
        angle,
        arc_start,
        arc_end,
        delta,
    );
    let mut pts: Vec<(i32, i32)> = Vec::new();
    let mut prev = (i32::MIN, i32::MIN);
    for p in v {
        let q = (round_f64(p[0]), round_f64(p[1]));
        if q != prev {
            pts.push(q);
            prev = q;
        }
    }
    if pts.len() == 1 {
        pts = vec![center, center];
    }
    pts
}

/// `EllipseEx`.
#[allow(clippy::too_many_arguments)]
fn ellipse_ex(
    cv: &mut Canvas,
    center: P,
    axes: P,
    angle: i32,
    arc_start: i32,
    arc_end: i32,
    thickness: i32,
    line_type: i32,
) {
    let axes = [axes[0].abs(), axes[1].abs()];
    let delta = ((axes[0].max(axes[1]) + (XY_ONE >> 1)) >> XY_SHIFT) as i32;
    let delta = if delta < 3 {
        90
    } else if delta < 10 {
        30
    } else if delta < 15 {
        18
    } else {
        5
    };
    let pv = ellipse2poly_f64(
        [center[0] as f64, center[1] as f64],
        [axes[0] as f64, axes[1] as f64],
        angle,
        arc_start,
        arc_end,
        delta,
    );
    let mut v: Vec<P> = Vec::new();
    let mut prev: P = [-1, -1];
    for p in pv {
        let mut q: P = [
            (round_f64(p[0] / XY_ONE as f64) as i64) << XY_SHIFT,
            (round_f64(p[1] / XY_ONE as f64) as i64) << XY_SHIFT,
        ];
        q[0] += round_f64(p[0] - q[0] as f64) as i64;
        q[1] += round_f64(p[1] - q[1] as f64) as i64;
        if q != prev {
            v.push(q);
            prev = q;
        }
    }
    if v.len() <= 1 {
        v = vec![center, center];
    }
    if thickness >= 0 {
        poly_line(cv, &v, false, thickness, line_type, XY_SHIFT as i32);
    } else if arc_end - arc_start >= 360 {
        fill_convex_poly(cv, &v, line_type, XY_SHIFT as i32);
    } else {
        v.push(center);
        let mut edges = Vec::new();
        collect_poly_edges(cv, &v, &mut edges, line_type, XY_SHIFT as i32, [0, 0]);
        fill_edge_collection(cv, &mut edges);
    }
}

/// `FillConvexPoly`.
fn fill_convex_poly(cv: &mut Canvas, v: &[P], line_type: i32, shift: i32) {
    #[derive(Clone, Copy, Default)]
    struct E {
        idx: i32,
        di: i32,
        x: i64,
        dx: i64,
        ye: i32,
    }
    let npts = v.len() as i32;
    let shift = shift as i64;
    let delta = (1i64 << shift) >> 1;
    let (delta1, delta2) = if line_type < LINE_AA {
        (XY_ONE >> 1, XY_ONE >> 1)
    } else {
        (XY_ONE - 1, 0)
    };
    let mut p0 = v[(npts - 1) as usize];
    p0[0] <<= XY_SHIFT - shift;
    p0[1] <<= XY_SHIFT - shift;
    let (mut xmin, mut xmax, mut ymin, mut ymax) = (v[0][0], v[0][0], v[0][1], v[0][1]);
    let mut imin = 0i32;
    for (i, &pp) in v.iter().enumerate() {
        let mut p = pp;
        if p[1] < ymin {
            ymin = p[1];
            imin = i as i32;
        }
        ymax = ymax.max(p[1]);
        xmax = xmax.max(p[0]);
        xmin = xmin.min(p[0]);
        p[0] <<= XY_SHIFT - shift;
        p[1] <<= XY_SHIFT - shift;
        if line_type <= 8 {
            if shift == 0 {
                let a = [p0[0] >> XY_SHIFT, p0[1] >> XY_SHIFT];
                let b = [p[0] >> XY_SHIFT, p[1] >> XY_SHIFT];
                line_bresenham(cv, a, b, line_type);
            } else {
                line2(cv, p0, p);
            }
        } else {
            line_aa(cv, p0, p);
        }
        p0 = p;
    }
    xmin = (xmin + delta) >> shift;
    xmax = (xmax + delta) >> shift;
    ymin = (ymin + delta) >> shift;
    ymax = (ymax + delta) >> shift;
    let (w, h) = (cv.w, cv.h);
    if npts < 3
        || (xmax as i32) < 0
        || (ymax as i32) < 0
        || (xmin as i32) as i64 >= w
        || (ymin as i32) as i64 >= h
    {
        return;
    }
    ymax = ymax.min(h - 1);
    let mut edge = [E::default(); 2];
    edge[0].idx = imin;
    edge[1].idx = imin;
    let mut y = ymin as i32;
    edge[0].ye = y;
    edge[1].ye = y;
    edge[0].di = 1;
    edge[1].di = npts - 1;
    edge[0].x = -XY_ONE;
    edge[1].x = -XY_ONE;
    let mut edges = npts;
    loop {
        if line_type < LINE_AA || y < ymax as i32 || y == ymin as i32 {
            for e in edge.iter_mut() {
                if y >= e.ye {
                    let mut idx0 = e.idx;
                    let di = e.di;
                    let mut idx = idx0 + di;
                    if idx >= npts {
                        idx -= npts;
                    }
                    loop {
                        let cont = edges > 0;
                        edges -= 1;
                        if !cont {
                            break;
                        }
                        let ty = ((v[idx as usize][1] + delta) >> shift) as i32;
                        if ty > y {
                            let mut xs = v[idx0 as usize][0];
                            let mut xe = v[idx as usize][0];
                            if shift != XY_SHIFT {
                                xs <<= XY_SHIFT - shift;
                                xe <<= XY_SHIFT - shift;
                            }
                            e.ye = ty;
                            let dyv = ty as i64 - y as i64;
                            e.dx = ((xe - xs) * 2 + dyv) / (2 * dyv);
                            e.x = xs;
                            e.idx = idx;
                            break;
                        }
                        idx0 = idx;
                        idx += di;
                        if idx >= npts {
                            idx -= npts;
                        }
                    }
                }
            }
        }
        if edges < 0 {
            break;
        }
        if y >= 0 {
            let (left, right) = if edge[0].x > edge[1].x {
                (1, 0)
            } else {
                (0, 1)
            };
            let mut xx1 = ((edge[left].x + delta1) >> XY_SHIFT) as i32 as i64;
            let mut xx2 = ((edge[right].x + delta2) >> XY_SHIFT) as i32 as i64;
            if xx2 >= 0 && xx1 < w {
                if xx1 < 0 {
                    xx1 = 0;
                }
                if xx2 >= w {
                    xx2 = w - 1;
                }
                cv.hline(y as i64, xx1, xx2);
            }
        }
        edge[0].x += edge[0].dx;
        edge[1].x += edge[1].dx;
        y += 1;
        if y > ymax as i32 {
            break;
        }
    }
}

#[derive(Clone, Copy, Default)]
struct PolyEdge {
    y0: i32,
    y1: i32,
    x: i64,
    dx: i64,
    next: usize, // index + 1 into the edge array, 0 = null
}

/// `CollectPolyEdges`.
fn collect_poly_edges(
    cv: &mut Canvas,
    v: &[P],
    edges: &mut Vec<PolyEdge>,
    line_type: i32,
    shift: i32,
    offset: [i64; 2],
) {
    let shift = shift as i64;
    let delta = offset[1] + ((1i64 << shift) >> 1);
    let mut pt0 = v[v.len() - 1];
    pt0[0] = (pt0[0] + offset[0]) << (XY_SHIFT - shift);
    pt0[1] = (pt0[1] + delta) >> shift;
    for &vi in v {
        let mut pt1 = vi;
        pt1[0] = (pt1[0] + offset[0]) << (XY_SHIFT - shift);
        pt1[1] = (pt1[1] + delta) >> shift;
        let (mut pt0c, mut pt1c) = (pt0, pt1);
        if line_type < LINE_AA {
            let mut t0 = [(pt0[0] + (XY_ONE >> 1)) >> XY_SHIFT, pt0[1]];
            let mut t1 = [(pt1[0] + (XY_ONE >> 1)) >> XY_SHIFT, pt1[1]];
            line_bresenham(cv, t0, t1, line_type);
            let (w, h) = (cv.w, cv.h);
            if (t0[0] as u64) >= w as u64
                || (t1[0] as u64) >= w as u64
                || (t0[1] as u64) >= h as u64
                || (t1[1] as u64) >= h as u64
            {
                clip_line(w, h, &mut t0, &mut t1);
                if t0[1] != t1[1] {
                    pt0c[1] = t0[1];
                    pt1c[1] = t1[1];
                }
            }
            pt0c[0] = t0[0] << XY_SHIFT;
            pt1c[0] = t1[0] << XY_SHIFT;
        } else {
            let t0 = [pt0[0], pt0[1] << XY_SHIFT];
            let t1 = [pt1[0], pt1[1] << XY_SHIFT];
            line_aa(cv, t0, t1);
        }
        if pt0[1] != pt1[1] {
            let mut e = PolyEdge {
                dx: (pt1c[0] - pt0c[0]) / (pt1c[1] - pt0c[1]),
                ..Default::default()
            };
            if pt0[1] < pt1[1] {
                e.y0 = pt0[1] as i32;
                e.y1 = pt1[1] as i32;
                e.x = pt0c[0] + (pt0[1] - pt0c[1]) * e.dx;
            } else {
                e.y0 = pt1[1] as i32;
                e.y1 = pt0[1] as i32;
                e.x = pt1c[0] + (pt1[1] - pt1c[1]) * e.dx;
            }
            edges.push(e);
        }
        pt0 = pt1;
    }
}

/// `FillEdgeCollection`.
fn fill_edge_collection(cv: &mut Canvas, edges: &mut [PolyEdge]) {
    let total = edges.len();
    let (w, h) = (cv.w, cv.h);
    let delta = XY_ONE - 1;
    if total < 2 {
        return;
    }
    let (mut y_max, mut y_min) = (i32::MIN, i32::MAX);
    let (mut x_max, mut x_min) = (-1i64, i64::MAX);
    for e1 in edges.iter() {
        assert!(e1.y0 < e1.y1);
        let x1 = e1.x + (e1.y1 - e1.y0) as i64 * e1.dx;
        y_min = y_min.min(e1.y0);
        y_max = y_max.max(e1.y1);
        x_min = x_min.min(e1.x).min(x1);
        x_max = x_max.max(e1.x).max(x1);
    }
    if y_max < 0 || y_min as i64 >= h || x_max < 0 || x_min >= (w << XY_SHIFT) {
        return;
    }
    // std::sort with CmpEdges; the comparison is a strict total order on distinct
    // (y0, x, dx) keys, identical keys are interchangeable.
    edges.sort_by(|a, b| (a.y0, a.x, a.dx).cmp(&(b.y0, b.x, b.dx)));
    // node 0 = tmp (list head), nodes 1..=total = edges, total+1 = sentinel (y0 = INT_MAX)
    let mut n: Vec<PolyEdge> = Vec::with_capacity(total + 2);
    n.push(PolyEdge::default());
    n.extend(edges.iter().copied());
    n.push(PolyEdge {
        y0: i32::MAX,
        ..Default::default()
    });
    const NIL: usize = usize::MAX;
    // `next` as raw node index, NIL = null
    for e in n.iter_mut() {
        e.next = NIL;
    }
    let tmp = 0usize;
    let mut i = 0usize; // edge index
    let mut e = 1usize; // node of edges[i]
    let y_max = y_max.min(h as i32);
    let mut y = n[e].y0;
    while y < y_max {
        let mut draw = 0;
        let clipline = y < 0;
        let mut prelast = tmp;
        let mut last = n[tmp].next;
        while last != NIL || n[e].y0 == y {
            if last != NIL && n[last].y1 == y {
                n[prelast].next = n[last].next;
                last = n[last].next;
                continue;
            }
            let keep_prelast = prelast;
            if last != NIL && (n[e].y0 > y || n[last].x < n[e].x) {
                prelast = last;
                last = n[last].next;
            } else if i < total {
                n[prelast].next = e;
                n[e].next = last;
                prelast = e;
                i += 1;
                e = i + 1;
            } else {
                break;
            }
            if draw != 0 {
                if !clipline {
                    let (x1, x2);
                    if n[keep_prelast].x > n[prelast].x {
                        x1 = ((n[prelast].x + delta) >> XY_SHIFT) as i32 as i64;
                        x2 = (n[keep_prelast].x >> XY_SHIFT) as i32 as i64;
                    } else {
                        x1 = ((n[keep_prelast].x + delta) >> XY_SHIFT) as i32 as i64;
                        x2 = (n[prelast].x >> XY_SHIFT) as i32 as i64;
                    }
                    if x1 < w && x2 >= 0 {
                        cv.hline(y as i64, x1.max(0), x2.min(w - 1));
                    }
                }
                let d = n[keep_prelast].dx;
                n[keep_prelast].x += d;
                let d = n[prelast].dx;
                n[prelast].x += d;
            }
            draw ^= 1;
        }
        // bubble sort of the active list
        let mut keep_prelast = NIL;
        loop {
            prelast = tmp;
            last = n[tmp].next;
            let mut last_exchange = NIL;
            while last != keep_prelast && n[last].next != NIL {
                let te = n[last].next;
                if n[last].x > n[te].x {
                    n[prelast].next = te;
                    n[last].next = n[te].next;
                    n[te].next = last;
                    prelast = te;
                    last_exchange = prelast;
                } else {
                    prelast = last;
                    last = te;
                }
            }
            if last_exchange == NIL {
                break;
            }
            keep_prelast = last_exchange;
            if !(keep_prelast != n[tmp].next && keep_prelast != tmp) {
                break;
            }
        }
        y += 1;
    }
}

/// `Circle`: simple (1 px) or filled circle, LINE_8.
fn circle_simple(cv: &mut Canvas, center: [i64; 2], radius: i64, fill: bool) {
    let (w, h) = (cv.w, cv.h);
    let (mut err, mut dx, mut dy, mut plus, mut minus) =
        (0i64, radius, 0i64, 1i64, (radius << 1) - 1);
    let inside = center[0] >= radius
        && center[0] < w - radius
        && center[1] >= radius
        && center[1] < h - radius;
    while dx >= dy {
        let (y11, y12, y21, y22) = (
            center[1] - dy,
            center[1] + dy,
            center[1] - dx,
            center[1] + dx,
        );
        let (mut x11, mut x12, mut x21, mut x22) = (
            center[0] - dx,
            center[0] + dx,
            center[0] - dy,
            center[0] + dy,
        );
        if inside {
            if !fill {
                cv.put(x11, y11);
                cv.put(x11, y12);
                cv.put(x12, y11);
                cv.put(x12, y12);
            } else {
                cv.hline(y11, x11, x12);
                cv.hline(y12, x11, x12);
            }
            if !fill {
                cv.put(x21, y21);
                cv.put(x21, y22);
                cv.put(x22, y21);
                cv.put(x22, y22);
            } else {
                cv.hline(y21, x21, x22);
                cv.hline(y22, x21, x22);
            }
        } else if x11 < w && x12 >= 0 && y21 < h && y22 >= 0 {
            if fill {
                x11 = x11.max(0);
                x12 = x12.min(w - 1);
            }
            for yy in [y11, y12] {
                if yy >= 0 && yy < h {
                    if !fill {
                        if x11 >= 0 {
                            cv.put(x11, yy);
                        }
                        if x12 < w {
                            cv.put(x12, yy);
                        }
                    } else {
                        cv.hline(yy, x11, x12);
                    }
                }
            }
            if x21 < w && x22 >= 0 {
                if fill {
                    x21 = x21.max(0);
                    x22 = x22.min(w - 1);
                }
                for yy in [y21, y22] {
                    if yy >= 0 && yy < h {
                        if !fill {
                            if x21 >= 0 {
                                cv.put(x21, yy);
                            }
                            if x22 < w {
                                cv.put(x22, yy);
                            }
                        } else {
                            cv.hline(yy, x21, x22);
                        }
                    }
                }
            }
        }
        dy += 1;
        err += plus;
        plus += 2;
        let mask = if err <= 0 { 0 } else { -1i64 };
        err -= minus & mask;
        dx += mask;
        minus -= mask & 2;
    }
}

/// `ThickLine`.
#[allow(clippy::too_many_arguments)]
fn thick_line(
    cv: &mut Canvas,
    mut p0: P,
    mut p1: P,
    thickness: i32,
    line_type: i32,
    flags: i32,
    shift: i32,
) {
    const INV_XY_ONE: f64 = 1.0 / XY_ONE as f64;
    let (w, h) = (cv.w, cv.h);
    let contains = |p: P| p[0] >= 0 && p[0] < w && p[1] >= 0 && p[1] < h;
    if thickness > 1 && shift == 0 && (!contains(p0) || !contains(p1)) {
        let margin = thickness as i64;
        p0 = [p0[0] + margin, p0[1] + margin];
        p1 = [p1[0] + margin, p1[1] + margin];
        clip_line(w + 2 * margin, h + 2 * margin, &mut p0, &mut p1);
        p0 = [p0[0] - margin, p0[1] - margin];
        p1 = [p1[0] - margin, p1[1] - margin];
    }
    let s = XY_SHIFT - shift as i64;
    p0 = [p0[0] << s, p0[1] << s];
    p1 = [p1[0] << s, p1[1] << s];
    if thickness <= 1 {
        if line_type < LINE_AA {
            if line_type == 1 || line_type == 8 || shift == 0 {
                let r = |v: i64| (v + (XY_ONE >> 1)) >> XY_SHIFT;
                line_bresenham(cv, [r(p0[0]), r(p0[1])], [r(p1[0]), r(p1[1])], line_type);
            } else {
                line2(cv, p0, p1);
            }
        } else {
            line_aa(cv, p0, p1);
        }
    } else {
        let dx = (p0[0] - p1[0]) as f64 * INV_XY_ONE;
        let dy = (p1[1] - p0[1]) as f64 * INV_XY_ONE;
        let r = dx.mul_add(dx, dy * dy);
        let odd = (thickness & 1) as i64;
        let thick = (thickness as i64) << (XY_SHIFT - 1);
        if r.abs() > f64::EPSILON {
            let r = (odd as f64 * XY_ONE as f64).mul_add(0.5, thick as f64) / r.sqrt();
            let dpx = round_f64(dy * r) as i64;
            let dpy = round_f64(dx * r) as i64;
            let pt = [
                [p0[0] + dpx, p0[1] + dpy],
                [p0[0] - dpx, p0[1] - dpy],
                [p1[0] - dpx, p1[1] - dpy],
                [p1[0] + dpx, p1[1] + dpy],
            ];
            fill_convex_poly(cv, &pt, line_type, XY_SHIFT as i32);
        }
        for i in 0..2 {
            if flags & (i + 1) != 0 {
                if line_type < LINE_AA {
                    let center = [
                        (p0[0] + (XY_ONE >> 1)) >> XY_SHIFT,
                        (p0[1] + (XY_ONE >> 1)) >> XY_SHIFT,
                    ];
                    circle_simple(cv, center, (thick + (XY_ONE >> 1)) >> XY_SHIFT, true);
                } else {
                    ellipse_ex(cv, p0, [thick, thick], 0, 0, 360, -1, line_type);
                }
            }
            p0 = p1;
        }
    }
}

/// `PolyLine`.
fn poly_line(cv: &mut Canvas, v: &[P], closed: bool, thickness: i32, line_type: i32, shift: i32) {
    let count = v.len();
    if count == 0 {
        return;
    }
    assert!((0..=XY_SHIFT as i32).contains(&shift) && thickness >= 0);
    let mut flags = 2 + (!closed) as i32;
    let mut p0 = v[if closed { count - 1 } else { 0 }];
    for &p in &v[(!closed) as usize..] {
        thick_line(cv, p0, p, thickness, line_type, flags, shift);
        p0 = p;
        flags = 2;
    }
}

fn p(x: i32, y: i32) -> P {
    [x as i64, y as i64]
}

/// `cv::line(img, pt1, pt2, color, thickness, lineType, shift = 0)`.
pub fn line(
    img: &mut MatU8,
    pt1: (i32, i32),
    pt2: (i32, i32),
    color: [u8; 4],
    thickness: i32,
    line_type: i32,
) {
    assert!(0 < thickness && thickness <= 32767);
    let mut cv = Canvas::new(img, color);
    thick_line(
        &mut cv,
        p(pt1.0, pt1.1),
        p(pt2.0, pt2.1),
        thickness,
        line_type,
        3,
        0,
    );
}

/// `cv::rectangle(img, pt1, pt2, color, thickness, lineType, shift = 0)` (inclusive
/// corners); thickness < 0 fills.
pub fn rectangle(
    img: &mut MatU8,
    pt1: (i32, i32),
    pt2: (i32, i32),
    color: [u8; 4],
    thickness: i32,
    line_type: i32,
) {
    let mut cv = Canvas::new(img, color);
    let pt = [
        p(pt1.0, pt1.1),
        p(pt2.0, pt1.1),
        p(pt2.0, pt2.1),
        p(pt1.0, pt2.1),
    ];
    if thickness >= 0 {
        poly_line(&mut cv, &pt, true, thickness, line_type, 0);
    } else {
        fill_convex_poly(&mut cv, &pt, line_type, 0);
    }
}

#[allow(clippy::too_many_arguments)]
/// gocv's `Rectangle`/`RectangleWithParams` (v0.43) for an `image.Rectangle` with min
/// (x0, y0) and max (x1, y1): the C side calls `cv::rectangle(Point(x, y), Point(x + w,
/// y + h))`, i.e. it draws up to and including the max corner (not `Rect::br() - 1`).
pub fn rectangle_rect(
    img: &mut MatU8,
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
    color: [u8; 4],
    thickness: i32,
    line_type: i32,
) {
    rectangle(img, (x0, y0), (x1, y1), color, thickness, line_type);
}

/// `cv::circle(img, center, radius, color, thickness, lineType, shift = 0)`; thickness
/// < 0 fills.
pub fn circle(
    img: &mut MatU8,
    center: (i32, i32),
    radius: i32,
    color: [u8; 4],
    thickness: i32,
    line_type: i32,
) {
    assert!(radius >= 0 && thickness <= 32767);
    let mut cv = Canvas::new(img, color);
    if thickness > 1 || line_type != LINE_8 {
        let c = [(center.0 as i64) << XY_SHIFT, (center.1 as i64) << XY_SHIFT];
        let r = (radius as i64) << XY_SHIFT;
        ellipse_ex(&mut cv, c, [r, r], 0, 0, 360, thickness, line_type);
    } else {
        circle_simple(
            &mut cv,
            [center.0 as i64, center.1 as i64],
            radius as i64,
            thickness < 0,
        );
    }
}

/// `cv::ellipse(img, center, axes, angle, startAngle, endAngle, color, thickness,
/// lineType, shift = 0)`.
#[allow(clippy::too_many_arguments)]
pub fn ellipse(
    img: &mut MatU8,
    center: (i32, i32),
    axes: (i32, i32),
    angle: f64,
    start_angle: f64,
    end_angle: f64,
    color: [u8; 4],
    thickness: i32,
    line_type: i32,
) {
    assert!(axes.0 >= 0 && axes.1 >= 0 && thickness <= 32767);
    let mut cv = Canvas::new(img, color);
    let c = [(center.0 as i64) << XY_SHIFT, (center.1 as i64) << XY_SHIFT];
    let a = [(axes.0 as i64) << XY_SHIFT, (axes.1 as i64) << XY_SHIFT];
    ellipse_ex(
        &mut cv,
        c,
        a,
        round_f64(angle),
        round_f64(start_angle),
        round_f64(end_angle),
        thickness,
        line_type,
    );
}

/// `cv::polylines(img, pts, isClosed, color, thickness, lineType, shift)`.
pub fn polylines(
    img: &mut MatU8,
    polys: &[Vec<(i32, i32)>],
    closed: bool,
    color: [u8; 4],
    thickness: i32,
    line_type: i32,
    shift: i32,
) {
    assert!((0..=32767).contains(&thickness) && (0..=XY_SHIFT as i32).contains(&shift));
    let mut cv = Canvas::new(img, color);
    for poly in polys {
        let v: Vec<P> = poly.iter().map(|&(x, y)| p(x, y)).collect();
        poly_line(&mut cv, &v, closed, thickness, line_type, shift);
    }
}

/// `cv::drawMarker(img, position, color, markerType, markerSize, thickness, lineType)`.
pub fn draw_marker(
    img: &mut MatU8,
    pos: (i32, i32),
    color: [u8; 4],
    marker_type: i32,
    size: i32,
    thickness: i32,
    line_type: i32,
) {
    let (x, y, s) = (pos.0, pos.1, size / 2);
    let mut l = |a: (i32, i32), b: (i32, i32)| line(img, a, b, color, thickness, line_type);
    match marker_type {
        MARKER_TILTED_CROSS => {
            l((x - s, y - s), (x + s, y + s));
            l((x + s, y - s), (x - s, y + s));
        }
        MARKER_STAR => {
            l((x - s, y), (x + s, y));
            l((x, y - s), (x, y + s));
            l((x - s, y - s), (x + s, y + s));
            l((x + s, y - s), (x - s, y + s));
        }
        MARKER_DIAMOND => {
            l((x, y - s), (x + s, y));
            l((x + s, y), (x, y + s));
            l((x, y + s), (x - s, y));
            l((x - s, y), (x, y - s));
        }
        MARKER_SQUARE => {
            l((x - s, y - s), (x + s, y - s));
            l((x + s, y - s), (x + s, y + s));
            l((x + s, y + s), (x - s, y + s));
            l((x - s, y + s), (x - s, y - s));
        }
        MARKER_TRIANGLE_UP => {
            l((x - s, y + s), (x + s, y + s));
            l((x + s, y + s), (x, y - s));
            l((x, y - s), (x - s, y + s));
        }
        MARKER_TRIANGLE_DOWN => {
            l((x - s, y - s), (x + s, y - s));
            l((x + s, y - s), (x, y + s));
            l((x, y + s), (x - s, y - s));
        }
        _ => {
            // MARKER_CROSS and unknown types
            l((x - s, y), (x + s, y));
            l((x, y - s), (x, y + s));
        }
    }
}

/// The glyph of one byte of the text: printable ASCII, everything else (every byte of a
/// UTF-8 sequence) is drawn as `'?'` (`readCheck` for FONT_HERSHEY_SIMPLEX).
fn glyph(b: u8) -> &'static [u8] {
    let c = if (b' '..127).contains(&b) { b } else { b'?' };
    hershey::SIMPLEX[(c - b' ') as usize].as_bytes()
}

/// `cv::putText(img, text, org, FONT_HERSHEY_SIMPLEX, fontScale, color, thickness,
/// lineType, bottomLeftOrigin = false)`.
pub fn put_text(
    img: &mut MatU8,
    text: &str,
    org: (i32, i32),
    font_scale: f64,
    color: [u8; 4],
    thickness: i32,
    line_type: i32,
) {
    if text.is_empty() {
        return;
    }
    let mut cv = Canvas::new(img, color);
    let base_line = -(hershey::SIMPLEX_BASE_LINE as i64);
    let hscale = round_f64(font_scale * XY_ONE as f64) as i64;
    let vscale = hscale;
    let mut view_x = (org.0 as i64) << XY_SHIFT;
    let view_y = ((org.1 as i64) << XY_SHIFT) + base_line * vscale;
    let mut pts: Vec<P> = Vec::with_capacity(64);
    for &b in text.as_bytes() {
        let g = glyph(b);
        let px = g[0] as i64 - b'R' as i64;
        let py = g[1] as i64 - b'R' as i64;
        let dx = py * hscale;
        view_x -= px * hscale;
        pts.clear();
        let mut k = 2;
        loop {
            if k >= g.len() || g[k] == b' ' {
                if pts.len() > 1 {
                    poly_line(&mut cv, &pts, false, thickness, line_type, XY_SHIFT as i32);
                }
                if k >= g.len() {
                    break;
                }
                k += 1;
                pts.clear();
            } else {
                let qx = g[k] as i64 - b'R' as i64;
                let qy = g[k + 1] as i64 - b'R' as i64;
                k += 2;
                pts.push([qx * hscale + view_x, qy * vscale + view_y]);
            }
        }
        view_x += dx;
    }
}

/// `cv::getTextSize(text, FONT_HERSHEY_SIMPLEX, fontScale, thickness, &baseline)`:
/// returns `(width, height, baseline)`.
pub fn get_text_size(text: &str, font_scale: f64, thickness: i32) -> (i32, i32, i32) {
    let base_line = hershey::SIMPLEX_BASE_LINE;
    let cap_line = hershey::SIMPLEX_CAP_LINE;
    let height = round_f64(
        ((cap_line + base_line) as f64).mul_add(font_scale, ((thickness + 1) / 2) as f64),
    );
    let mut view_x = 0f64;
    for &b in text.as_bytes() {
        let g = glyph(b);
        let px = g[0] as i32 - b'R' as i32;
        let py = g[1] as i32 - b'R' as i32;
        view_x = ((py - px) as f64).mul_add(font_scale, view_x);
    }
    let width = round_f64(view_x + thickness as f64);
    let baseline = round_f64((base_line as f64).mul_add(font_scale, thickness as f64 * 0.5));
    (width, height, baseline)
}
