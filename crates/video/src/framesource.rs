//! Random frame access for interactive tools. Port of internal/vision/framesource.go.

use std::collections::{HashMap, VecDeque};
use std::path::Path;

use anyhow::Result;
use hb_cv::MatU8;
use hb_usererr::user_err;

use crate::capture::{CAP_PROP_FRAME_COUNT, CAP_PROP_POS_FRAMES, CAP_PROP_POS_MSEC, Capture};

/// Read forward instead of seeking for jumps up to this many frames.
const FORWARD_READ_MAX: i64 = 90;

/// FrameSource gives random frame access: seek + sequential read + LRU cache.
pub struct FrameSource {
    path: String,
    cap: Capture,
    pub frame_count: i64,
    cache_size: usize,
    /// frame indices, most recent at the back
    order: VecDeque<i64>,
    cache: HashMap<i64, (f64, MatU8)>,
    /// frame index the next read returns
    next_index: i64,
    pub seeks: i64,
    /// frame times (s) by frame number from poses.csv; empty if unknown. With them a seek
    /// goes by time: seeking by frame number is not exact with a variable frame rate.
    times: Vec<f64>,
}

impl FrameSource {
    /// Opens a video for random access.
    pub fn new(path: &str, cache_size: usize) -> Result<FrameSource> {
        let Some(cap) = Capture::open(Path::new(path)) else {
            return Err(user_err!("Videodatei nicht lesbar: {}", path));
        };
        Ok(FrameSource {
            path: path.to_string(),
            frame_count: cap.get(CAP_PROP_FRAME_COUNT) as i64,
            cap,
            cache_size: cache_size.max(1),
            order: VecDeque::new(),
            cache: HashMap::new(),
            next_index: 0,
            seeks: 0,
            times: Vec::new(),
        })
    }

    /// Loads the frame times of the run (poses.csv: frame,t,...) for exact seeks; the frame
    /// count then is the one the run has read.
    pub fn load_frame_times(&mut self, poses_csv: &str) -> Result<()> {
        let times = crate::video::read_frame_times(poses_csv)?;
        let mut v = Vec::with_capacity(times.len());
        for (i, (f, t)) in times.into_iter().enumerate() {
            if f != i as i64 {
                return Err(user_err!("{}: Bildnummern nicht fortlaufend", poses_csv));
            }
            v.push(t);
        }
        if !v.is_empty() {
            self.frame_count = v.len() as i64;
            self.times = v;
        }
        Ok(())
    }

    /// Positions the capture so that the next read returns a frame at or before `start` and
    /// sets next_index to its number.
    fn seek(&mut self, start: i64) -> Result<()> {
        self.seeks += 1;
        if self.times.is_empty() {
            self.cap.set(CAP_PROP_POS_FRAMES, start as f64);
            self.next_index = start;
            return Ok(());
        }
        let mut t = self.times[start as usize] - 0.5;
        for _ in 0..6 {
            if t <= 0.0 {
                self.cap.set(CAP_PROP_POS_FRAMES, 0.0);
                self.next_index = 0;
                return Ok(());
            }
            self.cap.set(CAP_PROP_POS_MSEC, t * 1000.0);
            // the first frame after a seek reports the seek time, not its own (as in
            // Reader::read_at_time): identify the frame after it
            let mut img = MatU8::default();
            if !self.cap.read(&mut img) || !self.cap.read(&mut img) || img.is_empty() {
                t -= 2.0;
                continue;
            }
            let ft = self.cap.get(CAP_PROP_POS_MSEC) / 1000.0;
            let i = self.times.partition_point(|&x| x < ft);
            let idx = match i {
                0 => 0,
                _ if i >= self.times.len() => self.times.len() - 1,
                _ if self.times[i] - ft < ft - self.times[i - 1] => i,
                _ => i - 1,
            } as i64;
            if (self.times[idx as usize] - ft).abs() < 0.002 && idx <= start {
                self.put(idx, ft, img);
                self.next_index = idx + 1;
                return Ok(());
            }
            t -= 2.0;
        }
        Err(user_err!("Frame {} konnte nicht angesteuert werden: {}", start, self.path))
    }

    fn touch(&mut self, index: i64) {
        if let Some(p) = self.order.iter().position(|&i| i == index) {
            self.order.remove(p);
        }
        self.order.push_back(index);
    }

    fn put(&mut self, index: i64, t: f64, img: MatU8) {
        self.cache.insert(index, (t, img));
        self.touch(index);
        while self.order.len() > self.cache_size {
            let old = self.order.pop_front().unwrap();
            self.cache.remove(&old);
        }
    }

    fn read_next(&mut self) -> Result<i64> {
        let mut img = MatU8::default();
        if !self.cap.read(&mut img) || img.is_empty() {
            return Err(user_err!("Frame {} nicht lesbar: {}", self.next_index, self.path));
        }
        let index = self.next_index;
        let t = self.cap.get(CAP_PROP_POS_MSEC) / 1000.0;
        self.put(index, t, img);
        self.next_index += 1;
        Ok(index)
    }

    /// Returns (time in s, BGR image) of a frame (clamped to the video). The image is owned
    /// by the cache: clone it to keep it.
    pub fn get(&mut self, frame: i64) -> Result<(f64, &MatU8)> {
        let frame = frame.min(self.frame_count - 1).max(0);
        if self.cache.contains_key(&frame) {
            self.touch(frame);
            let (t, img) = &self.cache[&frame];
            return Ok((*t, img));
        }
        if !(self.next_index <= frame && frame <= self.next_index + FORWARD_READ_MAX) {
            // Seek a little before the target so that the frames just before it get cached too.
            self.seek((frame - 30).max(0))?;
        }
        if let Some((t, _)) = self.cache.get(&frame) {
            let t = *t;
            self.touch(frame);
            return Ok((t, &self.cache[&frame].1));
        }
        let mut last = None;
        while self.next_index <= frame {
            last = Some(self.read_next()?);
        }
        let (t, img) = &self.cache[&last.unwrap()];
        Ok((*t, img))
    }

    /// The frame whose timestamp is closest to t (local search around t * fps).
    pub fn frame_at_time(&mut self, t: f64, guess_fps: f64) -> i64 {
        let clamp = |f: i64, n: i64| f.min(n - 1).max(0);
        let mut f = clamp((t * guess_fps).round() as i64, self.frame_count);
        for _ in 0..8 {
            let ft = match self.get(f) {
                Ok((ft, _)) => ft,
                Err(_) => break,
            };
            let step = ((t - ft) * guess_fps).round() as i64;
            if step == 0 {
                break;
            }
            f = clamp(f + step, self.frame_count);
        }
        f
    }
}
