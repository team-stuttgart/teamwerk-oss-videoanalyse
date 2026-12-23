//! Golden tests against OpenCV 4.13 (arm64 build with carotene + KleidiCV, as linked by
//! the Go tool). Goldens: `testdata/*.bin` (synthetic, in git) and `testdata/local/*.bin`
//! (derived from a real frame, generated locally). See README.md.
//!
//! Run with `cargo test -p hb_cv --test golden -- --nocapture` to see the per-case table.

mod common;

use common::{Golden, Report};
use hb_cv::*;

const F32_REL: f64 = 1e-5;

fn interp(s: &str) -> Interp {
    match s {
        "nearest" => Interp::Nearest,
        "linear" => Interp::Linear,
        "cubic" => Interp::Cubic,
        "area" => Interp::Area,
        _ => panic!("interp {s}"),
    }
}

fn size(s: &str) -> (usize, usize) {
    let (w, h) = s.split_once('x').unwrap();
    (w.parse().unwrap(), h.parse().unwrap())
}

#[test]
fn color() {
    let g = Golden::load("color.bin");
    let mut r = Report::default();
    for name in g.names("in/") {
        let k = &name[3..];
        let src = g.u8(&name);
        r.cmp(
            &format!("bgr2gray/{k}"),
            &bgr2gray(&src),
            &g.u8(&format!("gray/{k}")),
            0.0,
            0.0,
        );
        r.cmp(
            &format!("bgr2rgb/{k}"),
            &bgr2rgb(&src),
            &g.u8(&format!("rgb/{k}")),
            0.0,
            0.0,
        );
        r.cmp(
            &format!("bgr2lab/{k}"),
            &bgr2lab(&src),
            &g.u8(&format!("lab/{k}")),
            0.0,
            0.0,
        );
    }
    r.finish("cvtColor");
}

#[test]
fn resize_synthetic() {
    let g = Golden::load("resize.bin");
    let mut r = Report::default();
    for name in g.names("rs/") {
        let parts: Vec<&str> = name.split('/').collect();
        let (inp, ip, (w, h)) = (parts[1], interp(parts[2]), size(parts[3]));
        let case = format!("{inp} {} {w}x{h}", parts[2]);
        if inp.starts_with('f') {
            let src = g.f32(&format!("in/{inp}"));
            r.cmp(
                &case,
                &resize_f32(&src, w, h, ip),
                &g.f32(&name),
                1e-4,
                F32_REL,
            );
        } else {
            let src = g.u8(&format!("in/{inp}"));
            r.cmp(&case, &resize(&src, w, h, ip), &g.u8(&name), 0.0, 0.0);
        }
    }
    let src = g.u8("in/mag41");
    r.cmp(
        "mag41 nearest fx=4",
        &resize_scale(&src, 4.0, 4.0, Interp::Nearest),
        &g.u8("rsfx/mag41/nearest/4"),
        0.0,
        0.0,
    );
    r.finish("resize (synthetic)");
}

#[test]
fn threshold_arith() {
    let g = Golden::load("arith.bin");
    let mut r = Report::default();
    let a = g.u8("in/a");
    let b = g.u8("in/b");
    r.cmp(
        "thr bin 0",
        &threshold(&a, 0.0, 255.0, ThreshType::Binary, false).0,
        &g.u8("thr/a/bin/0"),
        0.0,
        0.0,
    );
    r.cmp(
        "thr bin 30",
        &threshold(&a, 30.0, 255.0, ThreshType::Binary, false).0,
        &g.u8("thr/a/bin/30"),
        0.0,
        0.0,
    );
    r.cmp(
        "thr bininv 200",
        &threshold(&a, 200.0, 255.0, ThreshType::BinaryInv, false).0,
        &g.u8("thr/a/bininv/200"),
        0.0,
        0.0,
    );
    for k in ["a", "s"] {
        let src = g.u8(&format!("in/{k}"));
        let (o, t) = threshold(&src, 0.0, 255.0, ThreshType::Binary, true);
        let want_t = g.f64(&format!("thrval/{k}/otsu")).data()[0];
        r.push(
            &format!("otsu value {k}"),
            (t - want_t).abs(),
            (t != want_t) as usize,
            1,
            t == want_t,
        );
        r.cmp(
            &format!("thr otsu bin {k}"),
            &o,
            &g.u8(&format!("thr/{k}/otsu/bin")),
            0.0,
            0.0,
        );
        let (o, _) = threshold(&src, 0.0, 255.0, ThreshType::BinaryInv, true);
        r.cmp(
            &format!("thr otsu bininv {k}"),
            &o,
            &g.u8(&format!("thr/{k}/otsu/bininv")),
            0.0,
            0.0,
        );
    }
    r.cmp("absdiff", &absdiff(&a, &b), &g.u8("absdiff"), 0.0, 0.0);
    r.cmp("min", &min(&a, &b), &g.u8("min"), 0.0, 0.0);
    r.cmp("bitwise_and", &bitwise_and(&a, &b), &g.u8("and"), 0.0, 0.0);
    r.cmp("bitwise_not", &bitwise_not(&a), &g.u8("not"), 0.0, 0.0);
    for name in g.names("aw/") {
        let parts: Vec<&str> = name.split('/').collect();
        let al: f64 = parts[2].parse().unwrap();
        let (x, y) = match parts[1] {
            "x3" => (g.u8("in/x3"), g.u8("in/y3")),
            "x4" => (g.u8("in/x4"), g.u8("in/y4")),
            "fill" => (g.u8("in/fill"), g.u8("in/y3")),
            s => panic!("{s}"),
        };
        r.cmp(
            &format!("addWeighted {} {al}", parts[1]),
            &add_weighted(&x, al, &y, 1.0 - al, 0.0),
            &g.u8(&name),
            0.0,
            0.0,
        );
    }
    for name in g.names("awroi/") {
        let parts: Vec<&str> = name.split('/').collect();
        let al: f64 = parts[2].parse().unwrap();
        let mut img = g.u8("in/base");
        match parts[1] {
            "ins" => add_weighted_roi(&mut img, 5, 3, &g.u8("in/ins"), al, 1.0 - al, 0.0, true),
            "full" => add_weighted_roi(&mut img, 0, 7, &g.u8("in/full"), al, 1.0 - al, 0.0, true),
            "rev" => add_weighted_roi(&mut img, 5, 3, &g.u8("in/ins"), al, 1.0 - al, 0.0, false),
            s => panic!("{s}"),
        }
        r.cmp(
            &format!("addWeighted roi {} {al}", parts[1]),
            &img,
            &g.u8(&name),
            0.0,
            0.0,
        );
    }
    {
        let (p, q) = (g.u8("in/p"), g.u8("in/q"));
        let alphas = g.f64("awmany/alpha");
        let want = g.u8("awmany/out");
        let mut got = MatU8::new(want.rows(), want.cols(), 1);
        for (i, &a) in alphas.data().iter().enumerate() {
            let o = add_weighted(&p, a, &q, 1.0 - a, 0.0);
            got.row_mut(i).copy_from_slice(o.data());
        }
        r.cmp("addWeighted 200 alphas, len 93", &got, &want, 0.0, 0.0);
    }
    {
        let ims = g.u8("otsumany/in");
        let vals = g.f64("otsumany/val");
        let mut got = Mat::<f64>::new(vals.rows(), 1, 1);
        for i in 0..ims.rows() {
            got.data_mut()[i] = hb_cv::thresh::otsu_threshold(ims.row(i));
        }
        r.cmp("otsu threshold 60 images", &got, &vals, 0.0, 0.0);
    }
    r.finish("threshold / arithmetic");
}

#[test]
fn misc() {
    let g = Golden::load("misc.bin");
    let mut r = Report::default();
    for k in ["a", "g"] {
        let src = g.u8(&format!("in/{k}"));
        let lap = laplacian_k1_f64(&src);
        r.cmp(
            &format!("laplacian {k}"),
            &lap,
            &g.f64(&format!("lap/{k}")),
            0.0,
            0.0,
        );
        let (m, s) = mean_std_dev(&lap);
        let want = g.f64(&format!("msd/{k}"));
        let got = Mat::from_vec(1, 2, 1, vec![m[0], s[0]]);
        r.cmp(&format!("meanStdDev {k}"), &got, &want, 0.0, 0.0);
    }
    let a = g.u8("in/a");
    let c3 = g.u8("in/c3");
    r.cmp(
        "copyMakeBorder gray",
        &copy_make_border_constant(&a, 0, 0, 13, 14, [77.0, 0.0, 0.0, 0.0]),
        &g.u8("border/a"),
        0.0,
        0.0,
    );
    r.cmp(
        "copyMakeBorder bgr 20",
        &copy_make_border_constant(&c3, 20, 20, 20, 20, [0.0; 4]),
        &g.u8("border/c3"),
        0.0,
        0.0,
    );
    r.cmp(
        "copyMakeBorder bgr col",
        &copy_make_border_constant(&c3, 1, 2, 3, 4, [10.0, 20.0, 30.0, 0.0]),
        &g.u8("border/c3b"),
        0.0,
        0.0,
    );
    r.cmp(
        "hconcat",
        &hconcat(&c3, &g.u8("in/d3")),
        &g.u8("hconcat"),
        0.0,
        0.0,
    );
    r.cmp(
        "vconcat",
        &vconcat(&c3, &g.u8("in/e3")),
        &g.u8("vconcat"),
        0.0,
        0.0,
    );
    r.finish("laplacian / meanStdDev / border / concat");
}

#[test]
fn morph_ccl() {
    let g = Golden::load("morph.bin");
    let mut r = Report::default();
    let k = structuring_rect(2, 2);
    for name in g.names("in/") {
        let key = &name[3..];
        let src = g.u8(&name);
        r.cmp(
            &format!("open2x2 {key}"),
            &morphology_open(&src, k),
            &g.u8(&format!("open/{key}")),
            0.0,
            0.0,
        );
        let cc = connected_components_with_stats(&src);
        cmp_cc(&mut r, &format!("cc {key}"), &cc, &g, &format!("cc/{key}"));
        let n = g.i32(&format!("cc/{key}/n")).data()[0] as usize;
        r.push(
            &format!("cc {key} n"),
            (cc.n as f64 - n as f64).abs(),
            (cc.n != n) as usize,
            1,
            cc.n == n,
        );
    }
    r.finish("morphology / connected components");
}

fn cmp_cc(r: &mut Report, case: &str, cc: &Components, g: &Golden, prefix: &str) {
    r.cmp(
        &format!("{case} labels"),
        &cc.labels,
        &g.i32(&format!("{prefix}/labels")),
        0.0,
        0.0,
    );
    let stats = Mat::from_vec(
        cc.stats.len(),
        5,
        1,
        cc.stats.iter().flatten().copied().collect(),
    );
    r.cmp(
        &format!("{case} stats"),
        &stats,
        &g.i32(&format!("{prefix}/stats")),
        0.0,
        0.0,
    );
    let cents = Mat::from_vec(
        cc.centroids.len(),
        2,
        1,
        cc.centroids.iter().flatten().copied().collect(),
    );
    r.cmp(
        &format!("{case} centroids"),
        &cents,
        &g.f64(&format!("{prefix}/cents")),
        0.0,
        0.0,
    );
}

#[test]
fn nms() {
    let g = Golden::load("nms.bin");
    let mut r = Report::default();
    for name in g.names("nms/") {
        let parts: Vec<&str> = name.split('/').collect();
        let t = parts[1];
        let st: f32 = parts[2].parse().unwrap();
        let rm = g.i32(&format!("in/rects/{t}"));
        let rects: Vec<Rect> = rm
            .data()
            .chunks_exact(4)
            .map(|c| Rect::from_corners(c[0], c[1], c[2], c[3]))
            .collect();
        let scores = g.f32(&format!("in/scores/{t}")).into_vec();
        let got: Vec<i32> = nms_boxes(&rects, &scores, st, 0.5)
            .into_iter()
            .map(|i| i as i32)
            .collect();
        let want = g.i32(&name).into_vec();
        let ok = got == want;
        r.push(
            &format!("NMSBoxes set {t} score>{st}"),
            if ok { 0.0 } else { 1.0 },
            (!ok) as usize,
            want.len().max(1),
            ok,
        );
    }
    r.finish("NMSBoxes");
}

#[test]
fn blob() {
    let g = Golden::load("blob.bin");
    let mut r = Report::default();
    let p = g.u8("in/p32");
    let got = blob_from_image(&p, 1.0, (32, 32), [0.0; 4], false);
    r.cmp(
        "blob bgr scale1",
        &Mat::from_vec(1, got.len(), 1, got),
        &g.f32("blob/p32"),
        0.0,
        0.0,
    );
    for name in g.names("in/g") {
        let k = &name[3..];
        let src = g.u8(&name);
        let got = blob_from_image(&src, 1.0 / 127.5, (100, 32), [127.5, 0.0, 0.0, 0.0], false);
        r.cmp(
            &format!("blob gray {k}"),
            &Mat::from_vec(1, got.len(), 1, got),
            &g.f32(&format!("blob/{k}")),
            0.0,
            0.0,
        );
    }
    r.finish("blobFromImage");
}

#[test]
fn remap() {
    let g = Golden::load("remap.bin");
    let mut r = Report::default();
    let s1 = g.u8("in/s1");
    let s3 = g.u8("in/s3");
    for name in g.names("in/mx/") {
        let k = &name[6..];
        let mx = g.f32(&name);
        let my = g.f32(&format!("in/my/{k}"));
        r.cmp(
            &format!("remap gray {k}"),
            &remap_linear(&s1, &mx, &my, [0.0, 0.0, 0.0, 255.0]),
            &g.u8(&format!("remap/s1/{k}")),
            0.0,
            0.0,
        );
        r.cmp(
            &format!("remap bgr {k}"),
            &remap_linear(&s3, &mx, &my, [0.0; 4]),
            &g.u8(&format!("remap/s3/{k}")),
            0.0,
            0.0,
        );
    }
    r.finish("remap");
}

fn quad(m: &Mat<f32>) -> [[f32; 2]; 4] {
    let d = m.data();
    [[d[0], d[1]], [d[2], d[3]], [d[4], d[5]], [d[6], d[7]]]
}

#[test]
fn warp() {
    let g = Golden::load("warp.bin");
    let mut r = Report::default();
    let s3 = g.u8("in/s3");
    for name in g.names("warp/") {
        let parts: Vec<&str> = name.split('/').collect();
        let (q, (w, h)) = (parts[1], size(parts[2]));
        let src_q = quad(&g.f32(&format!("in/quad/{q}")));
        let dst_q = [
            [0.0, 0.0],
            [w as f32, 0.0],
            [w as f32, h as f32],
            [0.0, h as f32],
        ];
        let m = get_perspective_transform(&src_q, &dst_q);
        let want_m = g.f64(&format!("M/{q}"));
        r.cmp(
            &format!("getPerspectiveTransform {q}"),
            &Mat::from_vec(3, 3, 1, m.to_vec()),
            &want_m,
            0.0,
            0.0,
        );
        r.cmp(
            &format!("warpPerspective {q} {w}x{h}"),
            &warp_perspective(&s3, &m, w, h),
            &g.u8(&name),
            0.0,
            0.0,
        );
    }
    r.finish("perspective");
}

#[test]
fn real_frame() {
    let Some(g) = Golden::local("frame.bin") else {
        return;
    };
    let mut r = Report::default();
    let img = g.u8("in/frame");
    let gray = bgr2gray(&img);
    r.cmp("bgr2gray frame", &gray, &g.u8("gray/frame"), 0.0, 0.0);
    r.cmp(
        "bgr2lab frame",
        &bgr2lab(&img),
        &g.u8("lab/frame"),
        0.0,
        0.0,
    );
    let (fw, fh) = (img.cols(), img.rows());
    r.cmp(
        "area half bgr",
        &resize(&img, fw / 2, fh / 2, Interp::Area),
        &g.u8("rs/frame/area/half"),
        0.0,
        0.0,
    );
    r.cmp(
        "area 427x240 bgr",
        &resize(&img, 427, 240, Interp::Area),
        &g.u8("rs/frame/area/427x240"),
        0.0,
        0.0,
    );
    r.cmp(
        "area quarter bgr",
        &resize(&img, fw / 4, fh / 4, Interp::Area),
        &g.u8("rs/frame/area/quarter"),
        0.0,
        0.0,
    );
    r.cmp(
        "area half gray",
        &resize(&gray, fw / 2, fh / 2, Interp::Area),
        &g.u8("rs/gray/area/half"),
        0.0,
        0.0,
    );
    r.cmp(
        "linear half gray",
        &resize(&gray, fw / 2, fh / 2, Interp::Linear),
        &g.u8("rs/gray/linear/half"),
        0.0,
        0.0,
    );
    r.cmp(
        "area 400x225 gray",
        &resize(&gray, 400, 225, Interp::Area),
        &g.u8("rs/gray/area/400x225"),
        0.0,
        0.0,
    );
    let tile = img.roi(280, 0, 720, 720);
    r.cmp(
        "yolox tile linear 640",
        &resize(&tile, 640, 640, Interp::Linear),
        &g.u8("rs/tile720/linear/640x640"),
        0.0,
        0.0,
    );
    let tile2 = img.roi(0, 300, 1280, 420);
    r.cmp(
        "yolox strip linear 640x210",
        &resize(&tile2, 640, 210, Interp::Linear),
        &g.u8("rs/tile1280x420/linear/640x210"),
        0.0,
        0.0,
    );
    let lb = g.u8("in/letterbox");
    let blob = blob_from_image(&lb, 1.0, (640, 640), [0.0; 4], false);
    r.cmp(
        "blob letterbox",
        &Mat::from_vec(1, blob.len(), 1, blob),
        &g.f32("blob/letterbox"),
        0.0,
        0.0,
    );
    for (inp, ip, w, h, key) in [
        (
            "crop61x147",
            Interp::Linear,
            128,
            256,
            "rs/crop61x147/linear/128x256",
        ),
        (
            "q640x360",
            Interp::Cubic,
            1280,
            720,
            "rs/q640x360/cubic/1280x720",
        ),
        ("gc23x31", Interp::Cubic, 29, 40, "rs/gc23x31/cubic/29x40"),
        ("gp70x35", Interp::Linear, 96, 48, "rs/gp70x35/linear/96x48"),
        (
            "gp130x90",
            Interp::Linear,
            70,
            48,
            "rs/gp130x90/linear/70x48",
        ),
        ("gd13x27", Interp::Area, 10, 16, "rs/gd13x27/area/10x16"),
        ("pc83x171", Interp::Area, 60, 120, "rs/pc83x171/area/60x120"),
    ] {
        let src = g.u8(&format!("in/{inp}"));
        r.cmp(
            &format!("resize {inp} -> {w}x{h}"),
            &resize(&src, w, h, ip),
            &g.u8(key),
            0.0,
            0.0,
        );
    }
    let rr = g.u8("rs/crop61x147/linear/128x256");
    r.cmp("bgr2rgb reid", &bgr2rgb(&rr), &g.u8("rgb/reid"), 0.0, 0.0);
    let gp = g.u8("in/gp70x35");
    let blob = blob_from_image(&gp, 1.0 / 127.5, (100, 32), [127.5, 0.0, 0.0, 0.0], false);
    r.cmp(
        "blob jersey gp70x35",
        &Mat::from_vec(1, blob.len(), 1, blob),
        &g.f32("blob/gp70x35"),
        0.0,
        0.0,
    );
    let (_, sd) = mean_std_dev(&laplacian_k1_f64(&gray));
    let (m, _) = mean_std_dev(&laplacian_k1_f64(&gray));
    r.cmp(
        "sharpness meanStdDev",
        &Mat::from_vec(1, 2, 1, vec![m[0], sd[0]]),
        &g.f64("msd/gray"),
        0.0,
        0.0,
    );
    // motion pipeline
    let g1 = bgr2gray(&resize(&img, 640, 360, Interp::Area));
    r.cmp("motion g1", &g1, &g.u8("motion/g1"), 0.0, 0.0);
    let shifted = img.roi(6, 4, 1274, 716);
    let g2 = bgr2gray(&resize(&shifted, 640, 360, Interp::Area));
    r.cmp(
        "motion g2 (area 1274x716->640x360)",
        &g2,
        &g.u8("motion/g2"),
        0.0,
        0.0,
    );
    let (bin, _) = threshold(
        &absdiff(&g.u8("motion/g1"), &g.u8("motion/g2")),
        30.0,
        255.0,
        ThreshType::Binary,
        false,
    );
    r.cmp("motion bin", &bin, &g.u8("motion/bin"), 0.0, 0.0);
    let cc = connected_components_with_stats(&g.u8("motion/bin"));
    cmp_cc(&mut r, "cc motion", &cc, &g, "cc/motion");
    // remaps
    let (mx, my) = (g.f32("in/mx/frame"), g.f32("in/my/frame"));
    r.cmp(
        "remap frame bgr",
        &remap_linear(&img, &mx, &my, [0.0; 4]),
        &g.u8("remap/frame"),
        0.0,
        0.0,
    );
    let (mx, my) = (g.f32("in/mx/g1"), g.f32("in/my/g1"));
    r.cmp(
        "remap g1 gray",
        &remap_linear(&g.u8("motion/g1"), &mx, &my, [0.0, 0.0, 0.0, 255.0]),
        &g.u8("remap/g1"),
        0.0,
        0.0,
    );
    // scoreboard
    let q = quad(&g.f32("in/quad/frame"));
    let dq = [[0.0, 0.0], [320.0, 0.0], [320.0, 100.0], [0.0, 100.0]];
    let m = get_perspective_transform(&q, &dq);
    r.cmp(
        "getPerspectiveTransform frame",
        &Mat::from_vec(3, 3, 1, m.to_vec()),
        &g.f64("M/frame"),
        0.0,
        0.0,
    );
    r.cmp(
        "warpPerspective frame",
        &warp_perspective(&img, &m, 320, 100),
        &g.u8("warp/frame"),
        0.0,
        0.0,
    );
    // minimap blend
    let roi3 = g.u8("in/roi3");
    let bg = MatU8::filled(133, 205, 3, [40.0, 80.0, 120.0, 0.0]);
    r.cmp(
        "addWeighted minimap",
        &add_weighted(&roi3, 0.25, &bg, 0.75, 0.0),
        &g.u8("aw/minimap"),
        0.0,
        0.0,
    );
    r.finish("real frame");
}

#[test]
fn stress() {
    let Some(g) = Golden::local("stress.bin") else {
        return;
    };
    let mut r = Report::default();
    let (mx, my) = (g.f32("in/mx"), g.f32("in/my"));
    r.cmp(
        "remap gray 256x256 random",
        &remap_linear(&g.u8("in/s1"), &mx, &my, [0.0, 0.0, 0.0, 255.0]),
        &g.u8("remap/s1"),
        0.0,
        0.0,
    );
    let s3 = g.u8("in/s3");
    r.cmp(
        "remap bgr 256x256 random",
        &remap_linear(&s3, &mx, &my, [0.0; 4]),
        &g.u8("remap/s3"),
        0.0,
        0.0,
    );
    for name in g.names("rs/") {
        let parts: Vec<&str> = name.split('/').collect();
        let (inp, ip, (w, h)) = (parts[1], interp(parts[2]), size(parts[3]));
        let src = g.u8(&format!("in/{inp}"));
        r.cmp(
            &format!("{inp} 417x301 {} {w}x{h}", parts[2]),
            &resize(&src, w, h, ip),
            &g.u8(&name),
            0.0,
            0.0,
        );
    }
    for name in g.names("warp/") {
        let q = &name[5..];
        let src_q = quad(&g.f32(&format!("in/quad/{q}")));
        let dst_q = [[0.0, 0.0], [200.0, 0.0], [200.0, 80.0], [0.0, 80.0]];
        let m = get_perspective_transform(&src_q, &dst_q);
        r.cmp(
            &format!("getPerspectiveTransform random {q}"),
            &Mat::from_vec(3, 3, 1, m.to_vec()),
            &g.f64(&format!("M/{q}")),
            0.0,
            0.0,
        );
        r.cmp(
            &format!("warpPerspective random {q}"),
            &warp_perspective(&s3, &m, 200, 80),
            &g.u8(&name),
            0.0,
            0.0,
        );
    }
    r.finish("stress (local)");
}

/// JPEG decoding is not bit-exact (zune-jpeg vs libjpeg-turbo); this reports how far the
/// decoded keyframe is from OpenCV's `imread` and checks it stays small.
#[test]
fn jpeg_decode_vs_opencv() {
    let Some(g) = Golden::local("frame.bin") else {
        return;
    };
    let path = std::env::var("HB_CV_JPEG")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| {
            std::path::PathBuf::from(std::env::var("HOME").unwrap_or_default())
                .join("hb/m2/runs/leonberg-2026-09-20-h1/keyframes/kf_00_f003486.jpg")
        });
    if !path.exists() {
        eprintln!("note: {} not found, skipping", path.display());
        return;
    }
    let want = g.u8("in/frame");
    let got = imread(&path, ReadMode::Color).unwrap();
    let mut r = Report::default();
    r.cmp("imread color (info only)", &got, &want, 255.0, 0.0);
    let sum: u64 = got
        .data()
        .iter()
        .zip(want.data())
        .map(|(a, b)| a.abs_diff(*b) as u64)
        .sum();
    let mean = sum as f64 / got.data().len() as f64;
    println!("imread color: mean abs diff {mean:.4}");
    assert!(
        mean < 1.0,
        "decoded JPEG too far from OpenCV (mean abs diff {mean})"
    );
    let gray = imread(&path, ReadMode::Gray).unwrap();
    r.cmp(
        "imread gray (info only)",
        &gray,
        &g.u8("imread_gray/frame"),
        255.0,
        0.0,
    );
    r.finish("JPEG decoding (informational)");
}
