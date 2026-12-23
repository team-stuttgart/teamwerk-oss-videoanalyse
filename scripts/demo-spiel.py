#!/usr/bin/env python3
"""Erfundenes, fertig analysiertes Spiel für Bildschirmfotos und Schulungen.

Aufruf: python3 -I scripts/demo-spiel.py <spiele-ordner> [--heim NAME] [--gast NAME] [--hb PFAD]

Legt <spiele-ordner>/<datum>-herren-<gast> an: ein Run-Verzeichnis mit Spielbericht (events.csv,
match.json), Anzeigetafel (scoreboard.csv), Angriffsphasen (phases.json), Laufwerten
(stats/players.csv) und einem gezeichneten Video (Spielfeld von oben, Punkte statt Spieler).
Die Szenen baut `hb scenes` wie bei einem echten Spiel; Würfe (Position, Zone, Ecke) und
Ballverluste ergänzt das Skript danach, weil sie sonst aus der Erkennung kämen.

Alles ist erfunden und deterministisch: keine echten Namen, kein echtes Video.
"""
import argparse
import csv
import json
import math
import os
import random
import struct
import subprocess
import sys
import zlib
from datetime import date, timedelta

ap = argparse.ArgumentParser()
ap.add_argument("folder")
ap.add_argument("--heim", default="SV Musterstadt")
ap.add_argument("--gast", default="TV Musterbach")
ap.add_argument("--hb", default=os.path.join(os.path.dirname(__file__), "..", "target", "release", "hb"))
ap.add_argument("--datum", default=None, help="Spieltag JJJJ-MM-TT (Standard: letzter Samstag)")
ap.add_argument("--aus-teamwerk", metavar="SERVER", default=None,
                help="so ablegen, als wäre das Spiel mit Analyse aus TeamWERK geladen (Spieleliste: fertig)")
ap.add_argument("--spiel-id", type=int, default=1, help="mit --aus-teamwerk: ID des Spiels in TeamWERK")
ap.add_argument("--video-id", type=int, default=1, help="mit --aus-teamwerk: ID des Videos in TeamWERK")
a = ap.parse_args()

rnd = random.Random(2026)
today = date.today()
day = date.fromisoformat(a.datum) if a.datum else today - timedelta(days=(today.weekday() - 5) % 7 or 7)
slug = "".join(c if c.isalnum() else "-" for c in a.gast.lower()).strip("-")
RUN = os.path.join(a.folder, f"{day.isoformat()}-herren-{slug}")
os.makedirs(os.path.join(RUN, "stats"), exist_ok=True)

HALF = 30 * 60          # Halbzeit in s Spielzeit
LEAD = 120              # Video beginnt 2 min vor Anpfiff
PAUSE = 10 * 60         # Halbzeitpause
FPS = 2                 # Standbild-Video: wenige Bilder genügen
DURATION = LEAD + HALF + PAUSE + HALF + 90


def video_t(clock):
    """Videozeit (s) einer Spielzeit (s, durchlaufend über beide Hälften)."""
    return LEAD + clock + (PAUSE if clock >= HALF else 0)


# --- Mannschaften -------------------------------------------------------------
FIRST = ["Jonas", "Felix", "Leon", "Paul", "Elias", "Noah", "Ben", "Finn", "Moritz", "Emil", "Anton", "Jakob",
         "David", "Linus", "Tim", "Nico", "Julian", "Simon", "Luis", "Oskar", "Mats", "Theo", "Vincent", "Jan"]
LAST = ["Beispiel", "Muster", "Probst", "Fiktiv", "Demo", "Erfunden", "Platzhalter", "Neumann", "Wagner", "Keller",
        "Becker", "Hofmann", "Richter", "Klein", "Wolf", "Schwarz", "Braun", "Krüger", "Lange", "Werner"]
NUMS = {"heim": [1, 3, 5, 7, 8, 9, 11, 13, 17, 21, 23, 33], "gast": [12, 2, 4, 6, 10, 14, 15, 18, 19, 22, 24, 77]}
POS = ["TW", "LA", "RL", "RM", "RR", "RA", "KM", "RL", "RM", "LA", "RA", "KM"]
lineup = {side: [{"number": n, "name": f"{FIRST[(i * 5 + k) % 24]} {LAST[(i * 7 + k * 3) % 20]}", "pos": POS[i]}
                 for i, n in enumerate(NUMS[side])] for k, side in enumerate(("heim", "gast"))}
shooters = {side: [p for p in lineup[side] if p["pos"] != "TW"] for side in lineup}
weights = {side: [5, 4, 6, 3, 5, 4, 2, 2, 3, 1, 1] for side in lineup}

# --- Spielverlauf (Spielbericht) ---------------------------------------------
events = []        # dicts in Zeitfolge
score = {"heim": 0, "gast": 0}
clock = 25
attack_side = "heim"
attacks = []       # (seq, side, clock_from, clock_to, ergebnis)
while clock < 2 * HALF - 20:
    dur = rnd.randint(22, 48)
    start = clock
    clock = min(clock + dur, 2 * HALF - 5)
    if start < HALF <= clock:  # Angriff über die Halbzeit: abschneiden
        clock = HALF - 2
    r = rnd.random()
    side = attack_side
    p = rnd.choices(shooters[side], weights[side])[0]
    if r < 0.50:
        kind = "tor"
    elif r < 0.55:
        kind = "7m_tor"
    elif r < 0.58:
        kind = "7m_kein_tor"
    else:
        kind = ""
    if kind in ("tor", "7m_tor"):
        score[side] += 1
    if kind:
        events.append(dict(clock=clock, kind=kind, side=side, number=p["number"], name=p["name"],
                           home=score["heim"], guest=score["gast"]))
    attacks.append((len(attacks) + 1, side, start, clock, kind or "ohne_tor"))
    if rnd.random() < 0.06:  # Zeitstrafe gegen die Abwehr
        other = "gast" if side == "heim" else "heim"
        q = rnd.choice(shooters[other])
        events.append(dict(clock=clock, kind="zeitstrafe", side=other, number=q["number"], name=q["name"],
                           home=None, guest=None))
    attack_side = "gast" if side == "heim" else "heim"
    if clock >= HALF - 2 and start < HALF:
        clock = HALF
        attack_side = "gast"
    clock += rnd.randint(2, 6)
for side, at in (("heim", 1180), ("gast", 2950)):
    events.append(dict(clock=at, kind="auszeit", side=side, number=None, name="", home=None, guest=None))
events.sort(key=lambda e: e["clock"])

team = {"heim": a.heim, "gast": a.gast}
with open(os.path.join(RUN, "events.csv"), "w", newline="") as fh:
    w = csv.writer(fh)
    w.writerow(["seq", "clock_time", "game_time", "game_second", "kind", "side", "number", "name", "team",
                "score_home", "score_guest"])
    for i, e in enumerate(events, 1):
        t = 19 * 3600 + 30 * 60 + int(video_t(e["clock"]))
        w.writerow([i, f"{t // 3600:02d}:{t // 60 % 60:02d}:{t % 60:02d}",
                    f"{e['clock'] // 60:02d}:{e['clock'] % 60:02d}", e["clock"], e["kind"], e["side"],
                    e["number"] if e["number"] is not None else "", e["name"], team[e["side"]],
                    "" if e["home"] is None else e["home"], "" if e["guest"] is None else e["guest"]])
    for i, e in enumerate(events, 1):
        e["seq"] = i

goals_of = {s: {} for s in ("heim", "gast")}
for e in events:
    if e["kind"] in ("tor", "7m_tor"):
        goals_of[e["side"]][e["number"]] = goals_of[e["side"]].get(e["number"], 0) + 1
match = {
    "home": a.heim, "guest": a.gast, "date": day.isoformat(), "team": "Herren", "half_minutes": 30,
    "lineup": {s: [{"number": p["number"], "name": p["name"], "goals": goals_of[s].get(p["number"], 0)}
                   for p in lineup[s]] for s in ("heim", "gast")},
    "roster": {s: [p["number"] for p in lineup[s]] for s in ("heim", "gast")},
    "bench_side": "unten",
}
json.dump(match, open(os.path.join(RUN, "match.json"), "w"), ensure_ascii=False, indent=1)

# --- Anzeigetafel: eine Ablesung je Sekunde -----------------------------------
with open(os.path.join(RUN, "scoreboard.csv"), "w", newline="") as fh:
    w = csv.writer(fh)
    w.writerow(["frame", "time_s", "clock_s", "home", "guest", "conf", "score_conf"])
    goals = [e for e in events if e["home"] is not None]
    gi, h, g = 0, 0, 0
    for s in range(DURATION):
        if s < LEAD:
            c = 0
        elif s < LEAD + HALF:
            c = s - LEAD
        elif s < LEAD + HALF + PAUSE:
            c = HALF
        else:
            c = min(s - LEAD - PAUSE, 2 * HALF)
        while gi < len(goals) and goals[gi]["clock"] <= c - 2:
            h, g = goals[gi]["home"], goals[gi]["guest"]
            gi += 1
        w.writerow([s * FPS, f"{s:.3f}", c, h, g, "0.98", "0.97"])

# --- Angriffsphasen -----------------------------------------------------------
phases = {"format_version": 1, "range_s": [0, DURATION], "step_s": 0.5, "gross_s": DURATION,
          "net_s": 2 * HALF,
          "attacks": [{"seq": n, "side": s, "start_s": round(video_t(f), 2), "end_s": round(video_t(t), 2),
                       "confidence": 1, "needs_review": False, "end_source": "bericht" if k != "ohne_tor" else "wege"}
                      for n, s, f, t, k in attacks],
          "pauses": [{"start_s": LEAD + HALF, "end_s": LEAD + HALF + PAUSE, "source": "uhr", "confidence": 1.0}]}
json.dump(phases, open(os.path.join(RUN, "phases.json"), "w"), indent=1)

# --- Laufwerte ----------------------------------------------------------------
with open(os.path.join(RUN, "stats", "players.csv"), "w", newline="") as fh:
    w = csv.writer(fh)
    w.writerow(["team", "number", "track", "role", "measured_s", "distance_m", "mean_speed_ms", "max_speed_ms",
                "walk_s", "trot_s", "run_s", "sprint_s", "sprints"])
    tr = 0
    for side in ("heim", "gast"):
        for p in lineup[side]:
            tr += 1
            keeper = p["pos"] == "TW"
            mins = 60 if keeper else rnd.randint(18, 52)
            meas = mins * 60
            dist = int(meas * (0.45 if keeper else rnd.uniform(1.05, 1.45)))
            sprint = 0 if keeper else rnd.randint(25, 140)
            w.writerow([side, p["number"], tr, "torwart" if keeper else side, meas, dist,
                        f"{dist / meas:.2f}", f"{(4.2 if keeper else rnd.uniform(6.4, 8.6)):.1f}",
                        int(meas * 0.55), int(meas * 0.25), int(meas * 0.15), sprint, sprint // 6])

# --- Video: Spielfeld von oben, als PNG ohne Zusatzbibliothek -----------------
W, H, PX = 1280, 720, 30
X0, Y0 = (W - 40 * PX) // 2, (H - 20 * PX) // 2
WOOD, COURT, AREA, LINE = (201, 154, 98), (46, 94, 158), (38, 78, 134), (245, 245, 245)
DOTS = [((220, 60, 50), p) for p in ((30.5, 4.5), (28, 9), (29, 13.5), (31.5, 17), (33.5, 7.5), (34.5, 12.5), (3.5, 10))] + \
       [((250, 204, 21), p) for p in ((34.2, 3.8), (33, 7), (32.6, 10.3), (33, 13.6), (34.2, 16.6), (31.5, 10.5), (39.3, 10))]


def dash(dx, my):
    """Nummer des Strichs auf der 9-m-Linie: Bogenlänge ab der Mitte, 0,4 m je Strich."""
    if 8.5 <= my <= 11.5:
        arc = my - 10
    else:
        dy = my - 11.5 if my > 11.5 else my - 8.5
        arc = math.copysign(1.5 + 9 * math.atan2(abs(dy), abs(dx)), dy)
    return int(math.floor(arc / 0.4))


def court_png():
    t = 0.09
    img = bytearray()
    for y in range(H):
        img.append(0)
        my = (y - Y0) / PX
        for x in range(W):
            mx = (x - X0) / PX
            if not (-t <= mx <= 40 + t and -t <= my <= 20 + t):
                c = WOOD
            else:
                gx = 0.0 if mx < 20 else 40.0
                dy = 0.0 if 8.5 <= my <= 11.5 else min(abs(my - 8.5), abs(my - 11.5))
                da = math.hypot(mx - gx, dy)
                c = AREA if da <= 6 else COURT
                edge = min(abs(mx), abs(mx - 40), abs(my), abs(my - 20))
                if (edge <= t or abs(mx - 20) <= t or abs(da - 6) <= t
                        or (abs(da - 9) <= t and dash(mx - gx, my) % 2 == 0)
                        or (abs(abs(mx - gx) - 7) <= t and abs(my - 10) <= 0.5)):
                    c = LINE
            img += bytes(c)
    for color, (mx, my) in DOTS:
        cx, cy = X0 + mx * PX, Y0 + my * PX
        for y in range(int(cy) - 14, int(cy) + 15):
            for x in range(int(cx) - 14, int(cx) + 15):
                d = math.hypot(x - cx, y - cy)
                if d <= 13:
                    i = y * (W * 3 + 1) + 1 + x * 3
                    img[i:i + 3] = bytes(color if d <= 10.5 else LINE)

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", W, H, 8, 2, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(bytes(img), 6)) + chunk(b"IEND", b""))


png = os.path.join(RUN, "feld.png")
with open(png, "wb") as fh:
    fh.write(court_png())
mp4 = os.path.join(RUN, "video.mp4")
subprocess.run(["ffmpeg", "-y", "-v", "error", "-loop", "1", "-framerate", str(FPS), "-i", png, "-t", str(DURATION),
                "-c:v", "libx264", "-tune", "stillimage", "-pix_fmt", "yuv420p", "-g", str(FPS * 10),
                "-movflags", "+faststart", mp4], check=True)
os.remove(png)
run = {"format_version": 1,
       "video": {"path": os.path.abspath(mp4), "width": W, "height": H, "frame_count": DURATION * FPS, "fps": FPS,
                 "fps_nominal": FPS, "variable_frame_rate": False},
       "start_s": None, "end_s": None}
json.dump(run, open(os.path.join(RUN, "run.json"), "w"), indent=1)

# --- Szenen wie bei einem echten Spiel ----------------------------------------
subprocess.run([a.hb, "scenes", "--run", RUN], check=True, stdout=subprocess.DEVNULL)

# --- Würfe und Ballverluste ergänzen (kämen sonst aus der Erkennung) -----------
ZONE_XY = {"aussen_links": (18.0, 1.5), "6m_links": (14.6, 6.5), "6m_mitte": (13.6, 10.0),
           "6m_rechts": (14.6, 13.5), "aussen_rechts": (18.0, 18.5), "rueckraum_links": (10.5, 4.5),
           "rueckraum_mitte": (9.8, 10.0), "rueckraum_rechts": (10.5, 15.5), "fernwurf": (4.0, 10.0),
           "7m": (13.0, 10.0)}
ZONE_OF = {"LA": "aussen_links", "RA": "aussen_rechts", "KM": "6m_mitte", "RL": "rueckraum_links",
           "RM": "rueckraum_mitte", "RR": "rueckraum_rechts"}
pos_of = {(s, p["number"]): p["pos"] for s in lineup for p in lineup[s]}
sp = os.path.join(RUN, "scenes.json")
sf = json.load(open(sp))
scenes = sf["scenes"]
for sc in scenes:
    if sc["kind"] in ("tor", "7m"):
        num = next((p["number"] for p in sc.get("players") or [] if p.get("number")), 0)
        if sc["kind"] == "7m" or "7m" in sc.get("detail", "") or "7m" in sc.get("title", ""):
            zone = "7m"
        else:
            zone = ZONE_OF.get(pos_of.get((sc["side"], num), "RM"), "rueckraum_mitte")
            if rnd.random() < 0.12:
                zone = rnd.choice(["6m_links", "6m_rechts", "fernwurf"])
        x, y = ZONE_XY[zone]
        x, y = x + rnd.uniform(-1.2, 1.2), min(19.5, max(0.5, y + rnd.uniform(-1.5, 1.5)))
        goal = sc["kind"] == "tor"
        sc["shot"] = {"xy": [round(20 - x, 2), round(y - 10, 2)], "source": "erfasst", "goal_x": 20, "zone": zone,
                      "corner": rnd.choice([1, 3, 7, 9, 1, 3, 4, 6, 2, 8, 5]), "corner_source": "erfasst",
                      "defense": rnd.choice(["6:0", "6:0", "5:1", "3:2:1"]),
                      "dist_m": round(math.hypot(x, y - 10), 1),
                      "shot_type": rnd.choice(["", "", "", "", "gegenstoss", "zweite_welle", "durchbruch"]),
                      "result": "tor" if goal else "gehalten"}
    if sc["kind"] == "angriff":
        # Angriffsart kämen aus den Laufwegen; hier erfunden (Über-/Unterzahl aus hb scenes bleibt)
        rest = [c for c in sc.get("categories") or [] if c in ("ueberzahl", "unterzahl")]
        cat = rnd.choices(["positionsangriff", "konter", "zweite_welle"], [7, 2, 1])[0]
        sc["categories"] = [cat] + rest + (["gegen_" + rnd.choice(["6_0", "5_1"])] if cat == "positionsangriff" else [])
# Fehlwürfe: Ballverluste mit Wurf (gehalten / vorbei / geblockt)
next_id = max(s["id"] for s in scenes) + 1
for n, side, f, t, k in attacks:
    if k != "ohne_tor" or rnd.random() > 0.55:
        continue
    p = rnd.choices(shooters[side], weights[side])[0]
    zone = ZONE_OF.get(p["pos"], "rueckraum_mitte")
    x, y = ZONE_XY[zone]
    at = video_t(t)
    c = int(t)
    scenes.append({"id": next_id, "key": f"ballverlust:{n}", "kind": "ballverlust", "detail": "fehlwurf",
                   "side": side, "start_s": round(at - 8, 2), "end_s": round(at + 2, 2), "anchor_s": round(at, 2),
                   "game_time": f"{c // 60:02d}:{c % 60:02d}",
                   "title": f"Fehlwurf {'Heim' if side == 'heim' else 'Gast'} #{p['number']}",
                   "players": [{"number": p["number"], "role": "werfer"}], "sources": ["video"], "confidence": 0.9,
                   "needs_review": False,
                   "shot": {"xy": [round(20 - x - rnd.uniform(0, 1), 2), round(y - 10 + rnd.uniform(-1, 1), 2)],
                            "source": "erfasst", "goal_x": 20, "zone": zone,
                            "corner": rnd.choice([1, 3, 7, 9, 5]), "corner_source": "erfasst",
                            "defense": rnd.choice(["6:0", "5:1"]), "dist_m": round(math.hypot(x, y - 10), 1),
                            "result": rnd.choice(["gehalten", "gehalten", "vorbei", "geblockt"])}})
    next_id += 1
scenes.sort(key=lambda s: s["start_s"])
json.dump(sf, open(sp, "w"), ensure_ascii=False, indent=1)
# Eine Playlist für die Besprechung
by_kind = lambda k, side: [x for x in scenes if x["kind"] == k and x["side"] == side]
pl = [{"key": x["key"], "note": n} for x, n in zip(by_kind("tor", "gast")[:3],
      ("Rückraum Mitte nicht rausgetreten", "zu spät verschoben", "Kreis nicht übergeben"))]
pl += [{"key": x["key"]} for x in by_kind("ballverlust", "heim")[:3]]
json.dump({"format_version": 1, "playlists": [
    {"name": "Besprechung Dienstag", "entries": pl},
    {"name": "Gegenstöße", "entries": [{"key": x["key"]} for x in by_kind("tor", "heim")[3:7]]}]},
    open(os.path.join(RUN, "playlists.json"), "w"), ensure_ascii=False, indent=1)
if a.aus_teamwerk:
    match["source"] = {"teamwerk": {"server": a.aus_teamwerk, "game_id": a.spiel_id, "video_id": a.video_id,
                                    "analysis_sha256": "0" * 64, "analysis_synced": f"{day}T22:00:00Z"}}
    json.dump(match, open(os.path.join(RUN, "match.json"), "w"), ensure_ascii=False, indent=1)
    json.dump({"format_version": 1, "spielwerk_version": "0.3.1", "created_at": f"{day}T22:00:00Z",
               "video_frames": DURATION * FPS, "fps": FPS},
              open(os.path.join(RUN, "teamwerk_analysis.json"), "w"), indent=1)
kinds = {}
for s in scenes:
    kinds[s["kind"]] = kinds.get(s["kind"], 0) + 1
print(f"demo-spiel: {RUN} · {a.heim} – {a.gast} {score['heim']}:{score['gast']} · Szenen {kinds}")
