//! Go's unstable sort (pattern-defeating quicksort from sort/zsortfunc.go), so that elements
//! that compare equal end up in the same order as in the Go implementation.
//!
//! * `sort.Slice(x, less)` → [`slice`]
//! * `slices.SortFunc(x, cmp)` → [`sort_func`]
//! * `sort.SliceStable` / `slices.SortStableFunc` → Rust's stable `sort_by` (same result).
//! * `sort.Ints`, `sort.Strings`, `slices.Sort`: equal elements are indistinguishable, any
//!   sort works (floats: see `hb_la::sort_floats` for NaN order).

/// `sort.Slice(v, less)`; `less(a, b)` reports whether a sorts before b.
pub fn slice<T, F: FnMut(&T, &T) -> bool>(v: &mut [T], mut less: F) {
    let n = v.len();
    let limit = bits_len(n);
    pdqsort(v, &mut less, 0, n, limit);
}

/// `slices.SortFunc(v, cmp)` with a Go-style comparison (negative = a before b).
pub fn sort_func<T, F: FnMut(&T, &T) -> i32>(v: &mut [T], mut cmp: F) {
    slice(v, |a, b| cmp(a, b) < 0);
}

/// `slices.SortFunc` with an `Ordering` comparison.
pub fn sort_by<T, F: FnMut(&T, &T) -> std::cmp::Ordering>(v: &mut [T], mut cmp: F) {
    slice(v, |a, b| cmp(a, b) == std::cmp::Ordering::Less);
}

fn bits_len(n: usize) -> usize {
    (usize::BITS - n.leading_zeros()) as usize
}

#[derive(PartialEq, Eq, Clone, Copy)]
enum Hint {
    Unknown,
    Increasing,
    Decreasing,
}

fn insertion_sort<T, F: FnMut(&T, &T) -> bool>(v: &mut [T], less: &mut F, a: usize, b: usize) {
    for i in a + 1..b {
        let mut j = i;
        while j > a && less(&v[j], &v[j - 1]) {
            v.swap(j, j - 1);
            j -= 1;
        }
    }
}

fn sift_down<T, F: FnMut(&T, &T) -> bool>(v: &mut [T], less: &mut F, lo: usize, hi: usize, first: usize) {
    let mut root = lo;
    loop {
        let mut child = 2 * root + 1;
        if child >= hi {
            break;
        }
        if child + 1 < hi && less(&v[first + child], &v[first + child + 1]) {
            child += 1;
        }
        if !less(&v[first + root], &v[first + child]) {
            return;
        }
        v.swap(first + root, first + child);
        root = child;
    }
}

fn heap_sort<T, F: FnMut(&T, &T) -> bool>(v: &mut [T], less: &mut F, a: usize, b: usize) {
    let first = a;
    let lo = 0;
    let hi = b - a;
    let mut i = (hi as isize - 1) / 2;
    while i >= 0 {
        sift_down(v, less, i as usize, hi, first);
        i -= 1;
    }
    let mut i = hi as isize - 1;
    while i >= 0 {
        v.swap(first, first + i as usize);
        sift_down(v, less, lo, i as usize, first);
        i -= 1;
    }
}

fn pdqsort<T, F: FnMut(&T, &T) -> bool>(v: &mut [T], less: &mut F, mut a: usize, mut b: usize, mut limit: usize) {
    const MAX_INSERTION: usize = 12;
    let mut was_balanced = true;
    let mut was_partitioned = true;
    loop {
        let length = b - a;
        if length <= MAX_INSERTION {
            insertion_sort(v, less, a, b);
            return;
        }
        if limit == 0 {
            heap_sort(v, less, a, b);
            return;
        }
        if !was_balanced {
            break_patterns(v, a, b);
            limit -= 1;
        }
        let (mut pivot, mut hint) = choose_pivot(v, less, a, b);
        if hint == Hint::Decreasing {
            reverse_range(v, a, b);
            pivot = (b - 1) - (pivot - a);
            hint = Hint::Increasing;
        }
        if was_balanced && was_partitioned && hint == Hint::Increasing && partial_insertion_sort(v, less, a, b) {
            return;
        }
        if a > 0 && !less(&v[a - 1], &v[pivot]) {
            let mid = partition_equal(v, less, a, b, pivot);
            a = mid;
            continue;
        }
        let (mid, already) = partition(v, less, a, b, pivot);
        was_partitioned = already;
        let (left_len, right_len) = (mid - a, b - mid);
        let balance_threshold = length / 8;
        if left_len < right_len {
            was_balanced = left_len >= balance_threshold;
            pdqsort(v, less, a, mid, limit);
            a = mid + 1;
        } else {
            was_balanced = right_len >= balance_threshold;
            pdqsort(v, less, mid + 1, b, limit);
            b = mid;
        }
    }
}

fn partition<T, F: FnMut(&T, &T) -> bool>(v: &mut [T], less: &mut F, a: usize, b: usize, pivot: usize) -> (usize, bool) {
    v.swap(a, pivot);
    let (mut i, mut j) = (a as isize + 1, b as isize - 1);
    while i <= j && less(&v[i as usize], &v[a]) {
        i += 1;
    }
    while i <= j && !less(&v[j as usize], &v[a]) {
        j -= 1;
    }
    if i > j {
        v.swap(j as usize, a);
        return (j as usize, true);
    }
    v.swap(i as usize, j as usize);
    i += 1;
    j -= 1;
    loop {
        while i <= j && less(&v[i as usize], &v[a]) {
            i += 1;
        }
        while i <= j && !less(&v[j as usize], &v[a]) {
            j -= 1;
        }
        if i > j {
            break;
        }
        v.swap(i as usize, j as usize);
        i += 1;
        j -= 1;
    }
    v.swap(j as usize, a);
    (j as usize, false)
}

fn partition_equal<T, F: FnMut(&T, &T) -> bool>(v: &mut [T], less: &mut F, a: usize, b: usize, pivot: usize) -> usize {
    v.swap(a, pivot);
    let (mut i, mut j) = (a as isize + 1, b as isize - 1);
    loop {
        while i <= j && !less(&v[a], &v[i as usize]) {
            i += 1;
        }
        while i <= j && less(&v[a], &v[j as usize]) {
            j -= 1;
        }
        if i > j {
            break;
        }
        v.swap(i as usize, j as usize);
        i += 1;
        j -= 1;
    }
    i as usize
}

fn partial_insertion_sort<T, F: FnMut(&T, &T) -> bool>(v: &mut [T], less: &mut F, a: usize, b: usize) -> bool {
    const MAX_STEPS: usize = 5;
    const SHORTEST_SHIFTING: usize = 50;
    let mut i = a + 1;
    for _ in 0..MAX_STEPS {
        while i < b && !less(&v[i], &v[i - 1]) {
            i += 1;
        }
        if i == b {
            return true;
        }
        if b - a < SHORTEST_SHIFTING {
            return false;
        }
        v.swap(i, i - 1);
        if i - a >= 2 {
            let mut j = i - 1;
            while j >= 1 {
                if !less(&v[j], &v[j - 1]) {
                    break;
                }
                v.swap(j, j - 1);
                j -= 1;
            }
        }
        if b - i >= 2 {
            for j in i + 1..b {
                if !less(&v[j], &v[j - 1]) {
                    break;
                }
                v.swap(j, j - 1);
            }
        }
    }
    false
}

fn break_patterns<T>(v: &mut [T], a: usize, b: usize) {
    let length = b - a;
    if length >= 8 {
        let mut random = length as u64;
        let modulus = 1usize << bits_len(length);
        let start = a + (length / 4) * 2 - 1;
        for idx in start..=a + (length / 4) * 2 + 1 {
            random ^= random << 13;
            random ^= random >> 7;
            random ^= random << 17;
            let mut other = (random as usize) & (modulus - 1);
            if other >= length {
                other -= length;
            }
            v.swap(idx, a + other);
        }
    }
}

fn choose_pivot<T, F: FnMut(&T, &T) -> bool>(v: &mut [T], less: &mut F, a: usize, b: usize) -> (usize, Hint) {
    const SHORTEST_NINTHER: usize = 50;
    const MAX_SWAPS: usize = 4 * 3;
    let l = b - a;
    let mut swaps = 0;
    let mut i = a + l / 4;
    let mut j = a + l / 4 * 2;
    let mut k = a + l / 4 * 3;
    if l >= 8 {
        if l >= SHORTEST_NINTHER {
            i = median(v, less, i - 1, i, i + 1, &mut swaps);
            j = median(v, less, j - 1, j, j + 1, &mut swaps);
            k = median(v, less, k - 1, k, k + 1, &mut swaps);
        }
        j = median(v, less, i, j, k, &mut swaps);
    }
    match swaps {
        0 => (j, Hint::Increasing),
        MAX_SWAPS => (j, Hint::Decreasing),
        _ => (j, Hint::Unknown),
    }
}

fn order2<T, F: FnMut(&T, &T) -> bool>(v: &[T], less: &mut F, a: usize, b: usize, swaps: &mut usize) -> (usize, usize) {
    if less(&v[b], &v[a]) {
        *swaps += 1;
        return (b, a);
    }
    (a, b)
}

fn median<T, F: FnMut(&T, &T) -> bool>(v: &[T], less: &mut F, a: usize, b: usize, c: usize, swaps: &mut usize) -> usize {
    let (a, b) = order2(v, less, a, b, swaps);
    let (b, c) = order2(v, less, b, c, swaps);
    let _ = c;
    let (_a, b) = order2(v, less, a, b, swaps);
    b
}

fn reverse_range<T>(v: &mut [T], a: usize, b: usize) {
    v[a..b].reverse();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Order of (key, original index) after sort.Slice by key, computed with Go 1.27:
    /// keys := i*7 % 5 for i in 0..40; sort.Slice by key only.
    #[test]
    fn matches_go_tie_order() {
        let mut v: Vec<(i32, usize)> = (0..40).map(|i| ((i * 7 % 5) as i32, i)).collect();
        slice(&mut v, |a, b| a.0 < b.0);
        let idx: Vec<usize> = v.iter().map(|x| x.1).collect();
        assert_eq!(idx, GO_ORDER.to_vec());
        // sorted
        assert!(v.windows(2).all(|w| w[0].0 <= w[1].0));
    }

    const GO_ORDER: [usize; 40] = include!("sort_go_order.txt");

    #[test]
    fn matches_go_large() {
        let mut x = 99u64;
        let mut w: Vec<(u64, u64)> = (0..1000u64)
            .map(|i| {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                (x % 37, i)
            })
            .collect();
        slice(&mut w, |a, b| a.0 < b.0);
        let mut h: u64 = 0;
        for e in &w {
            h = (h * 31 + e.1) % 1_000_000_007;
        }
        assert_eq!(h, 318695696);
    }

    #[test]
    fn sorts_random() {
        let mut x = 12345u64;
        let mut v: Vec<u64> = (0..1000)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                x % 100
            })
            .collect();
        let mut w = v.clone();
        slice(&mut v, |a, b| a < b);
        w.sort();
        assert_eq!(v, w);
    }
}
