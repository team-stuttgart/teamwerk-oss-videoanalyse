//! Go-compatible formatting so the Rust port writes byte-identical files to the Go
//! implementation: float formatting (`%v`, `%g`, `strconv.FormatFloat`), `encoding/json`
//! output (`json.Marshal`, `json.MarshalIndent`) and `encoding/csv` reading and writing.

use std::io::{self, Write};

use serde::Serialize;

pub mod csv;
pub mod sort;

// ---------------------------------------------------------------------------------------
// Floats

/// Splits a finite, non-zero |x| into its shortest decimal digits and the decimal point
/// position `dp` (value = 0.d1d2... * 10^dp), like Go's decimal conversion.
fn shortest_digits(x: f64) -> (String, i32) {
    // Rust's LowerExp gives the shortest round-trip representation: d.ddde[-]x
    let s = format!("{:e}", x.abs());
    let (mant, exp) = s.split_once('e').expect("exp");
    let exp: i32 = exp.parse().expect("exp int");
    let digits: String = mant.chars().filter(|c| *c != '.').collect();
    let digits = digits.trim_end_matches('0');
    let digits = if digits.is_empty() { "0" } else { digits };
    (digits.to_string(), exp + 1)
}

fn special(x: f64) -> Option<String> {
    if x.is_nan() {
        Some("NaN".into())
    } else if x.is_infinite() {
        Some(if x > 0.0 { "+Inf".into() } else { "-Inf".into() })
    } else {
        None
    }
}

/// Go exponent suffix: e+06, e-07, e+123
fn go_exp(e: i32) -> String {
    if e < 0 {
        format!("e-{:02}", -e)
    } else {
        format!("e+{:02}", e)
    }
}

/// `strconv.FormatFloat(x, 'e', -1, 64)`
pub fn format_e_shortest(x: f64) -> String {
    if let Some(s) = special(x) {
        return s;
    }
    let neg = x.is_sign_negative();
    let sign = if neg { "-" } else { "" };
    if x == 0.0 {
        return format!("{sign}0e+00");
    }
    let (d, dp) = shortest_digits(x);
    let mut out = String::from(sign);
    out.push_str(&d[..1]);
    if d.len() > 1 {
        out.push('.');
        out.push_str(&d[1..]);
    }
    out.push_str(&go_exp(dp - 1));
    out
}

/// `strconv.FormatFloat(x, 'f', -1, 64)`: shortest round-trip, never an exponent.
pub fn format_f_shortest(x: f64) -> String {
    if let Some(s) = special(x) {
        return s;
    }
    if x == 0.0 {
        return if x.is_sign_negative() { "-0".into() } else { "0".into() };
    }
    // Rust's Display for f64 is the shortest round-trip without exponent.
    format!("{x}")
}

/// Go `%v` / `%g` for a float64 (`strconv.FormatFloat(x, 'g', -1, 64)`).
pub fn format_g(x: f64) -> String {
    if let Some(s) = special(x) {
        return s;
    }
    if x == 0.0 {
        return if x.is_sign_negative() { "-0".into() } else { "0".into() };
    }
    let (_, dp) = shortest_digits(x);
    let exp = dp - 1;
    if exp < -4 || exp >= 6 {
        format_e_shortest(x)
    } else {
        format_f_shortest(x)
    }
}

/// Go `%.<prec>g`.
pub fn format_g_prec(x: f64, prec: usize) -> String {
    if let Some(s) = special(x) {
        return s;
    }
    let prec = prec.max(1);
    if x == 0.0 {
        return if x.is_sign_negative() { "-0".into() } else { "0".into() };
    }
    // Round to prec significant digits via %e formatting.
    let s = format!("{:.*e}", prec - 1, x.abs());
    let (mant, exp) = s.split_once('e').unwrap();
    let exp: i32 = exp.parse().unwrap();
    let digits: String = mant.chars().filter(|c| *c != '.').collect();
    let nd = digits.trim_end_matches('0').len().max(1);
    let digits = &digits[..nd];
    let dp = exp + 1;
    let mut eprec = prec as i32;
    if eprec > nd as i32 && nd as i32 >= dp {
        eprec = nd as i32;
    }
    let sign = if x.is_sign_negative() { "-" } else { "" };
    if exp < -4 || exp >= eprec {
        let mut out = String::from(sign);
        out.push_str(&digits[..1]);
        if nd > 1 {
            out.push('.');
            out.push_str(&digits[1..]);
        }
        out.push_str(&go_exp(exp));
        out
    } else {
        let frac = (nd as i32 - dp).max(0) as usize;
        format!("{sign}{:.*}", frac, x.abs())
    }
}

/// Go `%q` for a string (strconv.Quote, ASCII printable subset; others escaped as \u).
pub fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\x07' => out.push_str("\\a"),
            '\x08' => out.push_str("\\b"),
            '\x0c' => out.push_str("\\f"),
            '\x0b' => out.push_str("\\v"),
            c if (c as u32) < 0x20 || c as u32 == 0x7f => out.push_str(&format!("\\x{:02x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

// ---------------------------------------------------------------------------------------
// JSON

/// Float formatting of encoding/json.
pub fn json_float(x: f64) -> String {
    let abs = x.abs();
    if abs != 0.0 && (abs < 1e-6 || abs >= 1e21) {
        let mut s = format_e_shortest(x);
        // clean up e-09 to e-9
        let b = s.as_bytes();
        let n = b.len();
        if n >= 4 && b[n - 4] == b'e' && b[n - 3] == b'-' && b[n - 2] == b'0' {
            let last = s.pop().unwrap();
            s.pop();
            s.push(last);
        }
        s
    } else {
        format_f_shortest(x)
    }
}

/// serde_json formatter that writes like Go's encoding/json (floats, HTML escaping, indent).
struct GoFormatter<'a> {
    indent: Option<&'a [u8]>,
    level: usize,
    has_value: bool,
}

impl GoFormatter<'_> {
    fn newline<W: ?Sized + Write>(&self, w: &mut W) -> io::Result<()> {
        if let Some(ind) = self.indent {
            w.write_all(b"\n")?;
            for _ in 0..self.level {
                w.write_all(ind)?;
            }
        }
        Ok(())
    }
}

impl serde_json::ser::Formatter for GoFormatter<'_> {
    fn write_f64<W: ?Sized + Write>(&mut self, w: &mut W, v: f64) -> io::Result<()> {
        w.write_all(json_float(v).as_bytes())
    }
    fn write_f32<W: ?Sized + Write>(&mut self, w: &mut W, v: f32) -> io::Result<()> {
        // Go formats float32 with 32-bit shortest digits.
        let abs = v.abs();
        let s = if abs != 0.0 && (abs < 1e-6 || abs >= 1e21) {
            let e = format!("{:e}", v);
            let (m, ex) = e.split_once('e').unwrap();
            let ex: i32 = ex.parse().unwrap();
            if ex < 0 { format!("{m}e-{}", -ex) } else { format!("{m}e+{:02}", ex) }
        } else if v == 0.0 {
            "0".into()
        } else {
            format!("{v}")
        };
        w.write_all(s.as_bytes())
    }
    fn write_string_fragment<W: ?Sized + Write>(&mut self, w: &mut W, frag: &str) -> io::Result<()> {
        let mut start = 0;
        for (i, c) in frag.char_indices() {
            let esc = match c {
                '<' => "\\u003c",
                '>' => "\\u003e",
                '&' => "\\u0026",
                '\u{2028}' => "\\u2028",
                '\u{2029}' => "\\u2029",
                _ => continue,
            };
            w.write_all(frag[start..i].as_bytes())?;
            w.write_all(esc.as_bytes())?;
            start = i + c.len_utf8();
        }
        w.write_all(frag[start..].as_bytes())
    }
    fn write_char_escape<W: ?Sized + Write>(
        &mut self,
        w: &mut W,
        esc: serde_json::ser::CharEscape,
    ) -> io::Result<()> {
        use serde_json::ser::CharEscape::*;
        let s: String = match esc {
            Quote => "\\\"".into(),
            ReverseSolidus => "\\\\".into(),
            Solidus => "/".into(),
            Backspace => "\\b".into(),
            FormFeed => "\\f".into(),
            LineFeed => "\\n".into(),
            CarriageReturn => "\\r".into(),
            Tab => "\\t".into(),
            AsciiControl(b) => format!("\\u{:04x}", b),
        };
        w.write_all(s.as_bytes())
    }
    fn begin_array<W: ?Sized + Write>(&mut self, w: &mut W) -> io::Result<()> {
        self.level += 1;
        self.has_value = false;
        w.write_all(b"[")
    }
    fn end_array<W: ?Sized + Write>(&mut self, w: &mut W) -> io::Result<()> {
        self.level -= 1;
        if self.has_value {
            self.newline(w)?;
        }
        self.has_value = true;
        w.write_all(b"]")
    }
    fn begin_array_value<W: ?Sized + Write>(&mut self, w: &mut W, first: bool) -> io::Result<()> {
        if !first {
            w.write_all(b",")?;
        }
        self.newline(w)
    }
    fn end_array_value<W: ?Sized + Write>(&mut self, _w: &mut W) -> io::Result<()> {
        self.has_value = true;
        Ok(())
    }
    fn begin_object<W: ?Sized + Write>(&mut self, w: &mut W) -> io::Result<()> {
        self.level += 1;
        self.has_value = false;
        w.write_all(b"{")
    }
    fn end_object<W: ?Sized + Write>(&mut self, w: &mut W) -> io::Result<()> {
        self.level -= 1;
        if self.has_value {
            self.newline(w)?;
        }
        self.has_value = true;
        w.write_all(b"}")
    }
    fn begin_object_key<W: ?Sized + Write>(&mut self, w: &mut W, first: bool) -> io::Result<()> {
        if !first {
            w.write_all(b",")?;
        }
        self.newline(w)
    }
    fn begin_object_value<W: ?Sized + Write>(&mut self, w: &mut W) -> io::Result<()> {
        if self.indent.is_some() { w.write_all(b": ") } else { w.write_all(b":") }
    }
    fn end_object_value<W: ?Sized + Write>(&mut self, _w: &mut W) -> io::Result<()> {
        self.has_value = true;
        Ok(())
    }
}

fn to_vec_with<T: ?Sized + Serialize>(v: &T, indent: Option<&[u8]>) -> anyhow::Result<Vec<u8>> {
    let mut buf = Vec::new();
    let fmt = GoFormatter { indent, level: 0, has_value: false };
    let mut ser = serde_json::Serializer::with_formatter(&mut buf, fmt);
    v.serialize(&mut ser)?;
    Ok(buf)
}

/// `json.Marshal`
pub fn json_marshal<T: ?Sized + Serialize>(v: &T) -> anyhow::Result<Vec<u8>> {
    to_vec_with(v, None)
}

/// `json.MarshalIndent(v, "", indent)`
pub fn json_marshal_indent<T: ?Sized + Serialize>(v: &T, indent: &str) -> anyhow::Result<Vec<u8>> {
    to_vec_with(v, Some(indent.as_bytes()))
}

/// Serde helper: Go encodes a nil slice as `null`. Use for `Option<Vec<T>>` fields
/// declared as slices in Go; `None` = nil.
pub fn is_empty_vec<T>(v: &[T]) -> bool {
    v.is_empty()
}

/// Serde helper for `omitempty` on numbers.
pub fn is_zero_f64(v: &f64) -> bool {
    *v == 0.0
}

/// Serde helper for `omitempty` on ints.
pub fn is_zero_i64(v: &i64) -> bool {
    *v == 0
}

/// Serde helper for `omitempty` on ints.
pub fn is_zero_usize(v: &usize) -> bool {
    *v == 0
}

/// Serde helper for `omitempty` on ints.
pub fn is_zero_i32(v: &i32) -> bool {
    *v == 0
}

/// Serde helper for `omitempty` on bools.
pub fn is_false(v: &bool) -> bool {
    !*v
}

/// Serde helper: serialize a `Vec` that may be "nil" in Go as `null` when empty.
/// Use with `#[serde(serialize_with = "hb_gocompat::nil_if_empty")]` only where the Go
/// code leaves the slice nil when empty.
pub fn nil_if_empty<S: serde::Serializer, T: Serialize>(v: &[T], s: S) -> Result<S::Ok, S::Error> {
    if v.is_empty() { s.serialize_none() } else { v.serialize(s) }
}

/// Deserializer helper: Go accepts `null` for slices; decode `null` as an empty Vec.
pub fn null_as_empty<'de, D: serde::Deserializer<'de>, T: serde::Deserialize<'de>>(
    d: D,
) -> Result<Vec<T>, D::Error> {
    use serde::Deserialize;
    Ok(Option::<Vec<T>>::deserialize(d)?.unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floats_like_go() {
        // values checked against Go 1.27
        assert_eq!(format_g(1e6), "1e+06");
        assert_eq!(format_g(123456.0), "123456");
        assert_eq!(format_g(1234567.0), "1.234567e+06");
        assert_eq!(format_g(0.0001), "0.0001");
        assert_eq!(format_g(0.00001), "1e-05");
        assert_eq!(format_g(1.5), "1.5");
        assert_eq!(format_g(-2.0), "-2");
        assert_eq!(format_g(f64::NAN), "NaN");
        assert_eq!(format_g(f64::INFINITY), "+Inf");
        assert_eq!(format_g_prec(0.012345, 2), "0.012");
        assert_eq!(format_g_prec(1234.0, 2), "1.2e+03");
        assert_eq!(format_g_prec(12.0, 2), "12");
        assert_eq!(format_g_prec(1.0, 2), "1");
        assert_eq!(json_float(1.0), "1");
        assert_eq!(json_float(1e-7), "1e-7");
        assert_eq!(json_float(1.5e21), "1.5e+21");
        assert_eq!(json_float(1e20), "100000000000000000000");
        assert_eq!(json_float(0.1), "0.1");
    }

    #[test]
    fn json_like_go() {
        #[derive(Serialize)]
        struct S {
            a: f64,
            b: Vec<i32>,
            c: Option<Vec<i32>>,
            d: String,
            e: std::collections::BTreeMap<String, i32>,
        }
        let s = S { a: 2.0, b: vec![], c: None, d: "<a&b>".into(), e: Default::default() };
        let out = String::from_utf8(json_marshal_indent(&s, "  ").unwrap()).unwrap();
        assert_eq!(
            out,
            "{\n  \"a\": 2,\n  \"b\": [],\n  \"c\": null,\n  \"d\": \"\\u003ca\\u0026b\\u003e\",\n  \"e\": {}\n}"
        );
        let out = String::from_utf8(json_marshal(&vec![1.5, 2.0]).unwrap()).unwrap();
        assert_eq!(out, "[1.5,2]");
        let nested = vec![vec![1, 2], vec![]];
        let out = String::from_utf8(json_marshal_indent(&nested, " ").unwrap()).unwrap();
        assert_eq!(out, "[\n [\n  1,\n  2\n ],\n []\n]");
    }

    #[test]
    fn quote_like_go() {
        assert_eq!(quote("a\"b\n"), "\"a\\\"b\\n\"");
        assert_eq!(quote("Ä"), "\"Ä\"");
    }
}

// ---------------------------------------------------------------------------------------
// Paths

fn is_sep(c: char) -> bool {
    c == '/' || (cfg!(windows) && c == '\\')
}

/// `filepath.Clean`: lexical cleanup (duplicate separators, ".", ".."); "" → ".".
/// Windows volume names are kept as a prefix.
pub fn clean_path(p: &str) -> String {
    let sep = std::path::MAIN_SEPARATOR;
    let (vol, rest) = if cfg!(windows) && p.len() >= 2 && p.as_bytes()[1] == b':' {
        p.split_at(2)
    } else {
        ("", p)
    };
    if rest.is_empty() {
        return format!("{vol}.");
    }
    let rooted = rest.starts_with(is_sep);
    let mut out: Vec<&str> = Vec::new();
    for part in rest.split(is_sep) {
        match part {
            "" | "." => {}
            ".." => {
                if out.last().is_some_and(|l| *l != "..") {
                    out.pop();
                } else if !rooted {
                    out.push("..");
                }
            }
            x => out.push(x),
        }
    }
    let body = out.join(&sep.to_string());
    match (rooted, body.is_empty()) {
        (true, _) => format!("{vol}{sep}{body}"),
        (false, true) => format!("{vol}."),
        (false, false) => format!("{vol}{body}"),
    }
}

/// `filepath.Join(a, b)`: joins and cleans; empty elements are ignored.
pub fn join_path(a: &str, b: &str) -> String {
    match (a.is_empty(), b.is_empty()) {
        (true, true) => String::new(),
        (true, false) => clean_path(b),
        (false, true) => clean_path(a),
        _ => clean_path(&format!("{a}{}{b}", std::path::MAIN_SEPARATOR)),
    }
}

#[cfg(test)]
mod path_tests {
    use super::*;

    #[test]
    fn clean_like_go() {
        assert_eq!(join_path("./X", "ball.csv"), "X/ball.csv");
        assert_eq!(join_path("runs/x/", "a"), "runs/x/a");
        assert_eq!(join_path("../r", "a"), "../r/a");
        assert_eq!(clean_path(""), ".");
        assert_eq!(clean_path("/a/../.."), "/");
        assert_eq!(clean_path("a/b/../../.."), "..");
    }
}

/// `math.Hypot` as Go computes it on arm64 (pure Go: `p * Sqrt(1+q*q)` with `1+q*q` fused
/// into an FMA). Differs from the system libm in the last bit.
pub fn hypot(p: f64, q: f64) -> f64 {
    let (mut p, mut q) = (p.abs(), q.abs());
    if p.is_infinite() || q.is_infinite() {
        return f64::INFINITY;
    }
    if p.is_nan() || q.is_nan() {
        return f64::NAN;
    }
    if p < q {
        std::mem::swap(&mut p, &mut q);
    }
    if p == 0.0 {
        return 0.0;
    }
    q /= p;
    p * q.mul_add(q, 1.0).sqrt()
}
