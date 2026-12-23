//! Role proposal per colour group, colour names and Lab conversion. Port of
//! internal/teams/propose.go.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{GK_GUEST, GK_HOME, GUEST, HOME, OTHER, REFEREE};

/// GroupStats describes one colour group (k-means cluster) for the role proposal.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GroupStats {
    /// detections in the group
    pub n: usize,
    /// share of all detections
    pub share: f64,
    /// mean number on the court per frame
    pub per_frame: f64,
    /// share of its detections on the court
    pub on_court: f64,
    /// share of its court positions in a goal area
    pub goal_share: f64,
    /// mean Lab (OpenCV 8 bit scale)
    pub torso: [f64; 3],
    pub shorts: [f64; 3],
    /// goal_dist_sum[h] / goal_dist_n[h]: mean distance of group h's people to the goal
    /// this group stands in, over the frames where one of its people is in a goal area. The
    /// goalkeeper's own team is nearer to its goal than the opponents, in defence and in
    /// attack.
    pub goal_dist_sum: Vec<f64>,
    pub goal_dist_n: Vec<f64>,
}

/// Suggestion is the proposed role of one group.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Suggestion {
    pub role: String,
    pub reason: String,
    pub sure: bool,
    /// groups of the same colour share a family
    pub family: usize,
}

/// KnownTeam is the jersey colour of a team from an earlier game (teams.json with roles).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct KnownTeam {
    pub name: String,
    /// mean Lab of its field players
    pub torso: [f64; 3],
    /// the earlier game
    pub from: String,
}

/// torso colour distance below which groups are the same jersey
pub(crate) const FAMILY_DIST: f64 = 22.0;
/// goalkeepers stand much in a goal area (referees almost never)
const GOAL_SHARE_GK: f64 = 0.3;
/// groups mostly off the court are spectators or officials at the bench
const MIN_ON_COURT: f64 = 0.5;
/// smaller groups are noise
const MIN_SHARE: f64 = 0.01;
/// more at once are field players of a split jersey colour
const MAX_REF_PER_FRM: f64 = 2.5;
/// an earlier team colour matches up to this distance
const KNOWN_DIST: f64 = 30.0;

/// torso_dist compares torso colours (lightness half weighted, as in the feature).
pub(crate) fn torso_dist(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0.25 * (a[0] - b[0]) * (a[0] - b[0]) + (a[1] - b[1]) * (a[1] - b[1]) + (a[2] - b[2]) * (a[2] - b[2])).sqrt()
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Family {
    pub(crate) members: Vec<usize>,
    n: usize,
    share: f64,
    per_frame: f64,
    on_court: f64,
    goal_sh: f64,
    torso: [f64; 3],
}

/// Propose suggests a role per group: groups of the same colour form a family; the two
/// families with most people on the court at once are the field teams, families mostly in
/// a goal area are goalkeepers (of the team nearer to their goal), small families on the
/// court are referees. home/guest are the team names; known lets an earlier game of the
/// same team decide which field team is home (else home is the larger one and marked
/// unsure). Returns the suggestion per group and, when an earlier game decided home and
/// guest, that game.
pub fn propose(gs: &[GroupStats], home: &str, guest: &str, known: &[KnownTeam]) -> (Vec<Suggestion>, String) {
    let mut out = vec![Suggestion::default(); gs.len()];
    let fams = families(gs);
    for (fi, f) in fams.iter().enumerate() {
        for &g in &f.members {
            out[g].family = fi;
        }
    }
    // field teams: most people at once, not in a goal area
    let mut cand: Vec<usize> = (0..fams.len())
        .filter(|&fi| {
            let f = &fams[fi];
            f.on_court >= MIN_ON_COURT && f.share >= MIN_SHARE && f.goal_sh < GOAL_SHARE_GK
        })
        .collect();
    cand.sort_by(|&a, &b| fams[b].per_frame.partial_cmp(&fams[a].per_frame).unwrap_or(std::cmp::Ordering::Equal));
    let mut role = vec![String::new(); fams.len()];
    let mut reason = vec![String::new(); fams.len()];
    let mut sure = vec![false; fams.len()];
    let mut from = String::new();
    if cand.len() >= 2 {
        let (a, b) = (cand[0], cand[1]);
        let (mut ha, mut hb) = (HOME, GUEST);
        let mut decided = false;
        for k in known {
            let (da, db) = (torso_dist(fams[a].torso, k.torso), torso_dist(fams[b].torso, k.torso));
            let (near, far) = if db < da { (db, da) } else { (da, db) };
            if near > KNOWN_DIST || far - near < 10.0 {
                continue;
            }
            let is_a = da < db;
            if k.name == home {
                decided = true;
                if !is_a {
                    (ha, hb) = (GUEST, HOME);
                }
            } else if k.name == guest {
                decided = true;
                if is_a {
                    (ha, hb) = (GUEST, HOME);
                }
            }
            if decided {
                from = k.from.clone();
                break;
            }
        }
        for (i, fi) in [a, b].into_iter().enumerate() {
            let r = [ha, hb][i];
            role[fi] = r.to_string();
            let mut why =
                format!("{}, {:.1} gleichzeitig auf dem Feld", color_name(fams[fi].torso), fams[fi].per_frame);
            if decided {
                why += &format!("; {} trug diese Farbe in {}", team_name(r, home, guest), from);
            } else {
                why += "; Heim oder Gast unklar – bitte prüfen";
            }
            reason[fi] = why;
            sure[fi] = decided;
        }
    }
    let mut team_fam: BTreeMap<String, usize> = BTreeMap::new();
    for (fi, r) in role.iter().enumerate() {
        if !r.is_empty() {
            team_fam.insert(r.clone(), fi);
        }
    }
    // goalkeepers: the team nearer to their goal
    struct Gk {
        fi: usize,
        team: &'static str,
        margin: f64,
    }
    let mut gks: Vec<Gk> = Vec::new();
    for (fi, f) in fams.iter().enumerate() {
        if !role[fi].is_empty() {
            continue;
        }
        if f.on_court < MIN_ON_COURT {
            role[fi] = OTHER.into();
            reason[fi] = format!("{}, meist außerhalb des Felds", color_name(f.torso));
            sure[fi] = f.on_court < 0.3;
        } else if f.share < MIN_SHARE && f.goal_sh < GOAL_SHARE_GK {
            role[fi] = OTHER.into();
            reason[fi] = format!("{}, sehr selten ({:.1} %)", color_name(f.torso), 100.0 * f.share);
            sure[fi] = true;
        } else if f.goal_sh >= GOAL_SHARE_GK && team_fam.len() == 2 {
            let dh = mean_goal_dist(gs, f, &fams[team_fam[HOME]]);
            let dg = mean_goal_dist(gs, f, &fams[team_fam[GUEST]]);
            let t = if dg < dh { GUEST } else { HOME };
            gks.push(Gk { fi, team: t, margin: (dh - dg).abs() });
        } else if f.goal_sh >= GOAL_SHARE_GK {
            role[fi] = GK_HOME.into();
            reason[fi] = format!("{}, {:.0} % im Torraum", color_name(f.torso), 100.0 * f.goal_sh);
        } else if f.per_frame > MAX_REF_PER_FRM && !team_fam.is_empty() {
            let (mut best, mut bd) = ("", f64::INFINITY);
            for (t, &tf) in &team_fam {
                let d = torso_dist(f.torso, fams[tf].torso);
                if d < bd {
                    best = t;
                    bd = d;
                }
            }
            role[fi] = best.to_string();
            reason[fi] = format!(
                "{}, {:.1} gleichzeitig – Farbe am nächsten an {}",
                color_name(f.torso),
                f.per_frame,
                role_label(best)
            );
        } else {
            role[fi] = REFEREE.into();
            reason[fi] =
                format!("{}, {:.1} gleichzeitig auf dem Feld, kaum im Torraum", color_name(f.torso), f.per_frame);
            sure[fi] = f.per_frame >= 0.5 && f.per_frame <= MAX_REF_PER_FRM;
        }
    }
    // two goalkeeper colours for the same team: the less certain one belongs to the other team
    if gks.len() == 2 && gks[0].team == gks[1].team {
        let w = if gks[1].margin < gks[0].margin { 1 } else { 0 };
        gks[w].team = if gks[w].team == HOME { GUEST } else { HOME };
        gks[w].margin = 0.0;
    }
    for g in &gks {
        let r = if g.team == GUEST { GK_GUEST } else { GK_HOME };
        let f = &fams[g.fi];
        role[g.fi] = r.into();
        reason[g.fi] = format!(
            "{}, {:.0} % im Torraum; die Mannschaft in {} steht im Mittel {:.1} m näher an diesem Tor",
            color_name(f.torso),
            100.0 * f.goal_sh,
            color_name(fams[team_fam[g.team]].torso),
            g.margin
        );
        sure[g.fi] = g.margin >= 1.0;
    }
    for (fi, f) in fams.iter().enumerate() {
        for &g in &f.members {
            out[g].role = role[fi].clone();
            out[g].reason = reason[fi].clone();
            out[g].sure = sure[fi];
        }
    }
    (out, from)
}

fn team_name<'a>(role: &'a str, home: &'a str, guest: &'a str) -> &'a str {
    if role == HOME && !home.is_empty() {
        return home;
    }
    if role == GUEST && !guest.is_empty() {
        return guest;
    }
    role_label(role)
}

fn role_label(r: &str) -> &str {
    match r {
        HOME => "Heim",
        GUEST => "Gast",
        _ => r,
    }
}

/// families merges groups of similar torso colour, largest family first. Complete
/// linkage: a group joins a family only if it is near every member – single linkage
/// chained black, dark grey, grey and dark blue (each a little lighter than the last) into
/// one "team" of everyone in dark clothes (players of the other team, referees, bench,
/// officials).
pub(crate) fn families(gs: &[GroupStats]) -> Vec<Family> {
    let mut parent: Vec<usize> = (0..gs.len()).collect();
    fn find(parent: &mut [usize], i: usize) -> usize {
        if parent[i] != i {
            let r = find(parent, parent[i]);
            parent[i] = r;
        }
        parent[i]
    }
    let mut pairs: Vec<(usize, usize, f64)> = Vec::new();
    for i in 0..gs.len() {
        for j in i + 1..gs.len() {
            let d = torso_dist(gs[i].torso, gs[j].torso);
            if d < FAMILY_DIST {
                pairs.push((i, j, d));
            }
        }
    }
    pairs.sort_by(|a, b| a.2.partial_cmp(&b.2).unwrap_or(std::cmp::Ordering::Equal));
    for &(i, j, _) in &pairs {
        let (ri, rj) = (find(&mut parent, i), find(&mut parent, j));
        if ri == rj {
            continue;
        }
        let mut near = true;
        for a in 0..gs.len() {
            for b in 0..gs.len() {
                if find(&mut parent, a) == ri
                    && find(&mut parent, b) == rj
                    && torso_dist(gs[a].torso, gs[b].torso) >= FAMILY_DIST
                {
                    near = false;
                }
            }
        }
        if near {
            parent[rj] = ri;
        }
    }
    let mut by_root: BTreeMap<usize, usize> = BTreeMap::new();
    let mut out: Vec<Family> = Vec::new();
    for (i, g) in gs.iter().enumerate() {
        let r = find(&mut parent, i);
        let fi = *by_root.entry(r).or_insert_with(|| {
            out.push(Family::default());
            out.len() - 1
        });
        let f = &mut out[fi];
        f.members.push(i);
        let w = g.n as f64;
        f.share += g.share;
        f.per_frame += g.per_frame;
        f.on_court += g.on_court * w;
        f.goal_sh += g.goal_share * g.on_court * w;
        for c in 0..3 {
            f.torso[c] += g.torso[c] * w;
        }
        f.n += g.n;
    }
    for f in &mut out {
        if f.n > 0 {
            let w = f.n as f64;
            if f.on_court > 0.0 {
                f.goal_sh /= f.on_court;
            }
            f.on_court /= w;
            for c in 0..3 {
                f.torso[c] /= w;
            }
        }
    }
    out.sort_by(|a, b| b.n.cmp(&a.n));
    out
}

/// mean_goal_dist: mean distance of the team family's people to the goal the goalkeeper
/// family stands in.
fn mean_goal_dist(gs: &[GroupStats], gk: &Family, team: &Family) -> f64 {
    let (mut s, mut n) = (0.0, 0.0);
    for &g in &gk.members {
        for &h in &team.members {
            if h < gs[g].goal_dist_sum.len() {
                s += gs[g].goal_dist_sum[h];
                n += gs[g].goal_dist_n[h];
            }
        }
    }
    if n == 0.0 {
        return f64::INFINITY;
    }
    s / n
}

/// lab_to_rgb converts an OpenCV 8 bit Lab colour (L·255/100, a+128, b+128) to sRGB.
pub fn lab_to_rgb(lab: [f64; 3]) -> [u8; 3] {
    let (l, a, b) = (lab[0] * 100.0 / 255.0, lab[1] - 128.0, lab[2] - 128.0);
    let fy = (l + 16.0) / 116.0;
    let (fx, fz) = (fy + a / 500.0, fy - b / 200.0);
    let inv = |t: f64| if t * t * t > 0.008856 { t * t * t } else { (t - 16.0 / 116.0) / 7.787 };
    let (x, y, z) = (0.950456 * inv(fx), inv(fy), 1.088754 * inv(fz));
    let r = 3.240479 * x - 1.537150 * y - 0.498535 * z;
    let g = -0.969256 * x + 1.875992 * y + 0.041556 * z;
    let bl = 0.055648 * x - 0.204043 * y + 1.057311 * z;
    let gam = |c: f64| {
        let c = if c <= 0.0031308 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
        (255.0 * c.clamp(0.0, 1.0)).round() as u8
    };
    [gam(r), gam(g), gam(bl)]
}

/// rgb_to_lab converts sRGB to OpenCV 8 bit Lab (L·255/100, a+128, b+128).
pub fn rgb_to_lab(c: [u8; 3]) -> [f64; 3] {
    let lin = |v: u8| {
        let x = v as f64 / 255.0;
        if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }
    };
    let (r, g, b) = (lin(c[0]), lin(c[1]), lin(c[2]));
    let x = (0.412453 * r + 0.357580 * g + 0.180423 * b) / 0.950456;
    let y = 0.212671 * r + 0.715160 * g + 0.072169 * b;
    let z = (0.019334 * r + 0.119193 * g + 0.950227 * b) / 1.088754;
    let f = |t: f64| if t > 0.008856 { t.cbrt() } else { 7.787 * t + 16.0 / 116.0 };
    let l = 116.0 * f(y) - 16.0;
    [l * 255.0 / 100.0, 500.0 * (f(x) - f(y)) + 128.0, 200.0 * (f(y) - f(z)) + 128.0]
}

/// color_name names a jersey colour (OpenCV 8 bit Lab) in German.
pub fn color_name(lab: [f64; 3]) -> String {
    let (l, a, b) = (lab[0] * 100.0 / 255.0, lab[1] - 128.0, lab[2] - 128.0);
    let c = a.hypot(b);
    if c < 10.0 {
        return if l < 40.0 {
            "schwarz"
        } else if l < 55.0 {
            "dunkelgrau"
        } else if l < 72.0 {
            "grau"
        } else {
            "weiß"
        }
        .into();
    }
    let mut h = b.atan2(a) * 180.0 / std::f64::consts::PI;
    if h < 0.0 {
        h += 360.0;
    }
    // CIELab: pure red lies near 40°
    let name = if h < 45.0 || h >= 345.0 {
        "rot"
    } else if h < 85.0 {
        "orange"
    } else if h < 105.0 {
        "gelb"
    } else if h < 165.0 {
        "grün"
    } else if h < 215.0 {
        "türkis"
    } else if h < 305.0 {
        "blau"
    } else if h < 320.0 {
        "lila"
    } else {
        "pink"
    };
    if (name == "orange" || name == "gelb") && l < 45.0 {
        "braun".into()
    } else if l < 35.0 {
        format!("dunkel{name}")
    } else {
        name.into()
    }
}
