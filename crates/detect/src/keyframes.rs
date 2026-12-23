//! People on the keyframes, for the colour groups right after the calibration. Port of
//! internal/detect/keyframes.go.

use std::collections::{BTreeSet, HashMap};
use std::path::Path;

use anyhow::{Context, Result};
use hb_detections::Person;
use hb_jersey::Rectangle;
use hb_usererr::user_err;

use crate::{CLASS_BALL, CLASS_PERSON, Config, Detector, ReID, colors, tiles};

/// Neighbours: times around each keyframe (s) used by keyframe_people.
pub const NEIGHBOURS: [f64; 4] = [-1.0, -0.5, 0.5, 1.0];

/// People found on the keyframes: the people, their looks (Re-ID embeddings, None without
/// the model) and the image file of each keyframe (other frames come from the video).
pub struct KeyframePeople {
    pub people: Vec<Person>,
    pub embs: Vec<Option<Vec<f32>>>,
    pub images: HashMap<i64, String>,
}

/// keyframe_people detects the people on the court in the keyframe images, with floor
/// position (the keyframes' calibrated camera) and jersey colours: enough to form the
/// colour groups right after the calibration, long before `hb detect` has run. Frames
/// shortly before and after each keyframe (NEIGHBOURS) add more people – goalkeepers and
/// referees are rare on the keyframes alone; the camera hardly turns within a second, so
/// the keyframe's camera still places them.
pub fn keyframe_people(run_dir: &str, video: &str, cfg: &Config) -> Result<KeyframePeople> {
    let cal = hb_geometry::read_calibration(&Path::new(run_dir).join("calibration.json"))?;
    let b = std::fs::read(Path::new(run_dir).join("keyframes.json"))
        .map_err(|_| user_err!("keyframes.json fehlt: zuerst Schlüsselbilder und Vermessung"))?;
    let kf: serde_json::Value = serde_json::from_slice(&b).context("keyframes.json")?;
    let kfs: Vec<(i64, f64, String)> = kf
        .get("keyframes")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .map(|k| {
                    (
                        k.get("frame").and_then(|v| v.as_i64()).unwrap_or(0),
                        k.get("time_s").and_then(|v| v.as_f64()).unwrap_or(0.0),
                        k.get("file").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    let mut det = Detector::new(&cfg.model, cfg.size, &cfg.backend)?;
    let min_score = [(CLASS_PERSON, cfg.person_score), (CLASS_BALL, 1.1)];
    let mut vr = if video.is_empty() { None } else { hb_vision::open_reader(video).ok() }; // else keyframes only
    // the look of every person (Re-ID), for the role by colour and look (Classifier)
    let mut reid = None;
    if !cfg.reid_model.is_empty() {
        match ReID::new(&cfg.reid_model, &cfg.backend) {
            Ok(r) => reid = Some(r),
            Err(e) => println!("Hinweis: {e:#} – Farbgruppen ohne Erscheinungsbild"),
        }
    }
    let mut out = KeyframePeople { people: Vec::new(), embs: Vec::new(), images: HashMap::new() };
    let mut add = |out: &mut KeyframePeople, frame: i64, t: f64, img: &hb_cv::MatU8, r: &hb_la::Mat3| -> Result<()> {
        let boxes = det.detect(img, &tiles(img.cols() as i64, img.rows() as i64, 0, cfg.tile_side), &min_score)?;
        let n0 = out.people.len();
        let mut rects = Vec::new();
        for bx in &boxes {
            if bx.class != CLASS_PERSON {
                continue;
            }
            let (xy, ok) = hb_camera::pixel_to_court(&cal.intr, cal.c, r, (bx.x1 + bx.x2) / 2.0, bx.y2, 0.0);
            if !ok || !hb_detections::on_court(xy[0], xy[1], hb_detections::OFF_COURT_MARGIN) {
                continue;
            }
            let (torso, shorts) = colors(img, bx);
            out.people.push(Person {
                frame,
                time_s: t,
                score: bx.score,
                x1: bx.x1,
                y1: bx.y1,
                x2: bx.x2,
                y2: bx.y2,
                x: xy[0],
                y: xy[1],
                edge: bx.y2 >= img.rows() as f64 - 3.0,
                torso,
                shorts,
            });
            rects.push(Rectangle::new(bx.x1 as i64, bx.y1 as i64, bx.x2 as i64, bx.y2 as i64));
        }
        match reid.as_mut() {
            Some(reid) => out.embs.extend(reid.embed(img, &rects)),
            None => out.embs.extend(std::iter::repeat_n(None, out.people.len() - n0)),
        }
        Ok(())
    };
    for (n, (frame, time_s, file)) in kfs.iter().enumerate() {
        println!("Schlüsselbilder {}/{}", n + 1, kfs.len());
        let Some(r) = cal.keyframe_rotations.get(frame) else { continue };
        let path = hb_gocompat::join_path(run_dir, file);
        let Ok(img) = hb_cv::imread(&path, hb_cv::ReadMode::Color) else { continue };
        if img.is_empty() {
            continue;
        }
        add(&mut out, *frame, *time_s, &img, r)?;
        out.images.insert(*frame, path);
        let Some(vr) = vr.as_mut() else { continue };
        for off in NEIGHBOURS {
            let Ok((t, img)) = vr.read_near(time_s + off) else {
                continue; // not readable: without it
            };
            // frame number only as a key (detections of this step are never matched to frames)
            add(&mut out, frame + (off * 30.0).round() as i64, t, &img, r)?;
        }
    }
    let frames: BTreeSet<i64> = out.people.iter().map(|p| p.frame).collect();
    println!(
        "Personen auf dem Feld: {} auf {} Bildern ({} Schlüsselbilder)",
        out.people.len(),
        frames.len(),
        out.images.len()
    );
    Ok(out)
}
