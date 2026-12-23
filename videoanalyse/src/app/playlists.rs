//! The PLAYLISTS tab: collections of scenes for the team meeting, played in a row or cut to a
//! video with `hb clips --keys`.

use super::*;
use crate::playlists::{self as pl, Entry, Playlist};

/// A running export (`hb clips`).
pub(super) struct Export {
    job: crate::hb::Job,
    last: String,
    name: String,
}

impl SpielwerkApp {
    pub(super) fn load_playlists(&mut self) {
        match pl::load(&self.run.dir) {
            Ok(p) => self.playlists = p,
            Err(e) => self.notify(&e, true),
        }
    }

    /// Marks the playlists changed; they are written with "Speichern".
    fn mark_playlists(&mut self) {
        self.playlists_dirty = true;
    }

    /// L: adds the chosen scene (else the one at the playhead) to the active playlist.
    pub(super) fn add_to_playlist(&mut self, key: Option<String>) {
        let Some(key) = key.or_else(|| self.selected.clone()).or_else(|| self.target_scene()) else {
            self.notify("Keine Szene am Abspielkopf", false);
            return;
        };
        if self.playlists.is_empty() {
            self.playlists.push(Playlist {
                name: pl::new_name(&self.playlists),
                entries: vec![],
            });
            self.pl_active = 0;
        }
        let i = self.pl_active.min(self.playlists.len() - 1);
        let title = self
            .scenes
            .iter()
            .find(|s| s.key == key)
            .map(|s| s.label())
            .unwrap_or_default();
        let p = &mut self.playlists[i];
        if p.entries.iter().any(|e| e.key == key) {
            let msg = format!("Schon in „{}“: {title}", p.name);
            self.notify(&msg, false);
            return;
        }
        p.entries.push(Entry {
            key,
            note: String::new(),
        });
        let msg = format!("In „{}“ ({}): {title}", p.name, p.entries.len());
        self.mark_playlists();
        self.notify(&msg, false);
    }

    /// The scene of entry `i` of the active playlist.
    fn entry_scene(&self, i: usize) -> Option<&Scene> {
        let p = self.playlists.get(self.pl_active)?;
        let k = &p.entries.get(i)?.key;
        self.scenes.iter().find(|s| &s.key == k)
    }

    fn play_entry(&mut self, i: usize) {
        if let Some(t) = self.entry_scene(i).map(|s| s.start_s) {
            self.pl_play = Some(i);
            self.seek(t);
            self.playing = true;
        }
    }

    /// While a playlist plays: at the end of a scene on to the next entry, after the last stop.
    pub(super) fn follow_playlist(&mut self) {
        let Some(i) = self.pl_play else { return };
        let Some(s) = self.entry_scene(i) else {
            self.pl_play = None;
            return;
        };
        if self.playhead < s.end_s {
            return;
        }
        let scenes = &self.scenes;
        let next = self
            .playlists
            .get(self.pl_active)
            .and_then(|p| pl::next_entry(p, i, |k| scenes.iter().any(|s| s.key == k)));
        match next {
            Some(j) => self.play_entry(j),
            None => {
                self.pl_play = None;
                self.playing = false;
                self.notify("Playlist zu Ende", false);
            }
        }
    }

    /// Line over the video while a playlist plays.
    pub(super) fn playlist_banner(&self) -> Option<String> {
        let i = self.pl_play?;
        let p = self.playlists.get(self.pl_active)?;
        let e = p.entries.get(i)?;
        let mut t = format!("{} · {}/{}", p.name, i + 1, p.entries.len());
        if !e.note.is_empty() {
            t += &format!(" · {}", e.note);
        }
        Some(t)
    }

    pub(super) fn start_export(&mut self, ctx: &egui::Context) {
        let Some(p) = self.playlists.get(self.pl_active) else {
            return;
        };
        let keys: Vec<String> = p
            .entries
            .iter()
            .filter(|e| self.scenes.iter().any(|s| s.key == e.key))
            .map(|e| e.key.clone())
            .collect();
        if keys.is_empty() {
            self.notify("Die Playlist ist leer", false);
            return;
        }
        let stem: String = p
            .name
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { '_' })
            .collect();
        let out = self.run.dir.join("clips").join(format!("playlist_{stem}.mp4"));
        let args = vec![
            "clips".to_string(),
            "--run".into(),
            self.run.dir.to_string_lossy().into_owned(),
            "--keys".into(),
            keys.join(","),
            "--out".into(),
            out.to_string_lossy().into_owned(),
        ];
        let name = p.name.clone();
        match crate::hb::Job::start(&crate::hb::find_hb(), &args, ctx.clone()) {
            Ok(job) => {
                self.pl_export = Some(Export {
                    job,
                    last: String::new(),
                    name,
                });
                self.notify("Video wird geschnitten …", false);
            }
            Err(e) => self.notify(&format!("Export: {e}"), true),
        }
    }

    pub(super) fn poll_export(&mut self, ctx: &egui::Context) {
        let Some(x) = self.pl_export.as_mut() else { return };
        if let Some(l) = x.job.rx.try_iter().last() {
            x.last = l;
        }
        let Some(res) = x.job.poll() else {
            ctx.request_repaint_after(std::time::Duration::from_millis(300));
            return;
        };
        let x = self.pl_export.take().unwrap();
        match res {
            Ok(()) => self.notify(&format!("„{}“ exportiert: {}", x.name, x.last), false),
            Err(e) => self.notify(&format!("Export: {}", if x.last.is_empty() { e } else { x.last }), true),
        }
    }

    pub(super) fn playlists_ui(&mut self, ui: &mut egui::Ui) {
        ui.add_space(6.0);
        let mut changed = false;
        ui.horizontal_wrapped(|ui| {
            for i in 0..self.playlists.len() {
                let on = i == self.pl_active;
                let name = self.playlists[i].name.clone();
                if ui
                    .selectable_label(on, egui::RichText::new(&name).font(theme::display(15.0)))
                    .clicked()
                    && !on
                {
                    self.pl_active = i;
                    self.pl_play = None;
                    self.pl_rename = None;
                }
            }
            if ui.button("+ Neu").on_hover_text("neue Playlist").clicked() {
                let name = pl::new_name(&self.playlists);
                self.playlists.push(Playlist {
                    name: name.clone(),
                    entries: vec![],
                });
                self.pl_active = self.playlists.len() - 1;
                self.pl_rename = Some(name);
                changed = true;
            }
        });
        if self.playlists.is_empty() {
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new(
                    "Noch keine Playlist. Szenen für die Besprechung sammeln: in der Liste Rechtsklick → \
                     „Zur Playlist“, oder Taste L an der Szene. Die Playlist entsteht dabei von selbst.",
                )
                .color(MUTED),
            );
            if changed {
                self.mark_playlists();
            }
            return;
        }
        self.pl_active = self.pl_active.min(self.playlists.len() - 1);
        let i = self.pl_active;
        ui.add_space(6.0);
        // name: shown, or edited
        if let Some(mut name) = self.pl_rename.clone() {
            ui.horizontal(|ui| {
                let r = ui.add(egui::TextEdit::singleline(&mut name).desired_width(200.0));
                if r.changed() {
                    self.pl_rename = Some(name.clone());
                }
                let done = ui.button("OK").clicked() || (r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)));
                if done {
                    let n = name.trim();
                    if !n.is_empty() {
                        self.playlists[i].name = n.to_string();
                        changed = true;
                    }
                    self.pl_rename = None;
                }
                if !done && self.pl_rename.is_some() && !r.has_focus() && !r.lost_focus() {
                    r.request_focus();
                }
            });
        } else {
            let p = &self.playlists[i];
            let dur: f64 = p
                .entries
                .iter()
                .filter_map(|e| self.scenes.iter().find(|s| s.key == e.key))
                .map(|s| s.end_s - s.start_s)
                .sum();
            let n = p.entries.len();
            let name = p.name.to_uppercase();
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(name).font(theme::display(18.0)).color(INK));
                ui.label(
                    egui::RichText::new(format!(
                        "{n} Clip{} · {}:{:02} min",
                        if n == 1 { "" } else { "s" },
                        dur as u64 / 60,
                        dur as u64 % 60
                    ))
                    .size(11.0)
                    .color(MUTED),
                );
            });
            ui.horizontal(|ui| {
                if ui.small_button("umbenennen").clicked() {
                    self.pl_rename = Some(self.playlists[i].name.clone());
                }
                if ui
                    .small_button("löschen")
                    .on_hover_text("Playlist löschen (die Szenen bleiben)")
                    .clicked()
                {
                    self.playlists.remove(i);
                    self.pl_active = 0;
                    self.pl_play = None;
                    changed = true;
                }
            });
        }
        if self.playlists.is_empty() {
            self.mark_playlists();
            return;
        }
        ui.add_space(4.0);
        let ctx = ui.ctx().clone();
        ui.horizontal(|ui| {
            if self.pl_play.is_some() {
                if ui.button("Stopp").clicked() {
                    self.pl_play = None;
                    self.playing = false;
                }
            } else if ui
                .button("Abspielen")
                .on_hover_text("alle Clips der Reihe nach")
                .clicked()
            {
                let scenes = &self.scenes;
                if let Some(j) = (0..self.playlists[i].entries.len())
                    .find(|&j| scenes.iter().any(|s| s.key == self.playlists[i].entries[j].key))
                {
                    self.play_entry(j);
                }
            }
            let busy = self.pl_export.is_some();
            if ui
                .add_enabled(
                    !busy,
                    egui::Button::new(if busy { "schneidet …" } else { "Als Video exportieren" }),
                )
                .on_hover_text("ein Video mit Kapiteln in RUN/clips/ (hb clips)")
                .clicked()
            {
                self.request(Leave::Export, &ctx);
            }
        });
        ui.add_space(6.0);
        let mut op: Option<(usize, i32)> = None;
        let mut remove = None;
        let mut jump = None;
        let mut note: Option<(usize, String)> = None;
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .id_salt("pl_entries")
            .show(ui, |ui| {
                let n = self.playlists[i].entries.len();
                if n == 0 {
                    ui.label(
                        egui::RichText::new("Leer: Szenen mit L oder Rechtsklick in der Liste hinzufügen.")
                            .color(MUTED),
                    );
                }
                for j in 0..n {
                    let e = self.playlists[i].entries[j].clone();
                    let s = self.scenes.iter().find(|s| s.key == e.key);
                    let playing = self.pl_play == Some(j);
                    egui::Frame::new()
                        .fill(if playing { INK } else { PAPER })
                        .corner_radius(6)
                        .inner_margin(egui::Margin::symmetric(8, 5))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            let fg = if playing { WHITE } else { INK };
                            ui.horizontal(|ui| {
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui.small_button("×").on_hover_text("aus der Playlist nehmen").clicked() {
                                        remove = Some(j);
                                    }
                                    if ui.small_button("ab").on_hover_text("nach unten").clicked() {
                                        op = Some((j, 1));
                                    }
                                    if ui.small_button("auf").on_hover_text("nach oben").clicked() {
                                        op = Some((j, -1));
                                    }
                                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                        ui.label(egui::RichText::new(format!("{}.", j + 1)).color(MUTED));
                                        match s {
                                            Some(s) => {
                                                let when = if s.game_time.is_empty() {
                                                    model::fmt_time(s.start_s)
                                                } else {
                                                    s.game_time.clone()
                                                };
                                                ui.label(
                                                    egui::RichText::new(when)
                                                        .font(theme::display(15.0))
                                                        .color(if playing { ACCENT } else { INK }),
                                                );
                                                let r = ui.add(
                                                    egui::Label::new(
                                                        egui::RichText::new(s.label()).size(13.0).color(fg),
                                                    )
                                                    .truncate()
                                                    .sense(Sense::click()),
                                                );
                                                if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                                    jump = Some(j);
                                                }
                                            }
                                            None => {
                                                ui.label(egui::RichText::new("Szene fehlt").color(REVIEW))
                                                    .on_hover_text(format!(
                                                        "{} gibt es nach dem letzten Lauf nicht mehr",
                                                        e.key
                                                    ));
                                            }
                                        }
                                    });
                                });
                            });
                            let mut text = e.note.clone();
                            let r = ui.add(
                                egui::TextEdit::singleline(&mut text)
                                    .id(egui::Id::unique(("pl_note", i, &e.key)))
                                    .desired_width(f32::INFINITY)
                                    .hint_text("Notiz für die Besprechung"),
                            );
                            // stored at the entry with every key, so reordering cannot move it
                            if r.changed() {
                                note = Some((j, text));
                            }
                        });
                    ui.add_space(4.0);
                }
            });
        if let Some((j, t)) = note {
            self.playlists[i].entries[j].note = t;
            changed = true;
        }
        if let Some((j, d)) = op
            && pl::shift(&mut self.playlists[i], j, d)
        {
            self.pl_play = None;
            changed = true;
        }
        if let Some(j) = remove {
            self.playlists[i].entries.remove(j);
            self.pl_play = None;
            changed = true;
        }
        if changed {
            self.mark_playlists();
        }
        if let Some(t) = jump.and_then(|j| self.entry_scene(j)).map(|s| s.start_s) {
            self.seek(t);
        }
    }
}
