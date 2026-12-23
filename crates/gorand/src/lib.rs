//! Port of the parts of Go's `math/rand/v2` used by hb: the PCG source and `Rand` with
//! `Uint64`, `Float64`, `NormFloat64`, `IntN`, `Perm` and `Shuffle`. Produces the same
//! sequences as Go for the same seeds (deterministic synthetic scenes and RANSAC).

mod tables;

use tables::{FN, KN, WN};

/// Go `rand.PCG`: 128-bit PCG with DXSM output.
#[derive(Debug, Clone)]
pub struct Pcg {
    hi: u64,
    lo: u64,
}

impl Pcg {
    pub fn new(seed1: u64, seed2: u64) -> Self {
        Pcg { hi: seed1, lo: seed2 }
    }

    fn next(&mut self) -> (u64, u64) {
        const MUL_HI: u64 = 2549297995355413924;
        const MUL_LO: u64 = 4865540595714422341;
        const INC_HI: u64 = 6364136223846793005;
        const INC_LO: u64 = 1442695040888963407;
        let p = (self.lo as u128) * (MUL_LO as u128);
        let mut hi = (p >> 64) as u64;
        let lo = p as u64;
        hi = hi.wrapping_add(self.hi.wrapping_mul(MUL_LO).wrapping_add(self.lo.wrapping_mul(MUL_HI)));
        let (lo, c) = lo.overflowing_add(INC_LO);
        let hi = hi.wrapping_add(INC_HI).wrapping_add(c as u64);
        self.lo = lo;
        self.hi = hi;
        (hi, lo)
    }

    pub fn uint64(&mut self) -> u64 {
        let (mut hi, lo) = self.next();
        const CHEAP_MUL: u64 = 0xda942042e4dd58b5;
        hi ^= hi >> 32;
        hi = hi.wrapping_mul(CHEAP_MUL);
        hi ^= hi >> 48;
        hi = hi.wrapping_mul(lo | 1);
        hi
    }
}

/// Go `*rand.Rand` over a PCG source.
#[derive(Debug, Clone)]
pub struct Rand {
    src: Pcg,
}

const RN: f64 = 3.442619855899;

impl Rand {
    /// `rand.New(rand.NewPCG(seed1, seed2))`
    pub fn new_pcg(seed1: u64, seed2: u64) -> Self {
        Rand { src: Pcg::new(seed1, seed2) }
    }

    pub fn uint64(&mut self) -> u64 {
        self.src.uint64()
    }

    fn uint64n(&mut self, n: u64) -> u64 {
        if n & (n.wrapping_sub(1)) == 0 {
            return self.uint64() & (n.wrapping_sub(1));
        }
        let mul = |x: u64| {
            let p = (x as u128) * (n as u128);
            ((p >> 64) as u64, p as u64)
        };
        let (mut hi, mut lo) = mul(self.uint64());
        if lo < n {
            let thresh = n.wrapping_neg() % n;
            while lo < thresh {
                (hi, lo) = mul(self.uint64());
            }
        }
        hi
    }

    /// `IntN(n)`; panics if n <= 0.
    pub fn int_n(&mut self, n: usize) -> usize {
        assert!(n > 0, "invalid argument to IntN");
        self.uint64n(n as u64) as usize
    }

    pub fn float64(&mut self) -> f64 {
        ((self.uint64() << 11) >> 11) as f64 / (1u64 << 53) as f64
    }

    pub fn norm_float64(&mut self) -> f64 {
        loop {
            let u = self.uint64();
            let j = u as i32;
            let i = ((u >> 32) & 0x7f) as usize;
            let mut x = j as f64 * WN[i] as f64;
            if j.unsigned_abs() < KN[i] {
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

    pub fn perm(&mut self, n: usize) -> Vec<usize> {
        let mut p: Vec<usize> = (0..n).collect();
        self.shuffle(n, |i, j| p.swap(i, j));
        p
    }

    pub fn shuffle<F: FnMut(usize, usize)>(&mut self, n: usize, mut swap: F) {
        let mut i = n as i64 - 1;
        while i > 0 {
            let j = self.uint64n((i + 1) as u64) as usize;
            swap(i as usize, j);
            i -= 1;
        }
    }

    /// Shuffles a slice in place (`Shuffle(len(s), swap)`).
    pub fn shuffle_slice<T>(&mut self, s: &mut [T]) {
        let n = s.len();
        self.shuffle(n, |i, j| s.swap(i, j));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Values from Go's pcg_test.go / regress_test.go and a Go run with the same seeds.
    #[test]
    fn pcg_matches_go() {
        // pcg_test.go TestPCG: NewPCG(1, 2)
        let mut p = Pcg::new(1, 2);
        let want: [u64; 10] = [
            0xc4f5a58656eef510,
            0x9dcec3ad077dec6c,
            0xc8d04605312f8088,
            0xcbedc0dcb63ac19a,
            0x3bf98798cae97950,
            0xa8c6d7f8d485abc,
            0x7ffa3780429cd279,
            0x730ad2626b1c2f8e,
            0x21ff2330f4a0ad99,
            0x2f0901a1947094b0,
        ];
        for w in want {
            assert_eq!(p.uint64(), w);
        }
    }

    #[test]
    fn rand_matches_go() {
        // reference: Go 1.27 program with rand.New(rand.NewPCG(3, 12345))
        let mut r = Rand::new_pcg(3, 12345);
        assert_eq!(r.float64(), 0.9077132786106376);
        assert_eq!(r.float64(), 0.17433471211264495);
        assert_eq!(r.float64(), 0.582858727461473);
        for _ in 0..3000 {
            r.norm_float64();
        }
        assert_eq!(r.norm_float64(), 0.23619215759114898);
        assert_eq!(r.norm_float64(), 0.1372448486196411);
        assert_eq!(r.norm_float64(), -0.43612338100577863);
        assert_eq!(r.perm(10), vec![7, 5, 4, 6, 9, 0, 8, 3, 1, 2]);
        assert_eq!(r.int_n(7), 4);
        assert_eq!(r.int_n(1000000007), 922095184);
    }
}
