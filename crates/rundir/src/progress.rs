//! Progress of a running step for the viewer, counted in frames (or other units of work).
//!
//! With the environment variable HB_PROGRESS set (the viewer sets it for its jobs) a step
//! writes lines `@fortschritt <done> <total>` to stderr, at most one per per mille.

use std::sync::atomic::{AtomicI64, Ordering};

/// Prefix of a progress line.
pub const PROGRESS_PREFIX: &str = "@fortschritt ";

static LAST: AtomicI64 = AtomicI64::new(-1);

/// Reports `done` of `total` units; a no-op without HB_PROGRESS.
pub fn report_progress(done: i64, total: i64) {
    if total <= 0 || std::env::var_os("HB_PROGRESS").is_none() {
        return;
    }
    let pm = (done.clamp(0, total) * 1000) / total;
    if LAST.swap(pm, Ordering::Relaxed) != pm {
        eprintln!("{PROGRESS_PREFIX}{} {total}", done.clamp(0, total));
    }
}

/// Parses a progress line into the fraction done (0..=1).
pub fn parse_progress(line: &str) -> Option<f64> {
    let mut it = line.strip_prefix(PROGRESS_PREFIX)?.split_whitespace();
    let done: f64 = it.next()?.parse().ok()?;
    let total: f64 = it.next()?.parse().ok()?;
    (total > 0.0).then(|| (done / total).clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_lines_parse() {
        assert_eq!(parse_progress("@fortschritt 50 200"), Some(0.25));
        assert_eq!(parse_progress("@fortschritt 300 200"), Some(1.0));
        assert_eq!(parse_progress("@fortschritt 5 0"), None);
        assert_eq!(parse_progress("Frame 5"), None);
    }
}
