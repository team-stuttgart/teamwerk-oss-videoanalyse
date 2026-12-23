use std::collections::BTreeMap;

use anyhow::Result;

use crate::{Command, new_flags, parse};

pub fn register(m: &mut BTreeMap<&'static str, Command>) {
    m.insert("status", Command { help: "Stand der Analyse eines Spiels und nächster Schritt", run });
}

fn run(args: &[String]) -> Result<()> {
    let mut fs = new_flags("status");
    fs.bool("json", false, "als JSON ausgeben");
    parse(&mut fs, args, 0, "")?;
    let st = hb_library::run_status(&fs.get_string("run"))?;
    if fs.get_bool("json") {
        println!("{}", String::from_utf8_lossy(&hb_library::marshal_indent(&st)));
        return Ok(());
    }
    for s in &st.steps {
        let mark = if s.stale {
            "! "
        } else if s.done {
            "✓ "
        } else if s.skip {
            "– "
        } else if st.next.as_ref().is_some_and(|n| n.name == s.name) {
            "→ "
        } else {
            "  "
        };
        let mut line = format!("{mark}{}", s.label);
        if !s.why.is_empty() {
            line += &format!(" ({})", s.why);
        }
        if s.progress > 0.0 && !s.done {
            line += &format!(" {:.0} %", 100.0 * s.progress);
        }
        if s.estimate_s > 0.0 {
            line += &format!(" · ca. {}", human_seconds(s.estimate_s));
        } else if s.took_s > 0.0 {
            line += &format!(" · dauerte {}", human_seconds(s.took_s));
        }
        println!("{line}");
    }
    println!("Stand: {}", st.label);
    if st.remaining_s > 0.0 {
        println!("Noch zu rechnen: ca. {}", human_seconds(st.remaining_s));
    }
    Ok(())
}

/// humanBytes: 12 KB, 3.4 MB, 1.2 GB.
pub(crate) fn human_bytes(n: i64) -> String {
    if n >= 1 << 30 {
        format!("{:.1} GB", n as f64 / (1u64 << 30) as f64)
    } else if n >= 1 << 20 {
        format!("{:.1} MB", n as f64 / (1u64 << 20) as f64)
    } else {
        format!("{} KB", (n + 1023) / 1024)
    }
}

/// humanSeconds: 40 s, 12 min, 1 h 05 min.
pub(crate) fn human_seconds(s: f64) -> String {
    if s < 60.0 {
        format!("{:.0} s", 1f64.max(s))
    } else if s < 3600.0 {
        format!("{:.0} min", s / 60.0)
    } else {
        format!("{} h {:02} min", s as i64 / 3600, s as i64 % 3600 / 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn human_formats_like_go() {
        assert_eq!(human_seconds(0.2), "1 s");
        assert_eq!(human_seconds(59.4), "59 s");
        assert_eq!(human_seconds(90.0), "2 min"); // %.0f of 1.5 rounds to even
        assert_eq!(human_seconds(3725.0), "1 h 02 min");
        assert_eq!(human_bytes(0), "0 KB");
        assert_eq!(human_bytes(1025), "2 KB");
        assert_eq!(human_bytes(3 << 20), "3.0 MB");
        assert_eq!(human_bytes(5 << 30), "5.0 GB");
    }
}
