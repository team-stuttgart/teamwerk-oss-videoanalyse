use super::*;

fn ev(min: f64, kind: &str, side: &str, number: i64) -> Event {
    Event { second: min * 60.0, kind: kind.into(), side: side.into(), number }
}

fn sc(kind: &str, side: &str, detail: &str, cats: &[&str], number: i64, zone: &str) -> Scene {
    Scene {
        kind: kind.into(),
        side: side.into(),
        detail: detail.into(),
        categories: cats.iter().map(|c| c.to_string()).collect(),
        number,
        zone: zone.into(),
        rejected: false,
    }
}

fn input() -> Input {
    Input {
        events: vec![
            ev(2.0, "tor", HOME, 7),
            ev(5.0, "tor", GUEST, 9),
            ev(8.0, "7m_tor", GUEST, 9),
            ev(12.0, "zeitstrafe", GUEST, 4),
            ev(14.0, "tor", HOME, 7),
            ev(21.0, "tor", HOME, 11),
            ev(24.0, "7m_kein_tor", HOME, 11),
            ev(26.0, "tor", HOME, 7),
            ev(30.0, "auszeit", GUEST, 0),
            ev(31.0, "tor", GUEST, 5),
        ],
        scenes: vec![
            sc("angriff", HOME, "tor", &["konter"], 0, ""),
            sc("angriff", HOME, "ohne_tor", &["positionsangriff", "ueberzahl"], 0, ""),
            sc("angriff", HOME, "tor", &["positionsangriff", "ueberzahl"], 0, ""),
            sc("ballverlust", HOME, "fehlwurf", &[], 7, ""),
            sc("ballverlust", HOME, "technischer_fehler", &[], 0, ""),
            sc("ballverlust", HOME, "", &[], 0, ""),
            sc("tor", GUEST, "tor", &[], 9, "6m_mitte"),
            Scene { rejected: true, ..sc("ballverlust", HOME, "fehlwurf", &[], 7, "") },
        ],
        running: vec![
            Running { side: HOME.into(), number: 7, distance_m: 2000.0 },
            Running { side: HOME.into(), number: 7, distance_m: 500.0 },
            Running { side: HOME.into(), number: 1, distance_m: 20.0 },
        ],
        roster: BTreeMap::from([(HOME.to_string(), vec![1, 7, 11]), (GUEST.to_string(), vec![5, 9])]),
        half_minutes: 25.0,
    }
}

#[test]
fn course_of_the_score() {
    let st = compute(&input());
    assert_eq!(st.full_time, (4, 3));
    assert_eq!(st.half_time, (3, 2)); // 26:00 is after half time
    // 1:0, 1:1, 1:2, 2:2, 3:2, 4:2, 4:3
    assert_eq!(st.equalisers, 2);
    assert_eq!(st.lead_changes, 2);
    assert_eq!((st.teams[0].max_lead, st.teams[0].max_lead_s), (2, 26.0 * 60.0));
    assert_eq!(st.teams[1].max_lead, 1);
    assert_eq!(st.teams[0].best_run, Run { goals: 3, from_s: 14.0 * 60.0, to_s: 26.0 * 60.0 });
    let bounds: Vec<(f64, f64)> = st.stretches.iter().map(|s| (s.from_min, s.to_min)).collect();
    assert_eq!(bounds, vec![(0.0, 10.0), (10.0, 20.0), (20.0, 25.0), (25.0, 35.0), (35.0, 45.0), (45.0, 50.0)]);
    assert_eq!((st.stretches[0].home, st.stretches[0].guest), (1, 2));
    assert_eq!((st.stretches[3].home, st.stretches[3].guest), (1, 1));
}

#[test]
fn teams_and_players() {
    let st = compute(&input());
    let (h, g) = (&st.teams[0], &st.teams[1]);
    assert_eq!((h.goals, h.seven_m_goals, h.seven_m_attempts), (4, 0, 1));
    assert_eq!((g.goals, g.seven_m_goals, g.two_min, g.timeouts), (3, 1, 1, 1));
    assert_eq!((h.attacks, h.attack_goals, h.counters, h.counter_goals), (3, 2, 1, 1));
    assert_eq!((h.power_play, h.power_play_goals), (2, 1));
    assert_eq!((h.losses, h.misses, h.technical, h.unmarked_losses), (3, 1, 1, 1));
    assert_eq!(h.shots(), 4 + 1 + 1);
    assert_eq!(fmt_pct(h.shot_rate()), "67 %");
    // the guest keeper: 4 goals against, 1 marked miss; the home keeper: one goal from 6 m centre
    assert_eq!((g.keeper.conceded, g.keeper.misses_against), (4, 1));
    assert_eq!(fmt_pct(g.keeper.stop_rate()), "20 %");
    assert_eq!(h.keeper.conceded_by_zone[2], 1);
    assert_eq!((h.keeper.seven_m_against, h.keeper.seven_m_conceded), (1, 1));
    assert_eq!(h.players[0].distance_km, None, "20 m: on court for moments only");
    let n: Vec<i64> = h.players.iter().map(|p| p.number).collect();
    assert_eq!(n, vec![1, 7, 11]);
    let p7 = &h.players[1];
    assert_eq!((p7.goals, p7.shots, p7.distance_km), (3, 4, Some(2.5)));
    let p11 = &h.players[2];
    assert_eq!((p11.goals, p11.seven_m_attempts, p11.shots), (1, 1, 2));
    assert_eq!(fmt_of(0, 1), "0/1 (0 %)");
    assert_eq!(g.players.iter().find(|p| p.number == 4).map(|p| p.two_min), Some(1));
}

#[test]
fn csv_files() {
    let ev = parse_events_csv(
        "seq,clock_time,game_time,game_second,kind,side,number,name,team,score_home,score_guest\n\
         1,13:17:03,01:52,112,tor,gast,14,\"Pflug, Leo\",Spvgg,0,1\n\
         4,13:19:47,04:35,275,verwarnung,gast,10,X,Y,,\n",
    );
    assert_eq!(ev, vec![ev_s(112.0, "tor", 14), ev_s(275.0, "verwarnung", 10)]);
    let r = parse_players_csv("team,number,track,distance_m\nheim,8,3,2154.9\nheim,x,1,3\n");
    assert_eq!(r, vec![Running { side: "heim".into(), number: 8, distance_m: 2154.9 }]);
    assert_eq!(game_time(112.4), "01:52");
}

fn ev_s(second: f64, kind: &str, number: i64) -> Event {
    Event { second, kind: kind.into(), side: GUEST.into(), number }
}
