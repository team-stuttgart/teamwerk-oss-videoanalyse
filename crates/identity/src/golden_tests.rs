//! Golden cross-check against the Go implementation on the Leonberg fixture: Assign with
//! the jerseys.json readings, AssignGlobal with the input built as players.go does
//! (embeddings via the detection at the foot point). Golden in testdata/local (not in
//! git), dumped by a temporary Go test.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::*;

#[derive(Serialize)]
struct GTl {
    id: i64,
    track: i64,
    team: String,
    from: f64,
    to: f64,
    number: i64,
    source: String,
}

#[derive(Serialize)]
struct Out {
    identities: i64,
    number_at: Vec<i64>,
    numbered: i64,
    point_number: BTreeMap<String, Vec<[i64; 2]>>,
    point_piece: BTreeMap<String, Vec<[i64; 2]>>,
    sections: i64,
    tracklets: Vec<GTl>,
}

#[derive(Deserialize)]
struct JR {
    t: f64,
    n: i64,
    p: f64,
}
#[derive(Deserialize)]
struct JT {
    track: i64,
    #[serde(default, deserialize_with = "hb_gocompat::null_as_empty")]
    readings: Vec<JR>,
}
#[derive(Deserialize)]
struct JF {
    tracks: Vec<JT>,
}
#[derive(Deserialize)]
struct MF {
    roster: BTreeMap<String, Vec<i64>>,
}

fn runs(xs: &[i64]) -> Vec<[i64; 2]> {
    let mut out: Vec<[i64; 2]> = Vec::new();
    for &x in xs {
        match out.last_mut() {
            Some(l) if l[0] == x => l[1] += 1,
            _ => out.push([x, 1]),
        }
    }
    out
}

#[test]
fn golden_leonberg() {
    let (Some(run), Some(go)) =
        (hb_testutil::fixture_run(), hb_testutil::golden(env!("CARGO_MANIFEST_DIR"), "local/leonberg_identity.json"))
    else {
        eprintln!("fixture or golden missing, skipped");
        return;
    };
    let ts = hb_tracks::read(run.join("tracks.csv")).unwrap();
    let jf: JF = serde_json::from_slice(&std::fs::read(run.join("jerseys.json")).unwrap()).unwrap();
    let mf: MF = serde_json::from_slice(&std::fs::read(run.join("match.json")).unwrap()).unwrap();
    let rosters: Rosters = mf.roster.into_iter().map(|(k, v)| (k, v.into_iter().collect())).collect();
    let mut rds = Vec::new();
    let mut read_of: HashMap<i64, Vec<NReading>> = HashMap::new();
    for tr in &jf.tracks {
        for r in &tr.readings {
            rds.push(Reading { track: tr.track, time_s: r.t, number: r.n, p: r.p });
            read_of.entry(tr.track).or_default().push(NReading { time_s: r.t, number: r.n, p: r.p, ..Default::default() });
        }
    }
    let res = assign(&ts, &rds, &rosters, Config::default());
    let tracklets = res
        .tracklets
        .iter()
        .map(|t| GTl { id: t.id, track: t.track, team: t.team.clone(), from: t.from, to: t.to, number: t.number, source: t.source.clone() })
        .collect();
    let mut number_at = Vec::new();
    for id in ts.tracks() {
        for r in ts.of(id) {
            if r.frame % 50 == 0 {
                number_at.push(res.number_at(id, r.time_s));
            }
        }
    }
    let people = hb_detections::read_people(run.join("detections.csv")).unwrap();
    let by_frame = hb_detections::by_frame(&people);
    let (embs, _) = hb_detections::read_embeddings(run.join("embeddings.bin")).unwrap();
    let mut nts = Vec::new();
    for id in ts.tracks() {
        let rows = ts.of(id);
        let mut nt = NTrack { id, ..Default::default() };
        let team = hb_teams::team_of(&rows[0].role);
        if team == rows[0].role {
            nt.team = team.to_string();
        }
        for r in &rows {
            let mut np = NPoint { time_s: r.time_s, x: r.x, y: r.y, emb: None };
            if !r.u.is_nan() {
                for (k, p) in by_frame.get(&r.frame).map(|v| v.as_slice()).unwrap_or(&[]).iter().enumerate() {
                    let (fu, fv) = p.foot();
                    if (fu - r.u).abs() < 0.06 && (fv - r.v).abs() < 0.06 {
                        np.emb = embs.get(&(r.frame, k as i64)).cloned();
                        break;
                    }
                }
            }
            nt.points.push(np);
        }
        nt.readings = read_of.get(&id).cloned().unwrap_or_default();
        nts.push(nt);
    }
    let mut gcfg = GConfig::default();
    gcfg.in_zone = Some(Arc::new(|x: f64, y: f64| x.abs() < 4.5 + 1.5 && y > 10.0 - 1.5));
    let ir = assign_global(&nts, &rosters, &gcfg);
    let mut point_number = BTreeMap::new();
    let mut point_piece = BTreeMap::new();
    for (id, v) in &ir.point_number {
        point_number.insert(id.to_string(), runs(v));
        point_piece.insert(id.to_string(), runs(&ir.point_piece[id]));
    }
    let out = Out {
        identities: ir.identities,
        number_at,
        numbered: ir.numbered,
        point_number,
        point_piece,
        sections: ir.sections,
        tracklets,
    };
    let rust = String::from_utf8(hb_gocompat::json_marshal_indent(&out, " ").unwrap()).unwrap();
    hb_testutil::assert_matches_go("identity", &go, &rust);
}
