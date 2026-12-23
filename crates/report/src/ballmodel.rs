//! The ball as the court view draws it, built from the sightings on the ball's path
//! (package balltrack) and the people on the court: a sighting near a player means he has
//! the ball, and then it is drawn at his side and moves with him. Between two holders the
//! ball flies: seen from above a thrown ball goes straight at an even pace (it only arcs in
//! the vertical, which the top view does not show), so it is drawn on the straight line
//! from where the one let go to where the other caught it. Sightings in flight are not used
//! for the place: SAM sees the floor point under the ball, metres behind it. A goal's shot
//! flies from the scorer at the moment of the shot to the goal.
//!
//! SAM's sighting is where the line from the camera through the ball meets the floor. A ball
//! in a player's hand (HeldLowM to HeldHighM up) lies on that line between the sighting and
//! the camera: with the camera 4 m up and 16 m beside the court that is metres nearer the
//! camera. A player has the ball when that stretch of the line passes him within HoldM.

use std::collections::BTreeMap;

use hb_stats::gomath;

use crate::court::{BallRow, COURT_FPS, CourtFrame};
use crate::hypot;
use crate::scenes::Scene;

/// the line through a held ball passes the player's floor point this close
pub const HOLD_M: f64 = 1.0;
/// a held or bounced ball is at least this high ...
pub const HELD_LOW_M: f64 = 0.3;
/// ... and at most this (arm up)
pub const HELD_HIGH_M: f64 = 2.2;
/// the same holder before and after a gap this long kept it
pub const HOLD_GAP_S: f64 = 1.0;
/// a new holder is seen with the ball twice more within twice this
pub const CONFIRM_S: f64 = 0.5;
/// between two holders seen at most this long apart the ball is drawn
pub const PASS_MAX_S: f64 = 1.0;
/// a shot's pace to the goal (youth: 14–20 m/s)
pub const SHOT_MS: f64 = 16.0;
/// a pass's pace
pub const PASS_MS: f64 = 12.0;
/// the ball stays drawn in the goal this long
pub const IN_GOAL_S: f64 = 0.5;
/// a held ball is drawn this far beside the player (in x and y)
pub const HELD_OFFSET_M: f64 = 0.6;

const REFEREE_ROLE: i64 = 4; // courtRoles["schiri"]
const IN_GOAL_SAMPLES: i64 = (IN_GOAL_S * COURT_FPS) as i64;
const PASS_MAX_SAMPLES: i64 = (PASS_MAX_S * COURT_FPS) as i64;

/// station is a stretch where the ball is at a known place: with person id (who moves) or,
/// id < 0, at a fixed point.
#[derive(Debug, Clone, Copy, Default)]
struct Station {
    /// first and last sample
    a: i64,
    b: i64,
    id: i64,
    /// fixed point in metres when id < 0
    x: f64,
    y: f64,
}

/// modelBall sets B (and the holder flag) of the scene's frames from the sightings in it.
pub(crate) fn model_ball(fr: &mut [CourtFrame], sights: &[BallRow], s: &Scene, cam: Option<&[f64; 3]>) {
    let n = fr.len();
    if n == 0 {
        return;
    }
    let ni = n as i64;
    // per sample: person id -> floor point in metres (Go: a map; sorted here)
    let mut pos: Vec<BTreeMap<i64, [f64; 2]>> = Vec::with_capacity(n);
    for f in fr.iter_mut() {
        let mut m = BTreeMap::new();
        let mut j = 0;
        while j + 5 < f.p.len() {
            if f.p[j + 3] != REFEREE_ROLE {
                m.insert(f.p[j], [f.p[j + 1] as f64 / 10.0, f.p[j + 2] as f64 / 10.0]);
            }
            f.p[j + 5] &= !4; // the holder comes from here
            j += 6;
        }
        pos.push(m);
    }
    let t0 = fr[0].t;
    let sample = |t: f64| ((t - t0) * COURT_FPS).round() as i64;

    // Who could have it at each sighting: every player within HoldM, nearest first.
    let mut near: Vec<Vec<i64>> = vec![Vec::new(); n];
    let mut seen = vec![false; n];
    for b in sights {
        let k = sample(b.t);
        if k < 0 || k >= ni {
            continue;
        }
        let k = k as usize;
        seen[k] = true;
        let mut cs: Vec<(i64, f64)> = Vec::new();
        for (&id, p) in &pos[k] {
            let d = held_dist(*p, b, cam);
            if d < HOLD_M {
                cs.push((id, d));
            }
        }
        // Go sorts candidates from a map (slices.SortFunc by distance); stable by id here.
        cs.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
        for c in cs {
            near[k].push(c.0);
        }
    }
    // Who has it: the holder keeps it while he is among them; another takes it over when he
    // is among them again within ConfirmS (the line through the ball passes several
    // players, one sighting is no pass). -2 nothing seen, -1 nobody's.
    let mut held = vec![-2i64; n];
    let mut cur = -1i64;
    for k in 0..n {
        held[k] = -2;
        if !seen[k] {
            continue;
        }
        held[k] = -1;
        if near[k].contains(&cur) {
            held[k] = cur;
            continue;
        }
        for &id in &near[k] {
            const NEED: i64 = 2; // seen with him twice more: the line through the ball passes several players
            let mut again = 0;
            let mut j = k + 1;
            while j < n && (j - k) as f64 / COURT_FPS <= CONFIRM_S * NEED as f64 {
                if near[j].contains(&id) {
                    again += 1;
                }
                j += 1;
            }
            if again >= NEED {
                cur = id;
                held[k] = id;
                break;
            }
        }
    }

    // Holding stretches: a player's sightings, across gaps up to HoldGapS in which nobody
    // else was seen with it.
    let mut st: Vec<Station> = Vec::new();
    for k in 0..ni {
        if held[k as usize] < 0 {
            continue;
        }
        if let Some(l) = st.last_mut() {
            if l.id == held[k as usize] && (k - l.b) as f64 / COURT_FPS <= HOLD_GAP_S {
                l.b = k;
                continue;
            }
        }
        st.push(Station { a: k, b: k, id: held[k as usize], ..Default::default() });
    }

    // The shot: the scorer has the ball up to it, then it flies to the goal and stays there
    // a moment. Holding stretches during the flight were wrong.
    if s.has_shot {
        let kr = sample(s.shot_s);
        let mut scorer = -1;
        if kr >= 0 && kr < ni {
            let f = &fr[kr as usize];
            let mut j = 0;
            while j + 5 < f.p.len() {
                if f.p[j + 5] & 1 != 0 {
                    scorer = f.p[j];
                }
                j += 6;
            }
        }
        if scorer >= 0 {
            let p = pos[kr as usize].get(&scorer).copied().unwrap_or([0.0, 0.0]);
            let gy = gomath::max(-1.5, gomath::min(1.5, p[1] * 0.2)); // into the goal, towards the shooter's side
            let arrive = kr + (hypot(s.goal_x - p[0], gy - p[1]) / SHOT_MS * COURT_FPS).ceil() as i64;
            let done = arrive + IN_GOAL_SAMPLES;
            let mut shot = [
                Station { a: kr, b: kr, id: scorer, ..Default::default() },
                Station { a: arrive, b: done, id: -1, x: s.goal_x, y: gy },
            ];
            let mut keep = Vec::new();
            for &x in &st {
                if x.a > done {
                    // after the goal
                    keep.push(x);
                } else if x.a >= kr {
                    // during the flight: another one
                } else if x.id == scorer && x.b >= kr - PASS_MAX_SAMPLES {
                    shot[0].a = x.a; // his own stretch carries on up to the shot ...
                } else {
                    let mut x = x;
                    x.b = x.b.min(kr - 1);
                    keep.push(x);
                    shot[0].a = kr; // ... unless somebody else had it after
                }
            }
            st = insert_sorted(&keep, &shot);
        }
    }

    let at = |x: &Station, k: i64| -> Option<[f64; 2]> {
        if x.id < 0 {
            return Some([x.x, x.y]);
        }
        let p = pos.get(k as usize)?.get(&x.id)?;
        Some([p[0] + HELD_OFFSET_M, p[1] + HELD_OFFSET_M])
    };
    let set = |fr: &mut [CourtFrame], k: i64, p: [f64; 2]| {
        if k >= 0 && k < ni {
            fr[k as usize].b = Some(vec![(p[0] * 10.0).round() as i64, (p[1] * 10.0).round() as i64]);
        }
    };
    for i in 0..st.len() {
        let x = st[i];
        for k in x.a.max(0)..=x.b.min(ni - 1) {
            if let Some(p) = at(&x, k) {
                set(fr, k, p);
                if x.id >= 0 {
                    holder(&mut fr[k as usize], x.id);
                }
            }
        }
        if i + 1 == st.len() {
            break;
        }
        let y = st[i + 1];
        if (y.a - x.b) as f64 / COURT_FPS > PASS_MAX_S || x.b >= ni || y.a < 0 {
            continue;
        }
        let Some(q) = at(&y, y.a) else { continue };
        // Unseen, the one keeps it until the pass just reaches the other: a pass takes its
        // length at PassMS.
        let mut r = x.b;
        for k in x.b + 1..y.a {
            let Some(p) = at(&x, k) else { break };
            if (y.a - k) as f64 / COURT_FPS < hypot(q[0] - p[0], q[1] - p[1]) / PASS_MS {
                break;
            }
            set(fr, k, p);
            if x.id >= 0 {
                holder(&mut fr[k as usize], x.id);
            }
            r = k;
        }
        let Some(p) = at(&x, r) else { continue };
        for k in r + 1..y.a {
            // straight, at an even pace
            let w = (k - r) as f64 / (y.a - r) as f64;
            // Go fuses p+(q-p)*w (FMADD).
            set(fr, k, [(q[0] - p[0]).mul_add(w, p[0]), (q[1] - p[1]).mul_add(w, p[1])]);
        }
    }
}

fn holder(f: &mut CourtFrame, id: i64) {
    let mut j = 0;
    while j + 5 < f.p.len() {
        if f.p[j] == id {
            f.p[j + 5] |= 4;
        }
        j += 6;
    }
}

/// insertSorted merges two lists of stations ordered by start.
fn insert_sorted(a: &[Station], b: &[Station]) -> Vec<Station> {
    let mut out: Vec<Station> = a.iter().chain(b.iter()).copied().collect();
    for i in 1..out.len() {
        let mut j = i;
        while j > 0 && out[j].a < out[j - 1].a {
            out.swap(j, j - 1);
            j -= 1;
        }
    }
    out
}

/// heldDist is how close the ball seen at b passes the player at p at the height of a held
/// ball: from p to the stretch of the camera line over HeldLowM–HeldHighM (without a camera
/// position: to b). The multiply-adds Go fuses on arm64 use mul_add.
pub(crate) fn held_dist(p: [f64; 2], b: &BallRow, cam: Option<&[f64; 3]>) -> f64 {
    let cam = match cam {
        Some(c) if c[2] > HELD_HIGH_M => c,
        _ => return hypot(p[0] - b.x, p[1] - b.y),
    };
    let at = |h: f64| {
        let w = 1.0 - h / cam[2];
        ((b.x - cam[0]).mul_add(w, cam[0]), (b.y - cam[1]).mul_add(w, cam[1]))
    };
    let (ax, ay) = at(HELD_LOW_M);
    let (bx, by) = at(HELD_HIGH_M);
    let (dx, dy) = (bx - ax, by - ay);
    let mut u = 0.0;
    let l = dy.mul_add(dy, dx * dx);
    if l > 0.0 {
        u = gomath::max(0.0, gomath::min(1.0, (p[1] - ay).mul_add(dy, (p[0] - ax) * dx) / l));
    }
    hypot(u.mul_add(dx, ax) - p[0], u.mul_add(dy, ay) - p[1])
}
