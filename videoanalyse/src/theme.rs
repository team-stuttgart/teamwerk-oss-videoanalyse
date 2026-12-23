//! Look of teamwerk-oss/matchday: colour tokens, embedded Barlow fonts, skewed chips.

use egui::{Color32, FontData, FontDefinitions, FontFamily, FontId, Painter, Pos2, Rect, Shape, Stroke, pos2};
use std::sync::Arc;

pub const INK: Color32 = Color32::from_rgb(0x0f, 0x17, 0x2a);
pub const ACCENT: Color32 = Color32::from_rgb(0x2d, 0xd4, 0xbf);
pub const PAPER: Color32 = Color32::from_rgb(0xf6, 0xf7, 0xf9);
pub const LINE: Color32 = Color32::from_rgb(0xe2, 0xe8, 0xf0);
pub const MUTED: Color32 = Color32::from_rgb(0x64, 0x74, 0x8b);
pub const WHITE: Color32 = Color32::WHITE;
pub const REVIEW: Color32 = Color32::from_rgb(0xef, 0x44, 0x44);

/// Colour of a scene kind (timeline marks, list stripe).
pub fn kind_color(kind: &str) -> Color32 {
    match kind {
        "angriff" => Color32::from_rgb(0x94, 0xa3, 0xb8),
        "tor" => ACCENT,
        "7m" => Color32::from_rgb(0x14, 0xb8, 0xa6),
        "strafe" => Color32::from_rgb(0xf9, 0x73, 0x16),
        "ueberzahl" => Color32::from_rgb(0xfd, 0xba, 0x74),
        "auszeit" => Color32::from_rgb(0x81, 0x8c, 0xf8),
        "kreuzen" => Color32::from_rgb(0xec, 0x48, 0x99),
        "eins_gegen_eins" => Color32::from_rgb(0xa8, 0x55, 0xf7),
        "rueckzug" => Color32::from_rgb(0x38, 0xbd, 0xf8),
        _ => MUTED,
    }
}

/// Default team colours (home yellow, guest dark) when a game has no jersey colours.
pub const HOME: Color32 = Color32::from_rgb(0xfa, 0xcc, 0x15);
pub const GUEST: Color32 = Color32::from_rgb(0x33, 0x41, 0x55);

/// Jersey colours of the open game (possession band, rings, number chips).
static KITS: std::sync::RwLock<(Color32, Color32)> = std::sync::RwLock::new((HOME, GUEST));

/// Sets the team colours of the open game; missing ones, or two colours that cannot be told
/// apart, keep the defaults.
pub fn set_kits(home: Option<Color32>, guest: Option<Color32>) {
    let (h, g) = match (home, guest) {
        (Some(h), Some(g)) if distinct(h, g) => (h, g),
        (Some(h), None) if distinct(h, GUEST) => (h, GUEST),
        (None, Some(g)) if distinct(HOME, g) => (HOME, g),
        _ => (HOME, GUEST),
    };
    if let Ok(mut k) = KITS.write() {
        *k = (h, g);
    }
}

pub fn home() -> Color32 {
    KITS.read().map_or(HOME, |k| k.0)
}

pub fn guest() -> Color32 {
    KITS.read().map_or(GUEST, |k| k.1)
}

/// Text colour on a fill: ink on light colours, white on dark ones.
pub fn on(fill: Color32) -> Color32 {
    let l = 0.299 * fill.r() as f32 + 0.587 * fill.g() as f32 + 0.114 * fill.b() as f32;
    if l > 140.0 { INK } else { WHITE }
}

fn distinct(a: Color32, b: Color32) -> bool {
    let d = |x: u8, y: u8| (x as f32 - y as f32).powi(2);
    (d(a.r(), b.r()) + d(a.g(), b.g()) + d(a.b(), b.b())).sqrt() > 60.0
}
pub const PAUSE: Color32 = Color32::from_rgb(0xcb, 0xd5, 0xe1);

/// tan(8°): the matchday skew.
pub const SKEW: f32 = 0.140_540_83;

const BARLOW: &[u8] = include_bytes!("../assets/fonts/Barlow-SemiBold.ttf");
const CONDENSED: &[u8] = include_bytes!("../assets/fonts/BarlowCondensed-ExtraBoldItalic.ttf");

/// Font family for titles, chips and times.
pub fn condensed() -> FontFamily {
    FontFamily::Name("condensed".into())
}

pub fn display(size: f32) -> FontId {
    FontId::new(size, condensed())
}

/// Installs the fonts and the light visuals.
pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    fonts
        .font_data
        .insert("barlow".into(), Arc::new(FontData::from_static(BARLOW)));
    fonts
        .font_data
        .insert("condensed".into(), Arc::new(FontData::from_static(CONDENSED)));
    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, "barlow".into());
    fonts
        .families
        .insert(condensed(), vec!["condensed".into(), "barlow".into()]);
    // the symbol fonts (⬆ ⬇ ✔ ▶ …) as the last resort of the display font too
    let symbols: Vec<String> = fonts.families[&FontFamily::Proportional]
        .iter()
        .filter(|f| *f != "barlow")
        .cloned()
        .collect();
    fonts.families.get_mut(&condensed()).unwrap().extend(symbols);
    ctx.set_fonts(fonts);
    ctx.set_visuals(egui::Visuals::light());
    ctx.global_style_mut(|s| {
        s.visuals.panel_fill = WHITE;
        s.visuals.window_fill = WHITE;
        s.visuals.selection.bg_fill = ACCENT;
        s.visuals.selection.stroke = Stroke::new(1.0, INK);
        s.spacing.item_spacing = egui::vec2(8.0, 6.0);
    });
}

/// A parallelogram skewed by −8° over `r` (top edge shifted right).
pub fn skewed(r: Rect, fill: Color32) -> Shape {
    let d = r.height() * SKEW * 0.5;
    let pts: Vec<Pos2> = vec![
        pos2(r.left() + d, r.top()),
        pos2(r.right() + d, r.top()),
        pos2(r.right() - d, r.bottom()),
        pos2(r.left() - d, r.bottom()),
    ];
    Shape::convex_polygon(pts, fill, Stroke::NONE)
}

/// Skewed chip with straight text; returns its rect.
pub fn chip(p: &Painter, left_center: Pos2, text: &str, font: FontId, fill: Color32, fg: Color32) -> Rect {
    let g = p.layout_no_wrap(text.to_owned(), font, fg);
    let pad = egui::vec2(9.0, 3.0);
    let r = Rect::from_min_size(
        pos2(left_center.x, left_center.y - g.size().y / 2.0 - pad.y),
        g.size() + 2.0 * pad,
    );
    p.add(skewed(r, fill));
    p.galley(r.min + pad, g, fg);
    r
}

/// One line of text cut to `max_w` with "…" (nothing overlaps the next column).
pub fn elided(p: &Painter, text: &str, font: FontId, color: Color32, max_w: f32) -> Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping {
        max_width: max_w.max(8.0),
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    p.layout_job(job)
}

#[cfg(test)]
mod tests {
    /// Every character in a string literal of the viewer has a glyph in the installed fonts;
    /// a missing one shows as a question mark (egui 0.37 has no system font fallback).
    #[test]
    fn all_ui_characters_have_glyphs() {
        let ctx = egui::Context::default();
        super::install(&ctx);
        let mut out = ctx.run_ui(egui::RawInput::default(), |_| {});
        out.textures_delta.clear();
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut missing = Vec::new();
        for e in std::fs::read_dir(&src).unwrap() {
            let path = e.unwrap().path();
            if path.extension().is_none_or(|x| x != "rs") {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            for (n, line) in text.lines().enumerate() {
                if line.trim_start().starts_with("//") {
                    continue;
                }
                for c in literal_chars(&line.replace("'\\''", "").replace("'\"'", "")) {
                    for font in [egui::FontId::proportional(14.0), super::display(14.0)] {
                        if !c.is_ascii() && !ctx.fonts_mut(|f| f.has_glyph(&font, c)) {
                            missing.push(format!(
                                "{}:{} {c} U+{:04X} ({:?})",
                                path.file_name().unwrap().to_string_lossy(),
                                n + 1,
                                c as u32,
                                font.family
                            ));
                        }
                    }
                }
            }
        }
        assert!(missing.is_empty(), "Zeichen ohne Schrift:\n{}", missing.join("\n"));
    }

    /// The characters inside "…" of a line of code (escapes skipped).
    fn literal_chars(line: &str) -> Vec<char> {
        let mut out = Vec::new();
        let (mut inside, mut esc) = (false, false);
        for c in line.chars() {
            match (inside, esc, c) {
                (true, true, _) => esc = false,
                (true, false, '\\') => esc = true,
                (_, false, '"') => inside = !inside,
                (true, false, c) => out.push(c),
                _ => {}
            }
        }
        out
    }
}
