//! „Würfe erfassen“ (shot-zones D5): goes through the shots of one team that lack a zone, a
//! corner or (misses) a result. The video loops each shot from 3 s before to 1 s after; the
//! side panel sets zone, corner, result, kind of shot and shooter. When the shot is complete,
//! the next one follows.

use super::*;

/// Loop around the moment of a shot (seconds before, after).
const LOOP_BEFORE_S: f64 = 3.0;
const LOOP_AFTER_S: f64 = 1.0;

/// The running capture.
pub(super) struct CaptureMode {
    side: String,
    /// keys of the shots in time order (fixed when started; done ones stay to go back to)
    queue: Vec<String>,
    i: usize,
    pub(super) slow: bool,
}

impl SpielwerkApp {
    /// Starts the capture for the team of the shot chart; says so when nothing is missing.
    pub(super) fn start_capture_mode(&mut self) {
        let side = self.matrix_side.clone();
        let mut shots: Vec<&Scene> = self
            .scenes
            .iter()
            .filter(|s| (s.kind == "tor" || s.is_miss()) && s.side == side && !s.rejected() && s.shot.is_some())
            .filter(|s| model::shot_incomplete(s))
            .collect();
        shots.sort_by(|a, b| a.anchor_s.total_cmp(&b.anchor_s));
        if shots.is_empty() {
            self.notify("Alle Würfe haben Zone, Ecke und Ergebnis", false);
            return;
        }
        let queue = shots.iter().map(|s| s.key.clone()).collect();
        self.capture_mode = Some(CaptureMode {
            side,
            queue,
            i: 0,
            slow: false,
        });
        self.tab = 2;
        self.report = false;
        self.capture_go(0);
    }

    fn capture_key(&self) -> Option<String> {
        let m = self.capture_mode.as_ref()?;
        m.queue.get(m.i).cloned()
    }

    fn capture_scene(&self) -> Option<&Scene> {
        let k = self.capture_key()?;
        self.scenes.iter().find(|s| s.key == k)
    }

    /// Shows shot `i` (the loop starts); past the end the capture ends.
    fn capture_go(&mut self, i: usize) {
        let Some(m) = self.capture_mode.as_mut() else { return };
        if i >= m.queue.len() {
            let n = m.queue.len();
            self.capture_mode = None;
            self.rate = 1.0;
            self.playing = false;
            self.notify(&format!("Würfe erfassen beendet ({n} Würfe)"), false);
            return;
        }
        m.i = i;
        if let Some(t) = self.capture_scene().map(|s| s.anchor_s) {
            self.seek(t - LOOP_BEFORE_S);
            self.playing = true;
        }
    }

    pub(super) fn capture_end(&mut self) {
        self.capture_mode = None;
        self.rate = 1.0;
        self.playing = false;
    }

    /// Keeps the video in the loop of the current shot; sets the speed.
    pub(super) fn capture_loop(&mut self) {
        let Some(m) = &self.capture_mode else { return };
        self.rate = if m.slow { 0.5 } else { 1.0 };
        let Some(t) = self.capture_scene().map(|s| s.anchor_s) else {
            return;
        };
        if self.playing && (self.playhead > t + LOOP_AFTER_S || self.playhead < t - LOOP_BEFORE_S - 1.0) {
            self.seek(t - LOOP_BEFORE_S);
        }
    }

    /// Changes the current shot and goes on when it is complete.
    fn capture_edit(&mut self, f: impl FnOnce(&mut hb_scenes::Edit) + 'static) {
        let Some(key) = self.capture_key() else { return };
        let k2 = key.clone();
        let Some(s) = self.edit_store(&key, move |st| st.change(&k2, f).map_err(|e| e.0)) else {
            return;
        };
        if !model::shot_incomplete(&s) {
            let i = self.capture_mode.as_ref().map_or(0, |m| m.i);
            self.capture_go(i + 1);
        }
    }

    /// Keys while capturing: 1–9 corner, H/V/G result, R again, Esc ends. True when a key was
    /// used (the normal keys then rest).
    pub(super) fn capture_keys(&mut self, ctx: &egui::Context) -> bool {
        if self.capture_mode.is_none() || ctx.egui_wants_keyboard_input() {
            return false;
        }
        let digits = [
            Key::Num1,
            Key::Num2,
            Key::Num3,
            Key::Num4,
            Key::Num5,
            Key::Num6,
            Key::Num7,
            Key::Num8,
            Key::Num9,
        ];
        let (digit, h, v, g, r, esc) = ctx.input(|i| {
            (
                digits.iter().position(|k| i.key_pressed(*k)),
                i.key_pressed(Key::H),
                i.key_pressed(Key::V),
                i.key_pressed(Key::G),
                i.key_pressed(Key::R),
                i.key_pressed(Key::Escape),
            )
        });
        if let Some(d) = digit {
            let c = d as i64 + 1;
            self.capture_edit(move |e| e.corner = c);
            return true;
        }
        for (on, res) in [(h, "gehalten"), (v, "vorbei"), (g, "geblockt")] {
            if on && self.capture_scene().is_some_and(|s| s.is_miss()) {
                self.capture_edit(move |e| e.shot_result = Some(res.into()));
                return true;
            }
        }
        if r {
            let i = self.capture_mode.as_ref().map_or(0, |m| m.i);
            self.capture_go(i);
            return true;
        }
        if esc {
            self.capture_end();
            return true;
        }
        false
    }

    /// The side panel while capturing.
    pub(super) fn capture_ui(&mut self, ui: &mut egui::Ui) {
        let Some(m) = &self.capture_mode else { return };
        let (i, n, side, slow) = (m.i, m.queue.len(), m.side.clone(), m.slow);
        let Some(s) = self.capture_scene().cloned() else {
            self.capture_go(i + 1);
            return;
        };
        let sh = s.shot.clone().unwrap_or_default();
        let small = |t: &str| egui::RichText::new(t).size(11.0).color(MUTED);
        let team = if side == "heim" { "Heim" } else { "Gast" };
        ui.set_max_width(ui.available_width());
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(
                egui::RichText::new("WÜRFE ERFASSEN")
                    .font(theme::display(18.0))
                    .color(ACCENT),
            );
            ui.label(
                egui::RichText::new(format!("{team} · {} von {n}", i + 1))
                    .size(13.0)
                    .color(INK),
            );
        });
        let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 6.0), Sense::hover());
        ui.painter().rect_filled(bar, 3.0, LINE);
        let mut done = bar;
        done.set_width(bar.width() * (i as f32 / n.max(1) as f32));
        ui.painter().rect_filled(done, 3.0, ACCENT);
        ui.add_space(6.0);
        ui.label(
            egui::RichText::new(format!(
                "{} · {}",
                if s.game_time.is_empty() { "–" } else { &s.game_time },
                s.label()
            ))
            .font(theme::display(16.0))
            .color(INK),
        );
        let mut go: Option<usize> = None;
        ui.horizontal_wrapped(|ui| {
            if ui.small_button("‹ Zurück").clicked() && i > 0 {
                go = Some(i - 1);
            }
            if ui.small_button("Überspringen ›").clicked() {
                go = Some(i + 1);
            }
            if ui.small_button("nochmal (R)").clicked() {
                go = Some(i);
            }
            let mut sl = slow;
            if ui.checkbox(&mut sl, "½ Tempo").changed()
                && let Some(m) = self.capture_mode.as_mut()
            {
                m.slow = sl;
            }
        });
        if ui.small_button("Beenden (Esc)").clicked() {
            self.capture_end();
            return;
        }
        // 1 · zone
        ui.add_space(6.0);
        ui.label(small("1 · ZONE (anklicken)"));
        let map = crate::zonemap::Map {
            values: [(0, 0); 10],
            rates: false,
            selected: (!sh.zone.is_empty()).then_some(sh.zone.as_str()),
            dots: sh
                .xy
                .map(|[x, y]| {
                    let (x, y) = if sh.goal_x < 0.0 { (-x, -y) } else { (x, y) };
                    vec![(y, 20.0 - x, s.kind == "tor")]
                })
                .unwrap_or_default(),
            dim: false,
            pick_any: true,
        };
        let w = ui.available_width().min(300.0);
        if let Some(z) = crate::zonemap::show(ui, w, &map) {
            let z = z.to_string();
            self.capture_edit(move |e| e.zone = Some(z));
        }
        // 2 · corner
        ui.add_space(6.0);
        ui.label(small("2 · ECKE (anklicken oder 1–9, Sicht des Schützen)"));
        let mut corner = None;
        egui::Grid::new("capture_corner")
            .spacing(vec2(3.0, 3.0))
            .show(ui, |ui| {
                for row in [[7u8, 8, 9], [4, 5, 6], [1, 2, 3]] {
                    for c in row {
                        let on = sh.corner == c;
                        let b = egui::Button::new(egui::RichText::new(c.to_string()).size(13.0).color(if on {
                            WHITE
                        } else {
                            INK
                        }))
                        .fill(if on { INK } else { PAPER })
                        .min_size(vec2(52.0, 30.0));
                        if ui.add(b).on_hover_text(model::corner_label(c)).clicked() {
                            corner = Some(c as i64);
                        }
                    }
                    ui.end_row();
                }
            });
        if let Some(c) = corner {
            self.capture_edit(move |e| e.corner = c);
        }
        // 3 · result
        ui.add_space(6.0);
        ui.label(small("3 · ERGEBNIS"));
        let chip =
            |ui: &mut egui::Ui, on: bool, t: &str| {
                ui.add(
                    egui::Button::new(egui::RichText::new(t).size(12.0).color(if on { WHITE } else { INK }))
                        .fill(if on { INK } else { PAPER }),
                )
            };
        if s.is_miss() {
            let mut res = None;
            ui.horizontal_wrapped(|ui| {
                for (k, l, key) in model::MISS_RESULTS {
                    if chip(ui, sh.result == k, &format!("{l} ({key})")).clicked() {
                        res = Some(k);
                    }
                }
            });
            if let Some(r) = res {
                self.capture_edit(move |e| e.shot_result = Some(r.into()));
            }
        } else {
            ui.label(egui::RichText::new("Tor").size(12.0).color(INK));
        }
        // kind of shot
        ui.add_space(6.0);
        ui.label(small("WURFART"));
        let mut kind = None;
        ui.horizontal_wrapped(|ui| {
            for (k, l) in model::SHOT_TYPES {
                if chip(ui, sh.shot_type == k, l).clicked() {
                    kind = Some(k);
                }
            }
        });
        if let Some(k) = kind {
            self.capture_edit(move |e| e.shot_type = Some(k.into()));
        }
        // shooter
        ui.add_space(6.0);
        let current = s.players.first().map_or(0, |p| p.number);
        if s.kind == "tor" && s.reported() {
            ui.label(small(&format!("WERFER #{current} (aus dem Spielbericht)")));
        } else {
            ui.label(small("WERFER"));
            let mut nums = self.rosters.get(&side).cloned().unwrap_or_default();
            if nums.is_empty() {
                nums = self
                    .players
                    .iter()
                    .filter(|(sd, _)| *sd == side)
                    .map(|(_, n)| *n)
                    .collect();
            }
            let mut pick = None;
            ui.horizontal_wrapped(|ui| {
                for n in nums {
                    if chip(ui, current == n, &n.to_string()).clicked() {
                        pick = Some(n as i64);
                    }
                }
            });
            if let Some(n) = pick {
                if s.is_miss() {
                    self.capture_edit(move |e| {
                        e.outcome = "fehlwurf".into();
                        e.shooter = n;
                    });
                } else {
                    self.capture_edit(move |e| e.goal_shooter = Some(n));
                }
            }
        }
        ui.add_space(8.0);
        ui.label(small(if s.is_miss() {
            "Sind Zone, Ecke und Ergebnis gesetzt, kommt der nächste Wurf."
        } else {
            "Sind Zone und Ecke gesetzt, kommt der nächste Wurf."
        }));
        if let Some(j) = go {
            self.capture_go(j);
        }
    }
}
