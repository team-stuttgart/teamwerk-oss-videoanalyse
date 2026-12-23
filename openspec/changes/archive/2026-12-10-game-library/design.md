# Design

## Context

- `hb` (Go) macht alle Analyse-Schritte; der Viewer `spielwerk` (Rust, egui) zeigt einen Run.
  Der Viewer hat feste, offline gebaute Abhängigkeiten ohne HTTP/TLS.
- TeamWERK (`teamwerk-oss`) bietet nach Anmeldung (`POST /api/auth/login`, Refresh-Cookie,
  `POST /api/auth/refresh`) u. a.: `GET /api/seasons/active`, `GET /api/games?season_id=`,
  `GET /api/games/{id}`, `GET /api/games/{id}/bwhv-report` (Kopf, `players[]` mit Seite, Nummer,
  Name, Toren, 7m, Strafen; `events[]` mit Sekunde, Art, Seite, Nummer, Name, Spielstand),
  `GET /api/teams/{id}/roster`, `GET /api/videos?team_id=`, `GET /api/videos/{id}/download`.
  Der Video-Encoder (`tools/video-encoder/internal/client`) zeigt Anmeldung, Refresh und Fehler.
- Ein neuer Run braucht heute: `keyframes`, `annotate` (Klicks), `solve`, `track`, `detect`,
  `players` (beim ersten Lauf Farbgruppen in `teams.json`), `scoreboard` (Ecken der Tafel in
  `scoreboard.json`), danach `hb analyze` (goals, phases, scenes, stats …).

## Goals / Non-Goals

**Goals:** anmelden, Spiele auflisten, laden oder lokal anlegen, analysieren, später öffnen;
alles lokal gespeichert.

**Non-Goals:** in TeamWERK schreiben (Spiele, Ergebnisse, Szenen); Bericht und Aufstellung im
Viewer bearbeiten (Change `match-report`); Eingabeschritte (Feldpunkte, Farbgruppen, Tafel) in
den Viewer holen – sie bleiben vorerst die vorhandenen `hb`-Fenster.

## Decisions

### 1. TeamWERK spricht `hb`, der Viewer spricht `hb`

`hb teamwerk serve` ist ein Hilfsprozess: Anfragen und Antworten als JSON-Zeilen über
stdin/stdout (`{"id":1,"op":"login","server":…,"email":…,"password":…}` →
`{"id":1,"ok":true,…}` bzw. `{"id":1,"error":"…"}`; Fortschritt als
`{"id":3,"progress":0.42}`). Er hält Access-Token und Refresh-Cookie nur im Speicher und endet
mit dem Viewer. Gründe: kein HTTP-Stack im Viewer nötig, eine Stelle für die Fremdschnittstelle,
testbar in Go mit `httptest`. Alternative „Token in Datei/Schlüsselbund“ verworfen: der Nutzer
meldet sich wie beim Encoder je Sitzung an.

Ops: `login`, `logout`, `games` (aktive Saison), `import` (Spiel → Run), `teams`, `roster`,
`videos` (eines Spiels), `download` (Video → `video.mp4` im Run), `new` und `set_video` (auch
ohne Anmeldung), `cancel`. Antworten kommen in Reihenfolge der Anfragen; nur Downloads laufen
nebenher. `GET /api/videos/{id}/download` setzt die HLS-Segmente beim Senden zusammen und kennt
kein `Range`: ein abgebrochener Download beginnt neu (Teildatei `.part` wird gelöscht).
User-Agent `hb/<version>`, ohne Kontaktdaten. Nur `https`, außer `http://localhost`/Loopback
für Tests.

### 2. Spiele-Ordner und Einstellungen

Ein Spiel ist ein Run-Verzeichnis mit `run.json` im Spiele-Ordner (Standard
`~/SpielWERK/spiele`, änderbar; bestehende Runs wie `runs/leonberg-…` lassen sich über „Ordner
hinzufügen“ einbinden). Name: `JJJJ-MM-TT-heim-gast` (Kleinbuchstaben, nur a–z, 0–9, `-`).
Einstellungen (Server, E-Mail, Spiele-Ordner, zuletzt geöffnetes Spiel) in
`~/Library/Application Support/SpielWERK/settings.json` bzw. `$XDG_CONFIG_HOME/spielwerk/`.
Ein Spiel aus TeamWERK merkt sich `source: {"teamwerk": {"server":…, "game_id":…}}` in
`match.json`; die Liste erkennt es daran als bereits geladen.

### 3. `match.json` mit Aufstellung

```json
{"home":"…","guest":"…","date":"2026-09-20","half_minutes":25,
 "source":{"teamwerk":{"server":"…","game_id":123}},
 "lineup":{"heim":[{"number":7,"name":"…","goals":3,"seven_m_attempts":1,"seven_m_goals":1,
                    "two_min":1,"warnings":0,"disq":0}],"gast":[…]},
 "roster":{"heim":[7,…],"gast":[…]}}
```
`roster` wird aus `lineup` geschrieben, damit `hb players` & Co. unverändert bleiben. Spieler
ohne Nummer stehen mit `number: 0` in `lineup` und fehlen in `roster`.

### 4. Spielbericht → `events.csv`

Arten: goal→`tor`, seven_m_goal→`7m_tor`, seven_m_miss→`7m_kein_tor`, two_min→`zeitstrafe`,
warning→`verwarnung`, disqualification→`disqualifikation`, timeout→`auszeit`; andere entfallen
mit Hinweis. Seite home→`heim`, guest→`gast`. Spielstand wie im Bericht; danach prüft
`events.LoadMatch` wie bisher. Halbzeitlänge: aus dem Bericht nicht lesbar, Vorgabe nach Staffel
nicht bekannt → Feld im Ladedialog, vorbelegt mit 30 (änderbar).

### 5. Stand der Analyse aus den Dateien

Jeder Schritt gilt als erledigt, wenn seine Ausgabe da ist (Änderungszeiten sind bei handgepflegten Runs unzuverlässig; neu rechnen ist eine eigene Aktion)
(`keyframes.json`, `annotations.json`, `calibration.json`, `poses.csv`, `detections.csv` mit
vollständigem Fortschritt, `teams.json`, `tracks.csv`, `scoreboard.json`/`scoreboard.csv`,
`goals.json`, `phases.json`, `scenes.json`, `stats/`). Daraus: Stand in der Liste („Video fehlt“,
„Kalibrierung offen“, „Analyse läuft 42 %“, „fertig“) und der nächste Schritt. Kein eigener
Statusspeicher → Abbruch und Fortsetzen ohne Sonderfälle.

### 6. Analyse im Viewer

„Analysieren“ startet die offenen Schritte als `hb`-Kindprozesse nacheinander, zeigt Schritt,
Fortschritt (`detect`: aus `detect_progress.txt`, alle 3 s über `hb status`) und die letzten
Meldungen. `annotate` öffnet sein Fenster, der Ablauf wartet auf dessen Ende. `teams.json` und
`scoreboard.json` werden von Hand gefüllt (so war es schon vorher): `teams` hält als
„Eingabe nötig“ an (Dateien öffnen, Weiter); ohne `scoreboard.json` werden Tafel, Tore und
Szenen übersprungen. Schreibt ein Schritt sein Ergebnis nicht, hält der Ablauf an statt ihn zu
wiederholen. Abbrechen beendet den Kindprozess; `detect` setzt beim
nächsten Mal fort. `hb` wird gesucht: `$HB_BIN`, neben dem Viewer, `bin/hb`, `PATH`.

## Risks / Trade-offs

- [Video aus TeamWERK ist encodiert (H.265/1080p, CRF)] → Nummernerkennung schlechter als am
  Original; Hinweis im Ladedialog, lokale Datei bleibt möglich.
- [Antwortformate von TeamWERK ändern sich] → Felder im Test-Server nach dem Stand von
  `teamwerk-oss` (Commit im Code vermerkt); unbekannte Felder werden ignoriert, fehlende Pflicht-
  felder melden einen Fehler mit Route.
- [Lange Analyse (Stunden)] → läuft im Hintergrund weiter, auch wenn ein anderes Spiel geöffnet
  ist; nur eine Analyse gleichzeitig.
- [Namen Minderjähriger] → nur im Run auf diesem Rechner; Bildschirmfotos zur Prüfung bleiben
  im Scratchpad.
