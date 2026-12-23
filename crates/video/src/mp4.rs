//! Minimal MP4/MOV parser for the frame rates `ffprobe` reports (replaces the external
//! `ffprobe` call of the Go code; pure Rust, the same on every platform).
//!
//! Reads the first video track's `mdhd` time scale and `stts` table and derives
//! `r_frame_rate` / `avg_frame_rate` the way FFmpeg's mov demuxer does:
//!
//! - `avg_frame_rate` = `av_reduce(time_scale * samples, sum of sample durations, INT_MAX)`
//!   (mov.c, `nb_frames_for_fps` / `duration_for_fps`). Exact.
//! - `r_frame_rate`: for a constant-rate `stts` (one entry, or two with a single last
//!   sample) mov.c sets `time_scale / duration[0]`; exact. Otherwise FFmpeg estimates it
//!   in find_stream_info from the timestamps of the first packets (`ff_rfps_calculate`:
//!   GCD of the durations, else the best-fitting standard rate, else the codec's frame
//!   rate). Reproduced on the first 20 stts durations (FFmpeg reads at least that many;
//!   it may read more, depending on other streams and the decoder). The codec frame rate
//!   fallback (H.264 SPS timing) is not reproduced; the sample duration covering the
//!   most samples is used instead.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

/// A rational number num/den (FFmpeg `AVRational`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rational {
    pub num: i64,
    pub den: i64,
}

impl Rational {
    pub fn to_f64(self) -> f64 {
        self.num as f64 / self.den as f64
    }
}

impl std::fmt::Display for Rational {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}/{}", self.num, self.den)
    }
}

/// What the parser found about the first video track.
#[derive(Debug, Clone, PartialEq)]
pub struct VideoTrack {
    /// media time scale (`mdhd`)
    pub time_scale: u32,
    /// `stts` entries (sample count, sample duration)
    pub stts: Vec<(u32, u32)>,
    /// movie time scale and duration (`mvhd`)
    pub movie_time_scale: u32,
    pub movie_duration: u64,
}

impl VideoTrack {
    /// Number of samples and their summed duration (FFmpeg `nb_frames_for_fps`,
    /// `duration_for_fps`).
    pub fn totals(&self) -> (u64, u64) {
        let mut n = 0u64;
        let mut d = 0u64;
        for &(c, dur) in &self.stts {
            n += c as u64;
            d += c as u64 * dur as u64;
        }
        (n, d)
    }

    /// ffprobe's `avg_frame_rate`.
    pub fn avg_frame_rate(&self) -> Option<Rational> {
        let (n, d) = self.totals();
        if n == 0 || d == 0 {
            return None;
        }
        Some(av_reduce(
            self.time_scale as i128 * n as i128,
            d as i128,
            i32::MAX as i128,
        ))
    }

    /// ffprobe's `r_frame_rate` (exact for constant-rate tables, see module doc).
    pub fn r_frame_rate(&self) -> Option<Rational> {
        let s = &self.stts;
        if self.time_scale == 0 || s.is_empty() {
            return None;
        }
        if s.len() == 1 || (s.len() == 2 && s[1].0 == 1) {
            // mov.c: constant frame rate
            if s[0].1 == 0 {
                return None;
            }
            return Some(av_reduce(self.time_scale as i128, s[0].1 as i128, i32::MAX as i128));
        }
        let durations: Vec<u32> = s
            .iter()
            .flat_map(|&(c, d)| std::iter::repeat_n(d, c as usize))
            .take(RFPS_DURATIONS)
            .collect();
        rfps(self.time_scale, &durations).or_else(|| {
            // fallback: the duration covering the most samples (ties: the shorter one)
            let mut counts: Vec<(u32, u64)> = Vec::new();
            for &(c, d) in s {
                match counts.iter_mut().find(|e| e.0 == d) {
                    Some(e) => e.1 += c as u64,
                    None => counts.push((d, c as u64)),
                }
            }
            let d = counts
                .iter()
                .filter(|e| e.0 > 0)
                .max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(&a.0)))?
                .0;
            Some(av_reduce(self.time_scale as i128, d as i128, i32::MAX as i128))
        })
    }
}

/// Number of packet durations FFmpeg's find_stream_info collects before it considers the
/// frame rate of a stream with an unreliable time base settled (fps_analyze_framecount).
const RFPS_DURATIONS: usize = 20;

/// FFmpeg `get_std_framerate(i)`: standard frame rates times 12 * 1001.
fn std_framerate(i: usize) -> i64 {
    if i < 30 * 12 {
        return (i as i64 + 1) * 1001;
    }
    let i = i - 30 * 12;
    if i < 30 {
        return (i as i64 + 31) * 1001 * 12;
    }
    let i = i - 30;
    if i < 3 {
        return [80, 120, 240][i] * 1001 * 12;
    }
    [24, 30, 60, 12, 15, 48][i - 3] * 1000 * 12
}

const MAX_STD_TIMEBASES: usize = 30 * 12 + 30 + 3 + 6;

/// FFmpeg's `ff_rfps_add_frame` / `ff_rfps_calculate` (libavformat/demux.c) on the first
/// packet durations (DTS deltas = stts durations), for a time base 1/time_scale. None when
/// FFmpeg would fall back to the codec frame rate (not reproduced).
fn rfps(time_scale: u32, durations: &[u32]) -> Option<Rational> {
    let tb = 1.0 / time_scale as f64; // av_q2d(st->time_base)
    let mut err = vec![[[0f64; 2]; 2]; MAX_STD_TIMEBASES]; // [i][j][0=sum,1=sum of squares]
    let mut count = 0usize;
    let mut sum: i64 = 0;
    let mut g: i64 = 0;
    for &d in durations {
        if d == 0 {
            continue; // ts > last_dts
        }
        let dts = d as f64 * tb;
        for (i, e) in err.iter_mut().enumerate() {
            if e[0][1] < 1e10 {
                let framerate = std_framerate(i);
                let sdts = dts * framerate as f64 / (1001 * 12) as f64;
                for j in 0..2 {
                    let ticks = (sdts + j as f64 * 0.5).round_ties_even();
                    let error = sdts - ticks + j as f64 * 0.5;
                    e[j][0] += error;
                    e[j][1] += error * error;
                }
            }
        }
        count += 1;
        sum += d as i64;
        if count % 10 == 0 {
            let n = count as f64;
            for e in err.iter_mut() {
                if e[0][1] < 1e10 {
                    let a0 = e[0][0] / n;
                    let error0 = e[0][1] / n - a0 * a0;
                    let a1 = e[1][0] / n;
                    let error1 = e[1][1] / n - a1 * a1;
                    if error0 > 0.04 && error1 > 0.04 {
                        e[0][1] = 2e10;
                        e[1][1] = 2e10;
                    }
                }
            }
        }
        // ignore the first 4 values, they might have some random jitter
        if count > 3 {
            g = gcd(g as i128, d as i128) as i64;
        }
    }
    if count > 15 && g > 1.max(time_scale as i64 / 500) {
        return Some(av_reduce(time_scale as i128, g as i128, i32::MAX as i128));
    }
    if count <= 1 {
        return None;
    }
    let mut num = 0i64;
    let mut best_error = 0.01;
    let n = count as f64;
    for (j, e) in err.iter().enumerate() {
        let fr = std_framerate(j);
        // codec_info_duration (approximated by the summed packet durations)
        if (sum as f64) * tb < (1001.0 * 11.5) / fr as f64 {
            continue;
        }
        if tb * sum as f64 / n < (1001.0 * 12.0 * 0.8) / fr as f64 {
            continue;
        }
        for k in 0..2 {
            let a = e[k][0] / n;
            let error = e[k][1] / n - a * a;
            if error < best_error && best_error > 0.000000001 {
                best_error = error;
                num = fr;
            }
        }
    }
    // do not increase the frame rate by more than 1 % (reference: 1 / time base)
    if num != 0 && (num as f64 / (12.0 * 1001.0)) < 1.01 * time_scale as f64 {
        return Some(av_reduce(num as i128, 12 * 1001, i32::MAX as i128));
    }
    None
}

/// FFmpeg's `av_reduce`: the closest fraction with numerator and denominator <= max.
pub fn av_reduce(num: i128, den: i128, max: i128) -> Rational {
    let (mut a0n, mut a0d, mut a1n, mut a1d) = (0i128, 1i128, 1i128, 0i128);
    let sign = (num < 0) ^ (den < 0);
    let (mut num, mut den) = (num.abs(), den.abs());
    let g = gcd(num, den);
    if g != 0 {
        num /= g;
        den /= g;
    }
    if num <= max && den <= max {
        a1n = num;
        a1d = den;
        den = 0;
    }
    while den != 0 {
        let mut x = num / den;
        let next_den = num - den * x;
        let a2n = x * a1n + a0n;
        let a2d = x * a1d + a0d;
        if a2n > max || a2d > max {
            if a1n != 0 {
                x = (max - a0n) / a1n;
            }
            if a1d != 0 {
                x = x.min((max - a0d) / a1d);
            }
            if den * (2 * x * a1d + a0d) > num * a1d {
                a1n = x * a1n + a0n;
                a1d = x * a1d + a0d;
            }
            break;
        }
        a0n = a1n;
        a0d = a1d;
        a1n = a2n;
        a1d = a2d;
        num = den;
        den = next_den;
    }
    Rational {
        num: if sign { -(a1n as i64) } else { a1n as i64 },
        den: a1d as i64,
    }
}

fn gcd(mut a: i128, mut b: i128) -> i128 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

/// ffprobe's (r_frame_rate, avg_frame_rate) of the first video stream, or None when the
/// file is no (non-fragmented) MP4/MOV or has no video track.
pub fn rates(path: &Path) -> Option<(Rational, Rational)> {
    let t = parse(path).ok()??;
    Some((t.r_frame_rate()?, t.avg_frame_rate()?))
}

/// Parses the first video track of an MP4/MOV file.
pub fn parse(path: &Path) -> std::io::Result<Option<VideoTrack>> {
    let mut f = File::open(path)?;
    let len = f.metadata()?.len();
    let mut pos = 0u64;
    while pos + 8 <= len {
        f.seek(SeekFrom::Start(pos))?;
        let (size, kind, hdr) = match read_header(&mut f, len - pos)? {
            Some(h) => h,
            None => return Ok(None),
        };
        if &kind == b"moov" {
            let body = size - hdr;
            if body > 512 << 20 {
                return Ok(None);
            }
            let mut buf = vec![0u8; body as usize];
            f.read_exact(&mut buf)?;
            return Ok(parse_moov(&buf));
        }
        pos += size;
    }
    Ok(None)
}

fn read_header(f: &mut File, remaining: u64) -> std::io::Result<Option<(u64, [u8; 4], u64)>> {
    let mut h = [0u8; 8];
    f.read_exact(&mut h)?;
    let mut size = u32::from_be_bytes(h[0..4].try_into().unwrap()) as u64;
    let kind: [u8; 4] = h[4..8].try_into().unwrap();
    let mut hdr = 8;
    if size == 1 {
        let mut l = [0u8; 8];
        f.read_exact(&mut l)?;
        size = u64::from_be_bytes(l);
        hdr = 16;
    } else if size == 0 {
        size = remaining;
    }
    if size < hdr || size > remaining {
        return Ok(None);
    }
    Ok(Some((size, kind, hdr)))
}

/// Child boxes of a container body: (type, body).
fn boxes(mut b: &[u8]) -> Vec<([u8; 4], &[u8])> {
    let mut out = Vec::new();
    while b.len() >= 8 {
        let mut size = u32::from_be_bytes(b[0..4].try_into().unwrap()) as usize;
        let kind: [u8; 4] = b[4..8].try_into().unwrap();
        let mut hdr = 8;
        if size == 1 {
            if b.len() < 16 {
                break;
            }
            size = u64::from_be_bytes(b[8..16].try_into().unwrap()) as usize;
            hdr = 16;
        } else if size == 0 {
            size = b.len();
        }
        if size < hdr || size > b.len() {
            break;
        }
        out.push((kind, &b[hdr..size]));
        b = &b[size..];
    }
    out
}

fn child<'a>(b: &'a [u8], kind: &[u8; 4]) -> Option<&'a [u8]> {
    boxes(b).into_iter().find(|(k, _)| k == kind).map(|(_, v)| v)
}

fn be32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

fn be64(b: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_be_bytes(b.get(at..at + 8)?.try_into().ok()?))
}

/// (time scale, duration) of an mvhd/mdhd body.
fn header_times(b: &[u8]) -> Option<(u32, u64)> {
    if *b.first()? == 1 {
        Some((be32(b, 20)?, be64(b, 24)?))
    } else {
        Some((be32(b, 12)?, be32(b, 16)? as u64))
    }
}

fn parse_moov(moov: &[u8]) -> Option<VideoTrack> {
    let (mts, mdur) = header_times(child(moov, b"mvhd")?)?;
    for (k, trak) in boxes(moov) {
        if &k != b"trak" {
            continue;
        }
        let Some(mdia) = child(trak, b"mdia") else { continue };
        let Some(hdlr) = child(mdia, b"hdlr") else { continue };
        if hdlr.get(8..12) != Some(b"vide") {
            continue;
        }
        let (ts, _) = header_times(child(mdia, b"mdhd")?)?;
        let stts = child(child(child(mdia, b"minf")?, b"stbl")?, b"stts")?;
        let n = be32(stts, 4)? as usize;
        let mut entries = Vec::with_capacity(n.min(1 << 20));
        for i in 0..n {
            let Some(c) = be32(stts, 8 + 8 * i) else { break };
            let Some(d) = be32(stts, 12 + 8 * i) else { break };
            entries.push((c, d));
        }
        return Some(VideoTrack {
            time_scale: ts,
            stts: entries,
            movie_time_scale: mts,
            movie_duration: mdur,
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reduce() {
        assert_eq!(av_reduce(90000, 3000, i32::MAX as i128), Rational { num: 30, den: 1 });
        assert_eq!(av_reduce(30000, 1001, i32::MAX as i128), Rational { num: 30000, den: 1001 });
        assert_eq!(av_reduce(-6, 4, 100), Rational { num: -3, den: 2 });
        // pi approximations with max 1000: 355/113
        assert_eq!(av_reduce(314159265358979, 100000000000000, 1000), Rational { num: 355, den: 113 });
    }

    #[test]
    fn cfr_rates() {
        let t = VideoTrack { time_scale: 15360, stts: vec![(299, 512), (1, 512)], movie_time_scale: 1000, movie_duration: 10000 };
        assert_eq!(t.r_frame_rate(), Some(Rational { num: 30, den: 1 }));
        assert_eq!(t.avg_frame_rate(), Some(Rational { num: 30, den: 1 }));
    }
}
