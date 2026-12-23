//! „Statistik“ tab: course of the score, efficiency of both teams, a table per player and the
//! goalkeepers, computed by hb_matchstats (the same figures as the HTML report).

use crate::model::Scene;
use crate::theme::{self, INK, LINE, MUTED, PAPER};
use egui::{Align2, FontId, Sense, Stroke, pos2, vec2};
use hb_matchstats::{self as ms, Stats, game_time};

/// The input of hb_matchstats from what the viewer has loaded.
pub fn input(
    events: &[ms::Event],
    scenes: &[Scene],
    rosters: &std::collections::HashMap<String, Vec<u32>>,
    running: &std::collections::HashMap<(String, u32), crate::model::PlayerStats>,
    half_minutes: f64,
) -> ms::Input {
    ms::Input {
        events: events.to_vec(),
        scenes: scenes
            .iter()
            .map(|s| ms::Scene {
                kind: s.kind.clone(),
                side: s.side.clone(),
                detail: s.detail.clone(),
                categories: s.categories.clone(),
                number: s.players.first().map_or(0, |p| p.number as i64),
                zone: s.shot.as_ref().map(|sh| sh.zone.clone()).unwrap_or_default(),
                rejected: s.rejected(),
            })
            .collect(),
        running: running
            .iter()
            .map(|((side, n), p)| ms::Running {
                side: side.clone(),
                number: *n as i64,
                distance_m: p.distance_m,
            })
            .collect(),
        roster: rosters
            .iter()
            .map(|(side, ns)| (side.clone(), ns.iter().map(|&n| n as i64).collect()))
            .collect(),
        half_minutes,
    }
}

fn small(text: impl Into<String>) -> egui::RichText {
    egui::RichText::new(text).size(11.0).color(MUTED)
}

/// Score difference over the game, half-time line, and the figures of the course.
pub fn score_course(ui: &mut egui::Ui, st: &Stats) {
    ui.label(
        egui::RichText::new(format!(
            "Halbzeit {}:{} · Ende {}:{}",
            st.half_time.0, st.half_time.1, st.full_time.0, st.full_time.1
        ))
        .size(13.0)
        .color(INK),
    );
    let w = ui.available_width();
    let h = 120.0;
    let (area, resp) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    let p = ui.painter_at(area);
    p.rect_filled(area, 4.0, PAPER);
    let end_min = st.stretches.last().map_or(2.0 * st.half_minutes, |s| s.to_min).max(1.0);
    let max = st
        .timeline
        .iter()
        .map(|q| (q.home - q.guest).abs())
        .max()
        .unwrap_or(0)
        .max(2) as f32;
    let (l, r) = (area.left() + 26.0, area.right() - 6.0);
    let mid = area.center().y;
    let half_h = h / 2.0 - 10.0;
    let x = |min: f64| l + (r - l) * (min / end_min) as f32;
    let y = |d: i64| mid - half_h * d as f32 / max;
    p.line_segment([pos2(l, mid), pos2(r, mid)], Stroke::new(1.0, LINE));
    let hx = x(st.half_minutes);
    p.line_segment(
        [pos2(hx, area.top() + 4.0), pos2(hx, area.bottom() - 4.0)],
        Stroke::new(1.0, MUTED),
    );
    p.text(
        pos2(hx + 3.0, area.top() + 3.0),
        Align2::LEFT_TOP,
        "HZ",
        FontId::proportional(9.0),
        MUTED,
    );
    let tick = FontId::proportional(9.0);
    let m = max as i64;
    p.text(
        pos2(l - 4.0, y(m)),
        Align2::RIGHT_CENTER,
        format!("+{m}"),
        tick.clone(),
        MUTED,
    );
    p.text(pos2(l - 4.0, y(-m)), Align2::RIGHT_CENTER, format!("−{m}"), tick, MUTED);
    p.text(
        pos2(l + 3.0, area.top() + 3.0),
        Align2::LEFT_TOP,
        "Heim vorn",
        FontId::proportional(9.0),
        MUTED,
    );
    p.text(
        pos2(l + 3.0, area.bottom() - 3.0),
        Align2::LEFT_BOTTOM,
        "Gast vorn",
        FontId::proportional(9.0),
        MUTED,
    );
    // step line of the difference, coloured by who leads
    let mut prev = (0.0, 0i64);
    let seg = |a: (f64, i64), b_min: f64| {
        let col = if a.1 > 0 {
            theme::home()
        } else if a.1 < 0 {
            theme::guest()
        } else {
            MUTED
        };
        p.line_segment([pos2(x(a.0), y(a.1)), pos2(x(b_min), y(a.1))], Stroke::new(2.5, col));
    };
    for q in &st.timeline {
        let m = q.second / 60.0;
        seg(prev, m);
        p.line_segment(
            [pos2(x(m), y(prev.1)), pos2(x(m), y(q.home - q.guest))],
            Stroke::new(1.0, MUTED),
        );
        prev = (m, q.home - q.guest);
    }
    seg(prev, end_min);
    if let Some(hp) = resp.hover_pos() {
        let m = ((hp.x - l) / (r - l)) as f64 * end_min;
        if let Some(q) = st.timeline.iter().rev().find(|q| q.second / 60.0 <= m) {
            p.text(
                pos2(area.right() - 6.0, area.top() + 3.0),
                Align2::RIGHT_TOP,
                format!("{} · {}:{}", game_time(q.second), q.home, q.guest),
                FontId::proportional(11.0),
                INK,
            );
        }
    }
    let [th, tg] = &st.teams;
    let lead = |t: &ms::Team| {
        if t.max_lead > 0 {
            format!("+{} ({})", t.max_lead, game_time(t.max_lead_s))
        } else {
            "–".into()
        }
    };
    let run = |t: &ms::Team| {
        if t.best_run.goals > 1 {
            format!(
                "{}:0 ({}–{})",
                t.best_run.goals,
                game_time(t.best_run.from_s),
                game_time(t.best_run.to_s)
            )
        } else {
            "–".into()
        }
    };
    let line = |ui: &mut egui::Ui, label: &str, a: String, b: String| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label(small(label));
            ui.label(egui::RichText::new(format!("Heim {a}")).size(12.0).color(INK));
            ui.label(small("·"));
            ui.label(egui::RichText::new(format!("Gast {b}")).size(12.0).color(INK));
        });
    };
    line(ui, "Höchste Führung", lead(th), lead(tg));
    line(ui, "Längste Serie", run(th), run(tg));
    ui.label(small(format!(
        "Führungswechsel {} · Ausgleiche {}",
        st.lead_changes, st.equalisers
    )));
}
