//! Builds synthetic scenes and run directories with known ground truth for tests (port of
//! the Python test fixtures). Port of internal/synth; the random sequences are identical to
//! Go's (math/rand/v2 PCG, see hb_gorand).

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::LazyLock;

use anyhow::{Result, bail};
use hb_bundle::{FeatureMatches, PointObservations};
use hb_camera::Intrinsics;
use hb_gorand::Rand;
use hb_la::{M3, Mat3, V2, V3, Vec2, Vec3};
use serde::Serialize;

/// The synthetic camera resembling the test setup.
pub fn intr() -> Intrinsics {
    Intrinsics { f: 900.0, cx: 640.0, cy: 360.0, k1: -0.12, k2: 0.03, width: 1280, height: 720 }
}

/// The camera centre: tribune at the near side line.
pub const TRUE_C: Vec3 = [1.5, -17.0, 6.0];

/// The rotation of a camera at C looking at target.
pub fn look_at(c: Vec3, target: Vec3, roll_deg: f64) -> Mat3 {
    let d = target.sub(c);
    let pan = d[0].atan2(d[1]) * 180.0 / std::f64::consts::PI;
    let tilt = d[2].atan2(d[0].hypot(d[1])) * 180.0 / std::f64::consts::PI;
    hb_camera::matrix_from_pan_tilt_roll(pan, tilt, roll_deg)
}

/// A deterministic generator.
pub fn rng(seed: u64) -> Rand {
    Rand::new_pcg(seed, 12345)
}

/// A synthetic keyframe set of a panning camera.
#[derive(Debug, Clone, Default)]
pub struct Scene {
    pub rs: Vec<Mat3>,
    pub matches: FeatureMatches,
    pub points: PointObservations,
    pub names: Vec<String>,
}

/// Renders keyframes of a panning camera with feature matches and catalogue clicks.
pub fn new_scene(
    intr: &Intrinsics,
    c: Vec3,
    n_kf: usize,
    seed: u64,
    feat_noise: f64,
    click_noise: f64,
    per_pair: usize,
) -> Scene {
    let mut rng = rng(seed);
    let mut sc = Scene::default();
    for i in 0..n_kf {
        let pan = -60.0 + 120.0 * i as f64 / (n_kf - 1) as f64;
        sc.rs.push(hb_camera::matrix_from_pan_tilt_roll(pan, -18.0 + 3.0 * (i as f64).sin(), 0.4));
    }
    // distant background directions (walls, banners, ceiling)
    const N: usize = 40000;
    let mut dirs = vec![[0.0; 3]; N];
    for d in dirs.iter_mut() {
        let p = (-110.0 + 220.0 * rng.float64()) * std::f64::consts::PI / 180.0;
        let t = (-55.0 + 90.0 * rng.float64()) * std::f64::consts::PI / 180.0;
        *d = [p.sin() * t.cos(), p.cos() * t.cos(), t.sin()];
    }
    let mr = intr.max_radius();
    let (w, h) = (intr.width as f64, intr.height as f64);
    let visible = |r: &Mat3| -> (Vec<Vec2>, Vec<bool>) {
        let mut uv = vec![[0.0; 2]; N];
        let mut ok = vec![false; N];
        for (i, d) in dirs.iter().enumerate() {
            let (p, o) = intr.ray_to_pixel_fast(r.mul_vec(*d), mr);
            uv[i] = p;
            ok[i] = o && p[0] > 5.0 && p[0] < w - 5.0 && p[1] > 5.0 && p[1] < h - 5.0;
        }
        (uv, ok)
    };
    let mut views = Vec::with_capacity(n_kf);
    let mut vis = Vec::with_capacity(n_kf);
    for k in 0..n_kf {
        let (u, o) = visible(&sc.rs[k]);
        views.push(u);
        vis.push(o);
    }
    let noise = |rng: &mut Rand, s: f64| -> Vec2 {
        let x = rng.norm_float64() * s;
        let y = rng.norm_float64() * s;
        [x, y]
    };
    for a in 0..n_kf {
        for b in a + 1..(a + 4).min(n_kf) {
            let mut idx: Vec<usize> = (0..N).filter(|&i| vis[a][i] && vis[b][i]).collect();
            if idx.len() < 20 {
                continue;
            }
            rng.shuffle_slice(&mut idx);
            for &i in &idx[..per_pair.min(idx.len())] {
                sc.matches.ka.push(a);
                sc.matches.kb.push(b);
                let na = noise(&mut rng, feat_noise);
                sc.matches.pa.push(views[a][i].add(na));
                let nb = noise(&mut rng, feat_noise);
                sc.matches.pb.push(views[b][i].add(nb));
            }
        }
    }
    for p in hb_court::CATALOG.iter() {
        let mut cands: Vec<(usize, Vec2)> = Vec::new();
        for k in 0..n_kf {
            let (uv, ok) = hb_camera::project(intr, c, &sc.rs[k], p.xyz);
            if ok && uv[0] > 20.0 && uv[0] < w - 20.0 && uv[1] > 20.0 && uv[1] < h - 20.0 {
                cands.push((k, uv));
            }
        }
        let perm = rng.perm(cands.len());
        for &i in &perm[..2.min(perm.len())] {
            let (k, uv) = cands[i];
            sc.points.k.push(k);
            sc.points.x.push(p.xyz);
            let n = noise(&mut rng, click_noise);
            sc.points.uv.push(uv.add(n));
            sc.names.push(p.name.clone());
        }
    }
    sc
}

/// new_scene with the fixture defaults.
pub fn default_scene(intr: &Intrinsics, c: Vec3, seed: u64) -> Scene {
    new_scene(intr, c, 20, seed, 0.3, 0.5, 150)
}

/// Displaces the control click of `name` by (dx, dy) metres on the floor.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Shift {
    pub name: String,
    pub dx: f64,
    pub dy: f64,
}

/// Options of make_run.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RunOptions {
    /// keep only the first n estimation point names (0 = all)
    pub n_points: usize,
    /// default 7m_links, 4m_rechts, ecke_rechts_fern
    pub controls: Option<Vec<String>>,
    pub shift: Option<Shift>,
    pub seed: u64,
}

/// Annotation as written to annotations.json.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Annotation {
    pub name: String,
    pub frame: i64,
    pub u: f64,
    pub v: f64,
    pub control: bool,
}

/// The rotation between the synthetic panorama frame and the court frame.
pub static PANO_OFFSET: LazyLock<Mat3> = LazyLock::new(|| hb_camera::matrix_from_rotvec([0.05, -0.14, 0.44]));

/// Writes run.json, keyframes.json, keyframe_matches.npz and annotations.json of a
/// synthetic scene. Returns the true rotations, the keyframe frame numbers and the
/// annotations.
pub fn make_run(dir: &Path, intr: &Intrinsics, c: Vec3, opt: &RunOptions) -> Result<(Vec<Mat3>, Vec<i64>, Vec<Annotation>)> {
    let controls: Vec<String> = opt
        .controls
        .clone()
        .unwrap_or_else(|| vec!["7m_links".into(), "4m_rechts".into(), "ecke_rechts_fern".into()]);
    let sc = default_scene(intr, c, opt.seed);
    let run = hb_rundir::create(
        dir,
        hb_rundir::VideoInfo {
            path: "synthetic.mp4".into(),
            width: intr.width,
            height: intr.height,
            frame_count: 1000,
            fps: 30.0,
            fps_nominal: 30.0,
            variable_frame_rate: false,
        },
        None,
        None,
    )?;
    let mut kf_intr = *intr;
    kf_intr.f = intr.f * 1.01; // panorama-quality intrinsics
    kf_intr.k1 = intr.k1 * 0.8;
    kf_intr.k2 = 0.0;
    let mut frames = vec![0i64; sc.rs.len()];
    let mut f = hb_kfdata::File { format_version: 1, intrinsics: kf_intr, ..Default::default() };
    for (i, r) in sc.rs.iter().enumerate() {
        frames[i] = 100 * (i as i64 + 1);
        // panorama frame differs from the court frame
        f.keyframes.push(hb_kfdata::Keyframe {
            index: i as i64,
            frame: frames[i],
            time_s: frames[i] as f64 / 30.0,
            file: format!("keyframes/x{i}.jpg"),
            quat_wxyz: hb_camera::quat_from_matrix(&r.mul(&PANO_OFFSET.t())),
            ..Default::default()
        });
    }
    hb_rundir::write_json(&run.keyframes_json(), &f)?;
    hb_kfdata::write_matches(&run.keyframe_matches().display().to_string(), &sc.matches)?;
    let is_control: HashSet<&str> = controls.iter().map(|s| s.as_str()).collect();
    let mut seen: HashSet<String> = HashSet::new();
    let mut rng = rng(opt.seed + 1);
    let mut ann = Vec::new();
    for i in 0..sc.points.k.len() {
        let (k, x, mut uv, name) = (sc.points.k[i], sc.points.x[i], sc.points.uv[i], &sc.names[i]);
        let ctrl = is_control.contains(name.as_str()) && !seen.contains(name);
        if ctrl {
            seen.insert(name.clone());
            if let Some(sh) = opt.shift.as_ref().filter(|s| &s.name == name) {
                let (p, _) = hb_camera::project(intr, c, &sc.rs[k], x.add([sh.dx, sh.dy, 0.0]));
                let nx = rng.norm_float64() * 0.3;
                let ny = rng.norm_float64() * 0.3;
                uv = p.add([nx, ny]);
            }
        } else if is_control.contains(name.as_str()) {
            continue; // control points are used only once and never for estimation
        }
        ann.push(Annotation { name: name.clone(), frame: frames[k], u: uv[0], v: uv[1], control: ctrl });
    }
    if opt.n_points > 0 {
        let mut kept = 0;
        let mut keep: HashMap<String, bool> = HashMap::new();
        for a in &ann {
            if !a.control && !keep.contains_key(&a.name) && kept < opt.n_points {
                kept += 1;
                keep.insert(a.name.clone(), true);
            }
        }
        ann.retain(|a| a.control || keep.contains_key(&a.name));
    }
    if seen.len() != controls.len() {
        bail!("synthetic run: not all control points visible");
    }
    #[derive(Serialize)]
    struct AnnFile<'a> {
        annotations: &'a [Annotation],
        format_version: i64,
    }
    // Go writes a map[string]any: keys sorted; a nil slice is null.
    if ann.is_empty() {
        #[derive(Serialize)]
        struct Empty {
            annotations: Option<Vec<Annotation>>,
            format_version: i64,
        }
        hb_rundir::write_json(&dir.join("annotations.json"), &Empty { annotations: None, format_version: 1 })?;
    } else {
        hb_rundir::write_json(&dir.join("annotations.json"), &AnnFile { annotations: &ann, format_version: 1 })?;
    }
    Ok((sc.rs, frames, ann))
}

/// Test helper.
pub fn must_mkdir(dir: &Path) {
    std::fs::create_dir_all(dir).expect("mkdir");
}
