//! Helpers of the Go tests (numbers_test.go) and the ported global_test.go cases.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::*;

pub fn rosters() -> Rosters {
    let mut m = BTreeMap::new();
    m.insert("heim".to_string(), BTreeSet::from([7, 8, 11]));
    m.insert("gast".to_string(), BTreeSet::from([38, 77]));
    m
}

pub fn emb(i: usize) -> Vec<f32> {
    let mut v = vec![0f32; 4];
    v[i] = 1.0;
    v
}

/// track builds a track of one player (appearance e) from t0 to t1 s at 10 Hz;
/// zone marks times spent in the substitution zone (x = 0, y = 10).
pub fn track(id: i64, team: &str, t0: f64, t1: f64, e: Option<Vec<f32>>, zone: Option<&dyn Fn(f64) -> bool>) -> NTrack {
    let mut tr = NTrack { id, team: team.to_string(), ..Default::default() };
    let mut t = t0;
    while t <= t1 + 1e-9 {
        let (mut x, mut y) = (5.0, 0.0);
        if zone.is_some_and(|z| z(t)) {
            (x, y) = (0.0, 10.0);
        }
        tr.points.push(NPoint { time_s: t, x, y, emb: e.clone() });
        t += 0.1;
    }
    tr
}

/// jersey returns an embedding dominated by the shared jersey (dimension 0) with a small
/// individual part in dimension 1+i.
pub fn jersey(i: usize) -> Option<Vec<f32>> {
    let mut v = vec![0f32; 6];
    v[0] = 1.0;
    v[1 + i] = 0.15;
    Some(v)
}

/// gcfg: the tests below are about the assignment, so one-digit numbers need no more
/// evidence than others here (stray_digit_is_no_candidate tests that rule).
fn gcfg() -> GConfig {
    let mut c = GConfig::default();
    c.min_digit_ev = c.min_number_ev;
    c.in_zone = Some(Arc::new(|x, y| y > 9.0 && x > -2.0 && x < 2.0));
    c
}

/// move_to moves a track to (x, y) from time t0 on.
fn move_to(tr: &mut NTrack, t0: f64, x: f64, y: f64) {
    for p in tr.points.iter_mut() {
        if p.time_s >= t0 {
            p.x = x;
            p.y = y;
        }
    }
}

fn rd(time_s: f64, number: i64, p: f64) -> NReading {
    NReading { time_s, number, p, ..Default::default() }
}

#[test]
fn global_confident_readings_cover_piece() {
    let mut tr = track(1, "heim", 0.0, 60.0, jersey(0), None);
    tr.readings = vec![rd(50.0, 7, 0.95), rd(51.0, 7, 0.95)];
    let mut other = track(2, "heim", 0.0, 60.0, jersey(1), None);
    move_to(&mut other, 0.0, -5.0, 0.0);
    other.readings = vec![rd(10.0, 11, 0.95), rd(11.0, 11, 0.95)];
    let r = assign_global(&[tr.clone(), other], &rosters(), &gcfg());
    for (i, &n) in r.point_number[&1].iter().enumerate() {
        assert_eq!(n, 7, "point {i} (t={:.1}) has number {n}, want 7 (forwards and backwards)", tr.points[i].time_s);
    }
}

#[test]
fn global_substitution_zone_splits() {
    let z = |t: f64| t > 30.0 && t < 32.0;
    let mut tr = track(1, "heim", 0.0, 60.0, None, Some(&z));
    tr.readings = vec![rd(10.0, 7, 0.95), rd(11.0, 7, 0.95), rd(50.0, 11, 0.95), rd(51.0, 11, 0.95)];
    let r = assign_global(&[tr], &rosters(), &gcfg());
    let pn = &r.point_number[&1];
    assert!(pn[100] == 7 && pn[500] == 11, "numbers at 10 s / 50 s = {} / {}, want 7 / 11", pn[100], pn[500]);
}

#[test]
fn global_duplicate_number_stronger_wins() {
    let mut a = track(1, "gast", 0.0, 30.0, Some(emb(0)), None);
    let mut b = track(2, "gast", 0.0, 30.0, Some(emb(1)), None);
    move_to(&mut b, 0.0, -5.0, 0.0);
    a.readings = vec![rd(5.0, 38, 0.95), rd(6.0, 38, 0.95), rd(7.0, 38, 0.95)];
    b.readings = vec![rd(5.0, 38, 0.92)];
    let r = assign_global(&[a, b], &rosters(), &gcfg());
    assert!(
        r.point_number[&1][0] == 38 && r.point_number[&2][0] != 38,
        "numbers = {} / {}, want 38 / not 38",
        r.point_number[&1][0],
        r.point_number[&2][0]
    );
}

#[test]
fn global_crossing_team_mates_swap_tracks() {
    // Players 7 and 11 meet at 30 s; afterwards the tracker has swapped them. The
    // readings after the contact decide: the pieces after the contact take the numbers
    // read there, not the ones of their track before.
    let mut a = track(1, "heim", 0.0, 60.0, jersey(0), None);
    let mut b = track(2, "heim", 0.0, 60.0, jersey(1), None);
    move_to(&mut b, 0.0, -5.0, 0.0);
    for i in 0..a.points.len() {
        let tt = a.points[i].time_s;
        if tt > 29.5 && tt < 30.5 {
            a.points[i].x = 0.0;
            b.points[i].x = 0.5;
            a.points[i].y = 0.0;
            b.points[i].y = 0.0;
        }
        if a.points[i].time_s >= 30.5 {
            // swapped: track 1 now shows player 11
            a.points[i].emb = jersey(1);
            b.points[i].emb = jersey(0);
        }
    }
    a.readings = vec![rd(10.0, 7, 0.95), rd(11.0, 7, 0.95), rd(50.0, 11, 0.95), rd(51.0, 11, 0.95)];
    b.readings = vec![rd(10.0, 11, 0.95), rd(11.0, 11, 0.95), rd(50.0, 7, 0.95), rd(51.0, 7, 0.95)];
    let r = assign_global(&[a, b], &rosters(), &gcfg());
    let (p1, p2) = (&r.point_number[&1], &r.point_number[&2]);
    assert!(
        p1[100] == 7 && p1[500] == 11 && p2[100] == 11 && p2[500] == 7,
        "track 1: {} -> {}, track 2: {} -> {}; want 7 -> 11 and 11 -> 7",
        p1[100],
        p1[500],
        p2[100],
        p2[500]
    );
}

#[test]
fn global_appearance_carries_number() {
    // Player 7 is read on track 1; track 3 shows him later without any reading. Team
    // mate 11 (track 2) looks different.
    let mut a = track(1, "heim", 0.0, 20.0, jersey(0), None);
    a.readings = vec![rd(5.0, 7, 0.97), rd(6.0, 7, 0.97)];
    let mut b = track(2, "heim", 0.0, 60.0, jersey(1), None);
    move_to(&mut b, 0.0, -5.0, 0.0);
    b.readings = vec![rd(5.0, 11, 0.97), rd(6.0, 11, 0.97)];
    let c = track(3, "heim", 40.0, 60.0, jersey(0), None);
    let r = assign_global(&[a, b, c], &rosters(), &gcfg());
    assert_eq!(r.point_number[&3][0], 7, "track 3 number {}, want 7 (same appearance as track 1)", r.point_number[&3][0]);
}

#[test]
fn global_exclusion_needs_a_likeness() {
    // Players 7, 8 and 11 have been read; 7 and 11 play the whole time, 8 until 20 s. At
    // 40-60 s a player without reading is on court. Only 8 is free then, but a free number
    // alone is no evidence (team mates wear the same kit, and such guesses were often
    // wrong): unlike anyone known he stays without number; looking like 8 he gets 8.
    let run = |look: Option<Vec<f32>>| {
        let mut a = track(1, "heim", 0.0, 60.0, jersey(0), None);
        a.readings = vec![rd(5.0, 7, 0.97), rd(6.0, 7, 0.97)];
        let mut b = track(2, "heim", 0.0, 60.0, jersey(1), None);
        move_to(&mut b, 0.0, -5.0, 0.0);
        b.readings = vec![rd(5.0, 11, 0.97), rd(6.0, 11, 0.97)];
        let mut c = track(3, "heim", 0.0, 20.0, jersey(2), None);
        move_to(&mut c, 0.0, 5.0, 5.0);
        c.readings = vec![rd(5.0, 8, 0.97), rd(6.0, 8, 0.97)];
        let mut d = track(4, "heim", 40.0, 60.0, look, None); // unread
        move_to(&mut d, 40.0, -5.0, 5.0);
        assign_global(&[a, b, c, d], &rosters(), &gcfg()).point_number[&4][0]
    };
    assert_eq!(run(jersey(3)), 0, "unlike anyone known: no number");
    assert_eq!(run(jersey(2)), 8, "looks like 8, and 8 is free: 8");
}

#[test]
fn global_stray_digit_is_no_candidate() {
    // Three confident readings of 7 on three tracks (as stripes can give) do not make 7 a
    // number of the team; three readings of 11 do.
    let mut trs = Vec::new();
    for i in 0..3 {
        let fi = i as f64;
        let mut a = track(1 + i as i64, "heim", 20.0 * fi, 20.0 * fi + 20.0, jersey(i), None);
        a.readings = vec![rd(20.0 * fi + 5.0, 7, 1.0)];
        let mut b = track(10 + i as i64, "heim", 20.0 * fi, 20.0 * fi + 20.0, jersey(4), None);
        move_to(&mut b, 0.0, -5.0, 0.0);
        b.readings = vec![rd(20.0 * fi + 5.0, 11, 1.0)];
        trs.push(a);
        trs.push(b);
    }
    let r = assign_global(&trs, &rosters(), &GConfig::default());
    for tr in &trs {
        for &n in &r.point_number[&tr.id] {
            assert_ne!(n, 7, "track {} got 7 from three stray readings", tr.id);
        }
    }
    assert_eq!(r.point_number[&10][0], 11, "track 10 number {}, want 11", r.point_number[&10][0]);
}

// hand_test.go

// A player leaves the court only through the substitution zone: across a gap of his track
// away from the zone he keeps his number against a single reading of another; next to the
// zone the other number may take over (substitution).
#[test]
fn global_gap_away_from_zone_keeps_number() {
    let run = |near_zone: bool| -> i64 {
        let mut tr = track(1, "heim", 0.0, 60.0, None, None);
        tr.points.retain(|p| p.time_s < 30.0 || p.time_s > 31.0); // tracker lost him for a second
        if near_zone {
            for p in tr.points.iter_mut() {
                if p.time_s > 28.0 && p.time_s < 33.0 {
                    (p.x, p.y) = (1.0, 9.5);
                }
            }
        }
        tr.readings = vec![rd(10.0, 7, 0.95), rd(11.0, 7, 0.95), rd(12.0, 7, 0.95), rd(50.0, 11, 0.9)];
        let mut other = track(2, "heim", 0.0, 20.0, jersey(1), None); // 11 exists, earlier and elsewhere
        move_to(&mut other, 0.0, -5.0, 0.0);
        other.readings = vec![rd(5.0, 11, 0.95), rd(6.0, 11, 0.95)];
        let mut c = gcfg();
        c.in_zone = Some(Arc::new(|x, y| y > 9.8 && x > -2.0 && x < 2.0));
        c.near_zone = Some(Arc::new(|x, y| y > 7.0 && x > -6.0 && x < 6.0));
        let r = assign_global(&[tr, other], &rosters(), &c);
        let pn = &r.point_number[&1];
        pn[pn.len() - 50] // at about 55 s
    };
    assert_eq!(run(false), 7, "gap in the middle of the court: number after it");
    assert_eq!(run(true), 11, "gap next to the zone: substitution possible");
}

fn hand(time_s: f64, number: i64) -> NReading {
    NReading { time_s, number, p: 0.99, hand: true, ..Default::default() }
}

#[test]
fn hand_number_without_reading() {
    let mut a = track(1, "gast", 0.0, 30.0, Some(emb(0)), None);
    a.readings = vec![hand(10.0, 77)];
    let r = assign_global(&[a], &rosters(), &gcfg());
    assert_eq!(r.point_number[&1][100], 77, "number at 10 s, want 77 (set by hand)");
}

#[test]
fn hand_number_overrides_readings() {
    // The camera reads 38 on a, but by hand a is 77; b had 77 at the same time.
    let mut a = track(1, "gast", 0.0, 30.0, Some(emb(0)), None);
    let mut b = track(2, "gast", 0.0, 30.0, Some(emb(1)), None);
    move_to(&mut b, 0.0, -5.0, 0.0);
    let mut s = 1.0;
    while s < 20.0 {
        a.readings.push(rd(s, 38, 0.95));
        s += 1.0;
    }
    a.readings.push(hand(25.0, 77));
    b.readings = vec![rd(5.0, 77, 0.95), rd(6.0, 77, 0.95), rd(7.0, 77, 0.95)];
    let r = assign_global(&[a, b], &rosters(), &gcfg());
    assert!(
        r.point_number[&1][0] == 77 && r.point_number[&2][0] != 77,
        "numbers = {} / {}, want 77 / not 77",
        r.point_number[&1][0],
        r.point_number[&2][0]
    );
}

#[test]
fn hand_number_outside_roster_ignored() {
    let mut a = track(1, "gast", 0.0, 30.0, Some(emb(0)), None);
    a.readings = vec![hand(10.0, 5)];
    let r = assign_global(&[a], &rosters(), &gcfg());
    assert_eq!(r.point_number[&1][100], 0, "want none (5 is not in the roster)");
}

#[test]
fn global_half_hidden_number_supports_the_whole() {
    // A track read twice as 18 and three times as 8: the 8s are most likely the 18 with
    // the 1 hidden, so they count half for 18 and the track is 18 (before: 8).
    let mut ro = rosters();
    ro.insert("heim".to_string(), BTreeSet::from([8, 18]));
    let mut a = track(1, "heim", 0.0, 20.0, jersey(0), None);
    a.readings = vec![rd(2.0, 18, 0.97), rd(4.0, 18, 0.97), rd(6.0, 8, 0.97), rd(8.0, 8, 0.97), rd(10.0, 8, 0.97)];
    let mut b = track(2, "heim", 0.0, 20.0, jersey(1), None); // the real 8
    move_to(&mut b, 0.0, -5.0, 0.0);
    b.readings = vec![rd(5.0, 8, 0.97), rd(6.0, 8, 0.97), rd(7.0, 8, 0.97)];
    let r = assign_global(&[a, b], &ro, &gcfg());
    assert_eq!(r.point_number[&1][50], 18);
    assert_eq!(r.point_number[&2][50], 8);
}

/// Embedding from a few components (6 dimensions).
fn look(v: [f32; 6]) -> Option<Vec<f32>> {
    Some(v.to_vec())
}

/// Two unread team mates far apart, filling the team mean so that looks compare as in a
/// real team (the team mean is removed before comparing).
fn fillers() -> Vec<NTrack> {
    let mut f1 = track(8, "heim", 0.0, 60.0, look([1.0, 0.0, 0.0, 0.0, 0.0, 0.0]), None);
    move_to(&mut f1, 0.0, 0.0, -8.0);
    let mut f2 = track(9, "heim", 0.0, 60.0, look([0.0, 0.0, 0.0, 1.0, 0.0, 0.0]), None);
    move_to(&mut f2, 0.0, 0.0, 8.0);
    vec![f1, f2]
}

#[test]
fn global_two_look_alikes_give_no_number() {
    // 7 and 11 look alike; an unread player looking equally like both (distance about
    // 0.05 to each, well below app_max_dist) gets neither: a free number and a close look
    // are no evidence when another number looks just as close.
    let mut a = track(1, "heim", 0.0, 30.0, look([0.0, 1.0, 0.6, 0.0, 0.0, 0.0]), None);
    a.readings = vec![rd(5.0, 7, 0.97), rd(6.0, 7, 0.97)];
    let mut b = track(2, "heim", 0.0, 30.0, look([0.0, 0.6, 1.0, 0.0, 0.0, 0.0]), None);
    move_to(&mut b, 0.0, -5.0, 0.0);
    b.readings = vec![rd(5.0, 11, 0.97), rd(6.0, 11, 0.97)];
    let c = track(3, "heim", 40.0, 60.0, look([0.0, 1.0, 1.0, 0.0, 0.0, 0.0]), None); // both free then
    let mut ts = vec![a, b, c];
    ts.extend(fillers());
    let r = assign_global(&ts, &rosters(), &gcfg());
    assert_eq!(r.point_number[&3][0], 0);
}

#[test]
fn global_no_number_along_a_chain_that_never_read_it() {
    // Track 3 is cut into linked pieces by contacts with team mate 2 (11). Its first piece
    // looks just like 7 (track 1, read) and takes 7 by its look. The later pieces resemble
    // 7 only loosely (about 0.45), and 7 is never read on track 3: the number may not walk
    // along the chain from piece to piece.
    let a7 = look([0.0, 1.0, 0.6, 0.0, 0.0, 0.0]);
    let mut a = track(1, "heim", 0.0, 10.0, a7.clone(), None);
    a.readings = vec![rd(2.0, 7, 0.97), rd(3.0, 7, 0.97)];
    let mut b = track(2, "heim", 20.0, 60.0, look([0.0, 0.6, 1.0, 0.0, 0.0, 0.0]), None);
    b.readings = vec![rd(25.0, 11, 0.97), rd(26.0, 11, 0.97)];
    move_to(&mut b, 20.0, -5.0, 0.0);
    let mut c = track(3, "heim", 20.0, 60.0, None, None);
    for p in c.points.iter_mut() {
        p.emb = if p.time_s < 30.0 { a7.clone() } else { look([0.0, 1.0, 0.0, 0.0, 0.0, 1.0]) };
        // contacts with track 2 at 30 s and 45 s cut c into linked pieces
        if (p.time_s - 30.0).abs() < 0.25 || (p.time_s - 45.0).abs() < 0.25 {
            p.x = -5.3;
            p.y = 0.0;
        }
    }
    let mut ts = vec![a, b, c];
    ts.extend(fillers());
    let r = assign_global(&ts, &rosters(), &gcfg());
    let pn = &r.point_number[&3];
    assert_eq!(pn[50], 7, "first piece: looks just like 7");
    assert_eq!(pn[170], 0, "middle piece: 7 never read on this track");
    assert_eq!(pn[350], 0, "last piece too");
}
