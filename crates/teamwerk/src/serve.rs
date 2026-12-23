//! `hb teamwerk serve`: JSON lines over stdin/stdout for the viewer (Go serve.go).

use std::collections::{BTreeMap, HashMap};
use std::io::{BufRead, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use hb_events::{LineupPlayer, TeamWerkSource};
use hb_gocompat::join_path;
use hb_rundir::VideoInfo;

use crate::analysis::AnalysisMeta;
use crate::api::{Team, Video, nd};
use crate::client::Client;
use crate::error::{Error, Result, Sentinel};
use crate::import::{from_report, from_roster, home_guest, youth};
use crate::vault::{self, NoVault, Vault};

/// Request is one line on stdin of `hb teamwerk serve`.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Request {
    #[serde(default, deserialize_with = "nd")]
    pub id: i64,
    #[serde(default, deserialize_with = "nd")]
    pub op: String,
    #[serde(default, deserialize_with = "nd")]
    pub server: String,
    #[serde(default, deserialize_with = "nd")]
    pub email: String,
    #[serde(default, deserialize_with = "nd")]
    pub password: String,
    /// login: keep the refresh token in the keychain ("stay signed in")
    #[serde(default, deserialize_with = "nd")]
    pub remember: bool,
    #[serde(default, deserialize_with = "nd")]
    pub game_id: i64,
    #[serde(default, deserialize_with = "nd")]
    pub team_id: i64,
    #[serde(default, deserialize_with = "nd")]
    pub video_id: i64,
    #[serde(default, deserialize_with = "nd")]
    pub folder: String,
    #[serde(default, deserialize_with = "nd")]
    pub dir: String,
    #[serde(rename = "half_minutes", default, deserialize_with = "nd")]
    pub half: i64,
    /// cancel: id of the request to stop
    #[serde(default, deserialize_with = "nd")]
    pub target: i64,
    /// new
    #[serde(default, deserialize_with = "nd")]
    pub home: String,
    #[serde(default, deserialize_with = "nd")]
    pub guest: String,
    #[serde(default, deserialize_with = "nd")]
    pub date: String,
    /// new, set_video
    #[serde(default, deserialize_with = "nd")]
    pub video: String,
    /// new: side of the squad team_id (heim | gast)
    #[serde(default, deserialize_with = "nd")]
    pub side: String,
    /// new: age group, e.g. mB2
    #[serde(default, deserialize_with = "nd")]
    pub team: String,
    /// new, set_video: several files = the parts of one game in this order (change
    /// video-parts)
    #[serde(default, deserialize_with = "nd")]
    pub videos: Vec<String>,
    /// download: several TeamWERK videos as the parts of the game, in this order
    #[serde(default, deserialize_with = "nd")]
    pub video_ids: Vec<i64>,
    /// set_video: replace only the file of this part (from 1)
    #[serde(default, deserialize_with = "nd")]
    pub part: i64,
}

/// Response is one line on stdout: a final answer (ok or error) or a progress note.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Response {
    #[serde(default)]
    pub id: i64,
    #[serde(default, skip_serializing_if = "hb_gocompat::is_false")]
    pub ok: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub error: String,
    /// session gone: log in again
    #[serde(default, skip_serializing_if = "hb_gocompat::is_false")]
    pub expired: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

/// GameEntry is a TeamWERK game in the list.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct GameEntry {
    pub id: i64,
    pub date: String,
    pub time: String,
    pub home: String,
    pub guest: String,
    pub club_side: String,
    /// age group of the club team, e.g. mB2
    pub team: String,
    pub training: bool,
    pub team_id: i64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub age_class: String,
    /// half length of the age class as set in TeamWERK, 0 if unknown
    #[serde(default, skip_serializing_if = "hb_gocompat::is_zero_i64")]
    pub half_minutes: i64,
    /// Videos on the server: all found (also unassigned ones of the game day) and those ready
    /// to download; -1 if the videos could not be read
    pub videos: i64,
    pub videos_ready: i64,
    /// videos with a VideoAnalyse analysis stored at them
    #[serde(default, skip_serializing_if = "hb_gocompat::is_zero_i64")]
    pub analyses: i64,
}

/// TeamEntry answers "teams": a club team with the half length of its age class (0 if unknown).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TeamEntry {
    pub id: i64,
    pub name: String,
    pub display_short: String,
    pub display_long: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub age_class: String,
    #[serde(default, skip_serializing_if = "hb_gocompat::is_zero_i64")]
    pub half_minutes: i64,
}

/// ImportResult answers "import".
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ImportResult {
    pub dir: String,
    pub has_report: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
    pub videos: Vec<Video>,
}

/// Probe reads the video properties (vision.Probe; injectable for tests).
pub type Probe = Arc<dyn Fn(&str) -> anyhow::Result<VideoInfo> + Send + Sync>;

/// ProbeParts reads video files as the parts of one game (hb_vision::probe_parts).
pub type ProbeParts = Arc<dyn Fn(&[String]) -> anyhow::Result<hb_rundir::Parts> + Send + Sync>;

/// Server answers requests of one viewer; the session lives in memory, its refresh token with
/// "stay signed in" also in the vault.
struct Server {
    probe: Probe,
    probe_parts: ProbeParts,
    vault: Arc<dyn Vault>,
    out: Mutex<Box<dyn Write + Send>>,
    client: Mutex<Option<Arc<Client>>>,
    cancels: Mutex<HashMap<i64, Arc<AtomicBool>>>,
}

fn to_value<T: Serialize>(v: &T) -> Value {
    serde_json::to_value(v).expect("json value")
}

/// Serve reads requests until input ends. Requests are answered in order, except downloads,
/// which run alongside (and can be stopped with "cancel").
pub fn serve(input: impl BufRead, out: impl Write + Send + 'static, probe: Probe) -> anyhow::Result<()> {
    let none: ProbeParts = Arc::new(|_: &[String]| Err(anyhow::anyhow!("mehrere Videos werden hier nicht unterstützt")));
    serve_vault(input, out, probe, none, Arc::new(NoVault))
}

/// serve that also takes several videos as the parts of one game, with the keychain of this
/// system for "stay signed in".
pub fn serve_parts(
    input: impl BufRead,
    out: impl Write + Send + 'static,
    probe: Probe,
    probe_parts: ProbeParts,
) -> anyhow::Result<()> {
    serve_vault(input, out, probe, probe_parts, vault::os())
}

/// serve_parts with the given vault (tests).
pub fn serve_vault(
    input: impl BufRead,
    out: impl Write + Send + 'static,
    probe: Probe,
    probe_parts: ProbeParts,
    vault: Arc<dyn Vault>,
) -> anyhow::Result<()> {
    let s = Arc::new(Server {
        probe,
        probe_parts,
        vault,
        out: Mutex::new(Box::new(out)),
        client: Mutex::new(None),
        cancels: Mutex::new(HashMap::new()),
    });
    let mut workers = Vec::new();
    let mut input = input;
    let res = loop {
        let line = match scan_line(&mut input) {
            Ok(Some(l)) => l,
            Ok(None) => break Ok(()),
            Err(e) => break Err(e),
        };
        let req: Request = match serde_json::from_slice(&line) {
            Ok(r) => r,
            Err(e) => {
                s.send(&Response { error: format!("ungültige Anfrage: {}", json_err(&line, &e)), ..Default::default() });
                continue;
            }
        };
        if req.op == "cancel" {
            if let Some(c) = s.cancels.lock().unwrap().get(&req.target) {
                c.store(true, Ordering::SeqCst);
            }
            s.send(&Response { id: req.id, ok: true, ..Default::default() });
            continue;
        }
        let is_download = matches!(req.op.as_str(), "download" | "analysis_upload" | "analysis_download");
        let cancel = Arc::new(AtomicBool::new(false));
        s.cancels.lock().unwrap().insert(req.id, cancel.clone());
        let run = {
            let s = s.clone();
            move || {
                let r = s.handle(&req, &cancel);
                s.cancels.lock().unwrap().remove(&req.id);
                cancel.store(true, Ordering::SeqCst);
                match r {
                    Err(e) => s.send(&Response {
                        id: req.id,
                        error: e.msg.clone(),
                        expired: e.is(Sentinel::SessionExpired),
                        ..Default::default()
                    }),
                    Ok(data) => s.send(&Response { id: req.id, ok: true, data, ..Default::default() }),
                }
            }
        };
        if is_download {
            workers.push(std::thread::spawn(run));
        } else {
            // in order: a request after "login" sees the session
            run();
        }
    };
    for w in workers {
        let _ = w.join();
    }
    res
}

/// State of a game's analysis for the viewer (op analysis_status).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AnalysisStatus {
    /// enough of the analysis is done to store it
    pub ready: bool,
    /// the TeamWERK video, 0 while the viewer must choose from candidates
    pub video_id: i64,
    /// a game from several videos: the TeamWERK video of each part (the first is video_id)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub video_ids: Vec<i64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub candidates: Vec<Video>,
    /// the analysis in TeamWERK, None without one
    pub remote: Option<AnalysisMeta>,
    /// hash and time of the last upload or load here
    pub local_sha256: String,
    pub synced: String,
    /// analysis files changed here since then
    pub changed: bool,
}

/// The TeamWERK source of a game folder; an error for local games.
fn teamwerk_source(dir: &str) -> Result<TeamWerkSource> {
    if dir.is_empty() {
        return Err(Error::new("Spiel fehlt"));
    }
    let m = hb_events::read_match_file(dir).map_err(|e| Error::from_anyhow(&e))?;
    m.source
        .and_then(|s| s.teamwerk)
        .filter(|t| t.game_id > 0)
        .ok_or_else(|| Error::new("das Spiel stammt nicht aus TeamWERK"))
}

/// The TeamWERK videos of the parts of a game made from local files: for each part the one
/// ready video of the game whose length fits (±2 s, as the server checks), each used once.
pub(crate) fn match_parts(dir: &str, ready: &[Video]) -> Result<Vec<i64>> {
    let run = hb_rundir::load(dir).map_err(|e| Error::from_anyhow(&e))?;
    let parts = run.parts().map(|p| p.parts).unwrap_or_default();
    let mut ids: Vec<i64> = Vec::new();
    for (i, p) in parts.iter().enumerate() {
        let fit: Vec<&Video> = ready
            .iter()
            .filter(|v| !ids.contains(&v.id) && v.duration_sec.is_some_and(|d| (d as f64 - p.duration_s).abs() <= 2.0))
            .collect();
        match fit.as_slice() {
            [v] => ids.push(v.id),
            [] => {
                return Err(Error::new(format!(
                    "Analyse ablegen: Teil {} ({:.0} s) hat in TeamWERK kein Video gleicher Länge",
                    i + 1,
                    p.duration_s
                )));
            }
            _ => {
                return Err(Error::new(format!(
                    "Analyse ablegen: für Teil {} passen mehrere Videos in TeamWERK; das Spiel mit seinen Videos aus TeamWERK laden",
                    i + 1
                )));
            }
        }
    }
    Ok(ids)
}

/// Changes the TeamWERK source in match.json (nothing for local games). No step reads it, so
/// the steps that read match.json stay up to date.
fn update_source(dir: &str, f: impl FnOnce(&mut TeamWerkSource)) -> anyhow::Result<()> {
    let mut m = hb_events::read_match_file(dir)?;
    let Some(t) = m.source.as_mut().and_then(|s| s.teamwerk.as_mut()) else {
        return Ok(());
    };
    f(t);
    hb_library::keep_steps_fresh(dir, "match.json", || hb_events::write_match_file(dir, &m))
}

fn now_rfc3339() -> String {
    chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

fn parse_rfc3339(s: &str) -> Option<std::time::SystemTime> {
    chrono::DateTime::parse_from_rfc3339(s)
        .ok()
        .map(std::time::SystemTime::from)
}

/// bufio.Scanner with ScanLines and a 1 MiB limit: the next line without "\n" / "\r\n".
fn scan_line(r: &mut impl BufRead) -> anyhow::Result<Option<Vec<u8>>> {
    const MAX: usize = 1 << 20;
    let mut line = Vec::new();
    loop {
        let buf = r.fill_buf()?;
        if buf.is_empty() {
            if line.is_empty() {
                return Ok(None);
            }
            break;
        }
        if let Some(i) = buf.iter().position(|&b| b == b'\n') {
            line.extend_from_slice(&buf[..i]);
            r.consume(i + 1);
            if line.len() >= MAX {
                anyhow::bail!("bufio.Scanner: token too long");
            }
            break;
        }
        let n = buf.len();
        line.extend_from_slice(buf);
        r.consume(n);
        if line.len() >= MAX {
            anyhow::bail!("bufio.Scanner: token too long");
        }
    }
    if line.last() == Some(&b'\r') {
        line.pop();
    }
    Ok(Some(line))
}

/// Go's text for the most common decode errors; other serde texts pass through.
pub(crate) fn json_err(line: &[u8], e: &serde_json::Error) -> String {
    if line.iter().all(|b| b.is_ascii_whitespace()) {
        return "unexpected end of JSON input".into();
    }
    // a line that is no JSON at all: Go names the first character
    if e.is_syntax() && e.to_string().starts_with("expected value at line 1 column ") {
        let i = e.column().saturating_sub(1);
        if let Some(&c) = line.get(i)
            && (0x20..0x7f).contains(&c)
        {
            let q = if c == b'\'' { "'\\''".to_string() } else { format!("'{}'", c as char) };
            return format!("invalid character {q} looking for beginning of value");
        }
    }
    e.to_string()
}

impl Server {
    fn send(&self, r: &Response) {
        let mut out = self.out.lock().unwrap();
        if let Ok(mut b) = hb_gocompat::json_marshal(r) {
            b.push(b'\n');
            let _ = out.write_all(&b);
            let _ = out.flush();
        }
    }

    fn current(&self) -> Result<Arc<Client>> {
        match &*self.client.lock().unwrap() {
            Some(c) if c.logged_in() => Ok(c.clone()),
            _ => Err(Error::sentinel(Sentinel::SessionExpired)),
        }
    }

    fn handle(&self, req: &Request, cancel: &AtomicBool) -> Result<Option<Value>> {
        let lib = |e: anyhow::Error| Error::from_anyhow(&e);
        match req.op.as_str() {
            "login" => {
                let c = Client::new(&req.server)?;
                let account = vault::account(&c.server(), &req.email);
                if req.remember {
                    c.set_vault(self.vault.clone(), account);
                } else {
                    // without the tick no token stays behind from an earlier login
                    let _ = self.vault.delete(&account);
                }
                c.login(&req.email, &req.password, cancel)?;
                let server = c.server();
                let remembered = req.remember && c.vault_error().is_none();
                *self.client.lock().unwrap() = Some(Arc::new(c));
                return Ok(Some(serde_json::json!({"server": server, "remembered": remembered})));
            }
            "resume" => {
                let c = Client::new(&req.server)?;
                c.set_vault(self.vault.clone(), vault::account(&c.server(), &req.email));
                c.resume(cancel)?;
                let server = c.server();
                *self.client.lock().unwrap() = Some(Arc::new(c));
                return Ok(Some(serde_json::json!({"server": server, "remembered": true})));
            }
            "logout" => {
                let mut cl = self.client.lock().unwrap();
                if let Some(c) = cl.as_ref() {
                    c.logout();
                }
                *cl = None;
                return Ok(None);
            }
            "new" => return self.new_game(req, cancel),
            "set_video" => {
                if req.part > 0 {
                    hb_library::set_video_part(&req.dir, req.part as usize, &req.video, &*self.probe_parts)
                        .map_err(lib)?;
                } else if req.videos.len() > 1 {
                    hb_library::set_video_parts(&req.dir, &req.videos, &*self.probe_parts, &*self.probe).map_err(lib)?;
                } else {
                    let v = req.videos.first().unwrap_or(&req.video);
                    hb_library::set_video(&req.dir, v, &*self.probe).map_err(lib)?;
                }
                return Ok(None);
            }
            _ => {}
        }
        let c = self.current()?;
        match req.op.as_str() {
            "games" => {
                let season = c.active_season(cancel)?;
                let gs = c.games(season.id, cancel)?;
                // half lengths per age class; without the right to read them the viewer falls back
                let halves = c.half_minutes(cancel);
                let real: Vec<_> =
                    gs.iter().filter(|g| g.event_type == "heim" || g.event_type == "auswärts").cloned().collect();
                let vids = c.game_videos(&real, cancel);
                let mut out = Vec::new();
                for g in &gs {
                    if g.event_type != "heim" && g.event_type != "auswärts" {
                        continue; // generic dates (Termine) are no games
                    }
                    let (h, gu, side) = home_guest(g);
                    let mut e = GameEntry {
                        id: g.id,
                        date: g.date.clone(),
                        time: g.time.clone(),
                        home: h,
                        guest: gu,
                        club_side: side,
                        training: g.is_training,
                        team: youth(g),
                        ..Default::default()
                    };
                    if let Some(t) = g.teams.first() {
                        e.team_id = t.id;
                        e.age_class = t.age_class();
                        e.half_minutes =
                            halves.as_ref().ok().and_then(|h| h.get(&e.age_class)).copied().unwrap_or(0);
                    }
                    match &vids {
                        Err(_) => (e.videos, e.videos_ready) = (-1, -1),
                        Ok(vids) => {
                            for v in vids.get(&g.id).map(|v| v.as_slice()).unwrap_or_default() {
                                e.videos += 1;
                                if v.status == "ready" {
                                    e.videos_ready += 1;
                                }
                                if v.analysis_at.is_some() {
                                    e.analyses += 1;
                                }
                            }
                        }
                    }
                    out.push(e);
                }
                let mut res: BTreeMap<&str, Value> = BTreeMap::from([
                    ("season", Value::String(season.name)),
                    ("server", Value::String(c.server())),
                    ("games", to_value(&out)),
                ]);
                if let Err(he) = &halves {
                    res.insert("half_note", Value::String(format!("Halbzeitdauer aus TeamWERK nicht lesbar: {}", he.msg)));
                }
                if let Err(ve) = &vids {
                    res.insert("video_note", Value::String(format!("Videos aus TeamWERK nicht lesbar: {}", ve.msg)));
                }
                Ok(Some(to_value(&res)))
            }
            "teams" => {
                let ts = c.my_teams(cancel)?;
                let halves = c.half_minutes(cancel).unwrap_or_default(); // without rights: no proposal
                let out: Vec<TeamEntry> = ts.iter().map(|t| team_entry(t, &halves)).collect();
                Ok(Some(to_value(&out)))
            }
            "roster" => {
                let ps = c.roster(req.team_id, cancel)?;
                Ok(Some(to_value(&from_roster(&ps))))
            }
            "import" => Ok(Some(to_value(&self.import_game(&c, req, cancel)?))),
            "videos" => {
                let g = c.game(req.game_id, cancel)?;
                Ok(Some(to_value(&c.videos(&g, cancel)?)))
            }
            "download" => {
                if req.dir.is_empty() {
                    return Err(Error::new("Video laden: Spiel fehlt"));
                }
                if req.video_ids.len() > 1 {
                    return self.download_parts(&c, req, cancel).map(Some);
                }
                let dst = join_path(&req.dir, "video.mp4");
                let id = req.id;
                c.download_or_stream(
                    req.video_id,
                    &dst,
                    &mut |n| self.send(&Response { id, progress: Some(n), ..Default::default() }),
                    cancel,
                )?;
                hb_library::set_video(&req.dir, &dst, &*self.probe).map_err(lib)?;
                // the analysis of this game belongs to this video in TeamWERK
                update_source(&req.dir, |s| s.video_id = req.video_id).map_err(lib)?;
                Ok(Some(to_value(&BTreeMap::from([("video", dst)]))))
            }
            "analysis_status" => Ok(Some(to_value(&self.analysis_status(&c, req, cancel)?))),
            "analysis_upload" => Ok(Some(to_value(&self.analysis_upload(&c, req, cancel)?))),
            "analysis_download" => Ok(Some(to_value(&self.analysis_download(&c, req, cancel)?))),
            op => Err(Error::new(format!("unbekannte Anfrage {}", hb_gocompat::quote(op)))),
        }
    }

    /// The state of a game's analysis here and in TeamWERK. The video is the one remembered in
    /// match.json, else the only ready video of the game; with several the viewer asks
    /// (candidates) and passes video_id.
    fn analysis_status(&self, c: &Client, req: &Request, cancel: &AtomicBool) -> Result<AnalysisStatus> {
        let src = teamwerk_source(&req.dir)?;
        let mut st = AnalysisStatus {
            ready: hb_library::analysis::analysis_ready(&req.dir),
            local_sha256: src.analysis_sha256.clone(),
            synced: src.analysis_synced.clone(),
            ..Default::default()
        };
        if let Some(t) = parse_rfc3339(&src.analysis_synced) {
            // the time is stored to the second; files written in that second do not count
            st.changed = hb_library::analysis::changed_since(&req.dir, t + std::time::Duration::from_secs(2));
        }
        let frames = hb_library::analysis::part_frames(&req.dir);
        if !frames.is_empty() {
            // a game from several videos (change video-parts): the videos remembered when they
            // were loaded, else those of the game whose length fits each part
            st.video_ids = if src.video_ids.len() == frames.len() {
                src.video_ids.clone()
            } else {
                let g = c.game(src.game_id, cancel)?;
                let ready: Vec<Video> = c.videos(&g, cancel)?.into_iter().filter(|v| v.status == "ready").collect();
                match_parts(&req.dir, &ready)?
            };
            st.video_id = st.video_ids[0];
            st.remote = c.analysis_meta(st.video_id, cancel)?;
            return Ok(st);
        }
        st.video_id = if req.video_id > 0 { req.video_id } else { src.video_id };
        if st.video_id == 0 {
            let g = c.game(src.game_id, cancel)?;
            let ready: Vec<Video> = c
                .videos(&g, cancel)?
                .into_iter()
                .filter(|v| v.status == "ready")
                .collect();
            match ready.len() {
                0 => {
                    return Err(Error::new(
                        "Analyse ablegen: zu diesem Spiel liegt in TeamWERK kein fertiges Video",
                    ));
                }
                1 => st.video_id = ready[0].id,
                _ => {
                    st.candidates = ready;
                    return Ok(st);
                }
            }
        }
        st.remote = c.analysis_meta(st.video_id, cancel)?;
        Ok(st)
    }

    /// Packs the analysis and stores it at the video; remembers video, hash and time.
    /// Downloads several videos one after the other as teil1.mp4, teil2.mp4 … (progress over
    /// all of them) and makes them the parts of the game (change video-parts).
    fn download_parts(&self, c: &Client, req: &Request, cancel: &AtomicBool) -> Result<Value> {
        let lib = |e: anyhow::Error| Error::from_anyhow(&e);
        let id = req.id;
        let mut done = 0i64;
        let mut files = Vec::new();
        for (i, &vid) in req.video_ids.iter().enumerate() {
            let dst = join_path(&req.dir, &format!("teil{}.mp4", i + 1));
            let mut last = 0i64;
            c.download_or_stream(
                vid,
                &dst,
                &mut |n| {
                    last = n;
                    self.send(&Response { id, progress: Some(done + n), ..Default::default() })
                },
                cancel,
            )?;
            done += last;
            files.push(dst);
        }
        hb_library::set_video_parts(&req.dir, &files, &*self.probe_parts, &*self.probe).map_err(lib)?;
        update_source(&req.dir, |s| {
            s.video_id = req.video_ids[0];
            s.video_ids = req.video_ids.clone();
        })
        .map_err(lib)?;
        Ok(to_value(&BTreeMap::from([("video", files.join("\n"))])))
    }

    fn analysis_upload(&self, c: &Client, req: &Request, cancel: &AtomicBool) -> Result<AnalysisMeta> {
        let lib = |e: anyhow::Error| Error::from_anyhow(&e);
        if req.video_id <= 0 {
            return Err(Error::new("Analyse ablegen: Video fehlt"));
        }
        teamwerk_source(&req.dir)?;
        let multi = !hb_library::analysis::part_frames(&req.dir).is_empty();
        if multi && (req.video_ids.len() < 2 || req.video_ids[0] != req.video_id) {
            return Err(Error::new("Analyse ablegen: die Videos der Teile fehlen"));
        }
        let ids: &[i64] = if multi { &req.video_ids } else { &[] };
        let zip = join_path(&req.dir, ".teamwerk-analyse.zip");
        let packed = hb_library::analysis::pack_analysis(&req.dir, &zip, env!("CARGO_PKG_VERSION"), ids).map_err(lib)?;
        let id = req.id;
        let total = packed.size as i64;
        let res = c.upload_analysis(
            req.video_id,
            &zip,
            &mut |n| {
                self.send(&Response {
                    id,
                    progress: Some(n),
                    data: Some(Value::from(total)),
                    ..Default::default()
                })
            },
            cancel,
        );
        let _ = std::fs::remove_file(&zip);
        let meta = res.map_err(|e| {
            // a server from before change video-parts compares the whole length with the first
            // video only
            if multi && e.msg.contains("video_mismatch") {
                Error::new("TeamWERK nimmt Analysen aus mehreren Videos erst ab einer neueren Version an")
            } else {
                e
            }
        })?;
        let sha = if meta.sha256.is_empty() {
            packed.sha256
        } else {
            meta.sha256.clone()
        };
        update_source(&req.dir, |s| {
            s.video_id = req.video_id;
            s.video_ids = ids.to_vec();
            s.analysis_sha256 = sha.clone();
            s.analysis_synced = now_rfc3339();
        })
        .map_err(lib)?;
        Ok(meta)
    }

    /// Loads the analysis of the video into the game folder; remembers video, hash and time.
    fn analysis_download(&self, c: &Client, req: &Request, cancel: &AtomicBool) -> Result<Value> {
        let lib = |e: anyhow::Error| Error::from_anyhow(&e);
        if req.video_id <= 0 {
            return Err(Error::new("Analyse laden: Video fehlt"));
        }
        teamwerk_source(&req.dir)?;
        let zip = join_path(&req.dir, ".teamwerk-analyse.zip");
        let id = req.id;
        c.download_analysis(
            req.video_id,
            &zip,
            &mut |n| {
                self.send(&Response {
                    id,
                    progress: Some(n),
                    ..Default::default()
                })
            },
            cancel,
        )?;
        let sha = hb_library::analysis::sha256_file(&zip).map_err(lib);
        let res = sha.and_then(|sha| {
            hb_library::analysis::unpack_analysis(&zip, &req.dir)
                .map(|m| (sha, m))
                .map_err(lib)
        });
        let _ = std::fs::remove_file(&zip);
        let (sha, manifest) = res?;
        update_source(&req.dir, |s| {
            // a game from several videos: the analysis lies at the first (change video-parts)
            s.video_ids = manifest.parts.iter().map(|p| p.video_id).collect();
            s.video_id = s.video_ids.first().copied().unwrap_or(req.video_id);
            s.analysis_sha256 = sha.clone();
            s.analysis_synced = now_rfc3339();
        })
        .map_err(lib)?;
        Ok(to_value(&manifest))
    }

    /// importGame creates or updates the run of a TeamWERK game: match.json with team lists from
    /// the report (or the squad of the club team) and events.csv from the course of the game.
    fn import_game(&self, c: &Client, req: &Request, cancel: &AtomicBool) -> Result<ImportResult> {
        if req.folder.is_empty() {
            return Err(Error::new("Spiel laden: Spiele-Ordner fehlt"));
        }
        let g = c.game(req.game_id, cancel)?;
        let (home, guest, club_side) = home_guest(&g);
        let mut ng = hb_library::NewGame {
            folder: req.folder.clone(),
            name: hb_library::slug(&g.date, &home, &guest),
            home,
            guest,
            date: g.date.clone(),
            half_minutes: req.half,
            team: youth(&g),
            source: Some(TeamWerkSource { server: c.server(), game_id: g.id, ..Default::default() }),
            ..Default::default()
        };
        let mut res = ImportResult::default();
        match c.report(g.id, cancel) {
            Ok(r) => {
                res.has_report = true;
                let (lineup, evs, notes) = from_report(&r);
                ng.lineup = Some(lineup);
                ng.events = evs;
                ng.write_events = true;
                res.notes = notes;
                if !r.home_team.is_empty() && !r.guest_team.is_empty() {
                    ng.home = r.home_team.clone();
                    ng.guest = r.guest_team.clone();
                }
            }
            Err(e) if e.is(Sentinel::NotFound) => {
                res.notes.push("kein Spielbericht: Aufstellung aus dem Kader, Spielverlauf fehlt".into());
                let mut lineup: BTreeMap<String, Vec<LineupPlayer>> =
                    BTreeMap::from([("heim".into(), Vec::new()), ("gast".into(), Vec::new())]);
                if let Some(t) = g.teams.first() {
                    let ps = c.roster(t.id, cancel)?;
                    lineup.insert(club_side.clone(), from_roster(&ps));
                }
                ng.lineup = Some(lineup);
                ng.write_events = !exists(&join_path(&join_path(&req.folder, &ng.name), "events.csv"));
            }
            Err(e) => return Err(e),
        }
        let dir = hb_library::create(ng, &*self.probe).map_err(|e| Error::from_anyhow(&e))?;
        res.dir = dir;
        match c.videos(&g, cancel) {
            Err(e) => res.notes.push(e.msg),
            Ok(vs) => res.videos = vs,
        }
        Ok(res)
    }

    /// newGame creates a local game; with team_id the team list of side comes from that squad.
    fn new_game(&self, req: &Request, cancel: &AtomicBool) -> Result<Option<Value>> {
        if req.folder.is_empty() {
            return Err(Error::new("Spiel anlegen: Spiele-Ordner fehlt"));
        }
        let mut ng = hb_library::NewGame {
            folder: req.folder.clone(),
            home: req.home.clone(),
            guest: req.guest.clone(),
            date: req.date.clone(),
            half_minutes: req.half,
            video: if req.videos.len() > 1 { String::new() } else { req.videos.first().unwrap_or(&req.video).clone() },
            write_events: true,
            team: req.team.trim().to_string(),
            ..Default::default()
        };
        if req.team_id > 0 {
            if req.side != "heim" && req.side != "gast" {
                return Err(Error::new("Spiel anlegen: Seite des Kaders fehlt (heim oder gast)"));
            }
            let c = self.current()?;
            let ps = c.roster(req.team_id, cancel)?;
            let mut lineup: BTreeMap<String, Vec<LineupPlayer>> =
                BTreeMap::from([("heim".into(), Vec::new()), ("gast".into(), Vec::new())]);
            lineup.insert(req.side.clone(), from_roster(&ps));
            ng.lineup = Some(lineup);
        }
        let slug = hb_library::slug(&req.date, &req.home, &req.guest);
        if exists(&join_path(&join_path(&req.folder, &slug), "run.json")) {
            return Err(Error::new("Spiel anlegen: dieses Spiel gibt es schon"));
        }
        let dir = hb_library::create(ng, &*self.probe).map_err(|e| Error::from_anyhow(&e))?;
        if req.videos.len() > 1 {
            hb_library::set_video_parts(&dir, &req.videos, &*self.probe_parts, &*self.probe)
                .map_err(|e| Error::from_anyhow(&e))?;
        }
        Ok(Some(to_value(&BTreeMap::from([("dir", dir)]))))
    }
}

fn team_entry(t: &Team, halves: &HashMap<String, i64>) -> TeamEntry {
    let age = t.age_class();
    TeamEntry {
        id: t.id,
        name: t.name.clone(),
        display_short: t.display_short.clone(),
        display_long: t.display_long.clone(),
        half_minutes: halves.get(&age).copied().unwrap_or(0),
        age_class: age,
    }
}

fn exists(p: &str) -> bool {
    std::fs::metadata(p).is_ok()
}
