//! Changes to the scene list from the viewer: decisions (B/X, corner, outcome), changed
//! times, kind, team, number and note, own scenes, goals moved in time. Changes stay in
//! memory until `write` saves them to `scene_edits.json` and `scenes.json` (moved report
//! goals also to `goal_edits.json`), and `hb scenes` applies the same edits again after a new run. The
//! edits are applied with `hb_scenes::apply_edit`, so the viewer shows what `hb scenes`
//! would write.

use crate::model::{self, LoadError, Scene};
use hb_scenes::{self as hs, Edit, Hand};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// A field of a scene the editor resets on its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Start,
    Anchor,
    End,
    Kind,
    Side,
    Number,
    Comment,
    Shooter,
}

/// The scene list with its edits, as on disk.
pub struct Store {
    dir: PathBuf,
    /// scenes.json in full (the viewer's `Scene` reads only part of it)
    file: hs::File,
    /// scene_edits.json as read: unknown fields are written back unchanged
    root: Value,
    edits: Vec<Edit>,
    added: Vec<hs::Scene>,
    next_hand: i64,
    /// video range the times stay in
    limit: (f64, f64),
    /// changed since loading or the last `write`
    dirty: bool,
}

fn err(p: &Path, e: &dyn std::fmt::Display) -> LoadError {
    LoadError(format!("{}: {e}", p.display()))
}

impl Store {
    /// Loads scenes.json and scene_edits.json of `dir`; `duration` is the video length.
    pub fn load(dir: &Path, duration: f64) -> Result<Store, LoadError> {
        let sp = dir.join("scenes.json");
        let text = std::fs::read_to_string(&sp).map_err(|e| err(&sp, &e))?;
        let file: hs::File = serde_json::from_str(&text).map_err(|e| err(&sp, &e))?;
        let ep = dir.join("scene_edits.json");
        let root: Value = match std::fs::read_to_string(&ep) {
            Ok(t) => serde_json::from_str(&t).map_err(|e| err(&ep, &e))?,
            Err(_) => json!({}),
        };
        let ef: hs::EditsFile = serde_json::from_value(root.clone()).map_err(|e| err(&ep, &e))?;
        let max_hand = ef
            .added
            .iter()
            .filter_map(|s| hs::hand_number(&s.key))
            .max()
            .unwrap_or(0);
        Ok(Store {
            dir: dir.to_path_buf(),
            file,
            root,
            edits: ef.edits,
            next_hand: ef.next_hand.max(max_hand + 1),
            added: ef.added,
            limit: (0.0, duration.max(0.0)),
            dirty: false,
        })
    }

    /// The scenes for the UI, sorted by start.
    pub fn scenes(&self) -> Vec<Scene> {
        self.file
            .scenes
            .iter()
            .filter_map(|s| match serde_json::to_value(s).and_then(serde_json::from_value) {
                Ok(v) => Some(v),
                Err(e) => {
                    eprintln!("Fehler: Szene {}: {e}", s.key);
                    None
                }
            })
            .collect()
    }

    fn full(&self, key: &str) -> Option<&hs::Scene> {
        self.file.scenes.iter().find(|s| s.key == key)
    }

    fn edit(&self, key: &str) -> Edit {
        self.edits
            .iter()
            .find(|e| e.key == key)
            .cloned()
            .unwrap_or_else(|| Edit {
                key: key.into(),
                ..Default::default()
            })
    }

    /// The scene as built without edits: the own scene, the snapshot `auto`, or (scenes.json
    /// written before `auto` existed) the scene without its decisions.
    fn base(&self, key: &str) -> Option<hs::Scene> {
        if let Some(a) = self.added.iter().find(|s| s.key == key) {
            return Some(a.clone());
        }
        let s = self.full(key)?;
        if let Some(a) = &s.auto {
            return Some((**a).clone());
        }
        let mut b = s.clone();
        b.review.clear();
        b.needs_review = b.confidence < model::REVIEW_BELOW;
        if let Some(sh) = b.shot.as_mut().filter(|sh| sh.corner_source == hs::CORNER_HAND) {
            sh.corner = 0;
            sh.corner_source.clear();
        }
        Some(b)
    }

    pub fn is_own(&self, key: &str) -> bool {
        self.added.iter().any(|s| s.key == key)
    }

    /// Fields changed by hand on an automatic scene (for the marks in the editor).
    pub fn changed(&self, key: &str) -> Vec<Field> {
        let e = self.edit(key);
        let mut v = Vec::new();
        let pairs = [
            (e.start_s.is_some(), Field::Start),
            (e.anchor_s.is_some(), Field::Anchor),
            (e.end_s.is_some(), Field::End),
            (e.kind.is_some(), Field::Kind),
            (e.side.is_some(), Field::Side),
            (e.number.is_some(), Field::Number),
            (e.comment.is_some(), Field::Comment),
            (e.goal_xy.is_some() || e.goal_shooter.is_some(), Field::Shooter),
        ];
        for (on, f) in pairs {
            if on {
                v.push(f);
            }
        }
        v
    }

    /// Changes the edit of `key` (decisions and, on automatic scenes, also the tags) and
    /// marks the list changed. On an own scene the tags change the scene itself.
    pub fn change(&mut self, key: &str, f: impl FnOnce(&mut Edit)) -> Result<(), LoadError> {
        let mut e = self.edit(key);
        f(&mut e);
        if let Some(i) = self.added.iter().position(|s| s.key == key) {
            let tags = Edit {
                key: key.into(),
                start_s: e.start_s.take(),
                end_s: e.end_s.take(),
                anchor_s: e.anchor_s.take(),
                kind: e.kind.take(),
                side: e.side.take(),
                number: e.number.take(),
                comment: e.comment.take(),
                goal_shooter: e.goal_shooter.take(),
                goal_xy: e.goal_xy.take(),
                ..Default::default()
            };
            let mut s = hs::apply_edit(&self.added[i], &tags);
            s.auto = None;
            self.added[i] = s;
        }
        self.clamp(&mut e);
        self.put(e);
        self.touch()
    }

    /// Times stay in the video.
    fn clamp(&self, e: &mut Edit) {
        let (lo, hi) = self.limit;
        for v in [&mut e.start_s, &mut e.anchor_s, &mut e.end_s].into_iter().flatten() {
            *v = v.clamp(lo, hi.max(lo));
        }
    }

    /// Stores the edit (an empty one goes) and rebuilds its scene in scenes.json.
    fn put(&mut self, e: Edit) {
        let key = e.key.clone();
        self.edits.retain(|x| x.key != key);
        if !e.is_empty() {
            self.edits.push(e.clone());
        }
        let Some(base) = self.base(&key) else { return };
        let mut s = hs::apply_edit(&base, &e);
        if self.is_own(&key) {
            // an own scene has no automatic state to go back to
            s.auto = None;
            s.game_time = hs::game_time_near(&self.file.scenes, s.anchor_s);
        }
        match self.file.scenes.iter_mut().find(|x| x.key == key) {
            Some(x) => *x = s,
            None => self.file.scenes.push(s),
        }
        hs::renumber(&mut self.file.scenes);
    }

    /// Tags a new scene "hand:<n>"; returns its key.
    pub fn tag_new(&mut self, h: &Hand, start: f64, anchor: f64, end: f64) -> Result<String, LoadError> {
        let (lo, hi) = self.limit;
        let c = |v: f64| v.clamp(lo, hi.max(lo));
        let n = self.next_hand.max(1);
        let s = hs::hand_scene(n, h, c(start), c(anchor), c(end));
        let key = s.key.clone();
        self.next_hand = n + 1;
        self.added.push(s);
        self.put(Edit {
            key: key.clone(),
            ..Default::default()
        });
        self.touch()?;
        Ok(key)
    }

    /// Deletes an own scene; automatic scenes stay (reject them with X). False if `key` is
    /// not an own scene.
    pub fn delete_own(&mut self, key: &str) -> Result<bool, LoadError> {
        if !self.is_own(key) {
            return Ok(false);
        }
        self.added.retain(|s| s.key != key);
        self.edits.retain(|e| e.key != key);
        self.file.scenes.retain(|s| s.key != key);
        hs::renumber(&mut self.file.scenes);
        self.touch()?;
        Ok(true)
    }

    /// Sets the given times. A start after the end (or an end before the start) is refused
    /// with a message; a moment outside moves the nearer bound.
    pub fn set_times(
        &mut self,
        key: &str,
        start: Option<f64>,
        anchor: Option<f64>,
        end: Option<f64>,
    ) -> Result<(), String> {
        let cur = self.full(key).ok_or("Szene nicht gefunden")?.clone();
        let (s, e) = (start.unwrap_or(cur.start_s), end.unwrap_or(cur.end_s));
        if start.is_some() && s > e - hs::MIN_SCENE_S {
            return Err("Beginn liegt hinter dem Ende".into());
        }
        if end.is_some() && e < s + hs::MIN_SCENE_S {
            return Err("Ende liegt vor dem Beginn".into());
        }
        let mut t = cur.clone();
        hs::set_times(&mut t, start, anchor, end);
        self.put_times(key, t.start_s, t.anchor_s, t.end_s)
            .map_err(|e| e.to_string())
    }

    /// Moves the scene so its moment lies at `t`, keeping the distances of start and end
    /// (inside the video). False if it is there already.
    pub fn move_to(&mut self, key: &str, t: f64) -> Result<bool, String> {
        let cur = self.full(key).ok_or("Szene nicht gefunden")?.clone();
        let (lo, hi) = self.limit;
        let t = t.clamp(lo, hi.max(lo));
        if (cur.anchor_s - t).abs() < 0.01 {
            return Ok(false);
        }
        let d = t - cur.anchor_s;
        let start = (cur.start_s + d).max(lo);
        let end = (cur.end_s + d).min(hi.max(lo));
        self.put_times(key, start, t, end).map_err(|e| e.to_string())?;
        Ok(true)
    }

    /// Stores the times that differ from the automatic ones (an own scene: all of them).
    fn put_times(&mut self, key: &str, start: f64, anchor: f64, end: f64) -> Result<(), LoadError> {
        let base = self.base(key);
        let own = self.is_own(key);
        let differs = |v: f64, b: Option<f64>| (own || b.is_none_or(|b| (b - v).abs() > 0.0005)).then_some(v);
        let (bs, ba, be) = (
            base.as_ref().map(|b| b.start_s),
            base.as_ref().map(|b| b.anchor_s),
            base.as_ref().map(|b| b.end_s),
        );
        self.change(key, |ed| {
            ed.start_s = differs(start, bs);
            ed.anchor_s = differs(anchor, ba);
            ed.end_s = differs(end, be);
        })
    }

    /// Resets one field of an automatic scene to its automatic value.
    pub fn reset_field(&mut self, key: &str, f: Field) -> Result<(), LoadError> {
        let mut e = self.edit(key);
        match f {
            // the times were set together; going back to the computed moment takes the
            // computed stretch as well
            Field::Anchor => (e.start_s, e.anchor_s, e.end_s) = (None, None, None),
            Field::Start => e.start_s = None,
            Field::End => e.end_s = None,
            Field::Kind => e.kind = None,
            Field::Side => e.side = None,
            Field::Number => e.number = None,
            Field::Comment => e.comment = None,
            Field::Shooter => (e.goal_shooter, e.goal_xy) = (None, None),
        }
        self.put(e);
        self.touch()
    }

    /// Removes all changes of an automatic scene (decisions B/X, corner and outcome stay).
    pub fn reset_all(&mut self, key: &str) -> Result<(), LoadError> {
        let e = self.edit(key);
        let keep = Edit {
            key: e.key,
            status: e.status,
            corner: e.corner,
            outcome: e.outcome,
            shooter: e.shooter,
            xy: e.xy,
            ..Default::default()
        };
        self.put(keep);
        self.touch()
    }

    /// The report line of a goal or 7m goal from the report ("tor:<seq>"), if `key` is one.
    pub fn report_goal(key: &str) -> Option<i64> {
        key.strip_prefix("tor:")?.parse().ok()
    }

    /// Whether the moment of this report goal was moved by hand.
    pub fn goal_moved(&self, key: &str) -> bool {
        Self::report_goal(key).is_some() && self.edit(key).anchor_s.is_some()
    }

    /// Marks the list as changed; nothing is written before `write`.
    fn touch(&mut self) -> Result<(), LoadError> {
        self.dirty = true;
        Ok(())
    }

    /// Whether there are changes not yet written.
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// Writes scene_edits.json, scenes.json and (if it changes) goal_edits.json, each
    /// atomically.
    pub fn write(&mut self) -> Result<(), LoadError> {
        let ep = self.dir.join("scene_edits.json");
        let mut root = if self.root.is_object() {
            self.root.clone()
        } else {
            json!({})
        };
        root["format_version"] = json!(1);
        root["edits"] = to_value(&self.edits);
        if let Some(m) = root.as_object_mut() {
            m.remove("added");
            m.remove("next_hand");
        }
        if !self.added.is_empty() {
            root["added"] = to_value(&self.added);
        }
        if self.next_hand > 1 {
            root["next_hand"] = json!(self.next_hand);
        }
        write_atomic(&ep, &root).map_err(|e| err(&ep, &e))?;
        self.root = root;
        let sp = self.dir.join("scenes.json");
        write_atomic(&sp, &to_value(&self.file)).map_err(|e| err(&sp, &e))?;
        self.save_goal_edits()?;
        self.dirty = false;
        Ok(())
    }

    /// goal_edits.json: the moments of the moved report goals. Lines of goals the list does
    /// not know stay. Not written when unchanged: the file makes the goal search stale.
    fn save_goal_edits(&self) -> Result<(), LoadError> {
        let gp = self.dir.join("goal_edits.json");
        let old: Option<hb_goals::GoalEdits> = std::fs::read_to_string(&gp)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok());
        let known = |seq: i64| self.file.scenes.iter().any(|s| Self::report_goal(&s.key) == Some(seq));
        let mut goals: Vec<hb_goals::GoalEdit> = old
            .as_ref()
            .map(|o| o.goals.iter().filter(|g| !known(g.seq)).cloned().collect())
            .unwrap_or_default();
        for e in &self.edits {
            if let (Some(seq), Some(t)) = (Self::report_goal(&e.key), e.anchor_s) {
                goals.push(hb_goals::GoalEdit { seq, goal_s: t });
            }
        }
        goals.sort_by_key(|g| g.seq);
        let new = hb_goals::GoalEdits {
            format_version: hb_goals::GOAL_EDITS_VERSION,
            goals,
        };
        let unchanged = match &old {
            Some(o) => o.goals == new.goals,
            None => new.goals.is_empty(),
        };
        if unchanged {
            return Ok(());
        }
        write_atomic(&gp, &serde_json::to_value(&new).unwrap_or_default()).map_err(|e| err(&gp, &e))
    }
}

fn to_value<T: serde::Serialize>(v: &T) -> Value {
    serde_json::to_value(v).unwrap_or_default()
}

pub(crate) fn write_atomic(path: &Path, v: &Value) -> std::io::Result<()> {
    let tmp = path.with_extension("json.tmp");
    let mut text = serde_json::to_string_pretty(v).map_err(std::io::Error::other)?;
    text.push('\n');
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCENES: &str = r#"{"format_version":1,"range_s":[0,3600],"scenes":[
        {"id":1,"key":"tor:1","kind":"tor","detail":"tor","side":"heim","start_s":105.4,"anchor_s":113.4,"end_s":121.4,"score":"1:0","title":"Tor Heim #34 · 1:0",
         "players":[{"number":34,"role":"schuetze"}],"sources":["bericht","tafel"],"confidence":0.6,"needs_review":true,
         "shot":{"xy":[12,1],"source":"bericht-weg","goal_x":20,"zone":"rueckraum_mitte"},"categories":["rueckraum_mitte"],"refs":{"event_seq":1}},
        {"id":2,"key":"ballverlust:heim:640","kind":"ballverlust","side":"heim","start_s":630,"anchor_s":640,"end_s":642,"title":"Ballverlust Heim","confidence":0.9,"refs":{"event_seq":0}},
        {"id":3,"key":"tor:2","kind":"tor","detail":"tor","side":"gast","start_s":1300,"anchor_s":1308,"end_s":1311,"score":"1:1","title":"Tor Gast #10 · 1:1",
         "players":[{"number":10,"role":"schuetze"}],"sources":["bericht"],"confidence":0.95,"shot":{"zone":"kreis","source":"bericht-weg","goal_x":-20},"refs":{"event_seq":2}}
    ]}"#;

    fn run_dir(name: &str, edits: Option<&str>) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("spielwerk-store-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("scenes.json"), SCENES).unwrap();
        if let Some(e) = edits {
            std::fs::write(dir.join("scene_edits.json"), e).unwrap();
        }
        dir
    }

    fn json(p: &Path) -> Value {
        serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
    }

    fn scene<'a>(sc: &'a [Scene], key: &str) -> &'a Scene {
        sc.iter().find(|s| s.key == key).unwrap()
    }

    fn tor34() -> Hand {
        Hand {
            kind: "tor".into(),
            side: "heim".into(),
            number: 34,
            comment: String::new(),
        }
    }

    /// B/X and the corner as before: entries of unknown keys and fields stay, the other
    /// fields of scenes.json too.
    #[test]
    fn decisions() {
        let dir = run_dir(
            "decisions",
            Some(r#"{"format_version":1,"edits":[{"key":"strafe:9","status":"verworfen"}],"by":"trainer"}"#),
        );
        let mut st = Store::load(&dir, 3600.0).unwrap();
        let before = std::fs::read_to_string(dir.join("scene_edits.json")).ok();
        st.change("tor:1", |e| e.status = model::CONFIRMED.into()).unwrap();
        st.change("tor:2", |e| e.corner = 9).unwrap();
        // nothing is written before write()
        assert!(st.is_dirty());
        assert_eq!(std::fs::read_to_string(dir.join("scene_edits.json")).ok(), before);
        st.write().unwrap();
        assert!(!st.is_dirty());
        let e = json(&dir.join("scene_edits.json"));
        let want: Value = serde_json::from_str(
            r#"[{"key":"strafe:9","status":"verworfen"},{"key":"tor:1","status":"bestaetigt"},{"key":"tor:2","corner":9}]"#,
        )
        .unwrap();
        assert_eq!(e["edits"], want);
        assert_eq!(e["by"], "trainer");
        st.write().unwrap();
        let v = json(&dir.join("scenes.json"));
        assert_eq!(v["scenes"][0]["review"], "bestaetigt");
        assert_eq!(v["scenes"][0]["needs_review"], false);
        assert_eq!(v["scenes"][0]["sources"][0], "bericht");
        assert_eq!(v["scenes"][2]["shot"]["corner"], 9);
        assert_eq!(v["scenes"][2]["shot"]["corner_source"], "hand");
        assert_eq!(v["scenes"][2]["shot"]["zone"], "kreis");
        // second press: open again, the entry goes
        st.change("tor:1", |e| e.status.clear()).unwrap();
        let sc = st.scenes();
        assert!(scene(&sc, "tor:1").needs_review && scene(&sc, "tor:1").review.is_empty());
        assert!(!dir.join("scenes.json.tmp").exists() && !dir.join("goal_edits.json").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// "Tor am Abspielkopf taggen", "Am Anfang des Videos", "Schlüssel eigener Szenen".
    #[test]
    fn own_scenes() {
        let dir = run_dir("own", None);
        let mut st = Store::load(&dir, 3600.0).unwrap();
        let (b, a) = hs::default_range("tor");
        let k = st.tag_new(&tor34(), 1052.0 - b, 1052.0, 1052.0 + a).unwrap();
        let sc = st.scenes();
        let s = scene(&sc, &k);
        assert!(k == "hand:1" && s.title == "Tor Heim #34" && s.own(), "{s:?}");
        assert!(
            s.start_s == 1044.0 && s.anchor_s == 1052.0 && s.end_s == 1055.0,
            "{s:?}"
        );
        assert_eq!(sc.iter().map(|s| s.id).collect::<Vec<_>>(), vec![1, 2, 3, 4]);
        assert_eq!(sc[2].key, "hand:1"); // sorted by start
        let k = st.tag_new(&tor34(), 3.0 - b, 3.0, 3.0 + a).unwrap();
        let s = st.scenes().into_iter().find(|s| s.key == k).unwrap();
        assert!(s.start_s == 0.0 && s.end_s == 6.0, "{s:?}");
        assert!(st.delete_own("hand:2").unwrap() && !st.delete_own("tor:1").unwrap());
        let k = st
            .tag_new(
                &Hand {
                    kind: "szene".into(),
                    comment: "Abwehr zu passiv".into(),
                    ..Default::default()
                },
                10.0,
                12.0,
                20.0,
            )
            .unwrap();
        assert_eq!(k, "hand:3");
        let s = st.scenes().into_iter().find(|s| s.key == k).unwrap();
        assert_eq!(s.label(), "Szene · Abwehr zu passiv");
        st.write().unwrap();
        let e = json(&dir.join("scene_edits.json"));
        assert_eq!(e["next_hand"], 4);
        assert_eq!(e["added"].as_array().unwrap().len(), 2);
        // a fresh load sees the same
        let st2 = Store::load(&dir, 3600.0).unwrap();
        assert_eq!(st2.scenes(), st.scenes());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// "Moment hinter dem Ende", "Ende verlängern", a start behind the end refused, "Art
    /// ändern", resetting one field and all.
    #[test]
    fn times_kind_and_reset() {
        let dir = run_dir("times", None);
        let mut st = Store::load(&dir, 3600.0).unwrap();
        let k = st
            .tag_new(
                &Hand {
                    kind: "angriff".into(),
                    side: "gast".into(),
                    ..Default::default()
                },
                100.0,
                105.0,
                110.0,
            )
            .unwrap();
        st.set_times(&k, None, Some(112.0), None).unwrap();
        let s = st.scenes().into_iter().find(|s| s.key == k).unwrap();
        assert!(s.end_s == 112.0 && s.anchor_s == 112.0, "{s:?}");
        assert!(st.set_times(&k, Some(120.0), None, None).is_err());
        let l = "ballverlust:heim:640";
        st.set_times(l, None, None, Some(645.0)).unwrap();
        st.change(l, |e| e.kind = Some("angriff".into())).unwrap();
        let sc = st.scenes();
        let s = scene(&sc, l);
        assert!(
            s.end_s == 645.0 && s.kind == "angriff" && s.title == "Angriff Heim" && s.edited,
            "{s:?}"
        );
        assert_eq!(st.changed(l), vec![Field::End, Field::Kind]);
        st.write().unwrap();
        let e = json(&dir.join("scene_edits.json"));
        assert_eq!(
            e["edits"][0],
            serde_json::json!({"key": l, "end_s": 645.0, "kind": "angriff"})
        );
        st.reset_field(l, Field::Kind).unwrap();
        let sc = st.scenes();
        assert!(scene(&sc, l).kind == "ballverlust" && scene(&sc, l).end_s == 645.0);
        st.reset_all(l).unwrap();
        let sc = st.scenes();
        assert!(scene(&sc, l).end_s == 642.0 && !scene(&sc, l).edited);
        st.write().unwrap();
        assert!(
            json(&dir.join("scene_edits.json"))["edits"]
                .as_array()
                .unwrap()
                .iter()
                .all(|e| e["key"] != l)
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// "Szene versetzen" and "1:0 vom 19.12. an die richtige Stelle": the report goal keeps
    /// key, title and scorer, its moment goes to goal_edits.json, the position from
    /// goals.json goes; "Verschiebung zurücknehmen" takes the line out again.
    #[test]
    fn move_report_goal() {
        let dir = run_dir("move", None);
        std::fs::write(
            dir.join("goal_edits.json"),
            r#"{"format_version":1,"goals":[{"seq":77,"goal_s":5}]}"#,
        )
        .unwrap();
        let mut st = Store::load(&dir, 3600.0).unwrap();
        assert!(st.move_to("tor:1", 1052.0).unwrap());
        assert!(
            !st.move_to("tor:1", 1052.0).unwrap(),
            "second M without moving changes nothing"
        );
        let sc = st.scenes();
        let s = scene(&sc, "tor:1");
        assert!(
            s.start_s == 1044.0 && s.anchor_s == 1052.0 && s.end_s == 1060.0,
            "{s:?}"
        );
        assert!(s.title == "Tor Heim #34 · 1:0" && s.players[0].number == 34, "{s:?}");
        assert!(s.shot.as_ref().unwrap().xy.is_none(), "{s:?}");
        assert!(st.goal_moved("tor:1"));
        st.write().unwrap();
        let g = json(&dir.join("goal_edits.json"));
        assert_eq!(
            g["goals"],
            serde_json::json!([{"seq": 1, "goal_s": 1052.0}, {"seq": 77, "goal_s": 5.0}])
        );
        // decisions do not touch goal_edits.json (it makes the goal search stale)
        let before = std::fs::metadata(dir.join("goal_edits.json"))
            .unwrap()
            .modified()
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        st.change("tor:2", |e| e.status = model::REJECTED.into()).unwrap();
        assert_eq!(
            std::fs::metadata(dir.join("goal_edits.json"))
                .unwrap()
                .modified()
                .unwrap(),
            before
        );
        st.reset_field("tor:1", Field::Anchor).unwrap();
        let sc = st.scenes();
        assert!(scene(&sc, "tor:1").anchor_s == 113.4 && scene(&sc, "tor:1").shot.as_ref().unwrap().xy.is_some());
        st.write().unwrap();
        let g = json(&dir.join("goal_edits.json"));
        assert_eq!(g["goals"], serde_json::json!([{"seq": 77, "goal_s": 5.0}]));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The shooter of a goal by right click: position by hand, zone from it.
    #[test]
    fn goal_shooter() {
        let dir = run_dir("shooter", None);
        let mut st = Store::load(&dir, 3600.0).unwrap();
        st.change("tor:1", |e| {
            (e.goal_shooter, e.goal_xy) = (Some(34), Some([18.0, -6.0]))
        })
        .unwrap();
        let sc = st.scenes();
        let sh = scene(&sc, "tor:1").shot.clone().unwrap();
        assert!(sh.source == "hand" && sh.zone == "aussen_rechts", "{sh:?}");
        let c = model::shot_chart(&sc, "heim", None, &model::ShotFilter::default());
        assert_eq!(c.goals, 1);
        // an own goal without a shooter does not count (it may double a report goal)
        st.tag_new(&tor34(), 1044.0, 1052.0, 1055.0).unwrap();
        assert_eq!(
            model::shot_chart(&st.scenes(), "heim", None, &model::ShotFilter::default()).goals,
            1
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
