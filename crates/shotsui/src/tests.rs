use super::*;

/// Fake frames: frame i at time i / fps, grey images.
pub(crate) struct FakeFrames {
    pub fps: f64,
    pub n: i64,
    pub img: MatU8,
}

impl Frames for FakeFrames {
    fn frame_count(&self) -> i64 {
        self.n
    }
    fn get(&mut self, frame: i64) -> Result<(f64, &MatU8)> {
        let f = frame.min(self.n - 1).max(0);
        Ok((f as f64 / self.fps, &self.img))
    }
    fn frame_at_time(&mut self, t: f64, fps: f64) -> i64 {
        ((t * fps).round() as i64).min(self.n - 1).max(0)
    }
}

fn goal(seq: i64, game_second: i64, kind: &str) -> Event {
    Event {
        seq,
        game_second,
        kind: kind.into(),
        side: "heim".into(),
        number: Some(7),
        name: "Jürgen Müller".into(),
        team: "Heim".into(),
        score_home: Some(seq),
        score_guest: Some(0),
        ..Default::default()
    }
}

fn tool(dir: &std::path::Path) -> Tool {
    let run = Run {
        dir: dir.to_path_buf(),
        video: hb_rundir::VideoInfo { width: 200, height: 400, fps: 25.0, ..Default::default() },
        end_s: Some(300.0),
        ..Default::default()
    };
    let m = Match {
        events: vec![goal(1, 20, "tor"), goal(2, 60, "7m_tor"), goal(3, 400, "tor")],
        ..Default::default()
    };
    let store = hb_shots::load(dir.join("shots.json")).unwrap();
    let frames = FakeFrames { fps: 25.0, n: 25 * 400, img: MatU8::filled(400, 200, 3, [90.0, 90.0, 90.0, 0.0]) };
    Tool::with_data(run, m, CourtGeometry::default(), store, Box::new(frames)).unwrap()
}

#[test]
fn navigation_and_modes() {
    let d = tempfile::tempdir().unwrap();
    let mut t = tool(d.path());
    // goal 3 (400 s) lies outside the run
    assert_eq!(t.goals.len(), 2);
    // window of goal 1: kick-off anchor, lag 5 s, tolerance 1 s -> earliest 14 s
    assert_eq!((t.idx, t.frame), (0, 14 * 25));
    t.on_key(63235); // macOS right
    t.on_key('D' as i32);
    t.on_key('l' as i32);
    assert_eq!(t.frame, 14 * 25 + 1 + 10 + 25);
    t.on_key('j' as i32);
    t.on_key(',' as i32);
    t.on_key('a' as i32);
    assert_eq!(t.frame, 14 * 25);
    t.on_key('p' as i32); // wraps to the last goal
    assert_eq!(t.idx, 1);
    t.on_key('n' as i32);
    assert_eq!(t.idx, 0);
    // q in a mode does not quit, Esc leaves the mode
    t.on_key('w' as i32);
    assert!(t.on_key('q' as i32));
    assert!(t.on_key(27));
    assert_eq!((t.mode.as_str(), t.message.as_str()), ("", "abgebrochen"));
    assert!(!t.on_key(27));
    assert!(!t.on_key('q' as i32));
}

#[test]
fn skip_reopen_and_anchor_typing() {
    let d = tempfile::tempdir().unwrap();
    let mut t = tool(d.path());
    t.on_key('x' as i32);
    t.on_key('9' as i32); // ignored
    assert_eq!(t.mode, "x");
    t.on_key('2' as i32);
    assert_eq!(t.message, "uebersprungen: Werfer verdeckt");
    assert_eq!(t.store.status(1), STATUS_SKIPPED);
    t.on_key('r' as i32);
    assert_eq!(t.store.status(1), STATUS_OPEN);
    // typing: digits, backspace, j is no confirm, Enter commits
    t.on_key('t' as i32);
    for k in ['0', '1', '5', '9'] {
        t.on_key(k as i32);
    }
    t.on_key(127);
    t.on_key('5' as i32);
    t.on_key('j' as i32);
    assert_eq!(t.typed, "0155");
    t.frame = 120 * 25;
    t.on_key(13);
    assert_eq!(t.message, "Anker 01:55 bei 120.0 s");
    assert_eq!(t.store.anchors.len(), 1);
    assert_eq!(t.mode, "");
    // invalid game time warns
    t.on_key('t' as i32);
    t.on_key('1' as i32);
    t.on_key(10);
    assert_eq!(t.message, "Spielzeit nicht lesbar: '1'");
    // delete removes the anchor near the current frame
    t.frame = 121 * 25;
    t.on_key(8);
    assert_eq!(t.message, "Anker geloescht");
    t.on_key(8);
    assert_eq!(t.message, "kein Anker in der Naehe");
}

#[test]
fn clicks_without_alignment_warn() {
    let d = tempfile::tempdir().unwrap();
    let mut t = tool(d.path());
    t.on_key('w' as i32);
    t.on_mouse(annotate::EVENT_LBUTTON_DOWN, 250, 10); // in the side bar: ignored
    assert_eq!(t.mode, "w");
    t.on_mouse(annotate::EVENT_LBUTTON_DOWN, 50, 10);
    assert_eq!(t.mode, "");
    assert!(t.message.starts_with("Frame 350 hat keine Ausrichtung (Status unbekannt)"), "{}", t.message);
    assert!(!t.alert.is_empty());
    let img = t.render().unwrap();
    assert_eq!((img.cols(), img.rows()), (200 + SIDEBAR_W, 400));
}
