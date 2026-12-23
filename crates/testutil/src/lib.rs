//! Test helpers shared by the ported crates: comparing Rust output with golden output
//! dumped from the Go implementation.

use std::path::PathBuf;

/// The Leonberg fixture run (`~/hb/m2/runs/leonberg-2026-09-20-h1`), if present.
pub fn fixture_run() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
    let p = PathBuf::from(home).join("hb/m2/runs/leonberg-2026-09-20-h1");
    p.is_dir().then_some(p)
}

/// Golden file of a crate (`<crate>/testdata/<rel>`), if present.
pub fn golden(manifest_dir: &str, rel: &str) -> Option<String> {
    std::fs::read_to_string(PathBuf::from(manifest_dir).join("testdata").join(rel)).ok()
}

/// Result of comparing Rust with Go output.
#[derive(Debug, PartialEq, Eq)]
pub enum Verdict {
    Same,
    /// numbers within the relative tolerance; (count of differing numbers, max rel diff as string)
    Close(usize, String),
    Diff(String),
}

/// Compares two JSON texts: byte-identical, else numerically within `rel` (structure and
/// all non-number values equal), else a description of the first difference.
pub fn compare_json(go: &str, rust: &str, rel: f64) -> Verdict {
    if go == rust {
        return Verdict::Same;
    }
    let a: serde_json::Value = match serde_json::from_str(go) {
        Ok(v) => v,
        Err(e) => return Verdict::Diff(format!("go json: {e}")),
    };
    let b: serde_json::Value = match serde_json::from_str(rust) {
        Ok(v) => v,
        Err(e) => return Verdict::Diff(format!("rust json: {e}")),
    };
    let mut n = 0;
    let mut worst = 0.0f64;
    if let Err(e) = walk(&a, &b, rel, "$", &mut n, &mut worst) {
        return Verdict::Diff(e);
    }
    if n == 0 {
        // same values, different formatting
        return Verdict::Diff("same values, different text".into());
    }
    Verdict::Close(n, format!("{worst:e}"))
}

fn walk(a: &serde_json::Value, b: &serde_json::Value, rel: f64, path: &str, n: &mut usize, worst: &mut f64) -> Result<(), String> {
    use serde_json::Value::*;
    match (a, b) {
        (Number(x), Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            if x != y {
                let d = (x - y).abs() / x.abs().max(y.abs()).max(1e-300);
                let abs = (x - y).abs();
                if d > rel && abs > 1e-12 {
                    return Err(format!("{path}: go {x} rust {y}"));
                }
                *n += 1;
                *worst = worst.max(d);
            }
            Ok(())
        }
        (Array(x), Array(y)) => {
            if x.len() != y.len() {
                return Err(format!("{path}: length go {} rust {}", x.len(), y.len()));
            }
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                walk(p, q, rel, &format!("{path}[{i}]"), n, worst)?;
            }
            Ok(())
        }
        (Object(x), Object(y)) => {
            if x.len() != y.len() {
                return Err(format!("{path}: keys differ"));
            }
            for (k, p) in x {
                let Some(q) = y.get(k) else { return Err(format!("{path}.{k} missing")) };
                walk(p, q, rel, &format!("{path}.{k}"), n, worst)?;
            }
            Ok(())
        }
        _ if a == b => Ok(()),
        _ => Err(format!("{path}: go {a} rust {b}")),
    }
}

/// Asserts SAME or CLOSE (relative 1e-9) and prints the verdict.
pub fn assert_matches_go(what: &str, go: &str, rust: &str) {
    let v = compare_json(go, rust, 1e-9);
    eprintln!("golden {what}: {v:?}");
    match v {
        Verdict::Same | Verdict::Close(..) => {}
        Verdict::Diff(d) => panic!("golden {what}: DIFF {d}"),
    }
}
