## Context

- `internal/library` kennt heute die Schritte als feste Liste mit je einer Ausgabedatei; erledigt
  heißt „Ausgabe vorhanden“. Änderungszeiten wurden verworfen, weil sie bei handgepflegten Runs
  (Leonberg) falsche „veraltet“-Meldungen gaben.
- Gelesene Dateien je Schritt (aus dem Code):
  - keyframes ← Video · annotate ← keyframes · solve ← annotations, keyframes
  - track ← calibration, keyframes · detect ← poses, calibration
  - players ← detections, crops, embeddings, teams.json, match.json (Kader), number_edits.json,
    goals.json (Bericht-Anker, optional)
  - ball ← ball_candidates, detections, tracks · scoreboard ← Video, scoreboard.json
  - goals ← scoreboard.csv, events.csv, match.json, tracks, detections, crops, flights
  - phases ← tracks, goals, scoreboard.csv · stats ← phases, tracks, ball, flights, goals
  - scenes ← phases, goals, events.csv, match.json, scoreboard.csv, tracks, stats/formations.csv,
    scene_edits.json
- Zwei Rückbezüge: `players` liest `goals.json` (Anker der Bericht-Tore), `goals` liest `tracks`;
  `scenes` liest `stats/formations.csv`, heute läuft `scenes` vor `stats`.

## Goals / Non-Goals

**Goals:** Schritt verwerfen samt Folgeschritten; veraltete Schritte erkennen und neu rechnen;
Handarbeit schützen; alte Runs unverändert als aktuell.

**Non-Goals:** Verworfenes im Viewer wiederherstellen (der Ordner `verworfen/…` erlaubt es von
Hand); Nebenprodukte außerhalb der Kette verwalten (`tracking.mp4`, `clips/`, `ball_sam3.csv`,
`possession.csv`); Teilbereiche eines Schritts (z. B. nur Minute 10–20 neu erkennen).

## Decisions

### 1. Schrittgraph in `internal/library`

Je Schritt: Name, Kommando, Ausgaben (Dateien/Ordner), Abhängigkeiten (Schritte), Handeingaben
(Dateien), Art (auto / fenster / datei). Reihenfolge = topologisch, `stats` vor `scenes`.
Handschritte: `annotate` (Ausgabe `annotations.json` ist Handarbeit), `teams` (Rollen in
`teams.json`). `scoreboard.json`, `number_edits.json`, `match.json`, `events.csv` sind
Handeingaben ohne eigenen Schritt.

Rückbezug `players` ← `goals.json`: weiche Eingabe, zählt nicht für „veraltet“ (sonst Kreis);
`players` nutzt die Anker, wenn vorhanden. `scene_edits.json` zählt nicht (der Viewer schreibt
Szenen und Korrekturen gleichzeitig).

### 2. Fingerabdruck statt Änderungszeit, nur für selbst gerechnete Schritte

`hb step --run DIR <schritt>` führt den Schritt aus (gleicher Code wie das Einzelkommando) und
schreibt danach in `steps.json`: `{schritt: {"done_at": …, "inputs": {datei: fingerabdruck}}}`.
Fingerabdruck = Größe + Änderungszeit (ns) der Eingabedatei bzw. bei Ordnern der enthaltenen
Dateien; billig auch bei `crops.bin` (GB). Veraltet = Eintrag vorhanden und ein Fingerabdruck
weicht ab, oder ein Vorgänger ist veraltet/offen. Ohne Eintrag: wie bisher (Ausgabe vorhanden =
erledigt). Damit bleibt Leonberg „fertig“, und jeder neu gerechnete Schritt ist ab dann verfolgt.

Alternative Inhalts-Hash: zu langsam für Erkennungsdateien; Änderungszeit allein ohne gemerkten
Stand: falsche Meldungen (siehe Context).

### 3. Verwerfen = Verschieben

`hb reset --run DIR <schritt> [--hand] [--delete] [--dry-run --json]`: sammelt den Schritt und
alle Nachfolger (transitiv), verschiebt deren Ausgaben nach `verworfen/<Zeitstempel>/` (gleiches
Volume: Umbenennen, auch bei GB schnell), entfernt ihre Einträge aus `steps.json`. Handausgaben
(`annotations.json`, `teams.json`, `teams_samples.jpg`) nur mit `--hand`; ohne bleiben sie und
die Schritte gelten als veraltet, weil ihre Vorgänger neu sind (Feldpunkte: das
`annotate`-Fenster zeigt die alten Punkte auf den neuen Schlüsselbildern zum Prüfen). Bei
`detect` gehören `detect_progress.txt` und der Block `detect` in `run.json` dazu, sonst setzt die
Erkennung am alten Fortschritt fort. `--dry-run --json` liefert Schritte und Dateien für den
Bestätigungsdialog.

### 4. Viewer

- Zeile eines Spiels: „Schritte“ klappt die Liste auf (Stand je Schritt, veraltete gelb).
- Je Schritt „Verwerfen …“: Dialog aus `hb reset --dry-run --json` mit betroffenen Schritten und
  Dateien (Größe), Haken „Handeingaben auch verwerfen“ (nur wenn betroffen), Haken „endgültig
  löschen“, dann „Verwerfen“ und auf Wunsch sofort „Analysieren“.
- Gesperrt, während dieses Spiel offen ist oder seine Analyse läuft.
- Die Analyse ruft `hb step --run DIR <schritt>` statt des Einzelkommandos.

## Risks / Trade-offs

- [Änderungszeit ändert sich ohne Inhaltsänderung (Kopieren, Sync)] → Schritt wird unnötig neu
  gerechnet; teuer nur bei `detect`. `cp -p`/APFS-Klone erhalten die Zeit; in Kauf genommen.
- [`verworfen/` wächst (Erkennung mehrere GB)] → Größe im Dialog, „endgültig löschen“ als Wahl;
  `hb games` meldet die Größe von `verworfen/`.
- [Feldpunkte passen nicht zu neuen Schlüsselbildern] → Handschritt wird veraltet und öffnet das
  Fenster; nichts wird stillschweigend weiterbenutzt.
- [`hb step` und Einzelkommandos nebeneinander] → Einzelkommandos schreiben keinen Stand; ein so
  gerechneter Schritt sieht für die Nachfolger wie eine geänderte Eingabe aus und macht sie
  veraltet – das ist gewollt.
