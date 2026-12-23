//! Golden file loader and comparison helpers.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use hb_cv::{Elem, Mat};

pub struct Entry {
    pub depth: i32,
    pub rows: usize,
    pub cols: usize,
    pub ch: usize,
    pub bytes: Vec<u8>,
}

pub struct Golden {
    pub name: String,
    pub items: BTreeMap<String, Entry>,
    pub order: Vec<String>,
}

pub fn testdata() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata")
}

impl Golden {
    /// Loads `testdata/<file>`; panics if missing.
    pub fn load(file: &str) -> Golden {
        Self::try_load(&testdata().join(file))
            .unwrap_or_else(|| panic!("golden file {file} missing"))
    }

    /// Loads a file from `testdata/local/` (not in git); None if absent.
    pub fn local(file: &str) -> Option<Golden> {
        let p = testdata().join("local").join(file);
        let g = Self::try_load(&p);
        if g.is_none() {
            eprintln!(
                "note: {} not found, skipping (see crates/cv/README.md)",
                p.display()
            );
        }
        g
    }

    fn try_load(path: &Path) -> Option<Golden> {
        let b = std::fs::read(path).ok()?;
        assert_eq!(&b[0..4], b"HBG1", "bad magic in {}", path.display());
        let n = u32::from_le_bytes(b[4..8].try_into().unwrap()) as usize;
        let mut p = 8;
        let mut items = BTreeMap::new();
        let mut order = Vec::new();
        let rd_i32 = |p: &mut usize| {
            let v = i32::from_le_bytes(b[*p..*p + 4].try_into().unwrap());
            *p += 4;
            v
        };
        for _ in 0..n {
            let l = u16::from_le_bytes(b[p..p + 2].try_into().unwrap()) as usize;
            p += 2;
            let name = String::from_utf8(b[p..p + l].to_vec()).unwrap();
            p += l;
            let depth = rd_i32(&mut p);
            let rows = rd_i32(&mut p) as usize;
            let cols = rd_i32(&mut p) as usize;
            let ch = rd_i32(&mut p) as usize;
            let esz = match depth {
                0 => 1,
                4 | 5 => 4,
                6 => 8,
                d => panic!("unsupported depth {d}"),
            };
            let len = rows * cols * ch * esz;
            let bytes = b[p..p + len].to_vec();
            p += len;
            order.push(name.clone());
            items.insert(
                name,
                Entry {
                    depth,
                    rows,
                    cols,
                    ch,
                    bytes,
                },
            );
        }
        Some(Golden {
            name: path.file_name().unwrap().to_string_lossy().into_owned(),
            items,
            order,
        })
    }

    pub fn entry(&self, name: &str) -> &Entry {
        self.items
            .get(name)
            .unwrap_or_else(|| panic!("{}: no item {name}", self.name))
    }

    pub fn u8(&self, name: &str) -> Mat<u8> {
        let e = self.entry(name);
        assert_eq!(e.depth, 0, "{name}: not u8");
        Mat::from_vec(e.rows, e.cols, e.ch, e.bytes.clone())
    }
    pub fn f32(&self, name: &str) -> Mat<f32> {
        let e = self.entry(name);
        assert_eq!(e.depth, 5, "{name}: not f32");
        Mat::from_vec(
            e.rows,
            e.cols,
            e.ch,
            e.bytes
                .chunks_exact(4)
                .map(|c| f32::from_le_bytes(c.try_into().unwrap()))
                .collect(),
        )
    }
    pub fn f64(&self, name: &str) -> Mat<f64> {
        let e = self.entry(name);
        assert_eq!(e.depth, 6, "{name}: not f64");
        Mat::from_vec(
            e.rows,
            e.cols,
            e.ch,
            e.bytes
                .chunks_exact(8)
                .map(|c| f64::from_le_bytes(c.try_into().unwrap()))
                .collect(),
        )
    }
    pub fn i32(&self, name: &str) -> Mat<i32> {
        let e = self.entry(name);
        assert_eq!(e.depth, 4, "{name}: not i32");
        Mat::from_vec(
            e.rows,
            e.cols,
            e.ch,
            e.bytes
                .chunks_exact(4)
                .map(|c| i32::from_le_bytes(c.try_into().unwrap()))
                .collect(),
        )
    }
    pub fn names(&self, prefix: &str) -> Vec<String> {
        self.order
            .iter()
            .filter(|n| n.starts_with(prefix))
            .cloned()
            .collect()
    }
}

/// Collects per-case results and prints a table.
#[derive(Default)]
pub struct Report {
    pub rows: Vec<(String, f64, usize, usize, bool)>,
}

impl Report {
    /// Records a comparison; `tol` is the allowed abs diff (relative for floats via `rel`).
    pub fn cmp<T: Elem>(
        &mut self,
        case: &str,
        got: &Mat<T>,
        want: &Mat<T>,
        tol_abs: f64,
        tol_rel: f64,
    ) {
        assert!(
            got.same_shape(want),
            "{case}: shape {}x{}x{} != expected {}x{}x{}",
            got.rows(),
            got.cols(),
            got.channels(),
            want.rows(),
            want.cols(),
            want.channels()
        );
        let mut max = 0f64;
        let mut ndiff = 0usize;
        let mut ok = true;
        for (&g, &w) in got.data().iter().zip(want.data()) {
            let (g, w) = (g.to_f64(), w.to_f64());
            if (g.is_nan() && w.is_nan()) || g == w {
                continue;
            }
            let d = (g - w).abs();
            if d > 0.0 || g.is_nan() != w.is_nan() {
                ndiff += 1;
                max = max.max(if d.is_nan() { f64::INFINITY } else { d });
            }
            if !(d <= tol_abs || d <= tol_rel * w.abs()) {
                ok = false;
            }
        }
        self.rows
            .push((case.to_string(), max, ndiff, got.data().len(), ok));
    }

    pub fn push(&mut self, case: &str, max: f64, ndiff: usize, total: usize, ok: bool) {
        self.rows.push((case.to_string(), max, ndiff, total, ok));
    }

    /// Prints the table and panics if any case is outside the tolerance.
    pub fn finish(&self, title: &str) {
        println!("== {title}");
        println!(
            "{:<44} {:>10} {:>9} {:>8}",
            "case", "max diff", "% diff", "status"
        );
        let mut bad = Vec::new();
        for (c, m, n, t, ok) in &self.rows {
            let pct = if *t > 0 {
                100.0 * *n as f64 / *t as f64
            } else {
                0.0
            };
            println!(
                "{:<44} {:>10.3e} {:>8.3}% {:>8}",
                c,
                m,
                pct,
                if *ok { "ok" } else { "FAIL" }
            );
            if !ok {
                bad.push(c.clone());
            }
        }
        assert!(
            bad.is_empty(),
            "{title}: {} case(s) outside tolerance: {:?}",
            bad.len(),
            bad
        );
    }
}
