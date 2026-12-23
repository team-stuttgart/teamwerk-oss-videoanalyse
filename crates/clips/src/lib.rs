//! Package clips implements `hb clips`: cuts the scenes of scenes.json out of the original
//! video, burns in a title overlay and joins them into one MP4 with chapters (plus a WebVTT
//! file), or writes one file per scene. No OpenCV. Port of internal/clips.

use std::fmt;
use std::fs;
use std::io::ErrorKind;

use anyhow::{Context, Result};
use hb_scenes::{KIND_ATTACK, Player, REVIEW_REJECTED, Scene};
use hb_usererr::user_err;

mod ffmpeg;
mod gpos;
mod overlay;
mod run;

pub use ffmpeg::*;
pub use overlay::*;
pub use run::*;

/// Filter selects scenes: values within a field are OR, fields are AND; empty = any.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Filter {
    pub kinds: Vec<String>,
    pub sides: Vec<String>,
    pub numbers: Vec<i64>,
    /// Attacks: categories (konter, positionsangriff, ueberzahl …) and results (detail: tor,
    /// 7m, strafe, ohne_tor).
    pub categories: Vec<String>,
    pub results: Vec<String>,
    /// leave out scenes that need review
    pub safe: bool,
    /// only these scenes, in this order (a playlist)
    pub keys: Vec<String>,
}

impl Filter {
    /// Empty reports whether the filter selects everything.
    pub fn empty(&self) -> bool {
        self.kinds.is_empty()
            && self.sides.is_empty()
            && self.numbers.is_empty()
            && self.categories.is_empty()
            && self.results.is_empty()
            && !self.safe
            && self.keys.is_empty()
    }

    /// Name is a file name stem from the filter, e.g. "tor_heim_8"; "alle" without filter.
    pub fn name(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        parts.extend(self.kinds.iter().cloned());
        parts.extend(self.sides.iter().cloned());
        for n in &self.numbers {
            parts.push(n.to_string());
        }
        parts.extend(self.categories.iter().cloned());
        parts.extend(self.results.iter().cloned());
        if self.safe {
            parts.push("sicher".to_string());
        }
        if !self.keys.is_empty() {
            parts.push("playlist".to_string());
        }
        if parts.is_empty() {
            return "alle".to_string();
        }
        parts.join("_")
    }
}

/// String describes the filter for messages.
impl fmt::Display for Filter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut parts: Vec<String> = Vec::new();
        if !self.kinds.is_empty() {
            parts.push(format!("Art {}", self.kinds.join("/")));
        }
        if !self.sides.is_empty() {
            parts.push(format!("Mannschaft {}", self.sides.join("/")));
        }
        if !self.numbers.is_empty() {
            let ns: Vec<String> = self.numbers.iter().map(|n| format!("#{n}")).collect();
            parts.push(format!("Nummer {}", ns.join("/")));
        }
        if !self.categories.is_empty() {
            parts.push(format!("Kategorie {}", self.categories.join("/")));
        }
        if !self.results.is_empty() {
            parts.push(format!("Ergebnis {}", self.results.join("/")));
        }
        if self.safe {
            parts.push("nur sichere".to_string());
        }
        if !self.keys.is_empty() {
            parts.push(format!("{} Szenen der Playlist", self.keys.len()));
        }
        if parts.is_empty() {
            return f.write_str("keine Filter");
        }
        f.write_str(&parts.join(", "))
    }
}

/// ReadScenes loads scenes.json; a missing file is a user error pointing to hb scenes.
pub fn read_scenes(path: &str) -> Result<Vec<Scene>> {
    let b = match fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == ErrorKind::NotFound => {
            return Err(user_err!("Szenenliste fehlt: {path} (erst hb scenes ausführen)"));
        }
        Err(e) => return Err(anyhow::Error::new(e).context(format!("open {path}"))),
    };
    let f: hb_scenes::File = serde_json::from_slice(&b).with_context(|| path.to_string())?;
    Ok(f.scenes)
}

/// Select returns the scenes matching the filter, sorted by start time; with keys, those
/// scenes in the order of the keys (missing keys are left out).
pub fn select(all: &[Scene], f: &Filter) -> Vec<Scene> {
    if !f.keys.is_empty() {
        return f
            .keys
            .iter()
            .filter_map(|k| all.iter().find(|s| &s.key == k && s.review != REVIEW_REJECTED))
            .cloned()
            .collect();
    }
    let mut out: Vec<Scene> = Vec::new();
    for s in all {
        if s.review == REVIEW_REJECTED {
            continue;
        }
        if !f.kinds.is_empty() && !f.kinds.contains(&s.kind) {
            continue;
        }
        if !f.sides.is_empty() && !f.sides.contains(&s.side) {
            continue;
        }
        if !f.numbers.is_empty() && !s.players.iter().any(|p: &Player| f.numbers.contains(&p.number)) {
            continue;
        }
        if !f.categories.is_empty() && !s.categories.iter().any(|c| f.categories.contains(c)) {
            continue;
        }
        if !f.results.is_empty() && (s.kind != KIND_ATTACK || !f.results.contains(&s.detail)) {
            continue;
        }
        if f.safe && s.needs_review {
            continue;
        }
        out.push(s.clone());
    }
    hb_gocompat::sort::sort_by(&mut out, |a, b| {
        if a.start_s < b.start_s {
            std::cmp::Ordering::Less
        } else if b.start_s < a.start_s {
            std::cmp::Ordering::Greater
        } else {
            std::cmp::Ordering::Equal
        }
    });
    out
}

/// Segment is one scene's part of the output.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Segment {
    pub scene: Scene,
    /// cut in the original (presentation time)
    pub from_s: f64,
    pub to_s: f64,
}

impl Segment {
    /// Duration of the cut.
    pub fn duration(&self) -> f64 {
        self.to_s - self.from_s
    }
}

/// Plan cuts every scene with lead-in and lead-out, limited to [0, videoS].
pub fn plan(sel: &[Scene], before_s: f64, after_s: f64, video_s: f64) -> Vec<Segment> {
    let mut out = Vec::new();
    for s in sel {
        let (from, to) = (0f64.max(s.start_s - before_s), video_s.min(s.end_s + after_s));
        if to > from {
            out.push(Segment { scene: s.clone(), from_s: from, to_s: to });
        }
    }
    out
}

/// FileName of a single clip: number in the selection, game time, kind ("03_02-55_tor.mp4").
pub fn file_name(i: usize, s: &Scene) -> String {
    format!("{:02}_{}_{}.mp4", i + 1, s.game_time.replace(':', "-"), s.kind)
}

/// Chapters builds an FFMETADATA file with one chapter per segment; durations are the
/// measured lengths of the encoded segments (seconds).
pub fn chapters(segs: &[Segment], durations: &[f64]) -> String {
    let mut b = String::from(";FFMETADATA1\n");
    let mut t = 0.0;
    for (i, s) in segs.iter().enumerate() {
        let (start, end) = (ms(t), ms(t + durations[i]));
        b.push_str(&format!(
            "\n[CHAPTER]\nTIMEBASE=1/1000\nSTART={start}\nEND={end}\ntitle={}\n",
            escape_meta(&s.scene.label())
        ));
        t += durations[i];
    }
    b
}

/// VTT builds a WebVTT file showing each scene's title during its segment.
pub fn vtt(segs: &[Segment], durations: &[f64]) -> String {
    let mut b = String::from("WEBVTT\n");
    let mut t = 0.0;
    for (i, s) in segs.iter().enumerate() {
        b.push_str(&format!(
            "\n{}\n{} --> {}\n{} · {}\n",
            i + 1,
            vtt_time(t),
            vtt_time(t + durations[i]),
            s.scene.label(),
            s.scene.game_time
        ));
        t += durations[i];
    }
    b
}

fn ms(s: f64) -> i64 {
    (s * 1000.0).round() as i64
}

/// vttTime formats seconds as hh:mm:ss.mmm.
fn vtt_time(s: f64) -> String {
    let m = ms(s);
    format!("{:02}:{:02}:{:02}.{:03}", m / 3600000, m / 60000 % 60, m / 1000 % 60, m % 1000)
}

/// escapeMeta escapes the special characters of FFMETADATA values.
fn escape_meta(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' | '=' | ';' | '#' | '\n' => {
                out.push('\\');
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod plan_tests {
    use super::*;
    use hb_scenes::REVIEW_CONFIRMED;

    #[allow(clippy::too_many_arguments)]
    fn sc(id: i64, kind: &str, side: &str, start: f64, end: f64, number: i64, review: bool) -> Scene {
        let mut s = Scene {
            id,
            kind: kind.into(),
            side: side.into(),
            start_s: start,
            end_s: end,
            anchor_s: start,
            game_time: "02:55".into(),
            title: "Tor Heim #8 · 2:1".into(),
            needs_review: review,
            ..Default::default()
        };
        if number > 0 {
            s.players = vec![Player { number, role: "schuetze".into(), ..Default::default() }];
        }
        s
    }

    fn all() -> Vec<Scene> {
        vec![
            sc(3, "tor", "heim", 179.0, 190.0, 8, false),
            sc(1, "tor", "heim", 27.0, 38.0, 21, false),
            sc(2, "tor", "gast", 60.0, 71.0, 73, false),
            sc(4, "strafe", "heim", 92.0, 105.0, 8, true),
            sc(5, "auszeit", "gast", 251.0, 300.0, 0, false),
        ]
    }

    fn ids(ss: &[Scene]) -> Vec<i64> {
        ss.iter().map(|s| s.id).collect()
    }

    fn sv(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn test_select() {
        let all = all();
        let cases: Vec<(Filter, Vec<i64>)> = vec![
            (Filter::default(), vec![1, 2, 4, 3, 5]),
            (Filter { kinds: sv(&["tor"]), sides: sv(&["heim"]), ..Default::default() }, vec![1, 3]),
            (Filter { kinds: sv(&["tor", "auszeit"]), sides: sv(&["gast"]), ..Default::default() }, vec![2, 5]),
            (Filter { numbers: vec![8], ..Default::default() }, vec![4, 3]),
            (Filter { numbers: vec![8], safe: true, ..Default::default() }, vec![3]),
            (Filter { kinds: sv(&["7m"]), ..Default::default() }, vec![]),
        ];
        for (f, want) in cases {
            assert_eq!(ids(&select(&all, &f)), want, "{f}");
        }
        // a playlist: its order, unknown keys left out
        let mut keyed = all.clone();
        for s in keyed.iter_mut() {
            s.key = format!("k{}", s.id);
        }
        let f = Filter { keys: sv(&["k3", "k1", "nope", "k5"]), ..Default::default() };
        assert_eq!(ids(&select(&keyed, &f)), vec![3, 1, 5]);
        assert_eq!(f.name(), "playlist");
        let mut rej = all.clone();
        for s in rej.iter_mut() {
            if s.id == 2 {
                s.review = REVIEW_REJECTED.into();
            }
            if s.needs_review {
                s.review = REVIEW_CONFIRMED.into();
                s.needs_review = false;
            }
        }
        assert_eq!(ids(&select(&rej, &Filter { safe: true, ..Default::default() })), vec![1, 4, 3, 5], "rejected/confirmed");
        let att = [
            Scene {
                id: 10,
                kind: KIND_ATTACK.into(),
                side: "heim".into(),
                detail: "tor".into(),
                categories: sv(&["konter"]),
                ..Default::default()
            },
            Scene {
                id: 11,
                kind: KIND_ATTACK.into(),
                side: "heim".into(),
                detail: "ohne_tor".into(),
                categories: sv(&["positionsangriff", "ueberzahl"]),
                ..Default::default()
            },
            Scene {
                id: 12,
                kind: KIND_ATTACK.into(),
                side: "gast".into(),
                detail: "tor".into(),
                categories: sv(&["positionsangriff"]),
                ..Default::default()
            },
        ];
        let cases: Vec<(Filter, Vec<i64>)> = vec![
            (Filter { categories: sv(&["konter", "ueberzahl"]), ..Default::default() }, vec![10, 11]),
            (Filter { results: sv(&["tor"]), sides: sv(&["heim"]), ..Default::default() }, vec![10]),
            (Filter { categories: sv(&["positionsangriff"]), results: sv(&["tor"]), ..Default::default() }, vec![12]),
            (Filter { results: sv(&["tor"]), ..Default::default() }, vec![10, 12]),
        ];
        for (f, want) in cases {
            let mut both = all.clone();
            both.extend(att.iter().cloned());
            assert_eq!(ids(&select(&both, &f)), want, "{f}");
        }
        let n = Filter {
            kinds: sv(&["angriff"]),
            sides: sv(&["heim"]),
            categories: sv(&["positionsangriff"]),
            results: sv(&["tor"]),
            ..Default::default()
        }
        .name();
        assert_eq!(n, "angriff_heim_positionsangriff_tor");
        let f = Filter { kinds: sv(&["tor"]), sides: sv(&["heim"]), numbers: vec![8], safe: true, ..Default::default() };
        assert_eq!(f.name(), "tor_heim_8_sicher");
        assert_eq!(Filter::default().name(), "alle");
    }

    /// An own scene tagged in the viewer is selected like any other; the note shows in the
    /// chapters and subtitles.
    #[test]
    fn own_scene_with_note() {
        let mut own = sc(9, "tor", "heim", 1044.0, 1055.0, 34, false);
        (own.key, own.sources, own.title, own.comment) = ("hand:1".into(), vec!["hand".into()], "Tor Heim #34".into(), "Kempa".into());
        let mut list = all();
        list.push(own);
        let sel = select(&list, &Filter { kinds: sv(&["tor"]), numbers: vec![34], ..Default::default() });
        assert!(sel.len() == 1 && sel[0].key == "hand:1", "{sel:?}");
        let segs = plan(&sel, 2.0, 1.0, 3600.0);
        assert!(chapters(&segs, &[13.0]).contains(r"title=Tor Heim \#34 · Kempa"));
        assert!(vtt(&segs, &[13.0]).contains("Tor Heim #34 · Kempa · "));
    }

    #[test]
    fn test_plan_chapters_vtt() {
        let sel = select(&all(), &Filter { kinds: sv(&["tor"]), ..Default::default() });
        let segs = plan(&sel, 2.0, 1.0, 189.0);
        assert!(
            segs.len() == 3 && segs[0].from_s == 25.0 && segs[0].to_s == 39.0 && segs[2].to_s == 189.0,
            "plan: {segs:?}"
        );
        let durs = [14.0, 14.0, 10.0];
        let ch = chapters(&segs, &durs);
        assert!(
            ch.starts_with(";FFMETADATA1\n") && ch.matches("[CHAPTER]").count() == 3 && ch.contains("START=14000\nEND=28000\n"),
            "chapters:\n{ch}"
        );
        assert!(chapters(&segs[..1], &durs).contains(r"title=Tor Heim \#8 · 2:1"), "# must be escaped in FFMETADATA");
        let v = vtt(&segs, &durs);
        assert!(
            v.starts_with("WEBVTT\n") && v.contains("\n2\n00:00:14.000 --> 00:00:28.000\nTor Heim #8 · 2:1 · 02:55\n"),
            "vtt:\n{v}"
        );
        assert_eq!(vtt_time(3725.5), "01:02:05.500");
        assert_eq!(file_name(2, &sel[2]), "03_02-55_tor.mp4");
    }

    #[test]
    fn test_read_scenes_missing() {
        let d = tempfile::tempdir().unwrap();
        let err = read_scenes(&hb_gocompat::join_path(&d.path().to_string_lossy(), "scenes.json")).unwrap_err();
        assert!(hb_usererr::is(&err) && err.to_string().contains("hb scenes"), "want user error pointing to hb scenes, got {err}");
        let d2 = tempfile::tempdir().unwrap();
        let p = hb_gocompat::join_path(&d2.path().to_string_lossy(), "scenes.json");
        fs::write(&p, r#"{"format_version":1,"scenes":[{"id":1,"kind":"tor"}]}"#).unwrap();
        let ss = read_scenes(&p).unwrap();
        assert!(ss.len() == 1 && ss[0].kind == "tor", "read: {ss:?}");
    }
}
