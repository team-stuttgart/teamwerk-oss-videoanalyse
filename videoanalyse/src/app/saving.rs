//! Saving on request: the viewer keeps every change in memory (scene edits, hand numbers,
//! playlists) until "Speichern" or ⌘S / Ctrl+S; "Verwerfen" reloads what is on disk. Closing
//! the window, going back to the games list and steps that read the files ask first.

use super::*;

/// A way out (or a step) that needs the changes saved or dropped first.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Leave {
    /// closing the window
    Close,
    /// "‹ Spiele"
    Back,
    /// playlist export (`hb clips` reads scenes.json)
    Export,
}

impl SpielwerkApp {
    /// Whether anything is changed and not yet written.
    pub(super) fn unsaved(&self) -> bool {
        self.store.as_ref().is_some_and(|s| s.is_dirty()) || self.labels_dirty || self.playlists_dirty
    }

    /// Writes all changes; false (with a message) when a file could not be written.
    pub(super) fn save_all(&mut self) -> bool {
        let mut errs = Vec::new();
        if let Some(st) = self.store.as_mut()
            && st.is_dirty()
            && let Err(e) = st.write()
        {
            errs.push(e.0);
        }
        if self.labels_dirty {
            match crate::tracks::save_labels(&self.run.dir, &self.labels) {
                Ok(()) => self.labels_dirty = false,
                Err(e) => errs.push(e),
            }
        }
        if self.playlists_dirty {
            match crate::playlists::save(&self.run.dir, &self.playlists) {
                Ok(()) => self.playlists_dirty = false,
                Err(e) => errs.push(e),
            }
        }
        if errs.is_empty() {
            self.notify("Gespeichert", false);
            true
        } else {
            self.notify(&format!("Nicht gespeichert: {}", errs.join(" · ")), true);
            false
        }
    }

    /// Drops all changes: scenes, playlists and hand numbers come again from disk (the
    /// tracks too, since hand numbers are applied to them).
    pub(super) fn discard_all(&mut self, ctx: &egui::Context) {
        let labels = self.labels_dirty;
        self.load_store();
        self.load_playlists();
        self.pl_active = self.pl_active.min(self.playlists.len().saturating_sub(1));
        self.playlists_dirty = false;
        self.labels_dirty = false;
        if labels {
            self.labels.clear();
            self.load_tracks(ctx);
        }
        self.notify("Änderungen verworfen", false);
    }

    /// Goes `to`, or asks first when something is unsaved.
    pub(super) fn request(&mut self, to: Leave, ctx: &egui::Context) {
        if self.unsaved() {
            self.leave = Some(to);
        } else {
            self.go(to, ctx);
        }
    }

    fn go(&mut self, to: Leave, ctx: &egui::Context) {
        match to {
            Leave::Close => {
                self.may_close = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Leave::Back => self.back = true,
            Leave::Export => self.start_export(ctx),
        }
    }

    /// ⌘S / Ctrl+S and the close button of the window.
    pub(super) fn save_keys(&mut self, ctx: &egui::Context) {
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, Key::S)) && self.unsaved() {
            self.save_all();
        }
        if ctx.input(|i| i.viewport().close_requested()) && !self.may_close && self.shot.is_none() && self.unsaved() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.leave = Some(Leave::Close);
        }
    }

    /// The question before leaving: save, drop or stay.
    pub(super) fn leave_dialog(&mut self, ctx: &egui::Context) {
        let Some(to) = self.leave else { return };
        let needs_files = matches!(to, Leave::Export);
        let mut choice: Option<bool> = None; // Some(true) save, Some(false) drop
        let mut cancel = false;
        let modal = egui::Modal::new(egui::Id::unique("unsaved_leave")).show(ctx, |ui| {
            ui.set_width(440.0);
            ui.label(
                egui::RichText::new("ÄNDERUNGEN SPEICHERN?")
                    .font(theme::display(20.0))
                    .color(INK),
            );
            ui.add_space(4.0);
            ui.label(match to {
                Leave::Close | Leave::Back => "Es gibt ungespeicherte Änderungen.",
                Leave::Export => "Der Export liest die gespeicherten Szenen. Erst speichern?",
            });
            ui.label(egui::RichText::new(self.unsaved_what()).size(12.0).color(MUTED));
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                let save = if needs_files {
                    "Speichern und fortfahren"
                } else {
                    "Speichern"
                };
                if ui.add(egui::Button::new(egui::RichText::new(save).strong())).clicked() {
                    choice = Some(true);
                }
                if !needs_files && ui.button("Verwerfen").clicked() {
                    choice = Some(false);
                }
                if ui.button("Abbrechen").clicked() {
                    cancel = true;
                }
            });
        });
        if modal.should_close() || cancel {
            self.leave = None;
            return;
        }
        match choice {
            Some(true) => {
                self.leave = None;
                if self.save_all() {
                    self.go(to, ctx);
                }
            }
            Some(false) => {
                self.leave = None;
                self.discard_all(ctx);
                self.go(to, ctx);
            }
            None => {}
        }
    }

    /// What is unsaved, in words.
    fn unsaved_what(&self) -> String {
        let mut v = Vec::new();
        if self.store.as_ref().is_some_and(|s| s.is_dirty()) {
            v.push("Szenen");
        }
        if self.labels_dirty {
            v.push("Rückennummern");
        }
        if self.playlists_dirty {
            v.push("Playlists");
        }
        format!("Geändert: {}", v.join(", "))
    }

    /// Header part left of VIDEO | AUSWERTUNG: "Speichern" (in the review colour) and "Verwerfen";
    /// `right` is the x it ends at. Returns its width (0 when nothing is unsaved).
    pub(super) fn save_header(&mut self, ui: &mut egui::Ui, right: f32) -> f32 {
        if !self.unsaved() {
            return 0.0;
        }
        let rect = ui.max_rect();
        let mut x = right;
        let mut clicked = None;
        for (label, save) in [("VERWERFEN", false), ("SPEICHERN", true)] {
            let g = ui
                .painter()
                .layout_no_wrap(label.to_string(), theme::display(15.0), INK);
            let w = g.size().x + 22.0;
            let r = Rect::from_min_size(pos2(x - w, rect.top() + 11.0), vec2(w, 26.0));
            let resp = ui.interact(r, ui.scope_id().with(("save", label)), Sense::click());
            let (fill, ink) = match (save, resp.hovered()) {
                (true, false) => (REVIEW, WHITE),
                (true, true) => (REVIEW.gamma_multiply(0.85), WHITE),
                (false, h) => (egui::Color32::from_gray(if h { 70 } else { 45 }), WHITE),
            };
            let p = ui.painter();
            p.rect_filled(r, 4.0, fill);
            p.text(r.center(), Align2::CENTER_CENTER, label, theme::display(15.0), ink);
            let hint = if save {
                format!("Ungespeichert · {} · alle schreiben (⌘S / Strg+S)", self.unsaved_what())
            } else {
                "Änderungen verwerfen, gespeicherten Stand neu laden".to_string()
            };
            if resp
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(hint)
                .clicked()
            {
                clicked = Some(save);
            }
            x = r.left() - 6.0;
        }
        let width = right - x;
        let ctx = ui.ctx().clone();
        match clicked {
            Some(true) => {
                self.save_all();
            }
            Some(false) => self.discard_all(&ctx),
            None => {}
        }
        width
    }
}
