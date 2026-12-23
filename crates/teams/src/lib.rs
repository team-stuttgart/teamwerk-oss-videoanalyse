//! Groups people by jersey colour (k-means over torso and shorts colour) and maps the
//! groups to roles via teams.json, which the user writes once per video. No OpenCV.
//! Port of internal/teams.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use anyhow::Result;
use serde::{Deserialize, Serialize};

use hb_mathrand::Rand;
use hb_usererr::user_err;

// Roles.
pub const HOME: &str = "heim";
pub const GUEST: &str = "gast";
pub const GK_HOME: &str = "tw_heim";
pub const GK_GUEST: &str = "tw_gast";
pub const REFEREE: &str = "schiri";
pub const OTHER: &str = "verwerfen";
pub const UNKNOWN: &str = "unbekannt";
pub(crate) const N_FEATURES: usize = 5;

/// Roles in display order.
pub const ROLES: &[&str] = &[HOME, GUEST, GK_HOME, GK_GUEST, REFEREE, OTHER];

/// TeamOf maps a role to its team side ("heim"/"gast") or "".
pub fn team_of(role: &str) -> &'static str {
    match role {
        HOME | GK_HOME => HOME,
        GUEST | GK_GUEST => GUEST,
        _ => "",
    }
}

/// Feature of one person: torso L (half weight), a, b; shorts a, b (half weight).
pub type Feature = [f64; N_FEATURES];

/// MakeFeature builds the feature from Lab means (OpenCV 8 bit scale).
pub fn make_feature(torso: [f64; 3], shorts: [f64; 3]) -> Feature {
    [torso[0] * 0.5, torso[1], torso[2], shorts[1] * 0.5, shorts[2] * 0.5]
}

pub(crate) fn dist2(a: &Feature, b: &Feature) -> f64 {
    let mut s = 0.0;
    for i in 0..N_FEATURES {
        s += (a[i] - b[i]) * (a[i] - b[i]);
    }
    s
}

/// Model is the clustering result plus the user's role assignment.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Model {
    #[serde(default)]
    pub format_version: i64,
    #[serde(default, serialize_with = "hb_gocompat::nil_if_empty", deserialize_with = "hb_gocompat::null_as_empty")]
    pub centers: Vec<Vec<f64>>,
    /// per centre; "" = not yet assigned
    #[serde(default, deserialize_with = "hb_gocompat::null_as_empty")]
    pub roles: Vec<String>,
    /// GroupOf maps each centre to its colour group as the user sees it (several centres
    /// may form one group: merged groups, or single people moved to another group in the
    /// viewer); missing = every centre is its own group.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group_of: Option<Vec<usize>>,
    /// Appearance: Re-ID embeddings of example people per centre; with their colour they
    /// decide the role of each person (see Classifier).
    #[serde(default, skip_serializing_if = "Vec::is_empty", deserialize_with = "hb_gocompat::null_as_empty")]
    pub appearance: Vec<Exemplar>,
}

/// KMeans clusters the features into k groups (k-means++, fixed seed, 30 iterations).
/// Returns an empty Vec (Go: nil) for no features.
pub fn kmeans(fs: &[Feature], k: usize, seed: i64) -> Vec<Vec<f64>> {
    let mut rng = Rand::new(seed);
    if fs.is_empty() {
        return Vec::new();
    }
    let mut centers: Vec<Feature> = vec![fs[rng.intn(fs.len() as i64) as usize]];
    let mut d = vec![0.0; fs.len()];
    while centers.len() < k {
        let mut sum = 0.0;
        for (i, f) in fs.iter().enumerate() {
            d[i] = f64::INFINITY;
            for c in &centers {
                d[i] = d[i].min(dist2(f, c));
            }
            sum += d[i];
        }
        let mut r = rng.float64() * sum;
        let mut i = 0;
        while i < fs.len() - 1 && r > d[i] {
            r -= d[i];
            i += 1;
        }
        centers.push(fs[i]);
    }
    let mut assign = vec![0usize; fs.len()];
    for _ in 0..30 {
        for (i, f) in fs.iter().enumerate() {
            assign[i] = nearest(&centers, f);
        }
        let mut sums = vec![[0.0f64; N_FEATURES]; k];
        let mut cnt = vec![0i64; k];
        for (i, f) in fs.iter().enumerate() {
            for j in 0..N_FEATURES {
                sums[assign[i]][j] += f[j];
            }
            cnt[assign[i]] += 1;
        }
        for c in 0..centers.len() {
            if cnt[c] == 0 {
                continue;
            }
            for j in 0..N_FEATURES {
                centers[c][j] = sums[c][j] / cnt[c] as f64;
            }
        }
    }
    // Largest groups first (stable numbering for the user).
    let mut cnt = vec![0i64; k];
    for (i, f) in fs.iter().enumerate() {
        assign[i] = nearest(&centers, f);
        cnt[assign[i]] += 1;
    }
    let mut idx: Vec<usize> = (0..k).collect();
    hb_gocompat::sort::slice(&mut idx, |&a, &b| cnt[a] > cnt[b]);
    idx.iter().map(|&j| centers[j].to_vec()).collect()
}

/// nearest centre; on a tie the later one wins (centres added in the viewer come last and
/// override what was there).
fn nearest(centers: &[Feature], f: &Feature) -> usize {
    let (mut best, mut bd) = (0, f64::INFINITY);
    for (i, c) in centers.iter().enumerate() {
        let d = dist2(f, c);
        if d <= bd {
            best = i;
            bd = d;
        }
    }
    best
}

pub(crate) fn feature_of(c: &[f64]) -> Feature {
    let mut x = [0.0; N_FEATURES];
    let n = c.len().min(N_FEATURES);
    x[..n].copy_from_slice(&c[..n]);
    x
}

impl Model {
    /// Group of a centre.
    pub fn group(&self, c: usize) -> usize {
        match &self.group_of {
            Some(g) if g.len() == self.centers.len() => g[c],
            _ => c,
        }
    }

    /// Groups is the number of colour groups.
    pub fn groups(&self) -> usize {
        (0..self.centers.len()).map(|c| self.group(c) + 1).max().unwrap_or(0)
    }

    /// Assign returns the group of a feature and how borderline it is: the distance to its
    /// own group's nearest centre over the distance to the nearest centre of another group
    /// (near 1 = could as well belong to the other group).
    pub fn assign(&self, f: &Feature) -> (usize, f64) {
        let (mut own, mut other) = (f64::INFINITY, f64::INFINITY);
        let mut best = 0;
        for (c, cc) in self.centers.iter().enumerate() {
            let d = dist2(f, &feature_of(cc));
            if d <= own {
                // tie: the later centre wins, as in nearest
                own = d;
                best = c;
            }
        }
        let g = self.group(best);
        for (c, cc) in self.centers.iter().enumerate() {
            if self.group(c) == g {
                continue;
            }
            other = other.min(dist2(f, &feature_of(cc)));
        }
        if other.is_infinite() || other == 0.0 {
            return (g, 0.0);
        }
        (g, (own / other).sqrt())
    }

    /// GroupOfRole is the group of the centre of role nearest to f (None if the role has
    /// none): where a person whose role the look decided belongs on the colour screen.
    pub fn group_of_role(&self, f: &Feature, role: &str) -> Option<usize> {
        let (mut best, mut bd) = (None, f64::INFINITY);
        for (c, cc) in self.centers.iter().enumerate() {
            if self.roles.get(c).map(|r| r.as_str()) != Some(role) {
                continue;
            }
            let d = dist2(f, &feature_of(cc));
            if d < bd {
                best = Some(c);
                bd = d;
            }
        }
        best.map(|c| self.group(c))
    }

    /// Cluster returns the nearest centre of a feature.
    pub fn cluster(&self, f: &Feature) -> usize {
        let cs: Vec<Feature> = self
            .centers
            .iter()
            .map(|c| {
                let mut x = [0.0; N_FEATURES];
                let n = c.len().min(N_FEATURES);
                x[..n].copy_from_slice(&c[..n]);
                x
            })
            .collect();
        nearest(&cs, f)
    }

    /// Role of a feature ("" if the cluster has no role yet).
    pub fn role(&self, f: &Feature) -> &str {
        &self.roles[self.cluster(f)]
    }

    /// Complete reports whether every cluster has a role.
    pub fn complete(&self) -> bool {
        !self.roles.iter().any(|r| r.is_empty()) && !self.roles.is_empty()
    }

    /// Save writes teams.json.
    pub fn save(&self, path: impl AsRef<Path>) -> Result<()> {
        let mut b = hb_gocompat::json_marshal_indent(self, " ")?;
        b.push(b'\n');
        fs::write(path, b)?;
        Ok(())
    }
}

/// Go's `%v` of a string slice: [a b c].
fn go_list(xs: &[&str]) -> String {
    format!("[{}]", xs.join(" "))
}

/// Load reads teams.json; None if it does not exist.
pub fn load(path: impl AsRef<Path>) -> Result<Option<Model>> {
    let path = path.as_ref();
    let b = match fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let m: Model = serde_json::from_slice(&b).map_err(|e| user_err!("{}: {}", path.display(), e))?;
    let n = m.centers.len();
    if m.roles.len() != n {
        return Err(user_err!("{}: {} Rollen für {} Farbzentren", path.display(), m.roles.len(), n));
    }
    if let Some(g) = &m.group_of {
        if g.len() != n {
            return Err(user_err!("{}: group_of hat {} Einträge für {} Farbzentren", path.display(), g.len(), n));
        }
        if let Some(bad) = g.iter().find(|&&x| x >= n) {
            return Err(user_err!("{}: ungültige Gruppe {} in group_of", path.display(), bad));
        }
    }
    if let Some(e) = m.appearance.iter().find(|e| e.center < 0 || e.center as usize >= n) {
        return Err(user_err!("{}: ungültiges Farbzentrum {} in appearance", path.display(), e.center));
    }
    for r in &m.roles {
        if !r.is_empty() && !ROLES.contains(&r.as_str()) {
            return Err(user_err!(
                "{}: unbekannte Rolle {} (erlaubt: {})",
                path.display(),
                hb_gocompat::quote(r),
                go_list(ROLES)
            ));
        }
    }
    Ok(Some(m))
}

/// Vote returns the majority role of a list of roles (weights per entry) and its share.
pub fn vote<S: AsRef<str>>(roles: &[S], weights: &[f64]) -> (String, f64) {
    let mut sum: BTreeMap<&str, f64> = BTreeMap::new();
    let mut total = 0.0;
    for (i, r) in roles.iter().enumerate() {
        let r = r.as_ref();
        if r.is_empty() {
            continue;
        }
        *sum.entry(r).or_insert(0.0) += weights[i];
        total += weights[i];
    }
    let (mut best, mut bw) = (UNKNOWN, 0.0);
    for (&r, &w) in &sum {
        if w > bw || (w == bw && r < best) {
            best = r;
            bw = w;
        }
    }
    if total == 0.0 {
        return (UNKNOWN.into(), 0.0);
    }
    (best.into(), bw / total)
}

mod appearance;
mod propose;

pub use appearance::{CLEAN_K, CLEAN_SHARE, Classifier, Exemplar, LOOK_WEIGHT, MIN_EXEMPLARS, VOTERS};
pub use propose::{GroupStats, KnownTeam, Suggestion, color_name, lab_to_rgb, propose, rgb_to_lab};

#[cfg(test)]
mod tests;
