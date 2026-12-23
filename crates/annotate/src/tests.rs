use super::*;
use hb_kfdata::Keyframe;

fn annotator(dir: &std::path::Path, items: Vec<Annotation>) -> Annotator {
    let kfs = Set {
        keyframes: (0..3).map(|i| Keyframe { index: i, frame: 100 * i, file: String::new(), ..Default::default() }).collect(),
        rotations: vec![hb_la::IDENTITY; 3],
        ..Default::default()
    };
    let images = (0..3).map(|_| MatU8::filled(800, 400, 3, [10.0, 20.0, 30.0, 0.0])).collect();
    let store = Store { path: dir.join("annotations.json"), items };
    Annotator::with_data(kfs, images, store, None)
}

fn ann(name: &str, frame: i64, u: f64, v: f64, proposed: bool) -> Annotation {
    Annotation { name: name.to_string(), frame, u, v, proposed, ..Default::default() }
}

#[test]
fn key_sets() {
    let d = tempfile::tempdir().unwrap();
    let mut a = annotator(d.path(), vec![]);
    assert!(a.on_key(63234)); // macOS left wraps
    assert_eq!(a.k, 2);
    assert!(a.on_key(2555904) && a.on_key('d' as i32));
    assert_eq!(a.k, 1);
    a.on_key('p' as i32);
    assert_eq!(a.cat, CATALOG.len() - 1);
    a.on_key('n' as i32);
    assert_eq!(a.cat, 0);
    a.on_key('v' as i32);
    assert!(!a.show_sugg);
    assert!(!a.on_key('q' as i32) && !a.on_key(27));
}

#[test]
fn set_drag_delete() {
    let d = tempfile::tempdir().unwrap();
    let mut a = annotator(d.path(), vec![]);
    let name0 = CATALOG[0].name.clone();
    a.on_mouse(EVENT_LBUTTON_DOWN, 50, 60);
    assert_eq!(a.message, format!("gesetzt: {name0}"));
    assert_eq!((a.store.items[0].frame, a.store.items[0].u), (0, 50.0));
    assert!(d.path().join("annotations.json").exists());
    // drag: click near the point, move, release
    a.on_mouse(EVENT_LBUTTON_DOWN, 53, 62);
    assert_eq!(a.drag, Some(0));
    a.on_mouse(EVENT_MOUSE_MOVE, 70, 80);
    a.on_mouse(EVENT_LBUTTON_UP, 72, 81);
    assert_eq!((a.store.items[0].u, a.store.items[0].v, a.drag), (72.0, 81.0, None));
    assert_eq!(a.message, format!("verschoben: {name0}"));
    // k toggles control of the point under the mouse
    a.on_key('k' as i32);
    assert!(a.store.items[0].control);
    assert_eq!(a.message, format!("{name0}: Kontrollpunkt"));
    // sidebar list click selects a catalogue point
    a.render();
    let row = a.list_rows.iter().find(|r| r.ci == 3).map(|r| r.y).unwrap();
    a.on_mouse(EVENT_LBUTTON_DOWN, 450, row);
    assert_eq!(a.cat, 3);
    a.on_mouse(EVENT_MOUSE_MOVE, 72, 81);
    a.on_key(127);
    assert!(a.store.items.is_empty());
    assert_eq!(a.message, format!("geloescht: {name0}"));
    a.on_key('s' as i32);
    assert_eq!(a.message, "gespeichert");
}

#[test]
fn proposals() {
    let d = tempfile::tempdir().unwrap();
    let (n1, n5) = (CATALOG[1].name.clone(), CATALOG[5].name.clone());
    let items = vec![ann(&n5, 200, 10.0, 10.0, true), ann(&n1, 100, 20.0, 20.0, true), ann(&n1, 0, 5.0, 5.0, false)];
    let mut a = annotator(d.path(), items);
    // starts at the first proposal in keyframe order
    assert_eq!((a.focus, a.k, a.cat), (Some(1), 1, 1));
    assert_eq!(a.message, "3 Zuordnungen geladen");
    a.on_key(' ' as i32);
    assert_eq!((a.focus, a.k, a.cat), (Some(0), 2, 5));
    a.on_key(' ' as i32); // wraps
    assert_eq!(a.focus, Some(1));
    a.on_key(13);
    assert!(!a.store.items[1].proposed);
    assert_eq!((a.focus, a.k), (Some(0), 2));
    a.on_key(8); // delete the focused proposal
    assert_eq!(a.store.items.len(), 2);
    assert_eq!((a.focus, a.message.as_str()), (None, "keine offenen Vorschlaege"));
}

#[test]
fn magnifier_placement() {
    let mut img = MatU8::filled(300, 400, 3, [0.0; 4]);
    let src = MatU8::filled(300, 400, 3, [255.0, 255.0, 255.0, 0.0]);
    magnifier(&mut img, &src, -1, 5, COLOR_CURRENT, "x", false); // outside: nothing
    assert!(img.data().iter().all(|&v| v == 0));
    magnifier(&mut img, &src, 10, 10, COLOR_CURRENT, "", false);
    // zoom at (35, 35), 164 px; the padded border is black
    assert_eq!(img.data()[(40 * 400 + 120) * 3], 0);
    assert_eq!(img.data()[(120 * 400 + 120) * 3], 255);
}
