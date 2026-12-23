//! The store of court point assignments (annotations.json) edited in `hb annotate` and
//! filled by `hb propose`. Port of internal/annotations.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use anyhow::{Result, anyhow};
use serde::{Deserialize, Serialize};

pub const FORMAT_VERSION: i64 = 1;

/// The click distance (px) within which an existing point is hit.
pub const FIND_NEAR_RADIUS: f64 = 7.0;

/// Assigns a catalogue point to a pixel of a keyframe.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Annotation {
    pub name: String,
    pub frame: i64,
    pub u: f64,
    pub v: f64,
    pub control: bool,
    /// suggested by `hb propose`, not yet confirmed by the user
    pub proposed: bool,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct File {
    format_version: i64,
    #[serde(deserialize_with = "hb_null_as_empty")]
    annotations: Vec<Annotation>,
}

fn hb_null_as_empty<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<Annotation>, D::Error> {
    Ok(Option::<Vec<Annotation>>::deserialize(d)?.unwrap_or_default())
}

/// All annotations of a run. Index-returning lookups use None for "not found".
#[derive(Debug, Clone, Default)]
pub struct Store {
    pub path: PathBuf,
    pub items: Vec<Annotation>,
}

/// Reads the store (an absent file gives an empty store).
pub fn load(path: impl AsRef<Path>) -> Result<Store> {
    let path = path.as_ref();
    let mut s = Store { path: path.to_path_buf(), items: Vec::new() };
    let data = match fs::read(path) {
        Ok(d) => d,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(s),
        Err(e) => return Err(e.into()),
    };
    let f: File = serde_json::from_slice(&data).map_err(|e| anyhow!("{}: {}", path.display(), e))?;
    s.items = f.annotations;
    Ok(s)
}

impl Store {
    pub fn save(&self) -> Result<()> {
        hb_rundir::write_json(&self.path, &File { format_version: FORMAT_VERSION, annotations: self.items.clone() })
    }

    /// The indices of the annotations in a frame.
    pub fn for_frame(&self, frame: i64) -> Vec<usize> {
        self.items.iter().enumerate().filter(|(_, a)| a.frame == frame).map(|(i, _)| i).collect()
    }

    /// The index of point name in frame.
    pub fn find(&self, name: &str, frame: i64) -> Option<usize> {
        self.items.iter().position(|a| a.name == name && a.frame == frame)
    }

    /// The index of the nearest annotation in frame within radius px.
    pub fn find_near(&self, frame: i64, u: f64, v: f64, radius: f64) -> Option<usize> {
        let (mut best, mut best_d) = (None, radius);
        for i in self.for_frame(frame) {
            let d = (self.items[i].u - u).hypot(self.items[i].v - v);
            if d <= best_d {
                best = Some(i);
                best_d = d;
            }
        }
        best
    }

    /// Assigns name in frame (replacing an existing assignment of the same point there)
    /// and saves. Returns the index.
    pub fn set(&mut self, name: &str, frame: i64, u: f64, v: f64) -> Result<usize> {
        if hb_court::by_name(name).is_none() {
            return Err(anyhow!("unbekannter Feldpunkt: {name}"));
        }
        let i = match self.find(name, frame) {
            None => {
                self.items.push(Annotation { name: name.to_string(), frame, u, v, ..Default::default() });
                self.items.len() - 1
            }
            Some(i) => {
                self.items[i].u = u;
                self.items[i].v = v;
                self.items[i].proposed = false;
                i
            }
        };
        self.save()?;
        Ok(i)
    }

    /// Moves a point; the final move (save = true) also confirms a proposal.
    pub fn move_to(&mut self, i: usize, u: f64, v: f64, save: bool) -> Result<()> {
        self.items[i].u = u;
        self.items[i].v = v;
        if !save {
            return Ok(());
        }
        self.items[i].proposed = false;
        self.save()
    }

    pub fn confirm(&mut self, i: usize) -> Result<()> {
        self.items[i].proposed = false;
        self.save()
    }

    /// All annotations that are not open proposals.
    pub fn confirmed(&self) -> Vec<Annotation> {
        self.items.iter().filter(|a| !a.proposed).cloned().collect()
    }

    pub fn delete(&mut self, i: usize) -> Result<()> {
        self.items.remove(i);
        self.save()
    }

    pub fn toggle_control(&mut self, i: usize) -> Result<()> {
        self.items[i].control = !self.items[i].control;
        self.save()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hb-ann-{}-{}", name, std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn a(name: &str, frame: i64, u: f64, v: f64) -> Annotation {
        Annotation { name: name.into(), frame, u, v, ..Default::default() }
    }

    #[test]
    fn store_persists_moves_and_deletes() {
        let d = tmp("pmd");
        let p = d.join("annotations.json");
        let mut s = load(&p).unwrap();
        for x in [
            a("pfosten_links_nah_unten", 120, 100.0, 200.0),
            a("7m_links", 120, 300.0, 400.0),
            a("7m_links", 240, 310.0, 410.0), // same point in another keyframe
            a("7m_links", 120, 301.0, 401.0), // replace within the same keyframe
        ] {
            s.set(&x.name, x.frame, x.u, x.v).unwrap();
        }
        assert_eq!(s.items.len(), 3);
        let mut s2 = load(&p).unwrap();
        let want =
            [a("pfosten_links_nah_unten", 120, 100.0, 200.0), a("7m_links", 120, 301.0, 401.0), a("7m_links", 240, 310.0, 410.0)];
        for (i, w) in want.iter().enumerate() {
            assert_eq!(&s2.items[i], w, "item {i}");
        }
        let i = s2.find_near(120, 103.0, 198.0, FIND_NEAR_RADIUS).expect("find near");
        assert_eq!(s2.items[i].name, "pfosten_links_nah_unten");
        assert!(s2.find_near(120, 130.0, 198.0, FIND_NEAR_RADIUS).is_none(), "found a point beyond the radius");
        s2.move_to(i, 105.5, 199.5, true).unwrap();
        let j = s2.find("7m_links", 240).unwrap();
        s2.toggle_control(j).unwrap();
        let j = s2.find("7m_links", 120).unwrap();
        s2.delete(j).unwrap();
        let s3 = load(&p).unwrap();
        let want = [a("pfosten_links_nah_unten", 120, 105.5, 199.5), Annotation { control: true, ..a("7m_links", 240, 310.0, 410.0) }];
        assert!(s3.items.len() == 2 && s3.items[0] == want[0] && s3.items[1] == want[1], "{:?}", s3.items);
        let mut s3 = s3;
        assert!(s3.set("gibt_es_nicht", 1, 0.0, 0.0).is_err(), "unknown point accepted");
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn proposals_are_confirmed_by_move_or_confirm() {
        let d = tmp("prop");
        let p = d.join("a.json");
        let mut s = load(&p).unwrap();
        s.items = vec![
            Annotation { proposed: true, ..a("7m_links", 1, 10.0, 10.0) },
            Annotation { proposed: true, ..a("4m_links", 1, 50.0, 50.0) },
        ];
        s.save().unwrap();
        s.move_to(0, 12.0, 11.0, false).unwrap();
        assert!(s.items[0].proposed, "intermediate move confirmed the proposal");
        s.move_to(0, 12.0, 11.0, true).unwrap();
        s.confirm(1).unwrap();
        for x in load(&p).unwrap().items {
            assert!(!x.proposed, "{x:?} still proposed");
        }
        assert_eq!(s.confirmed().len(), 2);
        fs::remove_dir_all(&d).unwrap();
    }
}
