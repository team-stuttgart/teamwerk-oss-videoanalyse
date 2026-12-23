//! Video input/output of hb (Go: the video parts of internal/vision, i.e. video.go,
//! framesource.go and the cv::VideoCapture bridge): frame reading with container
//! timestamps and seeking, probing, H.264 writing. No OpenCV and no external processes
//! on macOS and Windows.
//!
//! Backends (see [`capture`]):
//! - macOS: AVFoundation, a port of OpenCV's own CAP_AVFOUNDATION backend; frames,
//!   timestamps and frame counters are identical to what the Go tool gets (golden tests).
//! - Windows: Media Foundation (IMFSourceReader / IMFSinkWriter). UNTESTED.
//! - other platforms: external ffmpeg / ffprobe processes.

pub mod capture;
mod emul;
pub mod framesource;
pub mod mp4;
pub mod video;

#[cfg(target_os = "macos")]
mod avf;
#[cfg(not(target_os = "windows"))]
pub mod ffmpeg;
#[cfg(target_os = "windows")]
mod mf;

pub use capture::Capture;
pub use framesource::FrameSource;
pub use video::{Reader, Writer, container_rates, fps_fraction, limit_denominator, probe, probe_parts, warn_vfr};
