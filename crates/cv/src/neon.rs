//! Bit-exact emulation of the AArch64 reciprocal estimate instructions used by carotene
//! (`vrecpeq_f32`, `vrecpsq_f32`, `vrsqrteq_f32`, `vrsqrtsq_f32`) and carotene's derived
//! `vrecpq_f32` / `vsqrtq_f32` (estimate + two Newton steps), following the Arm
//! Architecture Reference Manual pseudo-code (`FPRecipEstimate`, `FPRSqrtEstimate`,
//! `FPRecipStepFused`, `FPRSqrtStepFused`; FPCR.AH = 0, no FEAT_RPRES, round to nearest,
//! no flush-to-zero). On aarch64 the unit tests compare against the real instructions.

/// `RecipEstimate(a)` for a 9-bit input `a` in 256..=511 (the Arm pseudo-code).
const fn recip_estimate_calc(a: u32) -> u32 {
    let a = a * 2 + 1;
    let b = (1u32 << 19) / a;
    (b + 1) / 2
}

/// `RecipSqrtEstimate(a)` for a 9-bit input `a` in 128..=511 (the Arm pseudo-code: a
/// linear search of up to ~380 steps, hence the table below).
const fn recip_sqrt_estimate_calc(a: u32) -> u32 {
    let a = if a < 256 { a * 2 + 1 } else { (((a >> 1) << 1) + 1) * 2 };
    let mut b: u64 = 512;
    while (a as u64) * (b + 1) * (b + 1) < (1u64 << 28) {
        b += 1;
    }
    ((b + 1) / 2) as u32
}

/// Both estimates for every possible input, computed at compile time: the search in
/// `RecipSqrtEstimate` made SIFT's gradient magnitudes the largest cost of `hb track`.
const RECIP_TAB: [u16; 512] = {
    let mut t = [0u16; 512];
    let mut a = 256;
    while a < 512 {
        t[a] = recip_estimate_calc(a as u32) as u16;
        a += 1;
    }
    t
};
const RSQRT_TAB: [u16; 512] = {
    let mut t = [0u16; 512];
    let mut a = 128;
    while a < 512 {
        t[a] = recip_sqrt_estimate_calc(a as u32) as u16;
        a += 1;
    }
    t
};

#[inline]
fn recip_estimate(a: u32) -> u32 {
    RECIP_TAB[a as usize] as u32
}

#[inline]
fn recip_sqrt_estimate(a: u32) -> u32 {
    RSQRT_TAB[a as usize] as u32
}

/// `FRECPE` (single precision).
pub fn frecpe(x: f32) -> f32 {
    let bits = x.to_bits();
    let sign = bits & 0x8000_0000;
    if x.is_nan() {
        return f32::from_bits(bits | 0x0040_0000);
    }
    if x.is_infinite() {
        return f32::from_bits(sign);
    }
    if x == 0.0 {
        return f32::from_bits(sign | 0x7f80_0000);
    }
    if x.abs() < f32::from_bits(0x0020_0000) {
        // |x| < 2^-128: result overflows (round to nearest -> infinity)
        return f32::from_bits(sign | 0x7f80_0000);
    }
    let mut exp = ((bits >> 23) & 0xff) as i32;
    // fraction as 52 bits
    let mut frac: u64 = ((bits & 0x7f_ffff) as u64) << 29;
    if exp == 0 {
        if frac & (1 << 51) == 0 {
            exp = -1;
            frac = (frac << 2) & ((1u64 << 52) - 1);
        } else {
            frac = (frac << 1) & ((1u64 << 52) - 1);
        }
    }
    let scaled = (1u32 << 8) | ((frac >> 44) & 0xff) as u32;
    let mut result_exp = 253 - exp;
    let est = recip_estimate(scaled);
    let mut f: u64 = ((est & 0xff) as u64) << 44;
    if result_exp == 0 {
        f = (1u64 << 51) | (f >> 1);
    } else if result_exp == -1 {
        f = (1u64 << 50) | (f >> 2);
        result_exp = 0;
    }
    f32::from_bits(sign | ((result_exp as u32 & 0xff) << 23) | ((f >> 29) as u32 & 0x7f_ffff))
}

/// `FRSQRTE` (single precision).
pub fn frsqrte(x: f32) -> f32 {
    let bits = x.to_bits();
    if x.is_nan() {
        return f32::from_bits(bits | 0x0040_0000);
    }
    if x == 0.0 {
        return f32::from_bits((bits & 0x8000_0000) | 0x7f80_0000);
    }
    if x < 0.0 {
        return f32::from_bits(0x7fc0_0000);
    }
    if x.is_infinite() {
        return 0.0;
    }
    let mut exp = ((bits >> 23) & 0xff) as i32;
    let mut frac: u64 = ((bits & 0x7f_ffff) as u64) << 29;
    if exp == 0 {
        while frac & (1 << 51) == 0 {
            frac <<= 1;
            exp -= 1;
        }
        frac = (frac << 1) & ((1u64 << 52) - 1);
    }
    let scaled = if exp & 1 == 0 {
        (1u32 << 8) | ((frac >> 44) & 0xff) as u32
    } else {
        (1u32 << 7) | ((frac >> 45) & 0x7f) as u32
    };
    let result_exp = (380 - exp).div_euclid(2);
    let est = recip_sqrt_estimate(scaled);
    f32::from_bits(((result_exp as u32 & 0xff) << 23) | ((est & 0xff) << 15))
}

/// `FRECPS`: `2 - a*b` with a single rounding.
#[inline]
pub fn frecps(a: f32, b: f32) -> f32 {
    if (a.is_infinite() && b == 0.0) || (a == 0.0 && b.is_infinite()) {
        return 2.0;
    }
    (-a).mul_add(b, 2.0)
}

/// `FRSQRTS`: `(3 - a*b) / 2` with a single rounding.
#[inline]
pub fn frsqrts(a: f32, b: f32) -> f32 {
    if (a.is_infinite() && b == 0.0) || (a == 0.0 && b.is_infinite()) {
        return 1.5;
    }
    let r = (-a).mul_add(b, 3.0);
    if r.is_infinite() {
        // the halving happens before the rounding: avoid the intermediate overflow
        return ((3.0 - a as f64 * b as f64) * 0.5) as f32;
    }
    r * 0.5
}

/// carotene `internal::vrecpq_f32`: estimate refined by two Newton steps.
#[inline]
pub fn carotene_recip(v: f32) -> f32 {
    let mut r = frecpe(v);
    r *= frecps(v, r);
    r *= frecps(v, r);
    r
}

/// carotene `internal::vrsqrtq_f32`.
#[inline]
pub fn carotene_rsqrt(v: f32) -> f32 {
    let mut e = frsqrte(v);
    e *= frsqrts(e * e, v);
    e *= frsqrts(e * e, v);
    e
}

/// carotene `internal::vsqrtq_f32`: `recip(rsqrt(v))`.
#[inline]
pub fn carotene_sqrt(v: f32) -> f32 {
    carotene_recip(carotene_rsqrt(v))
}

#[cfg(all(test, target_arch = "aarch64"))]
mod tests {
    use super::*;
    use std::arch::aarch64::*;

    fn hw(f: unsafe fn(float32x4_t) -> float32x4_t, x: f32) -> f32 {
        unsafe { vgetq_lane_f32::<0>(f(vdupq_n_f32(x))) }
    }
    unsafe fn recpe(v: float32x4_t) -> float32x4_t {
        unsafe { vrecpeq_f32(v) }
    }
    unsafe fn rsqrte(v: float32x4_t) -> float32x4_t {
        unsafe { vrsqrteq_f32(v) }
    }

    #[test]
    fn tables_match_the_pseudo_code() {
        for a in 256..512 {
            assert_eq!(recip_estimate(a), recip_estimate_calc(a), "recip {a}");
        }
        for a in 128..512 {
            assert_eq!(recip_sqrt_estimate(a), recip_sqrt_estimate_calc(a), "rsqrt {a}");
        }
    }

    fn samples() -> Vec<f32> {
        let mut v = Vec::new();
        let mut s: u32 = 12345;
        for _ in 0..200_000 {
            s = s.wrapping_mul(1664525).wrapping_add(1013904223);
            let f = f32::from_bits(s & 0x7fff_ffff);
            if f.is_finite() {
                v.push(f);
                v.push(-f);
            }
        }
        for e in -150..130 {
            v.push(2f32.powi(e));
            v.push(1.5 * 2f32.powi(e));
        }
        v.extend([
            0.0,
            -0.0,
            f32::INFINITY,
            f32::MIN_POSITIVE,
            1e-40,
            3.0,
            255.0,
            65025.0,
        ]);
        v
    }

    #[test]
    fn estimates_match_hardware() {
        for x in samples() {
            let (a, b) = (frecpe(x), hw(recpe, x));
            assert!(
                a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan()),
                "frecpe({x:e}) = {a:e}, hw {b:e}"
            );
            let (a, b) = (frsqrte(x), hw(rsqrte, x));
            assert!(
                a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan()),
                "frsqrte({x:e}) = {a:e}, hw {b:e}"
            );
        }
    }

    #[test]
    fn steps_match_hardware() {
        let s = samples();
        for w in s.windows(2).step_by(7) {
            let (x, y) = (w[0], w[1] * 1e-3);
            let hwr = unsafe { vgetq_lane_f32::<0>(vrecpsq_f32(vdupq_n_f32(x), vdupq_n_f32(y))) };
            let hws = unsafe { vgetq_lane_f32::<0>(vrsqrtsq_f32(vdupq_n_f32(x), vdupq_n_f32(y))) };
            let (a, b) = (frecps(x, y), hwr);
            assert!(
                a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan()),
                "frecps({x:e},{y:e}) = {a:e}, hw {b:e}"
            );
            let (a, b) = (frsqrts(x, y), hws);
            assert!(
                a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan()),
                "frsqrts({x:e},{y:e}) = {a:e}, hw {b:e}"
            );
        }
    }
}
