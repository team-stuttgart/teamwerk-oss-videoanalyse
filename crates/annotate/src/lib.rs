//! `hb annotate`: assign court points to pixels in the keyframes (window). Port of
//! internal/annotate.
//!
//! All texts in the window are ASCII (OpenCV's Hershey fonts have no umlauts).

use std::collections::HashMap;

use anyhow::Result;
use hb_annotations::{Annotation, FIND_NEAR_RADIUS, Store};
use hb_court::{CATALOG, CATALOG_BY_NAME, CATALOG_INDEX};
use hb_cv::MatU8;
use hb_geometry::Calibration;
use hb_gocompat::format_g;
use hb_kfdata::Set;
use hb_la::{M3, Mat3};
use hb_rundir::Run;
use hb_usererr::user_err;
use hb_vision::{self as vision, Color, bgr};

/// KeyHelp is the single source for the key bindings: shown in the side bar and
/// documented in docs/development/cli.md.
pub const KEY_HELP: [[&str; 2]; 12] = [
    ["Pfeil links/rechts, a/d", "Schluesselbild wechseln"],
    ["n / p", "naechster / vorheriger Katalogpunkt"],
    ["Klick in die Liste", "Katalogpunkt waehlen"],
    ["Linksklick ins Bild", "Katalogpunkt setzen"],
    ["Ziehen", "Punkt verschieben"],
    ["Entf / Backspace", "Punkt loeschen"],
    ["Leertaste", "naechster Vorschlag"],
    ["Enter / j", "Vorschlag bestaetigen"],
    ["k", "Kontrollpunkt an/aus"],
    ["v", "Vorschlaege an/aus"],
    ["s", "speichern (auch automatisch)"],
    ["q / Esc", "beenden"],
];

/// Key codes as returned by waitKeyEx on the different HighGUI backends (hb_vision::gui
/// returns the macOS or Windows code of these).
pub const KEYS_PREV: [i32; 5] = [81, 2424832, 63234, 65361, 'a' as i32];
pub const KEYS_NEXT: [i32; 5] = [83, 2555904, 63235, 65363, 'd' as i32];
pub const KEYS_DELETE: [i32; 5] = [8, 127, 3014656, 63272, 65535];
pub const KEYS_CONFIRM: [i32; 3] = [13, 10, 'j' as i32];

/// Mouse events of cv::setMouseCallback.
pub const EVENT_MOUSE_MOVE: i32 = vision::gui::EVENT_MOUSE_MOVE;
pub const EVENT_LBUTTON_DOWN: i32 = vision::gui::EVENT_LBUTTON_DOWN;
pub const EVENT_LBUTTON_UP: i32 = vision::gui::EVENT_LBUTTON_UP;

const SIDEBAR_W: i32 = 400;
const LINE_H: i32 = 17;
const WINDOW: &str = "hb annotate";

const COLOR_POINT: Color = [60, 220, 60, 0];
const COLOR_CONTROL: Color = [255, 160, 40, 0];
const COLOR_OUTLIER: Color = [40, 40, 255, 0];
const COLOR_SUGGEST: Color = [200, 200, 200, 0];
const COLOR_CURRENT: Color = [0, 230, 255, 0];
const COLOR_PROPOSED: Color = [255, 60, 255, 0];
const COLOR_TEXT: Color = [235, 235, 235, 0];
const COLOR_WHITE: Color = [255, 255, 255, 0];

fn text(img: &mut MatU8, s: &str, x: f64, y: f64, c: Color, scale: f64) {
    vision::text_outlined(img, s, x as i32, y as i32, c, scale, 1);
}

/// Plain writes sidebar text without outline (also used by the shots window).
pub fn plain(img: &mut MatU8, s: &str, x: i32, y: i32, c: Color, scale: f64) {
    vision::text(img, s, x, y, c, scale, 1);
}

fn round(v: f64) -> i32 {
    v.round() as i32
}

/// Magnifier draws a 4x zoom of src around (x, y) into img with a crosshair. With a label
/// (annotate) it gets a frame and the label below; without (shots) it is a bare zoom.
/// If away is set (proposal magnifier) it is placed above/left of the point.
pub fn magnifier(img: &mut MatU8, src: &MatU8, x: i32, y: i32, c: Color, label: &str, away: bool) {
    let (w, h) = (img.cols() as i32, img.rows() as i32);
    if x < 0 || x >= w || y < 0 || y >= h {
        return;
    }
    const R: i32 = 20;
    const Z: f64 = 4.0;
    let r = R as usize;
    let padded = hb_cv::copy_make_border_constant(src, r, r, r, r, [0.0; 4]);
    let crop = padded.roi(x as usize, y as usize, 2 * r + 1, 2 * r + 1);
    let mut mag = hb_cv::resize_scale(&crop, Z, Z, hb_cv::Interp::Nearest);
    let s = mag.rows() as i32;
    vision::line(&mut mag, (s / 2, 0), (s / 2, s), c, 1);
    vision::line(&mut mag, (0, s / 2), (s, s / 2), c, 1);
    let (mut ox, mut oy) = (x + 25, y + 25);
    if x + 25 + s >= w {
        ox = x - 25 - s;
    }
    if y + 25 + s >= h {
        oy = y - 25 - s;
    }
    if away {
        (ox, oy) = (x - 25 - s, y - 25 - s);
        if ox < 0 {
            ox = x + 25;
        }
        if oy < 0 {
            oy = y + 25;
        }
    }
    if !label.is_empty() {
        (ox, oy) = (0.max(ox.min(w - s)), 0.max(oy.min(h - s - 18)));
    } else {
        (ox, oy) = (0.max(ox), 0.max(oy));
    }
    vision::copy_into(img, &mag, ox, oy);
    if !label.is_empty() {
        vision::rectangle(img, (ox, oy), (ox + s - 1, oy + s - 1), c, 1);
        text(img, label, ox as f64, (oy + s + 14) as f64, c, 0.4);
    }
}

struct ListRow {
    y: i32,
    ci: usize,
}

/// Sort key of a proposal: keyframe index, catalogue index (-1 = unknown).
type PropKey = (i64, i64);

/// Annotator is the state of the annotate window.
pub struct Annotator {
    kfs: Set,
    images: Vec<MatU8>,
    pub store: Store,
    calib: Option<Calibration>,
    k: usize,
    cat: usize,
    mouse: (i32, i32),
    /// index being dragged
    drag: Option<usize>,
    show_sugg: bool,
    message: String,
    w: i32,
    h: i32,
    list_rows: Vec<ListRow>,
    frame_to_k: HashMap<i64, usize>,
    /// proposal under review
    focus: Option<usize>,
    last_error: Option<String>,
}

impl Annotator {
    /// New loads keyframes, annotations and (if present) the calibration of a run.
    pub fn new(run: &Run) -> Result<Annotator> {
        let kfs = hb_kfdata::load(run)?;
        if kfs.keyframes.is_empty() {
            return Err(user_err!("Keine Schlüsselbilder in {}", run.keyframes_json().display()));
        }
        let mut images = Vec::new();
        for k in &kfs.keyframes {
            let p = hb_gocompat::join_path(&run.dir.to_string_lossy(), &k.file);
            match hb_cv::imread(&p, hb_cv::ReadMode::Color) {
                Ok(img) if img.rows() > 0 && img.cols() > 0 => images.push(img),
                _ => return Err(user_err!("Schlüsselbild fehlt: {}", p)),
            }
        }
        let store = hb_annotations::load(run.annotations_json())?;
        let calib = if hb_rundir::exists(&run.calibration_json()) {
            Some(hb_geometry::read_calibration(&run.calibration_json())?)
        } else {
            None
        };
        Ok(Annotator::with_data(kfs, images, store, calib))
    }

    /// The part of New after loading.
    pub fn with_data(kfs: Set, images: Vec<MatU8>, store: Store, calib: Option<Calibration>) -> Annotator {
        let frame_to_k = kfs.keyframes.iter().enumerate().map(|(i, k)| (k.frame, i)).collect();
        let (h, w) = (images[0].rows() as i32, images[0].cols() as i32);
        let mut a = Annotator {
            kfs,
            images,
            store,
            calib,
            k: 0,
            cat: 0,
            mouse: (-1, -1),
            drag: None,
            show_sugg: true,
            message: String::new(),
            w,
            h,
            list_rows: Vec::new(),
            frame_to_k,
            focus: None,
            last_error: None,
        };
        let n = a.store.items.len();
        if n > 0 {
            a.message = format!("{n} Zuordnungen geladen");
        }
        if a.store.items.iter().any(|it| it.proposed) {
            a.next_proposal();
        }
        a
    }

    fn frame(&self) -> i64 {
        self.kfs.keyframes[self.k].frame
    }

    fn save(&mut self, r: Result<()>) {
        if let Err(e) = r {
            self.message = format!("Fehler beim Speichern: {e:#}");
            self.last_error = Some(format!("{e:#}"));
        }
    }

    // -- calibration helpers ------------------------------------------------------

    fn rotation(&self) -> Option<Mat3> {
        let calib = self.calib.as_ref()?;
        if let Some(r) = calib.keyframe_rotations.get(&self.frame()) {
            return Some(*r);
        }
        // keyframes changed after solve: use the panorama rotation
        Some(self.kfs.rotations[self.k].mul(&calib.pano_to_court))
    }

    fn outlier_limit(&self) -> f64 {
        match &self.calib {
            None => f64::INFINITY,
            Some(c) => 5f64.max(3.0 * c.median_residual_px),
        }
    }

    fn residual(&self, it: &Annotation) -> Option<f64> {
        let r = self.rotation()?;
        let calib = self.calib.as_ref()?;
        let xyz = CATALOG_BY_NAME.get(&it.name).map(|p| p.xyz).unwrap_or_default();
        let (uv, ok) = hb_camera::project(&calib.intr, calib.c, &r, xyz);
        if !ok {
            return None;
        }
        Some((uv[0] - it.u).hypot(uv[1] - it.v))
    }

    // -- drawing ---------------------------------------------------------------------

    /// Render draws the keyframe with all markings plus the side bar.
    pub fn render(&mut self) -> MatU8 {
        let mut img = self.images[self.k].clone();
        if let (Some(r), true) = (self.rotation(), self.show_sugg) {
            let calib = self.calib.as_ref().unwrap();
            for p in CATALOG.iter() {
                let (uv, valid) = hb_camera::project(&calib.intr, calib.c, &r, p.xyz);
                let (u, v) = (uv[0], uv[1]);
                if valid && u > -50.0 && u < (self.w + 50) as f64 && v > -50.0 && v < (self.h + 50) as f64 {
                    vision::circle_aa(&mut img, (round(u), round(v)), 5, COLOR_SUGGEST, 1);
                    text(&mut img, &p.name, u + 7.0, v - 6.0, COLOR_SUGGEST, 0.35);
                }
            }
        }
        let limit = self.outlier_limit();
        for i in self.store.for_frame(self.frame()) {
            let it = &self.store.items[i];
            let res = self.residual(it);
            let mut c = COLOR_POINT;
            if it.control {
                c = COLOR_CONTROL;
            }
            if res.is_some_and(|r| r > limit) && !it.control {
                c = COLOR_OUTLIER;
            }
            let center = (round(it.u), round(it.v));
            if it.proposed {
                c = COLOR_PROPOSED;
                if Some(i) == self.focus {
                    vision::circle_aa(&mut img, center, 14, COLOR_PROPOSED, 2);
                }
            }
            if it.control {
                vision::rectangle_aa(&mut img, (center.0 - 5, center.1 - 5), (center.0 + 5, center.1 + 5), c, 1);
            } else {
                vision::circle_aa(&mut img, center, 6, c, 1);
            }
            vision::draw_marker(&mut img, center, c, vision::MARKER_CROSS, 6, 1);
            let mut label = format!("{} ?", it.name);
            if !it.proposed {
                label = it.name.clone();
                if let Some(r) = res {
                    label += &format!(" {r:.1}px");
                }
                if it.control {
                    label += " [K]";
                }
            }
            text(&mut img, &label, it.u + 8.0, it.v + 14.0, c, 0.4);
        }
        if let Some(f) = self.focus_here() {
            let it = &self.store.items[f];
            let label = format!("{} ?  (Enter = ok)", it.name);
            magnifier(&mut img, &self.images[self.k], round(it.u), round(it.v), COLOR_PROPOSED, &label, true);
        }
        let name = CATALOG[self.cat].name.clone();
        magnifier(&mut img, &self.images[self.k], self.mouse.0, self.mouse.1, COLOR_CURRENT, &name, false);
        let bar = self.sidebar();
        hb_cv::hconcat(&img, &bar)
    }

    fn sidebar(&mut self) -> MatU8 {
        let mut bar = MatU8::filled(self.h as usize, SIDEBAR_W as usize, 3, [40.0, 40.0, 40.0, 0.0]);
        let kf = &self.kfs.keyframes[self.k];
        let mut y = 20;
        plain(
            &mut bar,
            &format!("Schluesselbild {}/{}  Frame {}  t={:.1}s", self.k + 1, self.images.len(), kf.frame, kf.time_s),
            10,
            y,
            COLOR_TEXT,
            0.42,
        );
        y += LINE_H;
        let cur = &CATALOG[self.cat];
        plain(&mut bar, &format!("Punkt: {}", cur.name), 10, y, COLOR_CURRENT, 0.42);
        y += LINE_H;
        plain(
            &mut bar,
            &format!("  {}  ({}, {}, {})", cur.label, format_g(cur.xyz[0]), format_g(cur.xyz[1]), format_g(cur.xyz[2])),
            10,
            y,
            COLOR_CURRENT,
            0.38,
        );
        y += 8;
        let mut here: HashMap<&str, bool> = HashMap::new();
        for i in self.store.for_frame(self.frame()) {
            here.insert(&self.store.items[i].name, true);
        }
        let is_here = |n: &str| here.get(n).copied().unwrap_or(false);
        y = self.court_sketch(&mut bar, y, &is_here) + LINE_H;
        let mut total: HashMap<&str, i64> = HashMap::new();
        for it in &self.store.items {
            *total.entry(&it.name).or_default() += 1;
        }
        let n_rows = (self.h - y - LINE_H * (KEY_HELP.len() as i32 + 4)) / LINE_H;
        let nc = CATALOG.len() as i32;
        let start = 0.max(self.cat as i32 - n_rows / 2).min(0.max(nc - n_rows));
        let mut rows = Vec::new();
        let mut ci = start;
        while ci < nc.min(start + n_rows) {
            let p = &CATALOG[ci as usize];
            let mark = if is_here(&p.name) { "*" } else { " " };
            let cnt = total.get(p.name.as_str()).map(|n| format!("({n})")).unwrap_or_default();
            let mut c = bgr(200, 200, 200);
            if ci as usize == self.cat {
                c = COLOR_CURRENT;
            } else if is_here(&p.name) {
                c = bgr(150, 230, 150);
            }
            plain(&mut bar, &format!("{} {} {}", mark, p.name, cnt), 10, y, c, 0.38);
            rows.push(ListRow { y, ci: ci as usize });
            y += LINE_H;
            ci += 1;
        }
        let mut y = self.h - LINE_H * (KEY_HELP.len() as i32 + 2);
        for kh in KEY_HELP {
            plain(&mut bar, &format!("{}: {}", kh[0], kh[1]), 10, y, bgr(180, 180, 180), 0.36);
            y += LINE_H;
        }
        let conf = self.store.confirmed();
        let mut est_names: HashMap<&str, bool> = HashMap::new();
        let mut ctrl = 0;
        for it in &conf {
            if it.control {
                ctrl += 1;
            } else {
                est_names.insert(&it.name, true);
            }
        }
        let mut halves: HashMap<&str, i64> = HashMap::new();
        for name in est_names.keys() {
            let half = CATALOG_BY_NAME.get(*name).map(|p| p.half()).unwrap_or("mitte");
            *halves.entry(half).or_default() += 1;
        }
        let n_prop = self.store.items.len() - conf.len();
        let hv = |k: &str| halves.get(k).copied().unwrap_or(0);
        plain(
            &mut bar,
            &format!(
                "Schaetzpunkte {} (L {}, R {}), Kontrolle {}, offene Vorschlaege {}",
                est_names.len(),
                hv("links"),
                hv("rechts"),
                ctrl,
                n_prop
            ),
            10,
            self.h - 8,
            COLOR_WHITE,
            0.36,
        );
        plain(&mut bar, &hb_shotviz::ascii_name(&self.message), 10, self.h - 8 - LINE_H, COLOR_WHITE, 0.36);
        self.list_rows = rows;
        bar
    }

    /// courtSketch draws a top view of the court (camera at the bottom) with the selected
    /// point highlighted; returns the y coordinate below the sketch.
    fn court_sketch(&self, bar: &mut MatU8, top: i32, here: &dyn Fn(&str) -> bool) -> i32 {
        let s = (SIDEBAR_W - 40) as f64 / 40.0; // px per metre
        let (ox, oy) = (20.0 + 20.0 * s, top as f64 + 14.0 + 10.0 * s);
        let pt = |x: f64, y: f64| (round(ox + x * s), round(oy - y * s));
        let grey = bgr(130, 130, 130);
        for g in hb_court::lines() {
            let th = if g.name == "torrahmen" { 2 } else { 1 };
            let polys: Vec<Vec<(i32, i32)>> =
                g.lines.iter().map(|poly| poly.iter().map(|p| pt(p[0], p[1])).collect()).collect();
            vision::polylines_int(bar, &polys, false, grey, th);
        }
        for p in CATALOG.iter() {
            if here(&p.name) {
                vision::circle_aa(bar, pt(p.xyz[0], p.xyz[1]), 3, COLOR_POINT, -1);
            }
        }
        let cur = &CATALOG[self.cat];
        let c = pt(cur.xyz[0], cur.xyz[1]);
        vision::circle_aa(bar, c, 6, COLOR_CURRENT, 2);
        if cur.xyz[2] > 0.0 {
            plain(bar, "oben (2 m)", c.0 + 8, c.1 - 6, COLOR_CURRENT, 0.35);
        }
        let bottom = (oy + 10.0 * s) as i32;
        let lbl = bgr(170, 170, 170);
        plain(bar, "links", 20, top + 10, lbl, 0.35);
        plain(bar, "rechts", SIDEBAR_W - 62, top + 10, lbl, 0.35);
        plain(bar, "fern", SIDEBAR_W / 2 - 12, top + 10, lbl, 0.35);
        plain(bar, "nah - Kamera / Tribuene", SIDEBAR_W / 2 - 80, bottom + 14, lbl, 0.35);
        bottom + 14
    }

    // -- input -------------------------------------------------------------------------

    /// OnMouse handles a mouse event of the window.
    pub fn on_mouse(&mut self, event: i32, x: i32, y: i32) {
        self.mouse = (x, y);
        if x >= self.w {
            if event == EVENT_LBUTTON_DOWN {
                for r in &self.list_rows {
                    if r.y - LINE_H + 4 <= y && y <= r.y + 4 {
                        self.cat = r.ci;
                    }
                }
            }
            return;
        }
        let frame = self.frame();
        if event == EVENT_LBUTTON_DOWN {
            if let Some(i) = self.store.find_near(frame, x as f64, y as f64, FIND_NEAR_RADIUS) {
                self.drag = Some(i);
            } else {
                let name = CATALOG[self.cat].name.clone();
                let r = self.store.set(&name, frame, x as f64, y as f64).map(|_| ());
                self.message = format!("gesetzt: {name}");
                self.save(r);
            }
        } else if let (EVENT_MOUSE_MOVE, Some(d)) = (event, self.drag) {
            let r = self.store.move_to(d, x as f64, y as f64, false);
            self.save(r);
        } else if let (EVENT_LBUTTON_UP, Some(d)) = (event, self.drag) {
            let r = self.store.move_to(d, x as f64, y as f64, true);
            self.message = format!("verschoben: {}", self.store.items[d].name);
            self.save(r);
            self.drag = None;
        }
    }

    fn focus_here(&self) -> Option<usize> {
        let f = self.focus?;
        let it = self.store.items.get(f)?;
        (it.proposed && it.frame == self.frame()).then_some(f)
    }

    fn target(&self) -> Option<usize> {
        let frame = self.frame();
        self.store
            .find_near(frame, self.mouse.0 as f64, self.mouse.1 as f64, FIND_NEAR_RADIUS)
            .or_else(|| self.focus_here())
            .or_else(|| self.store.find(&CATALOG[self.cat].name, frame))
    }

    fn key_of(&self, it: &Annotation) -> PropKey {
        let k = self.frame_to_k.get(&it.frame).map_or(-1, |&k| k as i64);
        let ci = CATALOG_INDEX.get(&it.name).map_or(-1, |&c| c as i64);
        (k, ci)
    }

    /// nextProposal focuses the next open proposal (keyframe order, then catalogue order),
    /// switching keyframes.
    fn next_proposal(&mut self) {
        let mut props: Vec<(PropKey, usize)> = self
            .store
            .items
            .iter()
            .enumerate()
            .filter(|(_, it)| it.proposed)
            .map(|(i, it)| (self.key_of(it), i))
            .collect();
        if props.is_empty() {
            self.focus = None;
            self.message = "keine offenen Vorschlaege".to_string();
            return;
        }
        // keys plus unique index: a total order, so the result equals Go's sort.Slice
        props.sort();
        let after = |cur: PropKey| *props.iter().find(|p| cur < p.0).unwrap_or(&props[0]);
        let mut nxt = after((self.k as i64, self.cat as i64));
        if let (Some(f), Some(_)) = (self.focus, self.focus_here()) {
            nxt = after(self.key_of(&self.store.items[f]));
        }
        self.focus = Some(nxt.1);
        if nxt.0.0 >= 0 {
            self.k = nxt.0.0 as usize;
        }
        if nxt.0.1 >= 0 {
            self.cat = nxt.0.1 as usize;
        }
    }

    /// OnKey handles a key; returns false to quit.
    pub fn on_key(&mut self, key: i32) -> bool {
        let n = self.images.len();
        let nc = CATALOG.len();
        match key {
            _ if key == 'q' as i32 || key == 27 => return false,
            _ if KEYS_PREV.contains(&key) => self.k = (self.k + n - 1) % n,
            _ if KEYS_NEXT.contains(&key) => self.k = (self.k + 1) % n,
            _ if key == 'n' as i32 => self.cat = (self.cat + 1) % nc,
            _ if key == 'p' as i32 => self.cat = (self.cat + nc - 1) % nc,
            _ if KEYS_DELETE.contains(&key) => {
                if let Some(i) = self.target() {
                    let was_proposal = self.store.items[i].proposed;
                    self.message = format!("geloescht: {}", self.store.items[i].name);
                    let r = self.store.delete(i);
                    self.save(r);
                    self.focus = None;
                    if was_proposal {
                        self.next_proposal();
                    }
                }
            }
            _ if key == ' ' as i32 => self.next_proposal(),
            _ if KEYS_CONFIRM.contains(&key) => {
                if let Some(i) = self.target().filter(|&i| self.store.items[i].proposed) {
                    let r = self.store.confirm(i);
                    self.save(r);
                    self.message = format!("bestaetigt: {}", self.store.items[i].name);
                    self.next_proposal();
                }
            }
            _ if key == 'k' as i32 => {
                if let Some(i) = self.target() {
                    let r = self.store.toggle_control(i);
                    self.save(r);
                    let it = &self.store.items[i];
                    let kind = if it.control { "Kontrollpunkt" } else { "Schaetzpunkt" };
                    self.message = format!("{}: {}", it.name, kind);
                }
            }
            _ if key == 'v' as i32 => self.show_sugg = !self.show_sugg,
            _ if key == 's' as i32 => {
                let r = self.store.save();
                self.save(r);
                if self.last_error.is_none() {
                    self.message = "gespeichert".to_string();
                }
            }
            _ => {}
        }
        true
    }

    /// Loop shows the window until q/Esc or the window is closed.
    pub fn run_loop(&mut self) -> Result<()> {
        use vision::gui;
        let mut win = gui::Window::new(WINDOW, gui::WINDOW_NORMAL | gui::WINDOW_KEEP_RATIO | gui::WINDOW_GUI_NORMAL)?;
        win.resize_window((self.w + SIDEBAR_W) as i64, self.h as i64)?;
        loop {
            let img = self.render();
            win.imshow(&img)?;
            let key = win.wait_key_ex(30, &mut |e, x, y| self.on_mouse(e, x, y));
            if key != -1 && !self.on_key(key) {
                break;
            }
            if !win.is_visible() {
                break;
            }
        }
        self.store.save()
    }
}

/// Run is `hb annotate`.
pub fn run(run_dir: &str) -> Result<()> {
    let run = hb_rundir::load(run_dir)?;
    let mut a = Annotator::new(&run)?;
    println!("Zuordnungen: {}", run.annotations_json().display());
    a.run_loop()?;
    println!("{} Zuordnungen gespeichert in {}", a.store.items.len(), run.annotations_json().display());
    Ok(())
}

#[cfg(test)]
mod tests;
