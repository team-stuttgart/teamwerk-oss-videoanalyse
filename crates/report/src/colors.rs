use std::path::Path;

use hb_stats::gomath;
use hb_teams as teams;

/// Jersey colours on the court view, in the order of courtRoles: home, home goalkeeper,
/// away, away goalkeeper, referee. From teams.json: the torso colour of each role's colour
/// groups, averaged; as the camera saw it, so lighter or duller than the shirts.
const DEFAULT_COLORS: [&str; 5] = ["#f2c230", "#f2c230", "#ef5b5b", "#ef5b5b", "#9aa3b5"];

/// Colors are fill and number colour per role.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Colors {
    pub fill: [String; 5],
    pub ink: [String; 5],
}

pub(crate) fn jersey_colors(path: &Path) -> Colors {
    let mut c = Colors { fill: DEFAULT_COLORS.map(String::from), ink: Default::default() };
    let m = match teams::load(path) {
        Ok(Some(m)) => m,
        _ => {
            for i in 0..5 {
                c.ink[i] = ink(&c.fill[i]);
            }
            return c;
        }
    };
    let order = [teams::HOME, teams::GK_HOME, teams::GUEST, teams::GK_GUEST, teams::REFEREE];
    for (i, role) in order.iter().enumerate() {
        let mut lab = [0.0f64; 3];
        let mut n = 0;
        for (j, r) in m.roles.iter().enumerate() {
            let Some(cj) = m.centers.get(j) else { continue };
            if r != role || cj.len() < 3 {
                continue;
            }
            // Feature: torso L at half weight, torso a, b (OpenCV 8 bit Lab).
            lab[0] += cj[0] * 2.0;
            lab[1] += cj[1];
            lab[2] += cj[2];
            n += 1;
        }
        if n > 0 {
            c.fill[i] = lab_hex(lab[0] / n as f64, lab[1] / n as f64, lab[2] / n as f64);
        }
        c.ink[i] = ink(&c.fill[i]);
    }
    c
}

/// Go's constant 1/2.4 (exact 5/12, rounded once).
const INV_2_4: f64 = 0.4166666666666667;

/// labHex converts OpenCV 8 bit Lab (L 0–255, a and b offset by 128) to sRGB, D65.
pub(crate) fn lab_hex(l8: f64, a8: f64, b8: f64) -> String {
    let (l, a, b) = (l8 * 100.0 / 255.0, a8 - 128.0, b8 - 128.0);
    let fy = (l + 16.0) / 116.0;
    let (fx, fz) = (fy + a / 500.0, fy - b / 200.0);
    let inv = |t: f64| {
        if t * t * t > 0.008856 {
            return t * t * t;
        }
        (t - 16.0 / 116.0) / 7.787
    };
    let (x, y, z) = (0.95047 * inv(fx), 1.0 * inv(fy), 1.08883 * inv(fz));
    // Go fuses the second and third product of each row (FMSUB/FMADD).
    let lin = [
        (-0.4986f64).mul_add(z, (-1.5372f64).mul_add(y, 3.2406 * x)),
        0.0415f64.mul_add(z, 1.8758f64.mul_add(y, -0.9689 * x)),
        1.0570f64.mul_add(z, (-0.2040f64).mul_add(y, 0.0557 * x)),
    ];
    let mut rgb = [0i64; 3];
    for (i, &v) in lin.iter().enumerate() {
        let v = if v <= 0.0031308 { v * 12.92 } else { 1.055f64.mul_add(v.powf(INV_2_4), -0.055) };
        rgb[i] = (gomath::max(0.0, gomath::min(1.0, v)) * 255.0).round() as i64;
    }
    format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2])
}

/// ink is black or white, whichever reads better on the fill.
pub(crate) fn ink(hex: &str) -> String {
    let h = |i: usize| hex.get(i..i + 2).and_then(|s| i64::from_str_radix(s, 16).ok()).unwrap_or(0);
    let (r, g, b) = (h(1), h(3), h(5));
    let lum = |c: i64| {
        let v = c as f64 / 255.0;
        if v <= 0.03928 {
            return v / 12.92;
        }
        ((v + 0.055) / 1.055).powf(2.4)
    };
    let (lr, lg, lb) = (lum(r), lum(g), lum(b));
    if 0.0722f64.mul_add(lb, 0.7152f64.mul_add(lg, 0.2126 * lr)) > 0.18 {
        return "#16181d".into();
    }
    "#ffffff".into()
}
