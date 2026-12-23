use std::sync::OnceLock;

use ab_glyph::{Font as _, FontRef, PxScale, point};
use anyhow::{Result, anyhow};
use image::{ImageFormat, Rgba, RgbaImage};

use crate::gpos::Gpos;

/// Barlow Condensed ExtraBold Italic, SIL Open Font License 1.1 (fonts/OFL.txt).
static BARLOW_TTF: &[u8] = include_bytes!("../fonts/BarlowCondensed-ExtraBoldItalic.ttf");

// Colours of the design (teamwerk-oss, variant matchday). Non-premultiplied RGBA (Go NRGBA).
pub const INK: Rgba<u8> = Rgba([0x0f, 0x17, 0x2a, 0xff]);
pub const ACCENT: Rgba<u8> = Rgba([0x2d, 0xd4, 0xbf, 0xff]);
pub const WHITE: Rgba<u8> = Rgba([0xff, 0xff, 0xff, 0xff]);

/// Skew of the bars (the design's -8°).
fn skew() -> f64 {
    (8.0 * std::f64::consts::PI / 180.0).tan()
}

/// The parsed font: ttf-parser for the metrics Go's sfnt package reads (hmtx, OS/2, hhea,
/// GPOS), ab_glyph for the outlines.
struct FontData {
    face: ttf_parser::Face<'static>,
    outlines: FontRef<'static>,
    gpos: Option<Gpos<'static>>,
    units_per_em: i32,
    ascent: i32,
    cap_height: i32,
}

static FONT: OnceLock<std::result::Result<FontData, String>> = OnceLock::new();

fn font() -> Result<&'static FontData> {
    FONT.get_or_init(|| {
        let face = ttf_parser::Face::parse(BARLOW_TTF, 0).map_err(|e| e.to_string())?;
        let outlines = FontRef::try_from_slice(BARLOW_TTF).map_err(|e| e.to_string())?;
        let gpos = face.raw_face().table(ttf_parser::Tag::from_bytes(b"GPOS")).and_then(Gpos::parse);
        Ok(FontData {
            units_per_em: face.units_per_em() as i32,
            ascent: face.tables().hhea.ascender as i32,
            cap_height: face.capital_height().unwrap_or(0) as i32,
            face,
            outlines,
            gpos,
        })
    })
    .as_ref()
    .map_err(|e| anyhow!("{e}"))
}

/// sfnt's scale: x / unitsPerEm, rounded half away from zero (26.6 fixed point).
fn scale(mut x: i32, units_per_em: i32) -> i32 {
    if x >= 0 {
        x += units_per_em / 2;
    } else {
        x -= units_per_em / 2;
    }
    x / units_per_em
}

/// A font face at a size, like opentype.NewFace with DPI 72 and HintingFull. Values in
/// 26.6 fixed point.
pub(crate) struct Face {
    f: &'static FontData,
    ppem: i32,
}

/// Metrics of a face (26.6, quantized up to whole pixels as with HintingFull).
struct Metrics {
    ascent: i32,
    cap_height: i32,
}

fn face(size: f64) -> Result<Face> {
    let f = font()?;
    Ok(Face { f, ppem: (0.5 + size * 72.0 * 64.0 / 72.0) as i32 })
}

impl Face {
    fn metrics(&self) -> Metrics {
        let q = |x: i32| (x + 63) & !63;
        Metrics {
            ascent: q(scale(self.f.ascent * self.ppem, self.f.units_per_em)),
            cap_height: q(scale(self.f.cap_height * self.ppem, self.f.units_per_em)),
        }
    }

    fn glyph_index(&self, c: char) -> u16 {
        self.f.face.glyph_index(c).map(|g| g.0).unwrap_or(0)
    }

    /// Hinted advance of glyph x; None if x is out of range.
    fn advance_of(&self, x: u16) -> Option<i32> {
        if x >= self.f.face.number_of_glyphs() {
            return None;
        }
        let adv = self.f.face.glyph_hor_advance(ttf_parser::GlyphId(x))? as i32;
        let adv = scale(adv * self.ppem, self.f.units_per_em);
        Some((adv + 32) & !63)
    }

    /// GlyphAdvance(r): ok is false for glyph 0 (no glyph in the font).
    fn glyph_advance(&self, c: char) -> (i32, bool) {
        let x = self.glyph_index(c);
        match self.advance_of(x) {
            Some(a) => (a, x != 0),
            None => (0, false),
        }
    }

    /// Kern(r0, r1). Like Go's opentype.Face it scales the font units with ppem =
    /// unitsPerEm in 26.6, i.e. one font unit becomes 1/64 pixel before rounding.
    fn kern(&self, r0: char, r1: char) -> i32 {
        let (x0, x1) = (self.glyph_index(r0), self.glyph_index(r1));
        let Some(g) = &self.f.gpos else { return 0 };
        match g.kern(x0, x1) {
            Some(k) => {
                let upem = self.f.units_per_em;
                let k = scale(k as i32 * upem, upem);
                (k + 32) & !63
            }
            None => 0,
        }
    }

    /// font.MeasureString
    fn measure_string(&self, s: &str) -> i32 {
        let mut advance = 0;
        let mut prev: Option<char> = None;
        for c in s.chars() {
            if let Some(p) = prev {
                advance += self.kern(p, c);
            }
            let (a, ok) = self.glyph_advance(c);
            if !ok {
                continue;
            }
            advance += a;
            prev = Some(c);
        }
        advance
    }

    /// font.Drawer.DrawString with the dot (26.6) at (x, y); composites like draw.DrawMask
    /// with draw.Over onto an NRGBA image.
    fn draw_string(&self, img: &mut RgbaImage, s: &str, mut x: i32, y: i32, c: Rgba<u8>) {
        let mut prev: Option<char> = None;
        let height = self.f.outlines.height_unscaled();
        let upem = self.f.units_per_em as f32;
        let px = PxScale::from(self.ppem as f32 / 64.0 * height / upem);
        for ch in s.chars() {
            if let Some(p) = prev {
                x += self.kern(p, ch);
            }
            let gi = self.glyph_index(ch);
            let advance = self.advance_of(gi);
            if advance.is_some() {
                let g = ab_glyph::GlyphId(gi).with_scale_and_position(px, point(x as f32 / 64.0, y as f32 / 64.0));
                if let Some(og) = self.f.outlines.outline_glyph(g) {
                    let b = og.px_bounds();
                    let (x0, y0) = (b.min.x as i32, b.min.y as i32);
                    og.draw(|gx, gy, cov| {
                        let (px, py) = (x0 + gx as i32, y0 + gy as i32);
                        if px < 0 || py < 0 || px >= img.width() as i32 || py >= img.height() as i32 {
                            return;
                        }
                        let ma = (cov.clamp(0.0, 1.0) * 255.0).round() as u32 * 0x101;
                        draw_over(img.get_pixel_mut(px as u32, py as u32), c, ma);
                    });
                }
            }
            x += advance.unwrap_or(0);
            prev = Some(ch);
        }
    }
}

/// One pixel of draw.DrawMask(dst *image.NRGBA, …, &image.Uniform{src}, …, mask, draw.Over)
/// (Go's generic RGBA64 path): premultiply, blend with mask alpha ma (16 bit), store
/// non-premultiplied.
fn draw_over(d: &mut Rgba<u8>, src: Rgba<u8>, ma: u32) {
    const M: u32 = 0xffff;
    if ma == 0 {
        return;
    }
    // color.NRGBA.RGBA()
    let pre = |c: Rgba<u8>| -> [u32; 4] {
        let a = c[3] as u32;
        let ch = |v: u8| ((v as u32) | (v as u32) << 8) * a / 0xff;
        [ch(c[0]), ch(c[1]), ch(c[2]), a | a << 8]
    };
    let s = pre(src);
    let dd = pre(*d);
    let a = M - (s[3] * ma / M);
    let mut o = [0u32; 4];
    for i in 0..4 {
        o[i] = ((dd[i] * a + s[i] * ma) / M) as u16 as u32;
    }
    // NRGBA.SetRGBA64
    let (mut r, mut g, mut b, al) = (o[0], o[1], o[2], o[3]);
    if al != 0 && al != 0xffff {
        r = r * 0xffff / al;
        g = g * 0xffff / al;
        b = b * 0xffff / al;
    }
    *d = Rgba([(r >> 8) as u8, (g >> 8) as u8, (b >> 8) as u8, (al >> 8) as u8]);
}

/// strings.ToUpper: per rune with the simple case mapping (characters whose upper case is
/// more than one rune, like ß, stay as they are).
fn go_to_upper(s: &str) -> String {
    s.chars()
        .map(|c| {
            let mut u = c.to_uppercase();
            match (u.next(), u.next()) {
                (Some(x), None) => x,
                _ => c,
            }
        })
        .collect()
}

/// RenderOverlay draws the scene overlay for a w×h video: bottom left a skewed accent block
/// with the game time and an ink bar with the title in capitals; everything else stays
/// transparent.
pub fn render_overlay(w: i64, h: i64, title: &str, game_time: &str) -> Result<RgbaImage> {
    let mut img = RgbaImage::new(w.max(0) as u32, h.max(0) as u32);
    let bar_h = (h as f64 * 0.085).round();
    let margin = (h as f64 * 0.045).round();
    let size = bar_h * 0.62;
    let fc = face(size)?;
    let pad = bar_h * 0.38;
    let bottom = h as f64 - margin;
    let top = bottom - bar_h;
    let mut x = margin;
    let time_w = text_width(&fc, game_time) + 2.0 * pad;
    fill_skewed(&mut img, x, top, time_w, bar_h, ACCENT);
    draw_text(&mut img, &fc, game_time, x + pad, top, bar_h, INK);
    x += time_w + bar_h * 0.08;
    let title = go_to_upper(title);
    let title_w = (text_width(&fc, &title) + 2.0 * pad).min(w as f64 - x - margin);
    fill_skewed(&mut img, x, top, title_w, bar_h, INK);
    draw_text(&mut img, &fc, &title, x + pad, top, bar_h, WHITE);
    Ok(img)
}

/// WritePNG writes an overlay image.
pub fn write_png(path: &str, img: &RgbaImage) -> Result<()> {
    img.save_with_format(path, ImageFormat::Png)?;
    Ok(())
}

fn text_width(fc: &Face, s: &str) -> f64 {
    fc.measure_string(s) as f64 / 64.0
}

/// drawText writes s with its baseline so that the capitals sit vertically centred in the
/// bar [top, top+barH].
fn draw_text(img: &mut RgbaImage, fc: &Face, s: &str, x: f64, top: f64, bar_h: f64, c: Rgba<u8>) {
    let m = fc.metrics();
    let mut cap_h = m.cap_height as f64 / 64.0;
    if cap_h <= 0.0 {
        cap_h = m.ascent as f64 / 64.0 * 0.7;
    }
    let base = top + (bar_h + cap_h) / 2.0;
    fc.draw_string(img, s, (x.round() as i32) << 6, (base.round() as i32) << 6, c);
}

/// fillSkewed fills a parallelogram leaning right like the design's buttons: the bottom edge
/// spans [x, x+w], the top edge is shifted right by barH·tan(8°); anti-aliased at the slanted
/// sides.
fn fill_skewed(img: &mut RgbaImage, x: f64, top: f64, w: f64, bar_h: f64, c: Rgba<u8>) {
    let (bw, bh) = (img.width() as i64, img.height() as i64);
    let skew = skew();
    for py in (top.floor() as i64)..((top + bar_h).ceil() as i64) {
        if py < 0 || py >= bh {
            continue;
        }
        let yc = py as f64 + 0.5;
        let shift = (top + bar_h - yc) * skew;
        let (x0, x1) = (x + shift, x + w + shift);
        for px in (x0.floor() as i64)..(x1.ceil() as i64) {
            if px < 0 || px >= bw {
                continue;
            }
            let cov = (px as f64 + 1.0).min(x1) - (px as f64).max(x0);
            if cov <= 0.0 {
                continue;
            }
            let mut cc = c;
            cc[3] = (c[3] as f64 * cov.min(1.0)).round() as u8;
            img.put_pixel(px as u32, py as u32, cc);
        }
    }
}

#[cfg(test)]
mod overlay_tests {
    use super::*;

    /// The overlay covers the bottom left and leaves the rest of the picture untouched.
    #[test]
    fn test_render_overlay() {
        let img = render_overlay(1280, 720, "Tor Heim #8 · 2:1", "02:55").unwrap();
        assert_eq!((img.width(), img.height()), (1280, 720), "size");
        let opaque = |x0: u32, y0: u32, x1: u32, y1: u32| {
            let mut n = 0;
            for y in y0..y1 {
                for x in x0..x1 {
                    if img.get_pixel(x, y)[3] == 255 {
                        n += 1;
                    }
                }
            }
            n
        };
        assert_eq!(opaque(0, 0, 1280, 560), 0, "opaque pixels above the bar");
        assert_eq!(opaque(800, 0, 1280, 720), 0, "opaque pixels in the right part");
        let n = opaque(40, 630, 400, 680);
        assert!(n >= 10000, "bar bottom left mostly transparent ({n} opaque pixels)");
        assert_eq!(*img.get_pixel(40, 684), ACCENT, "time block colour");
        if let Ok(dir) = std::env::var("HB_OVERLAY_SAMPLE")
            && !dir.is_empty()
        {
            // visual check
            write_png(&hb_gocompat::join_path(&dir, "overlay.png"), &img).unwrap();
        }
    }

    #[test]
    fn font_has_gpos_and_cap_height() {
        let f = font().unwrap();
        assert!(f.gpos.is_some());
        assert!(f.cap_height > 0);
    }
}
