//! Figures of the AUSWERTUNG view, each with the scenes behind it (keys), so a click on a
//! number can show them: key figures of both teams, findings, goals per 10 minutes of game
//! time, the funnel per attack type with the kind of failure, and the players.

use crate::model::{self, Scene};
use hb_matchstats::{self as ms, Stats, fmt_pct};

pub const SIDES: [&str; 2] = ["heim", "gast"];

pub fn team_name(side: &str) -> &'static str {
    if side == "heim" { "Heim" } else { "Gast" }
}

/// Counted scenes of a side (not rejected).
fn of<'a>(scenes: &'a [Scene], side: &'a str) -> impl Iterator<Item = &'a Scene> + 'a {
    scenes.iter().filter(move |s| s.side == side && !s.rejected())
}

fn keys<'a>(it: impl Iterator<Item = &'a Scene>) -> Vec<String> {
    it.map(|s| s.key.clone()).collect()
}

/// One key figure: values of both teams, which side is better, the scenes behind each value.
#[derive(Debug, Clone, PartialEq)]
pub struct Kpi {
    pub label: &'static str,
    /// what it is ("Tore je Angriff")
    pub sub: &'static str,
    pub values: [String; 2],
    /// index of the better side (None: equal or not comparable)
    pub better: Option<usize>,
    pub keys: [Vec<String>; 2],
    /// why a value is missing and how to get it
    pub missing: Option<&'static str>,
}

fn better(a: Option<f64>, b: Option<f64>, higher: bool) -> Option<usize> {
    let (a, b) = (a?, b?);
    if (a - b).abs() < 1e-9 {
        None
    } else if (a > b) == higher {
        Some(0)
    } else {
        Some(1)
    }
}

fn ratio(a: i64, b: i64) -> String {
    if b > 0 { format!("{a}/{b}") } else { "–".into() }
}

fn rate(a: i64, b: i64) -> Option<f64> {
    (b > 0).then(|| 100.0 * a as f64 / b as f64)
}

/// The eight key figures of the short report.
pub fn kpis(st: &Stats, scenes: &[Scene]) -> Vec<Kpi> {
    let t = &st.teams;
    let per = |f: &dyn Fn(&str) -> Vec<String>| [f("heim"), f("gast")];
    let attacks =
        |side: &str, pred: &dyn Fn(&Scene) -> bool| keys(of(scenes, side).filter(|s| s.kind == "angriff" && pred(s)));
    let marked = t.iter().any(|t| t.misses > 0);
    let no_miss = "Würfe zählen erst mit markierten Fehlwürfen: Ballverlust wählen, Taste W oder Fehlerart „Fehlwurf“";
    let loss = |t: &ms::Team| t.losses - t.misses;
    vec![
        Kpi {
            label: "Tore",
            sub: "laut Spielbericht",
            values: [t[0].goals.to_string(), t[1].goals.to_string()],
            better: better(Some(t[0].goals as f64), Some(t[1].goals as f64), true),
            keys: per(&|sd| keys(of(scenes, sd).filter(|s| s.kind == "tor"))),
            missing: None,
        },
        Kpi {
            label: "Angriffseffizienz",
            sub: "Tore je Angriff",
            values: [fmt_pct(t[0].attack_rate()), fmt_pct(t[1].attack_rate())],
            better: better(t[0].attack_rate(), t[1].attack_rate(), true),
            keys: per(&|sd| attacks(sd, &|s| s.detail == "tor")),
            missing: None,
        },
        Kpi {
            label: "Wurfquote",
            sub: "Tore je Wurf",
            values: if marked {
                [fmt_pct(t[0].shot_rate()), fmt_pct(t[1].shot_rate())]
            } else {
                ["–".into(), "–".into()]
            },
            better: if marked {
                better(t[0].shot_rate(), t[1].shot_rate(), true)
            } else {
                None
            },
            keys: per(&|sd| keys(of(scenes, sd).filter(|s| s.kind == "tor" || s.is_miss()))),
            missing: (!marked).then_some(no_miss),
        },
        Kpi {
            label: "Ballverluste",
            sub: "ohne Wurf (techn. Fehler, Stürmerfoul, offen)",
            values: [loss(&t[0]).to_string(), loss(&t[1]).to_string()],
            better: better(Some(loss(&t[0]) as f64), Some(loss(&t[1]) as f64), false),
            keys: per(&|sd| keys(of(scenes, sd).filter(|s| s.kind == "ballverlust" && !s.is_miss()))),
            missing: None,
        },
        Kpi {
            label: "Gegenstoß-Tore",
            sub: "Tore aus Kontern",
            values: [
                ratio(t[0].counter_goals, t[0].counters),
                ratio(t[1].counter_goals, t[1].counters),
            ],
            better: better(Some(t[0].counter_goals as f64), Some(t[1].counter_goals as f64), true),
            keys: per(&|sd| attacks(sd, &|s| s.categories.first().is_some_and(|c| c == "konter"))),
            missing: None,
        },
        Kpi {
            label: "Torhüter",
            sub: "Würfe des Gegners ohne Tor",
            values: if marked {
                [fmt_pct(t[0].keeper.stop_rate()), fmt_pct(t[1].keeper.stop_rate())]
            } else {
                ["–".into(), "–".into()]
            },
            better: if marked {
                better(t[0].keeper.stop_rate(), t[1].keeper.stop_rate(), true)
            } else {
                None
            },
            keys: [
                keys(of(scenes, "gast").filter(|s| s.kind == "tor" || s.is_miss())),
                keys(of(scenes, "heim").filter(|s| s.kind == "tor" || s.is_miss())),
            ],
            missing: (!marked).then_some(no_miss),
        },
        Kpi {
            label: "7m",
            sub: "verwandelt / geworfen",
            values: [
                ratio(t[0].seven_m_goals, t[0].seven_m_attempts),
                ratio(t[1].seven_m_goals, t[1].seven_m_attempts),
            ],
            better: better(t[0].seven_m_rate(), t[1].seven_m_rate(), true),
            keys: per(&|sd| keys(of(scenes, sd).filter(|s| s.kind == "7m"))),
            missing: None,
        },
        Kpi {
            label: "Überzahl",
            sub: "Tore / Angriffe in Überzahl",
            values: [
                ratio(t[0].power_play_goals, t[0].power_play),
                ratio(t[1].power_play_goals, t[1].power_play),
            ],
            better: better(
                rate(t[0].power_play_goals, t[0].power_play),
                rate(t[1].power_play_goals, t[1].power_play),
                true,
            ),
            keys: per(&|sd| attacks(sd, &|s| s.categories.iter().any(|c| c == "ueberzahl"))),
            missing: None,
        },
    ]
}

/// Goals per 10 minutes of game time: (from, to, home, guest).
pub fn tens(st: &Stats) -> Vec<(f64, f64, i64, i64)> {
    let end = (2.0 * st.half_minutes).max(st.timeline.last().map_or(0.0, |q| (q.second / 60.0).ceil()));
    let mut out = vec![];
    let mut a = 0.0;
    while a < end - 1e-9 {
        let b = (a + 10.0).min(end);
        out.push((a, b, 0, 0));
        a = b;
    }
    if out.is_empty() {
        return out;
    }
    let last = out.len() - 1;
    for q in &st.timeline {
        let m = q.second / 60.0;
        let k = out.iter().position(|o| m >= o.0 && m < o.1).unwrap_or(last);
        if q.by_home {
            out[k].2 += 1;
        } else {
            out[k].3 += 1;
        }
    }
    out
}

/// Scenes whose game time lies in [a, b) minutes.
fn in_minutes(scenes: &[Scene], a: f64, b: f64) -> Vec<String> {
    keys(scenes.iter().filter(|s| {
        !s.rejected()
            && (s.kind == "tor" || s.kind == "ballverlust")
            && model::game_minutes(&s.game_time).is_some_and(|m| m >= a && m < b)
    }))
}

/// A remarkable figure with the scenes behind it.
#[derive(Debug, Clone, PartialEq)]
pub struct Finding {
    pub text: String,
    pub keys: Vec<String>,
}

/// Up to three findings: the clearest gap in ball losses, the stretch with the largest goal
/// difference, the zone the most goals came from (or the weakest zone with marked misses).
pub fn findings(st: &Stats, scenes: &[Scene]) -> Vec<Finding> {
    let mut out: Vec<(f64, Finding)> = vec![];
    let t = &st.teams;
    let loss = |i: usize| t[i].losses - t[i].misses;
    let (i, j) = if loss(0) >= loss(1) { (0, 1) } else { (1, 0) };
    if loss(i) - loss(j) >= 3 {
        let ks = keys(of(scenes, SIDES[i]).filter(|s| s.kind == "ballverlust" && !s.is_miss()));
        out.push((
            (loss(i) - loss(j)) as f64,
            Finding {
                text: format!(
                    "{}: {} Ballverluste ohne Wurf, {} beim Gegner",
                    team_name(SIDES[i]),
                    loss(i),
                    loss(j)
                ),
                keys: ks,
            },
        ));
    }
    if let Some(&(a, b, h, g)) = tens(st).iter().max_by_key(|o| (o.2 - o.3).abs())
        && (h - g).abs() >= 3
    {
        let who = if h > g { "Heim" } else { "Gast" };
        out.push((
            (h - g).abs() as f64 + 0.5,
            Finding {
                text: format!("{:.0}.–{:.0}. Minute {h}:{g}: hier zieht {who} davon", a, b),
                keys: in_minutes(scenes, a, b),
            },
        ));
    }
    for side in SIDES {
        let c = model::shot_chart(scenes, side, None, &model::ShotFilter::default());
        if c.misses >= 5 {
            // weakest zone with at least 4 shots
            if let Some((z, rate, n)) = (0..model::ZONES.len())
                .filter_map(|z| {
                    let n = c.zones[z] + c.miss_zones[z];
                    (n >= 4).then(|| (z, c.zones[z] as f64 / n as f64, n))
                })
                .min_by(|a, b| a.1.total_cmp(&b.1))
            {
                let zk = model::ZONES[z].0;
                out.push((
                    (1.0 - rate) * 4.0,
                    Finding {
                        text: format!("{}: {} nur {}/{n}", team_name(side), model::ZONES[z].1, c.zones[z]),
                        keys: zone_keys(scenes, side, zk),
                    },
                ));
            }
        } else if let Some(z) = (0..model::ZONES.len()).max_by_key(|&z| c.zones[z])
            && c.goals > 0
            && c.zones[z] * 3 >= c.goals
        {
            let zk = model::ZONES[z].0;
            out.push((
                c.zones[z] as f64 / 3.0,
                Finding {
                    text: format!(
                        "{}: {} von {} Toren aus „{}“",
                        team_name(side),
                        c.zones[z],
                        c.goals,
                        model::ZONES[z].1
                    ),
                    keys: zone_keys(scenes, side, zk),
                },
            ));
        }
    }
    out.sort_by(|a, b| b.0.total_cmp(&a.0));
    out.into_iter().take(3).map(|(_, f)| f).collect()
}

/// Goals and misses of `side` from zone `zone`.
pub fn zone_keys(scenes: &[Scene], side: &str, zone: &str) -> Vec<String> {
    keys(
        of(scenes, side)
            .filter(|s| (s.kind == "tor" || s.is_miss()) && s.shot.as_ref().is_some_and(|sh| sh.zone == zone)),
    )
}

/// Goals of `side` into corner `c` (1–9).
pub fn corner_keys(scenes: &[Scene], side: &str, c: u8) -> Vec<String> {
    keys(of(scenes, side).filter(|s| s.kind == "tor" && s.shot.as_ref().is_some_and(|sh| sh.corner == c)))
}

/// Failure kinds below the funnel, in this order.
pub const FAILURES: [(&str, &str); 7] = [
    ("fehlwurf", "Fehlwurf"),
    ("technischer_fehler", "Techn. Fehler"),
    ("stuermerfoul", "Stürmerfoul"),
    ("7m", "7m raus"),
    ("strafe", "2 min raus"),
    ("ballverlust", "Ballverlust, Art offen"),
    ("ohne_tor", "ohne Angabe"),
];

/// The funnel of one attack type: attacks, those with a shot (goal, miss, 7m), goals, and
/// the attacks without goal by failure kind.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Funnel {
    pub attacks: Vec<String>,
    pub shots: Vec<String>,
    pub goals: Vec<String>,
    pub failures: Vec<Vec<String>>,
}

impl Funnel {
    pub fn rate(&self) -> Option<f64> {
        rate(self.goals.len() as i64, self.attacks.len() as i64)
    }
}

/// Funnel of `side` for matrix row `row` (attack type, power play first as in the matrix).
pub fn funnel(scenes: &[Scene], side: &str, row: usize) -> Funnel {
    let mut f = Funnel {
        failures: vec![vec![]; FAILURES.len()],
        ..Default::default()
    };
    for a in of(scenes, side).filter(|s| s.kind == "angriff" && model::matrix_row(s) == Some(row)) {
        let r = model::attack_result(a, scenes);
        f.attacks.push(a.key.clone());
        if matches!(r, "tor" | "7m" | "fehlwurf") {
            f.shots.push(a.key.clone());
        }
        if r == "tor" {
            f.goals.push(a.key.clone());
        } else if let Some(i) = FAILURES.iter().position(|(k, _)| *k == r) {
            f.failures[i].push(a.key.clone());
        }
    }
    f
}

/// One row of the player table.
#[derive(Debug, Clone, PartialEq)]
pub struct PlayerRow {
    pub number: i64,
    pub goals: i64,
    /// goals/shots (only with marked misses)
    pub shots: String,
    pub rate: Option<f64>,
    pub seven: String,
    /// ball losses without shot named to him
    pub faults: usize,
    pub two_min: String,
    pub km: Option<f64>,
}

/// The players of `team` (its side), sorted by goals.
pub fn players(team: &ms::Team, scenes: &[Scene]) -> Vec<PlayerRow> {
    let marked = team.misses > 0;
    let mut rows: Vec<PlayerRow> = team
        .players
        .iter()
        .map(|p| PlayerRow {
            number: p.number,
            goals: p.goals,
            shots: if marked {
                format!("{}/{}", p.goals, p.shots)
            } else {
                "–".into()
            },
            rate: if marked { p.shot_rate() } else { None },
            seven: ratio(p.seven_m_goals, p.seven_m_attempts),
            faults: of(scenes, &team.side)
                .filter(|s| s.kind == "ballverlust" && !s.is_miss() && s.involves(&team.side, p.number as u32))
                .count(),
            two_min: match (p.two_min, p.disqualified) {
                (n, true) => format!("{n}+D"),
                (0, false) => "–".into(),
                (n, false) => n.to_string(),
            },
            km: p.distance_km,
        })
        .collect();
    rows.sort_by(|a, b| b.goals.cmp(&a.goals).then(a.number.cmp(&b.number)));
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sc(key: &str, kind: &str, side: &str, t: f64) -> Scene {
        Scene {
            key: key.into(),
            kind: kind.into(),
            side: side.into(),
            start_s: t,
            anchor_s: t,
            end_s: t + 10.0,
            ..Default::default()
        }
    }

    #[test]
    fn funnel_counts_failures() {
        let mut a1 = sc("angriff:1", "angriff", "heim", 100.0);
        (a1.detail, a1.categories) = ("tor".into(), vec!["positionsangriff".into()]);
        let mut a2 = sc("angriff:2", "angriff", "heim", 200.0);
        (a2.detail, a2.categories) = ("ohne_tor".into(), vec!["positionsangriff".into()]);
        let mut bv = sc("ballverlust:1", "ballverlust", "heim", 205.0);
        bv.detail = "fehlwurf".into();
        let mut a3 = sc("angriff:3", "angriff", "heim", 300.0);
        (a3.detail, a3.categories) = ("ohne_tor".into(), vec!["positionsangriff".into()]);
        let mut a4 = sc("angriff:4", "angriff", "heim", 400.0);
        (a4.detail, a4.categories) = ("ohne_tor".into(), vec!["konter".into()]);
        let all = vec![a1, a2, bv, a3, a4];
        let f = funnel(&all, "heim", 0);
        assert_eq!(f.attacks.len(), 3);
        assert_eq!(f.shots, vec!["angriff:1".to_string(), "angriff:2".into()]);
        assert_eq!(f.goals, vec!["angriff:1".to_string()]);
        assert_eq!(f.failures[0], vec!["angriff:2".to_string()]);
        assert_eq!(f.failures[6], vec!["angriff:3".to_string()]);
        assert!((f.rate().unwrap() - 100.0 / 3.0).abs() < 1e-9);
        assert_eq!(funnel(&all, "heim", 1).attacks, vec!["angriff:4".to_string()]);
    }

    #[test]
    fn ten_minute_stretches_cross_half_time() {
        let st = Stats {
            half_minutes: 25.0,
            timeline: vec![
                ms::ScorePoint {
                    second: 5.0 * 60.0,
                    home: 1,
                    guest: 0,
                    by_home: true,
                },
                ms::ScorePoint {
                    second: 24.0 * 60.0,
                    home: 1,
                    guest: 1,
                    by_home: false,
                },
                ms::ScorePoint {
                    second: 26.0 * 60.0,
                    home: 1,
                    guest: 2,
                    by_home: false,
                },
            ],
            ..Default::default()
        };
        let t = tens(&st);
        let b: Vec<(f64, f64)> = t.iter().map(|o| (o.0, o.1)).collect();
        assert_eq!(
            b,
            vec![(0.0, 10.0), (10.0, 20.0), (20.0, 30.0), (30.0, 40.0), (40.0, 50.0)]
        );
        assert_eq!((t[0].2, t[0].3), (1, 0));
        assert_eq!((t[2].2, t[2].3), (0, 2));
    }
}
