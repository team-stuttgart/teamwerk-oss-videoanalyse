//! Package players implements `hb players`: tracks from the stored detections, roles
//! from jersey colours (teams.json) and back numbers (CRNN), written to tracks.csv and
//! jerseys.json. Port of internal/players.
//!
//! Deviations from Go:
//! - Go iterates the numbers of a track's vote (`map[int]float64`) in random order before
//!   sorting the (track, number) candidates in `exclusive_numbers`; exact ties of the
//!   evidence follow that random order there. Here the candidates are collected in
//!   ascending number order (deterministic).
//! - Go fuses `a*b + c` into FMA on arm64 (sigma, seated_spectator, fill_gaps; checked in
//!   the disassembly); mirrored with `mul_add`.

mod anchors;
mod ghosts;
mod hand;
mod merge;
mod numproc;
mod quality;
mod teamsprop;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io::Write as _;
use std::sync::Arc;

use anyhow::{Context, Result};
use hb_court as court;
use hb_cv::MatU8;
use hb_detections::Person;
use hb_geometry::CourtGeometry;
use hb_identity::Rosters;
use hb_jersey::{PPReader, Reader, Templates, Vote};
use hb_mot::Point;
use hb_rundir::Run as RunDir;
use hb_teams as teams;
use hb_usererr::user_err;
use serde::{Deserialize, Serialize};

pub use ghosts::{
    BENCH_MAX_X, BENCH_MIN_S, BENCH_Y, BRIDGE_MAX_GAP_S, BRIDGE_SLACK_M, BRIDGE_SPEED, GHOST_DUP_M, GHOST_MAX_S,
    GHOST_MIN_DETS, GHOST_MIN_GAP_S, GHOST_PX, GhostCounts, INTERP_DUP_M, NUMBER_GAP_S, SIDELINE_MIN_S, SIDELINE_SHARE,
    SIDELINE_SPAN_XM, SIDELINE_SPAN_YM, SIDELINE_Y,
};
pub use numproc::{READER_CMD, worker as reader_worker};
pub use hand::{HAND_FILE, HAND_MAX_DT_S, HAND_MAX_M, HandLabel, load_hand_labels};
pub use teamsprop::{ProposalGroup, SAMPLES_DIR, Sample, TEAMS_PROPOSAL_FILE, TeamsProposal, propose_teams};
pub use quality::{GROUND_TRUTH_CSV, JUMP_SPEED, JUMP_STEP_S, NumberQuality, measure_numbers};

/// Config of `hb players`.
#[derive(Debug, Clone)]
pub struct Config {
    pub clusters: usize,
    pub jersey_model: String,
    /// PP-OCR recogniser for back numbers
    pub pp_model: String,
    /// person boxes at least this tall are read for numbers
    pub min_number_box_h: f64,
    /// number readings per track
    pub max_reads: usize,
    pub min_votes: i64,
    pub min_number_prob: f64,
    /// infer backend for the number recogniser
    pub backend: String,
    pub mot: hb_mot::Config,
}

pub fn default_config() -> Config {
    Config {
        clusters: 8,
        jersey_model: "models/text_recognition_CRNN_EN_2021sep.onnx".into(),
        pp_model: "models/ppocr_en_rec.onnx".into(),
        min_number_box_h: 50.0,
        max_reads: 400,
        min_votes: 1,
        min_number_prob: 0.6,
        backend: "auto".into(),
        mot: hb_mot::default_config(),
    }
}

/// Track is one output track.
#[derive(Debug, Clone, Default)]
pub struct Track {
    pub readings: Vec<Reading>,
    /// number per point (from the track section's confident readings); empty = nil
    pub point_number: Vec<i64>,
    pub id: i64,
    pub role: String,
    pub share: f64,
    pub number: Vote,
    pub points: Vec<Point>,
    /// empty = nil
    pub smooth: Vec<[f64; 2]>,
}

/// Reading is one number reading of a track (time, number, probability).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Reading {
    #[serde(rename = "t")]
    pub time_s: f64,
    #[serde(rename = "n")]
    pub number: i64,
    #[serde(rename = "p")]
    pub prob: f64,
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// Result of a run (also used by later steps).
#[derive(Debug, Clone, Default)]
pub struct RunResult {
    pub tracks: Vec<Track>,
    pub people: Vec<Person>,
}

/// sigma is the floor position noise of a detection: foot point error grows with the
/// distance from the camera (and is larger when the feet may be cut off).
fn sigma(geo_c: [f64; 3], p: &Person) -> f64 {
    let d = (p.x - geo_c[0]).hypot(p.y - geo_c[1]);
    let mut s = 0.012f64.mul_add(d, 0.1); // Go: FMA
    if p.edge {
        s *= 3.0;
    }
    s
}

/// seatedSpectator: near the near sideline, people on the stands project onto the
/// court because their feet are above the floor; beyond the near sideline there are only
/// the stands, beyond the far sideline the benches (players there do not count). Their
/// apparent body height (box top intersected with the vertical through the floor point)
/// is then too small. Not at the far line: there the camera sees players in the corners
/// at 1.3-1.5 m, dropping them broke their tracks (4 % fewer positions with a number);
/// the benches there go as "Stehende am Rand" (ghosts.rs).
pub(crate) fn seated_spectator(geo: &CourtGeometry, p: &Person) -> bool {
    if p.y < -court::HALF_Y {
        return true; // beyond the near sideline: in front of the camera are only the stands
    }
    if p.y > court::HALF_Y {
        return true; // beyond the far sideline: substitution benches and officials
    }
    if p.y > -court::HALF_Y + 1.0 {
        return false;
    }
    head_height(geo, p).is_some_and(|h| h < MIN_STANDING_HEIGHT_M)
}

/// seatedAtSideline: a person within a metre of either sideline who appears seated
/// (bench, officials' table, often right at the line; far line of one hall: seated 1.24 m
/// median, players on the court 1.76 m). Only for choosing examples of the colour screen
/// (see seated_spectator).
pub(crate) fn seated_at_sideline(geo: &CourtGeometry, p: &Person) -> bool {
    if p.y.abs() < court::HALF_Y - 1.0 {
        return false;
    }
    head_height(geo, p).is_some_and(|h| h < MIN_STANDING_HEIGHT_M)
}

/// headHeight: the apparent body height (m) of a person: the box top intersected with the
/// vertical through the floor point.
fn head_height(geo: &CourtGeometry, p: &Person) -> Option<f64> {
    let r = geo.rotation(p.frame)?;
    let d = hb_camera::pixel_to_world_ray(&geo.intr_at(p.frame), &r, [(p.x1 + p.x2) / 2.0, p.y1]);
    let c = geo.c_at(p.frame);
    // Point on the head ray closest to the vertical line through (X, Y).
    let hd = d[0].hypot(d[1]);
    if hd < 1e-6 {
        return None;
    }
    // Go: FMA of the second product onto the first.
    let s = (p.y - c[1]).mul_add(d[1], (p.x - c[0]) * d[0]) / (hd * hd);
    Some(s.mul_add(d[2], c[2]))
}

/// MinStandingHeightM: apparent heights below this at a sideline are seated people
/// (players here are about 1.5-1.9 m).
pub const MIN_STANDING_HEIGHT_M: f64 = 1.45;

fn path_str(p: &std::path::Path) -> String {
    p.to_string_lossy().into_owned()
}

/// Run executes `hb players`.
pub fn run(run_dir: &str, cfg: &Config) -> Result<RunResult> {
    let run = hb_rundir::load(run_dir)?;
    let geo = hb_geometry::load_calibration(run_dir)?;
    let people = hb_detections::read_people(run.detections_csv())?;
    if people.is_empty() {
        return Err(user_err!("keine Personen in {}", path_str(&run.detections_csv())));
    }
    let model = match teams::load(run.teams_json())? {
        Some(m) => m,
        None => {
            propose_teams(run_dir, cfg.clusters)?;
            return Err(user_err!(
                "Farbgruppen gebildet: in der VideoAnalyse „Farbgruppen zuordnen“ die vorgeschlagenen Rollen bestätigen, \
                 oder in {} unter \"roles\" ([{}]) eintragen (Vorschläge: {}, Beispiele: teams_samples.jpg) \
                 und `hb players` erneut starten.",
                path_str(&run.teams_json()),
                teams::ROLES.join(" "),
                TEAMS_PROPOSAL_FILE
            ));
        }
    };
    if !model.complete() {
        return Err(user_err!("{}: nicht jeder Farbgruppe ist eine Rolle zugeordnet", path_str(&run.teams_json())));
    }
    // Frames for the tracker.
    let by_frame = hb_detections::by_frame(&people);
    let mut frame_nums: Vec<i64> = geo.poses.keys().copied().collect();
    frame_nums.sort();
    // Index of each detection in people (ByFrame copies), by frame and order.
    let mut start: HashMap<i64, usize> = HashMap::new();
    for (i, p) in people.iter().enumerate() {
        start.entry(p.frame).or_insert(i);
    }
    let (embs, have_emb) = hb_detections::read_embeddings(run.embeddings_bin())?;
    if have_emb {
        println!("Re-ID: {} Embeddings geladen", embs.len());
    } else {
        println!(
            "Hinweis: {} fehlt (Run vor dieser Version), Zuordnung ohne Erscheinungsbild",
            path_str(&run.embeddings_bin())
        );
    }
    let mut role_of: Vec<String> = Vec::with_capacity(people.len());
    let mut spectators = 0;
    let image_h = run.video.height as f64;
    // the role by colour and look together (teams::Classifier); without exemplars or
    // embeddings by colour alone
    let cls = if have_emb { model.new_classifier() } else { None };
    if let Some(cls) = &cls {
        let ex: Vec<String> = cls.exemplars().iter().map(|(r, n)| format!("{r}:{n}")).collect();
        println!("Farbe und Aussehen: Beispiele je Rolle map[{}]", ex.join(" "));
    }
    let mut by_look: BTreeMap<(String, String), usize> = BTreeMap::new();
    for (i, p) in people.iter().enumerate() {
        let f = teams::make_feature(p.torso, p.shorts);
        let mut r = model.role(&f).to_string();
        if let Some(cls) = &cls {
            let lr = cls.role(&f, embs.get(&(p.frame, (i - start[&p.frame]) as i64)).map(|v| v.as_slice()));
            if lr != r {
                *by_look.entry((r.clone(), lr.clone())).or_default() += 1;
                r = lr;
            }
        }
        // Not on the court: bench, officials' table, stands (hb_detections::presence).
        let off = hb_detections::presence(&geo, p, image_h).0 != hb_detections::Presence::Court;
        if off || seated_spectator(&geo, p) {
            r = teams::OTHER.to_string();
            spectators += 1;
        }
        role_of.push(r);
    }
    println!(
        "Personen: {} Erkennungen, davon {} nicht auf dem Feld (Bank, Tisch, Zuschauer) verworfen",
        people.len(),
        spectators
    );
    for ((from, to), n) in &by_look {
        println!("  nach Erscheinungsbild: {n} Erkennungen {from} → {to}");
    }
    let mut frames: Vec<hb_mot::Frame> = Vec::new();
    for &f in &frame_nums {
        let pose = &geo.poses[&f];
        if run.start_s.is_some_and(|s| pose.time_s < s) || run.end_s.is_some_and(|e| pose.time_s >= e) {
            continue;
        }
        let mut fr = hb_mot::Frame {
            frame: f,
            time_s: pose.time_s,
            measured: pose.status != hb_geometry::STATUS_FAILED,
            obs: Vec::new(),
        };
        if let Some(ps) = by_frame.get(&f) {
            for (k, p) in ps.iter().enumerate() {
                let i = start[&f] + k;
                if role_of[i] == teams::OTHER {
                    continue;
                }
                fr.obs.push(hb_mot::Obs {
                    idx: i as i64,
                    x: p.x,
                    y: p.y,
                    score: p.score,
                    sigma: sigma(geo.c_at(f), p),
                    color: p.torso,
                    group: group_of(&role_of[i], p).to_string(),
                    emb: embs.get(&(f, k as i64)).cloned(),
                });
            }
        }
        frames.push(fr);
    }
    let (vw, vh) = (run.video.width as f64, run.video.height as f64);
    let vis = |frame: i64, x: f64, y: f64| {
        let (uv, ok) = geo.court_to_pixel(frame, x, y, 0.0);
        ok && uv[0] >= 0.0 && uv[1] >= 0.0 && uv[0] < vw && uv[1] < vh
    };
    // Every video part on its own (change video-parts): no track runs across a part
    // boundary, the camera may have moved and the players changed places in the break.
    let cuts = run.part_boundaries();
    let mut mtracks = Vec::new();
    let mut vis = vis;
    for part in frames.chunk_by(|a, b| cuts.iter().filter(|&&c| c <= a.frame).count() == cuts.iter().filter(|&&c| c <= b.frame).count()) {
        let next = mtracks.iter().map(|t: &hb_mot::Track| t.id).max().unwrap_or(0);
        for mut t in hb_mot::run(part, &mut vis, cfg.mot) {
            t.id += next;
            mtracks.push(t);
        }
    }
    let mut res = RunResult { tracks: Vec::new(), people };
    for t in mtracks {
        let mut roles: Vec<&str> = Vec::new();
        let mut w = Vec::new();
        for p in &t.points {
            if p.obs_idx >= 0 {
                roles.push(&role_of[p.obs_idx as usize]);
                w.push(res.people[p.obs_idx as usize].score);
            }
        }
        let (role, share) = teams::vote(&roles, &w);
        res.tracks.push(Track { id: t.id, role, share, points: t.points, ..Default::default() });
    }
    assign_goalkeepers(&mut res.tracks);
    // No limit per frame yet: which positions go is decided once the numbers are known
    // (cap_identified), so an identified player is not dropped for an anonymous one.
    res.tracks.retain(|t| t.points.len() >= 3);
    let ghosts;
    (res.tracks, ghosts) = ghosts::drop_ghosts(std::mem::take(&mut res.tracks));
    println!(
        "Geister entfernt: {} kurze Auftritte, {} doppelte Wege, {} Stehende am Rand",
        ghosts.short, ghosts.duplicate, ghosts.sideline
    );
    let frame_times: Vec<Point> =
        frames.iter().map(|f| Point { frame: f.frame, time_s: f.time_s, ..Default::default() }).collect();
    let filled = fill_gaps(&mut res.tracks, &frame_times, MAX_FILL_S);
    let (ghost_pts, dup_pts) = ghosts::drop_ghost_points(&mut res.tracks, &geo, &by_frame);
    println!("Geschätzte Positionen verworfen: {} auf leerem Boden, {} auf einem anderen Spieler", ghost_pts, dup_pts);
    println!("Kurz verdeckt: {} Positionen geschätzt (Lücken bis {:.0} s)", filled, MAX_FILL_S);
    read_numbers(&run, &mut res, &role_of, cfg)?;
    // Numbers per track piece: pieces end where a track may switch persons (contact with
    // a team mate, gap, substitution zone); all pieces of a team get their numbers jointly
    // from readings, appearance and exclusion (identity.AssignGlobal).
    let mut nts: Vec<hb_identity::NTrack> = Vec::with_capacity(res.tracks.len());
    for t in &res.tracks {
        let mut nt = hb_identity::NTrack { id: t.id, ..Default::default() };
        let team = teams::team_of(&t.role);
        if team == t.role {
            nt.team = team.to_string(); // field players only
        }
        for p in &t.points {
            let mut np = hb_identity::NPoint { time_s: p.time_s, x: p.x, y: p.y, emb: None };
            if p.obs_idx >= 0 {
                let q = &res.people[p.obs_idx as usize];
                np.emb = embs.get(&(q.frame, p.obs_idx - start[&q.frame] as i64)).cloned();
            }
            nt.points.push(np);
        }
        for r in &t.readings {
            nt.readings.push(hb_identity::NReading { time_s: r.time_s, number: r.number, p: r.prob, ..Default::default() });
        }
        nts.push(nt);
    }
    let (side, how) = bench_side(&path_str(&run.dir), &res.tracks);
    let sides: Vec<&'static str> = match side {
        Some(sd) => {
            println!("Wechselzone: Seitenlinie {sd} ({how})");
            vec![sd]
        }
        None => {
            // unknown: both side lines may hold the zone
            println!(
                "Wechselzone: unbekannt ({how}) – beide Seitenlinien zählen; in der VideoAnalyse unter „Spielfeld vermessen“ festlegen"
            );
            vec![court::BENCH_NEAR, court::BENCH_FAR]
        }
    };
    let zone_sides = sides.clone();
    let gcfg = hb_identity::GConfig {
        in_zone: Some(Arc::new(move |x, y| {
            zone_sides.iter().any(|sd| court::in_substitution_zone(sd, x, y, ZONE_MARGIN_M))
        })),
        // a gap of a track away from the zone keeps the person (and the number)
        near_zone: Some(Arc::new(move |x, y| {
            sides.iter().any(|sd| court::dist_to_substitution_zone(sd, x, y) <= NEAR_ZONE_M)
        })),
        ..Default::default()
    };
    // Check (HB_HOLDOUT=0..4): the readings of every fifth track are hidden from the
    // assignment; afterwards the report says how often those tracks still got the number
    // their readings show (how well appearance and continuity carry numbers).
    let holdout: Option<i64> = std::env::var("HB_HOLDOUT").ok().and_then(|v| v.parse().ok());
    let mut hidden: HashMap<i64, Vec<hb_identity::NReading>> = HashMap::new();
    if let Some(k) = holdout {
        for nt in nts.iter_mut() {
            if nt.id % 5 == k && !nt.team.is_empty() {
                hidden.insert(nt.id, std::mem::take(&mut nt.readings));
            }
        }
    }
    let rosters = load_rosters(&path_str(&run.dir));
    let hand = load_hand_labels(&path_str(&run.dir))?;
    for n in hand::apply_hand_labels(&mut nts, &hand, &rosters) {
        println!("Handkorrektur: {n}");
    }
    let mut ir = hb_identity::assign_global(&nts, &rosters, &gcfg);
    // Report anchors (goals.json of an earlier run): scorers whose number is never seen.
    let anchors = anchors::goal_anchors(&run);
    if !anchors.is_empty() {
        let (notes, applied) = hb_identity::apply_anchors(&mut nts, &ir, &rosters, &anchors);
        for n in notes {
            println!("Bericht-Anker: {n}");
        }
        if applied > 0 {
            ir = hb_identity::assign_global(&nts, &rosters, &gcfg);
        }
    }
    let unreachable = hb_identity::continuity(&nts, &mut ir, hb_identity::CConfig::default());
    if holdout.is_some() {
        // a hidden confident reading is matched when the point nearest to it carries its number
        let (mut ok, mut wrong, mut none) = (0, 0, 0);
        for nt in &nts {
            let Some(rs) = hidden.get(&nt.id) else { continue };
            let pn = &ir.point_number[&nt.id];
            for r in rs.iter().filter(|r| r.p >= 0.9) {
                let i = nt.points.partition_point(|p| p.time_s < r.time_s).min(nt.points.len() - 1);
                match pn[i] {
                    0 => none += 1,
                    n if n == r.number => ok += 1,
                    _ => wrong += 1,
                }
            }
        }
        let all = (ok + wrong + none).max(1) as f64;
        println!(
            "Gegenprobe (versteckte Lesungen): richtig {:.1} % falsch {:.1} % ohne {:.1} % ({} Lesungen)",
            100.0 * ok as f64 / all, 100.0 * wrong as f64 / all, 100.0 * none as f64 / all, ok + wrong + none
        );
    }
    let mut held = 0;
    for t in &mut res.tracks {
        t.point_number = ir.point_number.get(&t.id).cloned().unwrap_or_default();
        held += ghosts::fill_number_gaps(t, NUMBER_GAP_S);
    }
    println!("Nummern gehalten: {} Positionen in kurzen Lücken (unter {:.0} s) desselben Wegs", held, NUMBER_GAP_S);
    // One person on two tracks that take turns would swap places under the cap frame by
    // frame (rings that come and go): join them first.
    let merged = merge::merge_alternating(&mut res.tracks, &cuts);
    let mut held = 0;
    for t in &mut res.tracks {
        held += ghosts::fill_number_gaps(t, NUMBER_GAP_S);
    }
    println!("Abwechselnde Wege zusammengeführt: {merged} (danach {held} Positionen mit gehaltener Nummer)");
    // The estimated positions must respect the limits too; now that the numbers are known,
    // identified players keep their place first.
    let capped = cap_identified(&mut res.tracks);
    let short_est = ghosts::drop_short_estimates(&mut res.tracks, ghosts::SHORT_ESTIMATE_S);
    println!(
        "Kurze Schätz-Stücke ohne Nummer (unter {:.1} s) verworfen: {} Positionen",
        ghosts::SHORT_ESTIMATE_S,
        short_est
    );
    res.tracks.retain(|t| !t.points.is_empty());
    for t in &mut res.tracks {
        t.smooth = hb_mot::robust_smooth(&t.points, SMOOTH_MEDIAN_S, SMOOTH_OUTLIER_M, SMOOTH_SIGMA_S, MAX_FILL_S + 0.1);
    }
    println!(
        "Obergrenze je Frame (6 Feldspieler + 1 Torwart je Mannschaft, 2 Schiris): {} Positionen entfernt, identifizierte Spieler zuerst",
        capped
    );
    println!(
        "Nummern: {} Wegstücke, {} Spieler mit Nummer, {} kurze unerreichbare Stücke ohne Nummer",
        ir.sections, ir.numbered, unreachable
    );
    write_tracks(&path_str(&run.tracks_csv()), &res)?;
    write_jerseys(&path_str(&run.jerseys_json()), &res)?;
    report(&res);
    if let Ok(ts) = hb_tracks::read(run.tracks_csv()) {
        let q = measure_numbers(&path_str(&run.dir), &ts)?;
        println!("{q}");
        let span = |r: Option<&hb_tracks::Row>| r.map_or(0.0, |r| r.time_s);
        let minutes = (span(ts.rows.last()) - span(ts.rows.first())) / 60.0;
        print!("Flackern:\n{}", hb_tracks::flicker(&ts, 0, i64::MAX).lines(minutes));
    }
    Ok(res)
}

/// groupOf maps a role to the tracker's colour group: only home and guest field players
/// are kept apart. The goalkeeper and referee colour groups also catch some field
/// players, so they impose no constraint.
///
/// Goalkeepers wear their own colours: a detection deep in a goal area (< 4 m from the
/// goal centre) that is not clearly a field player of either team is the goalkeeper of
/// that goal and gets its own group, so goalkeeper and field player tracks never merge.
fn group_of<'a>(role: &'a str, p: &Person) -> &'a str {
    if role == teams::HOME || role == teams::GUEST {
        return role;
    }
    if (p.x.abs() - court::HALF_X).hypot(p.y) < 4.0 {
        if p.x < 0.0 {
            return "tw_links";
        }
        return "tw_rechts";
    }
    ""
}

/// LoadRosters reads the squad lists ("roster": {"heim": [...], "gast": [...]}) from
/// match.json: only these back numbers are accepted per team. Without them every number
/// counts (Go: nil map = empty map here).
pub fn load_rosters(run_dir: &str) -> Rosters {
    #[derive(Deserialize)]
    struct M {
        #[serde(default)]
        roster: Option<BTreeMap<String, Option<Vec<i64>>>>,
    }
    let Ok(b) = std::fs::read(format!("{run_dir}/match.json")) else {
        return Rosters::new();
    };
    let Ok(m) = serde_json::from_slice::<M>(&b) else {
        return Rosters::new();
    };
    let mut out = Rosters::new();
    for (side, ns) in m.roster.unwrap_or_default() {
        out.insert(side, ns.unwrap_or_default().into_iter().collect::<BTreeSet<i64>>());
    }
    out
}

/// assignGoalkeepers: goalkeepers wear their own colours, so their team follows from the
/// goal they defend. The home side is found at the throw-off (first 3 s), where both
/// teams stand in their own half. A track that is not a field player of either team and
/// stays mostly in a goal area is that goal's goalkeeper.
fn assign_goalkeepers(ts: &mut [Track]) {
    let mut xs: Vec<f64> = Vec::new();
    let mut t0 = f64::INFINITY;
    for t in ts.iter() {
        t0 = go_min(t0, t.points[0].time_s);
    }
    for t in ts.iter() {
        if t.role != teams::HOME {
            continue;
        }
        for p in &t.points {
            if p.status == hb_mot::MEASURED && p.time_s < t0 + 3.0 {
                xs.push(p.x);
            }
        }
    }
    if xs.len() < 10 {
        return;
    }
    xs.sort_by(|a, b| a.total_cmp(b));
    let home_side = 1f64.copysign(xs[xs.len() / 2]); // sign of the goal the home team defends
    for t in ts.iter_mut() {
        if t.role == teams::HOME || t.role == teams::GUEST {
            continue;
        }
        let (mut inn, mut n) = (0, 0);
        let mut side = 0.0f64;
        for p in &t.points {
            if p.status != hb_mot::MEASURED {
                continue;
            }
            n += 1;
            if (p.x.abs() - court::HALF_X).hypot(f64::max(0.0, p.y.abs() - court::POST_Y)) < court::GOAL_AREA_RADIUS {
                inn += 1;
                side += 1f64.copysign(p.x);
            }
        }
        if n < 30 || (inn as f64) < 0.7 * n as f64 {
            if t.role == teams::GK_HOME || t.role == teams::GK_GUEST {
                t.role = teams::UNKNOWN.into(); // goalkeeper colour, but not in a goal area
            }
            continue;
        }
        if 1f64.copysign(side) == home_side {
            t.role = teams::GK_HOME.into();
        } else {
            t.role = teams::GK_GUEST.into();
        }
    }
}

/// Go's math.Min (NaN-propagating; -0 < +0).
pub(crate) fn go_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        return f64::NAN;
    }
    if a == b && a == 0.0 {
        return if a.is_sign_negative() { a } else { b };
    }
    if a < b { a } else { b }
}

/// Go's math.Max (NaN-propagating; +0 > -0).
pub(crate) fn go_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        return f64::NAN;
    }
    if a == b && a == 0.0 {
        return if a.is_sign_negative() { b } else { a };
    }
    if a > b { a } else { b }
}

/// math.Hypot as Go computes it on arm64 (`p * Sqrt(1+q*q)`, `1+q*q` fused).
pub(crate) fn go_hypot(p: f64, q: f64) -> f64 {
    let (mut p, mut q) = (p.abs(), q.abs());
    if p.is_infinite() || q.is_infinite() {
        return f64::INFINITY;
    }
    if p.is_nan() || q.is_nan() {
        return f64::NAN;
    }
    if p < q {
        std::mem::swap(&mut p, &mut q);
    }
    if p == 0.0 {
        return 0.0;
    }
    q /= p;
    p * q.mul_add(q, 1.0).sqrt()
}

/// Smoothing of the tracks: outliers (foot point hidden) are positions more than
/// SmoothOutlierM from the median within ±SmoothMedianS; the rest is averaged with a
/// Gaussian of SmoothSigmaS.
pub const SMOOTH_MEDIAN_S: f64 = 0.3;
pub const SMOOTH_OUTLIER_M: f64 = 0.8;
pub const SMOOTH_SIGMA_S: f64 = 0.25;

/// MaxFillS: a player hidden for at most this long and seen again keeps a position,
/// interpolated between the last and the next measurement.
pub const MAX_FILL_S: f64 = 3.0;

/// fillGaps inserts interpolated points for every frame in gaps of at most max_s between
/// two points of a track (predicted points in the gap are replaced).
fn fill_gaps(ts: &mut [Track], frames: &[Point], max_s: f64) -> i64 {
    let mut idx: HashMap<i64, usize> = HashMap::new();
    for (i, f) in frames.iter().enumerate() {
        idx.insert(f.frame, i);
    }
    let mut n = 0;
    for t in ts.iter_mut() {
        let meas: Vec<Point> = t.points.iter().filter(|p| p.status == hb_mot::MEASURED).copied().collect();
        if meas.len() < 2 {
            continue;
        }
        let mut out: Vec<Point> = Vec::new();
        for k in 0..meas.len() {
            out.push(meas[k]);
            if k + 1 == meas.len() {
                break;
            }
            let (a, b) = (meas[k], meas[k + 1]);
            let (Some(&ia), Some(&ib)) = (idx.get(&a.frame), idx.get(&b.frame)) else {
                continue;
            };
            if ib as i64 - ia as i64 <= 1 || b.time_s - a.time_s > max_s {
                continue;
            }
            for f in &frames[ia + 1..ib] {
                let w = (f.time_s - a.time_s) / (b.time_s - a.time_s);
                out.push(Point {
                    frame: f.frame,
                    time_s: f.time_s,
                    x: w.mul_add(b.x - a.x, a.x), // Go: FMA
                    y: w.mul_add(b.y - a.y, a.y),
                    status: hb_mot::INTERPOLATED,
                    obs_idx: -1,
                });
                n += 1;
            }
        }
        t.points = out;
    }
    n
}

/// InSubstitutionZone: near the centre line at the bench side line, where players are
/// substituted (the substitution lines are 4.5 m from the centre line).
pub fn in_substitution_zone(x: f64, y: f64) -> bool {
    court::in_substitution_zone(court::BENCH_FAR, x, y, ZONE_MARGIN_M)
}

/// ZONE_MARGIN_M: a position this close to the substitution zone counts as in it (cuts
/// track pieces); NEAR_ZONE_M: a gap of a track this close to the zone may be a
/// substitution (also out of the picture next to the zone).
pub const ZONE_MARGIN_M: f64 = 1.5;
pub const NEAR_ZONE_M: f64 = 3.5;

/// bench_side: from match.json ("bench_side"), else detected from where the tracks of the
/// teams begin and end: along the side lines, the zone on the bench side collects clearly
/// more of them per metre than the rest of that line. None = unknown.
fn bench_side(run_dir: &str, ts: &[Track]) -> (Option<&'static str>, String) {
    if let Ok(m) = hb_events::read_match_file(run_dir) {
        for sd in [court::BENCH_NEAR, court::BENCH_FAR] {
            if m.bench_side == sd {
                return (Some(sd), "aus match.json".into());
            }
        }
    }
    // (zone, rest) per side: near, far
    let mut c = [(0.0f64, 0.0f64); 2];
    let sides = [court::BENCH_NEAR, court::BENCH_FAR];
    for t in ts {
        if teams::team_of(&t.role) != t.role || t.points.len() < 30 {
            continue;
        }
        for p in [&t.points[0], &t.points[t.points.len() - 1]] {
            for (k, sd) in sides.iter().enumerate() {
                if (p.y - court::bench_y(sd)).abs() > NEAR_ZONE_M {
                    continue;
                }
                if p.x.abs() <= court::SUBSTITUTION_DST + 1.0 {
                    c[k].0 += 1.0;
                } else {
                    c[k].1 += 1.0;
                }
            }
        }
    }
    let density = |(zone, rest): (f64, f64)| {
        let zone_len = 2.0 * (court::SUBSTITUTION_DST + 1.0);
        let rest_len = 2.0 * court::HALF_X - zone_len;
        (zone / zone_len) / f64::max(rest / rest_len, 0.5 / rest_len)
    };
    let (dn, df) = (density(c[0]), density(c[1]));
    let how = format!(
        "erkannt aus Spuranfängen/-enden je Meter, Zone gegen Rest der Seitenlinie: nah {dn:.1}×, fern {df:.1}×"
    );
    if df >= 1.5 && df >= 1.5 * dn && c[1].0 >= 5.0 {
        return (Some(court::BENCH_FAR), how);
    }
    if dn >= 1.5 && dn >= 1.5 * df && c[0].0 >= 5.0 {
        return (Some(court::BENCH_NEAR), how);
    }
    (None, how)
}

/// Maximum persons per frame and role (handball rules: 6 field players and a
/// goalkeeper per team on court, up to two referees).
pub fn max_per_frame(role: &str) -> Option<usize> {
    match role {
        teams::HOME | teams::GUEST => Some(6),
        teams::GK_HOME | teams::GK_GUEST => Some(1),
        teams::REFEREE => Some(2),
        _ => None,
    }
}

/// A measured newcomer this close to an estimated anonymous holder is taken for a second
/// track of the same person.
pub const SAME_PERSON_M: f64 = 2.0;
/// A newcomer takes the place of an estimated anonymous holder only once it has been
/// measured this long without a break (no rings that flash up for a moment).
pub const HOLD_S: f64 = 0.5;

/// cap_identified enforces MaxPerFrame after the numbers are assigned. Per frame and
/// role the places go to, in this order: identified players (a number that no better
/// position of the team holds in this frame), measured before estimated positions, then
/// tracks that held a place in the previous frame; among anonymous tracks a measured
/// holder comes first, an estimated one keeps its place against a measured newcomer within
/// SAME_PERSON_M and against one measured for less than HOLD_S; longer tracks before
/// shorter ones. A second position with the same number counts as
/// unidentified. Removed points leave the track (also from point_number and smooth).
fn cap_identified(ts: &mut [Track]) -> i64 {
    // (track, point index)
    let mut by_frame: HashMap<i64, Vec<(usize, usize)>> = HashMap::new();
    for (ti, t) in ts.iter().enumerate() {
        for (i, p) in t.points.iter().enumerate() {
            by_frame.entry(p.frame).or_default().push((ti, i));
        }
    }
    let number = |ts: &[Track], (ti, i): (usize, usize)| ts[ti].point_number.get(i).copied().unwrap_or(0);
    let mut drop: HashMap<usize, HashSet<usize>> = HashMap::new();
    let mut n = 0;
    let mut frames: Vec<i64> = by_frame.keys().copied().collect();
    frames.sort_unstable();
    // Tracks that held a place in the previous frame (per role) keep it against others of
    // the same class, so two candidates do not take turns frame by frame: identified ones
    // among the measured or the estimated, anonymous ones over measured newcomers too;
    // otherwise longer tracks first (fragments are the likely ghosts).
    let mut held: HashMap<String, HashSet<usize>> = HashMap::new();
    // start time of the run of consecutive measured points each point belongs to
    let run_start: Vec<Vec<f64>> = ts
        .iter()
        .map(|t| {
            let mut out = Vec::with_capacity(t.points.len());
            for (i, p) in t.points.iter().enumerate() {
                let cont = i > 0
                    && p.status == hb_mot::MEASURED
                    && t.points[i - 1].status == hb_mot::MEASURED
                    && t.points[i - 1].frame + 1 == p.frame;
                out.push(if cont { out[i - 1] } else { p.time_s });
            }
            out
        })
        .collect();
    for f in frames {
        let refs = &by_frame[&f];
        let mut by_role: HashMap<&str, Vec<(usize, usize)>> = HashMap::new();
        for &r in refs {
            by_role.entry(ts[r.0].role.as_str()).or_default().push(r);
        }
        for (role, rs) in by_role.iter_mut() {
            let Some(max) = max_per_frame(role) else { continue };
            if rs.len() <= max {
                held.insert(role.to_string(), rs.iter().map(|r| r.0).collect());
                continue;
            }
            // Measured first, then longer tracks; then the first holder of each number
            // is identified.
            let rank = |ts: &[Track], r: (usize, usize)| {
                (ts[r.0].points[r.1].status != hb_mot::MEASURED, std::cmp::Reverse(ts[r.0].points.len()), r.0)
            };
            rs.sort_by_key(|&r| rank(ts, r));
            let mut seen: HashSet<i64> = HashSet::new();
            let identified: Vec<bool> = rs
                .iter()
                .map(|&r| {
                    let num = number(ts, r);
                    num > 0 && seen.insert(num)
                })
                .collect();
            let prev = held.get(*role);
            // An estimated anonymous holder keeps its place only against a measured newcomer
            // next to it (likely a second track of the same person), not against someone else.
            let pos = |ts: &[Track], r: (usize, usize)| (ts[r.0].points[r.1].x, ts[r.0].points[r.1].y);
            let holds = |k: usize| prev.is_some_and(|h| h.contains(&rs[k].0));
            let is_measured = |k: usize| ts[rs[k].0].points[rs[k].1].status == hb_mot::MEASURED;
            // tier of an anonymous candidate: 0 a measured holder, or an estimated one with a
            // newcomer next to it (likely the same person); 1 an estimated holder, or a
            // newcomer measured for HOLD_S already; 2 the rest (young newcomers)
            let tier: Vec<u8> = (0..rs.len())
                .map(|k| {
                    let r = rs[k];
                    if holds(k) {
                        if is_measured(k) {
                            return 0;
                        }
                        let (x, y) = pos(ts, r);
                        let twin = (0..rs.len()).any(|j| {
                            let (u, v) = pos(ts, rs[j]);
                            j != k && !holds(j) && is_measured(j) && (x - u).hypot(y - v) <= SAME_PERSON_M
                        });
                        return if twin { 0 } else { 1 };
                    }
                    let mature = is_measured(k) && ts[r.0].points[r.1].time_s - run_start[r.0][r.1] >= HOLD_S - 1e-9;
                    if mature { 1 } else { 2 }
                })
                .collect();
            let mut order: Vec<usize> = (0..rs.len()).collect();
            // stable: keeps the rank (length) within each class
            order.sort_by_key(|&k| {
                let r = rs[k];
                let measured = ts[r.0].points[r.1].status == hb_mot::MEASURED;
                // identified: measured first, then the holder; anonymous: by tier, then measured
                if identified[k] { (false, !measured as u8, !holds(k) as u8) } else { (true, tier[k], !measured as u8) }
            });
            for &k in &order[max..] {
                let r = rs[k];
                drop.entry(r.0).or_default().insert(r.1);
                n += 1;
            }
            held.insert(role.to_string(), order[..max].iter().map(|&k| rs[k].0).collect());
        }
    }
    for (ti, idx) in drop {
        let t = &mut ts[ti];
        let keep: Vec<bool> = (0..t.points.len()).map(|i| !idx.contains(&i)).collect();
        let mut k = keep.iter();
        t.points.retain(|_| *k.next().unwrap());
        if !t.point_number.is_empty() {
            let mut k = keep.iter();
            t.point_number.retain(|_| *k.next().unwrap());
        }
        if !t.smooth.is_empty() {
            let mut k = keep.iter();
            t.smooth.retain(|_| *k.next().unwrap());
        }
    }
    n
}

struct Job {
    track: usize,
    det: usize,
}

/// readNumbers reads back numbers for the tallest detections of every track (from the
/// stored crops, else in one sequential pass over the video). Each crop is read by the
/// PP-OCR and the CRNN recogniser against the squad of the team whose shirt colour the
/// detection shows (role_of), and the two readings are combined with probabilities
/// calibrated on the hand-labelled test excerpt (jersey.Calibrated).
fn read_numbers(run: &RunDir, res: &mut RunResult, role_of: &[String], cfg: &Config) -> Result<()> {
    // Development aid: HB_READINGS=<jerseys.json of a run on the same tracks> takes the
    // readings from there instead of reading the crops again (half an hour on a game).
    if let Ok(path) = std::env::var("HB_READINGS")
        && !path.is_empty()
    {
        return reuse_readings(&path, run, res, cfg);
    }
    let mut jobs: BTreeMap<i64, Vec<Job>> = BTreeMap::new();
    for (ti, t) in res.tracks.iter().enumerate() {
        if teams::team_of(&t.role).is_empty() {
            continue;
        }
        let mut cand: Vec<usize> = Vec::new();
        for p in &t.points {
            if p.obs_idx >= 0 {
                let d = &res.people[p.obs_idx as usize];
                if d.height() >= cfg.min_number_box_h && !d.edge {
                    cand.push(p.obs_idx as usize);
                }
            }
        }
        let step = usize::max(1, cand.len() / cfg.max_reads);
        let mut k = 0;
        while k < cand.len() {
            let d = cand[k];
            jobs.entry(res.people[d].frame).or_default().push(Job { track: ti, det: d });
            k += step;
        }
    }
    if jobs.is_empty() {
        return Ok(());
    }
    let dir = path_str(&run.dir);
    let rosters = load_rosters(&dir);
    let union_set: BTreeSet<i64> = rosters.values().flatten().copied().collect();
    let union = if union_set.is_empty() { None } else { Some(union_set) };
    // reading: one pair of readers per worker, each on one thread (the crops are tiny, see
    // Reader::with_threads); with HB_JERSEY_DUMP a single worker (numbered dump files)
    let dump = std::env::var("HB_JERSEY_DUMP").unwrap_or_default();
    let mut workers = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1);
    if let Some(v) = std::env::var("HB_JERSEY_WORKERS").ok().and_then(|v| v.parse::<i64>().ok()).filter(|&v| v > 0) {
        workers = v as usize; // performance comparisons
    }
    if !dump.is_empty() {
        workers = 1;
    }
    let reader_threads = if workers == 1 { 0 } else { 1 };
    let new_readers = || -> Result<Readers> {
        let mut rd = Reader::with_threads(&cfg.jersey_model, &cfg.backend, reader_threads)?;
        let pp = PPReader::with_threads(&cfg.pp_model, &cfg.backend, reader_threads)?;
        rd.dump_dir = dump.clone();
        rd.learn = Some(Templates::default());
        Ok(Readers { rd, pp })
    };
    let mut pool: Vec<Readers> = vec![new_readers()?];
    let mut pool_size = 1;
    let people = &res.people;
    let roles: Vec<&str> = res.tracks.iter().map(|t| t.role.as_str()).collect();
    let ids: Vec<i64> = res.tracks.iter().map(|t| t.id).collect();
    // outcome of one crop; applied in job order, so the result does not depend on the
    // workers
    let read = |r: &mut Readers, frame: i64, j: &Job, gray: &MatU8| -> Outcome {
        // The squad of the team the shirt colour shows; the track's role may be wrong.
        let mut team = teams::team_of(&role_of[j.det]);
        if team.is_empty() {
            team = teams::team_of(roles[j.track]);
        }
        let g = read_crop(r, gray, rosters.get(team).or(union.as_ref()));
        let ((cr_n, cr_p, cr_ok), (pp_n, pp_p, pp_ok)) = (g.cr, g.pp);
        let mut o = Outcome { num: g.num, pr: g.pr, ok: g.ok, line: String::new(), learned: g.learned };
        if !dump.is_empty() && (cr_ok || pp_ok) {
            o.line = format!(
                "  Frame {} Weg {} ({}): CRNN {} ({:.2}) PP-OCR {} ({:.2}) -> {} ({:.2})\n",
                frame, ids[j.track], team, cr_n, cr_p, pp_n, pp_p, o.num, o.pr
            );
        }
        o
    };
    // the squad a crop's reader may choose from (as in `read`)
    let squad_of = |j: &Job| -> Option<&BTreeSet<i64>> {
        let mut team = teams::team_of(&role_of[j.det]);
        if team.is_empty() {
            team = teams::team_of(roles[j.track]);
        }
        rosters.get(team).or(union.as_ref())
    };
    let mut nums: Vec<Vec<i64>> = vec![Vec::new(); res.tracks.len()];
    let mut probs: Vec<Vec<f64>> = vec![Vec::new(); res.tracks.len()];
    let mut learned = Templates::default();
    let mut n = 0i64;
    let mut readings: Vec<Vec<Reading>> = vec![Vec::new(); res.tracks.len()];
    let mut apply = |j: &Job, o: Outcome| {
        if !o.line.is_empty() {
            print!("{}", o.line);
        }
        if let Some(l) = &o.learned {
            learned.merge(l);
        }
        if o.ok && o.pr >= cfg.min_number_prob {
            let p = &people[j.det];
            nums[j.track].push(o.num);
            probs[j.track].push(o.pr);
            readings[j.track].push(Reading { time_s: round2(p.time_s), number: o.num, prob: round2(o.pr) });
        }
        n += 1;
    };
    let (crops, have_crops) = hb_detections::read_crops(run.crops_bin())?;
    if have_crops {
        // Crops stored by hb detect: no second pass over the video.
        let mut first: HashMap<i64, usize> = HashMap::new();
        for (i, p) in people.iter().enumerate() {
            first.entry(p.frame).or_insert(i);
        }
        let mut tasks: Vec<(i64, &Job, &hb_detections::Crop)> = Vec::new();
        for (&f, js) in &jobs {
            for j in js {
                if let Some(cr) = crops.get(&(f, (j.det - first[&f]) as i64)) {
                    tasks.push((f, j, cr));
                }
            }
        }
        workers = usize::max(1, usize::min(workers, tasks.len() / 50));
        let total = tasks.len();
        // progress every 10 % (reading the numbers of a whole game takes half an hour)
        let progress = |d: usize| {
            hb_rundir::report_progress(d as i64, total as i64);
            if d * 10 / total > (d - 1) * 10 / total {
                println!("Rückennummern lesen: {} % ({d}/{total})", d * 100 / total);
            }
        };
        // CPUs with SME: inference within one process is serialised (hb_infer), so the
        // readers run as separate processes there.
        let procs = if workers > 1 && hb_infer::kleidiai_active() { numproc::reader_exe() } else { None };
        let mut out: Vec<Option<Outcome>> = (0..tasks.len()).map(|_| None).collect();
        if let Some(exe) = procs {
            println!("Rückennummern lesen: {total} Ausschnitte, {workers} Leser-Prozesse");
            let valid = |cr: &hb_detections::Crop| cr.w > 0 && cr.h > 0 && cr.pix.len() >= (cr.w * cr.h) as usize;
            let idx: Vec<usize> = (0..tasks.len()).filter(|&i| valid(tasks[i].2)).collect();
            let ptasks: Vec<numproc::Task> = idx
                .iter()
                .map(|&i| {
                    let (_, j, cr) = tasks[i];
                    numproc::Task { squad: squad_of(j), w: cr.w as usize, h: cr.h as usize, pix: &cr.pix }
                })
                .collect();
            let got = numproc::read_all(&exe, cfg, &ptasks, workers, &progress)?;
            for (&i, g) in idx.iter().zip(got) {
                out[i] = Some(Outcome { num: g.num, pr: g.pr, ok: g.ok, line: String::new(), learned: g.learned });
            }
            pool_size = workers;
        } else {
            while pool.len() < workers {
                pool.push(new_readers()?);
            }
            pool_size = pool.len();
            println!("Rückennummern lesen: {total} Ausschnitte, {workers} Leser");
            for (i, o) in read_in_threads(&mut pool, workers, &tasks, &read, &progress).into_iter().flatten() {
                out[i] = Some(o);
            }
        }
        for (i, o) in out.into_iter().enumerate() {
            if let Some(o) = o {
                apply(tasks[i].1, o);
            }
        }
    } else {
        println!(
            "Hinweis: {} fehlt (Run vor dieser Version), Rückennummern werden aus dem Video gelesen",
            path_str(&run.crops_bin())
        );
        let mut vr = hb_vision::open_reader(&run.video.path)?;
        let r0 = &mut pool[0];
        vr.frames(run.start_s, run.end_s, 1, |frame, _, img| {
            if let Some(js) = jobs.get(&frame) {
                for j in js {
                    let p = &people[j.det];
                    let Some(gray) = hb_jersey::crop_gray(img, p.x1, p.y1, p.x2, p.y2) else { continue };
                    apply(j, read(r0, frame, j, &gray));
                }
            }
            Ok(())
        })?;
    }
    let tracks = &mut res.tracks;
    for (t, rs) in tracks.iter_mut().zip(readings) {
        t.readings.extend(rs);
    }
    for (i, t) in tracks.iter_mut().enumerate() {
        t.number = hb_jersey::decide(&nums[i], &probs[i], cfg.min_votes, union.as_ref());
    }
    exclusive_numbers(tracks);
    println!("Rückennummern: {} Ausschnitte gelesen", n);
    learned.save(&format!("{dir}/digits.json"))?;
    let ns: Vec<String> = learned.n.iter().map(|v| v.to_string()).collect();
    println!("Ziffernvorlagen: [{}] Beispiele je Ziffer 0-9 ({} Leser parallel)", ns.join(" "), pool_size);
    Ok(())
}

/// Readings per track id from an earlier jerseys.json (HB_READINGS); the tracks must be
/// the same (same detections and tracking), which the matching ids and starts check.
fn reuse_readings(path: &str, run: &RunDir, res: &mut RunResult, cfg: &Config) -> Result<()> {
    #[derive(Deserialize)]
    struct File {
        #[serde(default, deserialize_with = "hb_gocompat::null_as_empty")]
        tracks: Vec<T>,
    }
    #[derive(Deserialize)]
    struct T {
        track: i64,
        #[serde(default, deserialize_with = "hb_gocompat::null_as_empty")]
        readings: Vec<Reading>,
        from_s: f64,
    }
    let text = std::fs::read_to_string(path).with_context(|| format!("HB_READINGS: {path}"))?;
    let f: File = serde_json::from_str(&text).with_context(|| format!("HB_READINGS: {path}"))?;
    let mut by_id: HashMap<i64, T> = f.tracks.into_iter().map(|t| (t.track, t)).collect();
    let mut miss = 0;
    for t in &mut res.tracks {
        let Some(c) = by_id.remove(&t.id) else { continue };
        // written after cap_identified: the span may only have shrunk
        let (a, b) = (t.points[0].time_s, t.points[t.points.len() - 1].time_s);
        if c.from_s < a - 0.05 || c.from_s > b + 0.05 {
            miss += 1;
        }
        t.readings = c.readings;
    }
    if miss > 0 {
        anyhow::bail!("HB_READINGS: {miss} Wege beginnen anders als in {path} (andere Erkennung oder Verfolgung)");
    }
    let rosters = load_rosters(&path_str(&run.dir));
    let union_set: BTreeSet<i64> = rosters.values().flatten().copied().collect();
    let union = if union_set.is_empty() { None } else { Some(union_set) };
    let mut n = 0;
    for t in res.tracks.iter_mut() {
        let rs: Vec<&Reading> = t.readings.iter().filter(|r| r.prob >= cfg.min_number_prob).collect();
        n += rs.len();
        let nums: Vec<i64> = rs.iter().map(|r| r.number).collect();
        let probs: Vec<f64> = rs.iter().map(|r| r.prob).collect();
        t.number = hb_jersey::decide(&nums, &probs, cfg.min_votes, union.as_ref());
    }
    exclusive_numbers(&mut res.tracks);
    println!("Rückennummern: {n} Lesungen aus {path} übernommen (HB_READINGS)");
    Ok(())
}

pub(crate) struct Readers {
    pub(crate) rd: Reader,
    pub(crate) pp: PPReader,
}

type CropTask<'a> = (i64, &'a Job, &'a hb_detections::Crop);

/// read_in_threads reads the crops with `workers` readers of `pool` side by side; returns
/// (task index, outcome) per read crop, in no particular order.
fn read_in_threads(
    pool: &mut [Readers],
    workers: usize,
    tasks: &[CropTask],
    read: &(dyn Fn(&mut Readers, i64, &Job, &MatU8) -> Outcome + Sync),
    progress: &(dyn Fn(usize) + Sync),
) -> Vec<Vec<(usize, Outcome)>> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let done = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|sc| {
        let hs: Vec<_> = pool
            .iter_mut()
            .take(workers)
            .map(|r| {
                let (next, done) = (&next, &done);
                sc.spawn(move || {
                    let mut got = Vec::new();
                    loop {
                        let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        if i >= tasks.len() {
                            break;
                        }
                        let (f, j, cr) = tasks[i];
                        // Go: gocv.NewMatFromBytes fails on a too short buffer.
                        if cr.w <= 0 || cr.h <= 0 || cr.pix.len() < (cr.w * cr.h) as usize {
                            continue;
                        }
                        let m = MatU8::from_slice(cr.h as usize, cr.w as usize, 1, &cr.pix[..(cr.w * cr.h) as usize]);
                        got.push((i, read(r, f, j, &m)));
                        progress(done.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1);
                    }
                    got
                })
            })
            .collect();
        hs.into_iter().map(|h| h.join().expect("jersey worker")).collect()
    })
}

/// Reading of one crop by both readers (in a reader thread or a reader process).
#[derive(Debug, Clone)]
pub(crate) struct Got {
    pub(crate) num: i64,
    pub(crate) pr: f64,
    pub(crate) ok: bool,
    /// templates learnt from this crop (None: nothing learnt)
    pub(crate) learned: Option<Templates>,
    /// CRNN and PP-OCR readings (number, probability, valid)
    pub(crate) cr: (i64, f64, bool),
    pub(crate) pp: (i64, f64, bool),
}

/// read_crop reads the back number in a grey crop; `squad` are the numbers the reader
/// may choose from (None: free reading).
pub(crate) fn read_crop(r: &mut Readers, gray: &MatU8, squad: Option<&BTreeSet<i64>>) -> Got {
    // PP-OCR first; the slower CRNN only where PP-OCR sees digits at all.
    let (mut pp_n, mut pp_p, mut pp_ok, mut digits) = (0, 0.0, false, false);
    let (mut cr_n, mut cr_p, mut cr_ok) = (0, 0.0, false);
    if let Some(sq) = squad {
        (pp_n, pp_p, pp_ok, digits) = r.pp.read_gray(gray, sq);
    }
    // Go merges the per-reader templates at the end, so its sums depend on which
    // worker read which crop; here each crop's templates are kept apart and added in
    // job order (= one reader reading every crop in turn).
    r.rd.learn = Some(Templates::default());
    if digits || squad.is_none() {
        r.rd.roster = squad.cloned();
        (cr_n, cr_p, cr_ok) = r.rd.read_gray(gray);
    }
    let learned = r.rd.learn.take().filter(|t| t.n.iter().any(|&n| n > 0));
    let (num, pr, ok) = hb_jersey::calibrated(pp_n, pp_p, pp_ok, cr_n, cr_p, cr_ok);
    Got { num, pr, ok, learned, cr: (cr_n, cr_p, cr_ok), pp: (pp_n, pp_p, pp_ok) }
}

/// Outcome of reading one crop.
struct Outcome {
    num: i64,
    pr: f64,
    ok: bool,
    /// HB_JERSEY_DUMP
    line: String,
    /// templates learnt from this crop (None: nothing learnt)
    learned: Option<Templates>,
}

/// exclusiveNumbers: a number belongs to one player, so two tracks of a team that
/// overlap in time cannot carry the same number. Pairs (track, number) are assigned
/// greedily by their evidence (summed reading probability); a track whose numbers are
/// all taken stays unknown.
fn exclusive_numbers(ts: &mut [Track]) {
    // deterministic: map order must not decide ties (equal evidence) or the sums below
    // (track, number, evidence)
    let mut cs: Vec<(usize, i64, f64)> = Vec::new();
    let mut totals: Vec<f64> = vec![0.0; ts.len()];
    for (ti, t) in ts.iter_mut().enumerate() {
        for (&n, &w) in &t.number.all {
            cs.push((ti, n, w));
            totals[ti] += w;
        }
        (t.number.number, t.number.share, t.number.votes) = (0, 0.0, 0);
    }
    cs.sort_by(|a, b| {
        if a.2 != b.2 {
            return if a.2 > b.2 { std::cmp::Ordering::Less } else { std::cmp::Ordering::Greater };
        }
        ts[a.0].id.cmp(&ts[b.0].id).then(a.1.cmp(&b.1))
    });
    let mut owners: HashMap<String, Vec<usize>> = HashMap::new(); // team/number -> tracks
    let overlap = |a: &Track, b: &Track| {
        a.points[0].time_s < b.points[b.points.len() - 1].time_s
            && b.points[0].time_s < a.points[a.points.len() - 1].time_s
    };
    for &(ti, n, w) in &cs {
        if ts[ti].number.number != 0 || w < 0.6 {
            continue;
        }
        let key = n.to_string(); // the number (not the possibly wrong role) identifies the player
        let free = owners.get(&key).is_none_or(|os| !os.iter().any(|&o| overlap(&ts[o], &ts[ti])));
        if !free {
            continue;
        }
        let t = &mut ts[ti];
        (t.number.number, t.number.share) = (n, w / totals[ti]);
        owners.entry(key).or_default().push(ti);
    }
}

fn write_tracks(path: &str, res: &RunResult) -> Result<()> {
    let f = std::fs::File::create(path).with_context(|| format!("open {path}"))?;
    let mut w = hb_gocompat::csv::Writer::new(std::io::BufWriter::new(f));
    w.write(&["frame", "time_s", "track", "role", "number", "x", "y", "x_smooth", "y_smooth", "u", "v", "status"])?;
    let ff = |v: f64, p: usize| format!("{v:.p$}");
    let mut rows: Vec<(i64, Vec<String>)> = Vec::new();
    for t in &res.tracks {
        for (i, p) in t.points.iter().enumerate() {
            let (mut u, mut v) = (String::new(), String::new());
            if p.obs_idx >= 0 {
                let (fu, fv) = res.people[p.obs_idx as usize].foot();
                (u, v) = (ff(fu, 1), ff(fv, 1));
            }
            let mut num = String::new();
            if !t.point_number.is_empty() && t.point_number[i] > 0 {
                num = t.point_number[i].to_string();
            }
            rows.push((
                p.frame,
                vec![
                    p.frame.to_string(),
                    ff(p.time_s, 4),
                    t.id.to_string(),
                    t.role.clone(),
                    num,
                    ff(p.x, 3),
                    ff(p.y, 3),
                    ff(t.smooth[i][0], 3),
                    ff(t.smooth[i][1], 3),
                    u,
                    v,
                    p.status.to_string(),
                ],
            ));
        }
    }
    rows.sort_by_key(|r| r.0);
    for r in &rows {
        w.write(&r.1)?;
    }
    w.flush()?;
    w.into_inner().flush()?;
    Ok(())
}

#[derive(Serialize)]
struct JerseyFile<'a> {
    format_version: i64,
    #[serde(serialize_with = "hb_gocompat::nil_if_empty")]
    tracks: Vec<JerseyTrack<'a>>,
}

#[derive(Serialize)]
struct JerseyTrack<'a> {
    #[serde(serialize_with = "hb_gocompat::nil_if_empty")]
    readings: &'a [Reading],
    track: i64,
    role: &'a str,
    role_share: f64,
    from_s: f64,
    to_s: f64,
    number: &'a Vote,
}

fn write_jerseys(path: &str, res: &RunResult) -> Result<()> {
    let jf = JerseyFile {
        format_version: 1,
        tracks: res
            .tracks
            .iter()
            .map(|t| JerseyTrack {
                readings: &t.readings,
                track: t.id,
                role: &t.role,
                role_share: (t.share * 100.0).round() / 100.0,
                from_s: t.points[0].time_s,
                to_s: t.points[t.points.len() - 1].time_s,
                number: &t.number,
            })
            .collect(),
    };
    let mut b = hb_gocompat::json_marshal_indent(&jf, " ")?;
    b.push(b'\n');
    std::fs::write(path, b).with_context(|| format!("open {path}"))?;
    Ok(())
}

fn report(res: &RunResult) {
    let mut count: HashMap<&str, i64> = HashMap::new();
    let mut numbered = 0;
    let mut dur = 0.0;
    for t in &res.tracks {
        *count.entry(t.role.as_str()).or_insert(0) += 1;
        if t.number.number > 0 {
            numbered += 1;
        }
        dur += t.points[t.points.len() - 1].time_s - t.points[0].time_s;
    }
    println!(
        "Wege: {} (mittlere Dauer {:.1} s), mit Rückennummer: {}",
        res.tracks.len(),
        dur / f64::max(1.0, res.tracks.len() as f64),
        numbered
    );
    for r in teams::ROLES.iter().copied().chain([teams::UNKNOWN]) {
        let c = count.get(r).copied().unwrap_or(0);
        if c > 0 {
            println!("  {:<10} {}", r, c);
        }
    }
}

#[cfg(test)]
mod tests;
