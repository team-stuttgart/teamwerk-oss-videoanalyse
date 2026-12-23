//! OpenCV/AVFoundation capture semantics on top of a plain frame decoder, for the backends
//! that are not AVFoundation (Media Foundation on Windows, the ffmpeg fallback).
//!
//! Reproduces what hb relies on (see avf.rs for the reference):
//! - after a seek to time T, the first frame is the one covering T and reports T as its
//!   time (AVAssetReader trims the first sample to the start of its time range);
//! - POS_FRAMES counts grabs from round(T * nominal fps) (float32 product as in OpenCV);
//! - seeking by frame number goes to trunc(n) / trunc(nominal fps) seconds, by time to
//!   trunc(ms * timescale / 1000) / timescale with the movie time scale;
//! - FPS is the mean frame rate as float32 (AVAssetTrack.nominalFrameRate), FRAME_COUNT is
//!   round(duration * fps);
//! - after the last frame grab() returns false and POS_MSEC is NaN.
//!
//! Frame pixels come from the platform decoder and are not bit-identical to AVFoundation.

use hb_cv::MatU8;

use crate::capture::{
    CAP_PROP_FPS, CAP_PROP_FRAME_COUNT, CAP_PROP_FRAME_HEIGHT, CAP_PROP_FRAME_WIDTH,
    CAP_PROP_POS_FRAMES, CAP_PROP_POS_MSEC,
};

/// A decoder delivering BGR frames with presentation times.
pub(crate) trait Decoder {
    /// Positions the decoder so that `next` returns frames starting at or before `t` s
    /// (e.g. at the preceding key frame). False on error.
    fn seek(&mut self, t: f64) -> bool;
    /// Next frame in presentation order: (time as value / timescale, BGR bytes of
    /// width x height).
    fn next(&mut self) -> Option<(Time, Vec<u8>)>;
}

/// A time value / timescale (CMTime without flags; POS_MSEC = value * 1000.0 / timescale
/// as in OpenCV).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Time {
    pub value: i64,
    pub timescale: i32,
}

impl Time {
    pub fn secs(self) -> f64 {
        self.value as f64 / self.timescale as f64
    }
}

/// Stream properties.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Info {
    pub width: usize,
    pub height: usize,
    /// mean frame rate (AVAssetTrack.nominalFrameRate)
    pub fps: f32,
    /// movie duration as value / timescale (AVAsset.duration)
    pub duration_value: i64,
    pub timescale: i32,
}

impl Info {
    /// Fills fps / duration from the MP4 container when possible (like AVFoundation),
    /// otherwise keeps the decoder's values.
    pub fn from_container(mut self, path: &std::path::Path) -> Info {
        if let Ok(Some(t)) = crate::mp4::parse(path) {
            if let Some(avg) = t.avg_frame_rate() {
                self.fps = avg.to_f64() as f32;
            }
            if t.movie_time_scale > 0 {
                self.duration_value = t.movie_duration as i64;
                self.timescale = t.movie_time_scale as i32;
            }
        }
        self
    }
}

pub(crate) struct Emulated<D: Decoder> {
    dec: D,
    info: Info,
    /// lookahead frame (after a seek)
    pending: Option<(Time, Vec<u8>)>,
    current: Option<Vec<u8>>,
    /// None = kCMTimeInvalid (after the end)
    frame_ts: Option<Time>,
    frame_num: u64,
    /// seek target not yet consumed by a grab
    seek_target: Option<Time>,
}

impl<D: Decoder> Emulated<D> {
    pub fn new(dec: D, info: Info) -> Option<Self> {
        let mut e = Emulated {
            dec,
            info,
            pending: None,
            current: None,
            frame_ts: Some(Time { value: 0, timescale: 1 }),
            frame_num: 0,
            seek_target: None,
        };
        if !e.setup_reading_at(0, 1) {
            return None;
        }
        Some(e)
    }

    fn setup_reading_at(&mut self, value: i64, timescale: i32) -> bool {
        let t = Time { value, timescale };
        self.pending = None;
        self.current = None;
        self.frame_ts = Some(t);
        let v = (value as f32 * self.info.fps) as f64;
        self.frame_num = (v / timescale as f64).round() as u64;
        self.seek_target = Some(t);
        self.dec.seek(t.secs())
    }

    pub fn grab(&mut self) -> bool {
        self.current = None;
        self.frame_num += 1;
        let frame = match self.seek_target.take() {
            Some(t) => self.first_after_seek(t),
            None => self.pending.take().or_else(|| self.dec.next()),
        };
        match frame {
            Some((ts, px)) => {
                self.frame_ts = Some(ts);
                self.current = Some(px);
                true
            }
            None => {
                self.frame_ts = None;
                false
            }
        }
    }

    /// The frame covering t, reported at time max(pts, t).
    fn first_after_seek(&mut self, target: Time) -> Option<(Time, Vec<u8>)> {
        const EPS: f64 = 1e-7;
        let t = target.secs();
        let mut f = self.pending.take().or_else(|| self.dec.next())?;
        loop {
            match self.dec.next() {
                Some(n) if n.0.secs() <= t + EPS => f = n,
                Some(n) => {
                    self.pending = Some(n);
                    break;
                }
                None => {
                    let dur = if self.info.fps > 0.0 { 1.0 / self.info.fps as f64 } else { 0.0 };
                    if f.0.secs() + dur <= t + EPS {
                        return None;
                    }
                    break;
                }
            }
        }
        if f.0.secs() + EPS < t {
            f.0 = target;
        }
        Some(f)
    }

    pub fn retrieve(&mut self, out: &mut MatU8) -> bool {
        match &self.current {
            Some(px) => {
                *out = MatU8::from_slice(self.info.height, self.info.width, 3, px);
                true
            }
            None => false,
        }
    }

    pub fn get(&self, prop: i32) -> f64 {
        match prop {
            CAP_PROP_POS_MSEC => self
                .frame_ts
                .map_or(f64::NAN, |t| t.value as f64 * 1000.0 / t.timescale as f64),
            CAP_PROP_POS_FRAMES => {
                if self.info.fps > 0.0 {
                    self.frame_num as f64
                } else {
                    0.0
                }
            }
            CAP_PROP_FRAME_WIDTH => self.info.width as f64,
            CAP_PROP_FRAME_HEIGHT => self.info.height as f64,
            CAP_PROP_FPS => self.info.fps as f64,
            CAP_PROP_FRAME_COUNT => {
                let v = (self.info.duration_value as f32 * self.info.fps) as f64;
                (v / self.info.timescale as f64).round()
            }
            _ => 0.0,
        }
    }

    pub fn set(&mut self, prop: i32, value: f64) -> bool {
        match prop {
            CAP_PROP_POS_MSEC => {
                let ts = self.info.timescale;
                self.setup_reading_at((value * ts as f64 / 1000.0) as i64, ts)
            }
            CAP_PROP_POS_FRAMES => {
                if self.info.fps > 0.0 && self.info.fps as i32 > 0 {
                    self.setup_reading_at(value as i64, self.info.fps as i32)
                } else {
                    false
                }
            }
            _ => false,
        }
    }
}
