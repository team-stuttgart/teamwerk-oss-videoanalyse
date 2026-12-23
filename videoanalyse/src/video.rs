//! Video decoding with ffmpeg as a child process: raw RGBA frames through a pipe, read by a
//! thread of its own. A seek ends the process and starts a new one at the target time; frames
//! carry a generation number so the UI can drop frames of an old seek.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::mpsc::{Receiver, SyncSender, TryRecvError, TrySendError, channel, sync_channel};
use std::thread;
use std::time::Duration;

/// Frames buffered between decoder and UI.
pub const QUEUE: usize = 8;

/// One decoded frame.
pub struct Frame {
    pub generation: u64,
    /// Presentation time in the original video (seconds).
    pub t: f64,
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

enum Cmd {
    Seek(f64, u64),
}

/// Handle of the decoder thread.
pub struct Decoder {
    cmds: std::sync::mpsc::Sender<Cmd>,
    pub frames: Receiver<Frame>,
    generation: u64,
    pub width: usize,
    pub height: usize,
}

/// Output size: at most `max_w` wide, even dimensions, aspect ratio kept.
pub fn output_size(w: u32, h: u32, max_w: u32) -> (usize, usize) {
    let ow = w.min(max_w).max(2) & !1;
    let oh = ((h as f64 * ow as f64 / w.max(1) as f64).round() as u32).max(2) & !1;
    (ow as usize, oh as usize)
}

/// ffmpeg arguments: decode from `t` with constant rate `fps`, scaled, as raw RGBA on stdout.
/// A part list (change video-parts) is read with the concat demuxer: its times are the
/// timeline of the parts, and playing runs on into the next part without a stop.
pub fn ffmpeg_args(video: &Path, t: f64, fps: f64, w: usize, h: usize) -> Vec<String> {
    let mut args: Vec<String> = vec!["-hide_banner".into(), "-loglevel".into(), "error".into()];
    args.extend(hb_rundir::ffmpeg_input(&video.to_string_lossy()));
    args.extend([
        "-ss".into(),
        format!("{t:.3}"),
        "-i".into(),
        video.to_string_lossy().into_owned(),
        "-an".into(),
        "-sn".into(),
        "-vf".into(),
        format!("fps={fps},scale={w}:{h}"),
        "-f".into(),
        "rawvideo".into(),
        "-pix_fmt".into(),
        "rgba".into(),
        "pipe:1".into(),
    ]);
    args
}

impl Decoder {
    /// Starts the decoder thread for a video of `w`×`h` decoded at `fps`, scaled to at most
    /// `max_w` wide.
    pub fn start(video: PathBuf, fps: f64, w: u32, h: u32, max_w: u32) -> Decoder {
        let (width, height) = output_size(w, h, max_w);
        let (ctx, crx) = channel();
        let (ftx, frx) = sync_channel(QUEUE);
        thread::Builder::new()
            .name("decoder".into())
            .spawn(move || worker(video, fps, width, height, crx, ftx))
            .expect("decoder thread");
        Decoder {
            cmds: ctx,
            frames: frx,
            generation: 0,
            width,
            height,
        }
    }

    /// Seeks to `t`; returns the generation of the frames that follow.
    pub fn seek(&mut self, t: f64) -> u64 {
        self.generation += 1;
        let _ = self.cmds.send(Cmd::Seek(t, self.generation));
        self.generation
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }
}

fn spawn(video: &Path, t: f64, fps: f64, w: usize, h: usize) -> Option<Child> {
    crate::command("ffmpeg")
        .args(ffmpeg_args(video, t, fps, w, h))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()
}

fn stop(child: &mut Option<Child>) {
    if let Some(mut c) = child.take() {
        let _ = c.kill();
        let _ = c.wait();
    }
}

fn worker(video: PathBuf, fps: f64, w: usize, h: usize, cmds: Receiver<Cmd>, frames: SyncSender<Frame>) {
    let mut child: Option<Child> = None;
    let (mut gen_, mut t0, mut i) = (0u64, 0.0f64, 0u64);
    let size = w * h * 4;
    'outer: loop {
        // Latest command wins (several seeks while dragging).
        let mut seek = None;
        loop {
            match cmds.try_recv() {
                Ok(Cmd::Seek(t, g)) => seek = Some((t, g)),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => break 'outer,
            }
        }
        if let Some((t, g)) = seek {
            stop(&mut child);
            child = spawn(&video, t, fps, w, h);
            (gen_, t0, i) = (g, t, 0);
        }
        let Some(c) = child.as_mut() else {
            match cmds.recv() {
                Ok(Cmd::Seek(t, g)) => {
                    child = spawn(&video, t, fps, w, h);
                    (gen_, t0, i) = (g, t, 0);
                    continue;
                }
                Err(_) => break,
            }
        };
        let mut buf = vec![0u8; size];
        let ok = c.stdout.as_mut().is_some_and(|out| out.read_exact(&mut buf).is_ok());
        if !ok {
            stop(&mut child); // end of video or error: wait for the next seek
            continue;
        }
        let mut frame = Frame {
            generation: gen_,
            t: t0 + i as f64 / fps,
            width: w,
            height: h,
            rgba: buf,
        };
        i += 1;
        // Hand the frame over; while the queue is full, keep listening for seeks.
        loop {
            match frames.try_send(frame) {
                Ok(()) => break,
                Err(TrySendError::Disconnected(_)) => break 'outer,
                Err(TrySendError::Full(f)) => {
                    frame = f;
                    match cmds.recv_timeout(Duration::from_millis(5)) {
                        Ok(Cmd::Seek(t, g)) => {
                            stop(&mut child);
                            child = spawn(&video, t, fps, w, h);
                            (gen_, t0, i) = (g, t, 0);
                            continue 'outer;
                        }
                        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                        Err(_) => break 'outer,
                    }
                }
            }
        }
    }
    stop(&mut child);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;
    use std::time::Instant;

    #[test]
    fn size_and_args() {
        assert_eq!(output_size(1280, 720, 960), (960, 540));
        assert_eq!(output_size(640, 360, 960), (640, 360));
        let a = ffmpeg_args(Path::new("/v.mp4"), 182.65, 30.0, 960, 540).join(" ");
        assert!(a.contains("-ss 182.650 -i /v.mp4"), "{a}");
        assert!(
            a.contains("-vf fps=30,scale=960:540 -f rawvideo -pix_fmt rgba pipe:1"),
            "{a}"
        );
    }

    /// Decodes a generated test video: frame size, time stamps and a seek with a new
    /// generation. Skipped without ffmpeg.
    #[test]
    fn decode_and_seek() {
        if Command::new("ffmpeg").arg("-version").output().is_err() {
            eprintln!("ffmpeg fehlt, Test übersprungen");
            return;
        }
        let dir = std::env::temp_dir().join(format!("spielwerk-video-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let video = dir.join("t.mp4");
        let st = Command::new("ffmpeg")
            .args([
                "-loglevel",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "testsrc=size=320x180:rate=30:duration=4",
            ])
            .args(["-c:v", "libx264", "-g", "15", "-pix_fmt", "yuv420p"])
            .arg(&video)
            .status()
            .unwrap();
        assert!(st.success());
        let mut d = Decoder::start(video, 30.0, 320, 180, 960);
        let g = d.seek(0.0);
        let f = d.frames.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(
            (f.generation, f.width, f.height, f.rgba.len()),
            (g, 320, 180, 320 * 180 * 4)
        );
        assert!(f.t.abs() < 1e-9);
        let f2 = d.frames.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!((f2.t - 1.0 / 30.0).abs() < 1e-9);
        let start = Instant::now();
        let g2 = d.seek(2.5);
        let f = loop {
            let f = d.frames.recv_timeout(Duration::from_secs(5)).unwrap();
            if f.generation == g2 {
                break f;
            }
        };
        assert!((f.t - 2.5).abs() < 1e-9);
        assert!(
            start.elapsed() < Duration::from_secs(2),
            "seek took {:?}",
            start.elapsed()
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
