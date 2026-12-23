use hb_cv::*;

fn sample() -> MatU8 {
    let mut m = MatU8::new(17, 23, 3);
    for (i, v) in m.data_mut().iter_mut().enumerate() {
        *v = (i * 37 % 251) as u8;
    }
    m
}

#[test]
fn png_round_trip_is_lossless() {
    let dir = std::env::temp_dir().join(format!("hb_cv_io_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let m = sample();
    let p = dir.join("a.png");
    imwrite(&p, &m).unwrap();
    assert_eq!(imread(&p, ReadMode::Color).unwrap(), m);
    let g = bgr2gray(&m);
    let pg = dir.join("g.png");
    imwrite(&pg, &g).unwrap();
    assert_eq!(imread(&pg, ReadMode::Gray).unwrap(), g);
    // colour PNG read as grey uses BGR2GRAY
    assert_eq!(imread(&p, ReadMode::Gray).unwrap(), g);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn jpeg_quality_and_size() {
    let m = sample();
    let hi = imencode_jpeg(&m, 95).unwrap();
    let lo = imencode_jpeg(&m, 20).unwrap();
    assert!(lo.len() < hi.len(), "quality must change the size");
    let back = imdecode(&hi, ReadMode::Color).unwrap();
    assert_eq!((back.rows(), back.cols(), back.channels()), (17, 23, 3));
    let gray = imdecode(&hi, ReadMode::Gray).unwrap();
    assert_eq!((gray.rows(), gray.cols(), gray.channels()), (17, 23, 1));
}

#[test]
fn unsupported_extension_errors() {
    let m = sample();
    assert!(imwrite(std::env::temp_dir().join("x.bmpx"), &m).is_err());
    assert!(imread("/nonexistent/file.png", ReadMode::Color).is_err());
}
