# Proposal

## Why

Eine Analyse liegt heute nur auf dem Mac, der sie gerechnet hat (rund eine Stunde je Spiel auf
Apple Silicon). Andere Trainer und die Mannschaft können sie nicht ansehen, ohne das Spiel selbst
noch einmal zu rechnen. Die Videos kommen bereits aus TeamWERK; dort soll künftig auch die
Analyse liegen, am selben Video (TeamWERK-Change `spielwerk-analyse`). SpielWERK selbst gibt es
bisher nur als Quellcode und als `make m2`-Ergebnis. Es soll wie der Video-Encoder über TeamWERK
an die Trainer gehen, als fertige App.

## What Changes

- **In TeamWERK ablegen:** In der Spielebibliothek bekommt jedes Spiel aus TeamWERK mit fertiger
  Analyse die Aktion „In TeamWERK ablegen“. SpielWERK packt die Anzeigedateien in ein ZIP-Archiv und lädt es per
  `PUT /api/videos/{id}/analysis` hoch. Die Namensliste ist dieselbe wie auf dem Server:
  `manifest.json`, `match.json`, `run.json`, `calibration.json`, `keyframes.json`,
  `annotations.json`, `teams.json`, `teams_colors.json`, `tracks.csv`, `poses.csv`, `ball.csv`,
  `ball_sam3.csv`, `flights.json`, `scoreboard.csv`, `scoreboard.json`, `goals.json`,
  `phases.json`, `scenes.json`, `scene_edits.json`, `number_edits.json`, `stats/<name>.csv`.
  Nicht darin: `events.csv` (Namen aus dem Spielbericht; der Import baut sie neu). Der Fortschritt steht wie beim Video-Download in der Liste.
- **Keine Namen hochladen:** `match.json` geht nur mit Seite, Rückennummer und Torwart-Kennzeichen
  hinaus. Namen holt SpielWERK beim Laden wieder aus TeamWERK (Spielbericht oder Kader).
- **Aus TeamWERK laden:** Der Dialog „Spiel aus TeamWERK“ zeigt bei Videos mit Analyse
  „Analyse vorhanden (Datum)“ und bietet „Analyse laden“ an. SpielWERK legt den Spielordner an wie
  beim Import (match.json mit Namen aus TeamWERK, events.csv), entpackt das Archiv hinein und
  spielt das Video per HLS-Stream ab. Laden geht ohne `hb` und ohne Modelle.
- **Herkunft merken:** `match.json` speichert unter `source.teamwerk` zusätzlich die `video_id`
  und den `sha256` des zuletzt geladenen oder abgelegten Archivs. Damit erkennt SpielWERK
  „in TeamWERK aktuell“, „lokal geändert“ und „in TeamWERK neuer“.
- **Fertige App:** `make app` baut `SpielWERK.app`: den Viewer und `hb` (mit eingebettetem
  SAM-3.1-Helfer) in `Contents/MacOS`, ad-hoc signiert, als
  `dist/spielwerk-<version>-macos-arm64.zip`. `make release VERSION=x.y.z` setzt den Tag und hängt
  das ZIP an ein GitHub-Release. Von dort holt TeamWERK es (`make publish-spielwerk`).
- **Erster Start ohne Modelle:** Fehlen die Modelle, bietet die App „Modelle laden (3,4 GB)“ an und
  ruft `hb setup` mit Fortschritt auf. Den SAM-License-Hinweis zeigt sie vorher an. Ansehen
  geladener Analysen geht auch ohne Modelle.

## Capabilities

### New Capabilities
- `teamwerk-analyse`: Analyse eines TeamWERK-Spiels ablegen und laden.
- `app-distribution`: SpielWERK als macOS-App bauen und veröffentlichen.

### Modified Capabilities
*(keine; Bibliothek und Import-Dialog bekommen ihre Anforderungen in `teamwerk-analyse`)*

## Impact

- `crates/teamwerk`: Client `analysis_meta`, `upload_analysis`, `download_analysis`; serve-Ops
  `analysis-upload`, `analysis-download`.
- `crates/library`: Archiv packen und entpacken (Namensliste wie auf dem Server), Aufstellung ohne
  Namen, `TeamWerkSource` um `video_id` und `sha256` erweitert.
- `spielwerk/`: Bibliothek (Aktion, Status), Import-Dialog, Modelle-Dialog beim ersten Start,
  `hb` im App-Bundle finden (`Contents/MacOS/hb`).
- Neue Abhängigkeit `zip` (Deflate, ohne C-Code).
- `Makefile`: `app`, `release`. README und `docs/`.

## Abgrenzung

- Kein Abgleich in beide Richtungen: Ablegen ersetzt die Analyse in TeamWERK, Laden die lokale.
  Vor dem Überschreiben fragt SpielWERK nach, wenn die andere Seite neuer ist.
- Keine Notarisierung (Rechtsklick → Öffnen beim ersten Start, wie beim Video-Encoder).
- Kein CI-Build: `hb-sam3` braucht Xcode 26 mit Metal-Toolchain. Gebaut wird beim Maintainer.

## Test-Anforderungen

| Einheit | Test | Erwartet |
|---|---|---|
| Archiv packen | `pack_contains_only_listed_files` | nur Namen aus der Liste, keine PNG, keine Zwischenstände |
| Archiv packen | `pack_strips_names_from_lineup` | `match.json` ohne `name`/`member_id` |
| Archiv entpacken | `unpack_rejects_paths_and_unknown_names` | `..`, absolute Pfade, fremde Namen → Fehler, nichts geschrieben |
| Archiv entpacken | `unpack_roundtrip` | packen + entpacken ergibt dieselben Dateien |
| Client | `upload_analysis_puts_zip` / `download_analysis_writes_file` | gegen einen Test-Server (wie die übrigen Client-Tests) |
| Client | `analysis_meta_404_is_none` | keine Analyse → `None` statt Fehler |
| Bibliothek | `source_keeps_video_and_hash` | `match.json` behält `video_id`, `sha256` |
| Viewer | Screenshot Bibliothek/Import-Dialog | Status und Aktionen sichtbar, nichts überlagert |
