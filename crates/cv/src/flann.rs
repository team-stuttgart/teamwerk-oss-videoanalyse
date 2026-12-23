//! FLANN randomized KD-tree matching as hb's `matchFlannBridge` (`hb_match_flann` in
//! `internal/vision/cvbridge.cpp`) does it: `FlannBasedMatcher(KDTreeIndexParams(trees),
//! SearchParams(checks))`, `knnMatch(a, b, k = 2)`, Lowe's ratio test. Ported from
//! OpenCV 4.13 `modules/flann` (`kdtree_index.h`, `result_set.h`, `heap.h`, `dist.h`) and
//! `features2d/src/matchers.cpp`.
//!
//! **Randomness.** The KD-tree build draws from OpenCV's *thread-local* `cv::theRNG()`
//! (`cv::randShuffle` of the index permutation per tree, `rand_int` for the split
//! dimension), which starts at state `0xffffffff` on every new thread and is never
//! reseeded. In addition the best-bin-first heap is a per-thread pooled vector whose
//! capacity is the largest train set seen on that thread. The OpenCV result therefore
//! depends on which OS thread ran the call and on everything that thread matched before;
//! [`FlannState`] carries exactly this state, so a call sequence on one thread is
//! reproduced bit for bit.

// Index loops and negated float comparisons mirror the C++ code (NaN semantics).
#![allow(clippy::needless_range_loop, clippy::neg_cmp_op_on_partial_ord)]

use crate::mat::MatF32;
use std::cell::RefCell;

/// `cv::RNG` (multiply-with-carry).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CvRng {
    pub state: u64,
}

impl Default for CvRng {
    fn default() -> Self {
        CvRng { state: 0xffff_ffff }
    }
}

impl CvRng {
    /// `cv::RNG(seed)`.
    pub fn new(seed: u64) -> Self {
        CvRng {
            state: if seed == 0 { 0xffff_ffff } else { seed },
        }
    }
    /// `RNG::next()`.
    #[inline]
    pub fn next(&mut self) -> u32 {
        self.state = (self.state as u32 as u64)
            .wrapping_mul(4_164_903_690)
            .wrapping_add(self.state >> 32);
        self.state as u32
    }
}

/// The per-thread OpenCV state FLANN depends on (see the module documentation).
#[derive(Clone, Copy, Debug, Default)]
pub struct FlannState {
    /// `cv::theRNG()` of the thread.
    pub rng: CvRng,
    /// Capacity of the thread's pooled search heap (largest train set so far).
    pub heap_capacity: usize,
}

const SAMPLE_MEAN: usize = 100;
const RAND_DIM: usize = 5;

#[derive(Clone, Copy)]
struct Node {
    divfeat: i32,
    divval: f32,
    child1: u32, // u32::MAX = leaf
    child2: u32,
}

/// A built `KDTreeIndex<L2<float>>`.
pub struct KdTreeIndex<'a> {
    data: &'a [f32],
    veclen: usize,
    size: usize,
    nodes: Vec<Node>,
    roots: Vec<u32>,
}

/// `cvflann::rand_int(high)` on `cv::theRNG()`.
fn rand_int(rng: &mut CvRng, high: i32) -> i32 {
    let r = (rng.next() & 0x7fff_ffff) as f64;
    (high as f64 * (r / (i32::MAX as f64 + 1.0))) as i32
}

/// `cv::randShuffle(vector<int>)`.
fn rand_shuffle(v: &mut [i32], rng: &mut CvRng) {
    let sz = v.len() as u32;
    for i in 0..sz {
        let j = rng.next() % sz;
        v.swap(j as usize, i as usize);
    }
}

/// `L2<float>::operator()` (unrolled by 4, clang-contracted).
#[inline]
fn l2(a: &[f32], b: &[f32]) -> f32 {
    let n = a.len();
    let mut result = 0f32;
    let mut i = 0;
    while i + 3 < n {
        let d0 = a[i] - b[i];
        let d1 = a[i + 1] - b[i + 1];
        let d2 = a[i + 2] - b[i + 2];
        let d3 = a[i + 3] - b[i + 3];
        let s = d3.mul_add(d3, d2.mul_add(d2, d0.mul_add(d0, d1 * d1)));
        result += s;
        i += 4;
    }
    while i < n {
        let d0 = a[i] - b[i];
        result = d0.mul_add(d0, result);
        i += 1;
    }
    result
}

impl<'a> KdTreeIndex<'a> {
    fn row(&self, i: usize) -> &[f32] {
        &self.data[i * self.veclen..(i + 1) * self.veclen]
    }

    /// `KDTreeIndex(data, KDTreeIndexParams(trees)).buildIndex()`.
    pub fn build(data: &'a [f32], veclen: usize, trees: usize, rng: &mut CvRng) -> Self {
        let size = data.len() / veclen;
        let mut idx = KdTreeIndex {
            data,
            veclen,
            size,
            nodes: Vec::with_capacity(trees * 2 * size),
            roots: Vec::with_capacity(trees),
        };
        let mut vind: Vec<i32> = (0..size as i32).collect();
        let mut mean = vec![0f32; veclen];
        let mut var = vec![0f32; veclen];
        for _ in 0..trees {
            rand_shuffle(&mut vind, rng);
            let root = idx.divide_tree(&mut vind, rng, &mut mean, &mut var);
            idx.roots.push(root);
        }
        idx
    }

    fn divide_tree(
        &mut self,
        ind: &mut [i32],
        rng: &mut CvRng,
        mean: &mut [f32],
        var: &mut [f32],
    ) -> u32 {
        let me = self.nodes.len() as u32;
        self.nodes.push(Node {
            divfeat: 0,
            divval: 0.0,
            child1: u32::MAX,
            child2: u32::MAX,
        });
        if ind.len() == 1 {
            self.nodes[me as usize].divfeat = ind[0];
            return me;
        }
        let (index, cutfeat, cutval) = self.mean_split(ind, rng, mean, var);
        let (a, b) = ind.split_at_mut(index);
        let c1 = self.divide_tree(a, rng, mean, var);
        let c2 = self.divide_tree(b, rng, mean, var);
        self.nodes[me as usize] = Node {
            divfeat: cutfeat as i32,
            divval: cutval,
            child1: c1,
            child2: c2,
        };
        me
    }

    fn mean_split(
        &self,
        ind: &mut [i32],
        rng: &mut CvRng,
        mean: &mut [f32],
        var: &mut [f32],
    ) -> (usize, usize, f32) {
        let count = ind.len();
        mean.iter_mut().for_each(|v| *v = 0.0);
        var.iter_mut().for_each(|v| *v = 0.0);
        let cnt = (SAMPLE_MEAN + 1).min(count);
        for &j in &ind[..cnt] {
            let v = self.row(j as usize);
            for k in 0..self.veclen {
                mean[k] += v[k];
            }
        }
        for m in mean.iter_mut() {
            *m /= cnt as f32;
        }
        for &j in &ind[..cnt] {
            let v = self.row(j as usize);
            for k in 0..self.veclen {
                let d = v[k] - mean[k];
                var[k] = d.mul_add(d, var[k]);
            }
        }
        // selectDivision
        let mut num = 0usize;
        let mut topind = [0usize; RAND_DIM];
        for i in 0..self.veclen {
            if num < RAND_DIM || var[i] > var[topind[num - 1]] {
                if num < RAND_DIM {
                    topind[num] = i;
                    num += 1;
                } else {
                    topind[num - 1] = i;
                }
                let mut j = num - 1;
                while j > 0 && var[topind[j]] > var[topind[j - 1]] {
                    topind.swap(j, j - 1);
                    j -= 1;
                }
            }
        }
        let cutfeat = topind[rand_int(rng, num as i32) as usize];
        let cutval = mean[cutfeat];
        // planeSplit
        let val = |i: i32| self.data[i as usize * self.veclen + cutfeat];
        let mut left = 0isize;
        let mut right = count as isize - 1;
        loop {
            while left <= right && val(ind[left as usize]) < cutval {
                left += 1;
            }
            while left <= right && val(ind[right as usize]) >= cutval {
                right -= 1;
            }
            if left > right {
                break;
            }
            ind.swap(left as usize, right as usize);
            left += 1;
            right -= 1;
        }
        let lim1 = left as usize;
        right = count as isize - 1;
        loop {
            while left <= right && val(ind[left as usize]) <= cutval {
                left += 1;
            }
            while left <= right && val(ind[right as usize]) > cutval {
                right -= 1;
            }
            if left > right {
                break;
            }
            ind.swap(left as usize, right as usize);
            left += 1;
            right -= 1;
        }
        let lim2 = left as usize;
        let mut index = if lim1 > count / 2 {
            lim1
        } else if lim2 < count / 2 {
            lim2
        } else {
            count / 2
        };
        if lim1 == count || lim2 == 0 {
            index = count / 2;
        }
        (index, cutfeat, cutval)
    }

    /// `knnSearch` of one query (KNNUniqueResultSet, sorted): up to `knn` `(index, dist²)`.
    pub fn knn_search(
        &self,
        vec: &[f32],
        knn: usize,
        checks: i32,
        heap_capacity: usize,
    ) -> Vec<(i32, f32)> {
        let mut s = Search {
            idx: self,
            vec,
            knn,
            res: Vec::with_capacity(knn + 1),
            worst: f32::MAX,
            full: false,
            checked: vec![false; self.size],
            check_count: 0,
            max_check: checks,
            heap: Vec::new(),
            heap_cap: heap_capacity,
        };
        for &root in &self.roots {
            s.search_level(root, 0.0);
            if s.check_count >= s.max_check && s.full {
                break;
            }
        }
        while let Some((node, mindist)) = s.pop_min() {
            if !(s.check_count < s.max_check || !s.full) {
                break;
            }
            s.search_level(node, mindist);
        }
        assert!(s.full, "FLANN: result set not full");
        s.res.iter().map(|&(d, i)| (i as i32, d)).collect()
    }
}

struct Search<'s, 'a> {
    idx: &'s KdTreeIndex<'a>,
    vec: &'s [f32],
    knn: usize,
    res: Vec<(f32, u32)>, // sorted by (dist, index)
    worst: f32,
    full: bool,
    checked: Vec<bool>,
    check_count: i32,
    max_check: i32,
    heap: Vec<(u32, f32)>, // libc++ heap with greater<> on mindist
    heap_cap: usize,
}

impl Search<'_, '_> {
    /// `KNNUniqueResultSet::addPoint`.
    fn add_point(&mut self, dist: f32, index: u32) {
        if dist >= self.worst {
            return;
        }
        let key = (dist, index);
        let pos = self
            .res
            .iter()
            .position(|&e| e.0 > key.0 || (e.0 == key.0 && e.1 > key.1))
            .unwrap_or(self.res.len());
        if pos > 0 && self.res[pos - 1] == key {
            return;
        }
        self.res.insert(pos, key);
        if self.full {
            if self.res.len() > self.knn {
                self.res.pop();
                self.worst = self.res.last().unwrap().0;
            }
        } else if self.res.len() == self.knn {
            self.full = true;
            self.worst = self.res.last().unwrap().0;
        }
    }

    /// `Heap::insert` (libc++ `push_heap` with `greater`).
    fn insert(&mut self, node: u32, mindist: f32) {
        if self.heap.len() == self.heap_cap {
            return;
        }
        self.heap.push((node, mindist));
        // __sift_up with comp = greater: comp(a, b) = b.mindist < a.mindist
        let comp = |a: &(u32, f32), b: &(u32, f32)| b.1 < a.1;
        let h = &mut self.heap;
        let mut len = h.len();
        if len > 1 {
            len = (len - 2) / 2;
            let mut ptr = len;
            let mut last = h.len() - 1;
            if comp(&h[ptr], &h[last]) {
                let t = h[last];
                loop {
                    h[last] = h[ptr];
                    last = ptr;
                    if len == 0 {
                        break;
                    }
                    len = (len - 1) / 2;
                    ptr = len;
                    if !comp(&h[ptr], &t) {
                        break;
                    }
                }
                h[last] = t;
            }
        }
    }

    /// `Heap::popMin` (libc++ `pop_heap`: Floyd sift-down + sift-up).
    fn pop_min(&mut self) -> Option<(u32, f32)> {
        if self.heap.is_empty() {
            return None;
        }
        let comp = |a: &(u32, f32), b: &(u32, f32)| b.1 < a.1;
        let h = &mut self.heap;
        let top = h[0];
        let len = h.len();
        if len > 1 {
            // __floyd_sift_down
            let mut hole = 0usize;
            let mut child = 0usize;
            loop {
                child = 2 * child + 1;
                let mut ci = child;
                if child + 1 < len && comp(&h[ci], &h[ci + 1]) {
                    ci += 1;
                    child += 1;
                }
                h[hole] = h[ci];
                hole = ci;
                if child > (len - 2) / 2 {
                    break;
                }
            }
            let last = len - 1;
            if hole == last {
                h[hole] = top;
            } else {
                h[hole] = h[last];
                h[last] = top;
                // __sift_up(first, hole + 1)
                let mut l = hole + 1;
                if l > 1 {
                    l = (l - 2) / 2;
                    let mut ptr = l;
                    let mut lst = hole;
                    if comp(&h[ptr], &h[lst]) {
                        let t = h[lst];
                        loop {
                            h[lst] = h[ptr];
                            lst = ptr;
                            if l == 0 {
                                break;
                            }
                            l = (l - 1) / 2;
                            ptr = l;
                            if !comp(&h[ptr], &t) {
                                break;
                            }
                        }
                        h[lst] = t;
                    }
                }
            }
        }
        h.pop();
        Some(top)
    }

    fn search_level(&mut self, node: u32, mindist: f32) {
        if self.worst < mindist {
            return;
        }
        let n = self.idx.nodes[node as usize];
        if n.child1 == u32::MAX && n.child2 == u32::MAX {
            let index = n.divfeat as usize;
            if self.checked[index] || (self.check_count >= self.max_check && self.full) {
                return;
            }
            self.checked[index] = true;
            self.check_count += 1;
            let dist = l2(self.idx.row(index), self.vec);
            self.add_point(dist, index as u32);
            return;
        }
        let val = self.vec[n.divfeat as usize];
        let diff = val - n.divval;
        let (best, other) = if diff < 0.0 {
            (n.child1, n.child2)
        } else {
            (n.child2, n.child1)
        };
        let d = val - n.divval;
        let new_distsq = mindist + d * d;
        if new_distsq * 1.0 < self.worst || !self.full {
            self.insert(other, new_distsq);
        }
        self.search_level(best, mindist);
    }
}

/// One `knnMatch` result: `(trainIdx, distance)` per neighbour (distance = sqrt of the
/// squared L2 distance, as `FlannBasedMatcher::convertToDMatches`).
pub type KnnMatch = Vec<(i32, f32)>;

/// `FlannBasedMatcher(KDTreeIndexParams(trees), SearchParams(checks)).knnMatch(query,
/// train, k)` with an explicit thread state.
pub fn flann_knn_match(
    query: &MatF32,
    train: &MatF32,
    trees: usize,
    checks: i32,
    k: usize,
    state: &mut FlannState,
) -> Vec<KnnMatch> {
    assert_eq!(query.cols(), train.cols(), "FLANN: descriptor sizes differ");
    let veclen = train.cols();
    let index = KdTreeIndex::build(train.data(), veclen, trees, &mut state.rng);
    state.heap_capacity = state.heap_capacity.max(train.rows());
    // The searches only read the index (the random state is used by the build alone), so
    // blocks of queries run in parallel with the same result.
    let cap = state.heap_capacity;
    let search = |i: usize| -> KnnMatch {
        index.knn_search(query.row(i), k, checks, cap).into_iter().map(|(idx, d)| (idx, d.sqrt())).collect()
    };
    let n = query.rows();
    let (per, threads) = crate::par::blocks(n, crate::par::threads(), KNN_MIN_QUERIES);
    if threads <= 1 {
        return (0..n).map(search).collect();
    }
    let mut out: Vec<KnnMatch> = vec![Vec::new(); n];
    crate::par::each(out.chunks_mut(per).enumerate(), threads, |(b, block)| {
        for (j, m) in block.iter_mut().enumerate() {
            *m = search(b * per + j);
        }
    });
    out
}

/// Fewest queries per thread of the parallel search.
const KNN_MIN_QUERIES: usize = 64;

/// `hb_match_flann`: FLANN 2-NN matches of `a` (query) in `b` (train) passing Lowe's ratio
/// test, at most `cap`; returns `(queryIdx, trainIdx)` lists.
pub fn match_flann_with_state(
    a: &MatF32,
    b: &MatF32,
    trees: usize,
    checks: i32,
    ratio: f64,
    cap: usize,
    state: &mut FlannState,
) -> (Vec<i32>, Vec<i32>) {
    if a.rows() < 2 || b.rows() < 2 {
        return (Vec::new(), Vec::new());
    }
    let knn = flann_knn_match(a, b, trees, checks, 2, state);
    let (mut ia, mut ib) = (Vec::new(), Vec::new());
    for (q, m) in knn.iter().enumerate() {
        if ia.len() >= cap {
            break;
        }
        if m.len() == 2 && (m[0].1 as f64) < ratio * m[1].1 as f64 {
            ia.push(q as i32);
            ib.push(m[0].0);
        }
    }
    (ia, ib)
}

thread_local! {
    static STATE: RefCell<FlannState> = RefCell::new(FlannState::default());
}

/// The calling thread's state used by [`match_flann`]. With [`set_thread_state`] a
/// sequence of calls can move to another thread and back with the same results.
pub fn thread_state() -> FlannState {
    STATE.with(|s| *s.borrow())
}

/// Sets the calling thread's state used by [`match_flann`] (see [`thread_state`]).
pub fn set_thread_state(st: FlannState) {
    STATE.with(|s| *s.borrow_mut() = st);
}

/// [`match_flann_with_state`] with a per-thread state that starts like a fresh OpenCV thread
/// (the behaviour of the Go tool when all matching runs on one OS thread).
pub fn match_flann(
    a: &MatF32,
    b: &MatF32,
    trees: usize,
    checks: i32,
    ratio: f64,
    cap: usize,
) -> (Vec<i32>, Vec<i32>) {
    STATE.with(|s| match_flann_with_state(a, b, trees, checks, ratio, cap, &mut s.borrow_mut()))
}
