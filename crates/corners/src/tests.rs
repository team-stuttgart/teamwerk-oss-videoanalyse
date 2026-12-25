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

// Looking on after `settled` never changes the suggestion, whatever comes.
#[test]
fn settled_answers_stay() {
    let mut seed = 1u64;
    let mut rnd = |n: u64| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) % n
    };
    let place = |s: Option<Suggestion>, latest: f64| s.filter(|s| s.time_s <= latest).map(|s| (s.frame, s.b, s.h));
    let (mut early, mut found) = (0, 0);
    for round in 0..3000 {
        let latest = if round % 3 == 0 { f64::INFINITY } else { 20.0 / 25.0 };
        let mut all = Vec::new();
        for f in 0..50 {
            for _ in 0..rnd(3) {
                // a few places, so that steady runs and jumps both happen
                all.push(hit(f, 0.3 + 0.7 * rnd(3) as f64 + 0.01 * rnd(20) as f64, 0.5));
            }
        }
        let end = place(suggest(&all), latest);
        found += end.is_some() as i32;
        for f in 0..50 {
            let seen: Vec<Hit> = all.iter().filter(|h| h.frame <= f).copied().collect();
            if settled(&seen, f as f64 / 25.0, latest) {
                assert_eq!(place(suggest(&seen), latest), end, "round {round}, frame {f}");
                early += 1;
            }
        }
    }
    assert!(early > 1000 && found > 1000, "{early} {found}");
}

#[test]
fn looked_ranges() {
    assert_eq!(ranges_of(&[3, 4, 5, 9, 11, 12].into()), [[3, 5], [9, 9], [11, 12]]);
    assert!(ranges_of(&BTreeSet::new()).is_empty());
}
