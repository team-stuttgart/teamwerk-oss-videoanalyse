//! The image/video layer of hb: video input/output, image features and drawing. Port of
//! the public API of the Go package `internal/vision` (draw.go, features.go,
//! framesource.go, video.go and the wrappers of bridge.go), so that ported callers can
//! mirror the Go code 1:1 (`vision.CircleAA` → `hb_vision::circle_aa`, ...).
//!
//! This crate adds no algorithms: everything is a re-export of or a thin wrapper over
//! [`hb_cv`] (OpenCV replacement, pixel-exact; `hb_cv::vision` holds the helper ports)
//! and [`hb_video`] (cv::VideoCapture replacement, frame-exact).
//!
//! Type mapping from Go:
//! - `gocv.Mat` → [`MatU8`] (owned; Go's `Close` is `drop`). Functions that return a
//!   new Mat in Go ("caller closes") return it by value.
//! - `color.RGBA` → [`Color`] = `[b, g, r, 0]` (OpenCV's BGR scalar order; build it with
//!   [`bgr`]).
//! - `image.Point` → `(i32, i32)`, `la.Vec2` → `[f64; 2]`.
//!
//! The HighGUI functions (`NamedWindow`, `WaitKeyEx`, `gocv.Window`) are in [`gui`]
//! (minifb instead of OpenCV highgui).

use anyhow::Result;
use hb_usererr::user_err;

pub use hb_cv::{Mat, MatF32, MatF64, MatI32, MatU8};

// draw.go
pub use hb_cv::vision::{
    MARKER_CROSS, MARKER_TILTED_CROSS, circle_aa, copy_into, draw_marker, fill_rect_blend, line,
    line_aa, paste_blend, polylines_aa, polylines_int, pt, rectangle, rectangle_aa, text,
    text_outlined, text_size,
};
// features.go
pub use hb_cv::vision::{
    Features, TRACK_H, TRACK_W, bgr, match_sift, remap, resize_area, sharpness, to_gray,
};
// video.go, framesource.go
pub use hb_video::video::fps_fraction_parts;
pub use hb_video::{FrameSource, Reader, Writer, fps_fraction, limit_denominator, probe, probe_parts, warn_vfr};

pub mod gui;

/// A drawing colour: `[b, g, r, 0]` (Go `color.RGBA`, passed to OpenCV as a BGR scalar).
pub type Color = [u8; 4];

/// `KLTPairs`: corners tracked from `prev` to `cur` (greyscale) with a forward-backward
/// check; returns the matched pixels.
pub fn klt_pairs(prev: &MatU8, cur: &MatU8) -> (Vec<[f64; 2]>, Vec<[f64; 2]>) {
    hb_cv::vision::klt_pairs_vision(prev, cur)
}

/// A greyscale frame prepared for [`klt_pairs_frames`] (pyramid and corners), e.g. ahead
/// in another thread.
pub use hb_cv::KltFrame;

/// Prepares a greyscale frame for [`klt_pairs_frames`].
pub fn klt_frame(gray: &MatU8) -> KltFrame {
    hb_cv::vision::klt_frame_vision(gray)
}

/// [`klt_pairs`] on prepared frames: the same pairs.
pub fn klt_pairs_frames(prev: &KltFrame, cur: &KltFrame) -> (Vec<[f64; 2]>, Vec<[f64; 2]>) {
    hb_cv::vision::klt_pairs_frames_vision(prev, cur)
}

/// `SIFTFeatures`: up to `nfeatures` SIFT features of a greyscale image.
pub fn sift_features(gray: &MatU8, nfeatures: i32) -> Features {
    hb_cv::vision::sift_features_vision(gray, nfeatures)
}

/// `IMWriteJPEG`: writes a JPEG file with the given quality (0..100).
pub fn imwrite_jpeg(path: &str, img: &MatU8, quality: i32) -> Result<()> {
    hb_cv::imwrite_with_quality(path, img, quality.clamp(0, 100) as u8)
        .map_err(|_| user_err!("Bild konnte nicht geschrieben werden: {}", path))
}

/// `IMWritePNG`: writes a PNG file.
pub fn imwrite_png(path: &str, img: &MatU8) -> Result<()> {
    hb_cv::imwrite(path, img).map_err(|_| user_err!("Bild konnte nicht geschrieben werden: {}", path))
}

/// `OpenReader`: opens a video for reading.
pub fn open_reader(path: &str) -> Result<Reader> {
    Reader::open(path)
}

/// `NewFrameSource`: opens a video for random access with an LRU cache of `cache_size`
/// frames (at least 1).
pub fn new_frame_source(path: &str, cache_size: i64) -> Result<FrameSource> {
    FrameSource::new(path, cache_size.max(1) as usize)
}

/// `NewWriter`: starts a w x h H.264 video at the given frame rate. Go pipes into ffmpeg
/// (libx264); hb_video writes natively (AVAssetWriter / Media Foundation), see its docs.
pub fn new_writer(path: &str, w: i64, h: i64, fps: f64) -> Result<Writer> {
    Writer::new(path, w, h, fps)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_and_points() {
        assert_eq!(bgr(1, 2, 3), [1, 2, 3, 0]);
        assert_eq!(pt([1.5, -1.5]), (2, -2));
        assert_eq!(pt([2.49, 0.5]), (2, 1));
        assert_eq!((TRACK_W, TRACK_H), (640, 360));
    }

    #[test]
    fn fps_fraction_reexport() {
        assert_eq!(fps_fraction(29.97002997002997), "30000/1001");
        assert_eq!(fps_fraction_parts(25.0), (25, 1));
    }

    #[test]
    fn imwrite_errors_are_user_errors() {
        let img = MatU8::new(4, 4, 3);
        let e = imwrite_png("/nonexistent-dir/x.png", &img).unwrap_err();
        assert!(hb_usererr::is(&e));
        assert_eq!(e.to_string(), "Bild konnte nicht geschrieben werden: /nonexistent-dir/x.png");
        let d = std::env::temp_dir().join(format!("hb_vision_{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("x.jpg");
        imwrite_jpeg(p.to_str().unwrap(), &img, 90).unwrap();
        assert!(p.exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn open_errors() {
        let e = open_reader("/nonexistent.mp4").err().unwrap();
        assert!(hb_usererr::is(&e));
        assert_eq!(e.to_string(), "Videodatei nicht lesbar: /nonexistent.mp4");
        let e = new_frame_source("/nonexistent.mp4", 4).err().unwrap();
        assert_eq!(e.to_string(), "Videodatei nicht lesbar: /nonexistent.mp4");
        let e = probe("/nonexistent.mp4").unwrap_err();
        assert_eq!(e.to_string(), "Videodatei nicht gefunden: /nonexistent.mp4");
    }
}
