//! Ports of the libc++ algorithms whose element order leaks into OpenCV results
//! (`std::nth_element`, `std::partition` for random access iterators), from the libc++
//! headers of the Apple clang that built the reference OpenCV.

/// libc++ `__sort3` (non-branchless variant); returns whether something was swapped.
fn sort3<T>(v: &mut [T], x: usize, y: usize, z: usize, c: &impl Fn(&T, &T) -> bool) -> bool {
    if !c(&v[y], &v[x]) {
        if !c(&v[z], &v[y]) {
            return false;
        }
        v.swap(y, z);
        if c(&v[y], &v[x]) {
            v.swap(x, y);
        }
        return true;
    }
    if c(&v[z], &v[y]) {
        v.swap(x, z);
        return true;
    }
    v.swap(x, y);
    if c(&v[z], &v[y]) {
        v.swap(y, z);
    }
    true
}

/// libc++ `__selection_sort`.
fn selection_sort<T>(v: &mut [T], first: usize, last: usize, c: &impl Fn(&T, &T) -> bool) {
    let lm1 = last - 1;
    let mut f = first;
    while f != lm1 {
        // __min_element: first minimum
        let mut m = f;
        for i in f + 1..last {
            if c(&v[i], &v[m]) {
                m = i;
            }
        }
        if m != f {
            v.swap(f, m);
        }
        f += 1;
    }
}

/// libc++ `std::nth_element(first, first + nth, last, comp)` on the whole slice.
#[allow(unused_assignments)]
pub fn nth_element<T>(v: &mut [T], nth: usize, c: impl Fn(&T, &T) -> bool) {
    let c = &c;
    let mut first = 0usize;
    let mut last = v.len();
    const LIMIT: usize = 7;
    loop {
        if nth == last {
            return;
        }
        let len = last - first;
        match len {
            0 | 1 => return,
            2 => {
                if c(&v[last - 1], &v[first]) {
                    v.swap(first, last - 1);
                }
                return;
            }
            3 => {
                sort3(v, first, first + 1, last - 1, c);
                return;
            }
            _ => {}
        }
        if len <= LIMIT {
            selection_sort(v, first, last, c);
            return;
        }
        let mut m = first + len / 2;
        let lm1 = last - 1;
        let mut n_swaps = sort3(v, first, m, lm1, c) as u32;
        let mut i = first;
        let mut j = lm1;
        if !c(&v[i], &v[m]) {
            // __nth_element_find_guard
            let found = loop {
                j -= 1;
                if i == j {
                    break false;
                }
                if c(&v[j], &v[m]) {
                    break true;
                }
            };
            if found {
                v.swap(i, j);
                n_swaps += 1;
            } else {
                i += 1;
                j = last;
                j -= 1;
                if !c(&v[first], &v[j]) {
                    loop {
                        if i == j {
                            return;
                        } else if c(&v[first], &v[i]) {
                            v.swap(i, j);
                            n_swaps += 1;
                            i += 1;
                            break;
                        }
                        i += 1;
                    }
                }
                if i == j {
                    return;
                }
                loop {
                    while !c(&v[first], &v[i]) {
                        i += 1;
                    }
                    loop {
                        j -= 1;
                        if !c(&v[first], &v[j]) {
                            break;
                        }
                    }
                    if i >= j {
                        break;
                    }
                    v.swap(i, j);
                    n_swaps += 1;
                    i += 1;
                }
                if nth < i {
                    return;
                }
                first = i;
                continue;
            }
        }
        i += 1;
        if i < j {
            loop {
                while c(&v[i], &v[m]) {
                    i += 1;
                }
                loop {
                    j -= 1;
                    if c(&v[j], &v[m]) {
                        break;
                    }
                }
                if i >= j {
                    break;
                }
                v.swap(i, j);
                n_swaps += 1;
                if m == i {
                    m = j;
                }
                i += 1;
            }
        }
        if i != m && c(&v[m], &v[i]) {
            v.swap(i, m);
            n_swaps += 1;
        }
        if nth == i {
            return;
        }
        if n_swaps == 0 {
            if nth < i {
                let (mut jj, mut mm) = (first, first);
                let sorted = loop {
                    jj += 1;
                    if jj == i {
                        break true;
                    }
                    if c(&v[jj], &v[mm]) {
                        break false;
                    }
                    mm = jj;
                };
                if sorted {
                    return;
                }
            } else {
                let (mut jj, mut mm) = (i, i);
                let sorted = loop {
                    jj += 1;
                    if jj == last {
                        break true;
                    }
                    if c(&v[jj], &v[mm]) {
                        break false;
                    }
                    mm = jj;
                };
                if sorted {
                    return;
                }
            }
        }
        if nth < i {
            last = i;
        } else {
            i += 1;
            first = i;
        }
    }
}

/// libc++ `std::partition` (bidirectional variant) on `v[first..]`; returns the index of
/// the first element of the second group.
pub fn partition<T>(v: &mut [T], first: usize, pred: impl Fn(&T) -> bool) -> usize {
    let mut f = first;
    let mut l = v.len();
    loop {
        loop {
            if f == l {
                return f;
            }
            if !pred(&v[f]) {
                break;
            }
            f += 1;
        }
        loop {
            l -= 1;
            if f == l {
                return f;
            }
            if pred(&v[l]) {
                break;
            }
        }
        v.swap(f, l);
        f += 1;
    }
}
