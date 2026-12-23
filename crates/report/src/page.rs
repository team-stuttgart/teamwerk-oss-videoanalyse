//! The page template of internal/report/page.go, rendered like Go's html/template: the
//! static text (page_text.rs, comments in the script removed) and per action the escaper
//! html/template picks for its context (HTML text and attribute values: htmlEscaper; URL
//! attributes: URL normaliser then attribute escaper; script: JSON with the JS value
//! escaper's padding).

use anyhow::Result;
use serde::Serialize;

use hb_gocompat::format_g;
use hb_stats::gomath::fmt_f;

use crate::Page;
use crate::page_text::S;

/// html/template's htmlEscaper / attrEscaper / rcdataEscaper for plain strings.
fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\0' => out.push('\u{FFFD}'),
            '"' => out.push_str("&#34;"),
            '&' => out.push_str("&amp;"),
            '\'' => out.push_str("&#39;"),
            '+' => out.push_str("&#43;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(c),
        }
    }
    out
}

/// urlNormalizer (processURLOnto with norm): percent-encodes what is neither reserved nor
/// unreserved, keeps valid %XX escapes.
fn url_normalize(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let is_hex = |c: u8| c.is_ascii_hexdigit();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        let keep = match c {
            b'!' | b'#' | b'$' | b'&' | b'*' | b'+' | b',' | b'/' | b':' | b';' | b'=' | b'?' | b'@' | b'[' | b']' => true,
            b'-' | b'.' | b'_' | b'~' => true,
            b'%' => i + 2 < b.len() && is_hex(b[i + 1]) && is_hex(b[i + 2]),
            _ => c.is_ascii_alphanumeric(),
        };
        if keep {
            // ASCII byte (multi-byte UTF-8 sequences are never kept)
            out.push(c as char);
        } else {
            out.push_str(&format!("%{c:02x}"));
        }
        i += 1;
    }
    out
}

/// A URL in an attribute (template.URL passes urlFilter).
fn url_attr(s: &str) -> String {
    esc(&url_normalize(s))
}

fn is_js_ident_part(c: char) -> bool {
    c == '$' || c == '_' || c.is_ascii_alphanumeric() || (!c.is_ascii() && c.is_alphanumeric())
}

/// jsValEscaper: json.Marshal, padded with spaces where it starts or ends like an
/// identifier, U+2028/U+2029 escaped.
fn js_val<T: Serialize + ?Sized>(v: &T) -> Result<String> {
    let b = String::from_utf8(hb_gocompat::json_marshal(v)?)?;
    if b.is_empty() {
        return Ok(" null ".into());
    }
    let first = b.chars().next().unwrap();
    let last = b.chars().next_back().unwrap();
    let pad = is_js_ident_part(first) || is_js_ident_part(last);
    let body = b.replace('\u{2028}', "\\u2028").replace('\u{2029}', "\\u2029");
    Ok(if pad { format!(" {body} ") } else { body })
}

/// The `clock` template function: m:ss.
fn clock(s: f64) -> String {
    let i = s as i64;
    format!("{}:{:02}", i / 60, i % 60)
}

/// The `side` template function.
fn side(s: &str) -> &'static str {
    if s == "heim" { "Heim" } else { "Gast" }
}

pub(crate) fn render(p: &Page) -> Result<String> {
    let mut o = String::with_capacity(1 << 20);
    let has_court = p.court.as_ref().is_some_and(|c| !c.is_empty());
    let video_or_court = !p.video.is_empty() || has_court;
    macro_rules! s {
        ($i:expr) => {
            o.push_str(S[$i])
        };
    }
    s!(0);
    o.push_str(&esc(&p.home)); // 0
    s!(1);
    o.push_str(&esc(&p.guest)); // 1
    s!(2);
    o.push_str(&esc(&p.home)); // 2
    s!(3);
    o.push_str(&esc(&p.guest)); // 3
    s!(4);
    o.push_str(&esc(&clock(p.from_s))); // 4
    s!(5);
    o.push_str(&esc(&clock(p.to_s))); // 5
    s!(6);
    if !p.video.is_empty() {
        // 6
        s!(7);
    } // 7
    s!(8);
    if !p.score.is_empty() {
        // 8
        s!(9);
        o.push_str(&esc(&p.score)); // 9
        s!(10);
    } // 10
    s!(11);
    if video_or_court {
        // 11
        s!(12);
    } // 12
    s!(13);
    if video_or_court {
        // 13
        s!(14);
        if !p.video.is_empty() {
            // 14
            s!(15);
            o.push_str(&url_attr(&p.video)); // 15
            s!(16);
            o.push_str(&esc(&p.video_path)); // 16
            s!(17);
        } // 17
        s!(18);
        if has_court {
            // 18
            s!(19);
            if p.video.is_empty() {
                // 19
                s!(20);
            } // 20
            s!(21);
            o.push_str(&esc(&p.home)); // 21
            s!(22);
            o.push_str(&esc(&p.guest)); // 22
            s!(23);
            if p.ball {
                // 23
                s!(24);
            } // 24
            s!(25);
        } // 25
        s!(26);
    } // 26
    s!(27);
    for t in &p.teams {
        // 27
        s!(28);
        o.push_str(&esc(&t.key)); // 28
        s!(29);
        o.push_str(&esc(&t.name)); // 29
        s!(30);
    } // 30
    s!(31);
    for n in &p.numbers {
        // 31
        s!(32);
        o.push_str(&n.to_string()); // 32
        s!(33);
        o.push_str(&n.to_string()); // 33
        s!(34);
    } // 34
    s!(35);
    if video_or_court {
        // 35
        s!(36);
    } // 36
    s!(37);
    for sc in &p.scenes {
        // 37
        s!(38);
        o.push_str(&esc(&sc.side)); // 38
        s!(39);
        o.push_str(&esc(&fmt_f(sc.start_s, 1))); // 39
        s!(40);
        o.push_str(&esc(&fmt_f(sc.end_s, 1))); // 40
        s!(41);
        o.push_str(&esc(&sc.side)); // 41
        s!(42);
        if sc.kind == "7m_fehl" {
            // 42
            s!(43);
        } else {
            // 43
            s!(44);
            o.push_str(&esc(&sc.kind)); // 44
            s!(45);
        } // 45
        s!(46);
        o.push_str(&esc(&sc.zone)); // 46
        s!(47);
        if sc.number != 0 {
            // 47
            s!(48);
            o.push_str(&sc.number.to_string()); // 48
            s!(49);
        } // 49
        s!(50);
        if sc.has_shot {
            // 50
            s!(51);
            let v = format!("{} {} {} {}", fmt_f(sc.shot_s, 2), fmt_f(sc.shot[0], 1), fmt_f(sc.shot[1], 1), fmt_f(sc.goal_x, 0));
            o.push_str(&esc(&v)); // 51
            s!(52);
        } // 52
        s!(53);
        if video_or_court {
            // 53
            s!(54);
        } // 54
        s!(55);
        o.push_str(&esc(&sc.game_time)); // 55
        s!(56);
        o.push_str(&esc(&sc.label)); // 56
        s!(57);
        if sc.number != 0 {
            // 57
            s!(58);
            o.push_str(&sc.number.to_string()); // 58
            s!(59);
        } // 59
        s!(60);
        o.push_str(&esc(side(&sc.side))); // 60
        s!(61);
        if !sc.score.is_empty() {
            // 61
            s!(62);
            o.push_str(&esc(&sc.score)); // 62
            s!(63);
        } // 63
        s!(64);
        if !sc.dist_m.is_empty() {
            // 64
            s!(65);
            o.push_str(&esc(&sc.dist_m)); // 65
            s!(66);
        } // 66
        s!(67);
        if sc.goal {
            // 67
            s!(68);
            if sc.plausible {
                // 68
                s!(69);
            } else if sc.located {
                // 69
                s!(70);
            } else {
                // 70
                s!(71);
            } // 71
            s!(72);
        } // 72
        s!(73);
    } // 73
    s!(74);
    o.push_str(&p.located.to_string()); // 74
    s!(75);
    o.push_str(&p.report_goals.to_string()); // 75
    s!(76);
    o.push_str(&p.plausible.to_string()); // 76
    s!(77);
    for t in &p.teams {
        // 77
        s!(78);
        o.push_str(&esc(&t.key)); // 78
        s!(79);
        o.push_str(&esc(&t.name)); // 79
        s!(80);
        o.push_str(&t.goals.to_string()); // 80
        s!(81);
        o.push_str(&t.six_shots.to_string()); // 81
        s!(82);
        o.push_str(&t.backs.to_string()); // 82
        s!(83);
        o.push_str(&t.wingers.to_string()); // 83
        s!(84);
        o.push_str(&esc(&format_g(t.seven_ms))); // 84
        s!(85);
        if t.mean_shot_dist_m != 0.0 {
            // 85
            s!(86);
            o.push_str(&esc(&format_g(t.mean_shot_dist_m))); // 86
            s!(87);
        } // 87
        s!(88);
        if !t.shot_map.is_empty() {
            // 88
            s!(89);
            o.push_str(&url_attr(&t.shot_map)); // 89
            s!(90);
            o.push_str(&esc(&t.shot_map_alt)); // 90
            s!(91);
            o.push_str(&t.goals_with_shot.to_string()); // 91
            s!(92);
            o.push_str(&t.goals.to_string()); // 92
            s!(93);
        } // 93
        s!(94);
        if !t.scorers.is_empty() {
            // 94
            s!(95);
            for sc in &t.scorers {
                // 95
                s!(96);
                o.push_str(&sc.number.to_string()); // 96
                s!(97);
                o.push_str(&sc.number.to_string()); // 97
                s!(98);
                o.push_str(&sc.goals.to_string()); // 98
                s!(99);
                o.push_str(&sc.seven_m.to_string()); // 99
                s!(100);
                if !sc.mean_dist.is_empty() {
                    // 100
                    s!(101);
                    o.push_str(&esc(&sc.mean_dist)); // 101
                    s!(102);
                } // 102
                s!(103);
                o.push_str(&sc.kreis.to_string()); // 103
                s!(104);
                o.push_str(&sc.rueckraum.to_string()); // 104
                s!(105);
                o.push_str(&sc.aussen.to_string()); // 105
                s!(106);
            } // 106
            s!(107);
        } // 107
        s!(108);
    } // 108
    s!(109);
    for t in &p.teams {
        // 109
        s!(110);
        o.push_str(&esc(&t.key)); // 110
        s!(111);
        o.push_str(&esc(&t.name)); // 111
        s!(112);
        for pl in &t.players {
            // 112
            s!(113);
            if pl.doubtful {
                // 113
                s!(114);
            } // 114
            s!(115);
            o.push_str(&pl.number.to_string()); // 115
            s!(116);
            if pl.doubtful {
                // 116
                s!(117);
            } // 117
            s!(118);
            o.push_str(&esc(&format_g(pl.measured_min))); // 118
            s!(119);
            o.push_str(&esc(&format_g(pl.distance_km))); // 119
            s!(120);
            o.push_str(&pl.m_per_min.to_string()); // 120
            s!(121);
        } // 121
        s!(122);
        if t.doubtful != 0 {
            // 122
            s!(123);
        } // 123
        s!(124);
    } // 124
    s!(125);
    for t in &p.teams {
        // 125
        s!(126);
        if !t.heat_map.is_empty() {
            // 126
            s!(127);
            o.push_str(&esc(&t.key)); // 127
            s!(128);
            o.push_str(&esc(&t.name)); // 128
            s!(129);
            o.push_str(&url_attr(&t.heat_map)); // 129
            s!(130);
            o.push_str(&esc(&t.heat_map_alt)); // 130
            s!(131);
        } // 131
        s!(132);
    } // 132
    s!(133);
    for t in &p.teams {
        // 133
        s!(134);
        o.push_str(&esc(&t.key)); // 134
        s!(135);
        o.push_str(&esc(&t.name)); // 135
        s!(136);
        for f in &t.formations {
            // 136
            s!(137);
            o.push_str(&esc(&f.name)); // 137
            s!(138);
            o.push_str(&f.count.to_string()); // 138
            s!(139);
            o.push_str(&esc(&format_g(f.minutes))); // 139
            s!(140);
        } // 140
        s!(141);
    } // 141
    s!(142);
    o.push_str(&js_val(&p.court)?); // 142
    s!(143);
    o.push_str(&js_val(&p.colors.fill)?); // 143
    s!(144);
    o.push_str(&js_val(&p.colors.ink)?); // 144
    s!(145);
    Ok(o)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapers() {
        assert_eq!(esc(r#"a<b>&"c"'+"#), "a&lt;b&gt;&amp;&#34;c&#34;&#39;&#43;");
        assert_eq!(url_attr("data:image/png;base64,ab+/="), "data:image/png;base64,ab&#43;/=");
        assert_eq!(url_attr("file:///a%20b/c d"), "file:///a%20b/c%20d");
        assert_eq!(js_val(&None::<Vec<i64>>).unwrap(), " null ");
        assert_eq!(js_val(&["#fff"]).unwrap(), r##"["#fff"]"##);
        assert_eq!(clock(301.9), "5:01");
    }
}
