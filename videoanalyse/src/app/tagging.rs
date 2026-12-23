//! Tagging and editing scenes: the keys S, I/O, E, M, Entf and the tag window.

use super::*;

/// A change of the store, run once the window is drawn.
type StoreOp = Box<dyn FnOnce(&mut Store) -> Result<(), String>>;

impl SpielwerkApp {
    /// S: the window for a new scene over the marked range, else around the playhead.
    pub(super) fn open_tag(&mut self) {
        if self.store.is_none() {
            self.notify("Keine Szenenliste in diesem Run (hb scenes)", true);
            return;
        }
        let t = self.playhead;
        let span = match (self.mark_in, self.mark_out) {
            (None, None) => {
                let (before, after) = hb_scenes::default_range(&self.last_tag.kind);
                (t - before, t, t + after)
            }
            (a, b) => {
                let (a, b) = (a.unwrap_or(t), b.unwrap_or(t));
                let (lo, hi) = (a.min(b), a.max(b).max(a.min(b) + hb_scenes::MIN_SCENE_S));
                (lo, if (lo..=hi).contains(&t) { t } else { hi }, hi)
            }
        };
        self.tagger = Some(Tagger {
            key: None,
            span,
            hand: hb_scenes::Hand {
                comment: String::new(),
                ..self.last_tag.clone()
            },
            outcome: String::new(),
            pass: self.pass,
        });
    }

    /// E: the editor of the scene at the playhead.
    pub(super) fn open_edit(&mut self) {
        let Some(key) = self.target_scene() else {
            self.notify("Keine Szene am Abspielkopf", false);
            return;
        };
        let Some(s) = self.scenes.iter().find(|s| s.key == key) else {
            return;
        };
        let hand = hb_scenes::Hand {
            kind: s.kind.clone(),
            side: s.side.clone(),
            number: s.players.first().map_or(0, |p| p.number as i64),
            comment: s.comment.clone(),
        };
        let outcome = if s.kind == "ballverlust" {
            s.detail.clone()
        } else {
            String::new()
        };
        self.selected = Some(key.clone());
        self.tagger = Some(Tagger {
            key: Some(key),
            span: (s.start_s, s.anchor_s, s.end_s),
            hand,
            outcome,
            pass: self.pass,
        });
    }

    /// The editor of the scene `key` (double click on the timeline).
    pub(super) fn open_edit_key(&mut self, key: &str) {
        self.selected = Some(key.to_string());
        if let Some(s) = self.scenes.iter().find(|s| s.key == key) {
            let t = s.start_s;
            if !(s.start_s..=s.end_s).contains(&self.playhead) {
                self.seek(t);
            }
        }
        let key = key.to_string();
        let Some(s) = self.scenes.iter().find(|s| s.key == key) else {
            return;
        };
        let hand = hb_scenes::Hand {
            kind: s.kind.clone(),
            side: s.side.clone(),
            number: s.players.first().map_or(0, |p| p.number as i64),
            comment: s.comment.clone(),
        };
        let outcome = if s.kind == "ballverlust" {
            s.detail.clone()
        } else {
            String::new()
        };
        self.tagger = Some(Tagger {
            key: Some(key.clone()),
            span: (s.start_s, s.anchor_s, s.end_s),
            hand,
            outcome,
            pass: self.pass,
        });
    }

    /// What was done on the timeline.
    pub(super) fn timeline_action(&mut self, a: timeline::Action) {
        use timeline::{Action as A, Edge};
        match a {
            A::Seek(t) => self.seek(t),
            A::Select(k, t) => {
                self.selected = Some(k);
                self.seek(t);
            }
            A::Mark(a, b) => {
                if self.store.is_none() {
                    self.notify("Keine Szenenliste in diesem Run (hb scenes)", true);
                    return;
                }
                (self.mark_in, self.mark_out) = (Some(a), Some(b));
                self.seek(a);
                self.open_tag();
            }
            A::Move(k, dt) => {
                let Some(s) = self.scenes.iter().find(|s| s.key == k) else {
                    return;
                };
                let t = s.anchor_s + dt;
                let mut moved = false;
                let Some(s) = self.edit_store(&k, |st| {
                    moved = st.move_to(&k, t)?;
                    Ok(())
                }) else {
                    return;
                };
                self.selected = Some(k.clone());
                if moved {
                    let msg = if Store::report_goal(&k).is_some() {
                        format!("{} verschoben · „Analyse fortsetzen“ sucht die Tore neu", s.title)
                    } else {
                        format!(
                            "{} verschoben: {}–{}",
                            s.title,
                            model::fmt_time(s.start_s),
                            model::fmt_time(s.end_s)
                        )
                    };
                    self.notify(&msg, false);
                }
            }
            A::Trim(k, e, v) => {
                let (a, c) = match e {
                    Edge::Start => (Some(v), None),
                    Edge::End => (None, Some(v)),
                };
                if let Some(s) = self.edit_store(&k, |st| st.set_times(&k, a, None, c)) {
                    self.selected = Some(k.clone());
                    self.notify(
                        &format!(
                            "{}: {}–{}",
                            s.title,
                            model::fmt_time(s.start_s),
                            model::fmt_time(s.end_s)
                        ),
                        false,
                    );
                    if let Some(tg) = self.tagger.as_mut()
                        && tg.key.as_ref() == Some(&k)
                    {
                        tg.span = (s.start_s, s.anchor_s, s.end_s);
                    }
                }
            }
            A::Edit(k) => self.open_edit_key(&k),
        }
    }

    /// M: moves the selected scene (else the one at the playhead) so its moment lies at the
    /// playhead.
    pub(super) fn move_scene(&mut self) {
        let Some(key) = self.selected.clone().or_else(|| self.target_scene()) else {
            self.notify("Erst eine Szene in der Liste wählen", false);
            return;
        };
        let t = self.playhead;
        let mut moved = false;
        let Some(s) = self.edit_store(&key, |st| {
            moved = st.move_to(&key, t)?;
            Ok(())
        }) else {
            return;
        };
        let msg = if !moved {
            format!("{} liegt schon hier", s.label())
        } else if Store::report_goal(&key).is_some() {
            format!("{} verschoben · „Analyse fortsetzen“ sucht die Tore neu", s.title)
        } else {
            format!("{} verschoben nach {}", s.title, model::fmt_time(s.anchor_s))
        };
        self.notify(&msg, false);
    }

    /// Entf: deletes the own scene at the playhead; automatic scenes are rejected with X.
    pub(super) fn delete_scene(&mut self) {
        let Some(key) = self.target_scene() else {
            self.notify("Keine Szene am Abspielkopf", false);
            return;
        };
        if !self.store.as_ref().is_some_and(|st| st.is_own(&key)) {
            self.notify("Automatische Szenen mit X verwerfen", false);
            return;
        }
        let title = self
            .scenes
            .iter()
            .find(|s| s.key == key)
            .map(|s| s.label())
            .unwrap_or_default();
        self.edit_store(&key, |st| st.delete_own(&key).map_err(|e| e.0));
        if self.selected.as_ref() == Some(&key) {
            self.selected = None;
        }
        self.tagger = None;
        self.notify(&format!("Gelöscht: {title}"), false);
    }

    /// Applies what the tag window asked for.
    pub(super) fn apply_tag_ops(&mut self, ops: Vec<TagOp>) {
        for op in ops {
            let Some(tg) = self.tagger.as_mut() else { return };
            let Some(key) = tg.key.clone() else {
                // a new scene: the window only collects
                match op {
                    TagOp::Kind(k) => {
                        if self.mark_in.is_none() && self.mark_out.is_none() {
                            let (b, a) = hb_scenes::default_range(&k);
                            let t = tg.span.1;
                            tg.span = (t - b, t, t + a);
                        }
                        tg.hand.kind = k;
                    }
                    TagOp::Side(v) => {
                        tg.hand.side = v;
                        tg.hand.number = 0;
                    }
                    TagOp::Number(n) => tg.hand.number = n,
                    TagOp::Comment(c) => tg.hand.comment = c,
                    TagOp::Outcome(o) => tg.outcome = o,
                    TagOp::Create => self.create_tagged(),
                    TagOp::MoveReport(k) => {
                        self.tagger = None;
                        self.selected = Some(k);
                        self.move_scene();
                    }
                    TagOp::Close => {
                        // the marked range belonged to this scene
                        self.tagger = None;
                        (self.mark_in, self.mark_out) = (None, None);
                    }
                    _ => {}
                }
                continue;
            };
            let edit = |f: Box<dyn FnOnce(&mut hb_scenes::Edit)>| -> StoreOp {
                let key = key.clone();
                Box::new(move |st: &mut Store| st.change(&key, f).map_err(|e| e.0))
            };
            let k2 = key.clone();
            let run: StoreOp = match op {
                TagOp::Kind(k) => edit(Box::new(move |e| e.kind = Some(k))),
                TagOp::Side(v) => edit(Box::new(move |e| (e.side, e.number) = (Some(v), Some(0)))),
                TagOp::Number(n) => edit(Box::new(move |e| e.number = Some(n))),
                TagOp::Comment(c) => edit(Box::new(move |e| e.comment = Some(c))),
                TagOp::Outcome(o) => edit(Box::new(move |e| {
                    if o != "fehlwurf" {
                        (e.shooter, e.xy, e.corner) = (0, None, 0);
                    }
                    e.outcome = o;
                })),
                TagOp::Time(f, v) => {
                    let (a, b, c) = match f {
                        Field::Start => (Some(v), None, None),
                        Field::Anchor => (None, Some(v), None),
                        _ => (None, None, Some(v)),
                    };
                    Box::new(move |st: &mut Store| st.set_times(&k2, a, b, c))
                }
                TagOp::Reset(f) => Box::new(move |st: &mut Store| st.reset_field(&k2, f).map_err(|e| e.0)),
                TagOp::ResetAll => Box::new(move |st: &mut Store| st.reset_all(&k2).map_err(|e| e.0)),
                TagOp::Delete => {
                    self.delete_scene_key(&key);
                    continue;
                }
                TagOp::Create | TagOp::Close => {
                    self.tagger = None;
                    continue;
                }
                TagOp::MoveReport(_) => continue,
            };
            if let Some(s) = self.edit_store(&key, run)
                && let Some(tg) = self.tagger.as_mut()
            {
                tg.span = (s.start_s, s.anchor_s, s.end_s);
                tg.hand.kind = s.kind.clone();
                tg.hand.side = s.side.clone();
                tg.hand.number = s.players.first().map_or(0, |p| p.number as i64);
                tg.hand.comment = s.comment.clone();
                tg.outcome = if s.kind == "ballverlust" {
                    s.detail.clone()
                } else {
                    String::new()
                };
            }
        }
    }

    fn delete_scene_key(&mut self, key: &str) {
        let title = self
            .scenes
            .iter()
            .find(|s| s.key == key)
            .map(|s| s.label())
            .unwrap_or_default();
        let key = key.to_string();
        self.edit_store(&key, |st| st.delete_own(&key).map_err(|e| e.0));
        self.tagger = None;
        self.selected = None;
        self.notify(&format!("Gelöscht: {title}"), false);
    }

    /// Creates the scene of the open window.
    fn create_tagged(&mut self) {
        let Some(tg) = self.tagger.take() else { return };
        let (a, t, b) = tg.span;
        let h = tg.hand.clone();
        let mut key = String::new();
        let Some(st) = self.store.as_mut() else { return };
        let mut res = st.tag_new(&h, a, t, b);
        if let Ok(k) = &res
            && h.kind == "ballverlust"
            && !tg.outcome.is_empty()
        {
            let o = tg.outcome.clone();
            if let Err(e) = st.change(k, |e| e.outcome = o) {
                res = Err(e);
            }
        }
        self.scenes = st.scenes();
        match res {
            Ok(k) => key = k,
            Err(e) => self.notify(&format!("Nicht gespeichert: {e}"), true),
        }
        if key.is_empty() {
            return;
        }
        self.last_tag = hb_scenes::Hand {
            comment: String::new(),
            ..h.clone()
        };
        (self.mark_in, self.mark_out) = (None, None);
        self.selected = Some(key.clone());
        if h.number > 0 {
            let p = (h.side.clone(), h.number as u32);
            if !h.side.is_empty() && !self.players.contains(&p) {
                self.players.push(p);
                self.players.sort();
            }
        }
        let label = self
            .scenes
            .iter()
            .find(|s| s.key == key)
            .map(|s| s.label())
            .unwrap_or_default();
        self.notify(&format!("Getaggt: {label}"), false);
    }

    /// The tag window: kind, team, number and note; when editing also the times, the marks
    /// of hand changes with their reset, and deleting own scenes.
    pub(super) fn tagger_ui(&mut self, ctx: &egui::Context) {
        let Some(tg) = &self.tagger else { return };
        let mut ops = Vec::new();
        let editing = tg.key.clone();
        let scene = editing
            .as_ref()
            .and_then(|k| self.scenes.iter().find(|s| &s.key == k))
            .cloned();
        if editing.is_some() && scene.is_none() {
            self.tagger = None;
            return;
        }
        let store = self.store.as_ref();
        let changed = editing
            .as_ref()
            .map(|k| store.map(|st| st.changed(k)).unwrap_or_default())
            .unwrap_or_default();
        let own = editing.as_ref().is_some_and(|k| store.is_some_and(|st| st.is_own(k)));
        let moved = editing
            .as_ref()
            .is_some_and(|k| store.is_some_and(|st| st.goal_moved(k)));
        let hand = tg.hand.clone();
        let outcome = tg.outcome.clone();
        let span = tg.span;
        // over the range on the timeline (it may cover the video), else top right
        let at = self.timeline.as_ref().map(|tl| {
            let x = tl.scale.x((span.0 + span.2) / 2.0);
            pos2(x, tl.rect.top() - 8.0)
        });
        let playhead = self.playhead;
        let mut nums = self.rosters.get(&hand.side).cloned().unwrap_or_default();
        if nums.is_empty() {
            nums = self
                .players
                .iter()
                .filter(|(s, _)| *s == hand.side)
                .map(|(_, n)| *n)
                .collect();
        }
        let near_goal = if editing.is_none() && hand.kind == "tor" {
            self.scenes
                .iter()
                .filter(|s| s.kind == "tor" && s.reported() && (s.anchor_s - span.1).abs() <= NEAR_REPORT_GOAL_S)
                .min_by(|a, b| (a.anchor_s - span.1).abs().total_cmp(&(b.anchor_s - span.1).abs()))
                .map(|s| (s.key.clone(), s.title.clone()))
        } else {
            None
        };
        let title = match &scene {
            Some(s) => format!("Bearbeiten · {}", s.title),
            None => "Neue Szene".to_string(),
        };
        let mark = |ui: &mut egui::Ui, f: Field, ops: &mut Vec<TagOp>| {
            if changed.contains(&f)
                && ui
                    .small_button("auto")
                    .on_hover_text("von Hand geändert · zurücksetzen")
                    .clicked()
            {
                ops.push(TagOp::Reset(f));
            }
        };
        let mut open = true;
        let win = egui::Window::new(title)
            .id(egui::Id::unique("tagger"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .movable(false)
            .fade_in(false)
            .fade_out(false)
            .default_width(330.0);
        let win = match at {
            Some(p) => win.pivot(Align2::CENTER_BOTTOM).fixed_pos(p).constrain(true),
            None => win.anchor(Align2::RIGHT_TOP, vec2(-356.0, 60.0)),
        };
        win.show(ctx, |ui| {
            ui.label(egui::RichText::new("ART").size(11.0).color(MUTED));
            ui.horizontal_wrapped(|ui| {
                for (k, l) in TAG_KINDS {
                    if ui.selectable_label(hand.kind == k, l).clicked() && hand.kind != k {
                        ops.push(TagOp::Kind(k.into()));
                    }
                }
                mark(ui, Field::Kind, &mut ops);
            });
            if hand.kind == "ballverlust" {
                ui.add_space(2.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(egui::RichText::new("FEHLERART").size(11.0).color(MUTED));
                    for (k, l, key) in model::OUTCOMES {
                        if ui
                            .selectable_label(outcome == k, l)
                            .on_hover_text(format!("Taste {key}"))
                            .clicked()
                        {
                            ops.push(TagOp::Outcome(if outcome == k { String::new() } else { k.into() }));
                        }
                    }
                    if ui.selectable_label(outcome.is_empty(), "offen").clicked() && !outcome.is_empty() {
                        ops.push(TagOp::Outcome(String::new()));
                    }
                });
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("TEAM").size(11.0).color(MUTED));
                for (v, l) in [("heim", "Heim"), ("gast", "Gast"), ("", "ohne")] {
                    if ui.selectable_label(hand.side == v, l).clicked() && hand.side != v {
                        ops.push(TagOp::Side(v.into()));
                    }
                }
                mark(ui, Field::Side, &mut ops);
            });
            if !hand.side.is_empty() {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("NUMMER").size(11.0).color(MUTED));
                    if ui.selectable_label(hand.number == 0, "keine").clicked() && hand.number != 0 {
                        ops.push(TagOp::Number(0));
                    }
                    mark(ui, Field::Number, &mut ops);
                });
                let role = if hand.side == "heim" { Role::Home } else { Role::Guest };
                egui::Grid::new("tag_numbers").spacing(vec2(2.0, 2.0)).show(ui, |ui| {
                    for (i, n) in nums.iter().enumerate() {
                        if ui
                            .add(team_button(&n.to_string(), role, hand.number == *n as i64, 32.0))
                            .clicked()
                        {
                            ops.push(TagOp::Number(*n as i64));
                        }
                        if i % 8 == 7 {
                            ui.end_row();
                        }
                    }
                });
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("NOTIZ").size(11.0).color(MUTED));
                mark(ui, Field::Comment, &mut ops);
            });
            let id = egui::Id::unique("tag_comment");
            let mut text: String = ui.data(|d| d.get_temp(id)).unwrap_or_else(|| hand.comment.clone());
            let r = ui.add(
                egui::TextEdit::singleline(&mut text)
                    .desired_width(f32::INFINITY)
                    .hint_text("z. B. Abwehr zu passiv"),
            );
            if r.changed() {
                ui.data_mut(|d| d.insert_temp(id, text.clone()));
            }
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if (r.lost_focus() || enter) && text != hand.comment {
                ops.push(TagOp::Comment(text.clone()));
            }
            // Enter in the note of a new scene creates it, as Enter elsewhere in the window
            if enter && scene.is_none() {
                ops.push(TagOp::Create);
            }
            if !r.has_focus() && !r.changed() {
                ui.data_mut(|d| d.remove::<String>(id));
            }
            ui.add_space(6.0);
            ui.separator();
            let rows = [
                ("Beginn", Field::Start, span.0),
                ("Moment", Field::Anchor, span.1),
                ("Ende", Field::End, span.2),
            ];
            if editing.is_some() {
                egui::Grid::new("tag_times").spacing(vec2(4.0, 4.0)).show(ui, |ui| {
                    for (label, f, v) in rows {
                        ui.label(label);
                        ui.label(egui::RichText::new(model::fmt_time(v)).font(theme::display(15.0)));
                        if ui.small_button("−0,5 s").clicked() {
                            ops.push(TagOp::Time(f, v - 0.5));
                        }
                        if ui.small_button("+0,5 s").clicked() {
                            ops.push(TagOp::Time(f, v + 0.5));
                        }
                        if ui
                            .small_button("= Abspielkopf")
                            .on_hover_text(model::fmt_time(playhead))
                            .clicked()
                        {
                            ops.push(TagOp::Time(f, playhead));
                        }
                        mark(ui, f, &mut ops);
                        ui.end_row();
                    }
                });
                if let Some(s) = &scene
                    && s.reported()
                {
                    ui.label(
                        egui::RichText::new("Statistik zählt nach Spielbericht")
                            .size(11.0)
                            .color(MUTED),
                    );
                }
                if moved {
                    ui.label(
                        egui::RichText::new("Tor verschoben · „Analyse fortsetzen“ sucht die Tore neu")
                            .size(11.0)
                            .color(REVIEW),
                    );
                }
                ui.horizontal(|ui| {
                    if !changed.is_empty() && ui.button("Alles zurücksetzen").clicked() {
                        ops.push(TagOp::ResetAll);
                    }
                    if own && ui.button("Löschen").clicked() {
                        ops.push(TagOp::Delete);
                    }
                    if ui.button("Fertig").clicked() {
                        ops.push(TagOp::Close);
                    }
                });
            } else {
                ui.label(format!(
                    "{} – {} · Moment {}",
                    model::fmt_time(span.0),
                    model::fmt_time(span.2),
                    model::fmt_time(span.1)
                ));
                if let Some((k, t)) = &near_goal {
                    ui.label(
                        egui::RichText::new(format!("Berichtstor in der Nähe: {t}"))
                            .size(11.0)
                            .color(REVIEW),
                    );
                    if ui.button("Stattdessen das Berichtstor hierher verschieben").clicked() {
                        ops.push(TagOp::MoveReport(k.clone()));
                    }
                }
                ui.horizontal(|ui| {
                    if ui.button("Anlegen (Enter)").clicked() {
                        ops.push(TagOp::Create);
                    }
                    if ui.button("Abbrechen (Esc)").clicked() {
                        ops.push(TagOp::Close);
                    }
                });
            }
        });
        if !open {
            ops.push(TagOp::Close);
        }
        if !ops.is_empty() {
            self.apply_tag_ops(ops);
        }
    }
}
