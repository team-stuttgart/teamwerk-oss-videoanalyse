//! The TeamWERK API: seasons, games, match reports, squads, videos and the download (Go api.go).

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use chrono::NaiveDate;
use regex::Regex;
use serde::{Deserialize, Deserializer, Serialize};

use crate::client::{Cancel, Client, Response, canceled, status_error};
use crate::error::{Error, Result, Sentinel};

/// Go decodes null into a non-pointer field as "no change" (zero value).
pub(crate) fn nd<'de, D: Deserializer<'de>, T: Deserialize<'de> + Default>(d: D) -> std::result::Result<T, D::Error> {
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}

/// Season is the active season.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Season {
    #[serde(default, deserialize_with = "nd")]
    pub id: i64,
    #[serde(default, deserialize_with = "nd")]
    pub name: String,
    #[serde(default, deserialize_with = "nd")]
    pub start_date: String,
    #[serde(default, deserialize_with = "nd")]
    pub end_date: String,
}

/// Team is a club team as listed with a game or in /api/teams/my.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Team {
    #[serde(default, deserialize_with = "nd")]
    pub id: i64,
    #[serde(default, deserialize_with = "nd")]
    pub name: String,
    /// e.g. mB2: gender, age class letter, team number
    #[serde(default, deserialize_with = "nd")]
    pub display_short: String,
    #[serde(default, deserialize_with = "nd")]
    pub display_long: String,
}

static AGE_CLASS_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b([A-E])-Jugend").unwrap());

impl Team {
    /// AgeClass of a team as TeamWERK names it ("B-Jugend"), from the long name or the second
    /// letter of the short name; "" if neither tells it.
    pub fn age_class(&self) -> String {
        if let Some(m) = AGE_CLASS_RE.captures(&self.display_long) {
            return format!("{}-Jugend", m[1].to_uppercase());
        }
        let r: Vec<char> = self.display_short.chars().collect();
        if r.len() >= 2 {
            let up: String = r[1].to_uppercase().collect();
            if up.chars().count() == 1 && "ABCDE".contains(up.as_str()) {
                return format!("{up}-Jugend");
            }
        }
        String::new()
    }
}

/// Game is an entry of GET /api/games. EventType is heim, auswärts or generisch. Date comes as
/// 2006-01-02 or, from the SQLite driver of TeamWERK, as 2006-01-02T00:00:00Z; the client
/// keeps the day only.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Game {
    #[serde(default, deserialize_with = "nd")]
    pub id: i64,
    /// 2006-01-02
    #[serde(default, deserialize_with = "nd")]
    pub date: String,
    #[serde(default, deserialize_with = "nd")]
    pub time: String,
    #[serde(default, deserialize_with = "nd")]
    pub opponent: String,
    #[serde(default, deserialize_with = "nd")]
    pub event_type: String,
    #[serde(default, deserialize_with = "nd")]
    pub is_training: bool,
    #[serde(default, deserialize_with = "nd")]
    pub teams: Vec<Team>,
}

/// Report is the parsed match report (GET /api/games/{id}/bwhv-report).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Report {
    #[serde(rename = "reportId", default, deserialize_with = "nd")]
    pub report_id: i64,
    #[serde(default, deserialize_with = "nd")]
    pub state: String,
    #[serde(rename = "homeTeam", default, deserialize_with = "nd")]
    pub home_team: String,
    #[serde(rename = "guestTeam", default, deserialize_with = "nd")]
    pub guest_team: String,
    #[serde(rename = "homeGoals", default)]
    pub home_goals: Option<i64>,
    #[serde(rename = "guestGoals", default)]
    pub guest_goals: Option<i64>,
    #[serde(default, deserialize_with = "nd")]
    pub players: Vec<ReportPlayer>,
    #[serde(default, deserialize_with = "nd")]
    pub events: Vec<ReportEvent>,
    #[serde(rename = "warnings", default, deserialize_with = "nd")]
    pub report_issues: Vec<String>,
}

/// ReportPlayer is a line of the team lists in the report. Side is home or guest.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ReportPlayer {
    #[serde(default, deserialize_with = "nd")]
    pub name: String,
    #[serde(default, deserialize_with = "nd")]
    pub side: String,
    #[serde(default)]
    pub number: Option<i64>,
    #[serde(default, deserialize_with = "nd")]
    pub goals: i64,
    #[serde(rename = "sevenMAttempts", default, deserialize_with = "nd")]
    pub seven_m_att: i64,
    #[serde(rename = "sevenMGoals", default, deserialize_with = "nd")]
    pub seven_m_goals: i64,
    #[serde(rename = "twoMin", default, deserialize_with = "nd")]
    pub two_min: i64,
    #[serde(default, deserialize_with = "nd")]
    pub warnings: i64,
    #[serde(default, deserialize_with = "nd")]
    pub disq: i64,
}

/// ReportEvent is a line of the course of the game in the report.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ReportEvent {
    #[serde(default, deserialize_with = "nd")]
    pub seq: i64,
    #[serde(rename = "clockTime", default, deserialize_with = "nd")]
    pub clock_time: String,
    #[serde(rename = "gameSecond", default, deserialize_with = "nd")]
    pub game_second: i64,
    #[serde(rename = "scoreHome", default)]
    pub score_home: Option<i64>,
    #[serde(rename = "scoreGuest", default)]
    pub score_guest: Option<i64>,
    #[serde(default, deserialize_with = "nd")]
    pub kind: String,
    #[serde(default, deserialize_with = "nd")]
    pub side: String,
    #[serde(rename = "playerName", default)]
    pub player_name: Option<String>,
    #[serde(default)]
    pub number: Option<i64>,
}

/// RosterPlayer is a player of a team squad (GET /api/teams/{id}/roster).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RosterPlayer {
    #[serde(default, deserialize_with = "nd")]
    pub name: String,
    #[serde(rename = "jerseyNumber", default)]
    pub jersey_number: Option<i64>,
}

/// Video is an entry of GET /api/videos.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Video {
    #[serde(default, deserialize_with = "nd")]
    pub id: i64,
    #[serde(default, deserialize_with = "nd")]
    pub title: String,
    #[serde(default, deserialize_with = "nd")]
    pub team_id: i64,
    #[serde(default)]
    pub game_id: Option<i64>,
    #[serde(default, deserialize_with = "nd")]
    pub status: String,
    #[serde(default)]
    pub duration_sec: Option<i64>,
    #[serde(default)]
    pub disk_bytes: Option<i64>,
    #[serde(default, deserialize_with = "nd")]
    pub team_name: String,
    #[serde(default, deserialize_with = "nd")]
    pub created_at: String,
    /// not assigned to the game in TeamWERK
    #[serde(default, deserialize_with = "nd", skip_serializing_if = "hb_gocompat::is_false")]
    pub unlinked: bool,
    /// time of the VideoAnalyse analysis stored at the video, None without one
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub analysis_at: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(bound(deserialize = "T: Deserialize<'de>"))]
struct Page<T> {
    #[serde(default, deserialize_with = "nd")]
    items: Vec<T>,
    #[serde(default, deserialize_with = "nd")]
    total: i64,
}

impl Client {
    /// HalfMinutes returns the half length per age class ("B-Jugend" → 25) as set in TeamWERK
    /// (GET /api/age-class-rules; needs read rights on squads).
    pub fn half_minutes(&self, cancel: Cancel) -> Result<HashMap<String, i64>> {
        #[derive(Deserialize, Default)]
        struct Rule {
            #[serde(default, deserialize_with = "nd")]
            age_class: String,
            #[serde(rename = "half_duration_minutes", default, deserialize_with = "nd")]
            half: i64,
        }
        let rules: Option<Vec<Rule>> = self.get_json("Spielzeiten laden", "/api/age-class-rules", cancel)?;
        let mut out = HashMap::new();
        for r in rules.unwrap_or_default() {
            if r.half > 0 {
                out.insert(r.age_class, r.half);
            }
        }
        Ok(out)
    }

    /// ActiveSeason returns the active season.
    pub fn active_season(&self, cancel: Cancel) -> Result<Season> {
        let s: Option<Season> = self.get_json("Saison laden", "/api/seasons/active", cancel)?;
        Ok(s.unwrap_or_default())
    }

    /// Games lists the games of a season (all pages).
    pub fn games(&self, season_id: i64, cancel: Cancel) -> Result<Vec<Game>> {
        let mut all = Vec::new();
        let mut offset = 0i64;
        loop {
            let path = format!("/api/games?season_id={season_id}&limit=200&offset={offset}");
            let page: Option<Page<Game>> = self.get_json("Spiele laden", &path, cancel)?;
            let mut page = page.unwrap_or_default();
            for g in page.items.iter_mut() {
                g.date = date_only(&g.date);
            }
            let n = page.items.len() as i64;
            all.extend(page.items);
            offset += n;
            if n == 0 || offset >= page.total {
                return Ok(all);
            }
        }
    }

    /// Game loads one game.
    pub fn game(&self, id: i64, cancel: Cancel) -> Result<Game> {
        #[derive(Deserialize, Default)]
        struct Out {
            #[serde(default, deserialize_with = "nd")]
            game: Game,
        }
        let out: Option<Out> = self.get_json("Spiel laden", &format!("/api/games/{id}"), cancel)?;
        let mut g = out.unwrap_or_default().game;
        g.date = date_only(&g.date);
        Ok(g)
    }

    /// Report loads the match report of a game; NotFound when there is none.
    pub fn report(&self, game_id: i64, cancel: Cancel) -> Result<Report> {
        let r: Option<Report> =
            self.get_json("Spielbericht laden", &format!("/api/games/{game_id}/bwhv-report"), cancel)?;
        Ok(r.unwrap_or_default())
    }

    /// MyTeams lists the teams of the signed-in user.
    pub fn my_teams(&self, cancel: Cancel) -> Result<Vec<Team>> {
        let ts: Option<Vec<Team>> = self.get_json("Mannschaften laden", "/api/teams/my", cancel)?;
        Ok(ts.unwrap_or_default())
    }

    /// Roster loads the players of a team squad.
    pub fn roster(&self, team_id: i64, cancel: Cancel) -> Result<Vec<RosterPlayer>> {
        #[derive(Deserialize, Default)]
        struct Out {
            #[serde(default, deserialize_with = "nd")]
            players: Vec<RosterPlayer>,
        }
        let out: Option<Out> = self.get_json("Kader laden", &format!("/api/teams/{team_id}/roster"), cancel)?;
        Ok(out.unwrap_or_default().players)
    }

    /// Videos lists the videos of a game. A game may belong to several teams and a video hangs on
    /// one of them, so all teams of the game are searched. Videos without a game (e.g. uploaded
    /// without assignment) count when they come from such a team and their title names the game
    /// day or they were created up to two days after it; they get Unlinked.
    pub fn videos(&self, g: &Game, cancel: Cancel) -> Result<Vec<Video>> {
        let mut m = self.game_videos(std::slice::from_ref(g), cancel)?;
        Ok(m.remove(&g.id).unwrap_or_default())
    }

    /// GameVideos lists the videos of several games like Videos, loading the videos of each team
    /// only once. Every game gets an entry (empty if it has no video). It fails only if no team
    /// could be read.
    pub fn game_videos(&self, gs: &[Game], cancel: Cancel) -> Result<HashMap<i64, Vec<Video>>> {
        let mut by_team: HashMap<i64, Vec<Video>> = HashMap::new();
        let mut first_err: Option<Error> = None;
        let mut ok = false;
        for g in gs {
            for t in &g.teams {
                if by_team.contains_key(&t.id) {
                    continue;
                }
                match self.team_videos(t.id, cancel) {
                    Err(e) => {
                        if first_err.is_none() {
                            first_err = Some(e);
                        }
                        by_team.insert(t.id, Vec::new());
                    }
                    Ok(vs) => {
                        ok = true;
                        by_team.insert(t.id, vs);
                    }
                }
            }
        }
        if !ok && let Some(e) = first_err {
            return Err(e);
        }
        let mut out = HashMap::new();
        for g in gs {
            let mut list: Vec<Video> = Vec::new();
            let mut seen: HashSet<i64> = HashSet::new();
            for t in &g.teams {
                for v in by_team.get(&t.id).map(|v| v.as_slice()).unwrap_or_default() {
                    if seen.contains(&v.id) {
                        continue;
                    }
                    let mut v = v.clone();
                    if v.game_id == Some(g.id) {
                    } else if v.game_id.is_none() && same_day(&v, &g.date) {
                        v.unlinked = true;
                    } else {
                        continue;
                    }
                    seen.insert(v.id);
                    list.push(v);
                }
            }
            // "… 1/2" before "… 2/2"
            list.sort_by(|a, b| a.unlinked.cmp(&b.unlinked).then_with(|| a.title.cmp(&b.title)));
            out.insert(g.id, list);
        }
        Ok(out)
    }

    /// teamVideos lists all videos of a team (all pages).
    fn team_videos(&self, team_id: i64, cancel: Cancel) -> Result<Vec<Video>> {
        let mut all = Vec::new();
        let mut offset = 0i64;
        loop {
            // url.Values.Encode: keys sorted
            let q = format!("limit=200&offset={offset}&team_id={team_id}");
            let page: Option<Page<Video>> = self.get_json("Videos laden", &format!("/api/videos?{q}"), cancel)?;
            let page = page.unwrap_or_default();
            let n = page.items.len() as i64;
            all.extend(page.items);
            offset += n;
            if n == 0 || offset >= page.total {
                return Ok(all);
            }
        }
    }

    /// Download saves a ready video as MP4 to dst. TeamWERK assembles the file while sending, so
    /// a download cannot be resumed: it is written to dst+".part" and renamed at the end; a broken
    /// download leaves no dst. progress gets the bytes so far.
    pub fn download(&self, video_id: i64, dst: &str, progress: &mut dyn FnMut(i64), cancel: Cancel) -> Result<()> {
        let mut resp = self.get(&format!("/api/videos/{video_id}/download"), cancel)?;
        match resp.status {
            200 => {}
            404 => return Err(Error::sentinel(Sentinel::NotFound).wrap("Video laden")),
            409 => return Err(Error::new("Video laden: das Video ist noch nicht fertig verarbeitet")),
            503 => {
                if Client::retry_after(&resp) {
                    return Err(Error::sentinel(Sentinel::DownloadBusy).try_stream());
                }
                return Err(status_error("Video laden", resp).try_stream());
            }
            s => {
                let err = status_error("Video laden", resp);
                if s >= 500 {
                    // the server could not assemble the file (disk, ffmpeg)
                    return Err(err.try_stream());
                }
                return Err(err);
            }
        }
        save_body(&mut resp, dst, progress, cancel)?
            .map_err(|e| Error::new(format!("Video laden abgebrochen: {e}")).try_stream())
    }
}

/// Writes a response body to dst.part with progress (at most every 500 ms), then renames it
/// to dst. Ok(Err(text)) is a broken transfer (the part file is removed); Err is a file error.
pub(crate) fn save_body(
    resp: &mut Response,
    dst: &str,
    progress: &mut dyn FnMut(i64),
    cancel: Cancel,
) -> Result<std::result::Result<(), String>> {
    let part = format!("{dst}.part");
    let mut f = fs::File::create(&part).map_err(|e| Error::new(format!("open {part}: {}", go_io_msg(&e))))?;
    let mut n: i64 = 0;
    let mut last: Option<Instant> = None;
    let every = Duration::from_millis(500);
    let mut buf = vec![0u8; 32 * 1024];
    let res: std::result::Result<(), String> = loop {
        if canceled(cancel) {
            break Err("context canceled".into());
        }
        let k = match resp.body().read(&mut buf) {
            Ok(0) => break Ok(()),
            Ok(k) => k,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => break Err("unexpected EOF".into()),
            Err(e) => break Err(e.to_string()),
        };
        if let Err(e) = f.write_all(&buf[..k]) {
            break Err(format!("write {part}: {}", go_io_msg(&e)));
        }
        n += k as i64;
        if last.is_none_or(|t| t.elapsed() >= every) {
            last = Some(Instant::now());
            progress(n);
        }
    };
    drop(f);
    if let Err(e) = res {
        let _ = fs::remove_file(&part);
        return Ok(Err(e));
    }
    progress(n);
    fs::rename(&part, dst).map_err(|e| Error::new(format!("rename {part} {dst}: {}", go_io_msg(&e))))?;
    Ok(Ok(()))
}

/// Go's text of an *os.PathError's inner error.
pub(crate) fn go_io_msg(e: &std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::NotFound => "no such file or directory".into(),
        std::io::ErrorKind::PermissionDenied => "permission denied".into(),
        _ => {
            let s = e.to_string();
            match s.find(" (os error") {
                Some(i) => s[..i].to_lowercase(),
                None => s,
            }
        }
    }
}

/// dateOnly keeps the day of "2006-01-02" or an RFC 3339 time ("2006-01-02T00:00:00Z").
pub fn date_only(s: &str) -> String {
    let s = s.trim();
    if s.len() > 10 && s.as_bytes()[10] == b'T' && s.is_char_boundary(10) {
        return s[..10].to_string();
    }
    s.to_string()
}

fn parse_day(s: &str) -> Option<NaiveDate> {
    if !hb_library::valid_date(s) {
        return None;
    }
    NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()
}

/// sameDay: the title names the game day (31.12.2026 or 2026-12-31) or the video was created on
/// the game day or up to two days later.
fn same_day(v: &Video, date: &str) -> bool {
    let Some(d) = parse_day(date) else { return false };
    if v.title.contains(&d.format("%d.%m.%Y").to_string()) || v.title.contains(date) {
        return true;
    }
    let Some(created) = parse_day(&date_only(&v.created_at.replacen(' ', "T", 1))) else { return false };
    created >= d && created <= d + chrono::Days::new(2)
}
