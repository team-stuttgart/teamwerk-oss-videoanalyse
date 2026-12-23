//! Relocate rewrites the absolute paths of runs after their folder moved (change
//! videoanalyse-name: `~/SpielWERK` became `~/TeamWERK`). Runs keep absolute video paths in
//! `run.json` and `parts.ffconcat`; rewriting those files changes their size and time, which
//! would make every step stale. The remembered input states move along instead: an input
//! whose remembered fingerprint was the file's old one gets the new one.

use std::fs;

use anyhow::{Context, Result};
use serde_json::Value;

use crate::graph::{fingerprint, load_records, save_records};
use hb_gocompat::join_path;

/// What relocate changed.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
pub struct Relocated {
    /// run directories with a rewritten file
    pub runs: Vec<String>,
    /// files rewritten (run.json, parts.ffconcat), with their run directory
    pub files: usize,
}

/// The path with `from` replaced by `to` if it starts with `from` at a path boundary.
pub fn move_prefix(path: &str, from: &str, to: &str) -> Option<String> {
    let from = from.trim_end_matches(['/', '\\']);
    let to = to.trim_end_matches(['/', '\\']);
    if from.is_empty() {
        return None;
    }
    let rest = path.strip_prefix(from)?;
    if rest.is_empty() || rest.starts_with('/') || rest.starts_with('\\') {
        Some(format!("{to}{rest}"))
    } else {
        None
    }
}

fn move_strings(v: &mut Value, from: &str, to: &str) -> bool {
    match v {
        Value::String(s) => match move_prefix(s, from, to) {
            Some(n) => {
                *s = n;
                true
            }
            None => false,
        },
        Value::Array(a) => a.iter_mut().fold(false, |c, x| move_strings(x, from, to) | c),
        Value::Object(o) => o.values_mut().fold(false, |c, x| move_strings(x, from, to) | c),
        _ => false,
    }
}

/// The new text of run.json, None when nothing points below `from`.
fn new_run_json(text: &str, from: &str, to: &str) -> Result<Option<String>> {
    let mut v: Value = serde_json::from_str(text).context("run.json")?;
    if !move_strings(&mut v, from, to) {
        return Ok(None);
    }
    let mut b = hb_gocompat::json_marshal_indent(&v, "  ")?;
    b.push(b'\n');
    Ok(Some(String::from_utf8(b)?))
}

/// The new text of parts.ffconcat, None when no part lies below `from`.
fn new_ffconcat(text: &str, from: &str, to: &str) -> Option<String> {
    let mut changed = false;
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        let (body, nl) = match line.strip_suffix('\n') {
            Some(b) => (b, "\n"),
            None => (line, ""),
        };
        if let Some(p) = body.strip_prefix("file '").and_then(|r| r.strip_suffix('\''))
            && let Some(n) = move_prefix(p, from, to)
        {
            out.push_str("file '");
            out.push_str(&n);
            out.push('\'');
            out.push_str(nl);
            changed = true;
        } else {
            out.push_str(line);
        }
    }
    changed.then_some(out)
}

fn write_atomic(path: &str, text: &str) -> Result<()> {
    let tmp = format!("{path}.relocate.tmp");
    fs::write(&tmp, text).with_context(|| format!("{tmp} schreiben"))?;
    fs::rename(&tmp, path).with_context(|| format!("{path} ersetzen"))?;
    Ok(())
}

/// Rewrites one run; reports whether a file changed.
pub fn relocate_run(dir: &str, from: &str, to: &str) -> Result<usize> {
    let mut plan: Vec<(String, String)> = Vec::new();
    let run_json = join_path(dir, "run.json");
    if let Ok(text) = fs::read_to_string(&run_json)
        && let Some(n) = new_run_json(&text, from, to).with_context(|| run_json.clone())?
    {
        plan.push((run_json, n));
    }
    let parts = join_path(dir, hb_rundir::PARTS_FILE);
    if let Ok(text) = fs::read_to_string(&parts)
        && let Some(n) = new_ffconcat(&text, from, to)
    {
        plan.push((parts, n));
    }
    if plan.is_empty() {
        return Ok(0);
    }
    let before: Vec<String> = plan.iter().map(|(p, _)| fingerprint(p)).collect();
    for (p, text) in &plan {
        write_atomic(p, text)?;
    }
    let after: Vec<String> = plan.iter().map(|(p, _)| fingerprint(p)).collect();
    // the remembered input states move along: "video" is parts.ffconcat in a run with parts
    let mut recs = load_records(dir);
    let mut moved = false;
    for r in recs.values_mut() {
        let Some(inputs) = r.inputs.as_mut() else { continue };
        for fp in inputs.values_mut() {
            if let Some(i) = before.iter().position(|b| b == fp && *b != "-") {
                *fp = after[i].clone();
                moved = true;
            }
        }
    }
    if moved {
        save_records(dir, &recs)?;
    }
    Ok(plan.len())
}

/// Relocate rewrites the runs directly in the given folders (and the folders themselves, as
/// `list` finds them) whose paths lie below `from`. Runs without such paths stay untouched.
pub fn relocate(folders: &[String], from: &str, to: &str) -> Result<Relocated> {
    let mut out = Relocated::default();
    for g in crate::games::list(folders) {
        let n = relocate_run(&g.dir, from, to)?;
        if n > 0 {
            out.files += n;
            out.runs.push(g.dir);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefix_only_at_boundaries() {
        assert_eq!(
            move_prefix("/u/SpielWERK/spiele/a.mp4", "/u/SpielWERK", "/u/TeamWERK").as_deref(),
            Some("/u/TeamWERK/spiele/a.mp4")
        );
        assert_eq!(
            move_prefix("/u/SpielWERK", "/u/SpielWERK/", "/u/TeamWERK").as_deref(),
            Some("/u/TeamWERK")
        );
        assert_eq!(move_prefix("/u/SpielWERK2/a.mp4", "/u/SpielWERK", "/u/TeamWERK"), None);
        assert_eq!(
            move_prefix(r"C:\u\SpielWERK\a.mp4", r"C:\u\SpielWERK", r"C:\u\TeamWERK").as_deref(),
            Some(r"C:\u\TeamWERK\a.mp4")
        );
        assert_eq!(move_prefix("/x/a.mp4", "", "/y"), None);
    }

    #[test]
    fn ffconcat_lines() {
        let t = "ffconcat version 1.0\nfile '/u/SpielWERK/a.mp4'\ninpoint 0\nfile '/v/b.mp4'\n# frames 3\n";
        let n = new_ffconcat(t, "/u/SpielWERK", "/u/TeamWERK").unwrap();
        assert_eq!(
            n,
            "ffconcat version 1.0\nfile '/u/TeamWERK/a.mp4'\ninpoint 0\nfile '/v/b.mp4'\n# frames 3\n"
        );
        assert_eq!(new_ffconcat(&n, "/u/SpielWERK", "/u/TeamWERK"), None);
    }
}
