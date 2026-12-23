//! Camera segments of a game from several video parts (change video-parts, D3): a part
//! whose frames are found again in the frames of the parts before (rotation only, the same
//! camera centre) continues their segment; otherwise the camera was moved and a new segment
//! with keyframes, panorama and field points of its own begins in `cam<k>/`.

use anyhow::Result;
use hb_camera::Intrinsics;
use hb_registration::{RansacOptions, estimate_rotation};
use hb_rundir::{Parts, Segment, Segments};
use hb_vision::Features;

use crate::{Config, Init};

/// Frames of a part compared with the parts before.
pub const PROBES: usize = 5;
/// Probe frames that must be found again for the same segment.
pub const MIN_FOUND: usize = 3;
/// Frames of each part of a segment the probes are compared with.
pub const REFS_PER_PART: usize = 40;
/// Reprojection threshold (px) of the rotation test: the lens is not known yet.
pub const THRESH_PX: f64 = 4.0;

/// The times (s) of part i at the middles of n equal pieces.
fn sample(parts: &Parts, i: usize, n: usize) -> Vec<f64> {
    let (t0, len) = (parts.start_s(i), parts.parts[i].duration_s);
    (0..n).map(|j| t0 + (j as f64 + 0.5) / n as f64 * len).collect()
}

/// Features of the frames near the times: any frame close by will do for the comparison, and
/// seeking by frame number is not exact in a video with a variable frame rate.
fn features(r: &mut hb_vision::Reader, times: &[f64]) -> Result<Vec<Features>> {
    let mut out = Vec::with_capacity(times.len());
    for &t in times {
        let (_, img) = r.read_near(t)?;
        out.push(hb_vision::sift_features(&hb_vision::to_gray(&img), 2000));
    }
    Ok(out)
}

/// SIFT matches of two frames explained by a rotation (one camera centre).
pub fn rotation_inliers(a: &Features, b: &Features, intr: &Intrinsics, cfg: &Config) -> usize {
    rotation_fit(a, b, intr, cfg).0
}

/// SIFT matches of two frames explained by a rotation, and all matches.
pub fn rotation_fit(a: &Features, b: &Features, intr: &Intrinsics, cfg: &Config) -> (usize, usize) {
    let (pa, pb) = hb_vision::match_sift(a, b, 0.75);
    let n = pa.len();
    let est = estimate_rotation(
        intr,
        &pa,
        intr,
        &pb,
        THRESH_PX,
        RansacOptions { min_inliers: cfg.min_pair_inliers, ..Default::default() },
    );
    (est.map_or(0, |e| e.n_inliers), n)
}

/// Splits the parts into camera segments: each part after the first is compared with the
/// segment so far (PROBES frames against REFS_PER_PART frames of each of its parts). A part in
/// `forced` (from 1, `hb split-camera`) begins a new segment without comparing.
pub fn detect(video: &str, parts: &Parts, intr: &Intrinsics, cfg: &Config, forced: &[usize]) -> Result<Vec<Segment>> {
    let mut r = hb_vision::open_reader(video)?;
    let seg = |cam: usize, i: usize| Segment {
        cam,
        parts: vec![i + 1],
        first_frame: parts.first_frame(i),
        end_frame: parts.first_frame(i) + parts.parts[i].frames,
        start_s: parts.start_s(i),
        end_s: parts.start_s(i) + parts.parts[i].duration_s,
    };
    let mut out = vec![seg(0, 0)];
    let mut refs = features(&mut r, &sample(parts, 0, REFS_PER_PART))?;
    for i in 1..parts.parts.len() {
        if forced.contains(&(i + 1)) {
            let cam = out.len();
            logf!("Teil {}: neuer Kamera-Abschnitt (cam{}), von Hand festgelegt", i + 1, cam);
            out.push(seg(cam, i));
            refs = features(&mut r, &sample(parts, i, REFS_PER_PART))?;
            continue;
        }
        let probes = features(&mut r, &sample(parts, i, PROBES))?;
        let best: Vec<usize> =
            probes.iter().map(|p| refs.iter().map(|f| rotation_inliers(f, p, intr, cfg)).max().unwrap_or(0)).collect();
        if std::env::var_os("HB_SEGMENTS_DEBUG").is_some() {
            let fits: Vec<(usize, usize)> = probes
                .iter()
                .map(|p| refs.iter().map(|f| rotation_fit(f, p, intr, cfg)).max_by_key(|x| x.0).unwrap_or((0, 0)))
                .collect();
            logf!("  Teil {}: beste (Inlier, Treffer) je Probebild {:?}", i + 1, fits);
        }
        let found = best.iter().filter(|&&n| n >= cfg.min_pair_inliers).count();
        let own = features(&mut r, &sample(parts, i, REFS_PER_PART))?;
        if found >= MIN_FOUND {
            logf!("Teil {}: {} von {} Probebildern im Kamera-Abschnitt wiedergefunden, gleiche Kamera", i + 1, found, PROBES);
            let s = out.last_mut().expect("segment");
            s.parts.push(i + 1);
            s.end_frame = parts.first_frame(i) + parts.parts[i].frames;
            s.end_s = parts.start_s(i) + parts.parts[i].duration_s;
            refs.extend(own);
        } else {
            let cam = out.len();
            logf!(
                "Teil {}: nur {} von {} Probebildern wiedergefunden, Kamera umgestellt: neuer Kamera-Abschnitt (cam{})",
                i + 1,
                found,
                PROBES,
                cam
            );
            out.push(seg(cam, i));
            refs = own;
        }
    }
    Ok(out)
}

/// `hb keyframes` for a game from several parts: the segments, then the keyframes of segment 0
/// in the run and those of every further segment in its run `cam<k>/`.
pub fn run(
    video: &str,
    run_dir: &str,
    start_s: Option<f64>,
    end_s: Option<f64>,
    cfg: &Config,
    given: Option<&Init>,
) -> Result<()> {
    let parts = Parts::load(video)?;
    let info = hb_vision::probe(video)?;
    let intr0 = given.map(|g| g.intr).unwrap_or_else(|| Intrinsics::from_fov(info.width, info.height, cfg.hfov_deg));
    let forced = hb_rundir::camera_splits(run_dir)?;
    let segs = if parts.parts.len() > 1 { detect(video, &parts, &intr0, cfg, &forced)? } else { Vec::new() };
    if segs.len() <= 1 {
        Segments::default().save(run_dir)?;
        return crate::run_one(video, run_dir, start_s, end_s, end_s, cfg, given);
    }
    let first_end = segs[1].start_s;
    let track_end = Some(end_s.map_or(first_end, |e| e.min(first_end)));
    crate::run_one(video, run_dir, start_s, end_s, track_end, cfg, given)?;
    // the lens of segment 0 as the start values of the others (usually the same camera)
    let kf = std::path::Path::new(run_dir).join("keyframes.json");
    let init = crate::load_init(&kf.to_string_lossy())?;
    let sub_cfg = Config { segments: false, ..*cfg };
    for s in &segs[1..] {
        let dir = hb_rundir::cam_dir(run_dir, s.cam);
        std::fs::create_dir_all(&dir)?;
        let sub_video = if s.parts.len() == 1 {
            parts.parts[s.parts[0] - 1].path.clone()
        } else {
            let sub = Parts { parts: s.parts.iter().map(|&n| parts.parts[n - 1].clone()).collect() };
            let p = dir.join(hb_rundir::PARTS_FILE);
            sub.save(&p)?;
            p.to_string_lossy().into_owned()
        };
        for f in ["match.json", "events.csv"] {
            let src = std::path::Path::new(run_dir).join(f);
            if src.exists() {
                std::fs::copy(&src, dir.join(f))?;
            }
        }
        logf!("Kamera-Abschnitt {} (Teil {:?}): Schlüsselbilder in {}", s.cam, s.parts, dir.display());
        crate::run_one(&sub_video, &dir.to_string_lossy(), None, None, None, &sub_cfg, Some(&init))?;
    }
    Segments { segments: segs }.save(run_dir)
}

#[cfg(test)]
mod tests {
    use hb_rundir::{Part, Parts};

    /// Probe times lie inside their part, also when frames and time do not fit a constant
    /// frame rate (variable frame rate).
    #[test]
    fn sample_times_lie_in_the_part() {
        let part = |frames, duration_s| Part { path: String::new(), frames, duration_s };
        let parts = Parts { parts: vec![part(36022, 1218.825289), part(36191, 1224.521722)] };
        let t = super::sample(&parts, 1, 5);
        assert_eq!(t.len(), 5);
        assert!(t.iter().all(|&x| x > 1218.825289 && x < 1218.825289 + 1224.521722), "{t:?}");
        assert!((t[0] - (1218.825289 + 0.1 * 1224.521722)).abs() < 1e-9);
    }
}
