//! macOS backend: AVFoundation, a line-by-line port of OpenCV 4.13's `CvCaptureFile`
//! (modules/videoio/src/cap_avfoundation_mac.mm, mode CV_CAP_MODE_BGR) and an
//! AVAssetWriter-based H.264 writer.
//!
//! The reader requests the same pixel format as OpenCV (kCVPixelFormatType_32BGRA, no other
//! output settings) and drops the alpha channel (cv::COLOR_BGRA2BGR is a plain copy), so
//! frames are bit-identical to what the Go tool gets. Properties keep OpenCV's arithmetic,
//! including its float32 products with `nominalFrameRate` and the truncation of the frame
//! rate to an integer time scale when seeking by frame number.

#![allow(deprecated)] // tracksWithMediaType / duration: what OpenCV uses (sync API)

use std::path::Path;
use std::ptr::NonNull;

use hb_cv::MatU8;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::AnyObject;
use objc2_av_foundation::{
    AVAsset, AVAssetReader, AVAssetReaderStatus, AVAssetReaderTrackOutput, AVAssetTrack,
    AVAssetWriter, AVAssetWriterInput, AVAssetWriterInputPixelBufferAdaptor, AVAssetWriterStatus,
    AVFileTypeMPEG4, AVMediaTypeVideo, AVVideoAllowFrameReorderingKey, AVVideoAverageBitRateKey, AVVideoCodecKey,
    AVVideoCodecTypeH264, AVVideoColorPrimaries_ITU_R_709_2, AVVideoColorPrimariesKey,
    AVVideoColorPropertiesKey, AVVideoCompressionPropertiesKey, AVVideoHeightKey,
    AVVideoProfileLevelH264HighAutoLevel, AVVideoProfileLevelKey,
    AVVideoTransferFunction_ITU_R_709_2, AVVideoTransferFunctionKey,
    AVVideoWidthKey, AVVideoYCbCrMatrix_ITU_R_709_2, AVVideoYCbCrMatrixKey,
};
use objc2_core_foundation::{CFRetained, CFString};
use objc2_core_media::{CMSampleBuffer, CMTime, CMTimeRange, kCMTimePositiveInfinity, kCMTimeZero};
use objc2_core_video::{
    CVImageBuffer, CVPixelBuffer, CVPixelBufferGetBaseAddress, CVPixelBufferGetBytesPerRow,
    CVPixelBufferGetHeight, CVPixelBufferGetPixelFormatType, CVPixelBufferGetWidth,
    CVPixelBufferLockBaseAddress, CVPixelBufferLockFlags, CVPixelBufferPoolCreatePixelBuffer,
    CVPixelBufferUnlockBaseAddress, kCVPixelBufferHeightKey, kCVPixelBufferPixelFormatTypeKey,
    kCVPixelBufferWidthKey, kCVPixelFormatType_32BGRA, kCVReturnSuccess,
};
use objc2_foundation::{NSDictionary, NSNumber, NSString, NSURL};

use crate::capture::{
    CAP_PROP_FPS, CAP_PROP_FRAME_COUNT, CAP_PROP_FRAME_HEIGHT, CAP_PROP_FRAME_WIDTH,
    CAP_PROP_POS_FRAMES, CAP_PROP_POS_MSEC,
};

fn cf_key(s: &CFString) -> &NSString {
    // CFString and NSString are toll-free bridged.
    unsafe { &*(s as *const CFString as *const NSString) }
}

fn dict(pairs: &[(&NSString, &AnyObject)]) -> Retained<NSDictionary<NSString, AnyObject>> {
    let keys: Vec<&NSString> = pairs.iter().map(|p| p.0).collect();
    let vals: Vec<&AnyObject> = pairs.iter().map(|p| p.1).collect();
    NSDictionary::from_slices(&keys, &vals)
}

fn cmtime_make(value: i64, timescale: i32) -> CMTime {
    unsafe { CMTime::new(value, timescale) }
}

/// OpenCV `CvCaptureFile`.
pub struct Capture {
    asset: Retained<AVAsset>,
    track: Retained<AVAssetTrack>,
    reader: Option<Retained<AVAssetReader>>,
    output: Option<Retained<AVAssetReaderTrackOutput>>,
    sample: Option<Retained<CMSampleBuffer>>,
    pixels: Option<CFRetained<CVImageBuffer>>,
    frame_ts: CMTime,
    frame_num: u64,
}

// The AVFoundation objects are only used from the owning thread at a time.
unsafe impl Send for Capture {}

impl Capture {
    pub fn open(path: &Path) -> Option<Capture> {
        autoreleasepool(|_| unsafe {
            let url = NSURL::fileURLWithPath(&NSString::from_str(path.to_str()?));
            let asset = AVAsset::assetWithURL(&url);
            let tracks = asset.tracksWithMediaType(AVMediaTypeVideo?);
            if tracks.count() == 0 {
                return None;
            }
            let track = tracks.objectAtIndex(0);
            let mut c = Capture {
                asset,
                track,
                reader: None,
                output: None,
                sample: None,
                pixels: None,
                frame_ts: kCMTimeZero,
                frame_num: 0,
            };
            if !c.setup_reading_at(kCMTimeZero) {
                return None;
            }
            Some(c)
        })
    }

    fn nominal_frame_rate(&self) -> f32 {
        unsafe { self.track.nominalFrameRate() }
    }

    fn setup_reading_at(&mut self, position: CMTime) -> bool {
        unsafe {
            if let Some(r) = self.reader.take() {
                if r.status() == AVAssetReaderStatus::Reading {
                    r.cancelReading();
                }
            }
            self.output = None;
            let num = NSNumber::new_u32(kCVPixelFormatType_32BGRA);
            let settings = dict(&[(cf_key(kCVPixelBufferPixelFormatTypeKey), &num)]);
            let output = AVAssetReaderTrackOutput::assetReaderTrackOutputWithTrack_outputSettings(
                &self.track,
                Some(&settings),
            );
            let reader = match AVAssetReader::assetReaderWithAsset_error(&self.asset) {
                Ok(r) => r,
                Err(_) => return false,
            };
            reader.setTimeRange(CMTimeRange {
                start: position,
                duration: kCMTimePositiveInfinity,
            });
            self.frame_ts = position;
            // OpenCV: round((value * nominalFrameRate) / double(timescale)), the product in float
            let v = (position.value as f32 * self.nominal_frame_rate()) as f64;
            self.frame_num = (v / position.timescale as f64).round() as u64;
            reader.addOutput(&output);
            let ok = reader.startReading();
            self.reader = Some(reader);
            self.output = Some(output);
            ok
        }
    }

    pub fn grab(&mut self) -> bool {
        autoreleasepool(|_| unsafe {
            self.pixels = None;
            let output = self.output.as_ref().unwrap();
            self.sample = output.copyNextSampleBuffer();
            match &self.sample {
                Some(s) => {
                    self.pixels = s.image_buffer();
                    self.frame_ts = s.output_presentation_time_stamp();
                }
                None => {
                    // CMSampleBufferGetOutputPresentationTimeStamp(NULL) = kCMTimeInvalid
                    self.frame_ts = CMTime { value: 0, timescale: 0, flags: objc2_core_media::CMTimeFlags(0), epoch: 0 };
                }
            }
            self.frame_num += 1;
            self.reader.as_ref().unwrap().status() == AVAssetReaderStatus::Reading
        })
    }

    /// grab that reports whether a frame came, not the reader status: the reader is already
    /// done when it hands out the last frames, which `grab` (OpenCV) then reports as the end.
    /// Reading parts one after the other needs those frames.
    pub fn grab_frame(&mut self) -> bool {
        self.grab();
        self.sample.is_some()
    }

    pub fn retrieve(&mut self, out: &mut MatU8) -> bool {
        let Some(pb) = self.pixels.as_ref() else {
            return false;
        };
        let pb: &CVPixelBuffer = pb;
        unsafe {
            if CVPixelBufferLockBaseAddress(pb, CVPixelBufferLockFlags(0)) != kCVReturnSuccess {
                return false;
            }
            let fmt = CVPixelBufferGetPixelFormatType(pb);
            let base = CVPixelBufferGetBaseAddress(pb) as *const u8;
            let w = CVPixelBufferGetWidth(pb);
            let h = CVPixelBufferGetHeight(pb);
            let row_bytes = CVPixelBufferGetBytesPerRow(pb);
            let ok = fmt == kCVPixelFormatType_32BGRA && row_bytes != 0 && !base.is_null();
            if ok {
                if out.rows() != h || out.cols() != w || out.channels() != 3 {
                    *out = MatU8::new(h, w, 3);
                }
                let dst = out.data_mut();
                for y in 0..h {
                    let src = std::slice::from_raw_parts(base.add(y * row_bytes), w * 4);
                    let d = &mut dst[y * w * 3..(y + 1) * w * 3];
                    for (s, d) in src.chunks_exact(4).zip(d.chunks_exact_mut(3)) {
                        d.copy_from_slice(&s[..3]);
                    }
                }
            } else {
                eprintln!("OpenCV: unsupported pixel format 0x{fmt:08X}");
            }
            CVPixelBufferUnlockBaseAddress(pb, CVPixelBufferLockFlags(0));
            ok
        }
    }

    pub fn get(&self, prop: i32) -> f64 {
        unsafe {
            match prop {
                CAP_PROP_POS_MSEC => {
                    self.frame_ts.value as f64 * 1000.0 / self.frame_ts.timescale as f64
                }
                CAP_PROP_POS_FRAMES => {
                    if self.nominal_frame_rate() > 0.0 {
                        self.frame_num as f64
                    } else {
                        0.0
                    }
                }
                CAP_PROP_FRAME_WIDTH => self.track.naturalSize().width,
                CAP_PROP_FRAME_HEIGHT => self.track.naturalSize().height,
                CAP_PROP_FPS => self.nominal_frame_rate() as f64,
                CAP_PROP_FRAME_COUNT => {
                    let t = self.asset.duration();
                    let v = (t.value as f32 * self.nominal_frame_rate()) as f64;
                    (v / t.timescale as f64).round()
                }
                _ => 0.0,
            }
        }
    }

    pub fn set(&mut self, prop: i32, value: f64) -> bool {
        autoreleasepool(|_| unsafe {
            match prop {
                CAP_PROP_POS_MSEC => {
                    let mut t = self.asset.duration();
                    t.value = (value * t.timescale as f64 / 1000.0) as i64;
                    self.setup_reading_at(t)
                }
                CAP_PROP_POS_FRAMES => {
                    let fr = self.nominal_frame_rate();
                    if fr > 0.0 {
                        // CMTimeMake(value, nominalFrameRate): both truncated to integers
                        self.setup_reading_at(cmtime_make(value as i64, fr as i32))
                    } else {
                        false
                    }
                }
                _ => false,
            }
        })
    }
}

/// H.264 MP4 writer (AVAssetWriter; replaces the ffmpeg/libx264 pipe of the Go tool).
pub struct Writer {
    writer: Retained<AVAssetWriter>,
    input: Retained<AVAssetWriterInput>,
    adaptor: Retained<AVAssetWriterInputPixelBufferAdaptor>,
    w: usize,
    h: usize,
    fps_num: i64,
    fps_den: i64,
    count: i64,
}

unsafe impl Send for Writer {}

impl Writer {
    pub fn new(path: &Path, w: usize, h: usize, fps_num: i64, fps_den: i64) -> anyhow::Result<Writer> {
        autoreleasepool(|_| unsafe {
            let _ = std::fs::remove_file(path); // ffmpeg -y
            let url = NSURL::fileURLWithPath(&NSString::from_str(
                path.to_str().ok_or_else(|| anyhow::anyhow!("path not UTF-8"))?,
            ));
            let writer = AVAssetWriter::assetWriterWithURL_fileType_error(&url, AVFileTypeMPEG4.unwrap())
                .map_err(|e| anyhow::anyhow!("AVAssetWriter: {}", e.localizedDescription()))?;
            writer.setShouldOptimizeForNetworkUse(true); // -movflags +faststart
            // libx264 -crf 20 has no AVFoundation equivalent; a bit rate of 0.12 bit per
            // pixel gives a similar size for 720p sports footage.
            let bitrate = (w as f64 * h as f64 * fps_num as f64 / fps_den as f64 * 0.12) as i64;
            let compression = dict(&[
                (AVVideoAverageBitRateKey.unwrap(), &NSNumber::new_i64(bitrate)),
                (AVVideoProfileLevelKey.unwrap(), AVVideoProfileLevelH264HighAutoLevel.unwrap()),
                (AVVideoAllowFrameReorderingKey.unwrap(), &NSNumber::new_bool(false)),
            ]);
            let color = dict(&[
                (AVVideoColorPrimariesKey.unwrap(), AVVideoColorPrimaries_ITU_R_709_2.unwrap()),
                (AVVideoTransferFunctionKey.unwrap(), AVVideoTransferFunction_ITU_R_709_2.unwrap()),
                (AVVideoYCbCrMatrixKey.unwrap(), AVVideoYCbCrMatrix_ITU_R_709_2.unwrap()),
            ]);
            let settings = dict(&[
                (AVVideoCodecKey.unwrap(), AVVideoCodecTypeH264.unwrap()),
                (AVVideoWidthKey.unwrap(), &NSNumber::new_usize(w)),
                (AVVideoHeightKey.unwrap(), &NSNumber::new_usize(h)),
                (AVVideoCompressionPropertiesKey.unwrap(), &compression),
                (AVVideoColorPropertiesKey.unwrap(), &color),
            ]);
            let input = AVAssetWriterInput::assetWriterInputWithMediaType_outputSettings(
                AVMediaTypeVideo.unwrap(),
                Some(&settings),
            );
            input.setExpectsMediaDataInRealTime(false);
            // time scale fps_num * 512 (like FFmpeg's mp4 muxer, e.g. 15360 for 30 fps):
            // with the default 600, AVFoundation reads nominalFrameRate 30.0000019 back
            let ts: i64 = if fps_num * 512 <= i32::MAX as i64 { fps_num * 512 } else { fps_num };
            input.setMediaTimeScale(ts as i32);
            let attrs = dict(&[
                (cf_key(kCVPixelBufferPixelFormatTypeKey), &NSNumber::new_u32(kCVPixelFormatType_32BGRA)),
                (cf_key(kCVPixelBufferWidthKey), &NSNumber::new_usize(w)),
                (cf_key(kCVPixelBufferHeightKey), &NSNumber::new_usize(h)),
            ]);
            let adaptor =
                AVAssetWriterInputPixelBufferAdaptor::assetWriterInputPixelBufferAdaptorWithAssetWriterInput_sourcePixelBufferAttributes(
                    &input,
                    Some(&attrs),
                );
            if !writer.canAddInput(&input) {
                anyhow::bail!("AVAssetWriter: cannot add H.264 input {w}x{h}");
            }
            writer.addInput(&input);
            writer.setMovieTimeScale(ts as i32);
            if !writer.startWriting() {
                anyhow::bail!("AVAssetWriter: {}", writer_error(&writer));
            }
            writer.startSessionAtSourceTime(kCMTimeZero);
            Ok(Writer { writer, input, adaptor, w, h, fps_num, fps_den, count: 0 })
        })
    }

    pub fn write(&mut self, bgr: &[u8]) -> anyhow::Result<()> {
        autoreleasepool(|_| unsafe {
            while !self.input.isReadyForMoreMediaData() {
                if self.writer.status() != AVAssetWriterStatus::Writing {
                    anyhow::bail!("AVAssetWriter: {}", writer_error(&self.writer));
                }
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            let pool = self
                .adaptor
                .pixelBufferPool()
                .ok_or_else(|| anyhow::anyhow!("AVAssetWriter: {}", writer_error(&self.writer)))?;
            let mut pb: *mut CVPixelBuffer = std::ptr::null_mut();
            let r = CVPixelBufferPoolCreatePixelBuffer(None, &pool, NonNull::from(&mut pb));
            if r != kCVReturnSuccess || pb.is_null() {
                anyhow::bail!("CVPixelBufferPoolCreatePixelBuffer: {r}");
            }
            let pb = CFRetained::from_raw(NonNull::new_unchecked(pb));
            CVPixelBufferLockBaseAddress(&pb, CVPixelBufferLockFlags(0));
            let base = CVPixelBufferGetBaseAddress(&pb) as *mut u8;
            let row_bytes = CVPixelBufferGetBytesPerRow(&pb);
            for y in 0..self.h {
                let d = std::slice::from_raw_parts_mut(base.add(y * row_bytes), self.w * 4);
                let s = &bgr[y * self.w * 3..(y + 1) * self.w * 3];
                for (d, s) in d.chunks_exact_mut(4).zip(s.chunks_exact(3)) {
                    d[..3].copy_from_slice(s);
                    d[3] = 255;
                }
            }
            CVPixelBufferUnlockBaseAddress(&pb, CVPixelBufferLockFlags(0));
            // frame i at i / fps: CMTime(i * den, num)
            let t = cmtime_make(self.count * self.fps_den, self.fps_num as i32);
            if !self.adaptor.appendPixelBuffer_withPresentationTime(&pb, t) {
                anyhow::bail!("AVAssetWriter: {}", writer_error(&self.writer));
            }
            self.count += 1;
            Ok(())
        })
    }

    pub fn finish(self) -> anyhow::Result<()> {
        autoreleasepool(|_| unsafe {
            self.input.markAsFinished();
            let block = block2::RcBlock::new(|| {});
            self.writer.finishWritingWithCompletionHandler(&block);
            while self.writer.status() == AVAssetWriterStatus::Writing {
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            if self.writer.status() != AVAssetWriterStatus::Completed {
                return Err(hb_usererr::user_err!(
                    "Videoausgabe ist fehlgeschlagen: {}",
                    writer_error(&self.writer)
                ));
            }
            Ok(())
        })
    }

    pub fn abort(self) {
        unsafe { self.writer.cancelWriting() }
    }
}

fn writer_error(w: &AVAssetWriter) -> String {
    unsafe {
        match w.error() {
            Some(e) => e.localizedDescription().to_string(),
            None => format!("status {:?}", w.status()),
        }
    }
}
