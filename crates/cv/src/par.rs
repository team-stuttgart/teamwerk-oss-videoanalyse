//! Parallel loops whose parts do not depend on each other: the result is the same as with
//! one loop. The work is cut into more blocks than threads and each thread takes the next
//! free block, so fast cores take more of it (Apple silicon mixes performance and
//! efficiency cores; with one equal block per thread every loop waited for the slowest).

use std::sync::Mutex;

/// Pixels per thread below which [`rows`] stays on the calling thread (spawning costs
/// more than it saves).
const MIN_PX_PER_THREAD: usize = 32 * 1024;

/// Blocks per thread.
const BLOCKS_PER_THREAD: usize = 4;

/// The number of threads for parallel loops (all cores).
pub fn threads() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get())
}

/// each calls `f` for every item of `items` on up to `threads` threads, each taking the
/// next item when done with one.
pub fn each<I>(items: I, threads: usize, f: impl Fn(I::Item) + Sync)
where
    I: Iterator + Send,
    I::Item: Send,
{
    if threads <= 1 {
        items.for_each(f);
        return;
    }
    let items = Mutex::new(items);
    std::thread::scope(|sc| {
        for _ in 0..threads {
            sc.spawn(|| {
                loop {
                    let item = items.lock().unwrap_or_else(|e| e.into_inner()).next();
                    match item {
                        Some(x) => f(x),
                        None => return,
                    }
                }
            });
        }
    });
}

/// blocks splits `n` items for `threads` threads into blocks of at least `min` items:
/// (block length, threads to use).
pub fn blocks(n: usize, threads: usize, min: usize) -> (usize, usize) {
    let threads = threads.min(n / min.max(1)).max(1);
    if threads == 1 {
        return (n.max(1), 1);
    }
    (n.div_ceil(threads * BLOCKS_PER_THREAD).max(min.max(1)), threads)
}

/// rows calls `f(y0, block)` for consecutive blocks of whole rows of `out` (rows of `w`
/// values; `block` starts at row `y0`), on several threads for large images.
pub fn rows<T: Send>(out: &mut [T], w: usize, f: impl Fn(usize, &mut [T]) + Sync) {
    rows_min(out, w, MIN_PX_PER_THREAD, f)
}

/// [`rows`] with at least `min_per_thread` values per thread.
pub fn rows_min<T: Send>(out: &mut [T], w: usize, min_per_thread: usize, f: impl Fn(usize, &mut [T]) + Sync) {
    let h = if w == 0 { 0 } else { out.len() / w };
    let threads = threads().min((w * h) / min_per_thread.max(1)).min(h);
    if threads <= 1 {
        f(0, out);
        return;
    }
    let per = h.div_ceil(threads * BLOCKS_PER_THREAD);
    each(out.chunks_mut(per * w).enumerate(), threads, |(i, block)| f(i * per, block));
}
