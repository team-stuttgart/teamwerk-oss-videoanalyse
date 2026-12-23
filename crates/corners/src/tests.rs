use super::*;

fn hit(frame: i64, b: f64, h: f64) -> Hit {
    Hit { frame, time_s: frame as f64 / 25.0, b, h, ..Default::default() }
}

// The ball flies through the goal plane image region (moving), then lies in the net: the
// suggestion is where it stays, not where it passed.
#[test]
fn suggest_takes_the_first_steady_run() {
    let hits = vec![
        hit(10, 2.6, 1.8),
        hit(11, 2.0, 1.4),
        hit(12, 1.4, 1.0),
        hit(13, 0.5, 0.35),
        hit(14, 0.55, 0.3),
        hit(14, 2.8, 1.9), // a second detection in the frame (a head)
        hit(15, 0.6, 0.3),
        hit(16, 0.6, 0.25),
    ];
    let s = suggest(&hits).unwrap();
    assert_eq!(s.frame, 13);
    assert_eq!(s.corner, 1, "{s:?}"); // bottom, shooter's left third
    assert!(s.frames == 4 && s.spread_m < 0.2, "{s:?}");
}

#[test]
fn suggest_needs_frames_in_a_row() {
    // a gap of 0.4 s breaks the run
    let hits = vec![hit(10, 1.5, 1.0), hit(11, 1.5, 1.0), hit(21, 1.5, 1.0), hit(22, 1.5, 1.0)];
    assert_eq!(suggest(&hits), None);
    assert_eq!(suggest(&[]), None);
}

#[test]
fn suggest_corner_top_right() {
    let hits = vec![hit(1, 2.7, 1.8), hit(2, 2.75, 1.85), hit(3, 2.8, 1.9)];
    assert_eq!(suggest(&hits).unwrap().corner, 9);
}

// Something hangs in the top of the net the whole time: it is no ball of this shot.
#[test]
fn fixtures_seen_before_the_shot_are_dropped() {
    let mut hits = vec![hit(1, 1.5, 1.7), hit(2, 1.5, 1.7), hit(30, 1.55, 1.72), hit(31, 1.5, 1.7), hit(32, 1.5, 1.7)];
    hits.extend([hit(33, 0.6, 0.3), hit(34, 0.6, 0.3), hit(35, 0.65, 0.3)]);
    let kept = without_fixtures(&hits, 1.0); // shot at 1 s = frame 25
    assert!(kept.iter().all(|h| h.h < 1.0), "{kept:?}");
    assert_eq!(suggest(&kept).unwrap().corner, 1);
}
