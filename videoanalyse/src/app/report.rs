//! AUSWERTUNG: short report, shots by position, players and the attack funnel in the area of
//! the video. Every number leads to its scenes.

use super::*;
use crate::analysis::{self, Funnel, Kpi, SIDES, team_name};

const TABS: [&str; 4] = ["KURZBERICHT", "WÜRFE", "SPIELER", "MATRIX"];

fn small(text: impl Into<String>) -> egui::RichText {
    egui::RichText::new(text).size(12.0).color(MUTED)
}

fn heading(ui: &mut egui::Ui, text: &str) {
    ui.add_space(10.0);
    ui.label(egui::RichText::new(text).font(theme::display(19.0)).color(INK));
    ui.add_space(4.0);
}

/// A number that can be clicked when it has scenes; returns whether it was.
fn link(ui: &mut egui::Ui, text: &str, font: egui::FontId, color: egui::Color32, n: usize) -> bool {
    let resp = ui.add(egui::Label::new(egui::RichText::new(text).font(font).color(color)).sense(Sense::click()));
    if n == 0 {
        return false;
    }
    let hover = resp.hovered();
    if hover {
        let r = resp.rect;
        ui.painter().line_segment(
            [pos2(r.left(), r.bottom()), pos2(r.right(), r.bottom())],
            egui::Stroke::new(1.5, ACCENT),
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(format!("{n} Szene{} zeigen", if n == 1 { "" } else { "n" }))
        .clicked()
}

/// Colour of a quota: green from 60 %, amber from 40 %, else red.
fn traffic(p: Option<f64>) -> egui::Color32 {
    match p {
        Some(v) if v >= 60.0 => egui::Color32::from_rgb(34, 197, 94),
        Some(v) if v >= 40.0 => egui::Color32::from_rgb(245, 158, 11),
        Some(_) => REVIEW,
        None => LINE,
    }
}

fn pct(a: usize, n: usize) -> Option<f64> {
    (n > 0).then(|| 100.0 * a as f64 / n as f64)
}

fn goals(n: usize) -> String {
    format!("{n} {}", if n == 1 { "Tor" } else { "Tore" })
}

fn fmt_p(p: Option<f64>) -> String {
    hb_matchstats::fmt_pct(p)
}

impl SpielwerkApp {
    fn stats(&self) -> hb_matchstats::Stats {
        let inp = crate::statistics::input(
            &self.events,
            &self.scenes,
            &self.rosters,
            &self.run.player_stats,
            self.half_min,
        );
        hb_matchstats::compute(&inp)
    }

    /// Shows the scenes `keys` in the list and goes back to the video.
    fn show_keys(&mut self, label: String, keys: Vec<String>) {
        if keys.is_empty() {
            return;
        }
        let first = self
            .scenes
            .iter()
            .filter(|s| keys.contains(&s.key))
            .map(|s| s.start_s)
            .min_by(f64::total_cmp);
        self.list_attacks = keys.iter().all(|k| k.starts_with("angriff:"));
        self.filter.cell = None;
        self.filter.player = None;
        self.filter.only = Some((label, keys));
        self.report = false;
        self.tab = 0;
        if let Some(t) = first {
            self.seek(t);
        }
    }

    pub(super) fn report_ui(&mut self, ui: &mut egui::Ui) {
        if self.run.scenes.is_none() && self.events.is_empty() {
            ui.label(egui::RichText::new("Keine Auswertung: es fehlen Spielbericht und Szenen.").color(MUTED));
            return;
        }
        ui.horizontal(|ui| {
            for (i, label) in TABS.iter().enumerate() {
                let on = self.report_tab == i;
                let resp = ui.add(
                    egui::Label::new(egui::RichText::new(*label).font(theme::display(21.0)).color(if on {
                        INK
                    } else {
                        MUTED
                    }))
                    .sense(Sense::click()),
                );
                if on {
                    let r = resp.rect;
                    ui.painter().line_segment(
                        [pos2(r.left(), r.bottom() + 2.0), pos2(r.right(), r.bottom() + 2.0)],
                        egui::Stroke::new(3.0, ACCENT),
                    );
                }
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    self.report_tab = i;
                }
                ui.add_space(14.0);
            }
            if self.report_tab > 0 {
                ui.add_space(20.0);
                self.side_chips(ui);
            }
        });
        ui.add_space(6.0);
        let st = self.stats();
        egui::ScrollArea::vertical()
            .id_salt("report")
            .auto_shrink(false)
            .show(ui, |ui| {
                match self.report_tab {
                    1 => self.report_shots(ui),
                    2 => self.report_players(ui, &st),
                    3 => self.report_matrix(ui),
                    _ => self.report_short(ui, &st),
                }
                ui.add_space(20.0);
            });
    }

    fn report_short(&mut self, ui: &mut egui::Ui, st: &hb_matchstats::Stats) {
        ui.label(small(format!(
            "Heim {} : {} Gast · Halbzeit {}:{} · eine Zahl anklicken zeigt ihre Szenen",
            st.full_time.0, st.full_time.1, st.half_time.0, st.half_time.1
        )));
        let kpis = analysis::kpis(st, &self.scenes);
        let mut click = None;
        let cols = 4;
        let gap = 10.0;
        let w = ((ui.available_width() - gap * (cols as f32 - 1.0)) / cols as f32).max(150.0);
        for row in kpis.chunks(cols) {
            ui.add_space(gap);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for k in row {
                    if let Some(c) = kpi_tile(ui, k, w) {
                        click = Some(c);
                    }
                }
            });
        }
        if let Some((label, keys)) = click {
            self.show_keys(label, keys);
            return;
        }
        ui.add_space(14.0);
        let findings = analysis::findings(st, &self.scenes);
        let tens = analysis::tens(st);
        let mut go = None;
        {
            let ui = &mut *ui;
            egui::Frame::new()
                .stroke(egui::Stroke::new(1.0, LINE))
                .corner_radius(8)
                .inner_margin(12)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        egui::RichText::new("AUFFÄLLIGKEITEN")
                            .font(theme::display(18.0))
                            .color(INK),
                    );
                    if findings.is_empty() {
                        ui.label(small("Nichts sticht heraus."));
                    }
                    for (i, f) in findings.iter().enumerate() {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(egui::RichText::new(format!("{}.", i + 1)).size(14.0).color(MUTED));
                            ui.label(egui::RichText::new(&f.text).size(14.0).color(INK));
                            if !f.keys.is_empty() && ui.button(format!("{} Szenen ansehen", f.keys.len())).clicked() {
                                go = Some((f.text.clone(), f.keys.clone()));
                            }
                        });
                    }
                    ui.label(small("Automatisch aus den Zahlen; der Knopf zeigt die Szenen."));
                });
            ui.add_space(10.0);
            egui::Frame::new()
                .stroke(egui::Stroke::new(1.0, LINE))
                .corner_radius(8)
                .inner_margin(12)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        egui::RichText::new("TORE JE 10 MINUTEN")
                            .font(theme::display(18.0))
                            .color(INK),
                    );
                    egui::Grid::new("tens")
                        .striped(true)
                        .spacing(vec2(14.0, 4.0))
                        .show(ui, |ui| {
                            ui.label("");
                            for (a, b, _, _) in &tens {
                                ui.label(small(format!("{a:.0}–{b:.0}′")));
                            }
                            ui.end_row();
                            for (i, side) in SIDES.iter().enumerate() {
                                ui.label(egui::RichText::new(team_name(side)).size(13.0).color(INK));
                                for &(_, _, h, g) in &tens {
                                    let (me, other) = if i == 0 { (h, g) } else { (g, h) };
                                    let col = if me > other { INK } else { MUTED };
                                    ui.label(
                                        egui::RichText::new(me.to_string())
                                            .font(theme::display(17.0))
                                            .color(col),
                                    );
                                }
                                ui.end_row();
                            }
                        });
                    ui.label(small(format!("Spielzeit · Halbzeit nach {:.0} min", st.half_minutes)));
                });
        }
        if let Some((l, k)) = go {
            self.show_keys(l, k);
            return;
        }
        heading(ui, "SPIELVERLAUF");
        crate::statistics::score_course(ui, st);
    }

    fn report_shots(&mut self, ui: &mut egui::Ui) {
        let side = self.matrix_side.clone();
        let other = if side == "heim" { "gast" } else { "heim" };
        let f = model::ShotFilter::default();
        let me = model::shot_chart(&self.scenes, &side, None, &f);
        let them = model::shot_chart(&self.scenes, other, None, &f);
        let marked = me.misses > 0;
        if !marked {
            ui.label(small(
                "Nur Tore: Fehlwürfe sind nicht markiert (Ballverlust wählen, Taste W oder Fehlerart „Fehlwurf“; \
                 Rechtsklick auf den Werfer setzt die Position). Quoten erscheinen, sobald Fehlwürfe markiert sind.",
            ));
        }
        let mut go = None;
        ui.horizontal_top(|ui| {
            // the 10 zones, goal at the top; a click lists the zone's shots
            let w = (ui.available_width() * 0.5).clamp(380.0, 640.0);
            ui.vertical(|ui| {
                let map = crate::zonemap::Map {
                    values: me.zone_values(),
                    rates: marked,
                    selected: None,
                    dots: vec![],
                    dim: false,
                    pick_any: false,
                };
                if let Some(z) = crate::zonemap::show(ui, w, &map) {
                    go = Some((
                        format!("{} · {}", team_name(&side), crate::zonemap::label(z)),
                        analysis::zone_keys(&self.scenes, &side, z),
                    ));
                }
                ui.label(small(if marked {
                    "Tore/Würfe je Zone, Farbe nach Quote (grün ≥ 60 %, gelb ≥ 40 %). Zone anklicken zeigt ihre Szenen."
                } else {
                    "Tore je Zone. Zone anklicken zeigt ihre Szenen."
                }));
            });
            ui.add_space(18.0);
            ui.vertical(|ui| {
                ui.label(
                    egui::RichText::new(format!("WÜRFE {}", team_name(&side).to_uppercase()))
                        .font(theme::display(18.0))
                        .color(INK),
                );
                egui::Grid::new("shots_tab")
                    .striped(true)
                    .spacing(vec2(16.0, 4.0))
                    .show(ui, |ui| {
                        for h in ["Position", "Würfe", "Tore", "Quote", "Gegner"] {
                            ui.label(small(h));
                        }
                        ui.end_row();
                        for (z, (_, label)) in model::ZONES.iter().enumerate() {
                            let (g, n) = (me.zones[z], me.zones[z] + me.miss_zones[z]);
                            let (tg, tn) = (them.zones[z], them.zones[z] + them.miss_zones[z]);
                            if n == 0 && tn == 0 {
                                continue;
                            }
                            ui.label(*label);
                            ui.label(if marked { n.to_string() } else { "–".into() });
                            ui.label(g.to_string());
                            let q = pct(g, n).filter(|_| marked);
                            ui.label(
                                egui::RichText::new(fmt_p(q))
                                    .color(if marked { traffic(q) } else { MUTED })
                                    .strong(),
                            );
                            ui.label(small(if them.misses > 0 { fmt_p(pct(tg, tn)) } else { goals(tg) }));
                            ui.end_row();
                        }
                    });
                ui.add_space(12.0);
                ui.label(
                    egui::RichText::new(format!(
                        "GEGENTORE TORHÜTER {} NACH ECKE",
                        team_name(&side).to_uppercase()
                    ))
                    .font(theme::display(16.0))
                    .color(INK),
                );
                // the other side's goals by corner, as the shooter sees the goal
                let mx = them.corners.iter().copied().max().unwrap_or(0).max(1);
                egui::Grid::new("corners").spacing(vec2(3.0, 3.0)).show(ui, |ui| {
                    for row in [[7u8, 8, 9], [4, 5, 6], [1, 2, 3]] {
                        for c in row {
                            let n = them.corners[c as usize - 1];
                            let (r, resp) = ui.allocate_exact_size(vec2(54.0, 38.0), Sense::click());
                            ui.painter()
                                .rect_filled(r, 3.0, REVIEW.gamma_multiply(0.12 + 0.75 * n as f32 / mx as f32));
                            ui.painter().text(
                                r.center(),
                                Align2::CENTER_CENTER,
                                n.to_string(),
                                theme::display(17.0),
                                INK,
                            );
                            if n > 0
                                && resp
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .on_hover_text(model::corner_label(c))
                                    .clicked()
                            {
                                go = Some((
                                    format!("Gegentore {}", model::corner_label(c)),
                                    analysis::corner_keys(&self.scenes, other, c),
                                ));
                            }
                        }
                        ui.end_row();
                    }
                });
                if them.no_corner > 0 {
                    ui.label(small(format!(
                        "{} Gegentore ohne Ecke (im Wurfbild mit 1–9 setzen)",
                        them.no_corner
                    )));
                }
            });
        });
        if let Some((l, k)) = go {
            self.show_keys(l, k);
        }
    }

    fn report_players(&mut self, ui: &mut egui::Ui, st: &hb_matchstats::Stats) {
        let side = self.matrix_side.clone();
        let i = usize::from(side != "heim");
        let rows = analysis::players(&st.teams[i], &self.scenes);
        if rows.is_empty() {
            ui.label(small("Keine Spieler: der Spielbericht nennt keine Rückennummern."));
            return;
        }
        // ball losses name a player only when the detection saw one
        let named = rows.iter().any(|r| r.faults > 0);
        let mut go = None;
        egui::Grid::new("players_tab")
            .striped(true)
            .spacing(vec2(22.0, 6.0))
            .min_col_width(40.0)
            .show(ui, |ui| {
                for h in [
                    "Spieler",
                    "Tore",
                    "Tore/Würfe",
                    "Quote",
                    "7m",
                    "Ballverluste",
                    "2 min",
                    "km",
                    "",
                ] {
                    ui.label(small(h));
                }
                ui.end_row();
                for r in &rows {
                    ui.label(
                        egui::RichText::new(format!("#{}", r.number))
                            .font(theme::display(18.0))
                            .color(INK),
                    );
                    ui.label(egui::RichText::new(r.goals.to_string()).size(14.0));
                    ui.label(&r.shots);
                    ui.horizontal(|ui| {
                        if let Some(q) = r.rate {
                            let (b, _) = ui.allocate_exact_size(vec2((q as f32 * 0.6).max(2.0), 8.0), Sense::hover());
                            ui.painter().rect_filled(b, 2.0, ACCENT);
                        }
                        ui.label(fmt_p(r.rate));
                    });
                    ui.label(&r.seven);
                    if named {
                        ui.label(egui::RichText::new(r.faults.to_string()).color(if r.faults >= 3 {
                            REVIEW
                        } else {
                            INK
                        }));
                    } else {
                        ui.label(small("–"));
                    }
                    ui.label(&r.two_min);
                    ui.label(r.km.map_or("–".into(), |k| format!("{k:.1}").replace('.', ",")));
                    if ui.button("Szenen ansehen").clicked() {
                        go = Some(r.number as u32);
                    }
                    ui.end_row();
                }
            });
        ui.add_space(8.0);
        ui.label(small(
            "Nur Rückennummern, keine Namen · Tore und 7m aus dem Spielbericht · Würfe nur mit markierten Fehlwürfen · \
             Ballverluste ohne Wurf, die den Spieler nennen · km aus den Laufwegen",
        ));
        if let Some(n) = go {
            self.filter.only = None;
            self.filter.cell = None;
            self.filter.player = Some((side, n));
            self.list_attacks = false;
            self.report = false;
            self.tab = 0;
        }
    }

    fn report_matrix(&mut self, ui: &mut egui::Ui) {
        let side = self.matrix_side.clone();
        let other = if side == "heim" { "gast" } else { "heim" };
        ui.label(small(format!(
            "Angriffe {} je Art: wie viele kamen zum Abschluss, wie viele zum Tor, und woran die übrigen scheiterten",
            team_name(&side)
        )));
        let funnels: Vec<(Funnel, Funnel)> = (0..model::MATRIX_ROWS.len())
            .map(|r| {
                (
                    analysis::funnel(&self.scenes, &side, r),
                    analysis::funnel(&self.scenes, other, r),
                )
            })
            .collect();
        let max = funnels.iter().map(|(f, _)| f.attacks.len()).max().unwrap_or(0).max(1);
        let n = funnels.len();
        let gap = 10.0;
        let w = ((ui.available_width() - gap * (n as f32 - 1.0)) / n as f32).max(150.0);
        let mut go = None;
        ui.add_space(8.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (row, (f, g)) in funnels.iter().enumerate() {
                let name = model::MATRIX_ROWS[row].1;
                egui::Frame::new()
                    .stroke(egui::Stroke::new(1.0, LINE))
                    .corner_radius(8)
                    .inner_margin(10)
                    .show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(w - 22.0);
                            ui.vertical_centered(|ui| {
                                ui.label(
                                    egui::RichText::new(name.to_uppercase())
                                        .font(theme::display(17.0))
                                        .color(INK),
                                );
                                // three bars: attacks, with a shot, goals
                                let bh = 120.0;
                                let (area, _) = ui.allocate_exact_size(vec2(w - 22.0, bh + 4.0), Sense::hover());
                                let bw = 34.0;
                                let x0 = area.center().x - 1.5 * bw - 6.0;
                                let bars = [
                                    (f.attacks.len(), LINE),
                                    (f.shots.len(), egui::Color32::from_gray(150)),
                                    (f.goals.len(), ACCENT),
                                ];
                                for (k, (v, col)) in bars.iter().enumerate() {
                                    let hh = bh * *v as f32 / max as f32;
                                    let x = x0 + k as f32 * (bw + 6.0);
                                    ui.painter().rect_filled(
                                        Rect::from_min_max(
                                            pos2(x, area.bottom() - hh.max(1.0)),
                                            pos2(x + bw, area.bottom()),
                                        ),
                                        2.0,
                                        *col,
                                    );
                                }
                                ui.horizontal(|ui| {
                                    ui.add_space(((w - 22.0) - 3.0 * 52.0).max(0.0) / 2.0);
                                    for (v, keys, l) in [
                                        (f.attacks.len(), &f.attacks, "Angr."),
                                        (f.shots.len(), &f.shots, "Abschl."),
                                        (f.goals.len(), &f.goals, "Tor"),
                                    ] {
                                        ui.vertical(|ui| {
                                            ui.set_width(46.0);
                                            if link(ui, &v.to_string(), theme::display(17.0), INK, v) {
                                                go = Some((format!("{} {name} · {l}", team_name(&side)), keys.clone()));
                                            }
                                            ui.label(small(l));
                                        });
                                    }
                                });
                                ui.label(
                                    egui::RichText::new(fmt_p(f.rate()))
                                        .font(theme::display(28.0))
                                        .color(INK),
                                );
                                ui.label(small("Tore je Angriff"));
                                ui.label(small(format!("{}: {}", team_name(other), fmt_p(g.rate()))));
                            });
                            ui.separator();
                            ui.label(egui::RichText::new("OHNE TOR").font(theme::display(13.0)).color(MUTED));
                            let mut any = false;
                            for (k, (key, label)) in analysis::FAILURES.iter().enumerate() {
                                let v = f.failures[k].len();
                                if v == 0 {
                                    continue;
                                }
                                any = true;
                                ui.horizontal(|ui| {
                                    let col = if *key == "ballverlust" || *key == "ohne_tor" {
                                        MUTED
                                    } else {
                                        INK
                                    };
                                    ui.label(egui::RichText::new(*label).size(13.0).color(col));
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if link(ui, &v.to_string(), theme::display(16.0), INK, v) {
                                            go = Some((
                                                format!("{} {name} · {label}", team_name(&side)),
                                                f.failures[k].clone(),
                                            ));
                                        }
                                    });
                                });
                            }
                            if !any {
                                ui.label(small("–"));
                            }
                        })
                    });
            }
        });
        ui.add_space(10.0);
        egui::Frame::new()
            .fill(PAPER)
            .corner_radius(8)
            .inner_margin(10)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(small(
                "Abschluss = Tor, Fehlwurf oder 7m · Konter = Abschluss bis 8 s nach Ballgewinn, 2. Welle bis 15 s, \
                 Positionsangriff gegen die formierte Abwehr · Über-/Unterzahl zählen in ihrer eigenen Spalte · \
                 „Ballverlust, Art offen“: Fehlerart im Fenster der Szene (Doppelklick) oder mit W/T/F setzen · \
                 „ohne Angabe“: Angriff ohne Tor und ohne erkannten Ballverlust",
            ));
            });
        if let Some((l, k)) = go {
            self.show_keys(l, k);
        }
    }
}

/// One key figure tile; returns the scenes of a clicked value.
fn kpi_tile(ui: &mut egui::Ui, k: &Kpi, w: f32) -> Option<(String, Vec<String>)> {
    let mut out = None;
    egui::Frame::new()
        .fill(PAPER)
        .corner_radius(8)
        .inner_margin(egui::Margin {
            left: 12,
            right: 12,
            top: 10,
            bottom: 8,
        })
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_width(w - 24.0);
                ui.set_min_height(78.0);
                let top = ui.max_rect().top() - 10.0;
                let bar = if k.better.is_some() { ACCENT } else { LINE };
                let r = ui.max_rect();
                ui.painter().rect_filled(
                    Rect::from_min_max(pos2(r.left() - 12.0, top), pos2(r.right() + 12.0, top + 4.0)),
                    2.0,
                    bar,
                );
                ui.label(egui::RichText::new(k.label).size(13.0).color(MUTED));
                ui.horizontal(|ui| {
                    for i in 0..2 {
                        let col = if k.better == Some(i) {
                            INK
                        } else {
                            egui::Color32::from_gray(120)
                        };
                        let label = format!("{} · {}", team_name(SIDES[i]), k.label);
                        if link(ui, &k.values[i], theme::display(27.0), col, k.keys[i].len()) {
                            out = Some((label, k.keys[i].clone()));
                        }
                        if i == 0 {
                            ui.label(egui::RichText::new(":").font(theme::display(22.0)).color(MUTED));
                        }
                    }
                });
                match k.missing {
                    Some(m) => {
                        ui.label(
                            egui::RichText::new("fehlt: Fehlwürfe markieren")
                                .size(12.0)
                                .color(REVIEW),
                        )
                        .on_hover_text(m);
                    }
                    None => {
                        ui.label(small(k.sub));
                    }
                }
            })
        });
    out
}
