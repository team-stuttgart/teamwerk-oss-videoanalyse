//! Input and result types of the number assignment (assign_global) and shared helpers.

use std::collections::HashMap;

/// NPoint is one position of a track.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NPoint {
    pub time_s: f64,
    pub x: f64,
    pub y: f64,
    /// appearance embedding, None = unknown
    pub emb: Option<Vec<f32>>,
}

/// NReading is a number reading of a track.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct NReading {
    pub time_s: f64,
    pub number: i64,
    pub p: f64,
    /// from the match report, not from the camera
    pub anchor: bool,
    /// set by hand in the viewer: fixes the number of its piece
    pub hand: bool,
}

/// NTrack is the input per track.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NTrack {
    pub id: i64,
    /// "heim" / "gast"; other tracks are ignored
    pub team: String,
    pub points: Vec<NPoint>,
    pub readings: Vec<NReading>,
}

/// NResult: number per track point, plus counts.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NResult {
    /// track id -> number per point (0 = unknown)
    pub point_number: HashMap<i64, Vec<i64>>,
    /// track id -> piece index per point (-1 = in no piece)
    pub point_piece: HashMap<i64, Vec<i64>>,
    /// track pieces
    pub sections: i64,
    /// track pieces
    pub identities: i64,
    /// distinct players (team and number) assigned
    pub numbered: i64,
}

pub(crate) fn mean_emb<'a>(pts: impl IntoIterator<Item = &'a NPoint>) -> Option<Vec<f32>> {
    let mut sum: Option<Vec<f64>> = None;
    let mut n = 0;
    for p in pts {
        let Some(e) = &p.emb else { continue };
        let s = sum.get_or_insert_with(|| vec![0.0; e.len()]);
        for (i, &v) in e.iter().enumerate() {
            s[i] += v as f64;
        }
        n += 1;
    }
    if n == 0 {
        return None;
    }
    Some(normalize(&sum.unwrap()))
}

pub(crate) fn normalize(v: &[f64]) -> Vec<f32> {
    let mut n = 0.0;
    for &x in v {
        n += x * x;
    }
    let n = f64::sqrt(n);
    if n == 0.0 {
        return vec![0.0; v.len()];
    }
    v.iter().map(|&x| (x / n) as f32).collect()
}
