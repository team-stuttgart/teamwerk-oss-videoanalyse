//! Port of the Go tests of internal/scenes, one submodule per Go test file.

use hb_boardtime::ClockAnchor;
use hb_events::Event;

use super::*;

mod attacks;
mod edits;
mod losses;
mod retreat;
mod run;
mod scenes;
mod shots;

fn ip(v: i64) -> Option<i64> {
    Some(v)
}

fn ev(seq: i64, game_s: i64, kind: &str, side: &str, number: i64, home: i64, guest: i64) -> Event {
    let mut e = Event {
        seq,
        game_second: game_s,
        kind: kind.into(),
        side: side.into(),
        name: "Max Mustermann".into(),
        team: "Musterverein".into(),
        ..Default::default()
    };
    if number > 0 {
        e.number = ip(number);
    }
    if home >= 0 {
        (e.score_home, e.score_guest) = (ip(home), ip(guest));
    }
    e
}

/// running_clock: confirmed anchors every 2 s with video = game + offset.
fn running_clock(from_game: i64, to_game: i64, offset: f64) -> Vec<ClockAnchor> {
    let mut as_ = Vec::new();
    let mut g = from_game;
    while g <= to_game {
        as_.push(ClockAnchor { video_s: g as f64 + offset, game_s: g });
        g += 2;
    }
    as_
}

#[track_caller]
fn find(r: &BuildResult, kind: &str, seq: i64) -> Scene {
    for s in &r.scenes {
        if s.kind == kind && s.refs.event_seq == seq {
            return s.clone();
        }
    }
    panic!("no {kind} scene for event {seq} in {:?}", r.scenes);
}

fn has(ss: &[String], v: &str) -> bool {
    ss.iter().any(|s| s == v)
}
