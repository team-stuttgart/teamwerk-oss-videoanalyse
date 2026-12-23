//! The small dense linear algebra the fit needs, in place of gonum/mat: LU with partial
//! pivoting (square solve, inverse) and Householder QR (least squares), with gonum's
//! rule that a condition number above 1e16 counts as singular. Same algorithms as gonum's
//! LAPACK (Dgetf2/Dgetrs, Dgeqr2/Dlarfg/Dorm2r/Dtrtrs); gonum estimates the condition
//! number (Dgecon/Dtrcon), here it is computed exactly from the inverse, so only cases
//! right at the 1e16 limit can decide differently.

/// gonum's mat.ConditionTolerance.
pub const CONDITION_TOLERANCE: f64 = 1e16;

/// Row-major dense matrix.
#[derive(Debug, Clone, PartialEq)]
pub struct Dense {
    pub r: usize,
    pub c: usize,
    pub data: Vec<f64>,
}

impl Dense {
    pub fn zeros(r: usize, c: usize) -> Dense {
        Dense { r, c, data: vec![0.0; r * c] }
    }
    pub fn at(&self, i: usize, j: usize) -> f64 {
        self.data[i * self.c + j]
    }
    pub fn set(&mut self, i: usize, j: usize, v: f64) {
        self.data[i * self.c + j] = v;
    }
    /// self^T self (gonum: jtj.Mul(J.T(), J))
    pub fn t_mul_self(&self) -> Dense {
        let mut out = Dense::zeros(self.c, self.c);
        for i in 0..self.c {
            for j in 0..self.c {
                let mut s = 0.0;
                for k in 0..self.r {
                    s += self.at(k, i) * self.at(k, j);
                }
                out.set(i, j, s);
            }
        }
        out
    }
    /// self^T v
    pub fn t_mul_vec(&self, v: &[f64]) -> Vec<f64> {
        let mut out = vec![0.0; self.c];
        for (j, o) in out.iter_mut().enumerate() {
            let mut s = 0.0;
            for k in 0..self.r {
                s += self.at(k, j) * v[k];
            }
            *o = s;
        }
        out
    }
}

fn norm1(a: &Dense) -> f64 {
    let mut best: f64 = 0.0;
    for j in 0..a.c {
        let mut s = 0.0;
        for i in 0..a.r {
            s += a.at(i, j).abs();
        }
        if s.is_nan() {
            return f64::NAN;
        }
        best = best.max(s);
    }
    best
}

struct Lu {
    lu: Dense,
    piv: Vec<usize>,
    ok: bool,
}

fn lu_factor(a: &Dense) -> Lu {
    let n = a.r;
    let mut lu = a.clone();
    let mut piv = vec![0; n];
    let mut ok = true;
    let sfmin = f64::MIN_POSITIVE;
    for j in 0..n {
        // pivot: first row with the largest |a[i][j]|
        let mut p = j;
        let mut pv = lu.at(j, j).abs();
        for i in j + 1..n {
            if lu.at(i, j).abs() > pv {
                p = i;
                pv = lu.at(i, j).abs();
            }
        }
        piv[j] = p;
        if lu.at(p, j) == 0.0 {
            ok = false;
            continue;
        }
        if p != j {
            for k in 0..n {
                lu.data.swap(j * n + k, p * n + k);
            }
        }
        let d = lu.at(j, j);
        if d.abs() >= sfmin {
            let inv = 1.0 / d;
            for i in j + 1..n {
                let v = lu.at(i, j) * inv;
                lu.set(i, j, v);
            }
        } else {
            for i in j + 1..n {
                let v = lu.at(i, j) / d;
                lu.set(i, j, v);
            }
        }
        for i in j + 1..n {
            let l = lu.at(i, j);
            for k in j + 1..n {
                let v = lu.at(i, k) - l * lu.at(j, k);
                lu.set(i, k, v);
            }
        }
    }
    Lu { lu, piv, ok }
}

fn lu_solve(f: &Lu, b: &[f64]) -> Vec<f64> {
    let n = f.lu.r;
    let mut x = b.to_vec();
    for (j, &p) in f.piv.iter().enumerate() {
        x.swap(j, p);
    }
    for i in 0..n {
        let mut s = x[i];
        for k in 0..i {
            s -= f.lu.at(i, k) * x[k];
        }
        x[i] = s;
    }
    for i in (0..n).rev() {
        let mut s = x[i];
        for k in i + 1..n {
            s -= f.lu.at(i, k) * x[k];
        }
        x[i] = s / f.lu.at(i, i);
    }
    x
}

fn lu_inverse(f: &Lu) -> Dense {
    let n = f.lu.r;
    let mut inv = Dense::zeros(n, n);
    for j in 0..n {
        let mut e = vec![0.0; n];
        e[j] = 1.0;
        let x = lu_solve(f, &e);
        for i in 0..n {
            inv.set(i, j, x[i]);
        }
    }
    inv
}

/// `x.SolveVec(a, b)` for a square a. Err(()) where gonum returns an error (exactly
/// singular or condition number above 1e16).
pub fn solve_square(a: &Dense, b: &[f64]) -> Result<Vec<f64>, ()> {
    let (_, cond) = inverse(a)?;
    let f = lu_factor(a);
    let x = lu_solve(&f, b);
    if cond > CONDITION_TOLERANCE {
        return Err(());
    }
    Ok(x)
}

/// `m.Inverse(a)`: the inverse and its condition number; Err(()) where gonum returns an
/// error that the caller treats as singular.
pub fn inverse(a: &Dense) -> Result<(Dense, f64), ()> {
    let f = lu_factor(a);
    if !f.ok {
        return Err(());
    }
    let inv = lu_inverse(&f);
    let cond = norm1(a) * norm1(&inv);
    if cond.is_nan() || cond.is_infinite() || cond > CONDITION_TOLERANCE {
        return Err(());
    }
    Ok((inv, cond))
}

/// `x.SolveVec(a, b)` for a with more rows than columns: least squares via Householder QR.
pub fn solve_least_squares(a: &Dense, b: &[f64]) -> Result<Vec<f64>, ()> {
    let (m, n) = (a.r, a.c);
    let mut q = a.clone();
    let mut tau = vec![0.0; n];
    for i in 0..n.min(m) {
        // Dlarfg on column i, rows i..m
        let alpha = q.at(i, i);
        let mut xnorm2 = 0.0f64;
        let mut scale = 0.0f64;
        // scaled 2-norm of x = q[i+1.., i]
        for k in i + 1..m {
            let v = q.at(k, i);
            if v != 0.0 {
                let av = v.abs();
                if scale < av {
                    xnorm2 = 1.0 + xnorm2 * (scale / av) * (scale / av);
                    scale = av;
                } else {
                    xnorm2 += (av / scale) * (av / scale);
                }
            }
        }
        let xnorm = scale * xnorm2.sqrt();
        if xnorm == 0.0 {
            tau[i] = 0.0;
        } else {
            let beta = -(alpha.hypot(xnorm)).copysign(alpha);
            tau[i] = (beta - alpha) / beta;
            let s = 1.0 / (alpha - beta);
            for k in i + 1..m {
                let v = q.at(k, i) * s;
                q.set(k, i, v);
            }
            q.set(i, i, beta);
        }
        // apply H_i = I - tau v v^T (v_i = 1) to the trailing columns
        if tau[i] != 0.0 {
            for j in i + 1..n {
                let mut w = q.at(i, j);
                for k in i + 1..m {
                    w += q.at(k, i) * q.at(k, j);
                }
                let tw = tau[i] * w;
                let v = q.at(i, j) - tw;
                q.set(i, j, v);
                for k in i + 1..m {
                    let v = q.at(k, j) - q.at(k, i) * tw;
                    q.set(k, j, v);
                }
            }
        }
    }
    // condition of R
    let mut r = Dense::zeros(n, n);
    for i in 0..n {
        for j in i..n {
            r.set(i, j, q.at(i, j));
        }
    }
    for i in 0..n {
        if r.at(i, i) == 0.0 {
            return Err(());
        }
    }
    // Q^T b
    let mut y = b.to_vec();
    for i in 0..n {
        if tau[i] == 0.0 {
            continue;
        }
        let mut w = y[i];
        for k in i + 1..m {
            w += q.at(k, i) * y[k];
        }
        let tw = tau[i] * w;
        y[i] -= tw;
        for k in i + 1..m {
            y[k] -= q.at(k, i) * tw;
        }
    }
    // R x = y
    let mut x = vec![0.0; n];
    for i in (0..n).rev() {
        let mut s = y[i];
        for k in i + 1..n {
            s -= r.at(i, k) * x[k];
        }
        x[i] = s / r.at(i, i);
    }
    // R^{-1} for the condition number
    let mut rinv = Dense::zeros(n, n);
    for j in 0..n {
        for i in (0..=j).rev() {
            let mut s = if i == j { 1.0 } else { 0.0 };
            for k in i + 1..=j {
                s -= r.at(i, k) * rinv.at(k, j);
            }
            rinv.set(i, j, s / r.at(i, i));
        }
    }
    let cond = norm1(&r) * norm1(&rinv);
    if !(cond <= CONDITION_TOLERANCE) {
        return Err(());
    }
    Ok(x)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solves() {
        let a = Dense { r: 3, c: 3, data: vec![2.0, 1.0, 0.0, 1.0, 3.0, 1.0, 0.0, 1.0, 4.0] };
        let x = solve_square(&a, &[3.0, 5.0, 5.0]).unwrap();
        for (v, w) in x.iter().zip([1.0, 1.0, 1.0]) {
            assert!((v - w).abs() < 1e-12);
        }
        let (inv, _) = inverse(&a).unwrap();
        assert!((inv.at(0, 0) - 11.0 / 18.0).abs() < 1e-12);
        let s = Dense { r: 2, c: 2, data: vec![1.0, 2.0, 2.0, 4.0] };
        assert!(inverse(&s).is_err());
        assert!(solve_square(&s, &[1.0, 1.0]).is_err());
        // least squares: fit y = 1 + 2x
        let a = Dense { r: 4, c: 2, data: vec![1.0, 0.0, 1.0, 1.0, 1.0, 2.0, 1.0, 3.0] };
        let x = solve_least_squares(&a, &[1.0, 3.0, 5.0, 7.0]).unwrap();
        assert!((x[0] - 1.0).abs() < 1e-12 && (x[1] - 2.0).abs() < 1e-12, "{x:?}");
        let rank1 = Dense { r: 3, c: 2, data: vec![1.0, 2.0, 2.0, 4.0, 3.0, 6.0] };
        assert!(solve_least_squares(&rank1, &[1.0, 2.0, 3.0]).is_err());
    }
}
