//! Renders the shot visualisation: overlays in the video (`hb analysis-video`) and the
//! shot map (`hb shotmap`). The data side lives in shotviz. Port of the Go package
//! `internal/analysis`.
//!
//! Drawing goes through hb_vision like the Go code goes through internal/vision (the
//! `*_aa` helpers and `text` use LINE_AA, `line`/`rectangle` LINE_8); the direct
//! `gocv.Polylines` call of the goal grid draws with LINE_8.

use anyhow::Result;
use hb_camera::Intrinsics;
use hb_cv::draw::{self, LINE_8};
use hb_events::Match;
use hb_geometry::Pose;
use hb_la::{Mat3, V3, Vec2, Vec3};
use hb_rundir::Run;
use hb_shots::Store;
use hb_shotviz::{ScoreChange, Shot};
use hb_usererr::user_err;
use hb_vision::{Color, MatU8, bgr};

/// The BGR team colours; documented in README.md ("Farblegende Wurfanalyse"). Unknown
/// sides get the zero colour, like a missing Go map entry.
pub fn team_color(side: &str) -> Color {
    match side {
        "heim" => bgr(0, 215, 255),  // yellow
        "gast" => bgr(255, 140, 30), // blue
        _ => [0, 0, 0, 0],
    }
}

const WHITE: Color = [255, 255, 255, 0];
const BLACK: Color = [0, 0, 0, 0];

type Point = (i32, i32);

/// Go `int(math.Round(v))` passed on as a C int.
fn round(v: f64) -> i32 {
    v.round() as i64 as i32
}

fn new_image(w: usize, h: usize, v: f64) -> MatU8 {
    MatU8::filled(h, w, 3, [v, v, v, 0.0])
}

struct TextLine {
    s: String,
    c: Color,
}

fn tl(s: String, c: Color) -> TextLine {
    TextLine { s, c }
}

/// boxText draws text lines on a semi-transparent black box; anchor "tr" puts org at the
/// top right corner.
fn box_text(img: &mut MatU8, lines: &[TextLine], org: Point, scale: f64, anchor_tr: bool) {
    const PAD: i32 = 8;
    let mut w = 0;
    for l in lines {
        let (tw, _, _) = hb_vision::text_size(&l.s, scale, 1);
        w = w.max(tw);
    }
    w += 2 * PAD;
    let lh = (26.0 * scale / 0.6) as i64 as i32;
    let h = lh * lines.len() as i32 + PAD;
    let (mut x, y) = org;
    if anchor_tr {
        x -= w;
    }
    hb_vision::fill_rect_blend(img, (x, y), (x + w, y + h), BLACK, 0.65);
    for (i, l) in lines.iter().enumerate() {
        hb_vision::text(img, &l.s, x + PAD, y + PAD + lh * (i as i32 + 1) - 8, l.c, scale, 1);
    }
}

fn project_all(intr: &Intrinsics, c: Vec3, r: &Mat3, pts: &[Vec3]) -> (Vec<Vec2>, bool) {
    let (uv, ok) = hb_camera::project_all(intr, c, r, pts);
    let all = ok.iter().all(|&o| o);
    (uv, all)
}

#[allow(clippy::too_many_arguments)]
fn draw_poly_3d(
    img: &mut MatU8,
    intr: &Intrinsics,
    c: Vec3,
    r: &Mat3,
    pts: &[Vec3],
    col: Color,
    thickness: i32,
    closed: bool,
) {
    let (uv, ok) = project_all(intr, c, r, pts);
    if ok {
        hb_vision::polylines_aa(img, &[uv], closed, col, thickness);
    }
}

fn dashed_3d(img: &mut MatU8, intr: &Intrinsics, c: Vec3, r: &Mat3, a: Vec3, b: Vec3, col: Color) {
    const N: usize = 24;
    let pts: Vec<Vec3> = (0..=N)
        .map(|i| {
            let t = i as f64 / N as f64;
            a.scale(1.0 - t).add(b.scale(t))
        })
        .collect();
    let (uv, ok) = hb_camera::project_all(intr, c, r, &pts);
    for i in (0..N).step_by(2) {
        if ok[i] && ok[i + 1] {
            hb_vision::line_aa(img, hb_vision::pt(uv[i]), hb_vision::pt(uv[i + 1]), col, 2);
        }
    }
}

/// DrawShot3D draws the goal frame with the ball point, the release circle on the floor
/// with the shirt number and the dashed line to the ball.
pub fn draw_shot_3d(img: &mut MatU8, intr: &Intrinsics, c: Vec3, r: &Mat3, shot: &Shot) {
    let col = team_color(shot.side());
    draw_poly_3d(img, intr, c, r, &hb_court::goal_frame(&shot.hit.goal), col, 4, false);
    let ball = shot.hit.court_point();
    let (uv, ok) = hb_camera::project(intr, c, r, ball);
    if ok {
        let p = hb_vision::pt(uv);
        hb_vision::circle_aa(img, p, 9, WHITE, -1);
        hb_vision::circle_aa(img, p, 9, col, 3);
    }
    let (x, y) = (shot.release_xy[0], shot.release_xy[1]);
    let ring: Vec<Vec3> = (0..49)
        .map(|i| {
            let a = 2.0 * std::f64::consts::PI * i as f64 / 48.0;
            [x + hb_shotviz::RELEASE_RADIUS_M * a.cos(), y + hb_shotviz::RELEASE_RADIUS_M * a.sin(), 0.0]
        })
        .collect();
    draw_poly_3d(img, intr, c, r, &ring, col, 3, true);
    let top = [x, y, hb_shotviz::LINE_FROM_HEIGHT_M];
    draw_poly_3d(img, intr, c, r, &[[x, y, 0.0], top], col, 2, false);
    dashed_3d(img, intr, c, r, top, ball, col);
    let (uv, ok) = hb_camera::project(intr, c, r, [x, y, hb_shotviz::LINE_FROM_HEIGHT_M + 0.3]);
    if ok && let Some(n) = shot.event.number {
        let p = hb_vision::pt(uv);
        let label = format!("#{n}");
        hb_vision::text(img, &label, p.0 - 18, p.1, BLACK, 0.8, 5);
        hb_vision::text(img, &label, p.0 - 18, p.1, col, 0.8, 2);
    }
}

fn marker(img: &mut MatU8, c: Point, col: Color, square: bool, r: i32, outline: bool) {
    if square {
        hb_vision::rectangle(img, (c.0 - r, c.1 - r), (c.0 + r, c.1 + r), col, -1);
    } else {
        hb_vision::circle_aa(img, c, r, col, -1);
    }
    if outline {
        if square {
            let o = r + 3;
            hb_vision::rectangle(img, (c.0 - o, c.1 - o), (c.0 + o, c.1 + o), WHITE, 2);
        } else {
            hb_vision::circle_aa(img, c, r + 3, WHITE, 2);
        }
    }
}

fn outline_marker(img: &mut MatU8, c: Point, square: bool, r: i32) {
    if square {
        hb_vision::rectangle(img, (c.0 - r, c.1 - r), (c.0 + r, c.1 + r), BLACK, 1);
    } else {
        hb_vision::circle_aa(img, c, r, BLACK, 1);
    }
}

fn draw_court(img: &mut MatU8, pt: impl Fn(f64, f64) -> Point, c: Color) {
    let mut polys: Vec<Vec<Point>> = Vec::new();
    for g in hb_court::lines() {
        for poly in &g.lines {
            polys.push(poly.iter().map(|p| pt(p[0], p[1])).collect());
        }
    }
    hb_vision::polylines_int(img, &polys, false, c, 1);
}

/// CourtSketch is a top view of the whole court with the release points; current is an
/// index into shot_list (None = none).
pub fn court_sketch(shot_list: &[Shot], current: Option<usize>, w: usize, h: usize) -> MatU8 {
    let mut img = new_image(w, h, 25.0);
    let s = ((w as f64 - 10.0) / (2.0 * hb_court::HALF_X)).min((h as f64 - 10.0) / (2.0 * hb_court::HALF_Y));
    let (ox, oy) = (w as f64 / 2.0, h as f64 / 2.0);
    let pt = |x: f64, y: f64| (round(ox + x * s), round(oy - y * s));
    draw_court(&mut img, pt, bgr(120, 120, 120));
    for (i, sh) in shot_list.iter().enumerate() {
        let big = Some(i) == current;
        let r = if big { 6 } else { 3 };
        marker(&mut img, pt(sh.release_xy[0], sh.release_xy[1]), team_color(sh.side()), sh.is_7m(), r, big);
    }
    img
}

fn draw_goal_grid(img: &mut MatU8, gp: impl Fn(f64, f64) -> Point, grid: Color, frame: Color, frame_thickness: i32) {
    for i in 1..=2 {
        let fi = i as f64;
        hb_vision::line(img, gp(fi, 0.0), gp(fi, 2.0), grid, 1);
        hb_vision::line(img, gp(0.0, 2.0 * fi / 3.0), gp(3.0, 2.0 * fi / 3.0), grid, 1);
    }
    let pts = vec![gp(0.0, 0.0), gp(0.0, 2.0), gp(3.0, 2.0), gp(3.0, 0.0)];
    // LINE_8 like cv2.polylines' default (gocv.Polylines).
    draw::polylines(img, &[pts], false, frame, frame_thickness, LINE_8, 0);
}

/// GoalView is the front view of a 3 x 2 m goal (from the shooter) with the ball points.
pub fn goal_view(shot_list: &[Shot], current: Option<usize>, w: usize, h: usize) -> MatU8 {
    let mut img = new_image(w, h, 25.0);
    let s = ((w as f64 - 20.0) / 3.0).min((h as f64 - 20.0) / 2.0);
    let (ox, oy) = ((w as f64 - 3.0 * s) / 2.0, (h as i64 - 10) as f64);
    let gp = |b: f64, hh: f64| (round(ox + b * s), round(oy - hh * s));
    draw_goal_grid(&mut img, gp, bgr(70, 70, 70), bgr(230, 230, 230), 2);
    for (i, sh) in shot_list.iter().enumerate() {
        let big = Some(i) == current;
        let r = if big { 6 } else { 3 };
        marker(&mut img, gp(sh.hit.b, sh.hit.h), team_color(sh.side()), sh.is_7m(), r, big);
    }
    img
}

/// DrawAnalysisFrame draws score, info box, 3D shot overlay and insets into a copy of img.
#[allow(clippy::too_many_arguments)]
pub fn draw_analysis_frame(
    img: &MatU8,
    t: f64,
    pose: Option<&Pose>,
    intr: &Intrinsics,
    c: Vec3,
    m: &Match,
    shot_list: &[Shot],
    timeline: &[ScoreChange],
) -> MatU8 {
    let mut out = img.clone();
    let cur = hb_shotviz::current_shot(shot_list, t);
    if let Some(ci) = cur
        && let Some(p) = pose
        && p.status != hb_geometry::STATUS_FAILED
        && let Some(r) = &p.r
    {
        draw_shot_3d(&mut out, intr, c, r, &shot_list[ci]);
    }
    // score (always)
    let (h, g) = hb_shotviz::score_at(timeline, t);
    let (w_, h_) = (out.cols() as i32, out.rows() as i32);
    box_text(
        &mut out,
        &[tl(
            format!("{}  {} : {}  {}", hb_shotviz::ascii_name(&m.home), h, g, hb_shotviz::ascii_name(&m.guest)),
            WHITE,
        )],
        (w_ - 10, 10),
        0.6,
        true,
    );
    // info box
    if let Some(ci) = cur {
        let sh = &shot_list[ci];
        let e = &sh.event;
        let kind = if sh.is_7m() { "7m-Tor" } else { "Tor" };
        box_text(
            &mut out,
            &[
                tl(format!("{} zum {}   Spielzeit {}", kind, e.score(), e.game_time()), WHITE),
                tl(format!("#{} {}", e.number_str(), hb_shotviz::ascii_name(&e.name)), team_color(sh.side())),
                tl(hb_shotviz::ascii_name(&e.team), bgr(210, 210, 210)),
            ],
            (10, 10),
            0.65,
            false,
        );
    }
    // insets (all goals up to now)
    let mut so_far: Vec<Shot> = Vec::new();
    let mut so_far_cur = None;
    for (i, s) in shot_list.iter().enumerate() {
        if s.ball_t <= t || Some(i) == cur {
            if Some(i) == cur {
                so_far_cur = Some(so_far.len());
            }
            so_far.push(s.clone());
        }
    }
    let cs = court_sketch(&so_far, so_far_cur, 320, 160);
    let gv = goal_view(&so_far, so_far_cur, 180, 120);
    let (csw, csh, gvw, gvh) = (cs.cols() as i32, cs.rows() as i32, gv.cols() as i32, gv.rows() as i32);
    paste_framed(&mut out, &cs, w_ - csw - gvw - 20, h_ - csh - 10);
    paste_framed(&mut out, &gv, w_ - gvw - 10, h_ - gvh - 10);
    out
}

fn paste_framed(img: &mut MatU8, inset: &MatU8, x: i32, y: i32) {
    hb_vision::paste_blend(img, inset, x, y, 0.85);
    hb_vision::rectangle(
        img,
        (x, y),
        (x + inset.cols() as i32 - 1, y + inset.rows() as i32 - 1),
        bgr(200, 200, 200),
        1,
    );
}

/// RenderShotmap draws one row per team: attacked half (top view) and goal view, with the
/// shirt numbers at the markers.
pub fn render_shotmap(m: &Match, shot_list: &[Shot]) -> MatU8 {
    let mut rows: Vec<MatU8> = Vec::new();
    for (side_name, side_team) in [("heim", &m.home), ("gast", &m.guest)] {
        let ts: Vec<&Shot> = shot_list.iter().filter(|s| s.side() == side_name).collect();
        let col = team_color(side_name);
        let (mut nl, mut nr) = (0, 0);
        for s in &ts {
            if s.hit.goal == "links" {
                nl += 1;
            } else if s.hit.goal == "rechts" {
                nr += 1;
            }
        }
        let goal = if nr > nl { "rechts" } else { "links" };
        // half court, attacked goal on the left of the picture
        const CW: usize = 520;
        const CH: usize = 440;
        const S: f64 = 21.0;
        let mut court_img = new_image(CW, CH, 255.0);
        let flip = if goal == "links" { -1.0 } else { 1.0 };
        let pt = |x: f64, y: f64| (round(30.0 + (hb_court::HALF_X - flip * x) * S), round((CH / 2) as f64 - flip * y * S));
        draw_court(&mut court_img, pt, bgr(110, 110, 110));
        for sh in &ts {
            let c = pt(sh.release_xy[0], sh.release_xy[1]);
            marker(&mut court_img, c, col, sh.is_7m(), 7, false);
            outline_marker(&mut court_img, c, sh.is_7m(), 8);
            hb_vision::text(&mut court_img, &sh.event.number_str(), c.0 + 9, c.1 - 6, BLACK, 0.45, 1);
        }
        const GW: usize = 360;
        const GH: usize = 440;
        const GS: f64 = 100.0;
        const GX0: i32 = 30;
        const GY0: i32 = 330;
        let mut gimg = new_image(GW, GH, 255.0);
        let gp = |b: f64, h: f64| (round(GX0 as f64 + b * GS), round(GY0 as f64 - h * GS));
        draw_goal_grid(&mut gimg, gp, bgr(200, 200, 200), bgr(40, 40, 40), 3);
        for sh in &ts {
            let c = gp(sh.hit.b, sh.hit.h);
            marker(&mut gimg, c, col, sh.is_7m(), 7, false);
            outline_marker(&mut gimg, c, sh.is_7m(), 8);
            hb_vision::text(&mut gimg, &sh.event.number_str(), c.0 + 9, c.1 - 6, BLACK, 0.45, 1);
        }
        hb_vision::text(&mut gimg, "Tor aus Sicht des Werfers", GX0, GY0 + 40, bgr(60, 60, 60), 0.5, 1);
        let mut title = new_image(CW + GW, 40, 255.0);
        let n7 = ts.iter().filter(|s| s.is_7m()).count();
        hb_vision::text(
            &mut title,
            &format!(
                "{}: {} Tore erfasst (davon {} x 7m)   Kreis = Tor, Quadrat = 7m-Tor",
                hb_shotviz::ascii_name(side_team),
                ts.len(),
                n7
            ),
            10,
            27,
            BLACK,
            0.6,
            1,
        );
        hb_vision::rectangle(&mut title, (0, 34), ((CW + GW) as i32, 39), col, -1);
        let body = hb_cv::hconcat(&court_img, &gimg);
        rows.push(hb_cv::vconcat(&title, &body));
    }
    hb_cv::vconcat(&rows[0], &rows[1])
}

fn load(run_dir: &str) -> Result<(Run, Match, Store)> {
    let run = hb_rundir::load(run_dir)?;
    let m = hb_events::load_match(&run.dir)?;
    let store = hb_shots::load(run.shots_json())?;
    Ok((run, m, store))
}

/// RunAnalysisVideo is `hb analysis-video`: writes the analysis video (default
/// RUN/analysis.mp4) and returns its path.
pub fn run_analysis_video(run_dir: &str, start_s: Option<f64>, end_s: Option<f64>, output: &str) -> Result<String> {
    let (run, m, mut store) = load(run_dir)?;
    let geo = hb_geometry::load_calibration(&run.dir)?;
    let start_s = start_s.or(run.start_s);
    let end_s = end_s.or(run.end_s);
    let mut video_end = run.video.frame_count as f64 / run.video.fps;
    if let Some(e) = end_s {
        video_end = e;
    }
    let shot_list = hb_shotviz::captured_shots(&m, &store);
    let timeline = hb_shotviz::score_timeline(&m, &mut store, video_end)?;
    let out_path =
        if output.is_empty() { run.analysis_mp4().to_string_lossy().into_owned() } else { output.to_string() };
    let v = &run.video;
    let start = start_s.unwrap_or(0.0);
    eprintln!("Analysevideo {:.0}–{:.0} s, {} erfasste Tore -> {}", start, video_end, shot_list.len(), out_path);
    let mut r = hb_vision::open_reader(&v.path)?;
    let mut w = hb_vision::new_writer(&out_path, v.width, v.height, v.fps_nominal)?;
    let mut n = 0i64;
    let res = r.frames(start_s, end_s, 1, |frame, t, img| {
        let (intr, c) = (geo.intr_at(frame), geo.c_at(frame));
        let pose = geo.poses.get(&frame);
        let out = draw_analysis_frame(img, t, pose, &intr, c, &m, &shot_list, &timeline);
        w.write(&out)?;
        n += 1;
        if n % 2000 == 0 {
            eprintln!("  {} Frames (t = {:.0} s)", n, t);
        }
        Ok(())
    });
    if let Err(e) = res {
        w.abort();
        return Err(e);
    }
    w.close()?;
    if n == 0 {
        return Err(user_err!("Keine Frames im angegebenen Zeitbereich."));
    }
    println!("{} Frames geschrieben: {}", n, out_path);
    Ok(out_path)
}

/// RunShotmap is `hb shotmap`: writes RUN/shotmap.png and returns its path.
pub fn run_shotmap(run_dir: &str) -> Result<String> {
    let (run, m, store) = load(run_dir)?;
    let shot_list = hb_shotviz::captured_shots(&m, &store);
    let img = render_shotmap(&m, &shot_list);
    let path = run.shotmap_png().to_string_lossy().into_owned();
    hb_vision::imwrite_png(&path, &img)?;
    println!("Wurfkarte mit {} Toren: {}", shot_list.len(), path);
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn team_colours() {
        assert_eq!(team_color("heim"), [0, 215, 255, 0]);
        assert_eq!(team_color("gast"), [255, 140, 30, 0]);
        assert_eq!(team_color("x"), [0, 0, 0, 0]);
    }

    #[test]
    fn shotmap_and_insets_sizes() {
        let m = Match { home: "Heim".into(), guest: "Gäst".into(), ..Default::default() };
        let mut s = Shot::default();
        s.event.side = "heim".into();
        s.event.kind = "7m_tor".into();
        s.event.number = Some(7);
        s.hit.goal = "rechts".into();
        s.release_xy = [13.0, 0.0];
        let img = render_shotmap(&m, &[s.clone()]);
        assert_eq!((img.cols(), img.rows()), (880, 960));
        assert_eq!(court_sketch(&[s.clone()], Some(0), 320, 160).rows(), 160);
        assert_eq!(goal_view(&[s], None, 180, 120).cols(), 180);
    }
}
