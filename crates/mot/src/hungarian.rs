/// assign solves the rectangular assignment problem (minimum cost) with the Hungarian
/// algorithm. cost[i][j] >= Inf/2 means "not allowed". It returns for every row the
/// assigned column or -1.
pub fn assign(cost: &[Vec<f64>]) -> Vec<i64> {
    let n = cost.len();
    if n == 0 {
        return Vec::new();
    }
    let m = cost[0].len();
    let mut res = vec![-1i64; n];
    if m == 0 {
        return res;
    }
    // Square matrix of size k with dummy rows/columns.
    let k = n.max(m);
    const BIG: f64 = 1e9;
    let mut a = vec![vec![0.0f64; k + 1]; k + 1];
    for i in 1..=k {
        for j in 1..=k {
            let mut c = BIG;
            if i <= n && j <= m {
                c = cost[i - 1][j - 1].min(BIG);
            }
            a[i][j] = c;
        }
    }
    // e-maxx implementation (1-based).
    let mut u = vec![0.0f64; k + 1];
    let mut v = vec![0.0f64; k + 1];
    let mut p = vec![0usize; k + 1];
    let mut way = vec![0usize; k + 1];
    for i in 1..=k {
        p[0] = i;
        let mut j0 = 0usize;
        let mut minv = vec![f64::INFINITY; k + 1];
        let mut used = vec![false; k + 1];
        loop {
            used[j0] = true;
            let (i0, mut delta, mut j1) = (p[j0], f64::INFINITY, 0usize);
            for j in 1..=k {
                if !used[j] {
                    let cur = a[i0][j] - u[i0] - v[j];
                    if cur < minv[j] {
                        minv[j] = cur;
                        way[j] = j0;
                    }
                    if minv[j] < delta {
                        delta = minv[j];
                        j1 = j;
                    }
                }
            }
            for j in 0..=k {
                if used[j] {
                    u[p[j]] += delta;
                    v[j] -= delta;
                } else {
                    minv[j] -= delta;
                }
            }
            j0 = j1;
            if p[j0] == 0 {
                break;
            }
        }
        loop {
            let j1 = way[j0];
            p[j0] = p[j1];
            j0 = j1;
            if j0 == 0 {
                break;
            }
        }
    }
    for j in 1..=k {
        let i = p[j];
        if i >= 1 && i <= n && j <= m && cost[i - 1][j - 1] < BIG / 2.0 {
            res[i - 1] = (j - 1) as i64;
        }
    }
    res
}
