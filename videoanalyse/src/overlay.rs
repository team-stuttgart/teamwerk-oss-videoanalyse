//! Players in the video image: rings, numbers, referees/keepers, spotlight with trail.

use crate::theme::{self, ACCENT, INK, WHITE};
use crate::tracks::{Role, Rot, Row, Tracks, Who};
use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, pos2, vec2};

/// Which layers are drawn.
#[derive(Debug, Clone, Copy)]
pub struct Layers {
    pub numbers: bool,
    pub spotlight: bool,
    pub trail: bool,
    /// Bird's-eye view of the court (minimap), off at the start.
    pub field: bool,
}

impl Default for Layers {
    fn default() -> Self {
        Layers {
            numbers: true,
            spotlight: true,
            trail: true,
            field: false,
        }
    }
}

/// Seconds of trail behind the spotlight player.
pub const TRAIL_S: f64 = 4.0;
/// Radius of the ring on the floor in metres.
const RING_M: f64 = 0.45;
/// Height of the number chip above the floor in metres.
const HEAD_M: f64 = 1.9;

const REFEREE: Color32 = Color32::from_rgb(0x9c, 0xa3, 0xaf);

/// Maps video pixels into the image rect on screen.
struct View {
    img: Rect,
    sx: f32,
    sy: f32,
}

impl View {
    fn pos(&self, (u, v): (f64, f64)) -> Pos2 {
        pos2(
            self.img.left() + u as f32 * self.sx,
            self.img.top() + v as f32 * self.sy,
        )
    }
}

pub fn colors(role: Role) -> Option<(Color32, Color32)> {
    match role {
        Role::Home | Role::KeeperHome => Some((theme::home(), theme::on(theme::home()))),
        Role::Guest | Role::KeeperGuest => Some((theme::guest(), theme::on(theme::guest()))),
        Role::Referee => Some((REFEREE, INK)),
        Role::Unknown => None,
    }
}

/// Foot point. With a camera: the smoothed court position projected onto the floor, so the
/// ring lies on the floor and moves smoothly (the measured foot point is the bottom of the
/// detection box and jumps with the legs: 1.8 px jitter per frame against 0.1 px). Without a
/// camera the measured point.
fn foot(t: &Tracks, rot: Option<&Rot>, r: &Row, time: f64) -> Option<(f64, f64)> {
    match rot {
        Some(rot) => proj(t, rot, r, time, [r.x, r.y, 0.0]),
        None if !r.u.is_nan() => Some((r.u, r.v)),
        None => None,
    }
}

/// Projection of a point belonging to row `r`, corrected by the running median of its foot
/// offset (the measured foot point minus the projection), so rings sit at the feet without
/// taking over the jitter of the measurement.
fn proj(t: &Tracks, rot: &Rot, r: &Row, time: f64, p: [f64; 3]) -> Option<(f64, f64)> {
    let (du, dv) = t.foot_offset(r.track, time);
    t.camera.project(rot, p).map(|(u, v)| (u + du, v + dv))
}

/// Height and half width of the body silhouette in metres (shoulders).
const BODY_M: f64 = 1.8;
const BODY_HALF_W_M: f64 = 0.22;

/// A person as an occluder: screen rectangle from the feet to the head and distance from the
/// camera.
struct Body {
    rect: Rect,
    depth: f64,
}

fn body(t: &Tracks, rot: &Rot, r: &Row, view: &View, time: f64) -> Option<Body> {
    let f = view.pos(proj(t, rot, r, time, [r.x, r.y, 0.0])?);
    let h = view.pos(proj(t, rot, r, time, [r.x, r.y, BODY_M])?);
    let half = ((f.y - h.y) * (BODY_HALF_W_M / BODY_M) as f32).max(2.0);
    Some(Body {
        rect: Rect::from_min_max(pos2(f.x.min(h.x) - half, h.y), pos2(f.x.max(h.x) + half, f.y)),
        depth: t.camera.depth(rot, [r.x, r.y, 0.0]),
    })
}

fn bodies(t: &Tracks, rot: &Rot, rows: &[Row], view: &View, time: f64) -> Vec<Body> {
    rows.iter().filter_map(|r| body(t, rot, r, view, time)).collect()
}

/// A person on screen that can be clicked: body rectangle (with some margin for the ring),
/// distance from the camera and who it is.
#[derive(Debug, Clone)]
pub struct Hit {
    pub rect: Rect,
    pub depth: f64,
    pub who: Who,
    pub row: Row,
}

/// Pixels around a person's area that still count as a hit when no area contains the
/// pointer (far players are only a few pixels wide).
pub const HIT_SLACK_PX: f32 = 14.0;
/// Smallest width of a clickable area, pixels.
const HIT_MIN_W: f32 = 24.0;

/// The person under `pos`: the one nearest to the camera; else the person whose area is
/// nearest, up to HIT_SLACK_PX away.
pub fn hit_at(hits: &[Hit], pos: Pos2) -> Option<&Hit> {
    hits.iter()
        .filter(|h| h.rect.contains(pos))
        .min_by(|a, b| a.depth.total_cmp(&b.depth))
        .or_else(|| {
            hits.iter()
                .map(|h| (h, h.rect.distance_to_pos(pos)))
                .filter(|(_, d)| *d <= HIT_SLACK_PX)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(h, _)| h)
        })
}

/// Clickable area of a body: at least HIT_MIN_W wide, down to below the number chip.
fn hit_rect(body: Rect, chip: f32) -> Rect {
    let w = body.width().max(HIT_MIN_W);
    Rect::from_min_max(
        pos2(body.center().x - w / 2.0, body.top() - 6.0),
        pos2(body.center().x + w / 2.0, body.bottom() + chip),
    )
}

/// What the overlay drew: the track of the followed person and the clickable persons.
#[derive(Debug, Default)]
pub struct Drawn {
    pub track: Option<u32>,
    pub hits: Vec<Hit>,
    /// A person is under the pointer.
    pub hovered: bool,
}

/// Whether a floor point at `depth` drawn at `q` is hidden by a person in front of it.
fn hidden(bodies: &[Body], q: Pos2, depth: f64) -> bool {
    bodies.iter().any(|b| b.depth < depth - 0.05 && b.rect.contains(q))
}

/// Visible runs of a polyline of floor points (screen position, depth); a closed line is
/// not split where it wraps around.
fn visible_runs(pts: &[(Pos2, f64)], closed: bool, bodies: &[Body]) -> Vec<Vec<Pos2>> {
    let vis: Vec<bool> = pts.iter().map(|(q, d)| !hidden(bodies, *q, *d)).collect();
    let n = pts.len();
    if n == 0 {
        return vec![];
    }
    if vis.iter().all(|v| *v) {
        let mut v: Vec<Pos2> = pts.iter().map(|(q, _)| *q).collect();
        if closed {
            v.push(v[0]);
        }
        return vec![v];
    }
    // start after a hidden point so that a visible run is not split at the wrap-around
    let start = if closed {
        (0..n).find(|&i| !vis[i]).map_or(0, |i| i + 1)
    } else {
        0
    };
    let mut runs = Vec::new();
    let mut run: Vec<Pos2> = Vec::new();
    for k in 0..n {
        let i = (start + k) % n;
        if vis[i] {
            run.push(pts[i].0);
        } else if !run.is_empty() {
            runs.push(std::mem::take(&mut run));
        }
    }
    if !run.is_empty() {
        runs.push(run);
    }
    runs.retain(|r| r.len() > 1);
    runs
}

/// Draws a polyline of floor points, leaving out what people in front hide.
fn floor_line(p: &Painter, pts: &[(Pos2, f64)], closed: bool, bodies: &[Body], stroke: Stroke) {
    for run in visible_runs(pts, closed, bodies) {
        p.add(Shape::line(run, stroke));
    }
}

/// Ring on the floor around the player: a projected circle (perspective-correct), hidden where
/// the player himself or someone in front stands; a plain circle without camera.
#[allow(clippy::too_many_arguments)]
fn ring(t: &Tracks, rot: Option<&Rot>, r: &Row, time: f64, view: &View, bodies: &[Body], stroke: Stroke, p: &Painter) {
    let Some(rot) = rot else {
        if let Some(f) = foot(t, None, r, time) {
            p.add(Shape::circle_stroke(view.pos(f), 10.0 * view.sx, stroke));
        }
        return;
    };
    let pts: Option<Vec<(Pos2, f64)>> = (0..32)
        .map(|i| {
            let a = i as f64 * std::f64::consts::TAU / 32.0;
            let q = [r.x + RING_M * a.cos(), r.y + RING_M * a.sin(), 0.0];
            Some((view.pos(proj(t, rot, r, time, q)?), t.camera.depth(rot, q)))
        })
        .collect();
    if let Some(pts) = pts {
        floor_line(p, &pts, true, bodies, stroke);
    }
}

/// Fills the floor disc under `r` (ring radius), without the parts hidden behind a body
/// nearer to the camera (also the player's own legs).
#[allow(clippy::too_many_arguments)]
fn floor_fill(
    t: &Tracks,
    rot: Option<&Rot>,
    r: &Row,
    time: f64,
    view: &View,
    bodies: &[Body],
    fill: Color32,
    p: &Painter,
) {
    let Some(rot) = rot else {
        if let Some(f) = foot(t, None, r, time) {
            p.circle_filled(view.pos(f), 10.0 * view.sx, fill);
        }
        return;
    };
    const ANG: usize = 32;
    const RAD: usize = 4;
    // polar grid: ring k (0 = centre) and angle i
    let at = |k: usize, i: usize| -> [f64; 3] {
        let (rad, a) = (
            RING_M * k as f64 / RAD as f64,
            i as f64 * std::f64::consts::TAU / ANG as f64,
        );
        [r.x + rad * a.cos(), r.y + rad * a.sin(), 0.0]
    };
    let scr = |q: [f64; 3]| proj(t, rot, r, time, q).map(|u| view.pos(u));
    let mut mesh = egui::Mesh::default();
    let mut tri = |a: [f64; 3], b: [f64; 3], c: [f64; 3]| {
        let (Some(pa), Some(pb), Some(pc)) = (scr(a), scr(b), scr(c)) else {
            return;
        };
        let m = [(a[0] + b[0] + c[0]) / 3.0, (a[1] + b[1] + c[1]) / 3.0, 0.0];
        let Some(pm) = scr(m) else { return };
        if hidden(bodies, pm, t.camera.depth(rot, m)) {
            return;
        }
        let n = mesh.vertices.len() as u32;
        for q in [pa, pb, pc] {
            mesh.colored_vertex(q, fill);
        }
        mesh.add_triangle(n, n + 1, n + 2);
    };
    for k in 0..RAD {
        for i in 0..ANG {
            let j = (i + 1) % ANG;
            if k == 0 {
                tri(at(0, 0), at(1, i), at(1, j));
            } else {
                tri(at(k, i), at(k + 1, i), at(k + 1, j));
                tri(at(k, i), at(k + 1, j), at(k, j));
            }
        }
    }
    p.add(Shape::mesh(mesh));
}

fn label(p: &Painter, at: Pos2, text: &str, size: f32, fill: Color32, fg: Color32) {
    let g = p.layout_no_wrap(text.to_owned(), theme::display(size), fg);
    let r = Rect::from_center_size(at + vec2(0.0, g.size().y / 2.0 + 2.0), g.size() + vec2(8.0, 2.0));
    p.rect_filled(r, 3.0, fill);
    p.galley(r.min + vec2(4.0, 1.0), g, fg);
}

/// Draws the overlay of tracks frame `frame` into `img` (the video shown at `vw`×`vh` pixels).
/// `spot` is the person to follow with spotlight and trail; `prev` the track it had last
/// time (wins when a number is on two tracks).
#[allow(clippy::too_many_arguments)]
pub fn draw(
    p: &Painter,
    img: Rect,
    vw: f64,
    vh: f64,
    t: &Tracks,
    frame: usize,
    layers: Layers,
    spot: Option<&Who>,
    prev: Option<u32>,
    hover: Option<Pos2>,
) -> Drawn {
    let view = View {
        img,
        sx: img.width() / vw as f32,
        sy: img.height() / vh as f32,
    };
    let f = &t.frames[frame];
    let rot = f.rot.as_ref();
    let rows = t.rows_of(frame);
    let size = (13.0 * view.sx).clamp(9.0, 16.0);
    let occluders = rot.map(|r| bodies(t, r, rows, &view, f.t)).unwrap_or_default();
    let target = spot.and_then(|w| t.row_of(frame, w, prev));
    let mut drawn = Drawn {
        track: target.map(|r| r.track),
        hits: Vec::new(),
        hovered: false,
    };
    for r in rows {
        // clickable: players and keepers, by number if known, else by track
        if let Some(side) = r.role.side() {
            let who = if r.number > 0 {
                Who::Player(side.to_string(), r.number)
            } else {
                Who::Track(r.track)
            };
            let hit = match rot {
                Some(rot) => body(t, rot, r, &view, f.t).map(|b| Hit {
                    rect: hit_rect(b.rect, 6.0 * view.sy + size + 4.0),
                    depth: b.depth,
                    who,
                    row: *r,
                }),
                None => foot(t, None, r, f.t).map(|fp| {
                    let fp = view.pos(fp);
                    Hit {
                        rect: Rect::from_min_max(fp - vec2(14.0, 70.0 * view.sy), fp + vec2(14.0, 8.0)),
                        depth: 0.0,
                        who,
                        row: *r,
                    }
                }),
            };
            drawn.hits.extend(hit);
        }
    }
    // the person under the pointer: floor disc in the team colour, under rings and chips
    if let Some(h) = hover.and_then(|q| hit_at(&drawn.hits, q)) {
        let c = colors(h.row.role).map_or(WHITE, |c| c.0);
        floor_fill(t, rot, &h.row, f.t, &view, &occluders, c.gamma_multiply(0.55), p);
        drawn.hovered = true;
    }
    for r in rows {
        let Some((ring_c, fg)) = colors(r.role) else { continue };
        if !layers.numbers || (Some(r.track) == drawn.track && layers.spotlight) {
            continue;
        }
        ring(t, rot, r, f.t, &view, &occluders, Stroke::new(2.0, ring_c), p);
        let text = match (r.role, r.number) {
            (Role::Referee, _) => "SR".to_string(),
            (role, 0) if role.keeper() => "TW".to_string(),
            (role, n) if role.keeper() => format!("TW {n}"),
            (_, 0) => continue,
            (_, n) => n.to_string(),
        };
        if let Some(fp) = foot(t, rot, r, f.t) {
            label(p, view.pos(fp) + vec2(0.0, 6.0 * view.sy), &text, size, ring_c, fg);
        }
    }
    let (Some(target), Some(who)) = (target, spot) else {
        return drawn;
    };
    if layers.trail
        && let Some(rot) = rot
    {
        for piece in t.person_trail(who, f.t, TRAIL_S) {
            let pts: Vec<(Pos2, f64)> = piece
                .iter()
                .filter_map(|&(x, y)| {
                    let q = [x, y, 0.0];
                    Some((view.pos(proj(t, rot, &target, f.t, q)?), t.camera.depth(rot, q)))
                })
                .collect();
            if pts.len() > 1 {
                floor_line(
                    p,
                    &pts,
                    false,
                    &occluders,
                    Stroke::new(3.0, ACCENT.gamma_multiply(0.85)),
                );
            }
        }
    }
    if layers.spotlight {
        ring(t, rot, &target, f.t, &view, &occluders, Stroke::new(4.0, ACCENT), p);
        let head = rot
            .and_then(|r| proj(t, r, &target, f.t, [target.x, target.y, HEAD_M]))
            .or_else(|| foot(t, rot, &target, f.t).map(|(u, v)| (u, v - 120.0)));
        if let Some(h) = head {
            let text = match target.number {
                0 => "?".to_string(),
                n => format!("#{n}"),
            };
            let font = theme::display(size + 4.0);
            let w = p.layout_no_wrap(text.clone(), font.clone(), INK).size().x + 18.0;
            theme::chip(p, view.pos(h) - vec2(w / 2.0, 14.0), &text, font, ACCENT, INK);
        }
    }
    drawn
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hits_far_players_and_chips() {
        let row = Row {
            track: 1,
            role: Role::Guest,
            number: 0,
            x: 0.0,
            y: 0.0,
            u: f64::NAN,
            v: f64::NAN,
        };
        let mk = |rect: Rect, depth: f64, track: u32| Hit {
            rect,
            depth,
            who: Who::Track(track),
            row: Row { track, ..row },
        };
        // a far player 6 px wide: the area is at least 24 px wide and reaches below the chip
        let r = hit_rect(Rect::from_min_max(pos2(100.0, 50.0), pos2(106.0, 70.0)), 20.0);
        assert!(r.width() >= 24.0 && r.contains(pos2(103.0, 88.0)) && r.contains(pos2(92.0, 60.0)));
        let hits = vec![
            mk(r, 30.0, 1),
            mk(Rect::from_min_max(pos2(95.0, 40.0), pos2(120.0, 80.0)), 10.0, 2),
        ];
        assert_eq!(hit_at(&hits, pos2(103.0, 60.0)).map(|h| h.row.track), Some(2)); // nearer to the camera
        assert_eq!(hit_at(&hits, pos2(103.0, 88.0)).map(|h| h.row.track), Some(1));
        assert_eq!(hit_at(&hits, pos2(103.0, 100.0)).map(|h| h.row.track), Some(1)); // slack
        assert!(hit_at(&hits, pos2(103.0, 130.0)).is_none());
    }

    #[test]
    fn occlusion() {
        // a person 10 m away standing from y 100 (head) to 200 (feet), x 90..110
        let b = [Body {
            rect: Rect::from_min_max(pos2(90.0, 100.0), pos2(110.0, 200.0)),
            depth: 10.0,
        }];
        assert!(hidden(&b, pos2(100.0, 190.0), 10.4)); // ring behind the legs
        assert!(!hidden(&b, pos2(100.0, 190.0), 9.6)); // ring in front of the feet
        assert!(!hidden(&b, pos2(130.0, 190.0), 10.4)); // beside the person
        assert!(!hidden(&b, pos2(100.0, 210.0), 10.4)); // below the feet
    }

    #[test]
    fn floor_line_runs() {
        let b = [Body {
            rect: Rect::from_min_max(pos2(-1.0, -1.0), pos2(1.0, 1.0)),
            depth: 5.0,
        }];
        // closed ring of 8 points, the 4th hidden: one line of the other 7, joined across the
        // wrap-around
        let mut pts: Vec<(Pos2, f64)> = (1..8).map(|i| (pos2(10.0 * i as f32, 10.0), 6.0)).collect();
        pts.insert(3, (pos2(0.0, 0.0), 6.0));
        let runs = visible_runs(&pts, true, &b);
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].len(), 7);
        assert_eq!(runs[0][0], pos2(40.0, 10.0));
        // open line: two runs
        let runs = visible_runs(&pts, false, &b);
        assert_eq!(runs.iter().map(|r| r.len()).collect::<Vec<_>>(), vec![3, 4]);
        // nothing hidden, closed: first point repeated at the end
        let runs = visible_runs(&pts, true, &[]);
        assert_eq!(runs[0].len(), 9);
    }
}
