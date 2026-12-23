//! Golden tests of the drawing functions against OpenCV 4.13 (`golden/gen_draw.cpp`).
//!
//! Run with `cargo test -p hb_cv --release --test draw -- --nocapture` for the table.

mod common;

use common::{Golden, Report};
use hb_cv::*;

fn texts(g: &Golden) -> Vec<String> {
    let mut out = Vec::new();
    for i in 0.. {
        let k = format!("text/{i}");
        if !g.items.contains_key(&k) {
            break;
        }
        let e = g.entry(&k);
        // keep raw bytes: invalid UTF-8 is not expected (texts are UTF-8 in hb)
        out.push(String::from_utf8(e.bytes.clone()).unwrap());
    }
    out
}

/// Replays one op row (see gen_draw.cpp).
fn apply(img: &mut MatU8, o: &[f64], texts: &[String]) {
    let t = o[0] as i32;
    let c = [o[1] as u8, o[2] as u8, o[3] as u8, 0];
    let p = &o[4..];
    let i = |k: usize| p[k] as i32;
    match t {
        0 => line(img, (i(0), i(1)), (i(2), i(3)), c, i(4), i(5)),
        1 => circle(img, (i(0), i(1)), i(2), c, i(3), i(4)),
        2 => ellipse(
            img,
            (i(0), i(1)),
            (i(2), i(3)),
            p[4],
            p[5],
            p[6],
            c,
            i(7),
            i(8),
        ),
        3 => rectangle(img, (i(0), i(1)), (i(2), i(3)), c, i(4), i(5)),
        4 => {
            let n = i(0) as usize;
            let pts: Vec<(i32, i32)> = (0..n).map(|k| (i(5 + 2 * k), i(6 + 2 * k))).collect();
            polylines(img, &[pts], i(1) != 0, c, i(2), i(3), i(4));
        }
        5 => draw_marker(img, (i(0), i(1)), c, i(2), i(3), i(4), i(5)),
        6 => put_text(
            img,
            &texts[i(0) as usize],
            (i(1), i(2)),
            p[3],
            c,
            i(4),
            i(5),
        ),
        7 => rectangle_rect(img, i(0), i(1), i(2), i(3), c, i(4), i(5)),
        _ => panic!("op {t}"),
    }
}

fn run_cases(g: &Golden, r: &mut Report) {
    let texts = texts(g);
    for name in g.names("out/") {
        let case = &name[4..];
        let ops = g.f64(&format!("ops/{case}"));
        let bg = String::from_utf8(g.entry(&format!("bgof/{case}")).bytes.clone()).unwrap();
        let mut img = g.u8(&format!("bg/{bg}"));
        for row in 0..ops.rows() {
            apply(&mut img, ops.row(row), &texts);
        }
        r.cmp(case, &img, &g.u8(&name), 0.0, 0.0);
    }
}

#[test]
fn drawing() {
    let g = Golden::load("draw.bin");
    let mut r = Report::default();
    run_cases(&g, &mut r);
    // getTextSize
    let texts = texts(&g);
    let ts = g.f64("textsize");
    let (mut bad, mut max) = (0usize, 0f64);
    for row in 0..ts.rows() {
        let q = ts.row(row);
        let (w, h, b) = get_text_size(&texts[q[0] as usize], q[1], q[2] as i32);
        let d = [
            (w as f64 - q[3]).abs(),
            (h as f64 - q[4]).abs(),
            (b as f64 - q[5]).abs(),
        ];
        let m = d.iter().cloned().fold(0.0, f64::max);
        if m > 0.0 {
            bad += 1;
            max = max.max(m);
        }
    }
    r.push("getTextSize", max, bad, ts.rows(), bad == 0);
    r.finish("drawing");
}

#[test]
fn drawing_frame() {
    let Some(g) = Golden::local("draw_frame.bin") else {
        return;
    };
    let mut r = Report::default();
    // texts are those of draw.bin
    let base = Golden::load("draw.bin");
    let texts = texts(&base);
    for name in g.names("out/") {
        let case = &name[4..];
        let ops = g.f64(&format!("ops/{case}"));
        let bg = String::from_utf8(g.entry(&format!("bgof/{case}")).bytes.clone()).unwrap();
        let mut img = g.u8(&format!("bg/{bg}"));
        for row in 0..ops.rows() {
            apply(&mut img, ops.row(row), &texts);
        }
        r.cmp(case, &img, &g.u8(&name), 0.0, 0.0);
    }
    r.finish("drawing on a keyframe");
}

#[test]
fn vision_helpers() {
    use hb_cv::vision::*;
    let g = Golden::load("vision.bin");
    let mut r = Report::default();
    let bg = g.u8("bg");
    let (ins, src) = (g.u8("ins"), g.u8("src"));
    let mut img = bg.clone();
    fill_rect_blend(&mut img, (5, 4), (40, 30), bgr(30, 140, 250), 0.65);
    fill_rect_blend(&mut img, (100, 80), (70, 50), bgr(0, 0, 0), 0.65);
    fill_rect_blend(&mut img, (0, 10), (79, 20), bgr(200, 10, 10), 0.3);
    r.cmp("FillRectBlend", &img, &g.u8("fillblend"), 0.0, 0.0);
    let mut img = bg.clone();
    paste_blend(&mut img, &ins, 5, 3, 0.85);
    paste_blend(&mut img, &ins, 70, 50, 0.85);
    paste_blend(&mut img, &ins, 63, 49, 0.4);
    r.cmp("PasteBlend", &img, &g.u8("pasteblend"), 0.0, 0.0);
    let mut img = bg.clone();
    copy_into(&mut img, &src, -5, -3);
    copy_into(&mut img, &src, 70, 50);
    copy_into(&mut img, &src, 30, 20);
    r.cmp("CopyInto", &img, &g.u8("copyinto"), 0.0, 0.0);
    let mut img = bg.clone();
    text_outlined(
        &mut img,
        "Tor 12 – Würfe",
        3,
        20,
        bgr(235, 235, 235),
        0.5,
        1,
    );
    text_outlined(&mut img, "7m", 40, 50, bgr(0, 230, 255), 0.8, 2);
    r.cmp(
        "TextOutlined (UTF-8 -> ?)",
        &img,
        &g.u8("textoutlined"),
        0.0,
        0.0,
    );
    let mut img = bg.clone();
    let pts = vec![
        [3.3, 4.7],
        [30.55, 2.25],
        [55.5, 20.9],
        [77.0, 58.5],
        [10.125, 50.375],
    ];
    polylines_aa(&mut img, &[pts], false, bgr(0, 255, 255), 2);
    rectangle(&mut img, (60, 5), (70, 15), bgr(255, 255, 255), 1);
    rectangle_aa(&mut img, (40, 40), (46, 46), bgr(255, 0, 255), -1);
    r.cmp(
        "PolylinesAA / Rectangle / RectangleAA",
        &img,
        &g.u8("polyrect"),
        0.0,
        0.0,
    );
    r.finish("vision helpers");
}
