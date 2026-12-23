//! Windows backend: Media Foundation. UNTESTED — written without a Windows machine, only
//! compile-checked (cargo check --target x86_64-pc-windows-msvc with -Zbuild-std).
//!
//! - Reading: IMFSourceReader with video processing enabled, output MFVideoFormat_RGB32
//!   (B, G, R, X bytes), alpha dropped → BGR. Seeking with SetCurrentPosition (lands on
//!   the preceding key frame); OpenCV/AVFoundation semantics (frame covering the seek
//!   target, POS_FRAMES counting, FPS / FRAME_COUNT from the container) come from emul.rs.
//!   Pixels are Media Foundation's decode + YUV→RGB conversion: not bit-identical to the
//!   macOS goldens.
//! - Writing: IMFSinkWriter, H.264 in MP4, RGB32 input (the sink writer inserts the color
//!   converter).

use std::path::Path;
use std::sync::Once;

use anyhow::{Context, Result};
use hb_cv::MatU8;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::core::{GUID, HSTRING};

use crate::emul::{Decoder, Emulated, Info, Time};

/// 100 ns units per second (Media Foundation time).
const HNS: i64 = 10_000_000;

fn startup() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let _ = MFStartup(MF_VERSION, MFSTARTUP_FULL);
    });
}

const FIRST_VIDEO_STREAM: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;

struct MfDecoder {
    reader: IMFSourceReader,
    w: usize,
    h: usize,
    stride: i32,
    eof: bool,
}

impl MfDecoder {
    fn open(path: &Path) -> Result<(MfDecoder, f32, i64)> {
        startup();
        unsafe {
            let mut attrs: Option<IMFAttributes> = None;
            MFCreateAttributes(&mut attrs, 1)?;
            let attrs = attrs.context("MFCreateAttributes")?;
            attrs.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)?;
            let url = HSTRING::from(path.as_os_str());
            let reader = MFCreateSourceReaderFromURL(&url, &attrs)?;
            reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
            reader.SetStreamSelection(FIRST_VIDEO_STREAM, true)?;
            let mt = MFCreateMediaType()?;
            mt.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            mt.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
            reader.SetCurrentMediaType(FIRST_VIDEO_STREAM, None, &mt)?;
            let cur = reader.GetCurrentMediaType(FIRST_VIDEO_STREAM)?;
            let size = cur.GetUINT64(&MF_MT_FRAME_SIZE)?;
            let (w, h) = ((size >> 32) as usize, (size & 0xffff_ffff) as usize);
            let stride = cur.GetUINT32(&MF_MT_DEFAULT_STRIDE).map(|s| s as i32).unwrap_or((w * 4) as i32);
            let fps = match cur.GetUINT64(&MF_MT_FRAME_RATE) {
                Ok(r) if (r & 0xffff_ffff) != 0 => ((r >> 32) as f64 / (r & 0xffff_ffff) as f64) as f32,
                _ => 0.0,
            };
            let duration = reader
                .GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION)
                .ok()
                .and_then(|pv| u64::try_from(&pv).ok())
                .unwrap_or(0) as i64;
            Ok((MfDecoder { reader, w, h, stride, eof: false }, fps, duration))
        }
    }
}

impl Decoder for MfDecoder {
    fn seek(&mut self, t: f64) -> bool {
        self.eof = false;
        let pos = PROPVARIANT::from((t * HNS as f64) as i64);
        unsafe { self.reader.SetCurrentPosition(&GUID::zeroed(), &pos).is_ok() }
    }

    fn next(&mut self) -> Option<(Time, Vec<u8>)> {
        if self.eof {
            return None;
        }
        unsafe {
            loop {
                let mut flags = 0u32;
                let mut ts = 0i64;
                let mut sample: Option<IMFSample> = None;
                self.reader
                    .ReadSample(FIRST_VIDEO_STREAM, 0, None, Some(&mut flags), Some(&mut ts), Some(&mut sample))
                    .ok()?;
                if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                    self.eof = true;
                    return None;
                }
                if flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32 != 0 {
                    if let Ok(cur) = self.reader.GetCurrentMediaType(FIRST_VIDEO_STREAM) {
                        if let Ok(size) = cur.GetUINT64(&MF_MT_FRAME_SIZE) {
                            self.w = (size >> 32) as usize;
                            self.h = (size & 0xffff_ffff) as usize;
                        }
                        self.stride = cur
                            .GetUINT32(&MF_MT_DEFAULT_STRIDE)
                            .map(|s| s as i32)
                            .unwrap_or((self.w * 4) as i32);
                    }
                }
                let Some(sample) = sample else { continue }; // stream tick / gap
                let buf = sample.ConvertToContiguousBuffer().ok()?;
                let mut ptr: *mut u8 = std::ptr::null_mut();
                let mut len = 0u32;
                buf.Lock(&mut ptr, None, Some(&mut len)).ok()?;
                let (w, h) = (self.w, self.h);
                let abs = self.stride.unsigned_abs() as usize;
                let mut out = vec![0u8; w * h * 3];
                if !ptr.is_null() && (len as usize) >= abs * h {
                    let src = std::slice::from_raw_parts(ptr, len as usize);
                    for y in 0..h {
                        let sy = if self.stride < 0 { h - 1 - y } else { y };
                        let row = &src[sy * abs..sy * abs + w * 4];
                        for (s, d) in row.chunks_exact(4).zip(out[y * w * 3..(y + 1) * w * 3].chunks_exact_mut(3)) {
                            d.copy_from_slice(&s[..3]);
                        }
                    }
                }
                let _ = buf.Unlock();
                return Some((Time { value: ts, timescale: HNS as i32 }, out));
            }
        }
    }
}

/// Capture via Media Foundation.
pub struct Capture {
    inner: Emulated<MfDecoder>,
}

impl Capture {
    pub fn open(path: &Path) -> Option<Capture> {
        let (dec, fps, duration) = MfDecoder::open(path).ok()?;
        let info = Info {
            width: dec.w,
            height: dec.h,
            fps,
            duration_value: duration,
            timescale: HNS as i32,
        }
        .from_container(path);
        Emulated::new(dec, info).map(|inner| Capture { inner })
    }
    pub fn grab(&mut self) -> bool {
        self.inner.grab()
    }
    /// grab for reading parts one after the other (the same here).
    pub fn grab_frame(&mut self) -> bool {
        self.inner.grab()
    }
    pub fn retrieve(&mut self, out: &mut MatU8) -> bool {
        self.inner.retrieve(out)
    }
    pub fn get(&self, prop: i32) -> f64 {
        self.inner.get(prop)
    }
    pub fn set(&mut self, prop: i32, value: f64) -> bool {
        self.inner.set(prop, value)
    }
}

/// H.264 MP4 writer via IMFSinkWriter.
pub struct Writer {
    sink: IMFSinkWriter,
    stream: u32,
    w: usize,
    h: usize,
    frame_hns: i64,
    fps_num: i64,
    fps_den: i64,
    count: i64,
}

impl Writer {
    pub fn new(path: &Path, w: usize, h: usize, fps_num: i64, fps_den: i64) -> Result<Writer> {
        startup();
        unsafe {
            let _ = std::fs::remove_file(path);
            let url = HSTRING::from(path.as_os_str());
            let sink = MFCreateSinkWriterFromURL(&url, None, None)?;
            let size = ((w as u64) << 32) | h as u64;
            let rate = ((fps_num as u64) << 32) | fps_den as u64;
            let bitrate = (w as f64 * h as f64 * fps_num as f64 / fps_den as f64 * 0.12) as u32;
            let out = MFCreateMediaType()?;
            out.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            out.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)?;
            out.SetUINT32(&MF_MT_AVG_BITRATE, bitrate)?;
            out.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
            out.SetUINT64(&MF_MT_FRAME_SIZE, size)?;
            out.SetUINT64(&MF_MT_FRAME_RATE, rate)?;
            out.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, (1u64 << 32) | 1)?;
            let stream = sink.AddStream(&out)?;
            let inp = MFCreateMediaType()?;
            inp.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            inp.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
            inp.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
            inp.SetUINT64(&MF_MT_FRAME_SIZE, size)?;
            inp.SetUINT64(&MF_MT_FRAME_RATE, rate)?;
            inp.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, (1u64 << 32) | 1)?;
            // top-down rows (RGB defaults to bottom-up in Media Foundation)
            inp.SetUINT32(&MF_MT_DEFAULT_STRIDE, (w * 4) as u32)?;
            sink.SetInputMediaType(stream, &inp, None)?;
            sink.BeginWriting()?;
            Ok(Writer {
                sink,
                stream,
                w,
                h,
                frame_hns: HNS * fps_den / fps_num,
                fps_num,
                fps_den,
                count: 0,
            })
        }
    }

    pub fn write(&mut self, bgr: &[u8]) -> Result<()> {
        unsafe {
            let n = (self.w * self.h * 4) as u32;
            let buf = MFCreateMemoryBuffer(n)?;
            let mut ptr: *mut u8 = std::ptr::null_mut();
            buf.Lock(&mut ptr, None, None)?;
            let dst = std::slice::from_raw_parts_mut(ptr, n as usize);
            for (d, s) in dst.chunks_exact_mut(4).zip(bgr.chunks_exact(3)) {
                d[..3].copy_from_slice(s);
                d[3] = 255;
            }
            buf.Unlock()?;
            buf.SetCurrentLength(n)?;
            let sample = MFCreateSample()?;
            sample.AddBuffer(&buf)?;
            // frame i at i / fps
            sample.SetSampleTime(self.count * HNS * self.fps_den / self.fps_num)?;
            sample.SetSampleDuration(self.frame_hns)?;
            self.sink.WriteSample(self.stream, &sample)?;
            self.count += 1;
            Ok(())
        }
    }

    pub fn finish(self) -> Result<()> {
        unsafe { self.sink.Finalize() }
            .map_err(|e| hb_usererr::user_err!("Videoausgabe ist fehlgeschlagen: {}", e))
    }

    pub fn abort(self) {
        // dropping the sink writer without Finalize leaves an incomplete file
    }
}
