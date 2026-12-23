use super::*;
use hb_mathrand::Rand;
use std::collections::HashMap;

const YELLOW: [f64; 3] = [200.0, 120.0, 190.0];
const BLACK: [f64; 3] = [40.0, 128.0, 128.0];

type PathFn = Box<dyn Fn(f64) -> (f64, f64)>;

/// synth builds frames at 30 fps from player paths; hidden(i, t) suppresses a detection.
fn synth(
    n: i64,
    paths: &[PathFn],
    colors: &[[f64; 3]],
    hidden: Option<&dyn Fn(usize, f64) -> bool>,
    noise: f64,
) -> Vec<Frame> {
    let mut rng = Rand::new(1);
    let mut fr = Vec::new();
    for f in 0..n {
        let t = f as f64 / 30.0;
        let mut frame = Frame {
            frame: f,
            time_s: t,
            measured: true,
            obs: Vec::new(),
        };
        for (i, p) in paths.iter().enumerate() {
            if hidden.is_some_and(|h| h(i, t)) {
                continue;
            }
            let (x, y) = p(t);
            let x = x + rng.norm_float64() * noise;
            let y = y + rng.norm_float64() * noise;
            frame.obs.push(Obs {
                idx: i as i64,
                x,
                y,
                score: 0.9,
                sigma: 0.15,
                color: colors[i],
                ..Default::default()
            });
        }
        fr.push(frame);
    }
    fr
}

fn all_visible(_: i64, _: f64, _: f64) -> bool {
    true
}

/// owners returns, per track, the set of detection indices (players) it contains.
fn owners(tr: &[Track]) -> Vec<HashMap<i64, i64>> {
    tr.iter()
        .map(|t| {
            let mut m = HashMap::new();
            for p in &t.points {
                if p.obs_idx >= 0 {
                    *m.entry(p.obs_idx).or_insert(0) += 1;
                }
            }
            m
        })
        .collect()
}

fn get(m: &HashMap<i64, i64>, k: i64) -> i64 {
    m.get(&k).copied().unwrap_or(0)
}

#[test]
fn standing_player_stable() {
    let fr = synth(300, &[Box::new(|_| (3.0, 2.0))], &[YELLOW], None, 0.1);
    let tr = run(&fr, all_visible, default_config());
    assert_eq!(tr.len(), 1, "{} tracks, want 1", tr.len());
    for p in &tr[0].points {
        assert!(
            (p.x - 3.0).hypot(p.y - 2.0) <= 0.3,
            "frame {}: {:.2} {:.2} off by more than 0.3 m",
            p.frame,
            p.x,
            p.y
        );
    }
}

#[test]
fn short_occlusion_continues() {
    let fr = synth(
        180,
        &[Box::new(|t| (-5.0 + 2.0 * t, 0.0))],
        &[YELLOW],
        Some(&|_, t| t > 2.0 && t < 3.0),
        0.05,
    );
    let tr = run(&fr, all_visible, default_config());
    assert_eq!(
        tr.len(),
        1,
        "{} tracks after 1 s occlusion, want 1",
        tr.len()
    );
}

#[test]
fn leaves_view_is_gap() {
    let hidden = |_: usize, t: f64| t > 2.0 && t < 12.0;
    let vis = |f: i64, _: f64, _: f64| {
        let t = f as f64 / 30.0;
        !(t > 2.0 && t < 12.0)
    };
    let fr = synth(
        450,
        &[Box::new(|_| (0.0, 0.0))],
        &[YELLOW],
        Some(&hidden),
        0.05,
    );
    let tr = run(&fr, vis, default_config());
    assert_eq!(
        tr.len(),
        1,
        "{} tracks, want 1 (continued after the gap)",
        tr.len()
    );
    for p in &tr[0].points {
        assert!(
            !(p.time_s > 2.05 && p.time_s < 12.0),
            "point at {:.2} s inside the gap",
            p.time_s
        );
    }
}

#[test]
fn crossing_different_colours() {
    let fr = synth(
        120,
        &[
            Box::new(|t| (-4.0 + 2.0 * t, 0.3)),
            Box::new(|t| (4.0 - 2.0 * t, -0.3)),
        ],
        &[YELLOW, BLACK],
        None,
        0.1,
    );
    let tr = run(&fr, all_visible, default_config());
    for (i, m) in owners(&tr).iter().enumerate() {
        assert!(
            !(m.len() > 1 && get(m, 0) > 3 && get(m, 1) > 3),
            "track {} mixes both players: {m:?}",
            i + 1
        );
    }
}

#[test]
fn assign_cases() {
    let inf = f64::INFINITY;
    let res = assign(&[vec![1.0, 2.0, inf], vec![inf, 1.0, 5.0]]);
    assert!(res[0] == 0 && res[1] == 1, "assign = {res:?}");
    let res = assign(&[vec![inf], vec![2.0]]);
    assert!(res[0] == -1 && res[1] == 0, "assign = {res:?}");
}

#[test]
fn no_cross_team_swap() {
    // Two players of different teams cross closely; colours alone are similar.
    let mut fr = synth(
        120,
        &[
            Box::new(|t| (-4.0 + 2.0 * t, 0.1)),
            Box::new(|t| (4.0 - 2.0 * t, -0.1)),
        ],
        &[YELLOW, YELLOW],
        None,
        0.15,
    );
    for f in fr.iter_mut() {
        for o in f.obs.iter_mut() {
            o.group = ["heim", "gast"][o.idx as usize].into();
        }
    }
    let tr = run(&fr, all_visible, default_config());
    for (i, m) in owners(&tr).iter().enumerate() {
        assert!(
            !(get(m, 0) > 3 && get(m, 1) > 3),
            "track {} mixes both teams: {m:?}",
            i + 1
        );
    }
}

#[test]
fn robust_smooth_ignores_outliers() {
    let pts: Vec<Point> = (0..90)
        .map(|f| {
            let x = if f == 40 || f == 41 { 5.0 } else { 2.0 }; // hidden feet: foot point 3 m off
            Point {
                frame: f,
                time_s: f as f64 / 30.0,
                x,
                y: 1.0,
                status: MEASURED,
                obs_idx: 0,
            }
        })
        .collect();
    let sm = robust_smooth(&pts, 0.3, 0.8, 0.25, 0.5);
    for (i, p) in sm.iter().enumerate() {
        assert!(
            (p[0] - 2.0).abs() <= 0.05,
            "frame {i} smoothed x = {:.2}, want 2 (outlier ignored)",
            p[0]
        );
    }
}

/// unit returns a unit vector along axis i (toy embedding).
fn unit(i: usize) -> Vec<f32> {
    let mut v = vec![0.0f32; 8];
    v[i] = 1.0;
    v
}

#[test]
fn embeddings_prevent_swap_when_players_turn() {
    // Two players in the same shirt run towards each other, meet and turn back: the
    // motion model would follow each one onward (swap); the embeddings keep them apart.
    let a: PathFn = Box::new(|t| {
        if t < 1.0 {
            (-2.0 + 2.0 * t, 0.1)
        } else {
            (0.0 - 2.0 * (t - 1.0), 0.1)
        }
    });
    let b: PathFn = Box::new(|t| {
        if t < 1.0 {
            (2.0 - 2.0 * t, -0.1)
        } else {
            (0.0 + 2.0 * (t - 1.0), -0.1)
        }
    });
    let mut fr = synth(60, &[a, b], &[YELLOW, YELLOW], None, 0.05);
    for f in fr.iter_mut() {
        for o in f.obs.iter_mut() {
            o.emb = Some(unit(o.idx as usize));
        }
    }
    let tr = run(&fr, all_visible, default_config());
    for (i, m) in owners(&tr).iter().enumerate() {
        assert!(
            !(get(m, 0) > 3 && get(m, 1) > 3),
            "track {} mixes both players: {m:?}",
            i + 1
        );
    }
}

/// Synthetic golden: the frames of the Go test scenes run through the Go tracker
/// (dumped by a throwaway Go test into testdata/mot_synth.json, numbers only).
#[test]
fn golden_synthetic() {
    let Some(go) = hb_testutil::golden(env!("CARGO_MANIFEST_DIR"), "mot_synth.json") else {
        eprintln!("golden missing, skipped");
        return;
    };
    let a: PathFn = Box::new(|t| (-4.0 + 2.0 * t, 0.1));
    let b: PathFn = Box::new(|t| (4.0 - 2.0 * t, -0.1));
    let mut fr = synth(120, &[a, b], &[YELLOW, BLACK], None, 0.15);
    for f in fr.iter_mut() {
        for o in f.obs.iter_mut() {
            o.emb = Some(unit(o.idx as usize + 2 * (f.frame as usize % 2)));
            o.score = if (f.frame + o.idx) % 7 == 0 { 0.3 } else { 0.9 };
        }
    }
    let tr = run(&fr, all_visible, default_config());
    let rust = dump_tracks(&tr);
    hb_testutil::assert_matches_go("mot synthetic", &go, &rust);
}

#[derive(serde::Serialize)]
struct GTrack {
    id: i64,
    points: Vec<(i64, f64, f64, f64, &'static str, i64)>,
    smooth: Vec<[f64; 2]>,
    robust: Vec<[f64; 2]>,
}

fn dump_tracks(tr: &[Track]) -> String {
    let g: Vec<GTrack> = tr
        .iter()
        .map(|t| GTrack {
            id: t.id,
            points: t
                .points
                .iter()
                .map(|p| (p.frame, p.time_s, p.x, p.y, p.status, p.obs_idx))
                .collect(),
            smooth: smooth(&t.points, 0.2, 0.5),
            robust: robust_smooth(&t.points, 0.3, 0.8, 0.25, 0.5),
        })
        .collect();
    String::from_utf8(hb_gocompat::json_marshal_indent(&g, " ").unwrap()).unwrap()
}

/// Golden cross-check on the Leonberg detections: the first 1500 frames of
/// detections.csv (floor x/y, score, torso colour, group from the fixture teams.json via
/// the nearest centre, "verwerfen" dropped, sigma 0.15, everything visible). Golden in
/// testdata/local (not in git).
#[test]
fn golden_leonberg() {
    let (Some(run_dir), Some(go)) = (
        hb_testutil::fixture_run(),
        hb_testutil::golden(env!("CARGO_MANIFEST_DIR"), "local/leonberg_mot.json"),
    ) else {
        eprintln!("fixture or golden missing, skipped");
        return;
    };
    let frames = leonberg_frames(&run_dir);
    let tr = run(&frames, all_visible, default_config());
    let rust = dump_tracks(&tr);
    hb_testutil::assert_matches_go("mot leonberg", &go, &rust);
}

fn leonberg_frames(run_dir: &std::path::Path) -> Vec<Frame> {
    let teams: serde_json::Value =
        serde_json::from_slice(&std::fs::read(run_dir.join("teams.json")).unwrap()).unwrap();
    let centers: Vec<Vec<f64>> = serde_json::from_value(teams["centers"].clone()).unwrap();
    let roles: Vec<String> = serde_json::from_value(teams["roles"].clone()).unwrap();
    let f = std::fs::File::open(run_dir.join("detections.csv")).unwrap();
    let mut r = hb_gocompat::csv::Reader::new(std::io::BufReader::new(f));
    let header = r.read().unwrap().unwrap();
    let col: HashMap<String, usize> = header
        .iter()
        .enumerate()
        .map(|(i, h)| (h.clone(), i))
        .collect();
    let mut frames: Vec<Frame> = Vec::new();
    let mut idx = 0i64;
    while let Some(row) = r.read().unwrap() {
        let num = |k: &str| row[col[k]].parse::<f64>().unwrap();
        let frame: i64 = row[col["frame"]].parse().unwrap();
        if frame > 1500 {
            break;
        }
        let i = idx;
        idx += 1;
        let torso = [num("torso_l"), num("torso_a"), num("torso_b")];
        let feat = [
            torso[0] * 0.5,
            torso[1],
            torso[2],
            num("shorts_a") * 0.5,
            num("shorts_b") * 0.5,
        ];
        let (mut best, mut bd) = (0usize, f64::INFINITY);
        for (ci, c) in centers.iter().enumerate() {
            let mut d = 0.0;
            for j in 0..5 {
                d += (feat[j] - c[j]) * (feat[j] - c[j]);
            }
            if d < bd {
                best = ci;
                bd = d;
            }
        }
        let role = roles[best].clone();
        if role == "verwerfen" {
            continue;
        }
        if frames.last().is_none_or(|f| f.frame != frame) {
            frames.push(Frame {
                frame,
                time_s: num("time_s"),
                measured: true,
                obs: Vec::new(),
            });
        }
        frames.last_mut().unwrap().obs.push(Obs {
            idx: i,
            x: num("x"),
            y: num("y"),
            score: num("score"),
            sigma: 0.15,
            color: torso,
            group: role,
            emb: None,
        });
    }
    frames
}
