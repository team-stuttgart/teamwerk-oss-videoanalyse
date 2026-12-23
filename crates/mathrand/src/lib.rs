//! Port of Go's `math/rand` (v1, Go 1 value stream): `rand.New(rand.NewSource(seed))` with
//! `Int63`, `Uint32`, `Int31n`, `Intn`, `Float64` and `NormFloat64`. Seeded generators
//! produce exactly the same values as in Go, so seeded algorithms (k-means++) and the
//! synthetic test data of the Go tests are reproduced. (`math/rand/v2` is in hb_gorand.)

mod tables;

use tables::{FN, KN, RNG_COOKED, WN};

const RNG_LEN: usize = 607;
const RNG_TAP: usize = 273;
const RNG_MASK: u64 = (1 << 63) - 1;
const INT32_MAX: i64 = (1 << 31) - 1;

/// seed rng x[n+1] = 48271 * x[n] mod (2**31 - 1)
fn seedrand(x: i32) -> i32 {
    const A: i32 = 48271;
    const Q: i32 = 44488;
    const R: i32 = 3399;
    let hi = x / Q;
    let lo = x % Q;
    let mut x = A.wrapping_mul(lo).wrapping_sub(R.wrapping_mul(hi));
    if x < 0 {
        x = x.wrapping_add(INT32_MAX as i32);
    }
    x
}

/// `*rand.Rand` over Go's default `rngSource`.
#[derive(Clone)]
pub struct Rand {
    tap: usize,
    feed: usize,
    vec: [i64; RNG_LEN],
}

impl Rand {
    /// `rand.New(rand.NewSource(seed))`
    pub fn new(seed: i64) -> Rand {
        let mut r = Rand { tap: 0, feed: RNG_LEN - RNG_TAP, vec: [0; RNG_LEN] };
        let mut seed = seed % INT32_MAX;
        if seed < 0 {
            seed += INT32_MAX;
        }
        if seed == 0 {
            seed = 89482311;
        }
        let mut x = seed as i32;
        for i in -20i64..RNG_LEN as i64 {
            x = seedrand(x);
            if i >= 0 {
                let mut u = (x as i64) << 40;
                x = seedrand(x);
                u ^= (x as i64) << 20;
                x = seedrand(x);
                u ^= x as i64;
                u ^= RNG_COOKED[i as usize];
                r.vec[i as usize] = u;
            }
        }
        r
    }

    fn src_uint64(&mut self) -> u64 {
        self.tap = if self.tap == 0 { RNG_LEN - 1 } else { self.tap - 1 };
        self.feed = if self.feed == 0 { RNG_LEN - 1 } else { self.feed - 1 };
        let x = self.vec[self.feed].wrapping_add(self.vec[self.tap]);
        self.vec[self.feed] = x;
        x as u64
    }

    pub fn int63(&mut self) -> i64 {
        (self.src_uint64() & RNG_MASK) as i64
    }

    pub fn uint32(&mut self) -> u32 {
        (self.int63() >> 31) as u32
    }

    pub fn int31(&mut self) -> i32 {
        (self.int63() >> 32) as i32
    }

    pub fn int63n(&mut self, n: i64) -> i64 {
        assert!(n > 0, "invalid argument to Int63n");
        if n & (n - 1) == 0 {
            return self.int63() & (n - 1);
        }
        let max = ((1u64 << 63) - 1 - (1u64 << 63) % n as u64) as i64;
        let mut v = self.int63();
        while v > max {
            v = self.int63();
        }
        v % n
    }

    pub fn int31n(&mut self, n: i32) -> i32 {
        assert!(n > 0, "invalid argument to Int31n");
        if n & (n - 1) == 0 {
            return self.int31() & (n - 1);
        }
        let max = ((1u32 << 31) - 1 - (1u32 << 31) % n as u32) as i32;
        let mut v = self.int31();
        while v > max {
            v = self.int31();
        }
        v % n
    }

    pub fn intn(&mut self, n: i64) -> i64 {
        assert!(n > 0, "invalid argument to Intn");
        if n <= INT32_MAX {
            return self.int31n(n as i32) as i64;
        }
        self.int63n(n)
    }

    pub fn float64(&mut self) -> f64 {
        loop {
            let f = self.int63() as f64 / (1u64 << 63) as f64;
            if f != 1.0 {
                return f;
            }
        }
    }

    pub fn norm_float64(&mut self) -> f64 {
        const RN: f64 = 3.442619855899;
        loop {
            let j = self.uint32() as i32; // possibly negative
            let i = (j & 0x7F) as usize;
            let mut x = j as f64 * WN[i] as f64;
            let absj = if j < 0 { j.wrapping_neg() as u32 } else { j as u32 };
            if absj < KN[i] {
                return x;
            }
            if i == 0 {
                loop {
                    x = -self.float64().ln() * (1.0 / RN);
                    let y = -self.float64().ln();
                    if y + y >= x * x {
                        break;
                    }
                }
                if j > 0 {
                    return RN + x;
                }
                return -RN - x;
            }
            if FN[i] + (self.float64() as f32) * (FN[i - 1] - FN[i]) < (-0.5 * x * x).exp() as f32 {
                return x;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_go() {
        // values printed by Go 1.27: rand.New(rand.NewSource(seed))
        let mut r = Rand::new(1);
        assert_eq!(r.int63(), 5577006791947779410);
        let mut r = Rand::new(1);
        assert_eq!(r.float64(), 0.6046602879796196);
        let mut r = Rand::new(2);
        let v: Vec<i64> = (0..3).map(|_| r.intn(10)).collect();
        assert_eq!(v, vec![6, 6, 2]);
        assert_eq!(r.norm_float64(), 0.3167673553713136);
        // 100000 normals exercise the tail and wedge branches (exp/log)
        let mut r = Rand::new(7);
        let mut s = 0.0;
        for _ in 0..100000 {
            s += r.norm_float64();
        }
        assert_eq!(s, -215.25765966258942);
        assert_eq!(r.intn(1000000), 886289);
        assert_eq!(r.float64(), 0.5107001492482788);
    }
}
