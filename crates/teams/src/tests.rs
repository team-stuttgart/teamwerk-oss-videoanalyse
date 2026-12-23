use super::*;
use std::collections::HashMap;

#[test]
fn kmeans_finds_groups() {
    let mut rng = Rand::new(2);
    let groups: [[[f64; 3]; 2]; 4] = [
        [[220.0, 110.0, 200.0], [80.0, 140.0, 100.0]], // yellow shirt, blue shorts
        [[40.0, 128.0, 128.0], [40.0, 128.0, 128.0]],  // black
        [[170.0, 150.0, 190.0], [40.0, 128.0, 128.0]], // orange goalkeeper
        [[180.0, 120.0, 100.0], [40.0, 128.0, 128.0]], // light blue referee
    ];
    let mut fs = Vec::new();
    let mut truth = Vec::new();
    for (g, c) in groups.iter().enumerate() {
        for _ in 0..100 * (4 - g) {
            let mut n = |v: f64| v + rng.norm_float64() * 4.0;
            let t = [n(c[0][0]), n(c[0][1]), n(c[0][2])];
            let s = [n(c[1][0]), n(c[1][1]), n(c[1][2])];
            fs.push(make_feature(t, s));
            truth.push(g);
        }
    }
    let m = Model { centers: kmeans(&fs, 4, 1), ..Default::default() };
    // Every true group maps to exactly one cluster.
    let mut seen: HashMap<usize, usize> = HashMap::new();
    for (i, f) in fs.iter().enumerate() {
        let c = m.cluster(f);
        if let Some(&g) = seen.get(&c) {
            assert_eq!(g, truth[i], "cluster {c} mixes groups {g} and {}", truth[i]);
        }
        seen.insert(c, truth[i]);
    }
    assert_eq!(seen.len(), 4, "{} clusters used, want 4", seen.len());
    // Largest group first.
    assert_eq!(m.cluster(&fs[0]), 0);
}

#[test]
fn vote_majority() {
    let (r, share) = vote(&[HOME, HOME, GUEST, ""], &[1.0, 1.0, 1.0, 5.0]);
    assert!(r == HOME && (0.66..=0.67).contains(&share), "Vote = {r} {share:.2}");
}

#[test]
fn load_save_roundtrip() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("teams.json");
    assert!(load(&p).unwrap().is_none());
    let m = Model { format_version: 1, centers: vec![vec![1.5, 2.0, 3.0, 4.0, 5.0]], roles: vec!["".into()], ..Default::default() };
    m.save(&p).unwrap();
    assert_eq!(
        fs::read_to_string(&p).unwrap(),
        "{\n \"format_version\": 1,\n \"centers\": [\n  [\n   1.5,\n   2,\n   3,\n   4,\n   5\n  ]\n ],\n \"roles\": [\n  \"\"\n ]\n}\n"
    );
    assert_eq!(load(&p).unwrap().unwrap(), m);
    fs::write(&p, r#"{"format_version":1,"centers":[[1,2,3,4,5]],"roles":["x"]}"#).unwrap();
    let e = load(&p).unwrap_err();
    assert!(hb_usererr::is(&e));
    assert!(e.to_string().ends_with(": unbekannte Rolle \"x\" (erlaubt: [heim gast tw_heim tw_gast schiri verwerfen])"), "{e}");
}

/// Golden cross-check: KMeans over the Leonberg detections (feature selection and
/// parameters as players.go: every 3rd detection with score >= 0.5, k = 6, seed 1) and
/// role lookup with the fixture teams.json. Golden from the Go implementation in
/// testdata/local (not in git).
#[test]
fn golden_leonberg() {
    let (Some(run), Some(go)) = (hb_testutil::fixture_run(), hb_testutil::golden(env!("CARGO_MANIFEST_DIR"), "local/leonberg_teams.json")) else {
        eprintln!("fixture or golden missing, skipped");
        return;
    };
    let rust = golden_dump(&run);
    hb_testutil::assert_matches_go("teams", &go, &rust);
}

#[derive(serde::Serialize)]
struct GOut {
    n: usize,
    centers: Vec<Vec<f64>>,
    saved: String,
    role_counts: BTreeMap<String, i64>,
    vote: (String, f64),
}

fn golden_dump(run: &Path) -> String {
    let f = fs::File::open(run.join("detections.csv")).unwrap();
    let recs = hb_gocompat::csv::Reader::new(std::io::BufReader::new(f)).read_all().unwrap();
    let col: HashMap<&str, usize> = recs[0].iter().enumerate().map(|(i, h)| (h.as_str(), i)).collect();
    let num = |r: &Vec<String>, k: &str| r[col[k]].parse::<f64>().unwrap();
    let mut all = Vec::new();
    let mut fs_ = Vec::new();
    for (i, r) in recs[1..].iter().enumerate() {
        let feat = make_feature(
            [num(r, "torso_l"), num(r, "torso_a"), num(r, "torso_b")],
            [num(r, "shorts_l"), num(r, "shorts_a"), num(r, "shorts_b")],
        );
        all.push(feat);
        if i % 3 == 0 && num(r, "score") >= 0.5 {
            fs_.push(feat);
        }
    }
    let centers = kmeans(&fs_, 6, 1);
    let m = Model { format_version: 1, centers: centers.clone(), roles: vec![String::new(); 6], ..Default::default() };
    let saved = String::from_utf8(hb_gocompat::json_marshal_indent(&m, " ").unwrap()).unwrap();
    let fixture = load(run.join("teams.json")).unwrap().unwrap();
    let mut role_counts = BTreeMap::new();
    let mut roles = Vec::new();
    let mut w = Vec::new();
    for (i, f) in all.iter().enumerate() {
        let r = fixture.role(f).to_string();
        *role_counts.entry(r.clone()).or_insert(0) += 1;
        if i < 5000 {
            roles.push(r);
            w.push(num(&recs[i + 1], "score"));
        }
    }
    let out = GOut { n: fs_.len(), centers, saved, role_counts, vote: vote(&roles, &w) };
    String::from_utf8(hb_gocompat::json_marshal_indent(&out, " ").unwrap()).unwrap()
}

fn model(centers: &[[f64; 5]], roles: &[&str], group_of: Option<Vec<usize>>) -> Model {
    Model {
        centers: centers.iter().map(|c| c.to_vec()).collect(),
        roles: roles.iter().map(|r| r.to_string()).collect(),
        group_of,
        ..Default::default()
    }
}

#[test]
fn group_of_and_assign() {
    let m = model(&[[0.0; 5], [10.0, 0.0, 0.0, 0.0, 0.0], [100.0, 0.0, 0.0, 0.0, 0.0]], &[], Some(vec![0, 0, 1]));
    assert!(m.groups() == 2 && m.group(1) == 0, "groups = {}, group(1) = {}", m.groups(), m.group(1));
    let (g, edge) = m.assign(&[9.0, 0.0, 0.0, 0.0, 0.0]);
    assert!(g == 0 && edge <= 0.05, "near centre 1: group {g} edge {edge:.2}");
    let (g, edge) = m.assign(&[54.0, 0.0, 0.0, 0.0, 0.0]);
    assert!(g == 0 && edge >= 0.9, "between the groups: group {g} edge {edge:.2}");
    let t = tempfile::tempdir().unwrap();
    let path = t.path().join("teams.json");
    let mut bad = m.clone();
    bad.roles = vec![String::new(); 3];
    bad.group_of = Some(vec![0, 1]);
    bad.save(&path).unwrap();
    assert!(load(&path).is_err(), "group_of of the wrong length must be refused");
    bad.group_of = None;
    bad.roles.pop();
    bad.save(&path).unwrap();
    assert!(load(&path).is_err(), "roles of the wrong length must be refused");
}

#[test]
fn later_centre_wins_tie() {
    let m = model(
        &[[0.0; 5], [5.0, 0.0, 0.0, 0.0, 0.0], [5.0, 0.0, 0.0, 0.0, 0.0]],
        &["", "", ""],
        Some(vec![0, 1, 2]),
    );
    assert_eq!(m.assign(&[5.0, 0.0, 0.0, 0.0, 0.0]).0, 2, "identical centres: the later one");
    assert_eq!(m.cluster(&[5.0, 0.0, 0.0, 0.0, 0.0]), 2);
}

fn unit(i: usize) -> Vec<f32> {
    let mut v = vec![0f32; hb_detections::EMBEDDING_DIM];
    v[i] = 1.0;
    v
}

/// look of person i of a role with look axis a: mostly along a, a little of its own (unit
/// length).
fn look(a: usize, i: usize) -> Vec<f32> {
    let mut v = unit(a);
    v[40 + i] = 0.3;
    let n = (1.0f64 + 0.09).sqrt() as f32;
    v[a] /= n;
    v[40 + i] /= n;
    v
}

/// exemplars: n per centre, the people of centre c look alike (axis 10*c).
fn with_exemplars(m: &mut Model, n: usize) {
    for c in 0..m.centers.len() {
        for i in 0..n {
            m.appearance.push(Exemplar {
                center: c as i64,
                emb: hb_detections::encode_embedding(&look(10 * c, i)),
                hand: false,
            });
        }
    }
}

/// A referee in almost the guest colour: the look decides; a clear colour stays.
#[test]
fn classifier_look_decides_between_close_colours() {
    let mut m = model(
        &[[20.0, 0.0, -10.0, 0.0, 0.0], [16.0, 0.0, -4.0, 0.0, 0.0], [80.0, 40.0, 40.0, 0.0, 0.0]],
        &[GUEST, REFEREE, HOME],
        None,
    );
    with_exemplars(&mut m, 4);
    let c = m.new_classifier().expect("no classifier");
    let guest_colour = [18.5, 0.0, -7.5, 0.0, 0.0]; // nearest: guest, referee close
    assert_eq!(c.role(&guest_colour, Some(&look(10, 9))), REFEREE, "guest colour, referee look");
    assert_eq!(c.role(&guest_colour, Some(&look(0, 9))), GUEST, "guest colour, guest look");
    assert_eq!(c.role(&[78.0, 38.0, 40.0, 0.0, 0.0], Some(&look(10, 9))), HOME, "clear home colour must stay");
    assert_eq!(c.role(&guest_colour, None), GUEST, "no embedding");
}

/// People moved by hand to "verwerfen" (a centre of their own in the guest colour) must not
/// take the guest players of that colour with them: those look like the guest players.
#[test]
fn classifier_single_moved_person_pulls_no_look_alikes() {
    let mut m = model(
        &[[20.0, 0.0, -10.0, 0.0, 0.0], [80.0, 40.0, 40.0, 0.0, 0.0], [21.0, 0.0, -9.0, 0.0, 0.0]],
        &[GUEST, HOME, OTHER],
        None,
    );
    with_exemplars(&mut m, 4);
    m.appearance.truncate(8);
    for i in 0..3 {
        // people moved by hand to "verwerfen", all in the guest colour
        m.appearance.push(Exemplar { center: 2, emb: hb_detections::encode_embedding(&look(20, i)), hand: true });
    }
    let c = m.new_classifier().unwrap();
    let f = [21.0, 0.0, -9.0, 0.0, 0.0]; // exactly the moved person's colour
    assert_eq!(m.role(&f), OTHER, "by colour alone the moved centre wins");
    assert_eq!(c.role(&f, Some(&look(0, 9))), GUEST, "guest look in the moved person's colour");
    assert_eq!(c.role(&f, Some(&look(20, 9))), OTHER, "the moved person's look");
}

/// Without a role for every centre, or with exemplars of a single role, the colour decides.
#[test]
fn classifier_needs_roles_and_exemplars() {
    let mut m = model(&[[20.0, 0.0, -10.0, 0.0, 0.0], [80.0, 40.0, 40.0, 0.0, 0.0]], &[GUEST, ""], None);
    with_exemplars(&mut m, 4);
    assert!(m.new_classifier().is_none(), "incomplete roles");
    m.roles[1] = HOME.into();
    m.appearance.truncate(4);
    assert!(m.new_classifier().is_none(), "exemplars of one role only");
}

/// near: a unit vector mostly along axis a with a little noise from seed.
fn near(a: usize, seed: usize) -> Vec<f32> {
    let mut v = vec![0f32; 64];
    v[a] = 1.0;
    v[30 + seed % 30] += 0.2;
    v
}

/// Card exemplars that look like another role are dropped; hand-moved ones stay.
#[test]
fn clean_exemplars_drops_look_alikes_of_other_roles() {
    use crate::appearance::{ExemplarData, clean_exemplars};
    let ex = |role: &str, emb: Vec<f32>, hand: bool| ExemplarData { role: role.into(), emb, hand, f: [0.0; 5] };
    let mut v = Vec::new();
    for i in 0..10 {
        v.push(ex(GUEST, near(1, i), false));
        v.push(ex(HOME, near(20, i), false));
    }
    v.push(ex(HOME, near(1, 50), false)); // a guest player on the home card
    v.push(ex(OTHER, near(1, 51), false)); // a guest player discarded with his colour
    v.push(ex(REFEREE, near(1, 52), true)); // moved by hand: the user knows
    let mut got: HashMap<String, usize> = HashMap::new();
    for e in clean_exemplars(v) {
        *got.entry(e.role).or_default() += 1;
    }
    let g = |r: &str| got.get(r).copied().unwrap_or(0);
    assert!(
        g(HOME) == 10 && g(GUEST) == 10 && g(OTHER) == 0 && g(REFEREE) == 1,
        "kept per role {got:?}, want home 10, guest 10, verwerfen 0, schiri 1"
    );
}

/// Groups like a video with yellow and black field teams (each split in two), an orange
/// goalkeeper at the black team's goal, a grey one at the yellow team's goal, a blue referee.
fn two_split_teams() -> Vec<GroupStats> {
    let (yellow, black) = ([180.0, 119.0, 184.0], [50.0, 128.0, 131.0]);
    let g = |n, share, per_frame, on_court, goal_share, torso| GroupStats {
        n,
        share,
        per_frame,
        on_court,
        goal_share,
        torso,
        ..Default::default()
    };
    let mut gs = vec![
        g(170, 0.17, 3.0, 0.95, 0.1, yellow),
        g(170, 0.17, 2.0, 0.95, 0.04, black),
        g(250, 0.25, 3.3, 0.95, 0.03, [90.0, 128.0, 135.0]),
        g(150, 0.15, 2.0, 0.95, 0.07, [178.0, 119.0, 181.0]),
        g(40, 0.04, 0.5, 0.9, 0.75, [144.0, 140.0, 170.0]),
        g(100, 0.10, 1.3, 0.9, 0.38, [152.0, 128.0, 132.0]),
        g(50, 0.05, 0.8, 0.9, 0.0, [138.0, 128.0, 108.0]),
        g(5, 0.005, 0.01, 0.2, 0.0, [200.0, 160.0, 100.0]),
    ];
    let n = gs.len();
    let mut set = |g: usize, yellow_d: f64, black_d: f64| {
        gs[g].goal_dist_sum = vec![0.0; n];
        gs[g].goal_dist_n = vec![0.0; n];
        for h in [0, 3] {
            gs[g].goal_dist_sum[h] = yellow_d * 10.0;
            gs[g].goal_dist_n[h] = 10.0;
        }
        for h in [1, 2] {
            gs[g].goal_dist_sum[h] = black_d * 10.0;
            gs[g].goal_dist_n[h] = 10.0;
        }
    };
    set(4, 14.0, 11.0); // orange: black team nearer
    set(5, 10.0, 13.0); // grey: yellow team nearer
    gs
}

fn roles_of(s: &[Suggestion]) -> Vec<String> {
    s.iter().map(|x| x.role.clone()).collect()
}

#[test]
fn propose_with_known_team() {
    let known = [KnownTeam { name: "A".into(), torso: [182.0, 120.0, 180.0], from: "spiel-1".into() }];
    let (s, from) = propose(&two_split_teams(), "A", "B", &known);
    let want = "heim gast gast heim tw_gast tw_heim schiri verwerfen";
    let got = roles_of(&s).join(" ");
    assert!(got == want && from == "spiel-1", "roles = {got} (from {from:?}), want {want}");
    assert!(s[0].sure && s[4].sure, "known home team and clear goalkeeper should be sure: {s:?}");
}

#[test]
fn propose_unknown_side_is_unsure() {
    let (s, from) = propose(&two_split_teams(), "A", "B", &[]);
    let r = roles_of(&s);
    assert!(from.is_empty() && !s[0].sure && !s[1].sure, "home/guest without history must be unsure: {s:?}");
    // goalkeepers follow their team, whichever side it got
    let gk_of = |t: &str| if t == HOME { GK_HOME } else { GK_GUEST };
    assert!(r[4] == gk_of(&r[1]) && r[5] == gk_of(&r[0]) && r[0] != r[1], "roles = {r:?}");
}

#[test]
fn color_names() {
    for (lab, want) in [
        ([180.0, 119.0, 184.0], "gelb"),
        ([50.0, 128.0, 131.0], "schwarz"),
        ([144.0, 140.0, 170.0], "orange"),
        ([138.0, 128.0, 108.0], "blau"),
        ([240.0, 128.0, 128.0], "weiß"),
        ([120.0, 180.0, 150.0], "rot"),
    ] {
        assert_eq!(color_name(lab), want, "{lab:?}");
    }
    // Lab ↔ RGB round trip
    for c in [[200u8, 30, 40], [250, 220, 0], [10, 10, 10]] {
        let back = lab_to_rgb(rgb_to_lab(c));
        assert!((0..3).all(|i| (back[i] as i32 - c[i] as i32).abs() <= 1), "{c:?} → {back:?}");
    }
}

/// Groups that get lighter step by step (black, dark grey, grey: each step below
/// FAMILY_DIST, the ends far apart) are no single jersey colour.
#[test]
fn families_do_not_chain() {
    use crate::propose::{FAMILY_DIST, families, torso_dist};
    let gs: Vec<GroupStats> = (0..5)
        .map(|i| GroupStats { n: 100, torso: [30.0 + 35.0 * i as f64, 128.0, 128.0], ..Default::default() })
        .collect();
    let fams = families(&gs);
    for f in &fams {
        for &a in &f.members {
            for &b in &f.members {
                let d = torso_dist(gs[a].torso, gs[b].torso);
                assert!(d < FAMILY_DIST, "groups {a} and {b} (distance {d:.0}) in one family");
            }
        }
    }
    assert!(fams.len() >= 3, "{} families, want at least 3", fams.len());
    // the same colour still forms one family
    let same = [
        GroupStats { n: 10, torso: [200.0, 150.0, 180.0], ..Default::default() },
        GroupStats { n: 10, torso: [205.0, 152.0, 178.0], ..Default::default() },
    ];
    assert_eq!(families(&same).len(), 1, "same colour");
}
