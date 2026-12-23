use std::collections::BTreeMap;

use anyhow::Result;
use hb_usererr::user_err;
use serde::Serialize;

use crate::Command;

pub fn register(m: &mut BTreeMap<&'static str, Command>) {
    m.insert("court", Command { help: "Feldpunkt-Katalog und Feldlinien als JSON (für den Viewer)", run });
}

#[derive(Serialize)]
struct Point {
    name: String,
    label: String,
    xyz: [f64; 3],
}

#[derive(Serialize)]
struct Group {
    name: String,
    lines: Vec<Vec<[f64; 3]>>,
}

#[derive(Serialize)]
struct Out {
    points: Vec<Point>,
    lines: Vec<Group>,
}

fn run(args: &[String]) -> Result<()> {
    if !args.is_empty() {
        return Err(user_err!("Aufruf: hb court"));
    }
    let mut out = Out { points: Vec::new(), lines: Vec::new() };
    for p in hb_court::CATALOG.iter() {
        out.points.push(Point { name: p.name.clone(), label: p.label.clone(), xyz: p.xyz });
    }
    for g in hb_court::lines() {
        out.lines.push(Group { name: g.name.to_string(), lines: g.lines.iter().map(|l| l.to_vec()).collect() });
    }
    println!("{}", String::from_utf8_lossy(&hb_library::marshal_indent(&out)));
    Ok(())
}
