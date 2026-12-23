//! OpenCV `saturate_cast` / `cvRound` / `cvFloor` semantics.

/// `cvRound(double)`: round to nearest, ties to even, saturated to i32 (NaN -> 0).
#[inline]
pub fn round_f64(v: f64) -> i32 {
    let r = v.round_ties_even();
    if r.is_nan() {
        0
    } else if r >= i32::MAX as f64 {
        i32::MAX
    } else if r <= i32::MIN as f64 {
        i32::MIN
    } else {
        r as i32
    }
}

/// `cvRound(float)`.
#[inline]
pub fn round_f32(v: f32) -> i32 {
    round_f64(v as f64)
}

/// `cvFloor(double)`.
#[inline]
pub fn floor_f64(v: f64) -> i32 {
    let f = v.floor();
    if f.is_nan() {
        0
    } else {
        f.clamp(i32::MIN as f64, i32::MAX as f64) as i32
    }
}

/// `cvCeil(double)`.
#[inline]
pub fn ceil_f64(v: f64) -> i32 {
    let f = v.ceil();
    if f.is_nan() {
        0
    } else {
        f.clamp(i32::MIN as f64, i32::MAX as f64) as i32
    }
}

/// `saturate_cast<uchar>(int)`.
#[inline]
pub fn u8_from_i32(v: i32) -> u8 {
    v.clamp(0, 255) as u8
}

/// `saturate_cast<short>(int)`.
#[inline]
pub fn i16_from_i32(v: i32) -> i16 {
    v.clamp(i16::MIN as i32, i16::MAX as i32) as i16
}

/// `saturate_cast<uchar>(float)` (cvRound then clamp).
#[inline]
pub fn u8_from_f32(v: f32) -> u8 {
    u8_from_i32(round_f32(v))
}

/// `saturate_cast<short>(float)`.
#[inline]
pub fn i16_from_f32(v: f32) -> i16 {
    i16_from_i32(round_f32(v))
}

/// `saturate_cast<int>(double)`.
#[inline]
pub fn i32_from_f64(v: f64) -> i32 {
    round_f64(v)
}
