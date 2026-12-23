//! Go's math functions where Go on arm64 computes differently from the system libm, and
//! Go's formatting of non-finite floats. Go on arm64 fuses `a*b+c` into FMA; the call sites
//! that Go fuses (checked in the disassembly of the Go binary) use `mul_add` explicitly.
// Constants are Go's literals, digit for digit.
#![allow(clippy::excessive_precision, clippy::approx_constant)]

/// `math.Hypot` (pure Go on arm64: `p * Sqrt(1+q*q)` with the `1+q*q` fused).
pub fn hypot(p: f64, q: f64) -> f64 {
    let (mut p, mut q) = (p.abs(), q.abs());
    if p.is_infinite() || q.is_infinite() {
        return f64::INFINITY;
    }
    if p.is_nan() || q.is_nan() {
        return f64::NAN;
    }
    if p < q {
        std::mem::swap(&mut p, &mut q);
    }
    if p == 0.0 {
        return 0.0;
    }
    q /= p;
    p * q.mul_add(q, 1.0).sqrt()
}

/// `math.Exp` on arm64 (math/exp_arm64.s, instruction by instruction).
pub fn exp(x: f64) -> f64 {
    const LN2_HI: f64 = 6.93147180369123816490e-01;
    const LN2_LO: f64 = 1.90821492927058770002e-10;
    const LOG2E: f64 = 1.44269504088896338700e+00;
    const OVERFLOW: f64 = 7.09782712893383973096e+02;
    const UNDERFLOW: f64 = -7.45133219101941108420e+02;
    const NEAR_ZERO: f64 = 1.0 / (1u64 << 28) as f64;
    const P1: f64 = 1.66666666666666657415e-01;
    const P2: f64 = -2.77777777770155933842e-03;
    const P3: f64 = 6.61375632143793436117e-05;
    const P4: f64 = -1.65339022054652515390e-06;
    const P5: f64 = 4.13813679705723846039e-08;
    if x.is_nan() {
        return x;
    }
    if x > OVERFLOW {
        return f64::INFINITY;
    }
    if x < UNDERFLOW {
        return 0.0;
    }
    if x.abs() < NEAR_ZERO {
        return 1.0 + x;
    }
    let kf = if x < 0.0 { LOG2E.mul_add(x, -0.5) } else { LOG2E.mul_add(x, 0.5) };
    let k = kf as i64; // FCVTZS: truncation
    let kf = k as f64;
    let hi = (-kf).mul_add(LN2_HI, x);
    let lo = kf * LN2_LO;
    let r = hi - lo;
    let t = r * r;
    let mut c = t.mul_add(P5, P4);
    c = c.mul_add(t, P3);
    c = c.mul_add(t, P2);
    c = c.mul_add(t, P1);
    c = (-c).mul_add(t, r);
    let y = 1.0 - ((lo - (r * c) / (2.0 - c)) - hi);
    // inline Ldexp(y, k)
    let bits = y.to_bits();
    let frac = bits & 0x000f_ffff_ffff_ffff;
    let mut e = (bits >> 52) as i64 + k;
    let mut m = 1.0;
    if e < 1 {
        e += 52;
        m = f64::from_bits(0x3cb0_0000_0000_0000);
    }
    m * f64::from_bits(((e as u64) << 52) | frac)
}

/// `math.Min`.
pub fn min(x: f64, y: f64) -> f64 {
    if x == f64::NEG_INFINITY || y == f64::NEG_INFINITY {
        return f64::NEG_INFINITY;
    }
    if x.is_nan() || y.is_nan() {
        return f64::NAN;
    }
    if x == 0.0 && x == y {
        return if x.is_sign_negative() { x } else { y };
    }
    if x < y { x } else { y }
}

/// `math.Max`.
pub fn max(x: f64, y: f64) -> f64 {
    if x == f64::INFINITY || y == f64::INFINITY {
        return f64::INFINITY;
    }
    if x.is_nan() || y.is_nan() {
        return f64::NAN;
    }
    if x == 0.0 && x == y {
        return if x.is_sign_negative() { y } else { x };
    }
    if x > y { x } else { y }
}

/// `strconv.FormatFloat(v, 'f', prec, 64)` / `%.<prec>f` incl. Go's "+Inf", "-Inf", "NaN".
pub fn fmt_f(v: f64, prec: usize) -> String {
    if v.is_nan() {
        return "NaN".into();
    }
    if v.is_infinite() {
        return if v > 0.0 { "+Inf".into() } else { "-Inf".into() };
    }
    format!("{v:.prec$}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exp_basics() {
        assert_eq!(exp(0.0), 1.0);
        assert_eq!(exp(1.0), std::f64::consts::E);
        assert!((exp(-3.5) - (-3.5f64).exp()).abs() < 1e-15);
    }

    #[test]
    fn hypot_basics() {
        assert_eq!(hypot(3.0, 4.0), 5.0);
        assert_eq!(hypot(0.0, 0.0), 0.0);
    }
}
