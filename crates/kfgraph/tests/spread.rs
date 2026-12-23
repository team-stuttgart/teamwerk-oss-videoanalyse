//! Port of TestSpreadSubsetCoversTheImage (internal/kfgraph/kfgraph_test.go; the test
//! uses synth.RNG, so it lives here as an integration test).

#[test]
fn spread_subset_covers_the_image() {
    let mut rng = hb_synth::rng(1);
    let mut pts = Vec::new();
    for _ in 0..500 {
        // dense cluster
        let x = 10.0 + 20.0 * rng.float64();
        let y = 10.0 + 20.0 * rng.float64();
        pts.push([x, y]);
    }
    for _ in 0..20 {
        // sparse, spread out
        let x = 100.0 + 1100.0 * rng.float64();
        let y = 100.0 + 600.0 * rng.float64();
        pts.push([x, y]);
    }
    let idx = hb_kfgraph::spread_subset(&pts, 30, &mut rng);
    assert_eq!(idx.len(), 30);
    let far = idx.iter().filter(|&&i| pts[i][0] >= 100.0).count();
    assert!(far >= 15, "only {far} of the spread-out points chosen");
}
