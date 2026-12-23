//! Turning TeamWERK data into team lists and events (Go import.go).

use std::collections::BTreeMap;

use hb_events::{Event, LineupPlayer};

use crate::api::{Game, Report, RosterPlayer};

/// eventKinds maps the kinds of the TeamWERK report to events.csv kinds.
fn event_kind(k: &str) -> &'static str {
    match k {
        "goal" => "tor",
        "seven_m_goal" => "7m_tor",
        "seven_m_miss" => "7m_kein_tor",
        "two_min" => "zeitstrafe",
        "warning" => "verwarnung",
        "disqualification" => "disqualifikation",
        "timeout" => "auszeit",
        _ => "",
    }
}

/// Side maps home/guest to heim/gast ("" for anything else).
pub fn side(s: &str) -> &'static str {
    match s {
        "home" => "heim",
        "guest" => "gast",
        _ => "",
    }
}

pub type Lineup = BTreeMap<String, Vec<LineupPlayer>>;

/// FromReport turns a report into team lists and events. Events of an unknown kind or side are
/// left out and named in notes.
pub fn from_report(r: &Report) -> (Lineup, Vec<Event>, Vec<String>) {
    let mut lineup: Lineup = BTreeMap::from([("heim".to_string(), Vec::new()), ("gast".to_string(), Vec::new())]);
    let mut notes = Vec::new();
    for p in &r.players {
        let s = side(&p.side);
        if s.is_empty() {
            notes.push(format!("Spieler mit unbekannter Seite {} ausgelassen", hb_gocompat::quote(&p.side)));
            continue;
        }
        lineup.get_mut(s).unwrap().push(LineupPlayer {
            number: p.number.unwrap_or(0),
            name: p.name.trim().to_string(),
            goals: p.goals,
            seven_m_att: p.seven_m_att,
            seven_m_goals: p.seven_m_goals,
            two_min: p.two_min,
            warnings: p.warnings,
            disq: p.disq,
        });
    }
    for l in lineup.values_mut() {
        l.sort_by_key(|p| p.number);
    }
    let team = |s: &str| if s == "heim" { r.home_team.clone() } else { r.guest_team.clone() };
    let mut skipped: BTreeMap<String, i64> = BTreeMap::new();
    let mut evs = Vec::new();
    for e in &r.events {
        let (kind, s) = (event_kind(&e.kind), side(&e.side));
        if kind.is_empty() || s.is_empty() {
            *skipped.entry(format!("{}/{}", e.kind, e.side)).or_default() += 1;
            continue;
        }
        evs.push(Event {
            seq: e.seq,
            clock_time: e.clock_time.clone(),
            game_second: e.game_second,
            kind: kind.into(),
            side: s.into(),
            number: e.number,
            name: e.player_name.as_deref().map(|n| n.trim().to_string()).unwrap_or_default(),
            team: team(s),
            score_home: e.score_home,
            score_guest: e.score_guest,
        });
    }
    for (k, n) in skipped {
        notes.push(format!("{n} Ereignis(se) der Art {k} ausgelassen"));
    }
    (lineup, evs, notes)
}

/// FromRoster turns a team squad into the team list of one side (sorted by number).
pub fn from_roster(ps: &[RosterPlayer]) -> Vec<LineupPlayer> {
    let mut out: Vec<LineupPlayer> = ps
        .iter()
        .map(|p| LineupPlayer { number: p.jersey_number.unwrap_or(0), name: p.name.trim().to_string(), ..Default::default() })
        .collect();
    out.sort_by_key(|p| p.number);
    out
}

/// HomeGuest returns the team names of a game seen from the club: for an away game the club
/// team is the guest. The club team is the first team of the game; its name stands in the
/// match, its short name (age group, e.g. "mB2") is Youth.
pub fn home_guest(g: &Game) -> (String, String, String) {
    let mut club = "Heim".to_string();
    if let Some(t) = g.teams.first() {
        club = t.name.clone();
        if club.is_empty() {
            club = t.display_short.clone();
        }
    }
    let mut opp = g.opponent.trim().to_string();
    if opp.is_empty() {
        opp = "Gast".into();
    }
    if g.event_type == "auswärts" {
        return (opp, club, "gast".into());
    }
    (club, opp, "heim".into())
}

/// Youth is the short name of the club team (age group and number, e.g. "mB2").
pub fn youth(g: &Game) -> String {
    g.teams.first().map(|t| t.display_short.clone()).unwrap_or_default()
}
