//! The games list, creating a game and setting its video (Go internal/library/games.go).

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result};
use serde::Serialize;
use unicode_general_category::{GeneralCategory, get_general_category};
use unicode_normalization::UnicodeNormalization;

use hb_events::{Event, LineupPlayer, Source, TeamWerkSource};
use hb_gocompat::{join_path, quote};
use hb_rundir::VideoInfo;
use hb_usererr::user_err;

use super::{Status, exists, run_status};

/// Game is an entry of the games list.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Game {
    pub dir: String,
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub date: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub team: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub home: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub guest: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub score_home: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub score_guest: Option<i64>,
    #[serde(rename = "teamwerk", skip_serializing_if = "Option::is_none")]
    pub source: Option<TeamWerkSource>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<Status>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub error: String,
    /// size of verworfen/
    #[serde(rename = "discarded_bytes", skip_serializing_if = "hb_gocompat::is_zero_i64")]
    pub discarded: i64,
}

/// filepath.Abs: joined with the working directory and cleaned.
pub fn abs_path(p: &str) -> Result<String> {
    if Path::new(p).is_absolute() {
        return Ok(hb_gocompat::clean_path(p));
    }
    let wd = std::env::current_dir()?;
    Ok(join_path(&wd.to_string_lossy(), p))
}

fn is_not_exist(e: &anyhow::Error) -> bool {
    e.chain().any(|c| {
        c.downcast_ref::<std::io::Error>()
            .is_some_and(|io| io.kind() == std::io::ErrorKind::NotFound)
    })
}

/// List finds the games (directories with run.json) directly in the given folders or the
/// folders themselves, newest date first.
pub fn list(folders: &[String]) -> Vec<Game> {
    let mut out: Vec<Game> = Vec::new();
    let mut seen: std::collections::HashSet<String> = Default::default();
    let mut visit = |dir: &str, out: &mut Vec<Game>| {
        let Ok(abs) = abs_path(dir) else { return };
        if seen.contains(&abs) || !exists(&join_path(&abs, "run.json")) {
            return;
        }
        seen.insert(abs.clone());
        out.push(describe(&abs));
    };
    for f in folders {
        visit(f, &mut out);
        let Ok(rd) = fs::read_dir(f) else { continue };
        let mut entries: Vec<_> = rd.filter_map(|e| e.ok()).collect();
        entries.sort_by(|a, b| a.file_name().as_encoded_bytes().cmp(b.file_name().as_encoded_bytes()));
        for e in entries {
            let name = e.file_name().to_string_lossy().into_owned();
            // DirEntry.IsDir: the entry itself (a symlink is no directory)
            let is_dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false);
            if is_dir && !name.starts_with('.') {
                visit(&join_path(f, &name), &mut out);
            }
        }
    }
    out.sort_by(|a, b| b.date.cmp(&a.date).then_with(|| a.name.cmp(&b.name)));
    out
}

/// Describe reads the list entry of one run.
pub fn describe(dir: &str) -> Game {
    let mut g = Game {
        dir: dir.to_string(),
        name: base(dir),
        ..Default::default()
    };
    match hb_events::read_match_file(dir) {
        Ok(m) => {
            g.date = m.date;
            g.team = m.team;
            g.home = m.home;
            g.guest = m.guest;
            if let Some(s) = m.source {
                g.source = s.teamwerk;
            }
        }
        Err(e) if !is_not_exist(&e) => g.error = format!("{e:#}"),
        Err(_) => {}
    }
    if let Ok(m) = hb_events::load_match(dir) {
        for e in &m.events {
            if e.score_home.is_some() && e.score_guest.is_some() {
                g.score_home = e.score_home;
                g.score_guest = e.score_guest;
            }
        }
    }
    match run_status(dir) {
        Ok(st) => g.status = Some(st),
        Err(e) => g.error = format!("{e:#}"),
    }
    g.discarded = super::discarded_bytes(dir);
    g
}

/// filepath.Base.
fn base(p: &str) -> String {
    let t = p.trim_end_matches(std::path::is_separator);
    if t.is_empty() {
        return if p.is_empty() {
            ".".into()
        } else {
            std::path::MAIN_SEPARATOR.to_string()
        };
    }
    match t.rfind(std::path::is_separator) {
        Some(i) => t[i + 1..].to_string(),
        None => t.to_string(),
    }
}

/// Slug builds the directory name JJJJ-MM-TT-heim-gast (a–z, 0–9, -).
pub fn slug(date: &str, home: &str, guest: &str) -> String {
    let lower: String = format!("{date}-{home}-{guest}")
        .chars()
        .flat_map(|c| c.to_lowercase())
        .collect();
    let mut b = String::new();
    let mut dash = false;
    for r in lower.nfd() {
        if r == 'ß' {
            b.push_str("ss");
            dash = false;
        } else if (r as u32) < 0x7f && r.is_ascii_alphanumeric() {
            b.push(r);
            dash = false;
        } else if get_general_category(r) == GeneralCategory::NonspacingMark {
            // accents of ä, ö, ü, é …
        } else if !dash && !b.is_empty() {
            b.push('-');
            dash = true;
        }
    }
    b.trim_matches('-').to_string()
}

/// NewGame describes a game to create.
#[derive(Debug, Clone, Default)]
pub struct NewGame {
    pub folder: String,
    pub home: String,
    pub guest: String,
    /// 2006-01-02
    pub date: String,
    /// age group of the club team, e.g. mB2 (optional)
    pub team: String,
    pub half_minutes: i64,
    /// may be empty (download follows)
    pub video: String,
    pub source: Option<TeamWerkSource>,
    pub lineup: Option<BTreeMap<String, Vec<LineupPlayer>>>,
    pub events: Vec<Event>,
    /// write events.csv (also when empty)
    pub write_events: bool,
    /// directory name; default slug(date, home, guest)
    pub name: String,
}

/// Prober reads the video properties (vision.Probe; injectable for tests).
pub type Prober<'a> = &'a (dyn Fn(&str) -> Result<VideoInfo> + Send + Sync);

/// time.Parse("2006-01-02", s) succeeds.
pub fn valid_date(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    let num = |r: std::ops::Range<usize>| -> Option<u32> {
        if b[r.clone()].iter().all(|c| c.is_ascii_digit()) {
            s[r].parse().ok()
        } else {
            None
        }
    };
    match (num(0..4), num(5..7), num(8..10)) {
        (Some(y), Some(m), Some(d)) => chrono::NaiveDate::from_ymd_opt(y as i32, m, d).is_some(),
        _ => false,
    }
}

/// Create makes the run directory of a new game: run.json, match.json and, if asked, events.csv.
/// An existing directory keeps all its files except match.json/events.csv, which are rewritten
/// (hand corrections such as scene_edits.json stay).
pub fn create(g: NewGame, probe: Prober) -> Result<String> {
    let mut g = g;
    if g.home.trim().is_empty() || g.guest.trim().is_empty() {
        return Err(user_err!("Heim und Gast angeben"));
    }
    if !valid_date(&g.date) {
        return Err(user_err!("Datum als JJJJ-MM-TT angeben: {}", quote(&g.date)));
    }
    if g.half_minutes <= 0 {
        g.half_minutes = 30;
    }
    let name = if g.name.is_empty() {
        slug(&g.date, &g.home, &g.guest)
    } else {
        g.name.clone()
    };
    if name.is_empty() || name != base(&name) || name.starts_with('.') {
        return Err(user_err!("ungültiger Name für das Spiel: {}", quote(&name)));
    }
    let dir = join_path(&g.folder, &name);
    // an existing run is only updated for the same game (same TeamWERK game, or both local)
    if let Ok(old) = hb_events::read_match_file(&dir)
        && !same_source(old.source.as_ref(), g.source.as_ref())
    {
        return Err(user_err!("{} gehört zu einem anderen Spiel", dir));
    }
    fs::create_dir_all(&dir).with_context(|| format!("mkdir {dir}"))?;
    let mut info = VideoInfo::default();
    if !g.video.is_empty() {
        let abs = abs_path(&g.video)?;
        info = probe(&abs)?;
        info.path = abs;
    }
    match hb_rundir::load(&dir) {
        Ok(mut old) => {
            if g.video.is_empty() {
                info = old.video.clone();
            }
            old.video = info;
            old.save()?;
        }
        Err(_) => {
            hb_rundir::create(&dir, info, None, None)?;
        }
    }
    let mut m = hb_events::read_match_file(&dir).unwrap_or_default();
    m.home = g.home.trim().to_string();
    m.guest = g.guest.trim().to_string();
    m.date = g.date.clone();
    m.half_minutes = Some(g.half_minutes);
    if !g.team.is_empty() {
        m.team = g.team.clone();
    }
    if let Some(src) = &g.source {
        // a new import keeps what the run knows about its video and the analysis in TeamWERK
        let mut src = src.clone();
        if let Some(old) = m.source.as_ref().and_then(|s| s.teamwerk.as_ref()) {
            if src.video_id == 0 {
                src.video_id = old.video_id;
            }
            if src.video_ids.is_empty() {
                src.video_ids = old.video_ids.clone();
            }
            if src.analysis_sha256.is_empty() {
                src.analysis_sha256 = old.analysis_sha256.clone();
                src.analysis_synced = old.analysis_synced.clone();
            }
        }
        m.source = Some(Source { teamwerk: Some(src) });
    }
    if let Some(l) = g.lineup.take() {
        m.set_lineup(l);
    }
    hb_events::write_match_file(&dir, &m)?;
    if g.write_events {
        hb_events::write_events(&dir, &g.events)?;
        if let Err(e) = hb_events::load_match(&dir) {
            return Err(e.context("Spielverlauf geschrieben, aber nicht stimmig"));
        }
    }
    Ok(dir)
}

fn same_source(a: Option<&Source>, b: Option<&TeamWerkSource>) -> bool {
    let at = a.and_then(|s| s.teamwerk.as_ref());
    match (at, b) {
        (Some(at), Some(b)) => {
            at.server.trim_end_matches('/') == b.server.trim_end_matches('/') && at.game_id == b.game_id
        }
        (at, b) => at.is_none() && b.is_none(),
    }
}

/// Reads video files as the parts of one game (hb_video::probe_parts).
pub type PartsProber<'a> = &'a (dyn Fn(&[String]) -> Result<hb_rundir::Parts> + Send + Sync);

/// Sets several video files as the parts of a game (change video-parts): writes the part list
/// into the run and names it as the video. One file is a plain video as with `set_video`.
pub fn set_video_parts(dir: &str, videos: &[String], probe_parts: PartsProber, probe: Prober) -> Result<()> {
    if videos.len() == 1 {
        return set_video(dir, &videos[0], probe);
    }
    let abs: Vec<String> = videos.iter().map(|v| abs_path(v)).collect::<Result<_>>()?;
    let parts = probe_parts(&abs)?;
    let list = join_path(dir, hb_rundir::PARTS_FILE);
    parts.save(&list)?;
    set_video(dir, &list, probe)
}

/// Replaces the file of part `n` (from 1) after a move: it must have the part's frames.
pub fn set_video_part(dir: &str, n: usize, video: &str, probe_parts: PartsProber) -> Result<()> {
    let run = hb_rundir::load(dir)?;
    let Some(mut parts) = run.parts() else {
        return Err(user_err!("Das Spiel hat nur ein Video"));
    };
    if n == 0 || n > parts.parts.len() {
        return Err(user_err!("Teil {} gibt es nicht (das Spiel hat {} Teile)", n, parts.parts.len()));
    }
    let abs = abs_path(video)?;
    let new = probe_parts(std::slice::from_ref(&abs))?.parts.remove(0);
    let old = &parts.parts[n - 1];
    if new.frames != old.frames {
        return Err(user_err!("{} hat {} Bilder, Teil {} hat {}", abs, new.frames, n, old.frames));
    }
    parts.parts[n - 1].path = new.path;
    parts.save(&run.video.path)
}

/// SetVideo sets the video of a game (after a download or a file choice).
pub fn set_video(dir: &str, video: &str, probe: Prober) -> Result<()> {
    let mut run = hb_rundir::load(dir)?;
    let abs = abs_path(video)?;
    let mut info = probe(&abs)?;
    info.path = abs;
    (info.width, info.height) =
        crate::analysis::analysis_size(dir, (run.video.width, run.video.height), (info.width, info.height));
    run.video = info;
    run.save()
}
