//! The section „Statistik“ of the report: the figures of hb_matchstats (the same as the
//! viewer's tab) as HTML — course of the score with a chart, both teams, players by number,
//! goalkeepers.

use std::fmt::Write;
use std::path::Path;

use hb_events::Match;
use hb_matchstats::{self as ms, Stats, fmt_pct, game_time};

/// Where the section goes: before the notes on how far the figures can be trusted.
pub(crate) const BEFORE: &str = "<section>\n  <h2>Wie belastbar das ist</h2>";

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&#34;")
}

/// The input from the run directory: the report's events, scenes.json, match.json (squad)
/// and stats/players.csv.
pub(crate) fn input(run_dir: &str, m: &Match) -> ms::Input {
    let dir = Path::new(run_dir);
    let events = m
        .events
        .iter()
        .map(|e| ms::Event {
            second: e.game_second as f64,
            kind: e.kind.clone(),
            side: e.side.clone(),
            number: e.number.unwrap_or(0),
        })
        .collect();
    let json = |f: &str| -> serde_json::Value {
        std::fs::read_to_string(dir.join(f)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    };
    let sj = json("scenes.json");
    let scenes = sj["scenes"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|s| {
            let str_of = |v: &serde_json::Value| v.as_str().unwrap_or("").to_string();
            ms::Scene {
                kind: str_of(&s["kind"]),
                side: str_of(&s["side"]),
                detail: str_of(&s["detail"]),
                categories: s["categories"].as_array().into_iter().flatten().map(str_of).collect(),
                number: s["players"][0]["number"].as_i64().unwrap_or(0),
                zone: str_of(&s["shot"]["zone"]),
                rejected: s["review"] == "verworfen",
            }
        })
        .collect();
    let mj = json("match.json");
    let roster = mj["roster"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(side, ns)| (side.clone(), ns.as_array().into_iter().flatten().filter_map(|n| n.as_i64()).collect()))
        .collect();
    let running = std::fs::read_to_string(dir.join("stats").join("players.csv"))
        .map(|t| ms::parse_players_csv(&t))
        .unwrap_or_default();
    ms::Input { events, scenes, running, roster, half_minutes: m.half_minutes as f64 }
}

/// The section; empty without report events.
pub(crate) fn section(st: &Stats, home: &str, guest: &str) -> String {
    if st.timeline.is_empty() {
        return String::new();
    }
    let names = [esc(home), esc(guest)];
    let mut o = String::new();
    let _ = write!(
        o,
        "<section>\n  <h2>Statistik</h2>\n  <div class=\"grid\">\n    <div class=\"card\">\n      \
         <h3>Spielverlauf</h3>\n      \
         <div class=\"kpis\"><div class=\"kpi\"><b>{}:{}</b><span>Halbzeit</span></div>\
         <div class=\"kpi\"><b>{}:{}</b><span>Ende</span></div>\
         <div class=\"kpi\"><b>{}</b><span>Führungswechsel</span></div>\
         <div class=\"kpi\"><b>{}</b><span>Ausgleiche</span></div></div>\n",
        st.half_time.0, st.half_time.1, st.full_time.0, st.full_time.1, st.lead_changes, st.equalisers
    );
    o.push_str(&chart(st));
    o.push_str("      <table style=\"margin-top:10px\"><tr><th></th>");
    for n in &names {
        let _ = write!(o, "<th>{n}</th>");
    }
    o.push_str("</tr>\n");
    let lead = |t: &ms::Team| {
        if t.max_lead > 0 { format!("+{} ({})", t.max_lead, game_time(t.max_lead_s)) } else { "–".into() }
    };
    let run = |t: &ms::Team| {
        if t.best_run.goals > 1 {
            format!("{}:0 ({}–{})", t.best_run.goals, game_time(t.best_run.from_s), game_time(t.best_run.to_s))
        } else {
            "–".into()
        }
    };
    for (label, f) in [("Höchste Führung", &lead as &dyn Fn(&ms::Team) -> String), ("Längste Serie", &run)] {
        let _ = writeln!(o, "      <tr><td>{label}</td><td>{}</td><td>{}</td></tr>", f(&st.teams[0]), f(&st.teams[1]));
    }
    o.push_str("      </table>\n      <table style=\"margin-top:10px\"><tr><th>Minute</th>");
    for s in &st.stretches {
        let _ = write!(o, "<th class=\"n\">{:.0}–{:.0}</th>", s.from_min, s.to_min);
    }
    o.push_str("</tr>\n      <tr><td>Tore</td>");
    for s in &st.stretches {
        let _ = write!(o, "<td class=\"n\">{}:{}</td>", s.home, s.guest);
    }
    o.push_str("</tr></table>\n    </div>\n");

    // both teams
    o.push_str("    <div class=\"card\">\n      <h3>Mannschaften</h3>\n      <table><tr><th></th>");
    for n in &names {
        let _ = write!(o, "<th class=\"n\">{n}</th>");
    }
    o.push_str("</tr>\n");
    for (label, [h, g]) in ms::team_rows(st) {
        let _ = writeln!(o, "      <tr><td>{label}</td><td class=\"n\">{h}</td><td class=\"n\">{g}</td></tr>");
    }
    o.push_str("      </table>\n    </div>\n  </div>\n  <div class=\"grid\" style=\"margin-top:16px\">\n");

    // players and goalkeepers per team
    for (i, t) in st.teams.iter().enumerate() {
        let _ = write!(
            o,
            "    <div class=\"card {}\">\n      <h3>{}</h3>\n      <table><tr><th>#</th><th class=\"n\">Tore</th>\
             <th class=\"n\">7m</th><th class=\"n\">Würfe</th><th class=\"n\">Quote</th><th class=\"n\">2′</th>\
             <th class=\"n\">km</th></tr>\n",
            t.side, names[i]
        );
        for p in &t.players {
            let seven = if p.seven_m_attempts > 0 {
                format!("{}/{}", p.seven_m_goals, p.seven_m_attempts)
            } else {
                "–".into()
            };
            let (shots, rate) =
                if t.misses > 0 { (p.shots.to_string(), fmt_pct(p.shot_rate())) } else { ("–".into(), "–".into()) };
            let pen = match (p.two_min, p.disqualified) {
                (n, true) => format!("{n}+D"),
                (0, false) => "–".into(),
                (n, false) => n.to_string(),
            };
            let km = p.distance_km.map_or("–".into(), |k| format!("{k:.1}").replace('.', ","));
            let _ = writeln!(
                o,
                "      <tr><td>#{}</td><td class=\"n\">{}</td><td class=\"n\">{seven}</td><td class=\"n\">{shots}</td>\
                 <td class=\"n\">{rate}</td><td class=\"n\">{pen}</td><td class=\"n\">{km}</td></tr>",
                p.number, p.goals
            );
        }
        let k = &t.keeper;
        let stop = if k.misses_against > 0 { fmt_pct(k.stop_rate()) } else { "–".into() };
        let seven = if k.seven_m_against > 0 {
            format!("{}/{}", k.seven_m_against - k.seven_m_conceded, k.seven_m_against)
        } else {
            "–".into()
        };
        let zones: Vec<String> = ms::ZONES
            .iter()
            .zip(k.conceded_by_zone)
            .filter(|(_, n)| *n > 0)
            .map(|((_, l), n)| format!("{l} {n}"))
            .collect();
        let _ = write!(
            o,
            "      </table>\n      <h3 style=\"margin-top:14px\">Torhüter</h3>\n      <div class=\"kpis\">\
             <div class=\"kpi\"><b>{}</b><span>Gegentore</span></div>\
             <div class=\"kpi\"><b>{}</b><span>Fehlwürfe des Gegners</span></div>\
             <div class=\"kpi\"><b>{stop}</b><span>Würfe ohne Tor (mind.)</span></div>\
             <div class=\"kpi\"><b>{seven}</b><span>7m gehalten</span></div></div>\n",
            k.conceded, k.misses_against
        );
        if !zones.is_empty() {
            let _ = writeln!(o, "      <div class=\"legend\">Gegentore je Zone: {}</div>", zones.join(" · "));
        }
        o.push_str("    </div>\n");
    }
    o.push_str(
        "  </div>\n  <div class=\"legend\">Tore, 7m und Strafen aus dem Spielbericht; Angriffe, Ballverluste und \
         Zonen aus dem Video. Würfe, Quoten und Fehlwürfe zählen nur, soweit Ballverluste als Fehlwurf markiert sind \
         (sonst „–“); Fehlwürfe umfassen gehaltene, verworfene und geblockte Würfe. km aus den Laufwegen an der \
         Rückennummer.</div>\n</section>\n\n",
    );
    o
}

/// The score difference over the game as an SVG step line (home leading above the middle).
fn chart(st: &Stats) -> String {
    let (w, h) = (600.0, 140.0);
    let end = st.stretches.last().map_or(2.0 * st.half_minutes, |s| s.to_min).max(1.0);
    let max = st.timeline.iter().map(|q| (q.home - q.guest).abs()).max().unwrap_or(0).max(2) as f64;
    let (l, r) = (30.0, w - 6.0);
    let x = |m: f64| l + (r - l) * m / end;
    let y = |d: i64| h / 2.0 - (h / 2.0 - 12.0) * d as f64 / max;
    let mut pts = vec![format!("{:.1},{:.1}", x(0.0), y(0))];
    let mut prev = 0;
    for q in &st.timeline {
        let m = q.second / 60.0;
        let d = q.home - q.guest;
        pts.push(format!("{:.1},{:.1}", x(m), y(prev)));
        pts.push(format!("{:.1},{:.1}", x(m), y(d)));
        prev = d;
    }
    pts.push(format!("{:.1},{:.1}", x(end), y(prev)));
    let hx = x(st.half_minutes);
    format!(
        "      <svg viewBox=\"0 0 {w} {h}\" style=\"width:100%;height:auto;display:block\" role=\"img\" \
         aria-label=\"Tordifferenz im Spielverlauf\">\n\
         <line x1=\"{l}\" y1=\"{m:.1}\" x2=\"{r}\" y2=\"{m:.1}\" stroke=\"var(--line)\"/>\n\
         <line x1=\"{hx:.1}\" y1=\"4\" x2=\"{hx:.1}\" y2=\"{b}\" stroke=\"var(--muted)\" stroke-dasharray=\"3 3\"/>\n\
         <text x=\"{tx:.1}\" y=\"12\" font-size=\"10\" fill=\"var(--muted)\">HZ</text>\n\
         <text x=\"{l2}\" y=\"14\" font-size=\"10\" fill=\"var(--muted)\">Heim vorn (+{mx})</text>\n\
         <text x=\"{l2}\" y=\"{b2}\" font-size=\"10\" fill=\"var(--muted)\">Gast vorn</text>\n\
         <polyline fill=\"none\" stroke=\"var(--text)\" stroke-width=\"2\" points=\"{p}\"/>\n      </svg>\n",
        m = h / 2.0,
        b = h - 4.0,
        tx = hx + 3.0,
        l2 = l + 4.0,
        b2 = h - 4.0,
        mx = max as i64,
        p = pts.join(" "),
    )
}
