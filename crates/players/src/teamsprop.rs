//! `hb teams`: colour groups with a proposed role per group and example crops for the
//! viewer's „Farbgruppen zuordnen“ screen. Port of internal/players/teamsprop.go.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use anyhow::Result;
use hb_court as court;
use hb_cv::{Interp, MatU8};
use hb_detections::Person;
use hb_jersey::Rectangle;
use hb_rundir::Run as RunDir;
use hb_teams as teams;
use hb_usererr::user_err;
use serde::{Deserialize, Serialize};

use crate::{path_str, round2, seated_at_sideline, seated_spectator};

/// TeamsProposalFile is the role proposal per colour group, read by the viewer's
/// „Farbgruppen zuordnen“ screen; SAMPLES_DIR holds its example crops.
pub const TEAMS_PROPOSAL_FILE: &str = "teams_proposal.json";
pub const SAMPLES_DIR: &str = "teams_samples";
/// spread over the video
const SAMPLES_PER_GROUP: usize = 16;
/// borderline cases: could as well belong to another group
const EDGES_PER_GROUP: usize = 8;
const SAMPLE_H: usize = 192;

/// Sample is one example crop of a group; feature is the person's colour feature, so the
/// viewer can move this person (and everyone looking alike) to another group.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Sample {
    /// relative to the run
    pub file: String,
    pub feature: teams::Feature,
    #[serde(default, skip_serializing_if = "hb_gocompat::is_false")]
    pub edge: bool,
    /// the person's look (Re-ID, hb_detections::encode_embedding); the viewer keeps it with
    /// the role, so people of nearly the same colour are told apart by their look
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub emb: String,
    /// court position (m)
    pub x: f64,
    pub y: f64,
}

/// ProposalGroup is one colour group in teams_proposal.json.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ProposalGroup {
    pub group: usize,
    #[serde(flatten)]
    pub suggestion: teams::Suggestion,
    /// jersey
    pub color: String,
    /// shorts
    pub shorts_color: String,
    /// typical jersey and shorts colour, read from the pixels of the examples (median of the
    /// chest and the shorts area), not the cluster mean, which mixes in skin, shadow and floor
    pub torso_rgb: [u8; 3],
    pub shorts_rgb: [u8; 3],
    pub share: f64,
    pub per_frame: f64,
    pub goal_share: f64,
    pub on_court: f64,
    /// centres of teams.json in this group
    pub centres: Vec<usize>,
    /// (Go writes null for none; the viewer reads only lists)
    pub samples: Vec<Sample>,
}

/// TeamsProposal is teams_proposal.json.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TeamsProposal {
    pub format_version: i64,
    pub home: String,
    pub guest: String,
    /// earlier game that decided home and guest
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub side_from: String,
    pub groups: Vec<ProposalGroup>,
}

fn on_court(p: &Person) -> bool {
    p.x.abs() <= court::HALF_X + 0.5 && p.y.abs() <= court::HALF_Y + 0.5
}

/// in_goal_area: roughly the 6 m zone in front of a goal.
fn in_goal_area(p: &Person) -> bool {
    p.x.abs() > court::HALF_X - 6.0 && p.y.abs() < 7.0 && on_court(p)
}

/// propose_teams forms the colour groups (teams.json, kept when it exists), measures each
/// group and proposes a role, with example crops; writes teams_proposal.json,
/// teams_samples/ and teams_samples.jpg. Roles already in teams.json stay untouched.
pub fn propose_teams(run_dir: &str, clusters: usize) -> Result<TeamsProposal> {
    let run = hb_rundir::load(run_dir)?;
    // before `hb detect`: the people on the keyframes (the colours can be set right after
    // the calibration, the long steps then run unattended); afterwards all detections
    let people: Vec<Person>;
    let mut images: Option<HashMap<i64, String>> = None; // frame → keyframe image (keyframe mode)
    let mut kf_embs: Vec<Option<Vec<f32>>> = Vec::new(); // keyframe mode: the look of each person
    if std::fs::metadata(run.detections_csv()).is_ok_and(|m| m.len() > 1000) {
        people = hb_detections::read_people(run.detections_csv())?;
    } else {
        println!("Noch keine Erkennung: Personen auf den Schlüsselbildern erkennen");
        let kp = hb_detect::keyframe_people(run_dir, &run.video.path, &hb_detect::default_config())?;
        people = kp.people;
        kf_embs = kp.embs;
        images = Some(kp.images);
    }
    if people.is_empty() {
        return Err(user_err!("keine Personen gefunden ({})", path_str(&run.detections_csv())));
    }
    let model = match teams::load(run.teams_json())? {
        Some(m) => m,
        None => {
            let every = if images.is_some() { 1 } else { 3 }; // few people on the keyframes: all of them
            let fs: Vec<teams::Feature> = people
                .iter()
                .enumerate()
                .filter(|(i, p)| i % every == 0 && p.score >= 0.5)
                .map(|(_, p)| teams::make_feature(p.torso, p.shorts))
                .collect();
            let m = teams::Model {
                format_version: 1,
                centers: teams::kmeans(&fs, clusters, 1),
                roles: vec![String::new(); clusters],
                ..Default::default()
            };
            m.save(run.teams_json())?;
            m
        }
    };
    let k = model.groups();
    let mut cl = vec![0usize; people.len()];
    let mut edge = vec![0f64; people.len()];
    for (i, p) in people.iter().enumerate() {
        (cl[i], edge[i]) = model.assign(&teams::make_feature(p.torso, p.shorts));
    }
    // examples only of people who play: on the court, not seated at a sideline (bench and
    // officials' table; `hb players` drops them as spectators or as "Stehende am Rand")
    let geo = hb_geometry::load_calibration(run_dir).ok();
    let counts = |p: &Person| -> bool {
        on_court(p) && geo.as_ref().is_none_or(|g| !seated_spectator(g, p) && !seated_at_sideline(g, p))
    };
    let moved = by_look(&run, &model, &people, &kf_embs, images.is_some(), &mut cl, &mut edge);
    if moved > 0 {
        println!("Farbe und Aussehen: {moved} Erkennungen in die Gruppe ihrer Rolle gelegt");
    }
    println!("Farbgruppen messen: {} Erkennungen", people.len());
    let gs = group_stats(&people, &cl, k);
    let known = known_teams(&run);
    let (home, guest) = match_names(&run.dir);
    let (sug, from) = teams::propose(&gs, &home, &guest, &known);
    let mut prop = TeamsProposal { format_version: 1, home, guest, side_from: from, groups: Vec::new() };
    for c in 0..k {
        prop.groups.push(ProposalGroup {
            group: c,
            suggestion: sug[c].clone(),
            color: teams::color_name(gs[c].torso),
            torso_rgb: teams::lab_to_rgb(gs[c].torso),
            shorts_rgb: teams::lab_to_rgb(gs[c].shorts),
            share: round2(gs[c].share),
            per_frame: round2(gs[c].per_frame),
            goal_share: round2(gs[c].goal_share),
            on_court: round2(gs[c].on_court),
            ..Default::default()
        });
    }
    for c in 0..model.centers.len() {
        prop.groups[model.group(c)].centres.push(c);
    }
    write_samples(&run, &people, &cl, &edge, images.as_ref(), &counts, &mut prop)?;
    let mut b = hb_gocompat::json_marshal_indent(&prop, " ")?;
    b.push(b'\n');
    std::fs::write(run.dir.join(TEAMS_PROPOSAL_FILE), b)?;
    for g in &prop.groups {
        println!(
            "Gruppe {}: {:<10} {:4.1} %  {:.1}/Bild  Torraum {:3.0} %  → {} ({})",
            g.group,
            g.color,
            100.0 * g.share,
            g.per_frame,
            100.0 * g.goal_share,
            g.suggestion.role,
            g.suggestion.reason
        );
    }
    Ok(prop)
}

/// by_look decides the role of every person by colour and look together
/// (teams::Classifier, as in `hb players`) and moves those whose role differs from their
/// colour group's to the nearest group of that role, so the colour screen shows what the
/// analysis will do. Only once every group has a role and exemplars exist; the looks come
/// from the keyframes (kf_embs) or from `hb detect` (embeddings.bin).
fn by_look(
    run: &RunDir,
    model: &teams::Model,
    people: &[Person],
    kf_embs: &[Option<Vec<f32>>],
    keyframes: bool,
    cl: &mut [usize],
    edge: &mut [f64],
) -> usize {
    let Some(cls) = model.new_classifier() else { return 0 };
    let embs: HashMap<(i64, i64), Vec<f32>>;
    let mut start: HashMap<i64, usize> = HashMap::new();
    if keyframes {
        if kf_embs.len() != people.len() {
            return 0;
        }
        embs = HashMap::new();
    } else {
        match hb_detections::read_embeddings(run.embeddings_bin()) {
            Ok((e, true)) => embs = e,
            _ => return 0,
        }
        for (i, p) in people.iter().enumerate() {
            start.entry(p.frame).or_insert(i);
        }
    }
    let look = |i: usize| -> Option<&[f32]> {
        if keyframes {
            kf_embs[i].as_deref()
        } else {
            let p = &people[i];
            embs.get(&(p.frame, (i - start[&p.frame]) as i64)).map(|v| v.as_slice())
        }
    };
    let mut moved = 0;
    for (i, p) in people.iter().enumerate() {
        let f = teams::make_feature(p.torso, p.shorts);
        let r = cls.role(&f, look(i));
        if r == model.role(&f) {
            continue;
        }
        if let Some(g) = model.group_of_role(&f, &r) {
            cl[i] = g;
            edge[i] = 1.0; // a borderline case of its new group
            moved += 1;
        }
    }
    moved
}

/// group_stats measures each colour group: size, people on the court per frame, share in
/// the goal areas, mean colours and the distances of the other groups to the goal its
/// people stand in.
fn group_stats(people: &[Person], cl: &[usize], k: usize) -> Vec<teams::GroupStats> {
    let mut gs: Vec<teams::GroupStats> = (0..k)
        .map(|_| teams::GroupStats { goal_dist_sum: vec![0.0; k], goal_dist_n: vec![0.0; k], ..Default::default() })
        .collect();
    let mut frames = 0usize;
    let mut on_c = vec![0usize; k];
    let mut goal = vec![0usize; k];
    let mut i = 0;
    while i < people.len() {
        let mut j = i;
        while j < people.len() && people[j].frame == people[i].frame {
            j += 1;
        }
        frames += 1;
        // goals with a person of group c in their area this frame (-1, +1)
        let mut in_goal: Vec<(usize, f64)> = Vec::new(); // (group, side)
        for x in i..j {
            let (p, c) = (&people[x], cl[x]);
            let g = &mut gs[c];
            g.n += 1;
            for d in 0..3 {
                g.torso[d] += p.torso[d];
                g.shorts[d] += p.shorts[d];
            }
            if on_court(p) {
                on_c[c] += 1;
                if in_goal_area(p) {
                    goal[c] += 1;
                    in_goal.push((c, if p.x < 0.0 { -1.0 } else { 1.0 }));
                }
            }
        }
        for &(gc, side) in &in_goal {
            let gx = side * court::HALF_X;
            for x in i..j {
                let (p, h) = (&people[x], cl[x]);
                if h == gc || !on_court(p) {
                    continue;
                }
                gs[gc].goal_dist_sum[h] += (p.x - gx).hypot(p.y);
                gs[gc].goal_dist_n[h] += 1.0;
            }
        }
        i = j;
    }
    for c in 0..k {
        let g = &mut gs[c];
        if g.n == 0 {
            continue;
        }
        let n = g.n as f64;
        for d in 0..3 {
            g.torso[d] /= n;
            g.shorts[d] /= n;
        }
        g.share = n / people.len() as f64;
        g.per_frame = on_c[c] as f64 / frames.max(1) as f64;
        g.on_court = on_c[c] as f64 / n;
        if on_c[c] > 0 {
            g.goal_share = goal[c] as f64 / on_c[c] as f64;
        }
    }
    gs
}

/// match_names reads the team names from match.json ("" without).
fn match_names(run_dir: &Path) -> (String, String) {
    let v: serde_json::Value = std::fs::read(run_dir.join("match.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    let s = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    (s("home"), s("guest"))
}

fn same_dir(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(x), Ok(y)) => x == y,
        _ => a == b,
    }
}

/// known_teams collects the jersey colours of teams from other games in the same folder
/// whose colour groups are assigned (not copies of this game: same video).
fn known_teams(run: &RunDir) -> Vec<teams::KnownTeam> {
    let parent = run.dir.parent().map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."));
    let Ok(rd) = std::fs::read_dir(&parent) else { return Vec::new() };
    let mut entries: Vec<_> = rd.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    let mut out = Vec::new();
    for e in entries {
        let dir = e.path();
        if !e.file_type().is_ok_and(|t| t.is_dir()) || same_dir(&dir, &run.dir) {
            continue;
        }
        let Ok(other) = hb_rundir::load(&dir) else { continue };
        if other.video.path == run.video.path {
            continue;
        }
        let Ok(Some(m)) = teams::load(other.teams_json()) else { continue };
        if !m.complete() {
            continue;
        }
        let (home, guest) = match_names(&dir);
        for (role, name) in [(teams::HOME, home), (teams::GUEST, guest)] {
            if name.is_empty() {
                continue;
            }
            let mut t = [0.0; 3];
            let mut n = 0;
            for (c, r) in m.roles.iter().enumerate() {
                if r == role && m.centers[c].len() >= 3 {
                    // centre feature: torso L half weighted
                    t[0] += 2.0 * m.centers[c][0];
                    t[1] += m.centers[c][1];
                    t[2] += m.centers[c][2];
                    n += 1;
                }
            }
            if n > 0 {
                for x in &mut t {
                    *x /= n as f64;
                }
                out.push(teams::KnownTeam { name, torso: t, from: e.file_name().to_string_lossy().into_owned() });
            }
        }
    }
    out
}

#[derive(Clone, Copy)]
struct Pick {
    c: usize,
    s: usize,
    idx: usize,
    edge: bool,
}

/// write_samples cuts example crops per group (teams_samples/g<c>_<i>.jpg): some spread
/// over the video and the most borderline ones (edge: ratio of distances, near 1 = could
/// as well belong to another group), plus the overview sheet teams_samples.jpg.
fn write_samples(
    run: &RunDir,
    people: &[Person],
    cl: &[usize],
    edge: &[f64],
    images: Option<&HashMap<i64, String>>,
    counts: &dyn Fn(&Person) -> bool,
    prop: &mut TeamsProposal,
) -> Result<()> {
    const CW: usize = 64; // sheet cells
    const CH: usize = 128;
    let k = prop.groups.len();
    let mut cand: Vec<Vec<usize>> = vec![Vec::new(); k];
    for (i, p) in people.iter().enumerate() {
        // bench, officials and spectators are no examples, whatever their colour
        if p.height() > 60.0 && p.score > 0.5 && !p.edge && counts(p) {
            cand[cl[i]].push(i);
        }
    }
    let mut picks: Vec<Vec<Pick>> = vec![Vec::new(); k];
    for (c, ix) in cand.iter().enumerate() {
        let n = SAMPLES_PER_GROUP.min(ix.len());
        let mut used = std::collections::HashSet::new();
        for s in 0..n {
            let idx = ix[(2 * s + 1) * ix.len() / (2 * n)];
            picks[c].push(Pick { c, s, idx, edge: false });
            used.insert(idx);
        }
        // borderline: highest ratio first, at least 2 s apart (not the same person again)
        let mut by_edge = ix.clone();
        by_edge.sort_by(|&a, &b| edge[b].partial_cmp(&edge[a]).unwrap_or(std::cmp::Ordering::Equal));
        let mut times: Vec<f64> = Vec::new();
        for idx in by_edge {
            if times.len() == EDGES_PER_GROUP || edge[idx] < 0.75 {
                break;
            }
            let t = people[idx].time_s;
            if used.contains(&idx) || times.iter().any(|u| (u - t).abs() < 2.0) {
                continue;
            }
            times.push(t);
            let s = picks[c].len();
            picks[c].push(Pick { c, s, idx, edge: true });
        }
    }
    let mut want: BTreeMap<i64, Vec<Pick>> = BTreeMap::new();
    for ps in &picks {
        for pk in ps {
            want.entry(people[pk.idx].frame).or_default().push(*pk);
        }
    }
    let dir = run.dir.join(SAMPLES_DIR);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir)?;
    let per = SAMPLES_PER_GROUP + EDGES_PER_GROUP;
    let mut sheet = MatU8::new(k * (CH + 20), per * CW, 3);
    let mut vr = hb_vision::open_reader(&run.video.path)?;
    // jump to the few frames with samples instead of decoding the whole video
    if let Err(e) = vr.load_frame_times(&path_str(&run.poses_csv())) {
        println!("Hinweis: {} nicht lesbar ({e}), Bilder werden ungefähr angesteuert", path_str(&run.poses_csv()));
    }
    let mut written = std::collections::HashSet::new();
    let mut embs: HashMap<(usize, usize), String> = HashMap::new();
    let cfg = hb_detect::default_config();
    let mut reid = match hb_detect::ReID::new(&cfg.reid_model, &cfg.backend) {
        Ok(r) => Some(r),
        Err(e) => {
            println!("Hinweis: {e:#} – Beispielbilder ohne Erscheinungsbild");
            None
        }
    };
    // pixels of the chest and the shorts area of the spread examples, per group and channel
    let mut chest: Vec<[Vec<u8>; 3]> = vec![Default::default(); k];
    let mut shorts: Vec<[Vec<u8>; 3]> = vec![Default::default(); k];
    let n_frames = want.len();
    for (n, (&frame, ws)) in want.iter().enumerate() {
        println!("Beispielbilder {}/{}", n + 1, n_frames);
        let img = match images {
            Some(im) => match im.get(&frame) {
                Some(f) => match hb_cv::imread(f, hb_cv::ReadMode::Color) {
                    Ok(img) if !img.is_empty() => img,
                    _ => continue,
                },
                // a frame next to a keyframe: found by its time (its number is only a key)
                None => match vr.read_near(people[ws[0].idx].time_s) {
                    Ok((_, img)) => img,
                    Err(_) => continue,
                },
            },
            None => match vr.read_at(frame) {
                Ok((_, img)) => img,
                Err(_) => continue, // a frame that cannot be reached exactly gives no sample
            },
        };
        let rect = |p: &Person| Rectangle::new(p.x1 as i64, p.y1 as i64, p.x2 as i64, p.y2 as i64);
        if let Some(reid) = reid.as_mut() {
            let boxes: Vec<Rectangle> = ws.iter().map(|w| rect(&people[w.idx])).collect();
            for (i, v) in reid.embed(&img, &boxes).into_iter().enumerate() {
                if let Some(v) = v {
                    embs.insert((ws[i].c, ws[i].s), hb_detections::encode_embedding(&v));
                }
            }
        }
        let bounds = Rectangle::new(0, 0, img.cols() as i64, img.rows() as i64);
        for w in ws {
            let r = rect(&people[w.idx]).intersect(&bounds);
            if r.empty() {
                continue;
            }
            let reg = img.roi(r.min_x as usize, r.min_y as usize, r.dx() as usize, r.dy() as usize);
            // keep the aspect: fixed height, width as the person is wide
            let w2 = (r.dx() as usize * SAMPLE_H / (r.dy() as usize).max(1)).clamp(16, SAMPLE_H);
            let interp = if (r.dy() as usize) < SAMPLE_H { Interp::Cubic } else { Interp::Area };
            let crop = hb_cv::resize(&reg, w2, SAMPLE_H, interp);
            let _ = hb_cv::imwrite(dir.join(format!("g{}_{:02}.jpg", w.c, w.s)), &crop);
            if !w.edge {
                collect_pixels(&crop, 0.22, 0.42, 4, &mut chest[w.c]);
                collect_pixels(&crop, 0.57, 0.66, 3, &mut shorts[w.c]); // narrow: no floor between the legs
            }
            let cell = hb_cv::resize(&reg, CW, CH, Interp::Area);
            sheet.paste(&cell, w.s * CW, w.c * (CH + 20) + 20);
            written.insert((w.c, w.s));
        }
    }
    for c in 0..k {
        for pk in &picks[c] {
            if written.contains(&(c, pk.s)) {
                let p = &people[pk.idx];
                prop.groups[c].samples.push(Sample {
                    file: format!("{SAMPLES_DIR}/g{c}_{:02}.jpg", pk.s),
                    feature: teams::make_feature(p.torso, p.shorts).map(round2),
                    edge: pk.edge,
                    emb: embs.get(&(c, pk.s)).cloned().unwrap_or_default(),
                    x: round2(p.x),
                    y: round2(p.y),
                });
            }
        }
        if !chest[c][0].is_empty() {
            prop.groups[c].torso_rgb = median_rgb(&chest[c]);
            prop.groups[c].color = teams::color_name(teams::rgb_to_lab(prop.groups[c].torso_rgb));
        }
        if !shorts[c][0].is_empty() {
            prop.groups[c].shorts_rgb = median_rgb(&shorts[c]);
            prop.groups[c].shorts_color = teams::color_name(teams::rgb_to_lab(prop.groups[c].shorts_rgb));
        }
        hb_cv::put_text(
            &mut sheet,
            &format!("Gruppe {c}: {}", prop.groups[c].suggestion.role),
            (4, (c * (CH + 20) + 15) as i32),
            0.5,
            [255, 255, 255, 0],
            1,
            8,
        );
    }
    let _ = hb_cv::imwrite(run.dir.join("teams_samples.jpg"), &sheet);
    Ok(())
}

/// collect_pixels appends the RGB pixels of rows y0..y1 (share of the height) of a BGR
/// crop, leaving out 1/margin of the width on each side.
fn collect_pixels(img: &MatU8, y0: f64, y1: f64, margin: usize, out: &mut [Vec<u8>; 3]) {
    let (h, w) = (img.rows(), img.cols());
    for y in (y0 * h as f64) as usize..(y1 * h as f64) as usize {
        for x in w / margin..w - w / margin {
            out[0].push(img.at(y, x, 2));
            out[1].push(img.at(y, x, 1));
            out[2].push(img.at(y, x, 0));
        }
    }
}

/// median_rgb: per channel median.
fn median_rgb(px: &[Vec<u8>; 3]) -> [u8; 3] {
    let mut out = [0u8; 3];
    for c in 0..3 {
        let mut v = px[c].clone();
        v.sort_unstable();
        out[c] = v[v.len() / 2];
    }
    out
}
