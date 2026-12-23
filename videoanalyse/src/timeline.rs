//! Timeline over the whole video: scene marks, playhead, click/drag to seek.
//!
//! The span around the active scene (or around the playhead) is drawn as a lens with
//! its own, larger scale; the rest of the game is squeezed into the remaining width.
//! Scenes that overlap in time are stacked into separate lanes.

use crate::model::{Filter, Phases, Scene};
use crate::theme;
use egui::{Rect, Sense, Stroke, Ui, pos2, vec2};

/// Share of the width the lens gets.
const LENS_SHARE: f32 = 0.34;
/// Shortest span shown in the lens (s).
const LENS_MIN_S: f64 = 40.0;
/// Lanes for overlapping scenes.
const LANES: usize = 3;
const LANE_H: f32 = 8.0;
const LANE_GAP: f32 = 3.0;

/// Maps video time to x by a piecewise-linear function (knots ascending in t and x).
#[derive(Debug, Clone, PartialEq)]
pub struct Scale {
    knots: Vec<(f64, f32)>,
}

impl Scale {
    pub fn linear(t0: f64, t1: f64, x0: f32, x1: f32) -> Scale {
        Scale {
            knots: vec![(t0, x0), (t1.max(t0 + 1e-9), x1)],
        }
    }

    /// `[t0, t1]` on `[x0, x1]` with the span `lens` enlarged to `share` of the width.
    /// Falls back to linear when the lens would not be larger than in a linear scale.
    pub fn lens(t0: f64, t1: f64, x0: f32, x1: f32, lens: (f64, f64), share: f32) -> Scale {
        let (a, b) = (lens.0.max(t0), lens.1.min(t1));
        let (span, w) = (t1 - t0, x1 - x0);
        if span <= 0.0 || b <= a || (b - a) / span >= share as f64 {
            return Scale::linear(t0, t1, x0, x1);
        }
        let rest = span - (b - a);
        let wl = (1.0 - share) * w * ((a - t0) / rest) as f32;
        let mut knots = vec![(t0, x0)];
        if a > t0 {
            knots.push((a, x0 + wl));
        }
        knots.push((b, x0 + wl + share * w));
        if b < t1 {
            knots.push((t1, x1));
        }
        Scale { knots }
    }

    pub fn x(&self, t: f64) -> f32 {
        let k = &self.knots;
        let (first, last) = (k[0], k[k.len() - 1]);
        if t <= first.0 {
            return first.1;
        }
        if t >= last.0 {
            return last.1;
        }
        let i = k.iter().position(|p| p.0 >= t).unwrap_or(k.len() - 1).max(1);
        let ((ta, xa), (tb, xb)) = (k[i - 1], k[i]);
        xa + ((t - ta) / (tb - ta).max(1e-9)) as f32 * (xb - xa)
    }

    pub fn t(&self, x: f32) -> f64 {
        let k = &self.knots;
        let (first, last) = (k[0], k[k.len() - 1]);
        if x <= first.1 {
            return first.0;
        }
        if x >= last.1 {
            return last.0;
        }
        let i = k.iter().position(|p| p.1 >= x).unwrap_or(k.len() - 1).max(1);
        let ((ta, xa), (tb, xb)) = (k[i - 1], k[i]);
        ta + ((x - xa) / (xb - xa).max(1e-6)) as f64 * (tb - ta)
    }
}

/// The span the lens shows: the active scene with a margin, else the playhead's surroundings.
pub fn lens_span(playhead: f64, current: Option<&Scene>) -> (f64, f64) {
    let (a, b) = match current {
        Some(s) => {
            let pad = ((s.end_s - s.start_s) * 0.15).max(2.0);
            (s.start_s - pad, s.end_s + pad)
        }
        None => (playhead - LENS_MIN_S / 2.0, playhead + LENS_MIN_S / 2.0),
    };
    if b - a < LENS_MIN_S {
        let c = (a + b) / 2.0;
        (c - LENS_MIN_S / 2.0, c + LENS_MIN_S / 2.0)
    } else {
        (a, b)
    }
}

/// Lane per scene so that scenes overlapping on screen sit in different lanes
/// (`spans` sorted by left edge; the fullest lane takes the rest).
pub fn pack(spans: &[(f32, f32)], lanes: usize) -> Vec<usize> {
    let mut ends = vec![f32::NEG_INFINITY; lanes.max(1)];
    spans
        .iter()
        .map(|&(a, b)| {
            let lane = ends.iter().position(|&e| e + 1.0 <= a).unwrap_or_else(|| {
                (0..ends.len())
                    .min_by(|&i, &j| ends[i].total_cmp(&ends[j]))
                    .unwrap_or(0)
            });
            ends[lane] = ends[lane].max(b);
            lane
        })
        .collect()
}

/// Tick step (s) in the lens so ticks are at least `min_px` apart.
fn lens_step(px_per_s: f32, min_px: f32) -> f64 {
    for s in [1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 300.0] {
        if s as f32 * px_per_s >= min_px {
            return s;
        }
    }
    600.0
}

fn mmss(t: f64) -> String {
    let s = t.max(0.0).round() as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// A scrub on the time row: pointer x, the time it set, the span the lens shows.
#[derive(Debug, Clone, Copy)]
struct Drag {
    x: f32,
    t: f64,
    span: (f64, f64),
}

/// Which edge of a scene block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    Start,
    End,
}

/// What the pointer hits in the scene lanes.
#[derive(Debug, Clone, PartialEq)]
pub enum Hit {
    /// a block's edge (key, edge)
    Edge(String, Edge),
    /// a block (key)
    Block(String),
    Free,
}

/// Grab width of a block edge (px).
const EDGE_PX: f32 = 4.0;
/// Pointer travel before a press in the lanes becomes a drag (px).
const DRAG_PX: f32 = 3.0;

/// What is under `pos` in the lanes: edges first (also of short blocks), then blocks; the
/// topmost (last drawn) wins.
pub fn hit(blocks: &[(String, Rect)], pos: egui::Pos2) -> Hit {
    for (key, r) in blocks.iter().rev() {
        if pos.y < r.top() - 2.0 || pos.y > r.bottom() + 2.0 {
            continue;
        }
        if r.width() >= 2.0 * EDGE_PX + 2.0 {
            if (pos.x - r.left()).abs() <= EDGE_PX {
                return Hit::Edge(key.clone(), Edge::Start);
            }
            if (pos.x - r.right()).abs() <= EDGE_PX {
                return Hit::Edge(key.clone(), Edge::End);
            }
        }
        if r.expand2(vec2(1.0, 2.0)).contains(pos) {
            return Hit::Block(key.clone());
        }
    }
    Hit::Free
}

/// A press in the lanes, until released: where it started, on what, the lens span frozen
/// for the whole gesture, and whether it became a drag.
#[derive(Debug, Clone)]
struct Press {
    x: f32,
    t: f64,
    on: Hit,
    span: (f64, f64),
    dragging: bool,
}

/// What the user did on the timeline.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Seek(f64),
    /// a click on a block: choose the scene (key) and go to its start
    Select(String, f64),
    /// a range dragged over free lanes (start, end)
    Mark(f64, f64),
    /// a block dragged: move the scene by dt seconds
    Move(String, f64),
    /// an edge dragged to a time
    Trim(String, Edge, f64),
    /// double click on a block
    Edit(String),
}

/// The timeline drawn this frame: its rectangle and time scale (to place windows over it).
#[derive(Debug, Clone)]
pub struct Shown {
    pub rect: Rect,
    pub scale: Scale,
}

/// The result of a gesture in the lanes when the pointer is released (None: a plain click,
/// handled as Seek or Select).
fn finish(p: &Press, t_now: f64, x_now: f32, scenes: &[Scene]) -> Option<Action> {
    if !p.dragging || (x_now - p.x).abs() < DRAG_PX {
        return None;
    }
    let scene = |k: &str| scenes.iter().find(|s| s.key == k);
    match &p.on {
        Hit::Free => {
            let (a, b) = (p.t.min(t_now), p.t.max(t_now));
            (b - a >= 0.5).then_some(Action::Mark(a, b))
        }
        Hit::Block(k) => {
            let dt = t_now - p.t;
            (dt.abs() >= 0.05).then(|| Action::Move(k.clone(), dt))
        }
        Hit::Edge(k, e) => {
            let s = scene(k)?;
            let v = match e {
                Edge::Start => t_now.min(s.end_s - hb_scenes::MIN_SCENE_S),
                Edge::End => t_now.max(s.start_s + hb_scenes::MIN_SCENE_S),
            };
            Some(Action::Trim(k.clone(), *e, v))
        }
    }
}

/// Draws the timeline over [0, t1]. The time row and the possession band scrub; in the scene
/// lanes a click seeks (on a block: chooses the scene), dragging free space marks a range,
/// dragging a block moves it, dragging its edge trims it, a double click opens it.
#[allow(clippy::too_many_arguments)] // the parts of the view the timeline shows
pub fn show(
    ui: &mut Ui,
    t1: f64,
    playhead: f64,
    scenes: &[Scene],
    filter: &Filter,
    current: Option<u32>,
    phases: Option<&Phases>,
    mark: (Option<f64>, Option<f64>),
    part_starts: &[f64],
) -> (Option<Action>, Shown) {
    let band_h = if phases.is_some() { 10.0 } else { 0.0 };
    let lanes_h = LANES as f32 * LANE_H + (LANES - 1) as f32 * LANE_GAP;
    let (rect, resp) = ui.allocate_exact_size(
        vec2(ui.available_width(), 18.0 + band_h + lanes_h + 8.0 + 6.0),
        Sense::click_and_drag(),
    );
    let p = ui.painter_at(rect);
    let lane = Rect::from_min_max(
        pos2(rect.left(), rect.top() + 18.0 + band_h),
        pos2(rect.right(), rect.bottom() - 6.0),
    );
    let cur_scene = current.and_then(|id| scenes.iter().find(|s| s.id == id));
    let scale_for = |span: (f64, f64)| {
        let (a, b) = (span.0.max(0.0), span.1.min(t1));
        let s = Scale::lens(0.0, t1, lane.left(), lane.right(), (a, b), LENS_SHARE);
        let lens = (s != Scale::linear(0.0, t1, lane.left(), lane.right())).then_some((a, b));
        (s, lens)
    };
    let key = resp.id.with("drag");
    let pkey = resp.id.with("press");
    let held = resp.is_pointer_button_down_on() || resp.dragged();
    let pointer = resp.interact_pointer_pos();
    let mut action = None;
    let press: Option<Press> = ui.data(|d| d.get_temp(pkey));
    let scrub: Option<Drag> = ui.data(|d| d.get_temp(key));
    // A new press: in the lanes it starts a gesture with the lens frozen, above it scrubs.
    let in_lanes = |pos: egui::Pos2| pos.y >= lane.top();
    let mut press = press;
    let mut scrub_seek = None;
    let (sc, lens) = if let Some(pr) = press.as_mut() {
        let (s, l) = scale_for(pr.span);
        if let (true, Some(pos)) = (held, pointer) {
            if !pr.dragging && (pos.x - pr.x).abs() >= DRAG_PX {
                pr.dragging = true;
            }
            ui.data_mut(|d| d.insert_temp(pkey, pr.clone()));
        }
        (s, l)
    } else if let (true, Some(pos), None) = (held, pointer, scrub)
        && in_lanes(pos)
    {
        let span = lens_span(playhead, cur_scene);
        let (s, l) = scale_for(span);
        // the hit is decided with this frame's blocks below
        let pr = Press {
            x: pos.x,
            t: s.t(pos.x).clamp(0.0, t1),
            on: Hit::Free,
            span,
            dragging: false,
        };
        press = Some(pr);
        (s, l)
    } else {
        // Scrubbing above the lanes: the press seeks where it hits and centres the lens
        // there; dragging moves the time by the pointer's movement (fine in the lens, coarse
        // outside), and the lens follows once the time nears an edge.
        match (held, pointer.map(|p| p.x)) {
            (true, Some(x)) => {
                let st = match scrub {
                    Some(mut st) => {
                        let (s, lens) = scale_for(st.span);
                        if x != st.x {
                            st.t = (st.t + s.t(x) - s.t(st.x)).clamp(0.0, t1);
                            st.x = x;
                            scrub_seek = Some(st.t);
                        }
                        if let Some((a, b)) = lens {
                            let m = (b - a) * 0.1;
                            let shift = if st.t > b - m {
                                st.t - (b - m)
                            } else if st.t < a + m {
                                st.t - (a + m)
                            } else {
                                0.0
                            };
                            let w = st.span.1 - st.span.0;
                            let a = (st.span.0 + shift).clamp(0.0, (t1 - w).max(0.0));
                            st.span = (a, a + w);
                        }
                        st
                    }
                    None => {
                        let now = lens_span(playhead, cur_scene);
                        let (s, lens) = scale_for(now);
                        let t = s.t(x).clamp(0.0, t1);
                        scrub_seek = Some(t);
                        let inside = lens.is_some_and(|(a, b)| t >= a && t <= b);
                        Drag {
                            x,
                            t,
                            span: if inside { now } else { lens_span(t, None) },
                        }
                    }
                };
                ui.data_mut(|d| d.insert_temp(key, st));
                scale_for(st.span)
            }
            _ => {
                ui.data_mut(|d| d.remove::<Drag>(key));
                scale_for(lens_span(playhead, cur_scene))
            }
        }
    };
    if let Some(t) = scrub_seek {
        action = Some(Action::Seek(t));
    }
    let playhead = if scrub_seek.is_some() {
        scrub_seek.unwrap_or(playhead)
    } else {
        playhead
    };

    // Scenes in lanes with this frame's scale (blocks of a running drag drawn shifted below).
    let mut shown: Vec<&Scene> = scenes.iter().filter(|s| filter.shows(s)).collect();
    shown.sort_by(|a, b| a.start_s.total_cmp(&b.start_s));
    let spans: Vec<(f32, f32)> = shown
        .iter()
        .map(|s| (sc.x(s.start_s), sc.x(s.end_s).max(sc.x(s.start_s) + 3.0)))
        .collect();
    let lanes = pack(&spans, LANES);
    let top = lane.top() + 7.0;
    let rects: Vec<Rect> = spans
        .iter()
        .zip(&lanes)
        .map(|(&(a, b), &l)| {
            let y = top + l as f32 * (LANE_H + LANE_GAP);
            Rect::from_min_max(pos2(a, y), pos2(b, y + LANE_H))
        })
        .collect();
    let blocks: Vec<(String, Rect)> = shown.iter().zip(&rects).map(|(s, r)| (s.key.clone(), *r)).collect();

    // The gesture in the lanes: decide what the new press hit; on release, act.
    let pointer_t = pointer.map(|p| sc.t(p.x).clamp(0.0, t1));
    if let Some(pr) = press.as_mut() {
        if !ui.data(|d| d.get_temp::<Press>(pkey).is_some()) {
            if let Some(pos) = pointer {
                pr.on = hit(&blocks, pos);
            }
            ui.data_mut(|d| d.insert_temp(pkey, pr.clone()));
        }
        if !held {
            ui.data_mut(|d| d.remove::<Press>(pkey));
            let (x_now, t_now) = match (pointer, pointer_t) {
                (Some(p), Some(t)) => (p.x, t),
                _ => (pr.x, pr.t),
            };
            action = finish(pr, t_now, x_now, scenes).or_else(|| match &pr.on {
                Hit::Block(k) | Hit::Edge(k, _) => scenes
                    .iter()
                    .find(|s| &s.key == k)
                    .map(|s| Action::Select(k.clone(), s.start_s)),
                Hit::Free => Some(Action::Seek(pr.t)),
            });
        }
    }
    // press and release within one frame (no press stored): a click
    if action.is_none()
        && press.is_none()
        && resp.clicked()
        && let Some(pos) = resp.interact_pointer_pos()
        && in_lanes(pos)
    {
        action = match hit(&blocks, pos) {
            Hit::Block(k) | Hit::Edge(k, _) => scenes
                .iter()
                .find(|s| s.key == k)
                .map(|s| Action::Select(k.clone(), s.start_s)),
            Hit::Free => Some(Action::Seek(sc.t(pos.x).clamp(0.0, t1))),
        };
    }
    // The first click chose the scene and may have moved the lens: the double click opens
    // the scene of that click, not what lies under the pointer now.
    let ckey = resp.id.with("clicked");
    if let Some(Action::Select(k, _)) = &action {
        ui.data_mut(|d| d.insert_temp(ckey, k.clone()));
    }
    if resp.double_clicked()
        && let Some(pos) = resp.interact_pointer_pos().or(resp.hover_pos())
        && in_lanes(pos)
    {
        let first: Option<String> = ui.data(|d| d.get_temp(ckey));
        let k = first.or(match hit(&blocks, pos) {
            Hit::Block(k) | Hit::Edge(k, _) => Some(k),
            Hit::Free => None,
        });
        if let Some(k) = k {
            action = Some(Action::Edit(k));
        }
    } else if action.as_ref().is_some_and(|a| !matches!(a, Action::Select(..))) {
        ui.data_mut(|d| d.remove::<String>(ckey));
    }
    let live = press.as_ref().filter(|pr| pr.dragging && held).cloned();

    p.rect_filled(lane, 3.0, theme::PAPER);
    // The lens: white, framed, with guide lines up to the tick row.
    if let Some((a, b)) = lens {
        let (xa, xb) = (sc.x(a), sc.x(b));
        let r = Rect::from_min_max(pos2(xa, lane.top()), pos2(xb, lane.bottom()));
        p.rect_filled(r, 0.0, theme::WHITE);
        p.rect_filled(
            Rect::from_min_max(pos2(xa, rect.top()), pos2(xb, rect.top() + 13.0)),
            2.0,
            theme::PAPER,
        );
        for x in [xa, xb] {
            p.line_segment(
                [pos2(x, rect.top()), pos2(x, lane.top())],
                Stroke::new(1.0, theme::LINE),
            );
            p.line_segment(
                [pos2(x, lane.top()), pos2(x, lane.bottom())],
                Stroke::new(1.0, theme::MUTED),
            );
        }
        p.line_segment(
            [pos2(xa, lane.bottom() - 1.0), pos2(xb, lane.bottom() - 1.0)],
            Stroke::new(2.0, theme::ACCENT),
        );
    }
    // The marked range (I/O, or the range being dragged): an accent band over the lanes.
    let mark = match (&live, pointer_t) {
        (Some(Press { on: Hit::Free, t, .. }), Some(tn)) => (Some(*t), Some(tn)),
        _ => mark,
    };
    if mark.0.is_some() || mark.1.is_some() {
        let (a, b) = match mark {
            (Some(a), Some(b)) => (a.min(b), a.max(b)),
            (Some(a), None) => (a, a),
            (None, b) => (b.unwrap_or(0.0), b.unwrap_or(0.0)),
        };
        let (xa, xb) = (sc.x(a), sc.x(b));
        let band = Rect::from_min_max(pos2(xa, lane.top()), pos2(xb.max(xa + 2.0), lane.bottom()));
        p.rect_filled(band, 0.0, theme::ACCENT.gamma_multiply(0.35));
        for x in [xa, xb] {
            p.line_segment(
                [pos2(x, lane.top() - 4.0), pos2(x, lane.bottom())],
                Stroke::new(2.0, theme::ACCENT),
            );
        }
    }
    // Ticks: fine ones in the lens, minutes outside; labels never overlap or leave the rect.
    let font = egui::FontId::proportional(10.0);
    let mut taken: Vec<(f32, f32)> = Vec::new();
    let label = |x: f32, text: String, color: egui::Color32, taken: &mut Vec<(f32, f32)>| {
        let g = p.layout_no_wrap(text, font.clone(), color);
        let (l, r) = (x + 2.0, x + 2.0 + g.size().x);
        if r > rect.right() || taken.iter().any(|&(a, b)| l < b + 6.0 && r + 6.0 > a) {
            return;
        }
        taken.push((l, r));
        p.galley(pos2(l, rect.top() + 1.0), g, color);
    };
    if let Some((a, b)) = lens {
        let step = lens_step((sc.x(b) - sc.x(a)) / (b - a) as f32, 9.0);
        let every = lens_step((sc.x(b) - sc.x(a)) / (b - a) as f32, 44.0);
        let mut m = (a / step).ceil() * step;
        while m <= b {
            let x = sc.x(m);
            let big = (m / every).fract().abs() < 1e-6;
            p.line_segment(
                [pos2(x, lane.top()), pos2(x, lane.top() + if big { 6.0 } else { 3.0 })],
                Stroke::new(1.0, if big { theme::MUTED } else { theme::LINE }),
            );
            if big {
                label(x, mmss(m), theme::INK, &mut taken);
            }
            m += step;
        }
    }
    let in_lens = |t: f64| lens.is_some_and(|(a, b)| t >= a && t <= b);
    let mut m = 0.0;
    while m <= t1 {
        if !in_lens(m) {
            let x = sc.x(m);
            p.line_segment(
                [pos2(x, lane.top()), pos2(x, lane.top() + 4.0)],
                Stroke::new(1.0, theme::LINE),
            );
            if ((m / 60.0) as u64).is_multiple_of(5) {
                label(x, format!("{}′", (m / 60.0) as u64), theme::MUTED, &mut taken);
            }
        }
        m += 60.0;
    }
    if let Some(ph) = phases {
        // Possession band: attacks in team colour, pauses grey.
        let (top, bottom) = (rect.top() + 17.0, rect.top() + 17.0 + band_h - 2.0);
        let span = |a: f64, b: f64| Rect::from_min_max(pos2(sc.x(a), top), pos2(sc.x(b).max(sc.x(a) + 1.0), bottom));
        for a in &ph.attacks {
            let c = if a.side == "heim" {
                theme::home()
            } else {
                theme::guest()
            };
            p.rect_filled(span(a.start_s, a.end_s).shrink2(vec2(0.5, 0.0)), 1.0, c);
        }
        for q in &ph.pauses {
            p.rect_filled(span(q.start_s, q.end_s), 1.0, theme::PAUSE);
        }
    }
    // Part boundaries (change video-parts): a line over band and lanes, „Teil n“ at the top.
    for (i, &b) in part_starts.iter().enumerate() {
        let x = sc.x(b);
        p.line_segment(
            [pos2(x, rect.top() + 12.0), pos2(x, lane.bottom())],
            Stroke::new(1.5, theme::MUTED),
        );
        label(x + 2.0, format!("Teil {}", i + 2), theme::MUTED, &mut taken);
    }
    // A block being dragged: drawn at its new place.
    let dragged = |s: &Scene, r: Rect| -> Rect {
        let (Some(pr), Some(tn)) = (&live, pointer_t) else {
            return r;
        };
        match &pr.on {
            Hit::Block(k) if *k == s.key => {
                let dt = tn - pr.t;
                Rect::from_min_max(
                    pos2(sc.x(s.start_s + dt), r.top()),
                    pos2(sc.x(s.end_s + dt).max(sc.x(s.start_s + dt) + 3.0), r.bottom()),
                )
            }
            Hit::Edge(k, Edge::Start) if *k == s.key => {
                Rect::from_min_max(pos2(sc.x(tn.min(s.end_s - hb_scenes::MIN_SCENE_S)), r.top()), r.max)
            }
            Hit::Edge(k, Edge::End) if *k == s.key => Rect::from_min_max(
                r.min,
                pos2(sc.x(tn.max(s.start_s + hb_scenes::MIN_SCENE_S)), r.bottom()),
            ),
            _ => r,
        }
    };
    let mut active = None;
    for (s, r) in shown.iter().zip(&rects) {
        let r = dragged(s, *r);
        if Some(s.id) == current {
            active = Some((s, r));
            continue;
        }
        let fill = if s.review == crate::model::REJECTED {
            theme::kind_color(&s.kind).gamma_multiply(0.25)
        } else {
            theme::kind_color(&s.kind)
        };
        p.rect_filled(r, 2.0, fill);
        if s.needs_review {
            p.rect_stroke(r, 2.0, Stroke::new(1.0, theme::REVIEW), egui::StrokeKind::Inside);
        }
    }
    if let Some((s, r)) = active {
        p.rect_filled(r.expand(1.5), 3.0, theme::INK);
        p.rect_filled(r.shrink(1.0), 1.5, theme::kind_color(&s.kind));
    }
    let x = sc.x(playhead);
    p.line_segment(
        [pos2(x, rect.top() + 14.0), pos2(x, rect.bottom())],
        Stroke::new(2.0, theme::INK),
    );
    p.add(egui::Shape::convex_polygon(
        vec![
            pos2(x - 5.0, rect.top() + 10.0),
            pos2(x + 5.0, rect.top() + 10.0),
            pos2(x, rect.top() + 17.0),
        ],
        theme::INK,
        Stroke::NONE,
    ));
    // Hover: cursor and hint for what a press would do.
    if let Some(pos) = resp.hover_pos() {
        let (cursor, text) = if let Some(pr) = &live {
            match (&pr.on, pointer_t) {
                (Hit::Free, Some(t)) => (
                    egui::CursorIcon::Crosshair,
                    format!("{} – {} · loslassen: neue Szene", mmss(pr.t.min(t)), mmss(pr.t.max(t))),
                ),
                (Hit::Block(_), Some(t)) => (
                    egui::CursorIcon::Grabbing,
                    format!("verschieben um {:+.1} s", t - pr.t).replace('.', ","),
                ),
                (_, t) => (egui::CursorIcon::ResizeHorizontal, mmss(t.unwrap_or(pr.t))),
            }
        } else if !in_lanes(pos) {
            (
                egui::CursorIcon::PointingHand,
                format!("{} · ziehen: spulen", mmss(sc.t(pos.x))),
            )
        } else {
            match hit(&blocks, pos) {
                Hit::Edge(k, e) => {
                    let s = scenes.iter().find(|s| s.key == k);
                    (
                        egui::CursorIcon::ResizeHorizontal,
                        format!(
                            "{} · ziehen: {} ändern",
                            s.map_or(String::new(), |s| s.title.clone()),
                            if e == Edge::Start { "Beginn" } else { "Ende" }
                        ),
                    )
                }
                Hit::Block(k) => {
                    let s = scenes.iter().find(|s| s.key == k);
                    (
                        egui::CursorIcon::Grab,
                        format!(
                            "{} · {} · Klick: wählen · ziehen: verschieben · Doppelklick: bearbeiten",
                            s.map_or(String::new(), |s| s.title.clone()),
                            s.map_or(String::new(), |s| mmss(s.start_s))
                        ),
                    )
                }
                Hit::Free => (
                    egui::CursorIcon::Crosshair,
                    format!("{} · Klick: springen · ziehen: neue Szene", mmss(sc.t(pos.x))),
                ),
            }
        };
        resp.on_hover_cursor(cursor).on_hover_text_at_pointer(text);
    }
    (action, Shown { rect, scale: sc })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_roundtrip() {
        let s = Scale::linear(0.0, 300.0, 100.0, 700.0);
        assert_eq!(s.x(150.0), 400.0);
        assert_eq!(s.t(400.0), 150.0);
        assert_eq!(s.x(-5.0), 100.0);
        assert_eq!(s.t(900.0), 300.0);
    }

    #[test]
    fn lens_enlarges_its_span() {
        // 1 h on 1000 px; the lens 60 s gets 340 px, the rest keeps its order.
        let s = Scale::lens(0.0, 3600.0, 0.0, 1000.0, (1800.0, 1860.0), 0.34);
        assert!((s.x(1860.0) - s.x(1800.0) - 340.0).abs() < 1e-3);
        assert!(s.x(1799.0) < s.x(1800.0) && s.x(1861.0) > s.x(1860.0));
        assert_eq!(s.x(0.0), 0.0);
        assert_eq!(s.x(3600.0), 1000.0);
        for t in [10.0, 1700.0, 1830.0, 1900.0, 3500.0] {
            assert!((s.t(s.x(t)) - t).abs() < 1e-3, "{t}");
        }
        // a lens at the start has no left part
        let s = Scale::lens(0.0, 3600.0, 0.0, 1000.0, (0.0, 60.0), 0.34);
        assert!((s.x(60.0) - 340.0).abs() < 1e-3);
        // a short video: the lens would not enlarge, linear
        let s = Scale::lens(0.0, 100.0, 0.0, 1000.0, (10.0, 60.0), 0.34);
        assert_eq!(s, Scale::linear(0.0, 100.0, 0.0, 1000.0));
    }

    #[test]
    fn lens_span_has_a_minimum() {
        let (a, b) = lens_span(100.0, None);
        assert_eq!((a, b), (80.0, 120.0));
    }

    #[test]
    fn overlapping_scenes_get_lanes() {
        let lanes = pack(
            &[(0.0, 50.0), (10.0, 20.0), (30.0, 60.0), (55.0, 70.0), (80.0, 90.0)],
            3,
        );
        assert_eq!(lanes, vec![0, 1, 1, 0, 0]);
        // more overlaps than lanes: the lane that ends first
        let lanes = pack(&[(0.0, 50.0), (1.0, 40.0), (2.0, 30.0), (3.0, 9.0)], 3);
        assert_eq!(lanes, vec![0, 1, 2, 2]);
    }

    fn block(k: &str, a: f32, b: f32) -> (String, Rect) {
        (k.into(), Rect::from_min_max(pos2(a, 10.0), pos2(b, 18.0)))
    }

    #[test]
    fn hits_edges_blocks_and_free_space() {
        let bs = [block("a", 100.0, 160.0), block("b", 300.0, 304.0)];
        assert_eq!(hit(&bs, pos2(101.0, 14.0)), Hit::Edge("a".into(), Edge::Start));
        assert_eq!(hit(&bs, pos2(158.0, 14.0)), Hit::Edge("a".into(), Edge::End));
        assert_eq!(hit(&bs, pos2(130.0, 14.0)), Hit::Block("a".into()));
        // too short for edges: the whole block moves
        assert_eq!(hit(&bs, pos2(301.0, 14.0)), Hit::Block("b".into()));
        assert_eq!(hit(&bs, pos2(200.0, 14.0)), Hit::Free);
        assert_eq!(hit(&bs, pos2(130.0, 40.0)), Hit::Free);
    }

    fn scene(key: &str, a: f64, b: f64) -> Scene {
        Scene {
            key: key.into(),
            start_s: a,
            anchor_s: a,
            end_s: b,
            ..Default::default()
        }
    }

    #[test]
    fn gestures_end_in_actions() {
        let sc = [scene("ballverlust:gast:1", 587.0, 598.0)];
        let press = |on: Hit, t: f64| Press {
            x: 100.0,
            t,
            on,
            span: (0.0, 1.0),
            dragging: true,
        };
        // free space: a range, ordered
        assert_eq!(
            finish(&press(Hit::Free, 612.0), 600.0, 160.0, &sc),
            Some(Action::Mark(600.0, 612.0))
        );
        // a block: moved by the dragged time
        let k = "ballverlust:gast:1".to_string();
        assert_eq!(
            finish(&press(Hit::Block(k.clone()), 590.0), 593.0, 130.0, &sc),
            Some(Action::Move(k.clone(), 3.0))
        );
        // the end: never before start + the shortest scene
        assert_eq!(
            finish(&press(Hit::Edge(k.clone(), Edge::End), 598.0), 595.0, 80.0, &sc),
            Some(Action::Trim(k.clone(), Edge::End, 595.0))
        );
        let Some(Action::Trim(_, _, v)) = finish(&press(Hit::Edge(k.clone(), Edge::End), 598.0), 500.0, 20.0, &sc)
        else {
            panic!()
        };
        assert!((v - (587.0 + hb_scenes::MIN_SCENE_S)).abs() < 1e-9);
        // no travel: a click
        assert_eq!(finish(&press(Hit::Block(k), 590.0), 590.0, 101.0, &sc), None);
    }
}
