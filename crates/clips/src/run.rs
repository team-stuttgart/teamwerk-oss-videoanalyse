use std::fs;
use std::path::Path;

use anyhow::Result;
use hb_gocompat::{clean_path, join_path};
use hb_usererr::user_err;

use crate::ffmpeg::{probe_duration, probe_has_audio, run_tool};
use crate::{
    Encoder, Filter, chapters, concat_args, concat_list, file_name, pick_encoder, plan, read_scenes, render_overlay,
    segment_args, select, vtt, write_png,
};

/// Options of hb clips.
#[derive(Debug, Clone, Default)]
pub struct Options {
    pub filter: Filter,
    /// lead-in before start_s
    pub before_s: f64,
    /// lead-out after end_s
    pub after_s: f64,
    /// output file (compilation) or directory (single); "" = DIR/clips/...
    pub out: String,
    /// one file per scene
    pub single: bool,
    /// no overlay
    pub no_text: bool,
    /// original video; "" = path from run.json
    pub video: String,
    /// for tests: output of `ffmpeg -encoders` (empty = ask ffmpeg)
    pub encoders_output: String,
}

/// exec.LookPath: the file name of an executable named file in the directories of $PATH.
fn look_path(file: &str) -> Option<String> {
    let is_exec = |p: &Path| -> bool {
        let Ok(m) = fs::metadata(p) else { return false };
        if m.is_dir() {
            return false;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            m.permissions().mode() & 0o111 != 0
        }
        #[cfg(not(unix))]
        {
            true
        }
    };
    let exts: Vec<String> = if cfg!(windows) {
        let pe = std::env::var("PATHEXT").unwrap_or_else(|_| ".com;.exe;.bat;.cmd".into());
        pe.split(';').filter(|e| !e.is_empty()).map(|e| e.to_ascii_lowercase()).collect()
    } else {
        vec![String::new()]
    };
    if file.contains('/') || (cfg!(windows) && file.contains('\\')) {
        return exts.iter().map(|e| format!("{file}{e}")).find(|p| is_exec(Path::new(p)));
    }
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        let dir = if dir.as_os_str().is_empty() { ".".into() } else { dir };
        for e in &exts {
            let p = dir.join(format!("{file}{e}"));
            if is_exec(&p) {
                return Some(p.to_string_lossy().into_owned());
            }
        }
    }
    None
}

/// filepath.Dir
fn dir_of(p: &str) -> String {
    let i = p.rfind(|c| c == '/' || (cfg!(windows) && c == '\\')).map(|i| i + 1).unwrap_or(0);
    clean_path(&p[..i])
}

/// filepath.Ext
fn ext_of(p: &str) -> &str {
    for (i, c) in p.char_indices().rev() {
        if c == '/' || (cfg!(windows) && c == '\\') {
            break;
        }
        if c == '.' {
            return &p[i..];
        }
    }
    ""
}

fn sargs(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

/// Run executes hb clips and returns the written files.
pub fn run(run_dir: &str, opt: &Options) -> Result<Vec<String>> {
    let r = hb_rundir::load(run_dir)?;
    let scenes_json = r.scenes_json().to_string_lossy().into_owned();
    let all = read_scenes(&scenes_json)?;
    let sel = select(&all, &opt.filter);
    if sel.is_empty() {
        return Err(user_err!(
            "Keine Szene passt zu den Filtern ({}); {} Szenen in {}",
            opt.filter,
            all.len(),
            scenes_json
        ));
    }
    for tool in ["ffmpeg", "ffprobe"] {
        if look_path(tool).is_none() {
            return Err(user_err!("{tool} nicht gefunden (wird für den Export benötigt)."));
        }
    }
    let mut video = r.video.path.clone();
    if !opt.video.is_empty() {
        video = opt.video.clone();
    }
    if fs::metadata(&video).is_err() {
        return Err(user_err!("Originalvideo nicht gefunden: {video} (anderen Ort mit --video angeben)"));
    }
    if let Some(part) = hb_rundir::missing_part(&video) {
        return Err(user_err!("Video fehlt: {part}"));
    }
    let mut enc_out = opt.encoders_output.clone();
    if enc_out.is_empty() {
        enc_out = run_tool("ffmpeg", &sargs(&["-hide_banner", "-encoders"]))?;
    }
    let Some(name) = pick_encoder(&enc_out) else {
        return Err(user_err!("ffmpeg kann kein H.264 kodieren (weder h264_videotoolbox noch libx264)."));
    };
    let audio = probe_has_audio(&video)?;
    let video_s = probe_duration(&video)?;
    let mut fps = r.video.fps_nominal;
    if fps <= 0.0 {
        fps = 30.0;
    }
    let enc = Encoder { name: name.clone(), fps, has_audio: audio };
    let segs = plan(&sel, opt.before_s, opt.after_s, video_s);

    let tmp_dir = tempfile::Builder::new().prefix("hb-clips-").tempdir()?;
    let tmp = tmp_dir.path().to_string_lossy().into_owned();

    let mut out_dir = join_path(run_dir, "clips");
    let mut compilation = join_path(&out_dir, &format!("{}.mp4", opt.filter.name()));
    if !opt.out.is_empty() {
        if opt.single {
            out_dir = opt.out.clone();
        } else {
            compilation = opt.out.clone();
            out_dir = dir_of(&opt.out);
        }
    }
    fs::create_dir_all(&out_dir)?;

    println!(
        "Export: {} Szenen ({}), Encoder {}, {}",
        segs.len(),
        opt.filter,
        name,
        if audio { "mit Ton" } else { "ohne Ton" }
    );
    let mut files: Vec<String> = Vec::new();
    let mut durs: Vec<f64> = Vec::new();
    for (i, seg) in segs.iter().enumerate() {
        let mut png = String::new();
        if !opt.no_text {
            let img = render_overlay(r.video.width, r.video.height, &seg.scene.label(), &seg.scene.game_time)?;
            png = join_path(&tmp, &format!("overlay_{:02}.png", i + 1));
            write_png(&png, &img)?;
        }
        let mut out = join_path(&tmp, &format!("seg_{:02}.mp4", i + 1));
        if opt.single {
            out = join_path(&out_dir, &file_name(i, &seg.scene));
        }
        run_tool("ffmpeg", &segment_args(&video, seg, &png, &enc, &out))?;
        let d = probe_duration(&out)?;
        println!(
            "  {:2}/{}  {}  {:6.1}–{:6.1} s  {:<30} {:5.1} s",
            i + 1,
            segs.len(),
            seg.scene.game_time,
            seg.from_s,
            seg.to_s,
            seg.scene.label(),
            d
        );
        files.push(out);
        durs.push(d);
    }
    if opt.single {
        println!("{} Clips -> {}", files.len(), out_dir);
        return Ok(files);
    }

    let (list, chapters_file) = (join_path(&tmp, "list.txt"), join_path(&tmp, "chapters.txt"));
    fs::write(&list, concat_list(&files))?;
    fs::write(&chapters_file, chapters(&segs, &durs))?;
    run_tool("ffmpeg", &concat_args(&list, &chapters_file, &compilation))?;
    let vtt_path = format!("{}.vtt", &compilation[..compilation.len() - ext_of(&compilation).len()]);
    fs::write(&vtt_path, vtt(&segs, &durs))?;
    let mut total = 0.0;
    for d in &durs {
        total += d;
    }
    println!("Zusammenschnitt {:.1} s, {} Kapitel -> {}\nUntertitel -> {}", total, segs.len(), compilation, vtt_path);
    Ok(vec![compilation, vtt_path])
}

#[cfg(test)]
mod run_tests {
    use super::*;
    use hb_rundir::VideoInfo;

    fn new_run(scenes_json: &str) -> (tempfile::TempDir, String) {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().to_string_lossy().into_owned();
        hb_rundir::create(
            &dir,
            VideoInfo {
                path: join_path(&dir, "v.mp4"),
                width: 1280,
                height: 720,
                fps: 30.0,
                fps_nominal: 30.0,
                ..Default::default()
            },
            None,
            None,
        )
        .unwrap();
        if !scenes_json.is_empty() {
            fs::write(join_path(&dir, "scenes.json"), scenes_json).unwrap();
        }
        (d, dir)
    }

    const ONE_GOAL: &str = r#"{"format_version":1,"scenes":[{"id":1,"kind":"tor","side":"heim","start_s":10,"end_s":21,"title":"Tor Heim #8 · 2:1","game_time":"02:55","players":[{"number":8,"role":"schuetze"}]}]}"#;

    /// Error cases that need no ffmpeg run: missing scenes.json, empty selection, no ffmpeg.
    #[test]
    fn test_run_errors() {
        let (_d, dir) = new_run("");
        let err = run(&dir, &Options::default()).unwrap_err();
        assert!(hb_usererr::is(&err) && err.to_string().contains("hb scenes"), "missing scenes.json: {err}");
        let (_d, dir) = new_run(ONE_GOAL);
        let opt = Options { filter: Filter { kinds: vec!["7m".into()], ..Default::default() }, ..Default::default() };
        let err = run(&dir, &opt).unwrap_err();
        assert!(hb_usererr::is(&err) && err.to_string().contains("Art 7m"), "empty selection: {err}");
        let empty = tempfile::tempdir().unwrap();
        let old = std::env::var_os("PATH");
        // SAFETY: no other test of this crate reads PATH or spawns processes.
        unsafe { std::env::set_var("PATH", empty.path()) };
        let (_d, dir) = new_run(ONE_GOAL);
        let res = run(&dir, &Options::default());
        match old {
            Some(p) => unsafe { std::env::set_var("PATH", p) },
            None => unsafe { std::env::remove_var("PATH") },
        }
        let err = res.unwrap_err();
        assert!(hb_usererr::is(&err) && err.to_string().contains("ffmpeg nicht gefunden"), "without ffmpeg: {err}");
    }

    #[test]
    fn test_path_helpers() {
        assert_eq!(dir_of("a/b/c.mp4"), "a/b");
        assert_eq!(dir_of("c.mp4"), ".");
        assert_eq!(dir_of("/c.mp4"), "/");
        assert_eq!(ext_of("a.b/c.mp4"), ".mp4");
        assert_eq!(ext_of("a.b/c"), "");
    }
}
