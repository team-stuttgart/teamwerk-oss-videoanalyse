//! `cv::VideoCapture` subset used by hb (Go: internal/vision/bridge.go `capture`).
//!
//! Backends: AVFoundation on macOS (OpenCV's backend there, bit-identical frames),
//! Media Foundation on Windows (untested), external ffmpeg/ffprobe elsewhere.

use std::path::Path;

use hb_cv::MatU8;

pub const CAP_PROP_POS_MSEC: i32 = 0;
pub const CAP_PROP_POS_FRAMES: i32 = 1;
pub const CAP_PROP_FRAME_WIDTH: i32 = 3;
pub const CAP_PROP_FRAME_HEIGHT: i32 = 4;
pub const CAP_PROP_FPS: i32 = 5;
pub const CAP_PROP_FRAME_COUNT: i32 = 7;

#[cfg(target_os = "macos")]
use crate::avf as backend;
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
use crate::ffmpeg as backend;
#[cfg(target_os = "windows")]
use crate::mf as backend;

/// An opened video (cv::VideoCapture with a grab() that reports the end of the stream). A
/// part list (`*.ffconcat`, change video-parts) opens as one video: frame numbers and times
/// run on over the parts.
pub struct Capture {
    inner: Inner,
}

enum Inner {
    One(backend::Capture),
    Parts(Multi),
}

/// The parts of a game read as one video.
struct Multi {
    caps: Vec<Option<backend::Capture>>,
    paths: Vec<String>,
    /// first frame and start time of each part
    first: Vec<i64>,
    start: Vec<f64>,
    frames: i64,
    cur: usize,
}

impl Multi {
    fn open(path: &Path) -> Option<Multi> {
        let parts = hb_rundir::Parts::load(path).ok()?;
        let n = parts.parts.len();
        let mut m = Multi {
            caps: (0..n).map(|_| None).collect(),
            paths: parts.parts.iter().map(|p| p.path.clone()).collect(),
            first: (0..n).map(|i| parts.first_frame(i)).collect(),
            start: (0..n).map(|i| parts.start_s(i)).collect(),
            frames: parts.frames(),
            cur: 0,
        };
        m.cap(0)?;
        Some(m)
    }

    /// The capture of part i, opened on first use.
    fn cap(&mut self, i: usize) -> Option<&mut backend::Capture> {
        if self.caps[i].is_none() {
            self.caps[i] = backend::Capture::open(Path::new(&self.paths[i]));
        }
        self.caps[i].as_mut()
    }

    fn grab(&mut self) -> bool {
        loop {
            let i = self.cur;
            if self.cap(i).is_some_and(|c| c.grab_frame()) {
                return true;
            }
            if i + 1 >= self.caps.len() {
                return false;
            }
            // the next part from its beginning
            self.cur = i + 1;
            match self.cap(i + 1) {
                Some(c) => {
                    c.set(CAP_PROP_POS_FRAMES, 0.0);
                }
                None => return false,
            }
        }
    }

    fn retrieve(&mut self, out: &mut MatU8) -> bool {
        let i = self.cur;
        self.cap(i).is_some_and(|c| c.retrieve(out))
    }

    fn get(&self, prop: i32) -> f64 {
        let Some(c) = self.caps[self.cur].as_ref() else { return 0.0 };
        match prop {
            CAP_PROP_POS_MSEC => self.start[self.cur] * 1000.0 + c.get(prop),
            CAP_PROP_POS_FRAMES => self.first[self.cur] as f64 + c.get(prop),
            CAP_PROP_FRAME_COUNT => self.frames as f64,
            _ => c.get(prop),
        }
    }

    fn set(&mut self, prop: i32, value: f64) -> bool {
        let n = self.caps.len();
        let (i, local) = match prop {
            CAP_PROP_POS_MSEC => {
                let t = value / 1000.0;
                let i = (0..n).rev().find(|&i| t >= self.start[i] - 1e-9).unwrap_or(0);
                (i, (t - self.start[i]) * 1000.0)
            }
            CAP_PROP_POS_FRAMES => {
                let f = value as i64;
                let i = (0..n).rev().find(|&i| f >= self.first[i]).unwrap_or(0);
                (i, (f - self.first[i]) as f64)
            }
            _ => return false,
        };
        self.cur = i;
        self.cap(i).is_some_and(|c| c.set(prop, local))
    }
}

impl Capture {
    /// Opens a video file or a part list; None if it cannot be read (`isOpened() == false`).
    pub fn open(path: &Path) -> Option<Capture> {
        if hb_rundir::is_parts(&path.to_string_lossy()) {
            return Multi::open(path).map(|m| Capture { inner: Inner::Parts(m) });
        }
        backend::Capture::open(path).map(|c| Capture { inner: Inner::One(c) })
    }

    /// Advances to the next frame; false at the end of the stream.
    pub fn grab(&mut self) -> bool {
        match &mut self.inner {
            Inner::One(c) => c.grab(),
            Inner::Parts(m) => m.grab(),
        }
    }

    /// Like `grab`, but true whenever a frame came (the last frames of a file included):
    /// counting frames as a part list reads them.
    pub fn grab_frame(&mut self) -> bool {
        match &mut self.inner {
            Inner::One(c) => c.grab_frame(),
            Inner::Parts(m) => m.grab(),
        }
    }

    /// Decodes the grabbed frame into `out` (BGR); false if there is none.
    pub fn retrieve(&mut self, out: &mut MatU8) -> bool {
        match &mut self.inner {
            Inner::One(c) => c.retrieve(out),
            Inner::Parts(m) => m.retrieve(out),
        }
    }

    /// grab + retrieve (`VideoCapture::read`): on failure `out` is released (empty).
    pub fn read(&mut self, out: &mut MatU8) -> bool {
        if self.grab() {
            if !self.retrieve(out) {
                *out = MatU8::default();
            }
        } else {
            *out = MatU8::default();
        }
        !out.is_empty()
    }

    pub fn get(&self, prop: i32) -> f64 {
        match &self.inner {
            Inner::One(c) => c.get(prop),
            Inner::Parts(m) => m.get(prop),
        }
    }

    pub fn set(&mut self, prop: i32, value: f64) -> bool {
        match &mut self.inner {
            Inner::One(c) => c.set(prop, value),
            Inner::Parts(m) => m.set(prop, value),
        }
    }
}
