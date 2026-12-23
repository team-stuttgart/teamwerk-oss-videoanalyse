//! Shot chart: the 10 zones with goals/shots (click shows the zone's detail: take-off points,
//! corners, the shots to play), the goal with 3×3 corners and the defence of the opponent.

use crate::model::{self, ShotChart};
use crate::theme::{self, ACCENT, INK, LINE, MUTED, PAPER};
use egui::{Align2, FontId, Rect, Sense, Shape, Stroke, vec2};

fn small(text: impl Into<String>) -> egui::RichText {
    egui::RichText::new(text).size(11.0).color(MUTED)
}

/// "Tore" or, with misses, "Tore/Würfe": goals of all shots.
fn ratio(goals: usize, misses: usize, with_misses: bool) -> String {
    if with_misses {
        format!("{goals}/{}", goals + misses)
    } else {
        goals.to_string()
    }
}

fn heading(ui: &mut egui::Ui, text: &str) {
    ui.add_space(10.0);
    ui.label(egui::RichText::new(text).font(theme::display(15.0)).color(INK));
    ui.add_space(2.0);
}

/// What the user clicked in the chart.
pub enum Click {
    /// a shot position: jump to its scene
    Scene(u32),
    /// a corner of the goal (1–9, keypad layout) for the scene at the playhead
    Corner(u8),
    /// go through the incomplete shots (zone, corner, result)
    Capture,
    /// pick a zone for its detail (None closes it)
    Zone(Option<String>),
}

/// Draws the chart. `target` is the title of the goal or miss at the playhead, which a click
/// on a corner (or a digit key) changes. `missing` says why the chart is empty (see
/// `model::shots_missing`); `opp` is the other team's chart (comparison in a zone's detail),
/// `selected` the zone whose detail shows.
#[allow(clippy::too_many_arguments)]
pub fn show(
    ui: &mut egui::Ui,
    c: &ShotChart,
    scenes: &[model::Scene],
    side: &str,
    target: Option<&str>,
    missing: &str,
    opp: &ShotChart,
    selected: Option<&str>,
) -> Option<Click> {
    let team = if side == "heim" { "Heim" } else { "Gast" };
    let other = if side == "heim" { "Gast" } else { "Heim" };
    ui.add_space(6.0);
    let wm = c.misses > 0;
    if c.goals + c.misses > 0 {
        ui.label(small(if wm {
        let quote = (100 * c.goals).checked_div(c.goals + c.misses).unwrap_or(0);
        format!(
            "{} Tore aus {} Würfen ({quote} %) von {team} = Gegen TW {other}. Fehlwürfe aus den Ballverlust-Szenen (Taste W); Zahlen als Tore/Würfe.",
            c.goals,
            c.goals + c.misses
        )
    } else {
        format!(
            "{} Tore von {team} = Gegentore TW {other}. Fehlwürfe: Ballverlust-Szene mit W markieren.",
            c.goals
        )
        }));
    }
    let has_goals = scenes.iter().any(|s| s.kind == "tor" && !s.rejected());
    let mut out = None;
    if has_goals
        && ui
            .button(if c.incomplete > 0 {
                format!("Würfe erfassen ({} offen) …", c.incomplete)
            } else {
                "Würfe erfassen …".to_string()
            })
            .on_hover_text(
                "Geht der Reihe nach durch die Würfe, denen Zone, Ecke oder Ergebnis fehlt: \
                 das Video zeigt jeden Wurf in Schleife, rechts Zone, Ecke, Ergebnis, Wurfart und Werfer setzen.",
            )
            .clicked()
    {
        out = Some(Click::Capture);
    }
    if c.goals + c.misses == 0 {
        ui.add_space(8.0);
        let why = if missing.is_empty() {
            "Keine Tore mit Wurf."
        } else {
            missing
        };
        ui.add(egui::Label::new(egui::RichText::new(why).color(MUTED)).wrap());
        return out;
    }

    // Zones; a click shows the detail of one zone
    heading(ui, "ZONEN");
    let w = ui.available_width().min(330.0);
    let map = crate::zonemap::Map {
        values: c.zone_values(),
        rates: wm,
        selected,
        dots: vec![],
        dim: false,
        pick_any: false,
    };
    if let Some(z) = crate::zonemap::show(ui, w, &map) {
        out = Some(Click::Zone(if selected == Some(z) {
            None
        } else {
            Some(z.to_string())
        }));
    }
    let legend = if wm {
        "Tore/Würfe je Zone, Farbe nach Quote (grün ≥ 60 %, gelb ≥ 40 %). Zone anklicken für die Details."
    } else {
        "Tore je Zone (Fehlwürfe sind nicht markiert). Zone anklicken für die Details."
    };
    ui.label(small(if c.no_zone > 0 {
        format!("{legend} {} ohne Zone.", c.no_zone)
    } else {
        legend.to_string()
    }));
    if let Some(z) = selected
        && let Some(click) = zone_detail(ui, c, opp, side, z, wm)
    {
        out = Some(click);
    }

    // Goal with 3×3 corners, as seen by the shooter.
    heading(ui, "ECKE");
    ui.label(match target {
        Some(t) => egui::RichText::new(format!("Ecke setzen für: {t} (Feld anklicken oder Ziffer 1–9)"))
            .size(11.0)
            .color(ACCENT),
        None => egui::RichText::new(
            "Zum Setzen einer Ecke erst ein Tor oder einen Fehlwurf in der Szenenliste wählen (J/K); die Zahlen zeigen, wie oft jede Ecke vorkommt.",
        )
        .size(11.0)
        .color(MUTED),
    });
    let mut picked = None;
    let w = ui.available_width().min(300.0);
    let sense = if target.is_some() {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (area, area_resp) = ui.allocate_exact_size(vec2(w, w * 2.0 / 3.0 + 8.0), sense);
    let hover = area_resp.hover_pos();
    let goal = Rect::from_min_size(area.min + vec2(4.0, 4.0), vec2(w - 8.0, (w - 8.0) * 2.0 / 3.0));
    let p = ui.painter_at(area.expand(2.0));
    let max = c.corners.iter().copied().max().unwrap_or(0).max(1);
    for row in 0..3 {
        for col in 0..3 {
            // keypad: top row 7 8 9
            let i = (2 - row) * 3 + col;
            let n = c.corners[i];
            let miss = c.miss_corners[i];
            let r = Rect::from_min_size(
                goal.min + vec2(col as f32 * goal.width() / 3.0, row as f32 * goal.height() / 3.0),
                goal.size() / 3.0,
            )
            .shrink(1.5);
            let a = n as f32 / max as f32;
            let (bg, fg) = if n + miss == 0 {
                (PAPER, LINE)
            } else {
                (ACCENT.gamma_multiply(0.25 + 0.75 * a), INK)
            };
            p.rect_filled(r, 2.0, bg);
            if target.is_some() && hover.is_some_and(|h| r.contains(h)) {
                p.rect_stroke(r, 2.0, Stroke::new(2.0, INK), egui::StrokeKind::Inside);
                if area_resp.clicked() {
                    picked = Some(i as u8 + 1);
                }
            }
            let txt = if n + miss == 0 {
                "–".to_string()
            } else {
                ratio(n, miss, wm)
            };
            p.text(r.center(), Align2::CENTER_CENTER, txt, theme::display(20.0), fg);
            p.text(
                r.left_top() + vec2(4.0, 3.0),
                Align2::LEFT_TOP,
                ((2 - row) * 3 + col + 1).to_string(),
                FontId::proportional(9.0),
                MUTED,
            );
        }
    }
    // posts and crossbar
    let frame = [
        goal.left_bottom(),
        goal.left_top(),
        goal.right_top(),
        goal.right_bottom(),
    ];
    p.add(Shape::line(frame.to_vec(), Stroke::new(4.0, theme::REVIEW)));
    let suggested = if c.suggested > 0 {
        format!("{} Ecken nur vorgeschlagen (Ball im Tor gesehen) · ", c.suggested)
    } else {
        String::new()
    };
    ui.label(small(if c.no_corner > 0 {
        format!(
            "{suggested}{} ohne Ecke · Ziffern 1–9 setzen die Ecke der Torszene am Abspielkopf (wie Ziffernblock)",
            c.no_corner
        )
    } else {
        format!("{suggested}Sicht des Schützen · Ziffern 1–9 ändern die Ecke")
    }));

    // Defence of the opponent
    heading(ui, "GEGEN ABWEHR");
    ui.horizontal_wrapped(|ui| {
        for (f, n, miss) in &c.defense {
            let label = if f.is_empty() {
                "unbekannt".to_string()
            } else {
                f.clone()
            };
            ui.label(
                egui::RichText::new(format!("{label}: {}", ratio(*n, *miss, wm)))
                    .size(13.0)
                    .color(INK),
            );
            ui.add_space(8.0);
        }
    });
    ui.label(small(
        "Formation aus hb stats (formations.csv); „andere“ zählt als unbekannt.",
    ));
    picked.map(Click::Corner).or(out)
}

/// The detail of zone `z`: take-off points, corners, the shots (click jumps to the scene),
/// the opponent from the same zone.
fn zone_detail(ui: &mut egui::Ui, c: &ShotChart, opp: &ShotChart, side: &str, z: &str, wm: bool) -> Option<Click> {
    let mut out = None;
    let i = model::ZONES.iter().position(|(k, _)| *k == z)?;
    let (g, n) = c.zone_values()[i];
    let (tg, tn) = opp.zone_values()[i];
    let team = if side == "heim" { "HEIM" } else { "GAST" };
    ui.add_space(8.0);
    egui::Frame::new()
        .stroke(Stroke::new(2.0, INK))
        .corner_radius(6.0)
        .inner_margin(10.0)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(format!("{} · {team}", crate::zonemap::label(z).to_uppercase()))
                        .font(theme::display(17.0))
                        .color(INK),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("schließen").clicked() {
                        out = Some(Click::Zone(None));
                    }
                });
            });
            let rate = |g: usize, n: usize| (100 * g).checked_div(n).map_or("–".into(), |q| format!("{q} %"));
            ui.label(small(if wm {
                format!(
                    "{g} Tore aus {n} Würfen · {} · Gegner aus dieser Zone {tg}/{tn}",
                    rate(g, n)
                )
            } else {
                format!("{g} Tore · Gegner aus dieser Zone {tg}")
            }));
            let rows: Vec<&model::ShotRow> = c.shots.iter().filter(|r| r.zone == z).collect();
            let dots: Vec<(f64, f64, bool)> = rows
                .iter()
                .filter_map(|r| r.xy.map(|(x, y)| (y, 20.0 - x, r.goal)))
                .collect();
            let w = ui.available_width().min(300.0);
            let map = crate::zonemap::Map {
                values: c.zone_values(),
                rates: wm,
                selected: Some(z),
                dots,
                dim: true,
                pick_any: false,
            };
            if let Some(k) = crate::zonemap::show(ui, w, &map) {
                out = Some(Click::Zone(Some(k.to_string())));
            }
            ui.label(small("Genaue Absprungpunkte: dunkel Tor, hell kein Tor."));
            // corners of this zone's shots
            let mut corners = [0usize; 9];
            for r in &rows {
                if (1..=9).contains(&r.corner) {
                    corners[r.corner as usize - 1] += 1;
                }
            }
            ui.add_space(4.0);
            ui.label(small("ECKEN AUS DIESER ZONE"));
            egui::Grid::new(("zone_corners", z))
                .spacing(vec2(2.0, 2.0))
                .show(ui, |ui| {
                    for row in [[7u8, 8, 9], [4, 5, 6], [1, 2, 3]] {
                        for k in row {
                            let n = corners[k as usize - 1];
                            let (r, _) = ui.allocate_exact_size(vec2(34.0, 24.0), Sense::hover());
                            ui.painter()
                                .rect_filled(r, 2.0, if n > 0 { ACCENT.gamma_multiply(0.45) } else { PAPER });
                            ui.painter().text(
                                r.center(),
                                Align2::CENTER_CENTER,
                                if n > 0 { n.to_string() } else { "·".into() },
                                theme::display(13.0),
                                if n > 0 { INK } else { LINE },
                            );
                        }
                        ui.end_row();
                    }
                });
            ui.add_space(6.0);
            ui.label(small("WÜRFE · Klick springt zur Szene"));
            for r in &rows {
                let txt = format!(
                    "{}  {}  {}  Ecke {}{}",
                    if r.game_time.is_empty() {
                        "–".to_string()
                    } else {
                        r.game_time.clone()
                    },
                    model::shot_result_label(&r.result),
                    if r.number > 0 {
                        format!("#{}", r.number)
                    } else {
                        "ohne Nr.".into()
                    },
                    if r.corner > 0 {
                        r.corner.to_string()
                    } else {
                        "–".into()
                    },
                    model::SHOT_TYPES
                        .iter()
                        .find(|(k, _)| !k.is_empty() && *k == r.shot_type)
                        .map_or(String::new(), |(_, l)| format!(" · {l}")),
                );
                let col = if r.goal { INK } else { MUTED };
                if ui
                    .add(egui::Button::new(egui::RichText::new(txt).size(12.0).color(col)).frame(false))
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    out = Some(Click::Scene(r.scene));
                }
            }
            if rows.is_empty() {
                ui.label(small("Keine Würfe aus dieser Zone."));
            }
        });
    out
}
