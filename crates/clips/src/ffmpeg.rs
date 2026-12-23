use std::process::{Command, ExitStatus};

use anyhow::{Result, anyhow};

use crate::Segment;

/// Encoder settings of the segments; all segments share them so the concat demuxer can
/// join them without re-encoding.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Encoder {
    /// h264_videotoolbox | libx264
    pub name: String,
    /// constant output rate (the run's nominal rate)
    pub fps: f64,
    pub has_audio: bool,
}

/// Encoders in order of preference: the hardware encoder avoids GPL code (x264).
pub const ENCODERS: [&str; 2] = ["h264_videotoolbox", "libx264"];

/// PickEncoder chooses the first available encoder from the output of `ffmpeg -encoders`.
pub fn pick_encoder(encoders_out: &str) -> Option<String> {
    for e in ENCODERS {
        for line in encoders_out.split('\n') {
            let f: Vec<&str> = line.split_whitespace().collect();
            if f.len() >= 2 && f[1] == e {
                return Some(e.to_string());
            }
        }
    }
    None
}

fn fmt_s(s: f64) -> String {
    format!("{s:.3}")
}

/// SegmentArgs are the ffmpeg arguments that cut [FromS, ToS] out of the video, overlay
/// the PNG (if any) and encode to out.
pub fn segment_args(video: &str, seg: &Segment, overlay_png: &str, enc: &Encoder, out: &str) -> Vec<String> {
    let mut args: Vec<String> = ["-y", "-loglevel", "error"].map(String::from).to_vec();
    args.extend(hb_rundir::ffmpeg_input(video));
    args.push("-ss".into());
    args.push(fmt_s(seg.from_s));
    args.push("-i".into());
    args.push(video.into());
    if !overlay_png.is_empty() {
        args.extend(["-loop", "1", "-i"].map(String::from));
        args.push(overlay_png.into());
        args.extend(
            ["-filter_complex", "[0:v][1:v]overlay=0:0:shortest=1,format=yuv420p[v]", "-map", "[v]"].map(String::from),
        );
    } else {
        args.extend(["-vf", "format=yuv420p", "-map", "0:v:0"].map(String::from));
    }
    args.push("-t".into());
    args.push(fmt_s(seg.duration()));
    args.push("-r".into());
    args.push(hb_gocompat::format_f_shortest(enc.fps));
    match enc.name.as_str() {
        "h264_videotoolbox" => args.extend(["-c:v", "h264_videotoolbox", "-b:v", "8M"].map(String::from)),
        _ => args.extend(["-c:v", "libx264", "-preset", "veryfast", "-crf", "20"].map(String::from)),
    }
    if enc.has_audio {
        args.extend(["-map", "0:a:0", "-c:a", "aac", "-b:a", "128k", "-ar", "48000", "-ac", "2"].map(String::from));
    } else {
        args.push("-an".into());
    }
    args.extend(["-movflags", "+faststart"].map(String::from));
    args.push(out.into());
    args
}

/// ConcatArgs join the segments listed in listFile without re-encoding and add the chapters
/// of the FFMETADATA file.
pub fn concat_args(list_file: &str, chapters_file: &str, out: &str) -> Vec<String> {
    [
        "-y", "-loglevel", "error", "-f", "concat", "-safe", "0", "-i", list_file, "-f", "ffmetadata", "-i",
        chapters_file, "-map", "0", "-map_metadata", "1", "-map_chapters", "1", "-c", "copy", "-movflags",
        "+faststart", out,
    ]
    .map(String::from)
    .to_vec()
}

/// ConcatList is the concat demuxer's list of segment files.
pub fn concat_list(files: &[String]) -> String {
    let mut b = String::new();
    for f in files {
        b.push_str(&format!("file '{}'\n", f.replace('\'', r"'\''")));
    }
    b
}

/// Go's `(*exec.ExitError).Error()` text of a failed process.
fn exit_text(st: ExitStatus) -> String {
    if let Some(c) = st.code() {
        return format!("exit status {c}");
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(s) = st.signal() {
            return format!("signal: {s}");
        }
    }
    st.to_string()
}

/// run executes a tool and returns stdout; stderr goes into the error.
pub(crate) fn run_tool(name: &str, args: &[String]) -> Result<String> {
    let out = match Command::new(name).args(args).output() {
        Ok(o) => o,
        Err(e) => return Err(anyhow!("{name}: {e} ()")),
    };
    if !out.status.success() {
        return Err(anyhow!(
            "{name}: {} ({})",
            exit_text(out.status),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn sargs(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

/// probeDuration returns the container duration of a media file in seconds.
pub(crate) fn probe_duration(path: &str) -> Result<f64> {
    let mut args = hb_rundir::ffmpeg_input(path);
    args.extend(sargs(&["-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", path]));
    let out = run_tool("ffprobe", &args)?;
    let s = out.trim();
    hb_cliutil::parse_float(s)
        .ok_or_else(|| anyhow!("strconv.ParseFloat: parsing {}: invalid syntax", hb_gocompat::quote(s)))
}

/// probeHasAudio reports whether the file has an audio stream.
pub(crate) fn probe_has_audio(path: &str) -> Result<bool> {
    let mut args = hb_rundir::ffmpeg_input(path);
    args.extend(sargs(&["-v", "error", "-select_streams", "a", "-show_entries", "stream=index", "-of", "csv=p=0", path]));
    let out = run_tool("ffprobe", &args)?;
    Ok(!out.trim().is_empty())
}

#[cfg(test)]
mod ffmpeg_tests {
    use super::*;

    pub(crate) const ENCODERS_OUT: &str = " V....D libx264              libx264 H.264
 V....D h264_videotoolbox    VideoToolbox H.264 Encoder (codec h264)
";

    #[test]
    fn test_pick_encoder() {
        assert_eq!(pick_encoder(ENCODERS_OUT).as_deref(), Some("h264_videotoolbox"), "want the hardware encoder");
        assert_eq!(pick_encoder(" V....D libx264  libx264 H.264\n").as_deref(), Some("libx264"), "want libx264");
        assert_eq!(pick_encoder(" V....D mpeg4  MPEG-4\n"), None, "no H.264 encoder must not be accepted");
    }

    #[test]
    fn test_segment_args() {
        let seg = Segment { from_s: 179.2, to_s: 190.2, ..Default::default() };
        let a = segment_args(
            "v.mp4",
            &seg,
            "o.png",
            &Encoder { name: "h264_videotoolbox".into(), fps: 30.0, has_audio: true },
            "s.mp4",
        );
        let j = a.join(" ");
        for want in [
            "-ss 179.200 -i v.mp4",
            "-loop 1 -i o.png",
            "overlay=0:0:shortest=1",
            "-t 11.000 -r 30",
            "-c:v h264_videotoolbox",
            "-map 0:a:0 -c:a aac",
            "s.mp4",
        ] {
            assert!(j.contains(want), "missing {want:?} in {j}");
        }
        let a = segment_args("v.mp4", &seg, "", &Encoder { name: "libx264".into(), fps: 29.97, has_audio: false }, "s.mp4");
        let j = a.join(" ");
        assert!(
            j.contains("-c:v libx264") && j.contains("-an") && !j.contains("overlay") && j.contains("-r 29.97"),
            "libx264 without audio and text: {j}"
        );
        let c = concat_args("l.txt", "c.txt", "out.mp4");
        assert!(c.iter().any(|s| s == "-map_chapters") && c.iter().any(|s| s == "copy"), "concat: {c:?}");
        let files = vec!["/a/seg_01.mp4".to_string(), "/b/it's.mp4".to_string()];
        assert_eq!(concat_list(&files), "file '/a/seg_01.mp4'\nfile '/b/it'\\''s.mp4'\n", "list");
    }
}
