//! Ports of the Go tests (backend_test.go, digits_test.go, ppocr_test.go) plus tests of
//! the pure helpers.

use super::*;

/// The digit readers never run on CoreML (see reader_backend); other choices stay. Go
/// also tests the OpenCV-DNN fallback without the ONNX Runtime library; ONNX Runtime is
/// built in here, so Auto always means ort-cpu.
#[test]
fn reader_backend_choice() {
    for (inp, want) in [
        ("", hb_infer::ORT_CPU),
        (hb_infer::AUTO, hb_infer::ORT_CPU),
        (hb_infer::COREML, hb_infer::ORT_CPU),
        (hb_infer::ORT_CPU, hb_infer::ORT_CPU),
        (hb_infer::DIRECTML, hb_infer::DIRECTML),
    ] {
        assert_eq!(reader_backend(inp), want, "reader_backend({inp:?})");
    }
}

/// digitCrop draws a number white on black, as the binary digit crops look.
fn digit_crop(s: &str) -> MatU8 {
    let mut m = MatU8::new(44, 60, 1);
    hb_cv::put_text(&mut m, s, (4, 38), 1.3, [255, 255, 255, 0], 4, hb_cv::draw::LINE_8);
    m
}

#[test]
fn classify_needs_all_templates() {
    let mut tpl = Templates::default();
    for s in ["18", "11", "81"] {
        tpl.add(&digit_crop(s), s.parse().unwrap());
    }
    assert!(tpl.n[1] != 0 && tpl.n[8] != 0 && tpl.n[7] == 0, "templates per digit {:?}", tpl.n);
    // 71 has no template for its 7: 11, which shares the 1, must not take its place.
    let r: Roster = [11, 18, 71].into();
    if let Some((n, p)) = tpl.classify(&digit_crop("71"), &r) {
        panic!("got {n} ({p:.2}), want no answer without a template for 7");
    }
    // One-digit roster numbers do not matter for a two-digit crop.
    let r: Roster = [11, 18, 7].into();
    let got = tpl.classify(&digit_crop("18"), &r);
    assert!(matches!(got, Some((18, _))), "got {got:?}, want 18");
}

#[test]
fn calibrated_cases() {
    #[allow(clippy::type_complexity)]
    let cases: &[(&str, i64, f64, bool, i64, f64, bool, i64, f64, bool)] = &[
        ("both agree", 77, 0.6, true, 77, 0.7, true, 77, 0.995, true),
        ("PP-OCR sure", 43, 0.995, true, 0, 0.0, false, 43, 0.98, true),
        ("PP-OCR unsure alone", 43, 0.9, true, 0, 0.0, false, 0, 0.0, false),
        ("confident disagreement", 77, 0.995, true, 11, 0.99, true, 0, 0.0, false),
        ("single digit needs both", 7, 0.999, true, 0, 0.0, false, 0, 0.0, false),
        ("single digit agreed", 8, 0.8, true, 8, 0.9, true, 8, 0.995, true),
        ("CRNN alone", 0, 0.0, false, 26, 0.97, true, 26, 0.93, true),
    ];
    for &(name, pp_n, pp, pp_ok, cr_n, cr, cr_ok, wn, wp, wok) in cases {
        assert_eq!(calibrated(pp_n, pp, pp_ok, cr_n, cr, cr_ok), (wn, wp, wok), "{name}");
    }
}

#[test]
fn ctc_and_posterior() {
    // one step certain "7", then blank: P("7") = 1
    let mut a = [0f64; 11];
    a[8] = 1.0;
    let mut b = [0f64; 11];
    b[0] = 1.0;
    let steps = vec![a, b, a];
    assert_eq!(ctc_prob(&steps, "77"), 1.0);
    assert_eq!(ctc_prob(&steps, "7"), 0.0);
    let post = number_posterior(&steps);
    assert_eq!(post[77], 1.0);
    assert_eq!(post_of(&post, 1), 0.0);
    assert_eq!(post_of(&post, 120), 0.0);
    assert!(compatible("17", 77));
    assert!(!compatible("1", 7));
    assert!(compatible("7", 7));
    assert!(!compatible("777", 77));
    assert_eq!(ppocr::greedy_digits(&steps), "77");
}

#[test]
fn number_box_and_crop() {
    // Go: image.Rect(int(x1+0.08*w), int(y1+0.14*h), int(x2-0.08*w), int(y1+0.48*h))
    assert_eq!(number_box(100.0, 50.0, 200.0, 350.0), Rectangle::new(108, 92, 192, 194));
    let img = MatU8::filled(100, 100, 3, [10.0, 20.0, 30.0, 0.0]);
    assert!(crop_gray(&img, 0.0, 0.0, 20.0, 20.0).is_none());
    let g = crop_gray(&img, -50.0, 0.0, 150.0, 100.0).unwrap();
    assert_eq!((g.cols(), g.rows()), (100, 34));
}

#[test]
fn decide_votes() {
    let v = decide(&[7, 7, 11, 7, 11], &[0.9, 0.8, 0.95, 0.7, 0.9], 2, None);
    assert_eq!((v.number, v.votes), (7, 3));
    assert!((v.share - 2.4 / 4.25).abs() < 1e-15);
    // roster filter and min votes
    let r: Roster = [11].into();
    let v = decide(&[7, 7, 11], &[0.9, 0.8, 0.95], 2, Some(&r));
    assert_eq!(v.number, 0);
    assert_eq!(v.all, BTreeMap::from([(11, 0.95)]));
    // encoding/json: int map keys sorted as strings, empty map omitted
    let v = Vote { number: 2, share: 0.5, votes: 1, all: BTreeMap::from([(2, 0.5), (10, 0.25)]) };
    assert_eq!(
        String::from_utf8(hb_gocompat::json_marshal(&v).unwrap()).unwrap(),
        r#"{"number":2,"share":0.5,"votes":1,"all":{"10":0.25,"2":0.5}}"#
    );
    let v = decide(&[], &[], 1, None);
    assert_eq!(String::from_utf8(hb_gocompat::json_marshal(&v).unwrap()).unwrap(), r#"{"number":0,"share":0,"votes":0}"#);
}

#[test]
fn templates_json_roundtrip() {
    let mut t = Templates::default();
    t.add(&digit_crop("18"), 18);
    let d = std::env::temp_dir().join(format!("hb_jersey_{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let p = d.join("digits.json");
    t.save(p.to_str().unwrap()).unwrap();
    assert_eq!(load_templates(p.to_str().unwrap()).unwrap(), t);
    let _ = std::fs::remove_dir_all(&d);
}

/// digits.json of the fixture run (written by Go's json.Marshal) survives load + save
/// byte for byte.
#[test]
fn fixture_digits_json() {
    let Some(run) = hb_testutil::fixture_run() else { return };
    let p = run.join("digits.json");
    let Ok(go) = std::fs::read(&p) else { return };
    let t = load_templates(p.to_str().unwrap()).unwrap();
    assert_eq!(hb_gocompat::json_marshal(&t).unwrap(), go);
}

fn model(name: &str) -> Option<String> {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../models").join(name);
    p.exists().then(|| p.to_string_lossy().into_owned())
}

#[test]
fn missing_model() {
    let e = Reader::new("/nonexistent/crnn.onnx", "").err().unwrap();
    assert!(hb_usererr::is(&e));
    assert!(e.to_string().starts_with("Modell fehlt: "), "{e}");
    assert!(e.to_string().ends_with("crnn.onnx (make models bzw. hb setup)"), "{e}");
    let e = PPReader::new("/nonexistent/pp.onnx", "").err().unwrap();
    assert!(e.to_string().starts_with("Modell fehlt: "));
}

/// The readers load on the CPU and read a drawn number (skipped without models/).
#[test]
fn readers_read_drawn_number() {
    let (Some(crnn), Some(pp)) = (model("text_recognition_CRNN_EN_2021sep.onnx"), model("ppocr_en_rec.onnx")) else {
        eprintln!("skipped: models/ missing");
        return;
    };
    let mut rd = Reader::new(&crnn, hb_infer::COREML).unwrap();
    assert_eq!(rd.backend(), hb_infer::ORT_CPU);
    // dark digits on a light shirt, with margins
    let mut m = MatU8::filled(60, 100, 1, [200.0, 0.0, 0.0, 0.0]);
    hb_cv::put_text(&mut m, "42", (25, 45), 1.2, [30, 30, 30, 0], 4, hb_cv::draw::LINE_AA);
    let (s, p) = rd.read(&m);
    assert!(s.starts_with('4') && p > 0.5, "free reading {s} (p {p})");
    let (n, _, ok) = rd.read_gray(&m);
    assert!(ok && n == 42, "read_gray {n} {ok}");
    rd.roster = Some([42, 24, 7].into());
    let (n, _, ok) = rd.read_gray(&m);
    assert!(ok && n == 42, "roster {n} {ok}");
    let mut pr = PPReader::new(&pp, "").unwrap();
    let (n, _, ok, digits) = pr.read_gray(&m, &[42, 24, 7].into());
    assert!(ok && digits && n == 42, "pp {n} {ok} {digits}");
}

#[test]
fn templates_merge_adds() {
    let mut a = Templates::default();
    let mut b = Templates::default();
    a.sum[3][5] = 0.25;
    a.n[3] = 1;
    b.sum[3][5] = 0.5;
    b.sum[7][0] = 1.0;
    b.n[3] = 2;
    b.n[7] = 1;
    a.merge(&b);
    assert_eq!(a.sum[3][5], 0.75);
    assert_eq!(a.sum[7][0], 1.0);
    assert_eq!(a.n[3], 3);
    assert_eq!(a.n[7], 1);
}
