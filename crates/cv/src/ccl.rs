//! `connectedComponentsWithStats` (8-connectivity, CV_32S labels, CCL_DEFAULT).

use crate::mat::{MatI32, MatU8};

/// Statistic columns (OpenCV `CC_STAT_*`).
pub const CC_STAT_LEFT: usize = 0;
pub const CC_STAT_TOP: usize = 1;
pub const CC_STAT_WIDTH: usize = 2;
pub const CC_STAT_HEIGHT: usize = 3;
pub const CC_STAT_AREA: usize = 4;

/// Result of [`connected_components_with_stats`].
#[derive(Clone, Debug, PartialEq)]
pub struct Components {
    /// Number of labels including the background label 0.
    pub n: usize,
    /// Label per pixel.
    pub labels: MatI32,
    /// Per label: left, top, width, height, area.
    pub stats: Vec<[i32; 5]>,
    /// Per label: centroid x, y.
    pub centroids: Vec<[f64; 2]>,
}

/// `cv::connectedComponentsWithStats(src, labels, stats, centroids)` with gocv's defaults
/// (connectivity 8, CV_32S, CCL_DEFAULT = Spaghetti). Non-zero pixels are foreground.
///
/// Label numbering matches OpenCV: Spaghetti scans 2x2 blocks (row pairs, then columns) and
/// numbers the components in the order their first block is visited, so a component's
/// label order is given by the smallest (y/2, x/2) over its pixels. Label 0 is the
/// background (its stats cover all zero pixels).
pub fn connected_components_with_stats(src: &MatU8) -> Components {
    assert_eq!(
        src.channels(),
        1,
        "connected components: 1-channel image expected"
    );
    let (h, w) = (src.rows(), src.cols());
    let px = src.data();
    // union-find over pixel indices
    let n = h * w;
    let mut parent: Vec<u32> = (0..n as u32).collect();
    fn find(p: &mut [u32], mut i: u32) -> u32 {
        while p[i as usize] != i {
            p[i as usize] = p[p[i as usize] as usize];
            i = p[i as usize];
        }
        i
    }
    let union = |p: &mut Vec<u32>, a: u32, b: u32| {
        let ra = find(p, a);
        let rb = find(p, b);
        if ra != rb {
            let (lo, hi) = if ra < rb { (ra, rb) } else { (rb, ra) };
            p[hi as usize] = lo;
        }
    };
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            if px[i] == 0 {
                continue;
            }
            if x > 0 && px[i - 1] != 0 {
                union(&mut parent, i as u32, (i - 1) as u32);
            }
            if y > 0 {
                let up = i - w;
                if px[up] != 0 {
                    union(&mut parent, i as u32, up as u32);
                }
                if x > 0 && px[up - 1] != 0 {
                    union(&mut parent, i as u32, (up - 1) as u32);
                }
                if x + 1 < w && px[up + 1] != 0 {
                    union(&mut parent, i as u32, (up + 1) as u32);
                }
            }
        }
    }
    // order components by their first 2x2 block in block-scan order
    let mut key_of_root: std::collections::HashMap<u32, (usize, usize)> =
        std::collections::HashMap::new();
    let mut roots = vec![u32::MAX; n];
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            if px[i] == 0 {
                continue;
            }
            let r = find(&mut parent, i as u32);
            roots[i] = r;
            let key = (y / 2, x / 2);
            key_of_root
                .entry(r)
                .and_modify(|k| *k = (*k).min(key))
                .or_insert(key);
        }
    }
    let mut comps: Vec<(u32, (usize, usize))> = key_of_root.into_iter().collect();
    comps.sort_by_key(|&(_, k)| k);
    let mut label_of_root = std::collections::HashMap::new();
    for (l, (r, _)) in comps.iter().enumerate() {
        label_of_root.insert(*r, (l + 1) as i32);
    }
    let nlabels = comps.len() + 1;
    let mut labels = MatI32::new(h, w, 1);
    let mut st: Vec<[i32; 5]> = vec![[i32::MAX, i32::MAX, i32::MIN, i32::MIN, 0]; nlabels];
    let mut integ: Vec<[u64; 2]> = vec![[0, 0]; nlabels];
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let l = if px[i] == 0 {
                0
            } else {
                label_of_root[&roots[i]]
            };
            labels.data_mut()[i] = l;
            let s = &mut st[l as usize];
            s[CC_STAT_LEFT] = s[CC_STAT_LEFT].min(x as i32);
            s[CC_STAT_WIDTH] = s[CC_STAT_WIDTH].max(x as i32);
            s[CC_STAT_TOP] = s[CC_STAT_TOP].min(y as i32);
            s[CC_STAT_HEIGHT] = s[CC_STAT_HEIGHT].max(y as i32);
            s[CC_STAT_AREA] += 1;
            integ[l as usize][0] += x as u64;
            integ[l as usize][1] += y as u64;
        }
    }
    let mut cents = vec![[0f64; 2]; nlabels];
    for l in 0..nlabels {
        let s = &mut st[l];
        let area = s[CC_STAT_AREA] as u32 as f64;
        if area > 0.0 {
            s[CC_STAT_WIDTH] = s[CC_STAT_WIDTH] - s[CC_STAT_LEFT] + 1;
            s[CC_STAT_HEIGHT] = s[CC_STAT_HEIGHT] - s[CC_STAT_TOP] + 1;
            cents[l] = [integ[l][0] as f64 / area, integ[l][1] as f64 / area];
        } else {
            s[CC_STAT_WIDTH] = 0;
            s[CC_STAT_HEIGHT] = 0;
            s[CC_STAT_LEFT] = -1;
            cents[l] = [f64::NAN, f64::NAN];
        }
    }
    Components {
        n: nlabels,
        labels,
        stats: st,
        centroids: cents,
    }
}
