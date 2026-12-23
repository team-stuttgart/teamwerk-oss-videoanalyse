//! Global number assignment over track pieces (player-identity spec, change
//! number-coverage):
//!
//!   - tracks are cut into pieces wherever they may switch persons: in the substitution
//!     zone, at gaps and while a team mate is closer than ContactM;
//!   - every piece of a team gets one of the team's numbers or stays unknown, jointly for
//!     all pieces: readings (also weak ones) give the likelihood of each number, the
//!     appearance (team mean removed) is compared with the mean appearance of the pieces
//!     currently holding each number, consecutive pieces of one track prefer the same
//!     number, and pieces that overlap in time never share a number;
//!   - the assignment starts from the readings and is improved piece by piece (iterated
//!     conditional modes) until nothing changes.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use crate::Rosters;
use crate::numbers::{NPoint, NResult, NTrack, mean_emb, normalize};

/// GConfig of the global assignment.
#[derive(Clone)]
pub struct GConfig {
    pub in_zone: Option<std::sync::Arc<dyn Fn(f64, f64) -> bool + Send + Sync>>,
    /// team mate closer than this: the piece ends
    pub contact_m: f64,
    /// pause between two points that ends a piece
    pub max_gap_s: f64,
    /// shorter pieces are not assigned
    pub min_points: i64,
    /// weight of the reading log-likelihood
    pub read_weight: f64,
    /// cost per second and unit of appearance distance (full for >= app_full_pts points)
    pub app_weight: f64,
    pub app_full_pts: i64,
    /// cost when consecutive pieces of a track get different numbers (cut at a contact)
    pub same_track: f64,
    /// SameTrackGap: the same across a gap of the track away from the substitution zone.
    /// A player leaves the court only through the zone, so the tracker followed one
    /// person: a different number there is a reading or appearance error, not a
    /// substitution.
    pub same_track_gap: f64,
    /// NearZone: a gap of a track next to the substitution zone may be a substitution (the
    /// player left and another came): there the pieces are not linked. None = gaps never
    /// link.
    pub near_zone: Option<std::sync::Arc<dyn Fn(f64, f64) -> bool + Send + Sync>>,
    /// cost per second of leaving a piece without number
    pub unknown_cost: f64,
    /// a number needs this much confident reading weight in the run to be used
    pub min_number_ev: f64,
    /// MinDigitEv: the same for a one-digit number. Stripes and prints are easily read as
    /// one digit; at Leonberg three stray readings of 7 (no player wore it) made 7 a
    /// candidate and the exclusion pass gave it 3788 positions.
    pub min_digit_ev: f64,
    /// readings from this probability are confident
    pub confident_p: f64,
    pub sweeps: i64,
    /// gaps up to this long between equal numbers on a track are filled
    pub fill_s: f64,
    /// appearance distance assumed without prototype (typical for one player)
    pub neutral_dist: f64,
    /// exclusion pass: only numbers whose prototype is closer than this
    pub free_max_dist: f64,
    /// exclusion pass: the number must be free at this share of the piece
    pub free_share: f64,
    /// a number known only from report anchors goes to pieces without its readings only
    /// up to this appearance distance.
    pub anchor_max_dist: f64,
    /// A number without a reading in the piece (and not on a linked piece of its track
    /// whose chain has read it) only up to this appearance distance. Team mates wear the same kit: on the Mössingen
    /// game the nearest prototype was the right player for only 74 % of long, clearly read
    /// pieces; up to 0.3 the wrong one became rare (5 %). Before, anything below 1 (any
    /// positive similarity) could take a number, and a third of the pieces checked against
    /// hidden readings got a wrong one.
    pub app_max_dist: f64,
    /// ... and only when no other number's prototype is within this margin of it (two
    /// look-alikes are no evidence for either).
    pub app_margin: f64,
    /// Fill points between pieces only when both sides carry the same number; between two
    /// different numbers the hand-over point is unknown and a guess made the number jump.
    pub fill_same_only: bool,
}

impl Default for GConfig {
    fn default() -> Self {
        GConfig {
            in_zone: None,
            contact_m: 1.0,
            max_gap_s: 0.5,
            min_points: 5,
            read_weight: 1.0,
            app_weight: 4.0,
            app_full_pts: 30,
            neutral_dist: 0.3,
            same_track: 3.0,
            same_track_gap: 10.0,
            near_zone: None,
            unknown_cost: 4.0,
            min_number_ev: 1.8,
            min_digit_ev: 5.4,
            confident_p: 0.9,
            sweeps: 20,
            fill_s: 5.0,
            free_max_dist: 1.0,
            free_share: 0.9,
            anchor_max_dist: 0.3,
            app_max_dist: 0.3,
            app_margin: 0.1,
            fill_same_only: true,
        }
    }
}

struct Piece {
    track: usize,
    from: usize,
    to: usize, // point indices
    from_s: f64,
    to_s: f64,
    team: String,
    n: usize, // points with embedding
    emb: Option<Vec<f64>>,
    ll: BTreeMap<i64, f64>, // reading log-likelihood ratio per number
    label: i64,
    /// number set by hand (Hand reading), 0 = none
    fixed: i64,
    prev: Option<usize>, // neighbours on the same track (across contact cuts and gaps away from the zone)
    next: Option<usize>,
    /// cost of a different number than prev
    prev_cost: f64,
    /// the other pieces of the same track
    sibs: Vec<usize>,
    /// numbers read (or set by hand) somewhere in the chain of linked pieces this piece
    /// belongs to: only these may pass along the links
    chain: BTreeSet<i64>,
}

/// HAND_MAX_GAP_S: a hand reading outside every piece fixes the nearest piece of its track
/// up to this far away.
pub const HAND_MAX_GAP_S: f64 = 1.0;

fn key(t: f64) -> i64 {
    (t * 1000.0).round() as i64
}

fn size(pc: &Piece) -> f64 {
    (pc.to - pc.from + 1) as f64 / 30.0
}

fn overlaps(a: &Piece, b: &Piece) -> bool {
    a.from_s <= b.to_s && b.from_s <= a.to_s
}

fn allowed(rosters: &Rosters, team: &str, n: i64) -> bool {
    match rosters.get(team) {
        None => true,
        Some(r) => r.contains(&n),
    }
}

type Proto = HashMap<i64, Vec<f64>>;

/// A piece shapes the prototype of its number only when it holds that number on its own
/// evidence (a reading in the piece, or set by hand). Pieces that got the number from their
/// look alone would otherwise pull the prototype towards themselves, and look-alikes of
/// look-alikes followed: a rarely read number (17: 42 readings in a game) collected 40
/// minutes that way.
fn vouches(pc: &Piece, n: i64) -> bool {
    n != 0 && (pc.fixed == n || pc.ll.get(&n).is_some_and(|&w| w > 0.0))
}

fn add(proto: &mut Proto, pc: &Piece, n: i64, sign: f64) {
    let Some(emb) = &pc.emb else { return };
    if !vouches(pc, n) {
        return;
    }
    let p = proto.entry(n).or_insert_with(|| vec![0.0; emb.len()]);
    for (i, &v) in emb.iter().enumerate() {
        p[i] += sign * v * pc.n as f64;
    }
}

/// cost of piece pc holding number n (0 = unknown), given the other labels
fn cost(pieces: &[Piece], proto: &Proto, cfg: &GConfig, seen: Option<&BTreeSet<i64>>, k: usize, n: i64) -> f64 {
    let pc = &pieces[k];
    if pc.fixed != 0 && n != pc.fixed {
        return f64::INFINITY;
    }
    let mut c = 0.0;
    let mut linked = false;
    if let Some(nb) = pc.prev {
        let l = pieces[nb].label;
        linked |= l == n && n != 0 && pc.chain.contains(&n);
        if l != 0 && l != n {
            c += pc.prev_cost;
        }
    }
    if let Some(nb) = pc.next {
        let l = pieces[nb].label;
        linked |= l == n && n != 0 && pc.chain.contains(&n);
        if l != 0 && l != n {
            c += pieces[nb].prev_cost;
        }
    }
    if n == 0 {
        return c + cfg.unknown_cost * size(pc);
    }
    c -= cfg.read_weight * pc.ll.get(&n).copied().unwrap_or(0.0);
    let mut d = cfg.neutral_dist; // no appearance evidence
    let mut raw = f64::INFINITY;
    if let (Some(emb), Some(p)) = (&pc.emb, proto.get(&n)) {
        raw = cos_dist64(emb, &without_track(pieces, k, p, n));
        if raw != f64::INFINITY {
            let w = f64::min(1.0, pc.n as f64 / cfg.app_full_pts as f64);
            d = w * raw + (1.0 - w) * cfg.neutral_dist;
        }
    }
    let read = pc.ll.get(&n).copied().unwrap_or(0.0) != 0.0;
    if !seen.is_some_and(|s| s.contains(&n)) && !read && d > cfg.anchor_max_dist {
        return f64::INFINITY;
    }
    // without reading or link the look must be measured and close (a short piece's blend
    // with the neutral distance is no evidence)
    if !read && !linked {
        if raw > cfg.app_max_dist {
            return f64::INFINITY;
        }
        let emb = pc.emb.as_ref().unwrap(); // raw is finite
        let rival = proto
            .iter()
            .filter(|(m, _)| **m != n)
            .any(|(&m, p)| cos_dist64(emb, &without_track(pieces, k, p, m)) < raw + cfg.app_margin);
        if rival {
            return f64::INFINITY;
        }
    }
    c + cfg.app_weight * size(pc) * d
}

/// The prototype of number n without the pieces of piece k's own track that hold n: a
/// track must not vouch for itself (its other pieces look like it by construction, so a
/// wrong number spread along a track would confirm itself).
fn without_track(pieces: &[Piece], k: usize, p: &[f64], n: i64) -> Vec<f64> {
    let mut pr = p.to_vec();
    for &o in pieces[k].sibs.iter().chain(std::iter::once(&k)) {
        let q = &pieces[o];
        if q.label != n || !vouches(q, n) {
            continue;
        }
        if let Some(e) = &q.emb {
            for i in 0..pr.len() {
                pr[i] -= e[i] * q.n as f64;
            }
        }
    }
    pr
}

type Occ = HashMap<String, HashMap<i64, HashSet<i64>>>;

fn occupied(occ: &Occ, team: &str, k: i64, n: i64) -> bool {
    occ.get(team).and_then(|m| m.get(&k)).is_some_and(|s| s.contains(&n))
}

fn use_num(occ: &mut Occ, team: &str, t: f64, n: i64) {
    occ.entry(team.to_string()).or_default().entry(key(t)).or_default().insert(n);
}

/// AssignGlobal runs the global assignment and returns the number per track point.
///
/// Go visits the reading likelihoods of a piece in map order when choosing the start
/// label; with exactly equal sums the choice was random there, here the smallest number
/// wins.
pub fn assign_global(tracks: &[NTrack], rosters: &Rosters, cfg: &GConfig) -> NResult {
    let mut res = NResult::default();
    // Team positions per time for the contact test.
    let mut at: HashMap<i64, Vec<(i64, f64, f64)>> = HashMap::new();
    for t in tracks {
        if t.team.is_empty() {
            continue;
        }
        for p in &t.points {
            at.entry(key(p.time_s)).or_default().push((t.id, p.x, p.y));
        }
    }
    let mut team_of: HashMap<i64, &str> = HashMap::new();
    for t in tracks {
        team_of.insert(t.id, &t.team);
    }
    let contact = |t: &NTrack, p: &NPoint| -> bool {
        if let Some(os) = at.get(&key(p.time_s)) {
            for &(track, x, y) in os {
                if track != t.id
                    && team_of.get(&track).copied().unwrap_or("") == t.team
                    && (x - p.x).hypot(y - p.y) < cfg.contact_m
                {
                    return true;
                }
            }
        }
        false
    };
    let mut pieces: Vec<Piece> = Vec::new();
    for (ti, t) in tracks.iter().enumerate() {
        res.point_number.insert(t.id, vec![0; t.points.len()]);
        res.point_piece.insert(t.id, vec![0; t.points.len()]);
        if t.team.is_empty() {
            continue;
        }
        let mut cur: Option<Piece> = None;
        let mut last: Option<usize> = None;
        let mut last_p: Option<&NPoint> = None;
        // cuts since the last piece: a contact (swap possible) or only gaps away from the zone
        let (mut contact_since, mut gap_since) = (false, false);
        // Ends the current piece; a too short one passes its link reason on to the next.
        let flush = |cur: &mut Option<Piece>,
                     last: &mut Option<usize>,
                     contact_since: &mut bool,
                     gap_since: &mut bool,
                     pieces: &mut Vec<Piece>| {
            if let Some(mut c) = cur.take() {
                if (c.to - c.from + 1) as i64 >= cfg.min_points {
                    let k = pieces.len();
                    if let Some(l) = *last {
                        if c.prev_cost > 0.0 {
                            c.prev = Some(l);
                            pieces[l].next = Some(k);
                        }
                    }
                    pieces.push(c);
                    *last = Some(k);
                } else {
                    *contact_since = *contact_since || c.prev_cost == cfg.same_track;
                    *gap_since = *gap_since || c.prev_cost == cfg.same_track_gap;
                }
            }
        };
        for (i, p) in t.points.iter().enumerate() {
            let zone = cfg.in_zone.as_ref().is_some_and(|f| f(p.x, p.y));
            let gap = last_p.is_some_and(|lp| p.time_s - lp.time_s > cfg.max_gap_s);
            if zone {
                flush(&mut cur, &mut last, &mut contact_since, &mut gap_since, &mut pieces);
                (last, contact_since, gap_since) = (None, false, false);
                last_p = Some(p);
                continue;
            }
            if gap {
                flush(&mut cur, &mut last, &mut contact_since, &mut gap_since, &mut pieces);
                let lp = last_p.unwrap();
                let near = match &cfg.near_zone {
                    None => true,
                    Some(f) => f(lp.x, lp.y) || f(p.x, p.y),
                };
                if near {
                    (last, contact_since, gap_since) = (None, false, false); // may be a substitution
                } else {
                    gap_since = true;
                }
            }
            last_p = Some(p);
            if contact(t, p) {
                if cur.is_some() {
                    flush(&mut cur, &mut last, &mut contact_since, &mut gap_since, &mut pieces);
                }
                contact_since = true;
                continue;
            }
            let c = cur.get_or_insert_with(|| {
                let prev_cost = if contact_since {
                    cfg.same_track
                } else if gap_since {
                    cfg.same_track_gap
                } else {
                    0.0
                };
                (contact_since, gap_since) = (false, false);
                Piece {
                    track: ti,
                    from: i,
                    to: i,
                    from_s: p.time_s,
                    to_s: p.time_s,
                    team: t.team.clone(),
                    n: 0,
                    emb: None,
                    ll: BTreeMap::new(),
                    label: 0,
                    fixed: 0,
                    prev: None,
                    next: None,
                    prev_cost,
                    sibs: Vec::new(),
                    chain: BTreeSet::new(),
                }
            });
            c.to = i;
            c.to_s = p.time_s;
        }
        flush(&mut cur, &mut last, &mut contact_since, &mut gap_since, &mut pieces);
    }
    res.sections = pieces.len() as i64;
    let mut of_track: HashMap<usize, Vec<usize>> = HashMap::new();
    for (k, pc) in pieces.iter().enumerate() {
        of_track.entry(pc.track).or_default().push(k);
    }
    for (k, pc) in pieces.iter_mut().enumerate() {
        pc.sibs = of_track[&pc.track].iter().copied().filter(|&o| o != k).collect();
    }
    // Appearance: mean embedding per piece with the team mean removed.
    let mut team_sum: HashMap<String, Vec<f64>> = HashMap::new();
    for pc in &pieces {
        for p in &tracks[pc.track].points[pc.from..=pc.to] {
            let Some(e) = &p.emb else { continue };
            let ts = team_sum.entry(pc.team.clone()).or_insert_with(|| vec![0.0; e.len()]);
            for (i, &v) in e.iter().enumerate() {
                ts[i] += v as f64;
            }
        }
    }
    let team_mean: HashMap<String, Vec<f32>> = team_sum.iter().map(|(k, v)| (k.clone(), normalize(v))).collect();
    for pc in pieces.iter_mut() {
        let pts: Vec<&NPoint> = tracks[pc.track].points[pc.from..=pc.to].iter().filter(|p| p.emb.is_some()).collect();
        let Some(m) = mean_emb(pts.iter().copied()) else { continue };
        let tm = &team_mean[&pc.team];
        let c: Vec<f64> = (0..m.len()).map(|i| (m[i] - tm[i]) as f64).collect();
        let c32 = normalize(&c);
        pc.n = pts.len();
        pc.emb = Some(c32.iter().map(|&x| x as f64).collect());
    }
    // Numbers in use: confident reading weight per team and number. A number known only
    // from report anchors (never read by the camera) spreads only to pieces that look
    // clearly alike (anchor_max_dist) and takes no part in the exclusion pass: being always
    // free, it would otherwise collect every open piece of the team.
    let mut conf: BTreeMap<String, BTreeMap<i64, f64>> = BTreeMap::new();
    let mut seen_by_camera: HashMap<String, BTreeSet<i64>> = HashMap::new();
    for t in tracks {
        if t.team.is_empty() {
            continue;
        }
        let m = conf.entry(t.team.clone()).or_default();
        let seen = seen_by_camera.entry(t.team.clone()).or_default();
        for r in &t.readings {
            if r.p >= cfg.confident_p && allowed(rosters, &t.team, r.number) {
                *m.entry(r.number).or_insert(0.0) += r.p;
                if !r.anchor && !r.hand {
                    seen.insert(r.number);
                }
            }
        }
    }
    // Hand readings fix the piece that holds them, or the nearest piece of the track
    // within HAND_MAX_GAP_S (a reading in a contact frame lies between pieces).
    let mut hand: HashMap<String, BTreeSet<i64>> = HashMap::new();
    for t in tracks {
        for r in &t.readings {
            if !r.hand || t.team.is_empty() || !allowed(rosters, &t.team, r.number) {
                continue;
            }
            let mut best: Option<usize> = None;
            let mut bd = HAND_MAX_GAP_S;
            for (k, pc) in pieces.iter().enumerate() {
                if tracks[pc.track].id != t.id {
                    continue;
                }
                let d = f64::max(0.0, f64::max(pc.from_s - r.time_s, r.time_s - pc.to_s));
                if d <= bd {
                    best = Some(k);
                    bd = d;
                }
            }
            if let Some(k) = best {
                pieces[k].fixed = r.number;
                hand.entry(t.team.clone()).or_default().insert(r.number);
            }
        }
    }
    let mut labels: HashMap<String, Vec<i64>> = HashMap::new();
    for (team, m) in &conf {
        let l = labels.entry(team.clone()).or_default();
        for (&n, &w) in m {
            if w >= cfg.min_number_ev && (n >= 10 || w >= cfg.min_digit_ev) || hand.get(team).is_some_and(|h| h.contains(&n)) {
                l.push(n);
            }
        }
        l.sort_unstable();
    }
    let empty: Vec<i64> = Vec::new();
    let labels_of = |team: &str| -> &Vec<i64> { labels.get(team).unwrap_or(&empty) };
    // Reading likelihood per piece: a reading of n with probability p supports n with
    // log(p / q), q = (1-p) / (K-1) spread over the other numbers.
    //
    // A single digit that is part of a two-digit number read confidently on the same track
    // is likely that number half hidden (a "8" on a track that shows "18"): it counts half
    // for the two-digit number(s) and half for itself, instead of only against them.
    let full: HashMap<usize, BTreeSet<i64>> = pieces
        .iter()
        .map(|pc| pc.track)
        .collect::<BTreeSet<usize>>()
        .into_iter()
        .map(|ti| {
            let t = &tracks[ti];
            let set = t
                .readings
                .iter()
                .filter(|r| r.number >= 10 && r.p >= cfg.confident_p && labels_of(&t.team).contains(&r.number))
                .map(|r| r.number)
                .collect();
            (ti, set)
        })
        .collect();
    for pc in pieces.iter_mut() {
        let kk = labels_of(&pc.team).len().max(2) as f64;
        for r in &tracks[pc.track].readings {
            if r.time_s < pc.from_s - 0.05 || r.time_s > pc.to_s + 0.05 {
                continue;
            }
            let own = !rosters.get(&pc.team).is_some_and(|ro| !ro.contains(&r.number));
            let whole: Vec<i64> = if r.number < 10 {
                full[&pc.track].iter().copied().filter(|&n| n % 10 == r.number || n / 10 == r.number).collect()
            } else {
                Vec::new()
            };
            if !own && whole.is_empty() {
                continue;
            }
            let p = f64::min(r.p, 0.99);
            let q = (1.0 - p) / (kk - 1.0);
            let w = (p / q).ln();
            if whole.is_empty() {
                *pc.ll.entry(r.number).or_insert(0.0) += w;
                continue;
            }
            let part = if own { 0.5 } else { 1.0 };
            for &n in &whole {
                *pc.ll.entry(n).or_insert(0.0) += w * part / whole.len() as f64;
            }
            if own {
                *pc.ll.entry(r.number).or_insert(0.0) += w * 0.5;
            }
        }
    }
    // Chains of linked pieces and the numbers read in them.
    {
        let mut k = 0;
        while k < pieces.len() {
            if pieces[k].prev.is_some() {
                k += 1;
                continue;
            }
            let mut members = vec![k];
            while let Some(nx) = pieces[*members.last().unwrap()].next {
                members.push(nx);
            }
            let nums: BTreeSet<i64> = members
                .iter()
                .flat_map(|&m| {
                    let pc = &pieces[m];
                    pc.ll.iter().filter(|(_, w)| **w > 0.0).map(|(n, _)| *n).chain((pc.fixed != 0).then_some(pc.fixed))
                })
                .collect();
            for &m in &members {
                pieces[m].chain = nums.clone();
            }
            k += 1;
        }
    }
    // Start: best reading if it is supported, else unknown.
    for pc in pieces.iter_mut() {
        let (mut best, mut bw) = (0, 0.0);
        for (&n, &w) in &pc.ll {
            if w > bw && labels_of(&pc.team).contains(&n) {
                best = n;
                bw = w;
            }
        }
        if bw * cfg.read_weight > cfg.unknown_cost {
            pc.label = best;
        }
        if pc.fixed != 0 {
            pc.label = pc.fixed;
        }
    }
    let mut by_team: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (k, pc) in pieces.iter().enumerate() {
        by_team.entry(pc.team.clone()).or_default().push(k);
    }
    // resolve conflicts: strongest reading support keeps the number
    for ps in by_team.values_mut() {
        let llof = |pc: &Piece| pc.ll.get(&pc.label).copied().unwrap_or(0.0);
        hb_gocompat::sort::slice(ps, |&i, &j| {
            let (a, b) = (&pieces[i], &pieces[j]);
            if (a.fixed != 0) != (b.fixed != 0) {
                return a.fixed != 0;
            }
            llof(a) > llof(b)
        });
        for i in 0..ps.len() {
            let a = ps[i];
            if pieces[a].label == 0 {
                continue;
            }
            for &b in &ps[..i] {
                if pieces[b].label == pieces[a].label && overlaps(&pieces[a], &pieces[b]) {
                    // two hand numbers in conflict: the first wins
                    pieces[a].label = 0;
                    pieces[a].fixed = 0;
                    break;
                }
            }
        }
    }
    // Costs scale with the piece length (seconds of positions), so that a long piece
    // outweighs short fragments; readings enter with their summed log-likelihood.
    for (team, ps) in &by_team {
        let seen = seen_by_camera.get(team);
        let mut proto: Proto = HashMap::new();
        for &k in ps {
            add(&mut proto, &pieces[k], pieces[k].label, 1.0);
        }
        let mut order = ps.clone();
        hb_gocompat::sort::slice(&mut order, |&i, &j| size(&pieces[i]) > size(&pieces[j]));
        let mut cands = vec![0i64];
        cands.extend(labels_of(team));
        for _sweep in 0..cfg.sweeps {
            let mut changed = false;
            for &k in &order {
                let lab = pieces[k].label;
                let cur = cost(&pieces, &proto, cfg, seen, k, lab);
                let (mut best_l, mut best_d) = (lab, 0.0);
                let mut best_evict: Vec<usize> = Vec::new();
                for &n in &cands {
                    if n == lab {
                        continue;
                    }
                    let mut delta = cost(&pieces, &proto, cfg, seen, k, n) - cur;
                    let mut evict = Vec::new();
                    if n != 0 {
                        for &o in ps {
                            if o != k && pieces[o].label == n && overlaps(&pieces[o], &pieces[k]) {
                                evict.push(o);
                                delta += cost(&pieces, &proto, cfg, seen, o, 0) - cost(&pieces, &proto, cfg, seen, o, n);
                            }
                        }
                    }
                    if delta < best_d - 1e-9 {
                        best_l = n;
                        best_d = delta;
                        best_evict = evict;
                    }
                }
                if best_l == lab {
                    continue;
                }
                for &o in &best_evict {
                    let ol = pieces[o].label;
                    add(&mut proto, &pieces[o], ol, -1.0);
                    pieces[o].label = 0;
                }
                add(&mut proto, &pieces[k], lab, -1.0);
                pieces[k].label = best_l;
                add(&mut proto, &pieces[k], best_l, 1.0);
                changed = true;
            }
            if !changed {
                break;
            }
        }
    }
    for pp in res.point_piece.values_mut() {
        pp.iter_mut().for_each(|x| *x = -1);
    }
    for (k, pc) in pieces.iter().enumerate() {
        let pp = res.point_piece.get_mut(&tracks[pc.track].id).unwrap();
        for i in pc.from..=pc.to {
            pp[i] = k as i64;
        }
    }
    let mut ids: HashSet<(String, i64)> = HashSet::new();
    for pc in &pieces {
        if pc.label == 0 {
            continue;
        }
        ids.insert((pc.team.clone(), pc.label));
        let pn = res.point_number.get_mut(&tracks[pc.track].id).unwrap();
        for i in pc.from..=pc.to {
            pn[i] = pc.label;
        }
    }
    // Exclusion pass: pieces still without number take, point by point, the number that
    // is free at that moment (no other position of the team holds it) and whose
    // prototype looks most alike; a number is kept while it stays free.
    let mut occ: Occ = HashMap::new();
    for t in tracks {
        for (i, &n) in res.point_number[&t.id].iter().enumerate() {
            if n != 0 {
                use_num(&mut occ, &t.team, t.points[i].time_s, n);
            }
        }
    }
    for (team, ps) in &by_team {
        let mut proto: Proto = HashMap::new();
        for &k in ps {
            let pc = &pieces[k];
            let Some(emb) = &pc.emb else { continue };
            if !vouches(pc, pc.label) {
                continue;
            }
            let p = proto.entry(pc.label).or_insert_with(|| vec![0.0; emb.len()]);
            for (i, &v) in emb.iter().enumerate() {
                p[i] += v * pc.n as f64;
            }
        }
        let mut open: Vec<usize> = ps.iter().copied().filter(|&k| pieces[k].label == 0 && pieces[k].emb.is_some()).collect();
        hb_gocompat::sort::slice(&mut open, |&i, &j| size(&pieces[i]) > size(&pieces[j]));
        for &k in &open {
            let pc = &pieces[k];
            let emb = pc.emb.as_ref().unwrap();
            let mut cs: Vec<(i64, f64)> = Vec::new();
            for &n in labels_of(team) {
                let Some(p) = proto.get(&n) else { continue };
                if !seen_by_camera.get(team).is_some_and(|s| s.contains(&n)) {
                    continue;
                }
                let mut d = cos_dist64(emb, &without_track(&pieces, k, p, n));
                let linked = pc.chain.contains(&n) && [pc.prev, pc.next].into_iter().flatten().any(|nb| pieces[nb].label == n);
                let clear = || {
                    labels_of(team).iter().filter(|&&m| m != n).all(|&m| {
                        proto.get(&m).is_none_or(|q| cos_dist64(emb, &without_track(&pieces, k, q, m)) >= d + cfg.app_margin)
                    })
                };
                if d <= cfg.free_max_dist && (linked || (d <= cfg.app_max_dist && clear())) {
                    // the number of a linked piece of the same track first: same person
                    for nb in [pc.prev, pc.next].into_iter().flatten() {
                        if pieces[nb].label == n {
                            d -= 1.0;
                        }
                    }
                    cs.push((n, d));
                }
            }
            hb_gocompat::sort::slice(&mut cs, |a, b| a.1 < b.1);
            // one number for the whole piece (a player does not change numbers): the first
            // candidate free at nearly all its points; occupied points stay without
            let (from, to) = (pc.from, pc.to);
            let t = &tracks[pc.track];
            let pn = res.point_number.get_mut(&t.id).unwrap();
            let mut chosen = 0;
            for c in &cs {
                let free = (from..=to).filter(|&i| !occupied(&occ, team, key(t.points[i].time_s), c.0)).count();
                if (free as f64) < cfg.free_share * (to - from + 1) as f64 {
                    continue;
                }
                for i in from..=to {
                    if !occupied(&occ, team, key(t.points[i].time_s), c.0) {
                        pn[i] = c.0;
                        use_num(&mut occ, team, t.points[i].time_s, c.0);
                    }
                }
                chosen = c.0;
                break;
            }
            if chosen != 0 {
                pieces[k].label = chosen;
            }
        }
    }
    // Points in no piece (contact frames, too short pieces, gaps) between two numbered
    // points of a track: up to FillS long, the first half takes the number before, the
    // second half the number after; at the ends of a track the neighbouring number.
    for t in tracks {
        let pp = res.point_piece[&t.id].clone();
        let pn = res.point_number.get_mut(&t.id).unwrap();
        let zone = |k: usize| cfg.in_zone.as_ref().is_some_and(|f| f(t.points[k].x, t.points[k].y));
        let mut i = 0;
        while i < pn.len() {
            if pn[i] != 0 || pp[i] >= 0 {
                i += 1;
                continue;
            }
            let mut j = i;
            while j < pn.len() && pn[j] == 0 && pp[j] < 0 {
                j += 1;
            }
            // run [i, j)
            if t.points[j - 1].time_s - t.points[i].time_s <= cfg.fill_s {
                let before = if i > 0 { pn[i - 1] } else { 0 };
                let after = if j < pn.len() { pn[j] } else { 0 };
                if cfg.fill_same_only && before != 0 && after != 0 && before != after {
                    i = j;
                    continue;
                }
                let mid = (i + j) / 2;
                for k in i..j {
                    if zone(k) {
                        continue;
                    }
                    let mut n = before;
                    if (k >= mid && after != 0) || n == 0 {
                        n = after;
                    }
                    if n != 0 && !occupied(&occ, &t.team, key(t.points[k].time_s), n) {
                        pn[k] = n;
                        use_num(&mut occ, &t.team, t.points[k].time_s, n);
                    }
                }
            }
            i = j;
        }
    }
    res.identities = pieces.len() as i64;
    res.numbered = ids.len() as i64;
    res
}

/// cos_dist64 is the cosine distance of two vectors (not necessarily normalised).
fn cos_dist64(a: &[f64], b: &[f64]) -> f64 {
    let (mut dot, mut na, mut nb) = (0.0, 0.0, 0.0);
    for i in 0..a.len() {
        dot += a[i] * b[i];
        na += a[i] * a[i];
        nb += b[i] * b[i];
    }
    if na == 0.0 || nb == 0.0 {
        return f64::INFINITY;
    }
    1.0 - dot / f64::sqrt(na * nb)
}

