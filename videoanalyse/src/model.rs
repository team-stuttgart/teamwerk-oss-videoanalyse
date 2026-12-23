//! Run and scene list: loading `run.json` and `scenes.json`, filter and navigation.
//! No UI types.

use serde::Deserialize;
use std::fmt;
use std::path::{Path, PathBuf};

/// Video of the run (subset of `run.json`).
#[derive(Debug, Clone, Deserialize)]
pub struct VideoInfo {
    pub path: PathBuf,
    pub width: u32,
    pub height: u32,
    pub frame_count: u64,
    pub fps: f64,
    #[serde(default)]
    pub fps_nominal: f64,
}

#[derive(Debug, Deserialize)]
struct RunFile {
    format_version: u32,
    video: VideoInfo,
    end_s: Option<f64>,
}

/// A participant of a scene.
#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Player {
    pub number: u32,
    pub role: String,
}

/// One entry of `scenes.json` (written by `hb scenes`).
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct Scene {
    pub id: u32,
    pub kind: String,
    #[serde(default)]
    pub side: String,
    pub start_s: f64,
    pub end_s: f64,
    #[serde(default)]
    pub anchor_s: f64,
    #[serde(default)]
    pub game_time: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub players: Vec<Player>,
    #[serde(default)]
    pub confidence: f64,
    #[serde(default)]
    pub needs_review: bool,
    #[serde(default)]
    pub note: String,
    /// `<kind>:<event_seq>`, stable across runs of `hb scenes`.
    #[serde(default)]
    pub key: String,
    /// "" | bestaetigt | verworfen
    #[serde(default)]
    pub review: String,
    /// Report kind, for attacks the result (tor, 7m, strafe, ohne_tor).
    #[serde(default)]
    pub detail: String,
    /// Attacks: type first (positionsangriff, konter, zweite_welle), then ueberzahl/unterzahl.
    #[serde(default)]
    pub categories: Vec<String>,
    /// Goals: the throw (position, zone, corner, defence).
    #[serde(default)]
    pub shot: Option<Shot>,
    /// The coach's note (`note` holds the automatic hints).
    #[serde(default)]
    pub comment: String,
    /// bericht, tafel, uhr, video; hand for a scene tagged in the viewer (`hb` writes an
    /// empty list as null).
    #[serde(default, deserialize_with = "null_as_empty")]
    pub sources: Vec<String>,
    /// Changed by hand in the viewer (`auto` in scenes.json keeps the automatic state).
    #[serde(default, rename = "auto", deserialize_with = "present")]
    pub edited: bool,
}

fn null_as_empty<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    Ok(Option::<Vec<String>>::deserialize(d)?.unwrap_or_default())
}

/// Whether an optional field is there (its content is the store's business).
fn present<'de, D: serde::Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    let v: Option<serde::de::IgnoredAny> = Option::deserialize(d)?;
    Ok(v.is_some())
}

/// The throw of a goal scene (`shot` in scenes.json).
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct Shot {
    /// Shot position, court metres: the take-off, outside the goal area.
    #[serde(default)]
    pub xy: Option<[f64; 2]>,
    #[serde(default)]
    pub source: String,
    /// Attacked goal (±20), 0 unknown.
    #[serde(default)]
    pub goal_x: f64,
    #[serde(default)]
    pub zone: String,
    /// 1–9 like a numeric keypad (7 top left … 3 bottom right, as seen by the shooter), 0 unknown.
    #[serde(default)]
    pub corner: u8,
    /// erfasst (hb shots) | hand (viewer)
    #[serde(default)]
    pub corner_source: String,
    /// Formation of the defence: 6:0, 5:1, 3:2:1.
    #[serde(default)]
    pub defense: String,
    /// Distance of the release point from the goal centre, metres.
    #[serde(default)]
    pub dist_m: f64,
    /// gegenstoss | zweite_welle | durchbruch | leeres_tor, "" a set attack
    #[serde(default)]
    pub shot_type: String,
    /// tor | gehalten | vorbei | geblockt, "" unknown
    #[serde(default)]
    pub result: String,
}

/// Kinds of shot with labels ("" = Positionsangriff).
pub const SHOT_TYPES: [(&str, &str); 5] = [
    ("", "Positionsangriff"),
    ("gegenstoss", "Gegenstoß"),
    ("zweite_welle", "2. Welle"),
    ("durchbruch", "Durchbruch"),
    ("leeres_tor", "leeres Tor"),
];

/// Results of a miss with labels and keys.
pub const MISS_RESULTS: [(&str, &str, char); 3] = [
    ("gehalten", "gehalten", 'H'),
    ("vorbei", "vorbei", 'V'),
    ("geblockt", "geblockt", 'G'),
];

/// Label of a shot result ("Tor", "gehalten" …), "–" unknown.
pub fn shot_result_label(r: &str) -> &'static str {
    match r {
        "tor" => "Tor",
        "gehalten" => "gehalten",
        "vorbei" => "vorbei",
        "geblockt" => "geblockt",
        _ => "–",
    }
}

/// Outcomes of a ball loss (`detail` of a `ballverlust` scene) with labels and keys.
pub const OUTCOMES: [(&str, &str, char); 3] = [
    ("fehlwurf", "Fehlwurf", 'W'),
    ("technischer_fehler", "Technischer Fehler", 'T'),
    ("stuermerfoul", "Stürmerfoul", 'F'),
];

/// Shot zones in display order with labels.
pub const ZONES: [(&str, &str); 10] = [
    ("aussen_links", "Außen links"),
    ("6m_links", "6 m links"),
    ("6m_mitte", "6 m Mitte"),
    ("6m_rechts", "6 m rechts"),
    ("aussen_rechts", "Außen rechts"),
    ("rueckraum_links", "Rückraum links"),
    ("rueckraum_mitte", "Rückraum Mitte"),
    ("rueckraum_rechts", "Rückraum rechts"),
    ("fernwurf", "Fernwurf"),
    ("7m", "7m"),
];

/// Goals and misses of one team for the shot chart. `misses` counts the ball losses tagged
/// as Fehlwurf; corners, zones and defence count goals and, in the `miss_` fields, misses.
#[derive(Debug, Default, PartialEq)]
pub struct ShotChart {
    pub goals: usize,
    pub misses: usize,
    /// Goals per corner 1–9 (index 0 = corner 1).
    pub corners: [usize; 9],
    pub miss_corners: [usize; 9],
    pub no_corner: usize,
    /// Goals whose corner is only suggested (hb corners), not confirmed.
    pub suggested: usize,
    /// Goals per zone in the order of ZONES.
    pub zones: [usize; 10],
    pub miss_zones: [usize; 10],
    pub no_zone: usize,
    /// (goals, misses) per defence formation of the opponent ("" = unknown), sorted.
    pub defense: Vec<(String, usize, usize)>,
    /// Shots with a position, x mirrored so that the attacked goal is at +20.
    pub dots: Vec<Dot>,
    /// All counted shots in time order.
    pub shots: Vec<ShotRow>,
    /// Shots missing a zone or a corner, misses also a result (for „Würfe erfassen“).
    pub incomplete: usize,
}

impl ShotChart {
    /// (goals, shots) per zone in the order of ZONES.
    pub fn zone_values(&self) -> [(usize, usize); 10] {
        std::array::from_fn(|i| (self.zones[i], self.zones[i] + self.miss_zones[i]))
    }
}

/// A shot position in the shot chart: where the shooter took off.
#[derive(Debug, Clone, PartialEq)]
pub struct Dot {
    pub scene: u32,
    pub x: f64,
    pub y: f64,
    pub zone: String,
    pub goal: bool,
}

/// A shot of the chart, with or without position (the list in the detail of a zone).
#[derive(Debug, Clone, PartialEq)]
pub struct ShotRow {
    pub scene: u32,
    pub key: String,
    pub zone: String,
    pub goal: bool,
    pub game_time: String,
    pub start_s: f64,
    pub number: u32,
    pub corner: u8,
    pub result: String,
    pub shot_type: String,
    /// release point, mirrored like Dot (attacked goal at +20)
    pub xy: Option<(f64, f64)>,
}

/// Why the shot chart of `side` is empty, from the files of the run: the first missing link in
/// report → scoreboard → goal search → scenes, so the user is sent to the step that is really
/// missing (and not to commands that would be skipped).
pub fn shots_missing(dir: &Path, scenes: &[Scene], side: &str, player: Option<&(String, u32)>) -> String {
    let has = |f: &str| dir.join(f).exists();
    let modified = |f: &str| std::fs::metadata(dir.join(f)).and_then(|m| m.modified()).ok();
    let goal_scenes: Vec<&Scene> = scenes.iter().filter(|s| s.kind == "tor" && !s.rejected()).collect();
    if goal_scenes.is_empty() {
        let events = std::fs::read_to_string(dir.join("events.csv")).unwrap_or_default();
        if events.trim().lines().count() < 2 {
            return "Kein Spielverlauf (events.csv): ohne Spielbericht weiß die VideoAnalyse nicht, wann Tore fielen. \
                    Spielbericht in der Spieleliste aus TeamWERK übernehmen."
                .into();
        }
        let none = std::fs::read_to_string(dir.join("match.json"))
            .ok()
            .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
            .is_some_and(|v| v["scoreboard"] == "keine");
        if none && !has("goals.json") {
            return "Keine Anzeigetafel in der Halle: die Tore des Spielberichts lassen sich nicht im Video \
                    verorten. Gibt es doch eine, beim Spielfeld vermessen unter „Anzeigetafel“ „vorhanden“ \
                    wählen und die Tafel setzen."
                .into();
        }
        if !has("scoreboard.json") && !has("scoreboard.csv") {
            return "Die Anzeigetafel ist nicht gesetzt, darum fehlen Spielzeit und Tore im Video. In der \
                    Spieleliste „Analyse“ starten: Die VideoAnalyse fragt nach der Tafel (Spielfeld vermessen, \
                    Abschnitt Anzeigetafel), liest sie, sucht die Tore und baut die Torszenen."
                .into();
        }
        if !has("scoreboard.csv") {
            return "Die Anzeigetafel ist gesetzt, aber noch nicht gelesen. In der Spieleliste die Analyse \
                    fortsetzen (Anzeigetafel lesen, Tore finden, Szenen)."
                .into();
        }
        if !has("goals.json") {
            return "Die Tore sind noch nicht gesucht. In der Spieleliste die Analyse fortsetzen \
                    (Tore finden, Szenen)."
                .into();
        }
        if !has("scenes.json") || modified("scenes.json") < modified("goals.json") {
            return "Die Szenen sind älter als die Torsuche. In der Spieleliste die Analyse fortsetzen \
                    (Schritt Szenen)."
                .into();
        }
        return "Die Torsuche hat keine Tore im Video gefunden. Ist die Anzeigetafel richtig gesetzt? \
                (Spielfeld vermessen, Abschnitt Anzeigetafel)"
            .into();
    }
    let team = if side == "heim" { "Heim" } else { "Gast" };
    let mine: Vec<&&Scene> = goal_scenes.iter().filter(|s| s.side == side).collect();
    if mine.is_empty() {
        return format!("Keine Tore von {team} in den Szenen.");
    }
    if let Some((ps, n)) = player
        && !mine.iter().any(|s| s.involves(ps, *n))
    {
        return format!("Keine Tore von #{n} in den Szenen.");
    }
    if mine.iter().all(|s| s.shot.is_none()) {
        return "Die Torszenen haben noch keinen Wurf: Szenen neu berechnen (Analyse fortsetzen oder \
                „Würfe erfassen“)."
            .into();
    }
    String::new()
}

/// What the shot chart shows: only these zones (empty: all) and only throws in the game
/// minutes from_min..=to_min (to_min infinite: to the end).
#[derive(Debug, Clone, PartialEq)]
pub struct ShotFilter {
    pub zones: std::collections::BTreeSet<String>,
    pub from_min: f64,
    pub to_min: f64,
}

impl Default for ShotFilter {
    fn default() -> Self {
        ShotFilter {
            zones: Default::default(),
            from_min: 0.0,
            to_min: f64::INFINITY,
        }
    }
}

impl ShotFilter {
    pub fn time_active(&self) -> bool {
        self.from_min > 0.0 || self.to_min.is_finite()
    }

    pub fn active(&self) -> bool {
        self.time_active() || !self.zones.is_empty()
    }

    /// A scene at `game_time` ("mm:ss") lies in the range; without a game time only while
    /// the whole game is shown.
    pub fn keeps_time(&self, game_time: &str) -> bool {
        if !self.time_active() {
            return true;
        }
        game_minutes(game_time).is_some_and(|m| m >= self.from_min && m <= self.to_min)
    }

    pub fn keeps_zone(&self, zone: &str) -> bool {
        self.zones.is_empty() || self.zones.contains(zone)
    }
}

/// "mm:ss" as minutes.
pub fn game_minutes(game_time: &str) -> Option<f64> {
    let (m, s) = game_time.trim().split_once(':')?;
    Some(m.parse::<f64>().ok()? + s.parse::<f64>().ok()? / 60.0)
}

/// Length of a half in minutes: `half_minutes` of match.json, else from the latest game time
/// of the scenes (half of it, a minute of slack for late report times, rounded up to five;
/// 20 to 30).
pub fn half_minutes(dir: &Path, scenes: &[Scene]) -> f64 {
    let from_match = std::fs::read_to_string(dir.join("match.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v["half_minutes"].as_f64())
        .filter(|m| *m > 0.0);
    if let Some(m) = from_match {
        return m;
    }
    let last = scenes
        .iter()
        .filter_map(|s| game_minutes(&s.game_time))
        .fold(0.0, f64::max);
    (((last / 2.0 - 1.0) / 5.0).ceil() * 5.0).clamp(20.0, 30.0)
}

/// Shot chart of `side`, optionally only goals of `player` and only what `filter` keeps;
/// rejected scenes do not count.
pub fn shot_chart(scenes: &[Scene], side: &str, player: Option<&(String, u32)>, filter: &ShotFilter) -> ShotChart {
    let mut c = ShotChart::default();
    let mut def: std::collections::BTreeMap<String, (usize, usize)> = Default::default();
    for s in scenes
        .iter()
        .filter(|s| (s.kind == "tor" || s.is_miss()) && s.side == side && !s.rejected())
    {
        if player.is_some_and(|(ps, n)| !s.involves(ps, *n)) {
            continue;
        }
        let Some(sh) = &s.shot else { continue };
        // an own goal counts only with its shooter set by hand: else it may double a report goal
        if s.own() && s.kind == "tor" && sh.source != "hand" {
            continue;
        }
        if !filter.keeps_time(&s.game_time) || !filter.keeps_zone(&sh.zone) {
            continue;
        }
        let goal = s.kind == "tor";
        if goal {
            c.goals += 1;
        } else {
            c.misses += 1;
        }
        let (corners, zones) = if goal {
            (&mut c.corners, &mut c.zones)
        } else {
            (&mut c.miss_corners, &mut c.miss_zones)
        };
        if goal && (1..=9).contains(&sh.corner) && sh.corner_source == "vorschlag" {
            c.suggested += 1;
        }
        match sh.corner {
            1..=9 => corners[sh.corner as usize - 1] += 1,
            _ if goal => c.no_corner += 1,
            _ => {}
        }
        match ZONES.iter().position(|(z, _)| *z == sh.zone) {
            Some(i) => zones[i] += 1,
            None => c.no_zone += 1,
        }
        let d = def.entry(sh.defense.clone()).or_default();
        if goal {
            d.0 += 1;
        } else {
            d.1 += 1;
        }
        if shot_incomplete(s) {
            c.incomplete += 1;
        }
        let mirrored = sh.xy.map(|[x, y]| if sh.goal_x < 0.0 { (-x, -y) } else { (x, y) });
        c.shots.push(ShotRow {
            scene: s.id,
            key: s.key.clone(),
            zone: sh.zone.clone(),
            goal,
            game_time: s.game_time.clone(),
            start_s: s.start_s,
            number: s.players.first().map_or(0, |p| p.number),
            corner: sh.corner,
            result: if goal { "tor".into() } else { sh.result.clone() },
            shot_type: sh.shot_type.clone(),
            xy: mirrored,
        });
        if let Some([x, y]) = sh.xy {
            // Mirror so that the attacked goal is on the right: the shooter's left stays on
            // top of the chart (+y when attacking +x).
            let (x, y) = if sh.goal_x < 0.0 { (-x, -y) } else { (x, y) };
            c.dots.push(Dot {
                scene: s.id,
                x,
                y,
                zone: sh.zone.clone(),
                goal,
            });
        }
    }
    c.defense = def.into_iter().map(|(f, (g, m))| (f, g, m)).collect();
    c
}

/// Whether a goal or miss lacks its zone or corner, a miss also its result.
pub fn shot_incomplete(s: &Scene) -> bool {
    let Some(sh) = &s.shot else { return true };
    sh.zone.is_empty() || !(1..=9).contains(&sh.corner) || (s.is_miss() && sh.result.is_empty())
}

/// Corner label: "oben links" … for 1–9.
pub fn corner_label(c: u8) -> &'static str {
    match c {
        7 => "oben links",
        8 => "oben Mitte",
        9 => "oben rechts",
        4 => "Mitte links",
        5 => "Mitte",
        6 => "Mitte rechts",
        1 => "unten links",
        2 => "unten Mitte",
        3 => "unten rechts",
        _ => "ohne Ecke",
    }
}

/// Below this confidence `hb scenes` marks a scene for review.
pub const REVIEW_BELOW: f64 = 0.75;
pub const CONFIRMED: &str = "bestaetigt";
pub const REJECTED: &str = "verworfen";

impl Scene {
    pub fn rejected(&self) -> bool {
        self.review == REJECTED
    }

    /// A ball loss tagged as Fehlwurf.
    pub fn is_miss(&self) -> bool {
        self.kind == "ballverlust" && self.detail == "fehlwurf"
    }

    /// Tagged in the viewer (key hand:<n>).
    pub fn own(&self) -> bool {
        self.sources.iter().any(|s| s == "hand")
    }

    /// From the match report (its statistics follow the report, whatever the scene says).
    pub fn reported(&self) -> bool {
        self.sources.iter().any(|s| s == "bericht")
    }

    /// Title with the coach's note: "Szene · Abwehr zu passiv".
    pub fn label(&self) -> String {
        if self.comment.is_empty() {
            self.title.clone()
        } else {
            format!("{} · {}", self.title, self.comment)
        }
    }
}

#[derive(Debug, Deserialize)]
struct ScenesFile {
    scenes: Vec<Scene>,
}

/// Scene kinds in display order with their labels (plural for the filter chips).
pub const KINDS: [(&str, &str); 11] = [
    ("angriff", "Angriffe"),
    ("tor", "Tore"),
    ("ballverlust", "Ballverluste"),
    ("7m", "7m"),
    ("strafe", "Strafen"),
    ("ueberzahl", "Überzahl"),
    ("auszeit", "Auszeiten"),
    ("kreuzen", "Kreuzen"),
    ("eins_gegen_eins", "1:1"),
    ("rueckzug", "Rückzug"),
    ("szene", "Szenen"),
];

/// Short label of a kind for the list ("Tor", "2 min" …).
pub fn kind_short(kind: &str) -> &str {
    match kind {
        "angriff" => "Angriff",
        "tor" => "Tor",
        "7m" => "7m",
        "strafe" => "Strafe",
        "ueberzahl" => "Überz.",
        "auszeit" => "Auszeit",
        "kreuzen" => "Kreuzen",
        "eins_gegen_eins" => "1:1",
        "rueckzug" => "Rückzug",
        "ballverlust" => "Ballverl.",
        "szene" => "Szene",
        k => k,
    }
}

/// Error for the user (printed without details).
#[derive(Debug)]
pub struct LoadError(pub String);

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for LoadError {}

/// A loaded run.
#[derive(Debug, Clone)]
pub struct Run {
    pub dir: PathBuf,
    pub video: VideoInfo,
    /// End of the analysed range (fallback for the length without a frame count).
    pub end_s: f64,
    /// `None` when `scenes.json` is missing (the viewer then points to `hb scenes`).
    pub scenes: Option<Vec<Scene>>,
    /// `None` when `phases.json` is missing (no band, nothing to skip).
    pub phases: Option<Phases>,
    /// Running figures per (side, number) from `stats/players.csv`.
    pub player_stats: std::collections::HashMap<(String, u32), PlayerStats>,
    /// Start times of the video parts after the first (change video-parts); empty for a
    /// single video.
    pub part_starts: Vec<f64>,
}

/// Running figures of one player (summed over track pieces).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlayerStats {
    pub distance_m: f64,
    pub sprints: u32,
    pub max_speed_ms: f64,
}

/// Reads `stats/players.csv` (written by `hb stats`); rows of the same number are summed.
pub fn parse_player_stats(text: &str) -> std::collections::HashMap<(String, u32), PlayerStats> {
    let mut out: std::collections::HashMap<(String, u32), PlayerStats> = std::collections::HashMap::new();
    let mut lines = text.lines();
    let head: Vec<&str> = lines.next().unwrap_or("").split(',').collect();
    let col = |n: &str| head.iter().position(|h| *h == n);
    let (Some(team), Some(num), Some(dist), Some(sp), Some(max)) = (
        col("team"),
        col("number"),
        col("distance_m"),
        col("sprints"),
        col("max_speed_ms"),
    ) else {
        return out;
    };
    for l in lines {
        let f: Vec<&str> = l.split(',').collect();
        let Some(Ok(n)) = f.get(num).map(|v| v.parse::<u32>()) else {
            continue;
        };
        let e = out.entry((f.get(team).unwrap_or(&"").to_string(), n)).or_default();
        e.distance_m += f.get(dist).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
        e.sprints += f.get(sp).and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
        e.max_speed_ms = e
            .max_speed_ms
            .max(f.get(max).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0));
    }
    out
}

impl Scene {
    /// Whether the scene names player `number` of `side` (power plays name nobody).
    pub fn involves(&self, side: &str, number: u32) -> bool {
        self.kind != "ueberzahl" && self.side == side && self.players.iter().any(|p| p.number == number)
    }
}

/// An attack or a pause from `phases.json` (written by `hb phases`).
#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Span {
    #[serde(default)]
    pub side: String,
    pub start_s: f64,
    pub end_s: f64,
}

/// Content of `phases.json` used by the viewer.
#[derive(Debug, Clone, Deserialize)]
pub struct Phases {
    pub gross_s: f64,
    pub net_s: f64,
    pub attacks: Vec<Span>,
    pub pauses: Vec<Span>,
}

impl Phases {
    /// The pause containing `t`, if any.
    pub fn pause_at(&self, t: f64) -> Option<&Span> {
        // part boundaries have no length and never match
        self.pauses.iter().find(|p| p.start_s <= t && t < p.end_s)
    }
}

impl Run {
    /// Loads `run.json` and, if present, `scenes.json`; `video` overrides the video path.
    pub fn load(dir: &Path, video: Option<PathBuf>) -> Result<Run, LoadError> {
        let rp = dir.join("run.json");
        let text = std::fs::read_to_string(&rp)
            .map_err(|_| LoadError(format!("Kein Run-Verzeichnis (run.json fehlt): {}", dir.display())))?;
        let rf: RunFile = serde_json::from_str(&text).map_err(|e| LoadError(format!("{}: {e}", rp.display())))?;
        if rf.format_version != 1 {
            return Err(LoadError(format!(
                "Unbekannte Formatversion {} in {}",
                rf.format_version,
                rp.display()
            )));
        }
        let mut v = rf.video;
        let parts = hb_rundir::is_parts(&v.path.to_string_lossy());
        if let Some(p) = video {
            if parts {
                return Err(LoadError(
                    "--video gilt nur für Spiele aus einem Video; dieses besteht aus mehreren Teilen".into(),
                ));
            }
            v.path = p;
        }
        if !v.path.is_file() {
            return Err(LoadError(format!(
                "Originalvideo nicht gefunden: {} (anderen Ort mit --video angeben)",
                v.path.display()
            )));
        }
        if let Some(part) = hb_rundir::missing_part(&v.path.to_string_lossy()) {
            return Err(LoadError(format!("Video fehlt: {part}")));
        }
        let part_starts = if parts {
            hb_rundir::Parts::load(&v.path)
                .map_err(|e| LoadError(format!("{}: {e:#}", v.path.display())))?
                .boundary_times()
        } else {
            Vec::new()
        };
        let full = if v.fps > 0.0 { v.frame_count as f64 / v.fps } else { 0.0 };
        let end_s = rf.end_s.unwrap_or(full).min(if full > 0.0 { full } else { f64::MAX });
        let sp = dir.join("scenes.json");
        let scenes = match std::fs::read_to_string(&sp) {
            Ok(t) => {
                let sf: ScenesFile =
                    serde_json::from_str(&t).map_err(|e| LoadError(format!("{}: {e}", sp.display())))?;
                let mut s = sf.scenes;
                s.sort_by(|a, b| a.start_s.total_cmp(&b.start_s));
                Some(s)
            }
            Err(_) => None,
        };
        let pp = dir.join("phases.json");
        let phases = match std::fs::read_to_string(&pp) {
            Ok(t) => Some(serde_json::from_str(&t).map_err(|e| LoadError(format!("{}: {e}", pp.display())))?),
            Err(_) => None,
        };
        let player_stats = std::fs::read_to_string(dir.join("stats").join("players.csv"))
            .map(|t| parse_player_stats(&t))
            .unwrap_or_default();
        Ok(Run {
            dir: dir.to_path_buf(),
            video: v,
            end_s,
            scenes,
            phases,
            player_stats,
            part_starts,
        })
    }

    /// Length of the whole video in seconds.
    pub fn duration(&self) -> f64 {
        if self.video.fps > 0.0 {
            self.video.frame_count as f64 / self.video.fps
        } else {
            self.end_s
        }
    }

    /// Output frame rate of the decoder (nominal rate, else the average).
    pub fn fps(&self) -> f64 {
        if self.video.fps_nominal > 0.0 {
            self.video.fps_nominal
        } else {
            self.video.fps.max(1.0)
        }
    }
}

/// Which kinds are shown; all on by default.
#[derive(Debug, Clone)]
pub struct Filter {
    /// Only scenes of this player (side, number).
    pub player: Option<(String, u32)>,
    /// Matrix cell (side, row, column): only the attacks of this cell.
    pub cell: Option<(String, usize, usize)>,
    pub on: Vec<String>,
    /// Only scenes still to be reviewed.
    pub review_only: bool,
    /// Only these scenes (keys), chosen in the report: (label of the chip, keys).
    pub only: Option<(String, Vec<String>)>,
}

impl Default for Filter {
    fn default() -> Self {
        Filter {
            player: None,
            cell: None,
            // Attacks are many (about 20 per 10 min): off in the list, shown as a band.
            on: KINDS
                .iter()
                .filter(|(k, _)| *k != "angriff")
                .map(|(k, _)| k.to_string())
                .collect(),
            review_only: false,
            only: None,
        }
    }
}

impl Filter {
    pub fn shows(&self, s: &Scene) -> bool {
        if self.review_only && !s.needs_review {
            return false;
        }
        if let Some((side, n)) = &self.player
            && !s.involves(side, *n)
        {
            return false;
        }
        if let Some((side, r, c)) = &self.cell {
            return in_cell(s, side, *r, *c);
        }
        if let Some((_, keys)) = &self.only {
            return keys.contains(&s.key);
        }
        self.on.contains(&s.kind) || !KINDS.iter().any(|(k, _)| *k == s.kind)
    }

    pub fn toggle(&mut self, kind: &str) {
        if let Some(i) = self.on.iter().position(|k| k == kind) {
            self.on.remove(i);
        } else {
            self.on.push(kind.to_string());
        }
    }

    pub fn is_on(&self, kind: &str) -> bool {
        self.on.iter().any(|k| k == kind)
    }
}

/// Number of scenes per kind.
pub fn count(scenes: &[Scene], kind: &str) -> usize {
    scenes.iter().filter(|s| s.kind == kind).count()
}

/// The scene the playhead is in (latest start among overlapping ones).
pub fn current<'a>(scenes: &'a [Scene], f: &Filter, t: f64) -> Option<&'a Scene> {
    scenes
        .iter()
        .filter(|s| f.shows(s) && s.start_s <= t && t <= s.end_s)
        .max_by(|a, b| a.start_s.total_cmp(&b.start_s))
}

/// Next scene: the first shown one starting more than 0.5 s after `t`.
pub fn next<'a>(scenes: &'a [Scene], f: &Filter, t: f64) -> Option<&'a Scene> {
    scenes
        .iter()
        .filter(|s| f.shows(s) && s.start_s > t + 0.5)
        .min_by(|a, b| a.start_s.total_cmp(&b.start_s))
}

/// The next (or previous) of `starts` from `t`: next starts more than 0.5 s after `t`,
/// previous more than 1 s before it, so pressing J right after a jump goes one further back.
pub fn step_from(starts: &[f64], t: f64, forward: bool) -> Option<f64> {
    let it = starts.iter().copied();
    if forward {
        it.filter(|&s| s > t + 0.5).min_by(f64::total_cmp)
    } else {
        it.filter(|&s| s < t - 1.0).max_by(f64::total_cmp)
    }
}

/// Results of an attack in the list: its own result, else the kind of the ball loss in it.
pub const RESULTS: [(&str, &str); 8] = [
    ("tor", "Tor"),
    ("7m", "7m"),
    ("strafe", "2 min"),
    ("fehlwurf", "Fehlwurf"),
    ("technischer_fehler", "Techn. Fehler"),
    ("stuermerfoul", "Stürmerfoul"),
    ("ballverlust", "Ballverlust"),
    ("ohne_tor", "ohne Tor"),
];

pub fn result_label(r: &str) -> &'static str {
    RESULTS.iter().find(|(k, _)| *k == r).map_or("ohne Tor", |(_, l)| l)
}

/// Whether scene `s` (not an attack) belongs to attack `a`: its moment lies in the attack
/// (up to 1 s after its end), and it is of the attacking team (a retreat: of the defending
/// one). Penalties, time-outs and power plays stand on their own.
fn within(a: &Scene, s: &Scene) -> bool {
    let team = match s.kind.as_str() {
        "strafe" | "auszeit" | "ueberzahl" => false,
        "rueckzug" => s.side != a.side,
        _ => s.side.is_empty() || s.side == a.side,
    };
    team && s.anchor_s >= a.start_s - 0.01 && s.anchor_s <= a.end_s + 1.0
}

/// Result of attack `a`: tor, 7m, strafe from the attack, else the marked kind of a ball
/// loss of the same team in it, "ballverlust" for one not marked, else ohne_tor.
pub fn attack_result(a: &Scene, scenes: &[Scene]) -> &'static str {
    if let Some((k, _)) = RESULTS[..3].iter().find(|(k, _)| *k == a.detail) {
        return k;
    }
    let losses: Vec<&Scene> = scenes
        .iter()
        .filter(|s| s.kind == "ballverlust" && !s.rejected() && within(a, s))
        .collect();
    losses
        .iter()
        .find_map(|s| RESULTS[3..6].iter().find(|(k, _)| *k == s.detail).map(|(k, _)| *k))
        .unwrap_or(if losses.is_empty() { "ohne_tor" } else { "ballverlust" })
}

/// One row of the list by attacks: an attack with its result and the scenes in it, or a
/// scene outside every attack (`result` None).
#[derive(Debug)]
pub struct PossRow<'a> {
    pub head: &'a Scene,
    pub result: Option<&'static str>,
    pub children: Vec<&'a Scene>,
}

/// Team and result chosen for the list by attacks.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PossFilter {
    pub side: Option<String>,
    pub result: Option<String>,
}

/// The list by attacks in time order. An attack is shown when it matches team and result
/// and (with a player, review or report filter) when it or a scene in it does; scenes in it
/// follow `f`. A scene outside every attack is shown when `f` shows it and no result is
/// chosen.
pub fn possessions<'a>(scenes: &'a [Scene], f: &Filter, pf: &PossFilter) -> Vec<PossRow<'a>> {
    let mut attacks: Vec<&Scene> = scenes.iter().filter(|s| s.kind == "angriff").collect();
    attacks.sort_by(|a, b| a.start_s.total_cmp(&b.start_s));
    let mut kids: Vec<Vec<&Scene>> = vec![vec![]; attacks.len()];
    let mut singles = vec![];
    for s in scenes.iter().filter(|s| s.kind != "angriff") {
        // the latest attack that holds the moment
        match attacks.iter().rposition(|a| within(a, s)) {
            Some(i) => kids[i].push(s),
            None => singles.push(s),
        }
    }
    // narrowing filters: an attack counts when it or a scene in it passes them
    let narrowing = f.player.is_some() || f.review_only || f.only.is_some() || f.cell.is_some();
    let mut rows = vec![];
    for (a, mut ch) in attacks.into_iter().zip(kids) {
        ch.sort_by(|x, y| x.start_s.total_cmp(&y.start_s));
        let result = attack_result(a, scenes);
        if pf.side.as_ref().is_some_and(|sd| *sd != a.side) || pf.result.as_ref().is_some_and(|r| r != result) {
            continue;
        }
        let shown: Vec<&Scene> = ch.into_iter().filter(|s| f.shows(s)).collect();
        if narrowing && !f.shows(a) && shown.is_empty() {
            continue;
        }
        rows.push(PossRow {
            head: a,
            result: Some(result),
            children: shown,
        });
    }
    if pf.result.is_none() {
        for s in singles {
            if f.shows(s) && pf.side.as_ref().is_none_or(|sd| s.side.is_empty() || *sd == s.side) {
                rows.push(PossRow {
                    head: s,
                    result: None,
                    children: vec![],
                });
            }
        }
    }
    rows.sort_by(|a, b| a.head.start_s.total_cmp(&b.head.start_s));
    rows
}

/// Rows of the matrix: attack type, number situation before type.
pub const MATRIX_ROWS: [(&str, &str); 5] = [
    ("positionsangriff", "Positionsangriff"),
    ("konter", "Konter"),
    ("zweite_welle", "2. Welle"),
    ("ueberzahl", "Überzahl"),
    ("unterzahl", "Unterzahl"),
];

/// Columns of the matrix: result of the attack (`detail`).
pub const MATRIX_COLS: [(&str, &str); 4] = [
    ("tor", "Tor"),
    ("7m", "7m"),
    ("strafe", "2 min"),
    ("ohne_tor", "ohne Tor"),
];

/// Matrix row of an attack: power play / short-handed first, else its type.
pub fn matrix_row(s: &Scene) -> Option<usize> {
    for (i, (k, _)) in MATRIX_ROWS.iter().enumerate().skip(3) {
        if s.categories.iter().any(|c| c == k) {
            return Some(i);
        }
    }
    let t = s.categories.first()?;
    MATRIX_ROWS.iter().take(3).position(|(k, _)| k == t)
}

pub fn matrix_col(s: &Scene) -> Option<usize> {
    MATRIX_COLS.iter().position(|(k, _)| *k == s.detail)
}

/// Whether `s` is a counted (not rejected) attack of `side` in cell (row, col).
pub fn in_cell(s: &Scene, side: &str, row: usize, col: usize) -> bool {
    s.kind == "angriff" && !s.rejected() && s.side == side && matrix_row(s) == Some(row) && matrix_col(s) == Some(col)
}

/// Number of scenes still to be reviewed.
pub fn open_reviews(scenes: &[Scene]) -> usize {
    scenes.iter().filter(|s| s.needs_review).count()
}

/// Next scene to review after `t`, wrapping around to the first one.
pub fn next_review(scenes: &[Scene], t: f64) -> Option<&Scene> {
    let mut open = scenes.iter().filter(|s| s.needs_review);
    scenes
        .iter()
        .filter(|s| s.needs_review)
        .find(|s| s.start_s > t + 0.5)
        .or_else(|| open.next())
}

/// Formats seconds as m:ss.s (video time).
pub fn fmt_time(t: f64) -> String {
    let d = (t.max(0.0) * 10.0).round() as u64; // tenths
    format!("{}:{:02}.{}", d / 600, d % 600 / 10, d % 10)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sc(id: u32, kind: &str, start: f64, end: f64) -> Scene {
        Scene {
            id,
            kind: kind.into(),
            side: "heim".into(),
            start_s: start,
            end_s: end,
            anchor_s: start,
            game_time: String::new(),
            title: format!("{kind} {id}"),
            players: vec![],
            confidence: 0.95,
            needs_review: false,
            note: String::new(),
            key: format!("{kind}:{id}"),
            review: String::new(),
            detail: String::new(),
            categories: vec![],
            shot: None,
            comment: String::new(),
            sources: vec![],
            edited: false,
        }
    }

    #[test]
    fn possessions_group_scenes_into_attacks() {
        let mut a1 = sc(1, "angriff", 100.0, 130.0);
        a1.detail = "ohne_tor".into();
        let mut a2 = sc(2, "angriff", 140.0, 160.0);
        (a2.side, a2.detail) = ("gast".into(), "tor".into());
        let k = sc(3, "kreuzen", 110.0, 118.0);
        let mut bv = sc(4, "ballverlust", 120.0, 131.0);
        (bv.anchor_s, bv.detail) = (129.0, "technischer_fehler".into());
        let st = sc(5, "strafe", 134.0, 138.0);
        let mut tor = sc(6, "tor", 150.0, 161.0);
        (tor.side, tor.anchor_s) = ("gast".into(), 160.5);
        let all = vec![a1, a2, k, bv, st, tor];
        let f = Filter::default();
        let rows = possessions(&all, &f, &PossFilter::default());
        let heads: Vec<(u32, Option<&str>)> = rows.iter().map(|r| (r.head.id, r.result)).collect();
        assert_eq!(
            heads,
            vec![(1, Some("technischer_fehler")), (5, None), (2, Some("tor"))]
        );
        assert_eq!(rows[0].children.iter().map(|s| s.id).collect::<Vec<_>>(), vec![3, 4]);
        assert_eq!(rows[2].children.iter().map(|s| s.id).collect::<Vec<_>>(), vec![6]);
        // team and result
        let pf = PossFilter {
            side: Some("heim".into()),
            result: Some("technischer_fehler".into()),
        };
        let rows = possessions(&all, &f, &pf);
        assert_eq!(rows.iter().map(|r| r.head.id).collect::<Vec<_>>(), vec![1]);
        // a player: only attacks with a scene of him
        let f = Filter {
            player: Some(("gast".into(), 7)),
            ..Filter::default()
        };
        assert!(possessions(&all, &f, &PossFilter::default()).is_empty());
    }

    fn scenes() -> Vec<Scene> {
        vec![
            sc(1, "tor", 27.0, 38.0),
            sc(2, "strafe", 92.0, 105.0),
            sc(3, "ueberzahl", 102.0, 222.0),
            sc(4, "tor", 179.0, 190.0),
        ]
    }

    #[test]
    fn navigation() {
        let s = scenes();
        let f = Filter::default();
        assert_eq!(next(&s, &f, 100.0).map(|s| s.id), Some(3));
        assert_eq!(next(&s, &f, 102.2).map(|s| s.id), Some(4)); // 0.5 s after the start: already in it
        let starts: Vec<f64> = s.iter().filter(|x| f.shows(x)).map(|x| x.start_s).collect();
        assert_eq!(step_from(&starts, 179.0, false), Some(102.0));
        assert_eq!(step_from(&starts, 179.5, false), Some(102.0)); // just jumped there: one further back
        assert_eq!(step_from(&starts, 27.0, false), None);
        assert_eq!(step_from(&starts, 27.0, true), Some(92.0));
        assert_eq!(current(&s, &f, 103.0).map(|s| s.id), Some(3)); // overlap: latest start
        assert_eq!(current(&s, &f, 50.0), None);
    }

    #[test]
    fn filter() {
        let s = scenes();
        let mut f = Filter {
            player: None,
            cell: None,
            on: vec!["strafe".into()],
            review_only: false,
            only: None,
        };
        assert_eq!(next(&s, &f, 0.0).map(|s| s.id), Some(2));
        assert_eq!(next(&s, &f, 92.0), None);
        assert_eq!(current(&s, &f, 103.0).map(|s| s.id), Some(2));
        f.toggle("tor");
        assert!(f.is_on("tor") && f.is_on("strafe"));
        f.toggle("strafe");
        assert!(!f.is_on("strafe"));
        assert_eq!(count(&s, "tor"), 2);
    }

    #[test]
    fn review_toggle_and_navigation() {
        let mut s = scenes();
        s[1].needs_review = true;
        s[1].confidence = 0.6;
        s[3].needs_review = true;
        s[3].confidence = 0.4;
        assert_eq!(open_reviews(&s), 2);
        assert_eq!(next_review(&s, 0.0).map(|s| s.id), Some(2));
        (s[1].review, s[1].needs_review) = (CONFIRMED.into(), false);
        assert_eq!(next_review(&s, 0.0).map(|s| s.id), Some(4));
        assert_eq!(next_review(&s, 200.0).map(|s| s.id), Some(4)); // wraps around
        let f = Filter {
            review_only: true,
            ..Filter::default()
        };
        assert_eq!(next(&s, &f, 0.0).map(|s| s.id), Some(4));
        s[0].review = REJECTED.into();
        assert!(s[0].rejected());
    }

    #[test]
    fn phases_and_default_filter() {
        let p: Phases = serde_json::from_str(
            r#"{"format_version":1,"gross_s":300,"net_s":287.4,"attacks":[{"seq":1,"side":"heim","start_s":14,"end_s":37.2,"confidence":0.9}],"pauses":[{"start_s":0,"end_s":12.6,"source":"anpfiff"}]}"#,
        )
        .unwrap();
        assert_eq!(p.pause_at(5.0).map(|p| p.end_s), Some(12.6));
        assert!(p.pause_at(12.6).is_none());
        assert_eq!(p.attacks[0].side, "heim");
        let f = Filter::default();
        let mut a = scenes()[0].clone();
        a.kind = "angriff".into();
        assert!(!f.shows(&a) && f.shows(&scenes()[0]));
    }

    #[test]
    fn matrix_and_cell_filter() {
        let att = |id: u32, side: &str, detail: &str, cats: &[&str], dur: f64| Scene {
            side: side.into(),
            detail: detail.into(),
            categories: cats.iter().map(|c| c.to_string()).collect(),
            end_s: dur,
            start_s: 0.0,
            ..sc(id, "angriff", 0.0, dur)
        };
        let mut s = vec![
            att(1, "heim", "tor", &["positionsangriff"], 20.0),
            att(2, "heim", "tor", &["positionsangriff"], 40.0),
            att(3, "heim", "ohne_tor", &["konter", "ueberzahl"], 6.0),
            att(4, "gast", "tor", &["konter"], 6.0),
            att(5, "heim", "tor", &["konter"], 6.0),
        ];
        s[4].review = REJECTED.into();
        // the funnel of the report counts like the matrix did
        let fun = |r| crate::analysis::funnel(&s, "heim", r);
        assert_eq!(fun(0).goals.len(), 2);
        assert_eq!(fun(3).attacks.len(), 1); // power play before type
        assert!(fun(1).attacks.is_empty()); // rejected does not count
        let f = Filter {
            cell: Some(("heim".into(), 0, 0)),
            ..Filter::default()
        };
        assert_eq!(
            s.iter().filter(|x| f.shows(x)).map(|x| x.id).collect::<Vec<_>>(),
            vec![1, 2]
        );
        assert_eq!(next(&s, &f, 0.0).map(|x| x.id), None); // all start at 0: nothing after
    }

    #[test]
    fn player_filter_and_stats() {
        let mut s = scenes();
        s[0].players = vec![Player {
            number: 8,
            role: "schuetze".into(),
        }];
        s[3].players = vec![Player {
            number: 8,
            role: "schuetze".into(),
        }];
        s[3].side = "gast".into();
        let f = Filter {
            player: Some(("heim".into(), 8)),
            ..Filter::default()
        };
        assert_eq!(
            s.iter().filter(|x| f.shows(x)).map(|x| x.id).collect::<Vec<_>>(),
            vec![1]
        );
        assert_eq!(next(&s, &f, 0.0).map(|x| x.id), Some(1));
        let st = parse_player_stats(
            "team,number,track,role,measured_s,distance_m,mean_speed_ms,max_speed_ms,walk_s,trot_s,run_s,sprint_s,sprints\n\
             heim,8,3,heim,100,400.5,1.8,7.5,0,0,0,0,2\n\
             heim,8,9,heim,50,100,1.8,8.1,0,0,0,0,1\n\
             gast,,10,gast,217,391,1.8,9.4,0,0,0,0,1\n",
        );
        assert_eq!(st.len(), 1);
        assert_eq!(
            st[&("heim".to_string(), 8)],
            PlayerStats {
                distance_m: 500.5,
                sprints: 3,
                max_speed_ms: 8.1
            }
        );
    }

    #[test]
    fn shot_chart_and_corner() {
        let mut s = scenes();
        let shot = |xy: Option<[f64; 2]>, gx: f64, zone: &str, corner: u8, def: &str| {
            Some(Shot {
                xy,
                goal_x: gx,
                zone: zone.into(),
                corner,
                defense: def.into(),
                ..Shot::default()
            })
        };
        s[0].shot = shot(Some([12.7, 1.7]), 20.0, "rueckraum_mitte", 7, "5:1");
        s[0].players = vec![Player {
            number: 8,
            role: "schuetze".into(),
        }];
        s[1].shot = shot(Some([-18.0, -7.0]), -20.0, "aussen_links", 0, "");
        s[1].side = "heim".into();
        s[1].kind = "tor".into();
        let c = shot_chart(&s, "heim", None, &ShotFilter::default());
        assert_eq!(c.goals, 2);
        assert_eq!(c.corners[6], 1);
        assert_eq!(c.no_corner, 1);
        assert_eq!(c.suggested, 0);
        s[0].shot.as_mut().unwrap().corner_source = "vorschlag".into();
        let c = shot_chart(&s, "heim", None, &ShotFilter::default());
        assert_eq!((c.corners[6], c.suggested), (1, 1));
        assert_eq!(c.zones[0], 1); // aussen_links
        assert_eq!(c.zones[6], 1); // rueckraum_mitte
        assert_eq!((c.shots.len(), c.shots[0].number), (2, 8));
        assert_eq!(c.defense, vec![("".to_string(), 1, 0), ("5:1".to_string(), 1, 0)]);
        // mirrored: attacking -x, the shot from (-18, -7) shows at (18, 7)
        assert_eq!(
            c.dots[1],
            Dot {
                scene: s[1].id,
                x: 18.0,
                y: 7.0,
                zone: "aussen_links".into(),
                goal: true
            }
        );
        let only8 = shot_chart(&s, "heim", Some(&("heim".into(), 8)), &ShotFilter::default());
        assert_eq!(only8.goals, 1);
        s[0].review = REJECTED.into();
        assert_eq!(shot_chart(&s, "heim", None, &ShotFilter::default()).goals, 1);
    }

    #[test]
    fn shot_chart_filtered_by_zone_and_time() {
        let mut s = scenes();
        for (i, (zone, gt)) in [("rueckraum_mitte", "03:10"), ("aussen_links", "31:40")]
            .iter()
            .enumerate()
        {
            s[i].kind = "tor".into();
            s[i].side = "heim".into();
            s[i].game_time = gt.to_string();
            s[i].shot = Some(Shot {
                xy: Some([12.0, 0.0]),
                goal_x: 20.0,
                zone: zone.to_string(),
                ..Shot::default()
            });
        }
        let all = shot_chart(&s, "heim", None, &ShotFilter::default());
        assert_eq!(all.goals, 2);
        let mut f = ShotFilter::default();
        f.zones.insert("aussen_links".into());
        let c = shot_chart(&s, "heim", None, &f);
        assert_eq!((c.goals, c.dots.len(), c.zones[0]), (1, 1, 1));
        let first = ShotFilter {
            to_min: 25.0,
            ..ShotFilter::default()
        };
        assert_eq!(shot_chart(&s, "heim", None, &first).goals, 1);
        let late = ShotFilter {
            from_min: 31.5,
            ..ShotFilter::default()
        };
        assert_eq!(shot_chart(&s, "heim", None, &late).goals, 1);
        assert!(first.active() && !ShotFilter::default().active());
        assert_eq!(game_minutes("31:30"), Some(31.5));
        let dir = std::env::temp_dir().join("spielwerk-no-such-run");
        assert_eq!(half_minutes(&dir, &s), 20.0);
        s[1].game_time = "50:07".into();
        assert_eq!(half_minutes(&dir, &s), 25.0);
    }

    #[test]
    fn miss_in_shot_chart() {
        let mut s = scenes();
        s[2].kind = "ballverlust".into();
        s[2].side = "heim".into();
        s[2].shot = Some(Shot {
            goal_x: 20.0,
            defense: "6:0".into(),
            ..Shot::default()
        });
        assert_eq!(shot_chart(&s, "heim", None, &ShotFilter::default()).misses, 0); // no outcome yet
        // a miss of #21 from (11, 5) as `hb scenes` / the store set it
        s[2].detail = "fehlwurf".into();
        s[2].players = vec![Player {
            number: 21,
            role: "werfer".into(),
        }];
        let sh = s[2].shot.as_mut().unwrap();
        (sh.xy, sh.zone, sh.source, sh.corner) = (Some([11.0, 5.0]), "rueckraum_links".into(), "hand".into(), 9);
        let c = shot_chart(&s, "heim", None, &ShotFilter::default());
        assert_eq!((c.misses, c.miss_corners[8], c.miss_zones[5]), (1, 1, 1));
        assert!(c.dots.iter().any(|d| !d.goal && d.scene == s[2].id));
        assert!(c.defense.contains(&("6:0".to_string(), 0, 1)));
        s[2].detail = "technischer_fehler".into();
        assert_eq!(shot_chart(&s, "heim", None, &ShotFilter::default()).misses, 0);
    }

    #[test]
    fn time_format() {
        assert_eq!(fmt_time(182.64), "3:02.6");
        assert_eq!(fmt_time(59.96), "1:00.0");
        assert_eq!(fmt_time(5.0), "0:05.0");
    }

    #[test]
    fn shots_missing_names_the_first_gap() {
        let dir = std::env::temp_dir().join(format!("spielwerk-shots-missing-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let why = |scenes: &[Scene]| shots_missing(&dir, scenes, "heim", None);
        assert!(why(&[]).starts_with("Kein Spielverlauf"), "{}", why(&[]));
        std::fs::write(dir.join("events.csv"), "seq,kind\n1,tor\n").unwrap();
        assert!(
            why(&[]).starts_with("Die Anzeigetafel ist nicht gesetzt"),
            "{}",
            why(&[])
        );
        std::fs::write(dir.join("match.json"), r#"{"scoreboard":"keine"}"#).unwrap();
        assert!(why(&[]).starts_with("Keine Anzeigetafel in der Halle"), "{}", why(&[]));
        std::fs::write(dir.join("match.json"), "{}").unwrap();
        std::fs::write(dir.join("scoreboard.json"), "{}").unwrap();
        assert!(why(&[]).contains("noch nicht gelesen"), "{}", why(&[]));
        std::fs::write(dir.join("scoreboard.csv"), "").unwrap();
        assert!(why(&[]).contains("noch nicht gesucht"), "{}", why(&[]));
        std::fs::write(dir.join("goals.json"), "{}").unwrap();
        assert!(why(&[]).contains("älter als die Torsuche"), "{}", why(&[]));
        // goal scenes, but none of this side / without a shot
        let mut s = scenes();
        for x in &mut s {
            x.side = "gast".into();
        }
        assert_eq!(why(&s), "Keine Tore von Heim in den Szenen.");
        assert!(why(&scenes()).contains("noch keinen Wurf"), "{}", why(&scenes()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_errors_and_missing_scenes() {
        let dir = std::env::temp_dir().join(format!("spielwerk-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let err = Run::load(&dir.join("nichts"), None).unwrap_err();
        assert!(err.0.contains("run.json fehlt"), "{err}");
        let video = dir.join("v.mp4");
        std::fs::write(&video, b"x").unwrap();
        let rj = format!(
            r#"{{"format_version":1,"video":{{"path":{:?},"width":1280,"height":720,"frame_count":9000,"fps":30,"fps_nominal":30}},"start_s":null,"end_s":300}}"#,
            dir.join("weg.mp4")
        );
        std::fs::write(dir.join("run.json"), rj).unwrap();
        let err = Run::load(&dir, None).unwrap_err();
        assert!(err.0.contains("--video"), "{err}");
        let run = Run::load(&dir, Some(video)).unwrap();
        assert!(run.scenes.is_none());
        assert_eq!((run.end_s, run.duration(), run.fps()), (300.0, 300.0, 30.0));
        std::fs::write(
            dir.join("scenes.json"),
            r#"{"format_version":1,"scenes":[{"id":2,"kind":"tor","start_s":60,"end_s":71},{"id":1,"kind":"tor","start_s":27,"end_s":38}]}"#,
        )
        .unwrap();
        let run = Run::load(&dir, Some(dir.join("v.mp4"))).unwrap();
        assert_eq!(run.scenes.unwrap().iter().map(|s| s.id).collect::<Vec<_>>(), vec![1, 2]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

/// Jersey colours of home and guest: picked in "Farbgruppen" (`teams_colors.json`), else
/// measured (`teams.json`: median of the centres of the role; torso L at half weight, Lab
/// on the OpenCV 8-bit scale).
pub fn load_kits(dir: &Path) -> (Option<egui::Color32>, Option<egui::Color32>) {
    let read = |f: &str| {
        std::fs::read_to_string(dir.join(f))
            .ok()
            .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
    };
    let picked = read("teams_colors.json");
    let measured = read("teams.json");
    let kit = |role: &str| {
        if let Some(a) = picked.as_ref().and_then(|p| p[role]["trikot"].as_array())
            && a.len() == 3
        {
            let c = |i: usize| a[i].as_u64().unwrap_or(0).min(255) as u8;
            return Some(egui::Color32::from_rgb(c(0), c(1), c(2)));
        }
        let m = measured.as_ref()?;
        let (centers, roles) = (m["centers"].as_array()?, m["roles"].as_array()?);
        let mut ch: [Vec<f64>; 3] = [vec![], vec![], vec![]];
        for (c, r) in centers.iter().zip(roles) {
            if r.as_str() != Some(role) {
                continue;
            }
            let v: Vec<f64> = c.as_array()?.iter().filter_map(|x| x.as_f64()).collect();
            if v.len() >= 3 {
                ch[0].push(v[0] * 2.0);
                ch[1].push(v[1]);
                ch[2].push(v[2]);
            }
        }
        if ch[0].is_empty() {
            return None;
        }
        let med = |v: &mut Vec<f64>| {
            v.sort_by(|a, b| a.total_cmp(b));
            v[v.len() / 2]
        };
        let lab = [med(&mut ch[0]), med(&mut ch[1]), med(&mut ch[2])];
        let [r, g, b] = lab_to_rgb(lab);
        Some(egui::Color32::from_rgb(r, g, b))
    };
    (kit("heim"), kit("gast"))
}

/// Lab (OpenCV 8-bit scale: L·255/100, a+128, b+128) to sRGB.
pub fn lab_to_rgb(lab: [f64; 3]) -> [u8; 3] {
    let (l, a, b) = (lab[0] * 100.0 / 255.0, lab[1] - 128.0, lab[2] - 128.0);
    let fy = (l + 16.0) / 116.0;
    let (fx, fz) = (fy + a / 500.0, fy - b / 200.0);
    let inv = |f: f64| {
        if f.powi(3) > 0.008856 {
            f.powi(3)
        } else {
            (f - 16.0 / 116.0) / 7.787
        }
    };
    let (x, y, z) = (0.950_47 * inv(fx), inv(fy), 1.088_83 * inv(fz));
    let lin = [
        3.240_454_2 * x - 1.537_138_5 * y - 0.498_531_4 * z,
        -0.969_266 * x + 1.876_010_8 * y + 0.041_556 * z,
        0.055_643_4 * x - 0.204_025_9 * y + 1.057_225_2 * z,
    ];
    lin.map(|c| {
        let c = c.clamp(0.0, 1.0);
        let s = if c <= 0.003_130_8 {
            12.92 * c
        } else {
            1.055 * c.powf(1.0 / 2.4) - 0.055
        };
        (s * 255.0).round() as u8
    })
}

#[cfg(test)]
mod kit_tests {
    use super::*;

    #[test]
    fn lab_white_and_black() {
        assert_eq!(lab_to_rgb([255.0, 128.0, 128.0]), [255, 255, 255]);
        assert_eq!(lab_to_rgb([0.0, 128.0, 128.0]), [0, 0, 0]);
    }

    #[test]
    fn picked_colours_win() {
        let d = std::env::temp_dir().join(format!("kits-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(
            d.join("teams.json"),
            r#"{"centers":[[40,128,128,64,64],[120,128,128,64,64]],"roles":["heim","gast"]}"#,
        )
        .unwrap();
        let (h, g) = load_kits(&d);
        assert_eq!(h.map(|c| c.r()), Some(lab_to_rgb([80.0, 128.0, 128.0])[0]));
        assert!(g.unwrap().r() > h.unwrap().r());
        std::fs::write(d.join("teams_colors.json"), r#"{"heim":{"trikot":[14,102,132]}}"#).unwrap();
        assert_eq!(load_kits(&d).0, Some(egui::Color32::from_rgb(14, 102, 132)));
        std::fs::remove_dir_all(&d).ok();
    }
}
