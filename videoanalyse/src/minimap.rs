//! Bird's-eye view of the court (layer 4 „Feld“): the players of the frame on screen as dots
//! in their team colours with back numbers, and the ball where `hb ball-sam3` found it. Drawn
//! as an inset in the lower right corner of the video, turned like the camera picture: the far
//! side on top, the goal on the right of the picture on the right.

use crate::overlay;
use crate::theme::{self, INK, WHITE};
use crate::tracks::{Role, Tracks, Who};
use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, pos2, vec2};
use std::path::Path;

/// Ball sightings of `hb ball-sam3` (`ball_sam3.csv`), court metres.
pub const BALL_FILE: &str = "ball_sam3.csv";

/// A ball sighting: video time and court position.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ball {
    pub t: f64,
    pub x: f64,
    pub y: f64,
}

/// Ball sightings with a court position, sorted by time; none without the file.
pub fn load_ball(dir: &Path) -> Vec<Ball> {
    let Ok(text) = std::fs::read_to_string(dir.join(BALL_FILE)) else {
        return vec![];
    };
    let mut lines = text.lines();
    let Some(head) = lines.next() else { return vec![] };
    let col = |n: &str| head.split(',').position(|h| h.trim() == n);
    let (Some(ct), Some(cx), Some(cy)) = (col("time_s"), col("x"), col("y")) else {
        return vec![];
    };
    let mut out: Vec<Ball> = lines
        .filter_map(|l| {
            let f: Vec<&str> = l.split(',').collect();
            let num = |i: usize| f.get(i)?.trim().parse::<f64>().ok().filter(|v| v.is_finite());
            Some(Ball {
                t: num(ct)?,
                x: num(cx)?,
                y: num(cy)?,
            })
        })
        .collect();
    out.sort_by(|a, b| a.t.total_cmp(&b.t));
    out
}

/// A sighting is shown this long after it was made; older ones fade out over the trail.
pub const BALL_NOW_S: f64 = 0.4;
pub const BALL_TRAIL_S: f64 = 2.0;

/// Sightings for time `t`: those from `t - BALL_TRAIL_S` to `t + BALL_NOW_S`, with their age
/// in seconds (negative: just ahead).
pub fn ball_near(ball: &[Ball], t: f64) -> Vec<(Ball, f64)> {
    let i = ball.partition_point(|b| b.t < t - BALL_TRAIL_S);
    ball[i..]
        .iter()
        .take_while(|b| b.t <= t + BALL_NOW_S)
        .map(|b| (*b, t - b.t))
        .collect()
}

/// Court half length and width (metres).
const HALF_X: f32 = 20.0;
const HALF_Y: f32 = 10.0;

/// Orientation of the court in the picture: signs for x (+1: +x on the right) and y (+1: +y
/// on top, i.e. away from the camera).
pub fn orientation(t: &Tracks) -> (f32, f32) {
    let sy = if t.camera.c[1] < 0.0 { 1.0 } else { -1.0 };
    let sx = t
        .frames
        .iter()
        .find_map(|f| f.rot.as_ref())
        .and_then(|r| {
            let a = t.camera.project(r, [-5.0, 0.0, 0.0])?;
            let b = t.camera.project(r, [5.0, 0.0, 0.0])?;
            Some(if b.0 >= a.0 { 1.0 } else { -1.0 })
        })
        .unwrap_or(1.0);
    (sx, sy)
}

/// Rectangle of the inset in the video rectangle `img`.
pub fn inset(img: Rect) -> Rect {
    let w = (img.width() * 0.34).clamp(180.0, 380.0);
    let h = w * HALF_Y / HALF_X + 16.0;
    Rect::from_min_size(pos2(img.right() - w - 12.0, img.bottom() - h - 12.0), vec2(w, h))
}

/// Draws the inset for frame `fi` at video time `now`.
pub fn draw(p: &Painter, img: Rect, t: &Tracks, fi: usize, ball: &[Ball], now: f64, spot: Option<&Who>) {
    let area = inset(img);
    p.rect_filled(area, 6.0, INK.gamma_multiply(0.85));
    let court = area.shrink2(vec2(8.0, 8.0));
    let s = court.width() / (2.0 * HALF_X);
    let (sx, sy) = orientation(t);
    let c = court.center();
    let to = |x: f64, y: f64| -> Pos2 { pos2(c.x + sx * x as f32 * s, c.y - sy * y as f32 * s) };
    let line = Stroke::new(1.0, Color32::from_rgb(0x94, 0xa3, 0xb8));
    p.rect_filled(
        Rect::from_two_pos(to(-20.0, -10.0), to(20.0, 10.0)),
        0.0,
        Color32::from_rgb(0x1e, 0x29, 0x3b),
    );
    p.add(Shape::closed_line(
        vec![to(-20.0, -10.0), to(20.0, -10.0), to(20.0, 10.0), to(-20.0, 10.0)],
        line,
    ));
    p.line_segment([to(0.0, -10.0), to(0.0, 10.0)], line);
    for gx in [-HALF_X as f64, HALF_X as f64] {
        let inward = -gx.signum();
        // 6 m line (two quarter circles around the posts and the straight piece) and the
        // dashed 9 m line
        for (r, dashed) in [(6.0, false), (9.0, true)] {
            let mut pts = Vec::new();
            for i in 0..=24 {
                let a = std::f64::consts::FRAC_PI_2 * i as f64 / 24.0;
                pts.push(to(gx + inward * r * a.sin(), 1.5 + r * a.cos()));
            }
            for i in (0..=24).rev() {
                let a = std::f64::consts::FRAC_PI_2 * i as f64 / 24.0;
                pts.push(to(gx + inward * r * a.sin(), -1.5 - r * a.cos()));
            }
            let pts: Vec<Pos2> = pts.into_iter().filter(|q| court.expand(1.0).contains(*q)).collect();
            if dashed {
                p.extend(Shape::dashed_line(&pts, line, 3.0, 3.0));
            } else {
                p.add(Shape::line(pts, line));
            }
        }
        p.line_segment([to(gx, -1.5), to(gx, 1.5)], Stroke::new(3.0, theme::REVIEW));
    }
    // ball trail and sightings
    let near = ball_near(ball, now);
    let pts: Vec<Pos2> = near.iter().map(|(b, _)| to(b.x, b.y)).collect();
    if pts.len() > 1 {
        p.add(Shape::line(
            pts,
            Stroke::new(1.5, Color32::from_rgb(0xf9, 0x73, 0x16).gamma_multiply(0.7)),
        ));
    }
    // players: keepers and field players with their numbers, referees small
    let r = (s * 0.65).clamp(4.0, 8.0);
    for row in t.rows_of(fi) {
        let Some((fill, fg)) = overlay::colors(row.role) else {
            continue;
        };
        let q = to(row.x, row.y);
        if row.role == Role::Referee {
            p.circle_filled(q, r * 0.6, fill);
            continue;
        }
        let picked = spot.is_some_and(|w| w.matches(row));
        if picked {
            p.circle_stroke(q, r + 3.0, Stroke::new(2.0, theme::ACCENT));
        }
        p.circle_filled(q, r, fill);
        p.circle_stroke(
            q,
            r,
            Stroke::new(
                1.0,
                if row.role.keeper() {
                    theme::ACCENT
                } else {
                    WHITE.gamma_multiply(0.6)
                },
            ),
        );
        if row.number > 0 {
            p.text(
                q,
                Align2::CENTER_CENTER,
                row.number.to_string(),
                FontId::proportional(r * 1.15),
                fg,
            );
        }
    }
    for (b, age) in &near {
        if *age <= BALL_NOW_S && *age >= -BALL_NOW_S {
            let q = to(b.x, b.y);
            p.circle_filled(q, 4.0, Color32::from_rgb(0xf9, 0x73, 0x16));
            p.circle_stroke(q, 4.0, Stroke::new(1.0, WHITE));
        }
    }
    let note = if ball.is_empty() {
        "ohne Ballfunde"
    } else if near.is_empty() {
        "Ball: kein Fund"
    } else {
        "Ball: Fund"
    };
    p.text(
        pos2(area.left() + 8.0, area.bottom() - 4.0),
        Align2::LEFT_BOTTOM,
        format!("4 FELD · nur Spieler im Bild · {note}"),
        FontId::proportional(10.0),
        Color32::from_rgb(0xcb, 0xd5, 0xe1),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ball_file_and_window() {
        let dir = std::env::temp_dir().join(format!("spielwerk-ball-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join(BALL_FILE),
            "frame,time_s,u,v,w,h,score,x,y\n90,3.0,1,1,1,1,0.8,5.0,1.0\n30,1.0,1,1,1,1,0.8,0.1,0.2\n60,2.0,1,1,1,1,0.8,NaN,NaN\n",
        )
        .unwrap();
        let b = load_ball(&dir);
        assert_eq!(b.len(), 2); // the row without a court position is left out
        assert_eq!(b[0], Ball { t: 1.0, x: 0.1, y: 0.2 });
        let near = ball_near(&b, 3.1);
        assert_eq!(near.len(), 1); // 1.0 is 2.1 s old: outside the trail
        assert!(ball_near(&b, 0.0).is_empty());
        assert_eq!(ball_near(&b, 2.7).len(), 2); // 3.0 just ahead
        assert!(load_ball(&dir.join("fehlt")).is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }
}
