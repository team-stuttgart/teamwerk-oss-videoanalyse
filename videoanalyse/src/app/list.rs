//! The SZENEN tab: one row per attack with its result and the scenes in it, or all scenes.

use super::*;
use crate::model::PossRow;

/// Colour of an attack result badge.
fn result_color(r: &str) -> egui::Color32 {
    match r {
        "tor" => ACCENT,
        "7m" => egui::Color32::from_rgb(20, 184, 166),
        "strafe" => theme::kind_color("strafe"),
        "fehlwurf" => egui::Color32::from_rgb(245, 158, 11),
        "technischer_fehler" | "stuermerfoul" => egui::Color32::from_rgb(100, 116, 139),
        "ballverlust" => egui::Color32::from_rgb(203, 213, 225),
        _ => LINE,
    }
}

/// A chip that can be clicked; returns its response.
fn chip_button(ui: &mut egui::Ui, text: &str, on: bool, fill_on: egui::Color32) -> egui::Response {
    let g = ui.painter().layout_no_wrap(text.to_string(), theme::display(14.0), INK);
    let (r, resp) = ui.allocate_exact_size(g.size() + vec2(22.0, 8.0), Sense::click());
    let (fill, fg) = if on {
        (fill_on, theme::on(fill_on))
    } else {
        (PAPER, MUTED)
    };
    theme::chip(
        ui.painter(),
        pos2(r.left() + 2.0, r.center().y),
        text,
        theme::display(14.0),
        fill,
        fg,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Left column of a row: game time, else video time.
fn when(s: &Scene) -> String {
    if s.game_time.is_empty() {
        let v = s.start_s.max(0.0) as u64;
        format!("{}:{:02}", v / 60, v % 60)
    } else {
        s.game_time.clone()
    }
}

impl SpielwerkApp {
    /// Chip of a selection from the matrix or the report, with "aufheben".
    fn selection_chip(&mut self, ui: &mut egui::Ui) {
        let label = if let Some((side, r, c)) = &self.filter.cell {
            Some(format!(
                "{} · {} × {}",
                if side == "heim" { "Heim" } else { "Gast" },
                model::MATRIX_ROWS[*r].1,
                model::MATRIX_COLS[*c].1
            ))
        } else {
            self.filter.only.as_ref().map(|(l, k)| format!("{l} · {}", k.len()))
        };
        let Some(label) = label else { return };
        ui.add_space(6.0);
        let txt = format!("{label}   × aufheben");
        if chip_button(ui, &txt, true, ACCENT)
            .on_hover_text("Auswahl aufheben")
            .clicked()
        {
            self.filter.cell = None;
            self.filter.only = None;
        }
    }

    /// Start times of the rows J/K step through: attacks and single scenes in the list by
    /// attacks, else the shown scenes.
    pub(super) fn list_starts(&self) -> Vec<f64> {
        if self.list_attacks && self.tab == 0 {
            model::possessions(&self.scenes, &self.filter, &self.poss)
                .iter()
                .map(|r| r.head.start_s)
                .collect()
        } else {
            self.scenes
                .iter()
                .filter(|s| self.filter.shows(s))
                .map(|s| s.start_s)
                .collect()
        }
    }

    /// Next (or previous) row start from the playhead, as J/K.
    pub(super) fn step(&self, forward: bool) -> Option<f64> {
        model::step_from(&self.list_starts(), self.playhead, forward)
    }

    pub(super) fn scene_list(&mut self, ui: &mut egui::Ui) {
        self.selection_chip(ui);
        if self.run.scenes.is_none() {
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new("Keine Szenenliste in diesem Run. Erst die Analyse laufen lassen.").color(MUTED),
            );
            return;
        }
        ui.add_space(4.0);
        // view and review
        ui.horizontal(|ui| {
            if chip_button(ui, "Angriffe", self.list_attacks, INK)
                .on_hover_text("eine Zeile je Angriff mit Ergebnis")
                .clicked()
            {
                self.list_attacks = true;
            }
            if chip_button(ui, "Alle Szenen", !self.list_attacks, INK).clicked() {
                self.list_attacks = false;
            }
            let open = model::open_reviews(&self.scenes);
            if chip_button(ui, &format!("Prüfen {open}"), self.filter.review_only, REVIEW)
                .on_hover_text("nur offene Prüfszenen · N springt zur nächsten · B bestätigen · X verwerfen")
                .clicked()
            {
                self.filter.review_only = !self.filter.review_only;
            }
        });
        ui.add_space(2.0);
        ui.horizontal_wrapped(|ui| {
            if self.list_attacks {
                for (v, l) in [(None, "beide"), (Some("heim"), "Heim"), (Some("gast"), "Gast")] {
                    let on = self.poss.side.as_deref() == v;
                    let fill = match v {
                        Some("heim") => theme::home(),
                        Some("gast") => theme::guest(),
                        _ => INK,
                    };
                    if chip_button(ui, l, on, fill).clicked() {
                        self.poss.side = v.map(String::from);
                    }
                }
                let cur = self.poss.result.as_deref().map_or("Ergebnis", model::result_label);
                egui::ComboBox::from_id_salt("poss_result")
                    .selected_text(cur)
                    .width(96.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.poss.result, None, "alle Ergebnisse");
                        for (k, l) in model::RESULTS {
                            ui.selectable_value(&mut self.poss.result, Some(k.to_string()), l);
                        }
                    });
            }
            let n_on = KINDS.iter().filter(|(k, _)| self.filter.is_on(k)).count();
            let txt = if n_on + usize::from(self.list_attacks && !self.filter.is_on("angriff")) >= KINDS.len() {
                "Arten".to_string()
            } else {
                format!("Arten {n_on}")
            };
            let mut toggle = None;
            ui.menu_button(txt, |ui| {
                for (kind, label) in KINDS {
                    if kind == "angriff" && self.list_attacks {
                        continue;
                    }
                    let mut on = self.filter.is_on(kind);
                    let n = model::count(&self.scenes, kind);
                    if ui.checkbox(&mut on, format!("{label} ({n})")).changed() {
                        toggle = Some(kind);
                    }
                }
            })
            .response
            .on_hover_text("welche Szenenarten die Liste und J/K zeigen");
            if let Some(k) = toggle {
                self.filter.toggle(k);
            }
        });
        ui.add(
            egui::Label::new(
                egui::RichText::new(
                    "Zeitleiste: ziehen = neue Szene · Szene ziehen = verschieben · Doppelklick = bearbeiten",
                )
                .size(11.0)
                .color(MUTED),
            )
            .wrap(),
        )
        .on_hover_text(
            "Tasten: S neue Szene am Abspielkopf · I/O Anfang/Ende markieren · E bearbeiten · \
             M gewählte Szene hierher · Entf eigene Szene löschen · L zur Playlist",
        );
        ui.add_space(6.0);
        let editing = self.tagger.as_ref().and_then(|t| t.key.as_ref());
        let t = self.playhead;
        let cur_key = editing
            .and_then(|k| self.scenes.iter().find(|s| &s.key == k))
            .or_else(|| model::current(&self.scenes, &self.filter, t))
            .map(|s| s.key.clone());
        let mut jump = None;
        let mut pick = None;
        let mut fold = None;
        let mut add: Option<String> = None;
        let pl_name = self
            .playlists
            .get(self.pl_active)
            .map_or("neue Playlist".to_string(), |p| format!("„{}“", p.name));
        let menu = |resp: &egui::Response, key: &str, add: &mut Option<String>| {
            resp.context_menu(|ui| {
                if ui.button(format!("Zur Playlist {pl_name} (L)")).clicked() {
                    *add = Some(key.to_string());
                    ui.close();
                }
            });
        };
        if self.list_attacks {
            let rows = model::possessions(&self.scenes, &self.filter, &self.poss);
            // the row the playhead is in (attack or single)
            let here = rows
                .iter()
                .rposition(|r| r.head.start_s <= t && t <= r.head.end_s.max(r.head.start_s + 0.5))
                .map(|i| rows[i].head.key.clone());
            let follow = here.is_some() && here != self.scrolled_key;
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                if rows.is_empty() {
                    ui.label(egui::RichText::new("Keine Angriffe für diese Auswahl").color(MUTED));
                }
                for r in &rows {
                    let is_here = here.as_ref() == Some(&r.head.key);
                    let open =
                        r.result.is_some() && !r.children.is_empty() && (is_here != self.toggled.contains(&r.head.key));
                    let (resp, arrow) = self.attack_row(ui, r, is_here, open, follow && is_here);
                    menu(&resp, &r.head.key, &mut add);
                    if arrow {
                        fold = Some(r.head.key.clone());
                    } else if resp.clicked() {
                        jump = Some(r.head.start_s);
                        pick = Some(r.head.key.clone());
                    }
                    if open {
                        for c in &r.children {
                            let active = cur_key.as_ref() == Some(&c.key) && !is_here_only(r, &cur_key);
                            let resp = self.scene_row(ui, c, active, 32.0, 14.0, false);
                            menu(&resp, &c.key, &mut add);
                            if resp.clicked() {
                                jump = Some(c.start_s);
                                pick = Some(c.key.clone());
                            }
                        }
                    }
                }
            });
            self.scrolled_key = here;
        } else {
            let follow = cur_key.is_some() && cur_key != self.scrolled_key;
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                let shown: Vec<Scene> = self.scenes.iter().filter(|s| self.filter.shows(s)).cloned().collect();
                for s in &shown {
                    let active = cur_key.as_ref() == Some(&s.key);
                    let resp = self.scene_row(ui, s, active, 46.0, 0.0, follow && active);
                    menu(&resp, &s.key, &mut add);
                    if resp.clicked() {
                        jump = Some(s.start_s);
                        pick = Some(s.key.clone());
                    }
                }
            });
            self.scrolled_key = cur_key;
        }
        if let Some(k) = fold
            && !self.toggled.remove(&k)
        {
            self.toggled.insert(k);
        }
        if let Some(t) = jump {
            self.seek(t);
        }
        if pick.is_some() {
            self.selected = pick;
        }
        if add.is_some() {
            self.add_to_playlist(add);
        }
    }

    /// One attack (or a single scene outside attacks); returns the row and whether the
    /// fold arrow was clicked.
    fn attack_row(
        &self,
        ui: &mut egui::Ui,
        r: &PossRow,
        here: bool,
        open: bool,
        scroll: bool,
    ) -> (egui::Response, bool) {
        let Some(res) = r.result else {
            return (self.scene_row(ui, r.head, here, 40.0, 0.0, scroll), false);
        };
        let a = r.head;
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::click());
        if scroll {
            ui.scroll_to_rect(rect, Some(egui::Align::Center));
        }
        let p = ui.painter();
        let chosen = self.selected.as_ref() == Some(&a.key);
        p.rect_filled(
            rect,
            4.0,
            if here {
                INK
            } else if resp.hovered() {
                PAPER
            } else {
                WHITE
            },
        );
        let team = if a.side == "heim" {
            theme::home()
        } else {
            theme::guest()
        };
        p.rect_filled(Rect::from_min_size(rect.min, vec2(5.0, rect.height())), 0.0, team);
        let fg = if here {
            WHITE
        } else if a.rejected() {
            MUTED
        } else {
            INK
        };
        let tcol = if here { ACCENT } else { INK };
        let g = theme::elided(p, &when(a), theme::display(17.0), tcol, 54.0);
        p.galley(pos2(rect.left() + 12.0, rect.center().y - g.size().y / 2.0), g, tcol);
        let badge = model::result_label(res).to_uppercase();
        let bc = result_color(res);
        let bg = p.layout_no_wrap(badge.clone(), theme::display(12.0), INK);
        let bx = rect.right() - bg.size().x - 40.0;
        let title = format!(
            "Angriff {} · {:.0} s",
            if a.side == "heim" { "Heim" } else { "Gast" },
            a.end_s - a.start_s
        );
        let g = theme::elided(p, &title, egui::FontId::proportional(14.0), fg, bx - rect.left() - 78.0);
        p.galley(pos2(rect.left() + 70.0, rect.top() + 5.0), g, fg);
        let n = r.children.len();
        let mut sub = match a.categories.first().map(String::as_str) {
            Some("konter") => "Konter",
            Some("zweite_welle") => "2. Welle",
            Some("positionsangriff") => "Positionsangriff",
            _ => "",
        }
        .to_string();
        if n > 0 {
            if !sub.is_empty() {
                sub += " · ";
            }
            sub += &format!("{n} Szene{}", if n == 1 { "" } else { "n" });
        }
        p.text(
            pos2(rect.left() + 70.0, rect.bottom() - 10.0),
            Align2::LEFT_CENTER,
            sub,
            egui::FontId::proportional(11.0),
            if here { egui::Color32::from_gray(170) } else { MUTED },
        );
        theme::chip(
            p,
            pos2(bx, rect.center().y),
            &badge,
            theme::display(12.0),
            bc,
            theme::on(bc),
        );
        // fold arrow right of the badge
        let mut arrow = false;
        if !r.children.is_empty() {
            let ar = Rect::from_center_size(pos2(rect.right() - 10.0, rect.center().y), vec2(18.0, rect.height()));
            let tri = if open {
                vec![
                    pos2(ar.center().x - 4.0, ar.center().y - 2.0),
                    pos2(ar.center().x + 4.0, ar.center().y - 2.0),
                    pos2(ar.center().x, ar.center().y + 3.0),
                ]
            } else {
                vec![
                    pos2(ar.center().x - 2.0, ar.center().y - 4.0),
                    pos2(ar.center().x - 2.0, ar.center().y + 4.0),
                    pos2(ar.center().x + 3.0, ar.center().y),
                ]
            };
            p.add(egui::Shape::convex_polygon(
                tri,
                if here { WHITE } else { MUTED },
                egui::Stroke::NONE,
            ));
            if resp.clicked() && resp.interact_pointer_pos().is_some_and(|q| ar.contains(q)) {
                arrow = true;
            }
        }
        p.line_segment(
            [
                pos2(rect.left(), rect.bottom() + 0.5),
                pos2(rect.right(), rect.bottom() + 0.5),
            ],
            egui::Stroke::new(1.0, LINE),
        );
        if chosen {
            p.rect_stroke(
                rect.shrink(1.0),
                4.0,
                egui::Stroke::new(2.0, ACCENT),
                egui::StrokeKind::Inside,
            );
        }
        let resp = resp.on_hover_text(if r.children.is_empty() {
            "Klick: zum Beginn".to_string()
        } else {
            "Klick: zum Beginn · Pfeil: Szenen auf-/zuklappen".to_string()
        });
        (resp, arrow)
    }

    /// One scene row: kind bar, time, title, stamp; `indent` moves it right (scenes in an
    /// attack), a short row drops the second line.
    fn scene_row(
        &self,
        ui: &mut egui::Ui,
        s: &Scene,
        active: bool,
        h: f32,
        indent: f32,
        scroll: bool,
    ) -> egui::Response {
        let (full, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
        if scroll {
            ui.scroll_to_rect(full, Some(egui::Align::Center));
        }
        let r = Rect::from_min_max(pos2(full.left() + indent, full.top()), full.max);
        let p = ui.painter();
        let chosen = self.selected.as_ref() == Some(&s.key);
        p.rect_filled(
            r,
            4.0,
            if active {
                INK
            } else if resp.hovered() {
                PAPER
            } else {
                WHITE
            },
        );
        p.rect_filled(
            Rect::from_min_size(r.min, vec2(4.0, r.height())),
            0.0,
            theme::kind_color(&s.kind),
        );
        let fg = if active {
            WHITE
        } else if s.rejected() {
            MUTED
        } else {
            INK
        };
        let col = if active { ACCENT } else { INK };
        let tsize = if h < 40.0 { 14.0 } else { 17.0 };
        let g = theme::elided(p, &when(s), theme::display(tsize), col, 54.0);
        p.galley(pos2(r.left() + 12.0, r.center().y - g.size().y / 2.0), g, col);
        let (stamp, scol) = stamp(s);
        let sg = p.layout_no_wrap(stamp.clone(), theme::display(12.0), INK);
        let chip_x = r.right() - sg.size().x - 26.0;
        let tx = r.left() + if h < 40.0 { 58.0 } else { 70.0 };
        let g = theme::elided(
            p,
            &s.label(),
            egui::FontId::proportional(if h < 40.0 { 13.0 } else { 14.0 }),
            fg,
            chip_x - tx - 8.0,
        );
        let ty = if h < 40.0 {
            r.center().y - g.size().y / 2.0
        } else {
            r.top() + 13.0 - g.size().y / 2.0
        };
        let title = Rect::from_min_size(pos2(tx, ty), g.size());
        p.galley(title.min, g, fg);
        if s.rejected() {
            p.line_segment([title.left_center(), title.right_center()], egui::Stroke::new(1.5, fg));
        }
        if h >= 40.0 {
            let mut t = format!("{} · {:.0} s", model::kind_short(&s.kind), s.end_s - s.start_s);
            if s.own() {
                t += " · eigene";
            } else if s.edited {
                t += " · von Hand";
            }
            if !s.comment.is_empty() {
                t += &format!(" · „{}“", s.comment);
            }
            let g = theme::elided(
                p,
                &t,
                egui::FontId::proportional(11.0),
                if active { egui::Color32::from_gray(170) } else { MUTED },
                chip_x - tx - 8.0,
            );
            p.galley(pos2(tx, r.bottom() - 12.0 - g.size().y / 2.0), g, MUTED);
        }
        theme::chip(p, pos2(chip_x, r.center().y), &stamp, theme::display(12.0), scol, INK);
        p.line_segment(
            [pos2(r.left(), r.bottom() + 0.5), pos2(r.right(), r.bottom() + 0.5)],
            egui::Stroke::new(1.0, LINE),
        );
        if chosen {
            p.rect_stroke(
                r.shrink(1.0),
                4.0,
                egui::Stroke::new(2.0, ACCENT),
                egui::StrokeKind::Inside,
            );
        }
        resp.on_hover_text(format!("{} · Video {}", s.title, model::fmt_time(s.start_s)))
    }
}

/// Whether the current key is the attack itself (then no child is highlighted).
fn is_here_only(r: &PossRow, cur: &Option<String>) -> bool {
    cur.as_ref() == Some(&r.head.key)
}
