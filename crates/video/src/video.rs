//! Video input (sequential, with seeking) and output (H.264). Port of
//! internal/vision/video.go.
//!
//! Timestamps are the presentation timestamps of the container (CAP_PROP_POS_MSEC),
//! relative to the first frame. They are not derived from frame number / fps because
//! real recordings drop frames (the test video loses 2 frames every ~4 s).

use std::collections::HashMap;
use std::path::Path;

use anyhow::Result;
use hb_cv::MatU8;
use hb_rundir::VideoInfo;
use hb_usererr::user_err;
use num_bigint::BigInt;
use num_rational::BigRational;
use num_traits::{Signed, ToPrimitive, Zero};

use crate::capture::{
    CAP_PROP_FPS, CAP_PROP_FRAME_COUNT, CAP_PROP_POS_FRAMES, CAP_PROP_POS_MSEC, Capture,
};
use crate::mp4;

/// ffprobe's (r_frame_rate, avg_frame_rate) of the first video stream as floats
/// (Go `ffprobeRates`). Read from the MP4/MOV container instead of running ffprobe.
pub fn container_rates(path: &Path) -> Option<(f64, f64)> {
    if hb_rundir::is_parts(&path.to_string_lossy()) {
        // a part list: the rates of its first part (all parts share the nominal rate)
        let first = hb_rundir::Parts::load(path).ok()?.parts.first()?.path.clone();
        return container_rates(Path::new(&first));
    }
    if let Some((r, a)) = mp4::rates(path) {
        if r.num != 0 && a.num != 0 {
            return Some((r.to_f64(), a.to_f64()));
        }
        return None;
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        crate::ffmpeg::ffprobe_rates(path)
    }
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    {
        None
    }
}

/// Probe opens the video once and reads its properties.
pub fn probe(path: &str) -> Result<VideoInfo> {
    if hb_rundir::is_parts(path) {
        return probe_part_list(path);
    }
    let regular = std::fs::metadata(path).map(|m| m.is_file()).unwrap_or(false);
    if !regular {
        return Err(user_err!("Videodatei nicht gefunden: {}", path));
    }
    let Some(mut c) = Capture::open(Path::new(path)) else {
        return Err(user_err!("Videodatei nicht lesbar: {}", path));
    };
    let mut img = MatU8::default();
    let read = c.read(&mut img);
    let mut fps = c.get(CAP_PROP_FPS);
    let n = c.get(CAP_PROP_FRAME_COUNT) as i64;
    drop(c);
    if !read || img.is_empty() {
        return Err(user_err!(
            "Videodatei nicht lesbar (kein Frame dekodierbar): {}",
            path
        ));
    }
    if fps == 0.0 {
        fps = 30.0;
    }
    let (mut nominal, mut vfr) = (fps, false);
    if let Some((r, avg)) = container_rates(Path::new(path)) {
        nominal = r;
        vfr = (nominal - avg).abs() / nominal > 1e-3;
    }
    let abs = std::path::absolute(path)?;
    let abs = std::fs::canonicalize(&abs).unwrap_or(abs);
    Ok(VideoInfo {
        path: hb_gocompat::clean_path(&abs.to_string_lossy()),
        width: img.cols() as i64,
        height: img.rows() as i64,
        frame_count: n,
        fps,
        fps_nominal: nominal,
        variable_frame_rate: vfr,
    })
}

/// Reads the video files of a game as parts (change video-parts): each must be readable and
/// have the size and nominal frame rate of the first. Frames are counted by reading each file
/// once as the part list reads it (about 2.5 s per minute of video): the sample table and the
/// decoder disagree by a frame for files whose first frames have odd times. The duration is
/// the time of the last frame plus one frame.
pub fn probe_parts(paths: &[String]) -> Result<hb_rundir::Parts> {
    let name = |p: &str| Path::new(p).file_name().map_or(p.to_string(), |n| n.to_string_lossy().into_owned());
    let mut out = hb_rundir::Parts::default();
    let mut first: Option<VideoInfo> = None;
    for (i, p) in paths.iter().enumerate() {
        let info = probe(p).map_err(|e| user_err!("Teil {} ({}): {:#}", i + 1, name(p), e))?;
        if let Some(f) = &first {
            if (info.width, info.height) != (f.width, f.height) {
                return Err(user_err!(
                    "Teil {} ({}) hat {}×{}, Teil 1 {}×{}",
                    i + 1,
                    name(p),
                    info.width,
                    info.height,
                    f.width,
                    f.height
                ));
            }
            if (info.fps_nominal - f.fps_nominal).abs() > 1e-3 * f.fps_nominal {
                return Err(user_err!(
                    "Teil {} ({}) hat {:.3} Bilder/s, Teil 1 {:.3}",
                    i + 1,
                    name(p),
                    info.fps_nominal,
                    f.fps_nominal
                ));
            }
        }
        let Some(mut c) = Capture::open(Path::new(&info.path)) else {
            return Err(user_err!("Teil {} ({}): Videodatei nicht lesbar", i + 1, name(p)));
        };
        let (mut frames, mut last) = (0i64, 0.0f64);
        while c.grab_frame() {
            frames += 1;
            last = last.max(c.get(CAP_PROP_POS_MSEC) / 1000.0);
        }
        if frames == 0 {
            return Err(user_err!("Teil {} ({}): kein Bild dekodierbar", i + 1, name(p)));
        }
        eprintln!("Teil {}: {} Bilder, {:.1} s", i + 1, frames, last);
        let duration_s = last + 1.0 / info.fps_nominal.max(1.0);
        out.parts.push(hb_rundir::Part { path: info.path.clone(), frames, duration_s });
        first.get_or_insert(info);
    }
    if out.parts.is_empty() {
        return Err(user_err!("keine Videodatei angegeben"));
    }
    Ok(out)
}

/// The properties of a part list: those of its first part, frames summed, the list's path.
fn probe_part_list(path: &str) -> Result<VideoInfo> {
    let parts = hb_rundir::Parts::load(path)?;
    if let Some((n, p)) = parts.missing() {
        return Err(user_err!("Video fehlt: Teil {} ({})", n, p));
    }
    let mut info = probe(&parts.parts[0].path)?;
    let abs = std::path::absolute(path)?;
    info.path = hb_gocompat::clean_path(&abs.to_string_lossy());
    info.frame_count = parts.frames();
    Ok(info)
}

/// Prints a warning for videos with a variable frame rate.
pub fn warn_vfr(info: &VideoInfo) {
    if info.variable_frame_rate {
        eprintln!(
            "Warnung: variable Bildrate (nominal {:.3} FPS, im Mittel {:.3} FPS). \
             Zeitstempel werden aus dem Container gelesen, nicht aus Frame-Nummer/FPS berechnet.",
            info.fps_nominal, info.fps
        );
    }
}

/// Reader reads frames with their original frame numbers and timestamps.
pub struct Reader {
    path: String,
    cap: Capture,
    /// frame -> presentation time, for exact seeking (optional)
    times: HashMap<i64, f64>,
}

impl Reader {
    /// First frames of the video parts after the first (change video-parts); empty for a
    /// single video.
    pub fn part_boundaries(&self) -> Vec<i64> {
        if !hb_rundir::is_parts(&self.path) {
            return Vec::new();
        }
        hb_rundir::Parts::load(&self.path).map(|p| p.boundaries()).unwrap_or_default()
    }

    /// Opens a video for reading.
    pub fn open(path: &str) -> Result<Reader> {
        match Capture::open(Path::new(path)) {
            Some(cap) => Ok(Reader { path: path.to_string(), cap, times: HashMap::new() }),
            None => Err(user_err!("Videodatei nicht lesbar: {}", path)),
        }
    }

    /// The underlying capture.
    pub fn capture(&mut self) -> &mut Capture {
        &mut self.cap
    }

    /// LoadFrameTimes reads frame times from a poses.csv (columns frame, time_s). With
    /// them, read_at seeks by time: the AVFoundation backend positions frames by time ×
    /// mean frame rate, which is off by up to ~100 frames in videos with dropped frames.
    pub fn load_frame_times(&mut self, poses_csv: &str) -> Result<()> {
        self.times = read_frame_times(poses_csv)?.into_iter().collect();
        Ok(())
    }

    /// Calls `f` with (frame number, time in s, BGR image) for the frames with
    /// start <= t < end (None = open). Frames are read sequentially from the beginning so
    /// that frame numbers are exact; frames outside the range or between `step` are only
    /// grabbed, not decoded. The image is reused after `f` returns: clone it to keep it.
    /// An error returned by `f` stops the iteration and is returned.
    pub fn frames<F>(&mut self, start_s: Option<f64>, end_s: Option<f64>, step: i64, mut f: F) -> Result<()>
    where
        F: FnMut(i64, f64, &MatU8) -> Result<()>,
    {
        let step = step.max(1);
        let mut img = MatU8::default();
        let (mut idx, mut first) = (-1i64, -1i64);
        let total = match self.times.len() {
            0 => self.cap.get(CAP_PROP_FRAME_COUNT) as i64,
            n => n as i64,
        };
        while self.cap.grab() {
            idx += 1;
            let t = self.cap.get(CAP_PROP_POS_MSEC) / 1000.0;
            if let Some(s) = start_s {
                if t < s - 1e-6 {
                    continue;
                }
            }
            if let Some(e) = end_s {
                if t >= e - 1e-6 {
                    return Ok(());
                }
            }
            if first < 0 {
                first = idx;
            }
            if (idx - first) % step != 0 {
                continue;
            }
            if !self.cap.retrieve(&mut img) {
                return Ok(());
            }
            hb_rundir::report_progress(idx + 1, total);
            f(idx, t, &img)?;
        }
        Ok(())
    }

    /// Seeks to one frame and returns (time in s, image).
    pub fn read_at(&mut self, frame: i64) -> Result<(f64, MatU8)> {
        if let Some(&t) = self.times.get(&frame) {
            return self.read_at_time(frame, t);
        }
        self.cap.set(CAP_PROP_POS_FRAMES, frame as f64);
        let mut img = MatU8::default();
        if !self.cap.read(&mut img) || img.is_empty() {
            return Err(user_err!("Frame {} nicht lesbar: {}", frame, self.path));
        }
        if self.cap.get(CAP_PROP_POS_FRAMES) as i64 != frame + 1 {
            return Err(user_err!(
                "Frame {} konnte nicht exakt angesteuert werden: {}",
                frame,
                self.path
            ));
        }
        Ok((self.cap.get(CAP_PROP_POS_MSEC) / 1000.0, img))
    }

    /// ReadNear seeks to about time t (s) and returns the frame there with its time; for
    /// uses that need a frame close to t, not an exact one (seeking by frame number is
    /// unreliable in videos with a variable frame rate).
    pub fn read_near(&mut self, t: f64) -> Result<(f64, MatU8)> {
        self.cap.set(CAP_PROP_POS_MSEC, t.max(0.0) * 1000.0);
        let mut img = MatU8::default();
        if !self.cap.read(&mut img) || img.is_empty() {
            return Err(user_err!("Bild bei {:.2} s nicht lesbar: {}", t, self.path));
        }
        Ok((self.cap.get(CAP_PROP_POS_MSEC) / 1000.0, img))
    }

    /// Reads n consecutive frames starting at first: the first one exactly (by its time
    /// from load_frame_times), the following ones sequentially. Returns their times and
    /// images; fewer than n at the end of the video.
    pub fn read_span(&mut self, first: i64, n: usize) -> Result<(Vec<f64>, Vec<MatU8>)> {
        let (t0, img) = self.read_at(first)?;
        let (mut ts, mut imgs) = (vec![t0], vec![img]);
        while imgs.len() < n {
            let mut m = MatU8::default();
            if !self.cap.read(&mut m) || m.is_empty() {
                break;
            }
            ts.push(self.cap.get(CAP_PROP_POS_MSEC) / 1000.0);
            imgs.push(m);
        }
        Ok((ts, imgs))
    }

    /// Seeks shortly before t and reads forward until the frame with presentation time t
    /// (±2 ms). The time reported right after a seek is the seek target, not the frame's
    /// own time, so that first frame is skipped.
    fn read_at_time(&mut self, frame: i64, t: f64) -> Result<(f64, MatU8)> {
        let fail = |path: &str| {
            Err(user_err!(
                "Frame {} ({:.3} s) konnte nicht exakt angesteuert werden: {}",
                frame,
                t,
                path
            ))
        };
        let mut img = MatU8::default();
        if t < 0.5 {
            self.cap.set(CAP_PROP_POS_FRAMES, 0.0);
        } else {
            self.cap.set(CAP_PROP_POS_MSEC, (t - 0.5) * 1000.0);
            if !self.cap.read(&mut img) {
                return fail(&self.path);
            }
        }
        for _ in 0..120 {
            if !self.cap.read(&mut img) || img.is_empty() {
                return fail(&self.path);
            }
            let ft = self.cap.get(CAP_PROP_POS_MSEC) / 1000.0;
            if (ft - t).abs() < 0.002 {
                return Ok((ft, img));
            }
            if ft > t + 0.002 {
                break;
            }
        }
        fail(&self.path)
    }
}

/// Renders a frame rate as a fraction with denominator <= 1001
/// (like Python's Fraction(fps).limit_denominator(1001)).
pub fn fps_fraction(fps: f64) -> String {
    let (num, den) = fps_fraction_parts(fps);
    format!("{num}/{den}")
}

/// (numerator, denominator) of [`fps_fraction`].
pub fn fps_fraction_parts(fps: f64) -> (i64, i64) {
    let x = BigRational::from_float(fps).unwrap_or_else(|| BigRational::from_integer(0.into()));
    limit_denominator(&x, 1001)
}

/// The closest fraction with denominator <= max_den (CPython's algorithm).
pub fn limit_denominator(x: &BigRational, max_den: i64) -> (i64, i64) {
    if let Some(d) = x.denom().to_i64() {
        if d <= max_den {
            return (x.numer().to_i64().unwrap_or(0), d);
        }
    }
    let (mut p0, mut q0, mut p1, mut q1) =
        (BigInt::zero(), BigInt::from(1), BigInt::from(1), BigInt::zero());
    let (mut n, mut d) = (x.numer().clone(), x.denom().clone());
    let md = BigInt::from(max_den);
    loop {
        let a = div_euclid(&n, &d);
        let q2 = &q0 + &a * &q1;
        if q2 > md {
            break;
        }
        let p2 = &p0 + &a * &p1;
        (p0, q0, p1, q1) = (p1, q1, p2, q2);
        let nd = &n - &a * &d;
        n = d;
        d = nd;
        if d.is_zero() {
            break;
        }
    }
    let k = div_euclid(&(&md - &q0), &q1);
    let b1 = BigRational::new(&p0 + &k * &p1, &q0 + &k * &q1);
    let b2 = BigRational::new(p1, q1);
    let d1 = (&b2 - x).abs();
    let d2 = (&b1 - x).abs();
    let best = if d1 <= d2 { b2 } else { b1 };
    (best.numer().to_i64().unwrap_or(0), best.denom().to_i64().unwrap_or(1))
}

/// Go big.Int.Div (Euclidean division).
fn div_euclid(a: &BigInt, b: &BigInt) -> BigInt {
    use num_integer::Integer;
    let (q, r) = a.div_rem(b);
    if r.is_negative() {
        if b.is_positive() { q - 1 } else { q + 1 }
    } else {
        q
    }
}

#[cfg(target_os = "macos")]
use crate::avf::Writer as BackendWriter;
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
use crate::ffmpeg::Writer as BackendWriter;
#[cfg(target_os = "windows")]
use crate::mf::Writer as BackendWriter;

/// Writer writes an H.264 MP4 (Go: ffmpeg pipe with libx264/yuv420p; here AVAssetWriter
/// on macOS, Media Foundation on Windows, an ffmpeg pipe elsewhere).
pub struct Writer {
    w: usize,
    h: usize,
    inner: Option<BackendWriter>,
    pub count: i64,
}

impl Writer {
    /// Starts a w x h video at the given frame rate (rendered by [`fps_fraction`]).
    pub fn new(path: &str, w: i64, h: i64, fps: f64) -> Result<Writer> {
        let (num, den) = fps_fraction_parts(fps);
        let inner = BackendWriter::new(Path::new(path), w as usize, h as usize, num, den)?;
        Ok(Writer { w: w as usize, h: h as usize, inner: Some(inner), count: 0 })
    }

    /// Appends one BGR frame of the writer's size.
    pub fn write(&mut self, img: &MatU8) -> Result<()> {
        if img.cols() != self.w || img.rows() != self.h {
            anyhow::bail!("frame size {}x{} != {}x{}", img.cols(), img.rows(), self.w, self.h);
        }
        if img.channels() != 3 {
            anyhow::bail!("frame type CV8UC{}, expected 8-bit BGR", img.channels());
        }
        let inner = self.inner.as_mut().ok_or_else(|| anyhow::anyhow!("writer closed"))?;
        inner.write(img.data())?;
        self.count += 1;
        Ok(())
    }

    /// Finishes the video.
    pub fn close(mut self) -> Result<()> {
        match self.inner.take() {
            Some(w) => w.finish(),
            None => Ok(()),
        }
    }

    /// Aborts (after an error); the output file is incomplete.
    pub fn abort(mut self) {
        if let Some(w) = self.inner.take() {
            w.abort();
        }
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        if let Some(w) = self.inner.take() {
            w.abort();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fps_fractions() {
        // Python: Fraction(x).limit_denominator(1001)
        assert_eq!(fps_fraction(30.0), "30/1");
        assert_eq!(fps_fraction(29.97002997002997), "30000/1001");
        assert_eq!(fps_fraction(29.5570068359375), "24887/842");
        assert_eq!(fps_fraction(25.0), "25/1");
        assert_eq!(fps_fraction(23.976), "2997/125");
        assert_eq!(fps_fraction(59.94), "2997/50");
        assert_eq!(fps_fraction(1e-9), "0/1");
        assert_eq!(fps_fraction(12345.678), "6172839/500");
        assert_eq!(fps_fraction(0.5), "1/2");
        assert_eq!(fps_fraction(std::f64::consts::PI), "355/113");
    }
}

/// The (frame, time in s) pairs of a poses.csv, in file order.
pub(crate) fn read_frame_times(poses_csv: &str) -> Result<Vec<(i64, f64)>> {
    let f = std::fs::File::open(poses_csv)?;
    let mut rd = hb_gocompat::csv::Reader::new(std::io::BufReader::new(f));
    rd.fields_per_record = -1;
    if rd.read()?.is_none() {
        return Err(std::io::Error::from(std::io::ErrorKind::UnexpectedEof).into());
    }
    let mut out = Vec::new();
    while let Some(rec) = rd.read()? {
        if rec.len() < 2 {
            continue; // Go: index out of range panic
        }
        if let (Ok(fr), Ok(t)) = (rec[0].parse::<i64>(), rec[1].parse::<f64>()) {
            out.push((fr, t));
        }
    }
    Ok(out)
}
