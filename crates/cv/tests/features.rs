//! Golden tests of goodFeaturesToTrack / calcOpticalFlowPyrLK / SIFT / FLANN against
//! OpenCV 4.13 (`golden/gen_feat.cpp`).
//!
//! Run with `cargo test -p hb_cv --release --test features -- --nocapture` for the table.

mod common;

use common::{Golden, Report};
use hb_cv::*;

fn pts(m: &Mat<f32>) -> Vec<[f32; 2]> {
    (0..m.rows())
        .map(|i| [m.at(i, 0, 0), m.at(i, 1, 0)])
        .collect()
}

fn pts_mat(p: &[[f32; 2]]) -> Mat<f32> {
    Mat::from_vec(p.len(), 2, 1, p.iter().flat_map(|q| [q[0], q[1]]).collect())
}

/// Compares point lists: shape must match, then element-wise.
fn cmp_pts(r: &mut Report, case: &str, got: &[[f32; 2]], want: &Mat<f32>) {
    if got.len() != want.rows() {
        r.push(
            &format!("{case} (n {} vs {})", got.len(), want.rows()),
            f64::INFINITY,
            1,
            1,
            false,
        );
        return;
    }
    r.cmp(case, &pts_mat(got), want, 0.0, 0.0);
}

fn klt_cases(g: &Golden, r: &mut Report) {
    for name in g.names("eig/") {
        let parts: Vec<&str> = name.split('/').collect();
        let src = g.u8(&format!("in/{}", parts[1]));
        let bs: usize = parts[2].parse().unwrap();
        r.cmp(
            &name,
            &corner_min_eigen_val(&src, bs),
            &g.f32(&name),
            0.0,
            0.0,
        );
    }
    for name in g.names("pyrdown/") {
        let src = g.u8(&format!("in/{}", &name[8..]));
        r.cmp(&name, &pyr_down(&src), &g.u8(&name), 0.0, 0.0);
    }
    for name in g.names("gftt/") {
        let parts: Vec<&str> = name.split('/').collect();
        if parts.len() < 6 {
            continue; // KLT cases below
        }
        let src = g.u8(&format!("in/{}", parts[1]));
        let got = good_features_to_track(
            &src,
            parts[2].parse().unwrap(),
            parts[3].parse().unwrap(),
            parts[4].parse().unwrap(),
            parts[5].parse().unwrap(),
        );
        cmp_pts(r, &name, &got, &g.f32(&name));
    }
    for name in g.names("kltparams/") {
        let k = &name[10..];
        let p = g.f64(&name);
        let q = p.row(0);
        let a = g.u8(if g.items.contains_key("in/a200x150") {
            "in/a200x150"
        } else {
            "in/gray640"
        });
        let b = g.u8(&format!("in/b/{k}"));
        let (mc, ql, md, bs, win, lvl, fb) = (
            q[0] as usize,
            q[1],
            q[2],
            q[3] as usize,
            q[4] as usize,
            q[5] as usize,
            q[6],
        );
        let p0 = good_features_to_track(&a, mc, ql, md, bs);
        cmp_pts(r, &format!("gftt/{k}"), &p0, &g.f32(&format!("gftt/{k}")));
        let lp = LkParams {
            win,
            max_level: lvl,
            ..Default::default()
        };
        let (p1, st, err) = calc_optical_flow_pyr_lk(&a, &b, &p0, &lp);
        cmp_pts(
            r,
            &format!("lk/fwd/pts/{k}"),
            &p1,
            &g.f32(&format!("lk/fwd/pts/{k}")),
        );
        r.cmp(
            &format!("lk/fwd/st/{k}"),
            &Mat::from_vec(st.len(), 1, 1, st.clone()),
            &g.u8(&format!("lk/fwd/st/{k}")),
            0.0,
            0.0,
        );
        r.cmp(
            &format!("lk/fwd/err/{k}"),
            &Mat::from_vec(err.len(), 1, 1, err.clone()),
            &g.f32(&format!("lk/fwd/err/{k}")),
            0.0,
            0.0,
        );
        let (p0r, st2, _) = calc_optical_flow_pyr_lk(&b, &a, &p1, &lp);
        cmp_pts(
            r,
            &format!("lk/bwd/pts/{k}"),
            &p0r,
            &g.f32(&format!("lk/bwd/pts/{k}")),
        );
        r.cmp(
            &format!("lk/bwd/st/{k}"),
            &Mat::from_vec(st2.len(), 1, 1, st2),
            &g.u8(&format!("lk/bwd/st/{k}")),
            0.0,
            0.0,
        );
        let (pa, pb) = klt_pairs(&a, &b, mc, ql, md, bs, win, lvl, fb);
        cmp_pts(r, &format!("klt/a/{k}"), &pa, &g.f32(&format!("klt/a/{k}")));
        cmp_pts(r, &format!("klt/b/{k}"), &pb, &g.f32(&format!("klt/b/{k}")));
        // prepared frames: the same pairs
        let (fa, fb_) = (hb_cv::klt_frame(&a, mc, ql, md, bs, win, lvl), hb_cv::klt_frame(&b, mc, ql, md, bs, win, lvl));
        let (qa, qb) = klt_pairs_frames(&fa, &fb_, mc, win, lvl, fb);
        assert_eq!((&qa, &qb), (&pa, &pb), "klt_pairs_frames {k}");
    }
    if g.items.contains_key("lk/pts/in") {
        let a = g.u8("in/a200x150");
        let b = g.u8("in/b/pts");
        let p0 = pts(&g.f32("lk/pts/in"));
        let lp = LkParams {
            win: 21,
            max_level: 3,
            ..Default::default()
        };
        let (p1, st, err) = calc_optical_flow_pyr_lk(&a, &b, &p0, &lp);
        cmp_pts(r, "lk/pts/out", &p1, &g.f32("lk/pts/out"));
        r.cmp(
            "lk/pts/st",
            &Mat::from_vec(st.len(), 1, 1, st),
            &g.u8("lk/pts/st"),
            0.0,
            0.0,
        );
        r.cmp(
            "lk/pts/err",
            &Mat::from_vec(err.len(), 1, 1, err),
            &g.f32("lk/pts/err"),
            0.0,
            0.0,
        );
    }
}

#[test]
fn klt_synthetic() {
    let g = Golden::load("klt.bin");
    let mut r = Report::default();
    klt_cases(&g, &mut r);
    r.finish("goodFeaturesToTrack / calcOpticalFlowPyrLK");
}

#[test]
fn klt_frame() {
    let Some(g) = Golden::local("klt_frame.bin") else {
        return;
    };
    let mut r = Report::default();
    klt_cases(&g, &mut r);
    r.finish("KLT on a keyframe (640x360)");
}

fn row_f32(v: &[f32]) -> Mat<f32> {
    Mat::from_vec(1, v.len(), 1, v.to_vec())
}

fn sift_cases(g: &Golden, r: &mut Report) {
    for name in g.names("sift/nf/") {
        let k = &name[8..];
        let src = g.u8(&format!("in/{}", k.split('/').next().unwrap()));
        let nf = g.i32(&name).at(0, 0, 0);
        let p = hb_cv::sift::SiftParams {
            nfeatures: nf,
            ..Default::default()
        };
        let (kps, desc) = sift_detect_and_compute(&src, &p);
        let want = g.f32(&format!("sift/kp/{k}"));
        let wo = g.i32(&format!("sift/oct/{k}"));
        let wd = g.f32(&format!("sift/desc/{k}"));
        // keypoint agreement: same count and order
        let n = kps.len().min(want.rows());
        let mut same_kp = 0;
        let mut same_desc = 0;
        let mut max_kp = 0f64;
        let mut max_desc = 0f64;
        for i in 0..n {
            let kp = &kps[i];
            let g5 = [kp.x, kp.y, kp.size, kp.angle, kp.response];
            let d = (0..5)
                .map(|c| (g5[c] as f64 - want.at(i, c, 0) as f64).abs())
                .fold(0.0, f64::max);
            max_kp = max_kp.max(d);
            if d == 0.0 && kp.octave == wo.at(i, 0, 0) {
                same_kp += 1;
            }
            let dd = (0..128)
                .map(|c| (desc.at(i, c, 0) as f64 - wd.at(i, c, 0) as f64).abs())
                .fold(0.0, f64::max);
            max_desc = max_desc.max(dd);
            if dd == 0.0 {
                same_desc += 1;
            }
        }
        let total = want.rows().max(kps.len());
        r.push(
            &format!("sift/{k} kp ({} vs {})", kps.len(), want.rows()),
            max_kp,
            total - same_kp,
            total,
            same_kp == total,
        );
        r.push(
            &format!("sift/{k} desc"),
            max_desc,
            total - same_desc,
            total,
            same_desc == total,
        );
    }
}

#[test]
fn sift_synthetic() {
    let g = Golden::load("sift.bin");
    let mut r = Report::default();
    for name in g.names("hal/x/") {
        let k = &name[6..];
        let x = g.f32(&name);
        let y = g.f32(&format!("hal/y/{k}"));
        let e = g.f32(&format!("hal/e/{k}"));
        let n = x.cols();
        let mut o = vec![0f32; n];
        hb_cv::sift::hal_fast_atan2_deg(y.data(), x.data(), &mut o);
        r.cmp(
            &format!("hal/atan/{k}"),
            &row_f32(&o),
            &g.f32(&format!("hal/atan/{k}")),
            0.0,
            0.0,
        );
        hb_cv::sift::hal_magnitude(x.data(), y.data(), &mut o);
        r.cmp(
            &format!("hal/mag/{k}"),
            &row_f32(&o),
            &g.f32(&format!("hal/mag/{k}")),
            0.0,
            0.0,
        );
        let mut ev = e.data().to_vec();
        hb_cv::sift::hal_exp32f(&mut ev);
        r.cmp(
            &format!("hal/exp/{k}"),
            &row_f32(&ev),
            &g.f32(&format!("hal/exp/{k}")),
            0.0,
            0.0,
        );
    }
    let mut ev = g.f32("hal/ewide").data().to_vec();
    hb_cv::sift::hal_exp32f(&mut ev);
    r.cmp(
        "hal/expwide",
        &row_f32(&ev),
        &g.f32("hal/expwide"),
        0.0,
        0.0,
    );
    let sg = g.f64("blur/sigma");
    let src = g.f32("blur/in");
    for i in 0..sg.rows() {
        let s = sg.at(i, 0, 0);
        let want = g.f32(&format!("gk/{i}"));
        let k = hb_cv::sift::gaussian_kernel(want.rows(), s);
        r.cmp(
            &format!("gk/{i}"),
            &Mat::from_vec(k.len(), 1, 1, k),
            &want,
            0.0,
            0.0,
        );
        r.cmp(
            &format!("blur/{i}"),
            &hb_cv::sift::gaussian_blur_f32(&src, s),
            &g.f32(&format!("blur/{i}")),
            0.0,
            0.0,
        );
    }
    {
        let c = g.u8("in/sc");
        let base = hb_cv::sift::create_initial_image(&c, 1.6);
        r.cmp("stage/base", &base, &g.f32("stage/base"), 0.0, 0.0);
        // the golden keeps the last two octaves of the 6-layer pyramid
        let n_oct = ((base.cols().min(base.rows()) as f64).ln() / 2f64.ln() - 2.0).round_ties_even()
            as usize
            + 1;
        let pyr = hb_cv::sift::build_gaussian_pyramid(base, n_oct, 3, 1.6);
        for name in g.names("stage/pyr/") {
            let i: usize = name[10..].parse().unwrap();
            r.cmp(&name, &pyr[i], &g.f32(&name), 0.0, 0.0);
        }
    }
    sift_cases(&g, &mut r);
    r.finish("SIFT (synthetic)");
}

#[test]
fn sift_frame() {
    let Some(g) = Golden::local("sift_frame.bin") else {
        return;
    };
    let mut r = Report::default();
    sift_cases(&g, &mut r);
    r.finish("SIFT on keyframes (1280x720)");
}

/// Replays the FLANN cases: each case is a sequence of matches on one fresh thread.
fn flann_cases(g: &Golden, r: &mut Report) {
    for name in g.names("flannp/") {
        let k = &name[7..];
        let p = g.i32(&name);
        let (trees, checks, steps) = (
            p.at(0, 0, 0) as usize,
            p.at(0, 1, 0),
            p.at(0, 2, 0) as usize,
        );
        let seq = flann_seq(k, steps);
        let mut st = FlannState::default();
        for (s, (qa, tb)) in seq.iter().enumerate() {
            let q = g.f32(&format!("desc/{qa}"));
            let t = g.f32(&format!("desc/{tb}"));
            let pre = format!("flann/{k}/{s}");
            let knn = flann_knn_match(&q, &t, trees, checks, 2, &mut st);
            let want_i = g.i32(&format!("{pre}/idx"));
            let want_d = g.f32(&format!("{pre}/dist"));
            let mut same = 0;
            for (i, m) in knn.iter().enumerate() {
                if m.len() == 2
                    && m[0].0 == want_i.at(i, 0, 0)
                    && m[1].0 == want_i.at(i, 1, 0)
                    && m[0].1 == want_d.at(i, 0, 0)
                    && m[1].1 == want_d.at(i, 1, 0)
                {
                    same += 1;
                }
            }
            r.push(
                &format!("{pre} knn ({qa}->{tb})"),
                0.0,
                knn.len() - same,
                knn.len(),
                same == knn.len(),
            );
            let wr = g.i32(&format!("{pre}/rng"));
            let ws = (wr.at(0, 0, 0) as u32 as u64) | ((wr.at(0, 1, 0) as u32 as u64) << 32);
            r.push(
                &format!("{pre} rng state"),
                0.0,
                (st.rng.state != ws) as usize,
                1,
                st.rng.state == ws,
            );
        }
        // bridge (ratio test) on a fresh state for the first step
        let (qa, tb) = &seq[0];
        let q = g.f32(&format!("desc/{qa}"));
        let t = g.f32(&format!("desc/{tb}"));
        let mut fresh = FlannState::default();
        let (ia, ib) = match_flann_with_state(&q, &t, trees, checks, 0.75, q.rows(), &mut fresh);
        let wa = g.i32(&format!("flann/{k}/0/ia"));
        let wb = g.i32(&format!("flann/{k}/0/ib"));
        let ok = ia.len() == wa.rows()
            && ia
                .iter()
                .enumerate()
                .all(|(i, &v)| v == wa.at(i, 0, 0) && ib[i] == wb.at(i, 0, 0));
        r.push(
            &format!("flann/{k} ratio pairs ({} vs {})", ia.len(), wa.rows()),
            0.0,
            (!ok) as usize,
            1,
            ok,
        );
    }
}

/// The (query, train) descriptor names of each FLANN case (see gen_feat.cpp).
fn flann_seq(k: &str, steps: usize) -> Vec<(&'static str, &'static str)> {
    let v: Vec<(&str, &str)> = match k {
        "ab" | "ab4x32" => vec![("a", "b")],
        "ba" => vec![("b", "a")],
        "seq" => vec![
            ("a", "b"),
            ("b", "a"),
            ("c", "a"),
            ("a", "c"),
            ("a", "b"),
            ("b", "c"),
        ],
        "f12" => vec![("f1", "f2")],
        "fseq" => vec![("f2", "f1"), ("f1", "f2"), ("f1x", "f2"), ("f1", "f1x")],
        _ => panic!("unknown flann case {k}"),
    };
    assert_eq!(v.len(), steps);
    v
}

#[test]
fn flann_synthetic() {
    let g = Golden::load("flann.bin");
    let mut r = Report::default();
    flann_cases(&g, &mut r);
    r.finish("FLANN knnMatch (synthetic)");
}

#[test]
fn flann_frame() {
    let Some(g) = Golden::local("flann_frame.bin") else {
        return;
    };
    let mut r = Report::default();
    flann_cases(&g, &mut r);
    r.finish("FLANN knnMatch on keyframe SIFT");
}
