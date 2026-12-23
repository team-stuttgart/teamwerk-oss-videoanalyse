//! Role of a person by colour and look together. Port of internal/teams/appearance.go.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use hb_detections::{cosine_distance, decode_embedding};

use crate::{Feature, Model, dist2, feature_of};

/// Exemplar is the appearance (Re-ID embedding) of one example person of a colour centre:
/// from the example images of the colour screen. Hand = an image the user moved there.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Exemplar {
    pub center: i64,
    /// hb_detections::encode_embedding
    pub emb: String,
    #[serde(default, skip_serializing_if = "hb_gocompat::is_false")]
    pub hand: bool,
}

/// MinExemplars a role needs to take part.
pub const MIN_EXEMPLARS: usize = 3;
/// LookWeight: weight of the look distance (1 - cosine similarity, 0…2) against the colour
/// distance (feature units): 0.1 less similarity counts like 3 colour units.
pub const LOOK_WEIGHT: f64 = 30.0;
/// Voters: the exemplars nearest in colour and look that vote on the role.
pub const VOTERS: usize = 5;
/// CleanK: an exemplar from the cards (not moved by hand) is dropped if most of its CleanK
/// most similar exemplars belong to one other role (at least CleanShare of them): the cards
/// show colour groups, and a colour group may hold people of another role (a guest player
/// in the officials' black); as exemplars they would pull look-alikes the wrong way.
pub const CLEAN_K: usize = 9;
pub const CLEAN_SHARE: f64 = 0.6;

#[derive(Debug, Clone)]
pub(crate) struct ExemplarData {
    pub(crate) role: String,
    pub(crate) emb: Vec<f32>,
    pub(crate) hand: bool,
    /// colour of its centre
    pub(crate) f: Feature,
}

/// Classifier decides the role of a person by the example people most like it, in colour
/// and look together: the exemplars of teams.json (people of the colour screen's cards and
/// those the user moved by hand), each with the colour of its centre and its Re-ID
/// embedding. The k nearest exemplars vote. Colour alone mixes up roles whose colours come
/// close (a dark red jersey with a white number measures nearly as grey as the referee's
/// shirt), and a single moved person, as a colour centre of its own, pulls everyone nearest
/// to it; the look tells them apart. Measured on the hand-labelled examples of a game: 96 %
/// right against 84 % by colour centres.
#[derive(Debug, Clone)]
pub struct Classifier<'a> {
    ex: Vec<ExemplarData>,
    model: &'a Model,
}

impl Model {
    /// NewClassifier returns None if not every centre has a role or fewer than two roles
    /// have enough exemplars: then the colour alone decides.
    pub fn new_classifier(&self) -> Option<Classifier<'_>> {
        if !self.complete() {
            return None;
        }
        let mut ex = Vec::new();
        for e in &self.appearance {
            if e.center < 0 || e.center as usize >= self.centers.len() {
                continue;
            }
            let c = e.center as usize;
            if self.centers[c].len() != crate::N_FEATURES {
                continue;
            }
            if let Some(v) = decode_embedding(&e.emb) {
                ex.push(ExemplarData {
                    role: self.roles[c].clone(),
                    emb: v,
                    hand: e.hand,
                    f: feature_of(&self.centers[c]),
                });
            }
        }
        let ex = clean_exemplars(ex);
        let mut per: BTreeMap<&str, usize> = BTreeMap::new();
        for e in &ex {
            *per.entry(e.role.as_str()).or_default() += 1;
        }
        if per.values().filter(|&&c| c >= MIN_EXEMPLARS).count() < 2 {
            return None;
        }
        Some(Classifier { ex, model: self })
    }
}

impl Classifier<'_> {
    /// Exemplars per role (for the report).
    pub fn exemplars(&self) -> BTreeMap<String, usize> {
        let mut out = BTreeMap::new();
        for e in &self.ex {
            *out.entry(e.role.clone()).or_default() += 1;
        }
        out
    }

    /// Role of a person; without an embedding by colour alone (Model::role).
    pub fn role(&self, f: &Feature, emb: Option<&[f32]>) -> String {
        let Some(emb) = emb else { return self.model.role(f).to_string() };
        let mut cs: Vec<(f64, &str)> = self
            .ex
            .iter()
            .map(|e| (dist2(f, &e.f).sqrt() + LOOK_WEIGHT * cosine_distance(emb, &e.emb), e.role.as_str()))
            .collect();
        cs.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        let k = VOTERS.min(cs.len());
        let mut votes: BTreeMap<&str, usize> = BTreeMap::new();
        for x in &cs[..k] {
            *votes.entry(x.1).or_default() += 1;
        }
        // most votes; on a tie the role of the nearer exemplar
        let mut best = cs[0].1;
        for x in &cs[..k] {
            if votes[x.1] > votes[best] {
                best = x.1;
            }
        }
        best.to_string()
    }
}

/// clean_exemplars drops the exemplars from the cards that look like another role (see
/// CLEAN_K).
pub(crate) fn clean_exemplars(ex: Vec<ExemplarData>) -> Vec<ExemplarData> {
    if ex.len() <= CLEAN_K {
        return ex;
    }
    let mut keep = vec![true; ex.len()];
    for (i, e) in ex.iter().enumerate() {
        if e.hand {
            continue;
        }
        let mut nbs: Vec<(f64, &str)> = ex
            .iter()
            .enumerate()
            .filter(|&(j, _)| j != i)
            .map(|(_, o)| (1.0 - cosine_distance(&e.emb, &o.emb), o.role.as_str()))
            .collect();
        nbs.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        let mut votes: BTreeMap<&str, usize> = BTreeMap::new();
        for n in &nbs[..CLEAN_K] {
            *votes.entry(n.1).or_default() += 1;
        }
        if votes.iter().any(|(r, &n)| *r != e.role && n as f64 >= CLEAN_SHARE * CLEAN_K as f64) {
            keep[i] = false;
        }
    }
    ex.into_iter().zip(keep).filter(|(_, k)| *k).map(|(e, _)| e).collect()
}
