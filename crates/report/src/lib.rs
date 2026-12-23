//! Package report writes `hb report`: self-contained HTML pages with what `hb goals` and
//! `hb stats` found — a scene list of the report's actions, goals with scorer and shot
//! position, shot maps, running, heat maps, defence formations — and how far each figure can
//! be trusted. Players appear by number only, never by name. RUN/report.html plays the scenes
//! from the local video and so shows minors: it stays on this computer. RUN/report_teilen.html
//! is the same without video, to pass on. No OpenCV. Port of internal/report.

use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use anyhow::{Result, anyhow};

use hb_gocompat::join_path;
use hb_stats::{GoalJson, GoalsFile, gomath};
use hb_teams as teams;

mod ballmodel;
mod colors;
mod court;
mod matchstats;
mod page;
mod page_text;
mod scenes;

pub use colors::Colors;
pub use court::CourtFrame;
pub use scenes::Scene;

// Pages in the run directory: with the local video, and without it to pass on.
pub const FILE: &str = "report.html";
pub const SHARE_FILE: &str = "report_teilen.html";

/// MinMPerMin: a field player in play covers more than this per minute (Leonberg: 70–100 m);
/// a number below it over minutes hangs on someone beside the court.
pub const MIN_M_PER_MIN: i64 = 40;

/// Team is one side of the page.
#[derive(Debug, Clone, Default)]
pub struct Team {
    pub key: String,
    pub name: String,
    pub goals: i64,
    pub goals_with_shot: i64,
    pub scorers: Vec<Scorer>,
    pub players: Vec<Player>,
    /// players with more measured time than the video has
    pub doubtful: i64,
    pub formations: Vec<Formation>,
    /// data URLs (template.URL)
    pub shot_map: String,
    pub heat_map: String,
    pub shot_map_alt: String,
    pub heat_map_alt: String,
    pub mean_shot_dist_m: f64,
    pub seven_ms: f64,
    pub six_shots: i64,
    pub backs: i64,
    pub wingers: i64,
}

#[derive(Debug, Clone, Default)]
pub struct Scorer {
    pub number: i64,
    pub goals: i64,
    pub seven_m: i64,
    pub mean_dist: String,
    pub kreis: i64,
    pub rueckraum: i64,
    pub aussen: i64,
}

#[derive(Debug, Clone, Default)]
pub struct Player {
    pub number: i64,
    pub measured_min: f64,
    pub distance_km: f64,
    pub m_per_min: i64,
    pub doubtful: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Formation {
    pub name: String,
    pub count: i64,
    pub minutes: f64,
}

#[derive(Debug, Clone, Default)]
pub struct Page {
    pub home: String,
    pub guest: String,
    pub from_s: f64,
    pub to_s: f64,
    pub score: String,
    pub teams: Vec<Team>,
    pub scenes: Vec<Scene>,
    /// numbers in the scenes, for the filter
    pub numbers: Vec<i64>,
    pub report_goals: i64,
    pub located: i64,
    pub plausible: i64,
    /// per scene; None without tracks.csv
    pub court: Option<Vec<Vec<CourtFrame>>>,
    /// jersey colours on the court view
    pub colors: Colors,
    /// the court view shows the ball
    pub ball: bool,
    /// file:// URL of the local video; empty on the page to pass on (template.URL)
    pub video: String,
    pub video_path: String,
    /// the section „Statistik“ (hb_matchstats), placed before the notes
    pub stats_html: String,
}

fn read_goals(path: &Path) -> Result<Vec<GoalJson>> {
    let b = std::fs::read(path).map_err(|_| anyhow!("{} fehlt: zuerst `hb goals`", path.display()))?;
    let gf: GoalsFile = serde_json::from_slice(&b)?;
    Ok(gf.goals)
}

/// Run writes RUN/report.html and RUN/report_teilen.html; `hb goals` and `hb stats` must
/// have run. withBall draws the ball (ball_sam3.csv) and who has it (possession.csv) on the
/// court view: off by default, SAM 3.1 per frame takes other round things for the ball too
/// often (Leonberg: about a third of the samples with a ball, some of them wrong).
/// Returns (local, share).
pub fn run(run_dir: &str, with_ball: bool) -> Result<(String, String)> {
    let run = hb_rundir::load(run_dir)?;
    let m = hb_events::load_match(run_dir)?;
    let mut p = Page { home: m.home.clone(), guest: m.guest.clone(), ..Default::default() };
    p.from_s = run.start();
    p.to_s = match run.end_s {
        Some(e) => e,
        None => run.video.frame_count as f64 / run.video.fps,
    };
    let video = p.to_s - p.from_s;

    let goals = read_goals(&run.goals_json())?;
    let (shots, _) = hb_stats::read_shots(run.goals_json())?;
    p.report_goals = goals.len() as i64;
    for g in &goals {
        if g.report_track >= 0 {
            p.located += 1;
        }
        if g.report_plausible {
            p.plausible += 1;
        }
        p.score = g.score.clone();
    }
    p.scenes = scenes::scenes(run_dir, &m, &goals, &shots, p.from_s, p.to_s);
    let st = hb_matchstats::compute(&matchstats::input(run_dir, &m));
    p.stats_html = matchstats::section(&st, &m.home, &m.guest);
    let mut seen = std::collections::HashSet::new();
    for s in &p.scenes {
        if s.number > 0 && seen.insert(s.number) {
            p.numbers.push(s.number);
        }
    }
    p.numbers.sort_unstable();
    p.colors = colors::jersey_colors(&run.teams_json());
    if let Ok(ts) = hb_tracks::read(run.tracks_csv()) {
        let mut bi = court::BallInfo::default();
        if with_ball {
            bi = court::read_ball_info(run_dir, &p.scenes);
            p.ball = !bi.balls.is_empty();
        }
        p.court = Some(court::court_frames(&ts, &p.scenes, &bi));
    }

    let dir = run.stats_dir().to_string_lossy().into_owned();
    let players = read_csv(&join_path(&dir, "players.csv")).unwrap_or_default();
    let scorers = read_csv(&join_path(&dir, "scorers.csv")).unwrap_or_default();
    let forms = read_csv(&join_path(&dir, "formations.csv")).unwrap_or_default();
    let get = |r: &HashMap<String, String>, k: &str| r.get(k).cloned().unwrap_or_default();
    for key in [teams::HOME, teams::GUEST] {
        let name = if key == teams::HOME { m.home.clone() } else { m.guest.clone() };
        let mut t = Team { key: key.into(), name, ..Default::default() };
        t.goals = goals.iter().filter(|g| g.side == key).count() as i64;
        let mut dist = 0.0;
        let mut n_dist = 0;
        for s in &shots {
            if s.team != key {
                continue;
            }
            t.goals_with_shot += 1;
            match s.zone.as_str() {
                hb_stats::ZONE_SEVEN_M => {
                    t.seven_ms += 1.0;
                    continue;
                }
                hb_stats::ZONE_BACK => t.backs += 1,
                hb_stats::ZONE_WING => t.wingers += 1,
                _ => t.six_shots += 1,
            }
            dist += s.dist_m;
            n_dist += 1;
        }
        if n_dist > 0 {
            t.mean_shot_dist_m = (dist / n_dist as f64 * 10.0).round() / 10.0;
        }
        for r in &scorers {
            if get(r, "team") != key {
                continue;
            }
            t.scorers.push(Scorer {
                number: atoi(&get(r, "number")),
                goals: atoi(&get(r, "goals")),
                seven_m: atoi(&get(r, "seven_m")),
                mean_dist: get(r, "mean_dist_m"),
                kreis: atoi(&get(r, "kreis")),
                rueckraum: atoi(&get(r, "rueckraum")),
                aussen: atoi(&get(r, "aussen")),
            });
        }
        for r in &players {
            if get(r, "team") != key || get(r, "number").is_empty() || get(r, "role") != key {
                continue; // tracks without number and goalkeepers stay out
            }
            let (measured, dist) = (atof(&get(r, "measured_s")), atof(&get(r, "distance_m")));
            let mut pl = Player {
                number: atoi(&get(r, "number")),
                measured_min: (measured / 6.0).round() / 10.0,
                distance_km: (dist / 10.0).round() / 100.0,
                doubtful: measured > video * 1.05,
                m_per_min: 0,
            };
            if measured > 0.0 {
                pl.m_per_min = (dist / measured * 60.0).round() as i64;
            }
            // Minutes on court hardly moving: someone at the bench or a spectator carries the number.
            if measured > 120.0 && pl.m_per_min < MIN_M_PER_MIN {
                pl.doubtful = true;
            }
            if pl.doubtful {
                t.doubtful += 1;
            }
            t.players.push(pl);
        }
        hb_gocompat::sort::slice(&mut t.players, |a, b| a.distance_km > b.distance_km);
        // Go collects from a map (random order) before sorting; here in order of first
        // appearance, which only matters for formations of equal minutes.
        let mut fm: Vec<Formation> = Vec::new();
        for r in &forms {
            if get(r, "defending_team") != key {
                continue;
            }
            let name = get(r, "formation");
            let i = match fm.iter().position(|f| f.name == name) {
                Some(i) => i,
                None => {
                    fm.push(Formation { name: name.clone(), ..Default::default() });
                    fm.len() - 1
                }
            };
            fm[i].count += 1;
            fm[i].minutes += (atof(&get(r, "to_s")) - atof(&get(r, "from_s"))) / 60.0;
        }
        for f in &mut fm {
            f.minutes = (f.minutes * 10.0).round() / 10.0;
        }
        t.formations = fm;
        hb_gocompat::sort::slice(&mut t.formations, |a, b| a.minutes > b.minutes);
        t.shot_map = image(&join_path(&dir, &format!("shots_{key}.png")));
        t.shot_map_alt = format!("Wurfbild {}", t.name);
        t.heat_map = image(&join_path(&dir, &format!("heatmap_{key}.png")));
        t.heat_map_alt = format!("Aufenthalt {}", t.name);
        p.teams.push(t);
    }
    let share = join_path(run_dir, SHARE_FILE);
    write(&share, &p)?;
    p.video_path = abs_path(&run.video.path)?;
    p.video = file_url(&p.video_path);
    let local = join_path(run_dir, FILE);
    write(&local, &p)?;
    Ok((local, share))
}

fn write(path: &str, p: &Page) -> Result<()> {
    let mut s = page::render(p)?;
    if !p.stats_html.is_empty()
        && let Some(i) = s.find(matchstats::BEFORE)
    {
        s.insert_str(i, &p.stats_html);
    }
    std::fs::write(path, s).map_err(|e| anyhow!("open {}: {}", path, e))
}

/// filepath.Abs
fn abs_path(p: &str) -> Result<String> {
    if p.starts_with('/') {
        return Ok(hb_gocompat::clean_path(p));
    }
    let wd = std::env::current_dir()?;
    Ok(join_path(&wd.to_string_lossy(), p))
}

/// `(&url.URL{Scheme: "file", Path: p}).String()`: "file://" + the escaped path.
fn file_url(p: &str) -> String {
    let mut out = String::from("file://");
    if !p.is_empty() && !p.starts_with('/') {
        // url.URL.String adds no slash without a host; a relative path stays as is.
    }
    for &c in p.as_bytes() {
        let keep = c.is_ascii_alphanumeric()
            || matches!(c, b'-' | b'_' | b'.' | b'~' | b'$' | b'&' | b'+' | b',' | b'/' | b':' | b';' | b'=' | b'@');
        if keep {
            out.push(c as char);
        } else {
            out.push_str(&format!("%{c:02X}"));
        }
    }
    out
}

/// SceneSpans are the video time spans of the scenes the page shows (for `hb ball-sam3
/// --scenes`); `hb goals` must have run.
pub fn scene_spans(run_dir: &str) -> Result<Vec<[f64; 2]>> {
    let run = hb_rundir::load(run_dir)?;
    let m = hb_events::load_match(run_dir)?;
    let gf: GoalsFile = hb_rundir::read_json(&run.goals_json(), "goals.json (zuerst `hb goals`)")?;
    let (shots, _) = hb_stats::read_shots(run.goals_json())?;
    let to = match run.end_s {
        Some(e) => e,
        None => run.video.frame_count as f64 / run.video.fps,
    };
    Ok(scenes::scenes(run_dir, &m, &gf.goals, &shots, run.start(), to).iter().map(|s| [s.start_s, s.end_s]).collect())
}

fn read_csv(path: &str) -> Result<Vec<HashMap<String, String>>> {
    let f = File::open(path)?;
    let recs = hb_gocompat::csv::Reader::new(BufReader::new(f)).read_all()?;
    if recs.is_empty() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for r in &recs[1..] {
        let mut m = HashMap::new();
        for (i, h) in recs[0].iter().enumerate() {
            if i < r.len() {
                m.insert(h.clone(), r[i].clone());
            }
        }
        out.push(m);
    }
    Ok(out)
}

/// image embeds a PNG as a data URL ("" when it is missing).
fn image(path: &str) -> String {
    match std::fs::read(path) {
        Ok(b) => format!("data:image/png;base64,{}", base64(&b)),
        Err(_) => String::new(),
    }
}

/// base64.StdEncoding
fn base64(b: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        out.push(A[(n >> 18) as usize & 63] as char);
        out.push(A[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 { A[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if c.len() > 2 { A[n as usize & 63] as char } else { '=' });
    }
    out
}

/// strconv.Atoi with the error ignored.
pub(crate) fn atoi(s: &str) -> i64 {
    let d = s.strip_prefix(['+', '-']).unwrap_or(s);
    if d.is_empty() || !d.bytes().all(|b| b.is_ascii_digit()) {
        return 0;
    }
    s.parse().unwrap_or(0)
}

/// strconv.ParseFloat with the error ignored.
pub(crate) fn atof(s: &str) -> f64 {
    s.parse().unwrap_or(0.0)
}

pub(crate) use gomath::hypot;

/// most is the key counted most often (the smaller on a tie), 0 for none.
pub(crate) fn most(m: &BTreeMap<i64, i64>) -> i64 {
    let (mut best, mut n) = (0, 0);
    for (&k, &c) in m {
        if c > n || (c == n && k < best) {
            best = k;
            n = c;
        }
    }
    best
}

#[cfg(test)]
mod tests;
