//! Analysis archive for TeamWERK (change teamwerk-analyse): the files the viewer shows, packed
//! into one ZIP that TeamWERK keeps at the game's video, and unpacked again into a game folder.
//!
//! The list of names is the same as on the server (`analysisFiles` in teamwerk-oss,
//! internal/videos/analysis_archive.go): whoever extends one side extends both. Nothing with
//! names goes out: match.json is reduced to sides and back numbers, events.csv (names from the
//! match report) stays home, and run.json loses the local video path.

use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::path::Path;
use std::time::SystemTime;

use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use hb_events::MatchFile;
use hb_gocompat::join_path;

/// format_version of manifest.json; TeamWERK accepts only this one.
pub const ANALYSIS_FORMAT: i64 = 1;

/// Files of an analysis archive besides `stats/<name>.csv`.
pub const ANALYSIS_FILES: &[&str] = &[
    "manifest.json",
    "match.json",
    "run.json",
    "calibration.json",
    "keyframes.json",
    "annotations.json",
    "teams.json",
    "teams_colors.json",
    "tracks.csv",
    "poses.csv",
    "ball.csv",
    "ball_sam3.csv",
    "flights.json",
    "scoreboard.csv",
    "scoreboard.json",
    "goals.json",
    "phases.json",
    "scenes.json",
    "scene_edits.json",
    "number_edits.json",
    "segments.json",
];

/// Marker of a game whose analysis came from TeamWERK: the manifest of the loaded archive.
pub const LOADED_MARKER: &str = "teamwerk_analysis.json";

/// Limits of the server (100 MB archive, 400 MB unpacked).
pub const MAX_ARCHIVE: u64 = 100 << 20;
pub const MAX_UNPACKED: u64 = 400 << 20;

/// Files that must be there before an analysis can go to TeamWERK.
const REQUIRED: &[&str] = &["run.json", "scenes.json", "tracks.csv"];

/// manifest.json of an archive.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    pub format_version: i64,
    pub spielwerk_version: String,
    pub created_at: String,
    /// frames and frame rate of the whole timeline (all parts)
    pub video_frames: i64,
    pub fps: f64,
    /// a game from several videos (change video-parts): its TeamWERK videos in order; the
    /// analysis lies at the first. Empty for one video.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<ManifestPart>,
}

/// One video of a game from several parts.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ManifestPart {
    pub video_id: i64,
    pub video_frames: i64,
}

/// Camera segments of a game from several parts (change video-parts): `cam<k>/` with these
/// files, k from 1 to 99. Same list on the server (teamwerk-oss, analysis_archive.go).
pub const SEGMENT_FILES: &[&str] = &["calibration.json", "keyframes.json", "annotations.json", "scoreboard.json"];

/// cam<k>/<file> with k in 1..=99 and a file of SEGMENT_FILES.
fn segment_name(name: &str) -> bool {
    let Some(rest) = name.strip_prefix("cam") else { return false };
    let Some((k, file)) = rest.split_once('/') else { return false };
    !k.is_empty()
        && k.len() <= 2
        && !k.starts_with('0')
        && k.bytes().all(|b| b.is_ascii_digit())
        && SEGMENT_FILES.contains(&file)
}

/// A packed archive.
#[derive(Debug, Clone)]
pub struct Packed {
    pub path: String,
    pub size: u64,
    pub sha256: String,
}

/// stats/<name>.csv with name of a-z and _.
fn stats_name(name: &str) -> bool {
    let Some(rest) = name.strip_prefix("stats/") else {
        return false;
    };
    let Some(stem) = rest.strip_suffix(".csv") else {
        return false;
    };
    !stem.is_empty() && stem.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
}

/// Whether name may be an entry of an analysis archive.
pub fn allowed_analysis_file(name: &str) -> bool {
    ANALYSIS_FILES.contains(&name) || stats_name(name) || segment_name(name)
}

/// Whether the game has what an archive needs (analysis done far enough to show it).
pub fn analysis_ready(dir: &str) -> bool {
    REQUIRED.iter().all(|f| Path::new(&join_path(dir, f)).is_file())
}

/// The files of dir that would go into the archive (without manifest), sorted.
fn local_files(dir: &str) -> Vec<String> {
    let mut out: Vec<String> = ANALYSIS_FILES
        .iter()
        .filter(|n| **n != "manifest.json" && Path::new(&join_path(dir, n)).is_file())
        .map(|n| n.to_string())
        .collect();
    if let Ok(Some(segs)) = hb_rundir::Segments::load(dir) {
        for s in segs.segments.iter().filter(|s| s.cam > 0) {
            for f in SEGMENT_FILES {
                let name = format!("cam{}/{f}", s.cam);
                if Path::new(&join_path(dir, &name)).is_file() {
                    out.push(name);
                }
            }
        }
    }
    if let Ok(rd) = fs::read_dir(join_path(dir, "stats")) {
        for e in rd.flatten() {
            let name = format!("stats/{}", e.file_name().to_string_lossy());
            if stats_name(&name) && e.path().is_file() {
                out.push(name);
            }
        }
    }
    out.sort();
    out
}

/// Whether one of the analysis files changed after `since` (the last upload or load).
/// match.json and run.json do not count: they also change with an import, a chosen video or
/// the remembered state of the upload itself.
pub fn changed_since(dir: &str, since: SystemTime) -> bool {
    local_files(dir)
        .iter()
        .filter(|n| *n != "match.json" && *n != "run.json")
        .any(|n| {
            fs::metadata(join_path(dir, n))
                .and_then(|m| m.modified())
                .is_ok_and(|t| t > since)
        })
}

/// match.json without names: sides, back numbers, teams, date, half length, bench side.
fn anonymous_match(dir: &str) -> Result<Vec<u8>> {
    let b = fs::read(join_path(dir, "match.json")).context("match.json lesen")?;
    let m = MatchFile::from_json(&b).context("match.json lesen")?;
    let mut out = MatchFile {
        home: m.home,
        guest: m.guest,
        date: m.date,
        team: m.team,
        half_minutes: m.half_minutes,
        bench_side: m.bench_side,
        ..Default::default()
    };
    // roster from the lineup if it is missing (older files)
    out.roster = m.roster.or_else(|| {
        m.lineup.map(|l| {
            let mut tmp = MatchFile::default();
            tmp.set_lineup(l);
            tmp.roster.unwrap_or_default()
        })
    });
    Ok(serde_json::to_vec_pretty(&out)?)
}

/// run.json without the local video path (it names the user's folders).
fn anonymous_run(dir: &str) -> Result<(Vec<u8>, i64, f64)> {
    let b = fs::read(join_path(dir, "run.json")).context("run.json lesen")?;
    let mut v: serde_json::Value = serde_json::from_slice(&b).context("run.json lesen")?;
    let frames = v["video"]["frame_count"].as_i64().unwrap_or(0);
    let fps = v["video"]["fps"].as_f64().unwrap_or(0.0);
    if let Some(video) = v.get_mut("video").and_then(|x| x.as_object_mut()) {
        video.insert("path".into(), serde_json::Value::String(String::new()));
    }
    Ok((serde_json::to_vec_pretty(&v)?, frames, fps))
}

/// sha256 of a file as lower-case hex.
pub fn sha256_file(path: &str) -> Result<String> {
    let mut f = fs::File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex::encode(h.finalize()))
}

/// The frames of each part of a game from several videos (empty for one video).
pub fn part_frames(dir: &str) -> Vec<i64> {
    hb_rundir::load(dir).ok().and_then(|r| r.parts()).map(|p| p.parts.iter().map(|x| x.frames).collect()).unwrap_or_default()
}

/// Packs the analysis of dir into out (written as out.part, then renamed). Entries are sorted
/// and carry a fixed time (no local clock in the archive). `video_ids`: for a game from several
/// videos the TeamWERK video of each part, in order (change video-parts).
pub fn pack_analysis(dir: &str, out: &str, version: &str, video_ids: &[i64]) -> Result<Packed> {
    let frames_per_part = part_frames(dir);
    if frames_per_part.len() != video_ids.len() && !(frames_per_part.is_empty() && video_ids.len() <= 1) {
        bail!("{} Videos in TeamWERK für {} Teile", video_ids.len(), frames_per_part.len().max(1));
    }
    if !analysis_ready(dir) {
        bail!("Analyse unvollständig: Szenen und Spielerwege fehlen noch");
    }
    let (run, frames, fps) = anonymous_run(dir)?;
    if frames <= 0 || fps <= 0.0 {
        bail!("run.json: Bildanzahl oder Bildrate des Videos fehlt");
    }
    let manifest = Manifest {
        format_version: ANALYSIS_FORMAT,
        spielwerk_version: version.to_string(),
        created_at: chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string(),
        video_frames: frames,
        fps,
        parts: frames_per_part
            .iter()
            .zip(video_ids)
            .map(|(&f, &id)| ManifestPart { video_id: id, video_frames: f })
            .collect(),
    };
    let files = local_files(dir);
    let mut unpacked: u64 = 0;
    for n in &files {
        unpacked += fs::metadata(join_path(dir, n)).map(|m| m.len()).unwrap_or(0);
    }
    if unpacked > MAX_UNPACKED {
        bail!(
            "Analyse zu groß: {} MB (höchstens {} MB)",
            unpacked >> 20,
            MAX_UNPACKED >> 20
        );
    }

    let part = format!("{out}.part");
    let res = (|| -> Result<()> {
        let f = fs::File::create(&part).with_context(|| format!("{part} anlegen"))?;
        let mut zw = zip::ZipWriter::new(std::io::BufWriter::new(f));
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .last_modified_time(zip::DateTime::default())
            .unix_permissions(0o644);
        let mut names: Vec<String> = files.clone();
        names.push("manifest.json".into());
        names.sort();
        for n in &names {
            zw.start_file(n.as_str(), opts)?;
            match n.as_str() {
                "manifest.json" => zw.write_all(&serde_json::to_vec_pretty(&manifest)?)?,
                "match.json" => zw.write_all(&anonymous_match(dir)?)?,
                "run.json" => zw.write_all(&run)?,
                _ => {
                    let mut src = fs::File::open(join_path(dir, n)).with_context(|| format!("{n} lesen"))?;
                    std::io::copy(&mut src, &mut zw)?;
                }
            }
        }
        zw.finish()?.flush()?;
        Ok(())
    })();
    if let Err(e) = res {
        let _ = fs::remove_file(&part);
        return Err(e);
    }
    let size = fs::metadata(&part)?.len();
    if size > MAX_ARCHIVE {
        let _ = fs::remove_file(&part);
        bail!("Archiv zu groß: {} MB (höchstens {} MB)", size >> 20, MAX_ARCHIVE >> 20);
    }
    let sha256 = sha256_file(&part)?;
    fs::rename(&part, out).with_context(|| format!("{out} anlegen"))?;
    Ok(Packed {
        path: out.to_string(),
        size,
        sha256,
    })
}

/// Checks every entry of an archive before anything is written: names from the list, plain
/// files, sizes within the limits, a manifest of the known format.
fn check_archive<R: Read + std::io::Seek>(za: &mut zip::ZipArchive<R>) -> Result<Manifest> {
    let mut total: u64 = 0;
    let mut manifest = None;
    for i in 0..za.len() {
        let mut e = za.by_index(i)?;
        let name = e.name().to_string();
        if !allowed_analysis_file(&name) || name.contains("..") || name.contains('\\') {
            bail!("Archiv enthält einen nicht erlaubten Eintrag: {name}");
        }
        if !e.is_file() || e.unix_mode().is_some_and(|m| m & 0o170000 == 0o120000) {
            bail!("Archiv enthält keinen normalen Eintrag: {name}");
        }
        total += e.size();
        if total > MAX_UNPACKED {
            bail!("Archiv entpackt zu groß");
        }
        if name == "manifest.json" {
            let mut b = Vec::new();
            (&mut e).take(1 << 20).read_to_end(&mut b)?;
            let m: Manifest = serde_json::from_slice(&b).context("manifest.json lesen")?;
            manifest = Some(m);
        }
    }
    let m = manifest.ok_or_else(|| anyhow!("Archiv ohne manifest.json"))?;
    if m.format_version != ANALYSIS_FORMAT {
        bail!(
            "Analyse im Format {} (diese Version kennt {})",
            m.format_version,
            ANALYSIS_FORMAT
        );
    }
    Ok(m)
}

/// Whether the game in dir has the videos the analysis was computed on: as many parts with the
/// same frames (a game from several videos), or one video for an analysis of one.
fn check_parts(m: &Manifest, dir: &str) -> Result<()> {
    let local = part_frames(dir);
    let theirs: Vec<i64> = m.parts.iter().map(|p| p.video_frames).collect();
    if theirs.is_empty() && local.is_empty() {
        return Ok(());
    }
    if theirs.len() != local.len() {
        if theirs.is_empty() {
            bail!("Diese Analyse gehört zu einem Video, das Spiel hier hat {} Teile", local.len());
        }
        bail!(
            "Diese Analyse gehört zu {} Videos: das Spiel mit allen {} Videos aus TeamWERK laden",
            theirs.len(),
            theirs.len()
        );
    }
    for (i, (a, b)) in theirs.iter().zip(&local).enumerate() {
        // one frame more or less: AVFoundation counts the last frame, ffprobe does not
        if (a - b).abs() > 1 {
            bail!("Teil {} hat hier {b} Bilder, in der Analyse {a}: anderes Video?", i + 1);
        }
    }
    Ok(())
}

/// Unpacks an archive into the game folder dir. Everything is checked and extracted into a
/// temporary folder first, then moved into place: a bad archive writes nothing. match.json and
/// run.json are merged: the local names (from TeamWERK, with the rights of who loads) and the
/// local video stay, the archive adds bench side, numbers and the analysis settings.
pub fn unpack_analysis(archive: &str, dir: &str) -> Result<Manifest> {
    let f = fs::File::open(archive).with_context(|| format!("{archive} öffnen"))?;
    let mut za = zip::ZipArchive::new(std::io::BufReader::new(f)).context("kein gültiges Analyse-Archiv")?;
    let manifest = check_archive(&mut za)?;
    check_parts(&manifest, dir)?;

    let tmp = join_path(dir, ".teamwerk-analyse.tmp");
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(join_path(&tmp, "stats"))?;
    let res = (|| -> Result<Vec<String>> {
        let mut names = Vec::new();
        let mut budget = MAX_UNPACKED;
        for i in 0..za.len() {
            let mut e = za.by_index(i)?;
            let name = e.name().to_string();
            let dst = join_path(&tmp, &name);
            if let Some(parent) = Path::new(&dst).parent() {
                fs::create_dir_all(parent)?;
            }
            let mut out = fs::File::create(&dst).with_context(|| format!("{name} schreiben"))?;
            let n = std::io::copy(&mut (&mut e).take(budget + 1), &mut out)?;
            if n > budget {
                bail!("Archiv entpackt zu groß");
            }
            budget -= n;
            names.push(name);
        }
        Ok(names)
    })();
    let names = match res {
        Ok(n) => n,
        Err(e) => {
            let _ = fs::remove_dir_all(&tmp);
            return Err(e);
        }
    };

    let res = (|| -> Result<()> {
        fs::create_dir_all(join_path(dir, "stats"))?;
        for name in &names {
            let src = join_path(&tmp, name);
            match name.as_str() {
                "manifest.json" => fs::rename(&src, join_path(dir, LOADED_MARKER))?,
                "match.json" => merge_match(dir, &src)?,
                "run.json" => merge_run(dir, &src)?,
                _ => {
                    let dst = join_path(dir, name);
                    if let Some(parent) = Path::new(&dst).parent() {
                        fs::create_dir_all(parent)?;
                    }
                    fs::rename(&src, dst)?
                }
            }
        }
        Ok(())
    })();
    let _ = fs::remove_dir_all(&tmp);
    res?;
    Ok(manifest)
}

/// Takes bench side and numbers from the archive where the local match.json has none.
fn merge_match(dir: &str, src: &str) -> Result<()> {
    let theirs = MatchFile::from_json(&fs::read(src)?).context("match.json im Archiv")?;
    let local_path = join_path(dir, "match.json");
    let mut m = match fs::read(&local_path) {
        Ok(b) => MatchFile::from_json(&b).context("match.json lesen")?,
        Err(_) => MatchFile {
            home: theirs.home.clone(),
            guest: theirs.guest.clone(),
            ..Default::default()
        },
    };
    if m.bench_side.is_empty() {
        m.bench_side = theirs.bench_side.clone();
    }
    if let Some(r) = theirs.roster {
        let mine = m.roster.get_or_insert_with(BTreeMap::new);
        for (side, nums) in r {
            if mine.get(&side).is_none_or(|n| n.as_ref().is_none_or(|v| v.is_empty())) {
                mine.insert(side, nums);
            }
        }
    }
    hb_events::write_match_file(dir, &m)
}

/// The archive's run.json with the local video file. The video block stays the archive's:
/// width and height are the pixel space of calibration, tracks and poses (the original video),
/// also when the local video is the smaller copy TeamWERK made of it.
fn merge_run(dir: &str, src: &str) -> Result<()> {
    let mut theirs: serde_json::Value = serde_json::from_slice(&fs::read(src)?).context("run.json im Archiv")?;
    let local_path = join_path(dir, "run.json");
    if let Ok(b) = fs::read(&local_path)
        && let Ok(mine) = serde_json::from_slice::<serde_json::Value>(&b)
        && let Some(p) = mine["video"]["path"].as_str().filter(|p| !p.is_empty())
        && let Some(v) = theirs.get_mut("video").and_then(|v| v.as_object_mut())
    {
        v.insert("path".into(), serde_json::Value::String(p.to_string()));
    }
    fs::write(&local_path, serde_json::to_vec_pretty(&theirs)?)?;
    Ok(())
}

/// The size to keep in run.json for a new video file: for an analysis from TeamWERK the
/// size it was computed in, if the new file has the same aspect (a scaled copy); else the
/// file's own.
pub fn analysis_size(dir: &str, old: (i64, i64), new: (i64, i64)) -> (i64, i64) {
    let (ow, oh, nw, nh) = (old.0 as f64, old.1 as f64, new.0 as f64, new.1 as f64);
    if !loaded_from_teamwerk(dir) || ow <= 0.0 || oh <= 0.0 || nw <= 0.0 || nh <= 0.0 {
        return new;
    }
    if ((ow / oh) / (nw / nh) - 1.0).abs() > 0.01 {
        return new;
    }
    old
}

/// Whether the analysis of dir was loaded from TeamWERK and not computed here.
pub fn loaded_from_teamwerk(dir: &str) -> bool {
    Path::new(&join_path(dir, LOADED_MARKER)).is_file() && !Path::new(&join_path(dir, "detections.csv")).is_file()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(dir: &str, name: &str, body: &str) {
        let p = join_path(dir, name);
        if let Some(parent) = Path::new(&p).parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(p, body).unwrap();
    }

    /// A finished game with names in match.json and events.csv and a local video path.
    fn game() -> tempfile::TempDir {
        let t = tempfile::tempdir().unwrap();
        let d = t.path().to_str().unwrap();
        write(
            d,
            "run.json",
            r#"{"format_version":1,"video":{"path":"/Users/max/SpielWERK/video.mp4","frame_count":90000,"fps":25}}"#,
        );
        write(
            d,
            "match.json",
            r#"{"home":"Heim","guest":"Gast","date":"2026-12-05","bench_side":"nah",
                "lineup":{"heim":[{"number":7,"name":"Max Mustermann"}],"gast":[{"number":12,"name":"Erika Musterfrau"}]}}"#,
        );
        write(d, "scenes.json", "[]");
        write(d, "tracks.csv", "frame,track,x,y\n1,1,2.5,3.5\n");
        write(d, "events.csv", "seq,name\n1,Max Mustermann\n");
        write(d, "detections.csv", "x");
        write(d, "jerseys.json", "{}");
        write(d, "stats/players.csv", "side,number\nheim,7\n");
        write(d, "stats/heatmap_heim.png", "png");
        t
    }

    fn entries(path: &str) -> Vec<String> {
        let za = zip::ZipArchive::new(fs::File::open(path).unwrap()).unwrap();
        let mut v: Vec<String> = za.file_names().map(|s| s.to_string()).collect();
        v.sort();
        v
    }

    fn entry(path: &str, name: &str) -> String {
        let mut za = zip::ZipArchive::new(fs::File::open(path).unwrap()).unwrap();
        let mut s = String::new();
        za.by_name(name).unwrap().read_to_string(&mut s).unwrap();
        s
    }

    #[test]
    fn names_match_the_server_list() {
        // the same list as analysisFiles in teamwerk-oss (internal/videos/analysis_archive.go)
        assert_eq!(ANALYSIS_FILES.len(), 21);
        assert!(allowed_analysis_file("stats/players.csv"));
        assert!(allowed_analysis_file("cam1/calibration.json") && allowed_analysis_file("cam12/keyframes.json"));
        for bad in ["cam0/calibration.json", "cam01/calibration.json", "cam100/calibration.json", "cam1/poses.csv", "cam/calibration.json"] {
            assert!(!allowed_analysis_file(bad), "{bad}");
        }
        for bad in [
            "events.csv",
            "detections.csv",
            "stats/heat.png",
            "stats/Players.csv",
            "sub/tracks.csv",
            "../x.csv",
        ] {
            assert!(!allowed_analysis_file(bad), "{bad}");
        }
    }

    #[test]
    fn pack_contains_only_listed_files() {
        let g = game();
        let d = g.path().to_str().unwrap();
        let out = join_path(d, "a.zip");
        let p = pack_analysis(d, &out, "0.9.0", &[]).unwrap();
        assert_eq!(p.sha256.len(), 64);
        assert_eq!(
            entries(&out),
            [
                "manifest.json",
                "match.json",
                "run.json",
                "scenes.json",
                "stats/players.csv",
                "tracks.csv"
            ]
        );
        let m: Manifest = serde_json::from_str(&entry(&out, "manifest.json")).unwrap();
        assert_eq!((m.format_version, m.video_frames, m.fps), (1, 90000, 25.0));
        assert!(!Path::new(&format!("{out}.part")).exists());
    }

    #[test]
    fn pack_strips_names_and_paths() {
        let g = game();
        let d = g.path().to_str().unwrap();
        let out = join_path(d, "a.zip");
        pack_analysis(d, &out, "0.9.0", &[]).unwrap();
        let m = entry(&out, "match.json");
        assert!(!m.contains("Mustermann") && !m.contains("\"name\""), "{m}");
        assert!(m.contains("\"heim\"") && m.contains('7') && m.contains("nah"), "{m}");
        let r = entry(&out, "run.json");
        assert!(!r.contains("/Users/"), "{r}");
    }

    #[test]
    fn pack_needs_a_finished_analysis() {
        let g = game();
        let d = g.path().to_str().unwrap();
        fs::remove_file(join_path(d, "tracks.csv")).unwrap();
        assert!(pack_analysis(d, &join_path(d, "a.zip"), "0.9.0", &[]).is_err());
    }

    #[test]
    fn unpack_roundtrip_keeps_local_names_and_video() {
        let g = game();
        let src = g.path().to_str().unwrap();
        let out = join_path(src, "a.zip");
        pack_analysis(src, &out, "0.9.0", &[]).unwrap();

        // the game as the import creates it on another computer: names from TeamWERK, own video
        let t = tempfile::tempdir().unwrap();
        let d = t.path().to_str().unwrap();
        write(
            d,
            "run.json",
            r#"{"format_version":1,"video":{"path":"/Volumes/x/video.mp4","frame_count":90000,"fps":25}}"#,
        );
        write(
            d,
            "match.json",
            r#"{"home":"Heim","guest":"Gast","lineup":{"heim":[{"number":7,"name":"Max Mustermann"}]}}"#,
        );

        let m = unpack_analysis(&out, d).unwrap();
        assert_eq!(m.spielwerk_version, "0.9.0");
        assert_eq!(
            fs::read_to_string(join_path(d, "tracks.csv")).unwrap(),
            fs::read_to_string(join_path(src, "tracks.csv")).unwrap()
        );
        assert!(Path::new(&join_path(d, "stats/players.csv")).exists());
        let mf = fs::read_to_string(join_path(d, "match.json")).unwrap();
        assert!(
            mf.contains("Max Mustermann") && mf.contains("\"bench_side\": \"nah\""),
            "{mf}"
        );
        let run = fs::read_to_string(join_path(d, "run.json")).unwrap();
        assert!(run.contains("/Volumes/x/video.mp4"), "{run}");
        // a scaled copy of the video keeps the pixel space of the analysis
        assert_eq!(analysis_size(d, (3840, 2160), (1920, 1080)), (3840, 2160));
        assert_eq!(analysis_size(d, (3840, 2160), (1440, 1080)), (1440, 1080), "other aspect");
        assert_eq!(analysis_size(src, (3840, 2160), (1920, 1080)), (1920, 1080), "computed here");
        assert!(loaded_from_teamwerk(d));
        assert!(!Path::new(&join_path(d, ".teamwerk-analyse.tmp")).exists());
    }

    fn raw_zip(path: &str, entries: &[(&str, &str)]) {
        let mut zw = zip::ZipWriter::new(fs::File::create(path).unwrap());
        for (n, b) in entries {
            zw.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
            zw.write_all(b.as_bytes()).unwrap();
        }
        zw.finish().unwrap();
    }

    #[test]
    fn unpack_rejects_paths_and_unknown_names() {
        let manifest = r#"{"format_version":1,"spielwerk_version":"x","created_at":"","video_frames":1,"fps":25}"#;
        for bad in ["../tracks.csv", "detections.csv", "/abs.csv", "stats/heat.png"] {
            let t = tempfile::tempdir().unwrap();
            let d = t.path().to_str().unwrap();
            let z = join_path(d, "bad.zip");
            raw_zip(&z, &[("manifest.json", manifest), ("tracks.csv", "x"), (bad, "x")]);
            assert!(unpack_analysis(&z, d).is_err(), "{bad}");
            assert!(
                !Path::new(&join_path(d, "tracks.csv")).exists(),
                "{bad}: etwas geschrieben"
            );
        }
    }

    #[test]
    fn unpack_rejects_unknown_format() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path().to_str().unwrap();
        let z = join_path(d, "v2.zip");
        raw_zip(
            &z,
            &[(
                "manifest.json",
                r#"{"format_version":2,"spielwerk_version":"x","created_at":"","video_frames":1,"fps":25}"#,
            )],
        );
        assert!(unpack_analysis(&z, d).is_err());
        raw_zip(&z, &[("tracks.csv", "x")]);
        assert!(unpack_analysis(&z, d).is_err(), "ohne manifest");
    }

    #[test]
    fn changed_after_sync() {
        let g = game();
        let d = g.path().to_str().unwrap();
        let before = SystemTime::now() - std::time::Duration::from_secs(60);
        assert!(changed_since(d, before));
        assert!(!changed_since(
            d,
            SystemTime::now() + std::time::Duration::from_secs(60)
        ));
    }

    /// A game from two videos (change video-parts) in a fresh folder: part list, run.json and
    /// a camera segment cam1/.
    fn parts_game(d: &str, frames: [i64; 2]) {
        write(
            d,
            "parts.ffconcat",
            &format!(
                "ffconcat version 1.0\nfile '/v/teil1.mp4'\ninpoint 0\nduration 1.0\n# frames {}\nfile '/v/teil2.mp4'\ninpoint 0\nduration 1.0\n# frames {}\n",
                frames[0], frames[1]
            ),
        );
        write(
            d,
            "run.json",
            &format!(
                r#"{{"format_version":1,"video":{{"path":"{}","frame_count":{},"fps":25}}}}"#,
                join_path(d, "parts.ffconcat"),
                frames[0] + frames[1]
            ),
        );
    }

    #[test]
    fn several_videos_round_trip() {
        let g = game();
        let d = g.path().to_str().unwrap();
        parts_game(d, [100, 50]);
        write(d, "segments.json", r#"{"segments":[{"cam":0,"parts":[1],"first_frame":0,"end_frame":100,"start_s":0,"end_s":4},{"cam":1,"parts":[2],"first_frame":100,"end_frame":150,"start_s":4,"end_s":6}]}"#);
        write(d, "cam1/calibration.json", "{}");
        write(d, "cam1/poses.csv", "x");
        let out = join_path(d, "a.zip");
        assert!(pack_analysis(d, &out, "0.9.0", &[11]).is_err(), "one video for two parts");
        pack_analysis(d, &out, "0.9.0", &[11, 12]).unwrap();
        let names = entries(&out);
        assert!(names.contains(&"segments.json".to_string()) && names.contains(&"cam1/calibration.json".to_string()), "{names:?}");
        assert!(!names.iter().any(|n| n.contains("poses.csv") && n.starts_with("cam")), "{names:?}");
        let m: Manifest = serde_json::from_str(&entry(&out, "manifest.json")).unwrap();
        assert_eq!(m.video_frames, 150);
        assert_eq!(m.parts, vec![ManifestPart { video_id: 11, video_frames: 100 }, ManifestPart { video_id: 12, video_frames: 50 }]);

        // loading needs the same parts here
        let one = tempfile::tempdir().unwrap();
        let o = one.path().to_str().unwrap();
        write(o, "run.json", r#"{"format_version":1,"video":{"path":"/v/video.mp4","frame_count":150,"fps":25}}"#);
        let e = unpack_analysis(&out, o).unwrap_err().to_string();
        assert!(e.contains("2 Videos"), "{e}");
        let two = tempfile::tempdir().unwrap();
        let t = two.path().to_str().unwrap();
        parts_game(t, [101, 50]);
        unpack_analysis(&out, t).unwrap();
        assert!(Path::new(&join_path(t, "cam1/calibration.json")).is_file());
        let run: serde_json::Value = serde_json::from_slice(&fs::read(join_path(t, "run.json")).unwrap()).unwrap();
        assert_eq!(run["video"]["path"], join_path(t, "parts.ffconcat"), "the local part list stays");
        parts_game(t, [140, 10]);
        assert!(unpack_analysis(&out, t).unwrap_err().to_string().contains("Teil 1"));
    }
}
