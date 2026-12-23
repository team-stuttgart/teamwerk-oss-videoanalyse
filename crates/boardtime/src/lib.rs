//! Turns scoreboard readings into confirmed score states, score changes and game clock
//! anchors. No OpenCV. Port of internal/boardtime.

use std::fmt;
use std::fs;
use std::path::Path;

use anyhow::Result;

use hb_usererr::user_err;

/// Score state confirmed on the board: home:guest from first_s to last_s (video time).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct State {
    pub home: i64,
    pub guest: i64,
    pub first_s: f64,
    pub last_s: f64,
    /// readings
    pub n: i64,
}

/// Change is a score change between two confirmed states: it happened between after_s
/// (last reading of the old score) and before_s (first reading of the new score).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Change {
    /// heim | gast
    pub side: String,
    /// score after the change
    pub home: i64,
    pub guest: i64,
    pub after_s: f64,
    pub before_s: f64,
}

/// ClockAnchor is a confirmed game clock reading.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ClockAnchor {
    pub video_s: f64,
    pub game_s: i64,
}

/// Reading of one frame.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Reading {
    pub frame: i64,
    pub time_s: f64,
    /// game clock in seconds, -1 unknown
    pub clock_s: i64,
    /// -1 unknown
    pub home: i64,
    pub guest: i64,
    /// lowest digit confidence over all cells (clock and score)
    pub conf: f64,
    /// lowest digit confidence over the score cells only: an unreadable clock must not
    /// discard a well-read score (Frid/Mühl 19.12.: clock read in 8 % of the frames, score
    /// in 71 %). Older scoreboard.csv without the column: `conf`.
    pub score_conf: f64,
}

impl fmt::Display for Reading {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let c = if self.clock_s >= 0 {
            format!("{:02}:{:02}", self.clock_s / 60, self.clock_s % 60)
        } else {
            "--:--".to_string()
        };
        write!(f, "{} {}:{} ({:.2})", c, self.home, self.guest, self.conf)
    }
}

/// `strconv.Atoi` result with the error ignored (0).
fn atoi0(s: &str) -> i64 {
    s.parse::<i64>().unwrap_or(0)
}

/// `strconv.ParseFloat` result with the error ignored (0).
fn atof0(s: &str) -> f64 {
    s.parse::<f64>().unwrap_or(0.0)
}

/// ReadReadings loads scoreboard.csv.
pub fn read_readings(path: impl AsRef<Path>) -> Result<Vec<Reading>> {
    let path = path.as_ref();
    let f = match fs::File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(user_err!("{} fehlt: zuerst `hb scoreboard` ausführen", path.display()));
        }
        Err(e) => return Err(e.into()),
    };
    let recs = hb_gocompat::csv::Reader::new(std::io::BufReader::new(f)).read_all()?;
    let mut out = Vec::new();
    // Go slices recs[1:] (panics on an empty file); an empty file gives no readings here.
    for r in recs.iter().skip(1) {
        let conf = atof0(&r[5]);
        out.push(Reading {
            frame: atoi0(&r[0]),
            time_s: atof0(&r[1]),
            clock_s: atoi0(&r[2]),
            home: atoi0(&r[3]),
            guest: atoi0(&r[4]),
            conf,
            score_conf: r.get(6).map_or(conf, |v| atof0(v)),
        });
    }
    Ok(out)
}

/// Timeline turns noisy readings (motion blur during pans) into confirmed score states:
/// a score counts when it is read at least min_n times within window_s; states must not
/// decrease and grow by one goal at a time (a jump of two is kept: two goals between
/// sightings). Returns the states and the changes between them.
pub fn timeline(rs: &[Reading], min_conf: f64, min_n: i64, window_s: f64) -> (Vec<State>, Vec<Change>) {
    let mut good: Vec<Reading> =
        rs.iter().filter(|r| r.home >= 0 && r.guest >= 0 && r.score_conf >= min_conf).copied().collect();
    hb_gocompat::sort::slice(&mut good, |a, b| a.time_s < b.time_s);
    let mut confirmed = vec![false; good.len()];
    for (i, r) in good.iter().enumerate() {
        let mut n = 0;
        let mut j = i as i64;
        while j >= 0 && r.time_s - good[j as usize].time_s <= window_s {
            if good[j as usize].home == r.home && good[j as usize].guest == r.guest {
                n += 1;
            }
            j -= 1;
        }
        let mut j = i + 1;
        while j < good.len() && good[j].time_s - r.time_s <= window_s {
            if good[j].home == r.home && good[j].guest == r.guest {
                n += 1;
            }
            j += 1;
        }
        confirmed[i] = n >= min_n;
    }
    let mut states: Vec<State> = Vec::new();
    for (i, r) in good.iter().enumerate() {
        if !confirmed[i] {
            continue;
        }
        if let Some(last) = states.last_mut() {
            if last.home == r.home && last.guest == r.guest {
                last.last_s = r.time_s;
                last.n += 1;
                continue;
            }
            // Scores never go down; a lower reading is a misread – or the table
            // officials correcting a wrong entry: back to the state before, which is
            // settled below.
            if r.home < last.home || r.guest < last.guest {
                let l = states.len();
                if l < 2 || states[l - 2].home != r.home || states[l - 2].guest != r.guest {
                    continue;
                }
            }
            let last = states.last().unwrap();
            // Implausible jump (more than 2 goals between sightings): misread.
            if (r.home - last.home) + (r.guest - last.guest) > 2 {
                continue;
            }
        }
        states.push(State { home: r.home, guest: r.guest, first_s: r.time_s, last_s: r.time_s, n: 1 });
    }
    // A -> B -> A: the side read more often wins. Leonberg 6:32: the board showed 4:3
    // for 24 s, then 4:2 again; keeping 4:3 blocked every later goal.
    let mut i = 1;
    while i + 1 < states.len() {
        let (a, b, c) = (states[i - 1], states[i], states[i + 1]);
        if a.home != c.home || a.guest != c.guest {
            i += 1;
            continue;
        }
        if c.n > b.n {
            states[i - 1].last_s = c.last_s;
            states[i - 1].n = a.n + c.n;
            states.drain(i..i + 2);
        } else {
            states.remove(i + 1);
        }
    }
    // A single reading exactly one goal above a state and below or equal to the next
    // one fills a gap where the board was rarely visible (e.g. 1:1 -> 2:1 -> 2:2).
    let mut i = 0;
    while i + 1 < states.len() {
        let (a, b) = (states[i], states[i + 1]);
        if (b.home - a.home) + (b.guest - a.guest) == 2 {
            for r in &good {
                if r.time_s <= a.last_s || r.time_s >= b.first_s || r.score_conf < min_conf {
                    continue;
                }
                if (r.home - a.home) + (r.guest - a.guest) == 1
                    && r.home <= b.home
                    && r.guest <= b.guest
                    && r.home >= a.home
                    && r.guest >= a.guest
                {
                    let mid = State { home: r.home, guest: r.guest, first_s: r.time_s, last_s: r.time_s, n: 1 };
                    states.insert(i + 1, mid);
                    break;
                }
            }
        }
        i += 1;
    }
    // Once a score is confirmed, single readings of it (before the next state) also
    // count: they narrow the window of the following change.
    for i in 0..states.len() {
        let next = if i + 1 < states.len() { states[i + 1].first_s } else { f64::INFINITY };
        for r in &good {
            if r.time_s > states[i].last_s && r.time_s < next && r.home == states[i].home && r.guest == states[i].guest {
                states[i].last_s = r.time_s;
            }
        }
    }
    let mut changes = Vec::new();
    for i in 1..states.len() {
        let (a, b) = (states[i - 1], states[i]);
        let (mut h, mut g) = (a.home, a.guest);
        while h < b.home || g < b.guest {
            let side;
            if h < b.home {
                h += 1;
                side = "heim";
            } else {
                g += 1;
                side = "gast";
            }
            changes.push(Change { side: side.into(), home: h, guest: g, after_s: a.last_s, before_s: b.first_s });
        }
        // One goal each between two sightings: either side may have scored first. Offer the
        // other intermediate score too, so the report's order finds its change (Frid/Mühl
        // 19.12.: 8:10 -> 9:11 with the guest goal first).
        if b.home - a.home == 1 && b.guest - a.guest == 1 {
            let ch =
                Change { side: "gast".into(), home: a.home, guest: b.guest, after_s: a.last_s, before_s: b.first_s };
            changes.insert(changes.len() - 2, ch);
        }
    }
    (states, changes)
}

/// Alignment of the score readings to the report: how much of it the board showed.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Alignment {
    pub states: Vec<State>,
    pub changes: Vec<Change>,
    /// report scores (0:0 included) read on the board at least once
    pub seen: usize,
    /// report scores, 0:0 included
    pub total: usize,
    /// readings that contradict the score they were assigned to (misreads, flicker)
    pub contradicting: usize,
    pub readings: usize,
}

/// Report scores the board must show at least before the alignment is trusted.
pub const MIN_ALIGNED_STATES: usize = 3;

/// align_to_report assigns every score reading to one score of the report, in report order
/// (0:0, then the score after each goal), so that as many readings as possible agree: a
/// reading of both scores counts +1 when it matches and −1 when not, a reading of one side
/// ±0.3. The scores only advance, so single misread or flickering frames cannot invent or
/// reorder goals (`timeline` must confirm each state by repeated equal readings and loses
/// the order after a misread). A score whose change the board did not show lies between the
/// neighbouring scores that were seen. None when the board showed fewer than
/// MIN_ALIGNED_STATES report scores (no report, a board read wrongly, sides swapped).
/// Frid/Mühl 19.12.: 52 of 54 goals with a board window (timeline: 49), Mössingen 15.11.:
/// 48 of 48 (45).
pub fn align_to_report(rs: &[Reading], scores: &[(i64, i64)], min_conf: f64) -> Option<Alignment> {
    let mut st: Vec<(i64, i64)> = vec![(0, 0)];
    st.extend_from_slice(scores);
    let k = st.len();
    let mut reads: Vec<&Reading> =
        rs.iter().filter(|r| (r.home >= 0 || r.guest >= 0) && r.score_conf >= min_conf).collect();
    reads.sort_by(|a, b| a.time_s.total_cmp(&b.time_s));
    if scores.is_empty() || reads.is_empty() || k > u16::MAX as usize {
        return None;
    }
    let emit = |r: &Reading, i: usize| -> f64 {
        let (h, g) = st[i];
        match (r.home >= 0, r.guest >= 0) {
            (true, true) => {
                if (r.home, r.guest) == (h, g) {
                    1.0
                } else {
                    -1.0
                }
            }
            (true, false) => {
                if r.home == h {
                    0.3
                } else {
                    -0.3
                }
            }
            _ => {
                if r.guest == g {
                    0.3
                } else {
                    -0.3
                }
            }
        }
    };
    // dp[i]: best sum with the current reading at score i; back: the score of the previous
    // reading (any i' <= i)
    let mut dp = vec![f64::NEG_INFINITY; k];
    dp[0] = 0.0;
    let mut back: Vec<u16> = Vec::with_capacity(reads.len() * k);
    let mut next = vec![0.0; k];
    for r in &reads {
        let (mut best, mut arg) = (f64::NEG_INFINITY, 0usize);
        for i in 0..k {
            if dp[i] > best {
                (best, arg) = (dp[i], i);
            }
            next[i] = best + emit(r, i);
            back.push(arg as u16);
        }
        std::mem::swap(&mut dp, &mut next);
    }
    let mut at = (0..k).max_by(|&a, &b| dp[a].total_cmp(&dp[b]))?;
    let mut assign = vec![0usize; reads.len()];
    for j in (0..reads.len()).rev() {
        assign[j] = at;
        at = back[j * k + at] as usize;
    }
    // per score: first and last reading of both sides that matches it
    let mut seen: Vec<Option<State>> = vec![None; k];
    let mut contradicting = 0;
    let mut agree = vec![false; reads.len()];
    for (j, (r, &i)) in reads.iter().zip(&assign).enumerate() {
        if emit(r, i) < 0.0 {
            contradicting += 1;
            continue;
        }
        agree[j] = true;
        if r.home < 0 || r.guest < 0 {
            continue;
        }
        let s =
            seen[i].get_or_insert(State { home: st[i].0, guest: st[i].1, first_s: r.time_s, last_s: r.time_s, n: 0 });
        s.last_s = r.time_s;
        s.n += 1;
    }
    let n_seen = seen.iter().flatten().count();
    if n_seen < MIN_ALIGNED_STATES {
        return None;
    }
    // A goal changes one side: its window runs from the last agreeing reading of that side's
    // old value to the first of its new value (one-sided readings count: a multiplexed board
    // shows the sides in turn).
    let side_of = |r: &Reading, home: bool| if home { r.home } else { r.guest };
    let mut changes = Vec::new();
    for i in 1..k {
        let home = st[i].0 > st[i - 1].0;
        let (old, new) = if home { (st[i - 1].0, st[i].0) } else { (st[i - 1].1, st[i].1) };
        let after = (0..reads.len()).rev().find(|&j| agree[j] && assign[j] < i && side_of(reads[j], home) == old);
        let before = (0..reads.len()).find(|&j| agree[j] && assign[j] >= i && side_of(reads[j], home) == new);
        let (Some(a), Some(b)) = (after, before) else { continue };
        let side = if home { "heim" } else { "gast" };
        changes.push(Change {
            side: side.into(),
            home: st[i].0,
            guest: st[i].1,
            after_s: reads[a].time_s,
            before_s: reads[b].time_s,
        });
    }
    Some(Alignment {
        states: seen.into_iter().flatten().collect(),
        changes,
        seen: n_seen,
        total: k,
        contradicting,
        readings: reads.len(),
    })
}

/// ClockAnchors returns clock readings confirmed by a neighbour: another reading within
/// max_gap_s whose clock difference matches the video time difference (±1.5 s), i.e. the
/// clock ran.
pub fn clock_anchors(rs: &[Reading], min_conf: f64, max_gap_s: f64) -> Vec<ClockAnchor> {
    let mut good: Vec<Reading> = rs.iter().filter(|r| r.clock_s >= 0 && r.conf >= min_conf).copied().collect();
    hb_gocompat::sort::slice(&mut good, |a, b| a.time_s < b.time_s);
    let mut out = Vec::new();
    for (i, r) in good.iter().enumerate() {
        // Confirmed by a reading 0.3..max_gap_s away whose clock moved as much. Search by
        // time, not by a few neighbouring readings: read in every frame (flickering LED
        // boards), the next readings all lie within 0.3 s.
        let near = |j: usize| (good[j].time_s - r.time_s).abs() <= max_gap_s;
        let confirms = |j: usize| {
            let dt = good[j].time_s - r.time_s;
            let dc = (good[j].clock_s - r.clock_s) as f64;
            dt.abs() > 0.3 && (dc - dt).abs() <= 1.5
        };
        let before = (0..i).rev().take_while(|&j| near(j));
        let after = (i + 1..good.len()).take_while(|&j| near(j));
        let ok = before.chain(after).any(confirms);
        if ok {
            out.push(ClockAnchor { video_s: r.time_s, game_s: r.clock_s });
        }
    }
    out
}

/// ToVideo maps a game second to video time with the nearest clock anchor (clock
/// running). None without anchors.
pub fn to_video(anchors: &[ClockAnchor], game_s: f64) -> Option<f64> {
    to_video_near(anchors, game_s).map(|(v, _)| v)
}

/// ToVideoNear is ToVideo plus how many game seconds the anchor lies away: the further,
/// the more stoppages may lie in between. Returns (video_s, away_s).
pub fn to_video_near(anchors: &[ClockAnchor], game_s: f64) -> Option<(f64, f64)> {
    let (mut best, mut bd) = (0.0, f64::INFINITY);
    for a in anchors {
        let d = (a.game_s as f64 - game_s).abs();
        if d < bd {
            best = a.video_s + game_s - a.game_s as f64;
            bd = d;
        }
    }
    if bd.is_infinite() && bd > 0.0 { None } else { Some((best, bd)) }
}

/// to_video_range maps a game second to the video times it can have: from the anchors just
/// before and after it on the game clock, the earliest (clock ran on from the anchor before)
/// and the latest (clock ran without a stop up to the anchor after). Stoppages between the
/// two anchors (timeouts, penalties) make the range wider; the nearest anchor alone would
/// put the moment on the wrong side of the stoppage. None without anchors.
pub fn to_video_range(anchors: &[ClockAnchor], game_s: f64) -> Option<(f64, f64)> {
    // before: the anchor with the largest game second <= game_s (latest video on ties: the
    // clock stood still), after: the smallest game second >= game_s (earliest video)
    let mut before: Option<&ClockAnchor> = None;
    let mut after: Option<&ClockAnchor> = None;
    for a in anchors {
        let g = a.game_s as f64;
        if g <= game_s
            && before.is_none_or(|b| a.game_s > b.game_s || (a.game_s == b.game_s && a.video_s > b.video_s))
        {
            before = Some(a);
        }
        if g >= game_s
            && after.is_none_or(|b| a.game_s < b.game_s || (a.game_s == b.game_s && a.video_s < b.video_s))
        {
            after = Some(a);
        }
    }
    let early = before.map(|b| b.video_s + game_s - b.game_s as f64);
    let late = after.map(|a| a.video_s - (a.game_s as f64 - game_s));
    match (early, late) {
        (Some(e), Some(l)) if l >= e => Some((e, l)),
        // inconsistent anchors (a misread survived): the nearer one
        (Some(e), Some(l)) => {
            let (b, a) = (before.unwrap(), after.unwrap());
            Some(if game_s - b.game_s as f64 <= a.game_s as f64 - game_s { (e, e) } else { (l, l) })
        }
        (Some(e), None) => Some((e, e)),
        (None, Some(l)) => Some((l, l)),
        (None, None) => None,
    }
}

// Clock filter: an anchor counts only if most anchors around it (±CLOCK_SUPPORT_S video
// seconds) share its offset video − game within CLOCK_OFFSET_TOL_S. Two misread clock values
// close together confirm each other as "running" in boardtime::clock_anchors; they would
// pull far events into the range.
pub const CLOCK_SUPPORT_S: f64 = 20.0;
pub const CLOCK_OFFSET_TOL_S: f64 = 2.0;
/// anchors with the same offset, itself included
pub const CLOCK_MIN_SUPPORT: i64 = 3;

fn sorted_by_video(clock: &[ClockAnchor]) -> Vec<ClockAnchor> {
    let mut as_ = clock.to_vec();
    hb_gocompat::sort::slice(&mut as_, |a, b| a.video_s < b.video_s);
    as_
}

/// ConsistentClock drops clock anchors whose offset disagrees with their neighbourhood.
pub fn consistent_clock(clock: &[ClockAnchor]) -> Vec<ClockAnchor> {
    let as_ = sorted_by_video(clock);
    let mut out = Vec::new();
    let mut lo = 0;
    for a in &as_ {
        while as_[lo].video_s < a.video_s - CLOCK_SUPPORT_S {
            lo += 1;
        }
        let off = a.video_s - a.game_s as f64;
        let (mut same, mut all) = (0, 0);
        let mut j = lo;
        while j < as_.len() && as_[j].video_s <= a.video_s + CLOCK_SUPPORT_S {
            all += 1;
            if (as_[j].video_s - as_[j].game_s as f64 - off).abs() <= CLOCK_OFFSET_TOL_S {
                same += 1;
            }
            j += 1;
        }
        if same >= CLOCK_MIN_SUPPORT && 2 * same >= all {
            out.push(*a);
        }
    }
    out
}


#[cfg(test)]
mod tests;
