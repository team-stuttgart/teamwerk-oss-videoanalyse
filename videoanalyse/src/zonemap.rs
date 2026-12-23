//! The 10 shot zones drawn on a half court (goal at the top, the shooter's left on the left),
//! with goals/shots per zone, a colour by scoring rate and click to pick a zone. The zones
//! follow `hb_scenes::shot_zone` (design.md of shot-zones, D1).

use crate::model::ZONES;
use crate::theme::{self, ACCENT, INK, LINE, MUTED, PAPER, REVIEW, WHITE};
use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Shape, Stroke, pos2, vec2};
use hb_scenes as hs;

/// Shown depth of the court in front of the goal line, metres.
const DEPTH_M: f32 = 15.2;
/// Half width of the court, metres.
const HALF_W_M: f32 = 10.0;
/// A click this close to the 7m mark picks the 7m zone (metres).
const SEVEN_M_PICK_M: f32 = 0.8;

/// Ring sectors per zone: (zone, inner radius, outer radius, from angle, to angle); angles
/// from the goal line at the shooter's left (0°) to his right (180°).
const SECTORS: [(&str, f32, f32, f32, f32); 9] = [
    (hs::ZONE_WING_LEFT, 0.0, 9.0, 0.0, 32.0),
    (hs::ZONE_SIX_LEFT, 0.0, 9.0, 32.0, 72.0),
    (hs::ZONE_SIX_CENTRE, 0.0, 9.0, 72.0, 108.0),
    (hs::ZONE_SIX_RIGHT, 0.0, 9.0, 108.0, 148.0),
    (hs::ZONE_WING_RIGHT, 0.0, 9.0, 148.0, 180.0),
    (hs::ZONE_BACK_LEFT, 9.0, 13.0, 0.0, 65.0),
    (hs::ZONE_BACK_CENTRE, 9.0, 13.0, 65.0, 115.0),
    (hs::ZONE_BACK_RIGHT, 9.0, 13.0, 115.0, 180.0),
    (hs::ZONE_LONG, 13.0, 30.0, 0.0, 180.0),
];

/// Where the label of a zone goes: (left, depth) in metres.
fn label_at(zone: &str) -> (f32, f32) {
    match zone {
        hs::ZONE_WING_LEFT => (8.3, 3.0),
        hs::ZONE_WING_RIGHT => (-8.3, 3.0),
        hs::ZONE_SIX_LEFT => (5.0, 5.9),
        hs::ZONE_SIX_CENTRE => (-1.9, 7.6),
        hs::ZONE_SIX_RIGHT => (-5.0, 5.9),
        hs::ZONE_BACK_LEFT => (8.2, 9.9),
        hs::ZONE_BACK_CENTRE => (0.0, 11.0),
        hs::ZONE_BACK_RIGHT => (-8.2, 9.9),
        hs::ZONE_LONG => (0.0, 14.1),
        _ => (0.0, 7.0),
    }
}

/// Short name of a zone for the map: "AL", "6M", "RR" …
pub fn short(zone: &str) -> &'static str {
    match zone {
        hs::ZONE_WING_LEFT => "AL",
        hs::ZONE_WING_RIGHT => "AR",
        hs::ZONE_SIX_LEFT => "6L",
        hs::ZONE_SIX_CENTRE => "6M",
        hs::ZONE_SIX_RIGHT => "6R",
        hs::ZONE_BACK_LEFT => "RL",
        hs::ZONE_BACK_CENTRE => "RM",
        hs::ZONE_BACK_RIGHT => "RR",
        hs::ZONE_LONG => "FW",
        hs::ZONE_SEVEN_M => "7m",
        _ => "?",
    }
}

/// Label of a zone ("Rückraum Mitte"), the key if unknown.
pub fn label(zone: &str) -> &str {
    ZONES.iter().find(|(z, _)| *z == zone).map_or(zone, |(_, l)| l)
}

/// Traffic colour of a scoring rate.
pub fn rate_color(goals: usize, shots: usize) -> Color32 {
    if shots == 0 {
        return LINE;
    }
    let q = goals as f32 / shots as f32;
    if q >= 0.6 {
        Color32::from_rgb(0x22, 0xc5, 0x5e)
    } else if q >= 0.4 {
        Color32::from_rgb(0xf5, 0x9e, 0x0b)
    } else {
        Color32::from_rgb(0xef, 0x44, 0x44)
    }
}

/// What the map shows.
pub struct Map<'a> {
    /// (goals, shots) per zone in the order of ZONES
    pub values: [(usize, usize); 10],
    /// misses are marked: colour by scoring rate and "goals/shots"; else goals only
    pub rates: bool,
    pub selected: Option<&'a str>,
    /// shots to draw as dots: (shooter's left, depth from the goal line, goal)
    pub dots: Vec<(f64, f64, bool)>,
    /// only the selected zone in colour (the detail view)
    pub dim: bool,
    /// a click picks a zone (also one without shots)
    pub pick_any: bool,
}

/// Zone of a point in metres (left, depth); None in the goal area or off the court.
fn zone_at(l: f32, depth: f32) -> Option<&'static str> {
    if depth < 0.0 || depth > DEPTH_M || l.abs() > HALF_W_M {
        return None;
    }
    if (l * l + (depth - 7.0) * (depth - 7.0)).sqrt() <= SEVEN_M_PICK_M {
        return Some(hs::ZONE_SEVEN_M);
    }
    if (l * l + depth * depth).sqrt() < 6.0 {
        return None;
    }
    Some(hs::shot_zone(20.0 - depth as f64, l as f64, 20.0))
}

/// Sutherland–Hodgman: `poly` clipped to the court rectangle (in metres).
fn clip(poly: Vec<(f32, f32)>) -> Vec<(f32, f32)> {
    type Inside = fn(&(f32, f32)) -> bool;
    let edges: [(Inside, u8, f32); 4] = [
        (|p| p.0 >= -HALF_W_M, 0, -HALF_W_M),
        (|p| p.0 <= HALF_W_M, 0, HALF_W_M),
        (|p| p.1 >= 0.0, 1, 0.0),
        (|p| p.1 <= DEPTH_M, 1, DEPTH_M),
    ];
    let mut pts = poly;
    for (inside, axis, v) in edges {
        if pts.is_empty() {
            break;
        }
        let cut = |p: (f32, f32), q: (f32, f32)| {
            if axis == 0 {
                let t = (v - p.0) / (q.0 - p.0);
                (v, p.1 + t * (q.1 - p.1))
            } else {
                let t = (v - p.1) / (q.1 - p.1);
                (p.0 + t * (q.0 - p.0), v)
            }
        };
        let mut out = Vec::with_capacity(pts.len() + 4);
        for i in 0..pts.len() {
            let p = pts[(i + pts.len() - 1) % pts.len()];
            let q = pts[i];
            if inside(&q) {
                if !inside(&p) {
                    out.push(cut(p, q));
                }
                out.push(q);
            } else if inside(&p) {
                out.push(cut(p, q));
            }
        }
        pts = out;
    }
    pts
}

fn polar(r: f32, deg: f32) -> (f32, f32) {
    let a = deg.to_radians();
    (r * a.cos(), r * a.sin())
}

/// Draws the map `width` wide; returns the zone clicked.
pub fn show(ui: &mut egui::Ui, width: f32, m: &Map) -> Option<&'static str> {
    let s = width / (2.0 * HALF_W_M + 1.0);
    let size = vec2(width, (DEPTH_M + 0.6) * s);
    let (area, resp) = ui.allocate_exact_size(size, Sense::click());
    let p = ui.painter_at(area);
    p.rect_filled(area, 6.0, PAPER);
    let top = area.top() + 0.3 * s;
    let to = |l: f32, d: f32| -> Pos2 { pos2(area.center().x - l * s, top + d * s) };
    let max_goals = m.values.iter().map(|v| v.0).max().unwrap_or(0).max(1);
    let fill_of = |zone: &str| -> Color32 {
        let i = ZONES.iter().position(|(z, _)| *z == zone).unwrap_or(0);
        let (g, n) = m.values[i];
        let on = m.selected == Some(zone);
        if m.dim && !on {
            return Color32::from_gray(232);
        }
        let base = if n == 0 {
            Color32::from_gray(222)
        } else if m.rates {
            rate_color(g, n)
        } else {
            ACCENT.gamma_multiply(0.3 + 0.7 * g as f32 / max_goals as f32)
        };
        if m.rates && n > 0 {
            base.gamma_multiply(if on { 0.95 } else { 0.55 })
        } else {
            base
        }
    };
    let hover = resp
        .hover_pos()
        .and_then(|h| zone_at((area.center().x - h.x) / s, (h.y - top) / s));
    let mut marked: Vec<(bool, Vec<Pos2>)> = Vec::new();
    for (zone, ri, ro, a0, a1) in SECTORS {
        let fill = fill_of(zone);
        // one mesh without anti-aliasing per zone: no seams between the pieces
        let mut mesh = egui::Mesh::default();
        let steps = (((a1 - a0) / 4.0).ceil() as usize).max(1);
        for k in 0..steps {
            let (u, v) = (
                a0 + (a1 - a0) * k as f32 / steps as f32,
                a0 + (a1 - a0) * (k + 1) as f32 / steps as f32,
            );
            let quad = vec![polar(ri, u), polar(ro, u), polar(ro, v), polar(ri, v)];
            let q = clip(quad);
            if q.len() >= 3 {
                let base = mesh.vertices.len() as u32;
                for &(l, d) in &q {
                    mesh.colored_vertex(to(l, d), fill);
                }
                for t in 1..q.len() as u32 - 1 {
                    mesh.add_triangle(base, base + t, base + t + 1);
                }
            }
        }
        p.add(Shape::mesh(mesh));
        // outline
        let n = 48;
        let mut poly: Vec<(f32, f32)> = (0..=n)
            .map(|k| polar(ro, a0 + (a1 - a0) * k as f32 / n as f32))
            .collect();
        poly.extend((0..=n).rev().map(|k| polar(ri, a0 + (a1 - a0) * k as f32 / n as f32)));
        let poly = clip(poly);
        let pts: Vec<Pos2> = poly.iter().map(|&(l, d)| to(l, d)).collect();
        if m.selected == Some(zone) || hover == Some(zone) {
            marked.push((m.selected == Some(zone), pts));
        } else {
            p.add(Shape::closed_line(pts, Stroke::new(1.5, WHITE)));
        }
    }
    // hovered and selected outlines last, so no neighbour covers them
    marked.sort_by_key(|(sel, _)| *sel);
    for (sel, pts) in marked {
        let stroke = if sel {
            Stroke::new(3.0, INK)
        } else {
            Stroke::new(2.0, MUTED)
        };
        p.add(Shape::closed_line(pts, stroke));
    }
    // goal area, 9 m line, goal line, goal
    let six: Vec<Pos2> = (0..=60)
        .map(|k| polar(6.0, 180.0 * k as f32 / 60.0))
        .map(|(l, d)| to(l, d))
        .collect();
    // the goal area is a half disc: one convex polygon (no seams)
    p.add(Shape::convex_polygon(
        six.clone(),
        Color32::from_gray(205),
        Stroke::NONE,
    ));
    p.add(Shape::line(six, Stroke::new(2.0, WHITE)));
    p.line_segment([to(HALF_W_M, 0.0), to(-HALF_W_M, 0.0)], Stroke::new(2.0, WHITE));
    p.rect_filled(Rect::from_min_max(to(1.5, -0.3), to(-1.5, 0.0)), 1.0, REVIEW);
    // 7m mark
    let i7 = ZONES.iter().position(|(z, _)| *z == hs::ZONE_SEVEN_M).unwrap_or(9);
    let c7 = to(0.0, 7.0);
    let on7 = m.selected == Some(hs::ZONE_SEVEN_M);
    p.circle_filled(c7, 0.55 * s, if m.dim && !on7 { LINE } else { REVIEW });
    p.circle_stroke(
        c7,
        0.55 * s,
        Stroke::new(if on7 { 3.0 } else { 1.5 }, if on7 { INK } else { WHITE }),
    );
    p.text(
        c7,
        Align2::CENTER_CENTER,
        "7m",
        FontId::proportional((0.42 * s).clamp(8.0, 12.0)),
        WHITE,
    );
    let v7 = m.values[i7];
    if v7.1 > 0 && !m.dim {
        p.text(
            c7 - vec2(0.7 * s, 0.0),
            Align2::RIGHT_CENTER,
            value_text(v7, m.rates),
            theme::display((0.6 * s).clamp(11.0, 16.0)),
            INK,
        );
    }
    // labels
    let big = (0.62 * s).clamp(11.0, 18.0);
    for (zone, ..) in SECTORS {
        let i = ZONES.iter().position(|(z, _)| *z == zone).unwrap_or(0);
        let (l, d) = label_at(zone);
        let c = to(l, d);
        if m.dim && m.selected != Some(zone) {
            p.text(c, Align2::CENTER_CENTER, short(zone), FontId::proportional(10.0), MUTED);
            continue;
        }
        let v = m.values[i];
        if v.1 > 0 {
            p.text(
                c - vec2(0.0, big * 0.55),
                Align2::CENTER_CENTER,
                short(zone),
                FontId::proportional(11.0),
                INK,
            );
            p.text(
                c + vec2(0.0, big * 0.45),
                Align2::CENTER_CENTER,
                value_text(v, m.rates),
                theme::display(big),
                INK,
            );
        } else {
            p.text(c, Align2::CENTER_CENTER, short(zone), FontId::proportional(11.0), MUTED);
        }
    }
    for &(l, d, goal) in &m.dots {
        let q = to(l as f32, d as f32);
        if goal {
            p.circle_filled(q, 5.0, INK);
            p.circle_stroke(q, 5.0, Stroke::new(1.5, WHITE));
        } else {
            p.circle_filled(q, 5.0, WHITE);
            p.circle_stroke(q, 5.0, Stroke::new(1.5, INK));
        }
    }
    let can = |z: &str| {
        m.pick_any || {
            let i = ZONES.iter().position(|(k, _)| *k == z).unwrap_or(0);
            m.values[i].1 > 0
        }
    };
    if let Some(z) = hover.filter(|z| can(z)) {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        let r = resp.on_hover_text(label(z));
        if r.clicked() {
            return Some(z);
        }
    }
    None
}

fn value_text((g, n): (usize, usize), rates: bool) -> String {
    if rates { format!("{g}/{n}") } else { g.to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_follow_hb_scenes() {
        assert_eq!(zone_at(0.0, 7.0), Some(hs::ZONE_SEVEN_M));
        assert_eq!(zone_at(0.0, 3.0), None, "goal area");
        assert_eq!(zone_at(1.0, 11.0), Some(hs::ZONE_BACK_CENTRE));
        assert_eq!(zone_at(7.0, 2.0), Some(hs::ZONE_WING_LEFT));
        assert_eq!(zone_at(-4.0, 6.0), Some(hs::ZONE_SIX_RIGHT));
        assert_eq!(zone_at(0.0, 14.0), Some(hs::ZONE_LONG));
        // every sector's label lies in its zone
        for (z, ..) in SECTORS {
            let (l, d) = label_at(z);
            assert_eq!(zone_at(l, d), Some(z), "label of {z}");
        }
    }

    #[test]
    fn clip_keeps_the_court() {
        let q = clip(vec![(-12.0, -1.0), (12.0, -1.0), (12.0, 20.0), (-12.0, 20.0)]);
        assert!(
            q.iter()
                .all(|&(l, d)| l.abs() <= HALF_W_M + 1e-4 && (0.0..=DEPTH_M + 1e-4).contains(&d))
        );
        assert_eq!(q.len(), 4);
    }
}
