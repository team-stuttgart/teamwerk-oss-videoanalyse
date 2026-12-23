//! Builds the keyframe graph of `hb keyframes`: pairwise SIFT rotations are chained along a
//! maximum spanning tree (by inlier count) into initial rotations, and pairs inconsistent
//! with the tree are dropped before the bundle adjustment. Port of internal/kfgraph.

use std::collections::{BTreeMap, HashMap, HashSet};

use hb_bundle::FeatureMatches;
use hb_gorand::Rand;
use hb_la::{M3, Mat3, Vec2};

/// Indices of up to k points, spread over the image (one per 64 px grid cell first).
pub fn spread_subset(pts: &[Vec2], k: usize, rng: &mut Rand) -> Vec<usize> {
    if pts.len() <= k {
        return (0..pts.len()).collect();
    }
    let order = rng.perm(pts.len());
    let mut seen: HashSet<(i64, i64)> = HashSet::new();
    let (mut chosen, mut rest) = (Vec::new(), Vec::new());
    for i in order {
        let cell = ((pts[i][0] / 64.0).floor() as i64, (pts[i][1] / 64.0).floor() as i64);
        if !seen.insert(cell) {
            rest.push(i);
            continue;
        }
        chosen.push(i);
    }
    if chosen.len() >= k {
        rng.shuffle_slice(&mut chosen);
        chosen.truncate(k);
        return chosen;
    }
    rng.shuffle_slice(&mut rest);
    let need = k - chosen.len();
    chosen.extend_from_slice(&rest[..need]);
    chosen
}

/// The rotation estimate between keyframes i < j (ray_J = R ray_I) with its inlier matches.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Pair {
    pub i: usize,
    pub j: usize,
    pub r: Mat3,
    pub n_inliers: i64,
    pub pa: Vec<Vec2>,
    pub pb: Vec<Vec2>,
}

/// Statistics of the graph construction (keyframes.json "matching").
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Stats {
    pub pairs: usize,
    pub pairs_dropped: usize,
    pub unconnected: usize,
}

/// Result of build. Keyframe indices in `matches` refer to positions in `kept`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BuildResult {
    /// initial rotations of the kept keyframes
    pub rotations: Vec<Mat3>,
    /// index (in kept) of the root keyframe
    pub root: usize,
    pub matches: FeatureMatches,
    /// original indices of the kept keyframes (sorted)
    pub kept: Vec<usize>,
    pub stats: Stats,
}

/// Chains the pair rotations along a maximum spanning tree from the keyframe with the
/// most pairs; root_r gives the root's initial rotation. Keyframes not connected to the
/// root are dropped, as are pairs that deviate from the tree by more than consistency_deg
/// (e.g. repeated banner patterns).
pub fn build(n: usize, pairs: &[Pair], root_r: impl Fn(usize) -> Mat3, consistency_deg: f64) -> BuildResult {
    // Maximum spanning forest (Kruskal on descending inlier counts).
    let mut order: Vec<usize> = (0..pairs.len()).collect();
    order.sort_by(|&a, &b| pairs[b].n_inliers.cmp(&pairs[a].n_inliers)); // stable
    let mut parent: Vec<usize> = (0..n).collect();
    fn find(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n]; // tree edges as pair indices
    let mut degree = vec![0usize; n];
    for &pi in &order {
        let p = &pairs[pi];
        degree[p.i] += 1;
        degree[p.j] += 1;
        let (a, b) = (find(&mut parent, p.i), find(&mut parent, p.j));
        if a != b {
            parent[a] = b;
            adj[p.i].push(pi);
            adj[p.j].push(pi);
        }
    }
    let mut root = 0;
    for i in 0..n {
        if degree[i] > degree[root] {
            root = i;
        }
    }
    let mut rot: BTreeMap<usize, Mat3> = BTreeMap::new();
    rot.insert(root, root_r(root));
    let mut stack = vec![root];
    while let Some(i) = stack.pop() {
        for &pi in &adj[i] {
            let p = &pairs[pi];
            let j = if p.j == i { p.i } else { p.j };
            if rot.contains_key(&j) {
                continue;
            }
            let ri = rot[&i];
            let rj = if p.i == i { p.r.mul(&ri) } else { p.r.t().mul(&ri) };
            rot.insert(j, rj);
            stack.push(j);
        }
    }
    let kept: Vec<usize> = rot.keys().copied().collect(); // sorted
    let remap: HashMap<usize, usize> = kept.iter().enumerate().map(|(new, &old)| (old, new)).collect();
    let mut res = BuildResult {
        root: remap[&root],
        stats: Stats { pairs: pairs.len(), unconnected: n - kept.len(), pairs_dropped: 0 },
        rotations: kept.iter().map(|k| rot[k]).collect(),
        kept,
        matches: FeatureMatches::default(),
    };
    for p in pairs {
        let (Some(ri), Some(rj)) = (rot.get(&p.i), rot.get(&p.j)) else {
            continue;
        };
        if hb_camera::angle_between(&rj.mul(&ri.t()), &p.r) > consistency_deg {
            res.stats.pairs_dropped += 1;
            continue;
        }
        for m in 0..p.pa.len() {
            res.matches.ka.push(remap[&p.i]);
            res.matches.kb.push(remap[&p.j]);
            res.matches.pa.push(p.pa[m]);
            res.matches.pb.push(p.pb[m]);
        }
    }
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_chains_rotations_drops_inconsistent_pairs_and_unconnected_keyframes() {
        let n = 6; // keyframe 5 overlaps with nobody
        let truth: Vec<Mat3> = (0..n).map(|i| hb_camera::matrix_from_pan_tilt_roll(10.0 * i as f64, -15.0, 0.3)).collect();
        let rel = |i: usize, j: usize| truth[j].mul(&truth[i].t());
        let pt = vec![[1.0, 2.0]];
        let mut pairs = Vec::new();
        for i in 0..5 {
            for j in i + 1..(i + 3).min(5) {
                pairs.push(Pair { i, j, r: rel(i, j), n_inliers: 100 - 10 * (j - i) as i64, pa: pt.clone(), pb: pt.clone() });
            }
        }
        // a wrong pair (repeated pattern) with few inliers: not in the tree, dropped as inconsistent
        pairs.push(Pair { i: 0, j: 4, r: hb_la::identity(), n_inliers: 41, pa: pt.clone(), pb: pt.clone() });
        let res = build(n, &pairs, |i| truth[i], 2.0);
        assert!(res.kept.len() == 5 && res.stats.unconnected == 1, "kept {:?}", res.kept);
        for (k, r) in res.rotations.iter().enumerate() {
            let a = hb_camera::angle_between(r, &truth[res.kept[k]]);
            assert!(a <= 1e-9, "keyframe {k} off by {a} deg");
        }
        assert!(res.stats.pairs_dropped == 1 && res.matches.len() == pairs.len() - 1);
    }
}
