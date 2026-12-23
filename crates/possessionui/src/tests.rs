use super::*;

pub(crate) fn tool(steps: Vec<Second>, dir: &std::path::Path) -> Tool {
    let run = Run {
        dir: dir.to_path_buf(),
        video: hb_rundir::VideoInfo { width: 200, height: 400, fps: 25.0, ..Default::default() },
        ..Default::default()
    };
    let gt = possession::load_gt(dir.join(GT_FILE)).unwrap();
    Tool::with_data(run, gt, None, Set::default(), HashMap::new(), steps)
}

fn steps(n: i64) -> Vec<Second> {
    (0..n).map(|i| Second { t: 10.0 + i as f64, frame: 100 + 25 * i }).collect()
}

#[test]
fn seconds_nearest_frame() {
    let mut poses = HashMap::new();
    for (f, t) in [(1, 0.9), (2, 1.6), (3, 2.0), (4, 2.5), (5, 3.4)] {
        poses.insert(f, hb_geometry::Pose { frame: f, time_s: t, ..Default::default() });
    }
    let s = seconds(&poses, 0.5, 4.0);
    let got: Vec<(f64, i64)> = s.iter().map(|s| (s.t, s.frame)).collect();
    // ties go to the later frame (<=)
    assert_eq!(got, vec![(1.0, 1), (2.0, 3), (3.0, 5)]);
    assert!(seconds(&HashMap::new(), 0.0, 3.0).is_empty());
}

#[test]
fn keys_and_labels() {
    let d = tempfile::tempdir().unwrap();
    let mut t = tool(steps(5), d.path());
    assert_eq!(t.idx, 0);
    assert!(t.on_key('d' as i32));
    assert_eq!(t.idx, 1);
    assert!(t.on_key(63234)); // macOS left
    assert!(t.on_key(2424832)); // Windows left, clamped
    assert_eq!(t.idx, 0);
    t.on_key('.' as i32);
    t.on_key('.' as i32);
    assert_eq!(t.offset, 2);
    for _ in 0..20 {
        t.on_key(',' as i32);
    }
    assert_eq!(t.offset, -SPAN_BEFORE);
    for _ in 0..100 {
        t.on_key('.' as i32);
    }
    assert_eq!(t.offset, SPAN_AFTER - 1);
    t.on_key('p' as i32);
    assert_eq!((t.idx, t.offset), (1, 0));
    assert_eq!(t.message, "10 s: pause");
    t.on_key('?' as i32);
    assert_eq!(t.message, "11 s: unklar");
    // click beside every player: free ball at the click (frame incl. view offset)
    t.on_key('.' as i32);
    t.on_mouse(annotate::EVENT_MOUSE_MOVE, 50, 60);
    assert_eq!(t.idx, 2);
    t.on_mouse(annotate::EVENT_LBUTTON_DOWN, 50, 60);
    assert_eq!(t.message, "12 s: frei");
    let l = &t.gt.labels[&12];
    assert_eq!((l.frame, l.u, l.v, l.track, l.state.as_str()), (151, 50.0, 60.0, 0, "frei"));
    // clicks in the side bar are ignored
    t.on_mouse(annotate::EVENT_LBUTTON_DOWN, 200, 60);
    assert_eq!(t.idx, 3);
    // n jumps to the first open second
    t.move_by(-3);
    t.on_key('n' as i32);
    assert_eq!(t.idx, 3);
    t.on_key(' ' as i32);
    assert!(t.play);
    t.on_key('z' as i32);
    assert!(t.zoom);
    assert!(!t.on_key('q' as i32));
    assert!(!t.on_key(27));
    // the file is written at once; a new tool starts at the first open second
    let t2 = tool(steps(5), d.path());
    assert_eq!(t2.idx, 3);
    assert_eq!(
        std::fs::read_to_string(d.path().join(GT_FILE)).unwrap(),
        "time_s,frame,state,track,u,v\n10.000,100,pause,0,0.0,0.0\n11.000,125,unklar,0,0.0,0.0\n12.000,151,frei,0,50.0,60.0\n"
    );
}

#[test]
fn zoom_origin_and_mouse() {
    let d = tempfile::tempdir().unwrap();
    let mut t = tool(steps(2), d.path());
    assert_eq!(t.zoom_origin(), pt(50, 100)); // centre without mouse
    t.on_mouse(annotate::EVENT_MOUSE_MOVE, 190, 5);
    assert_eq!(t.zoom_origin(), pt(100, 0));
    t.zoom = true;
    t.on_mouse(annotate::EVENT_MOUSE_MOVE, 20, 40);
    assert_eq!(t.mouse, pt(110, 20));
}

#[test]
fn all_labelled_stays_on_last() {
    let d = tempfile::tempdir().unwrap();
    let mut t = tool(steps(2), d.path());
    t.on_key('p' as i32);
    t.on_key('p' as i32);
    assert_eq!(t.idx, 1);
    t.on_key('n' as i32);
    assert_eq!(t.idx, 1);
}
