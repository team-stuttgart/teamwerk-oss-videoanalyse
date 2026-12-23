# Proposal

## Why

Der erste vollständige `hb analyze`-Lauf auf dem M2 (Leonberg, 0–300 s, Übergabe vom
07.10.2026) lieferte drei Zahlen, die nicht die Erkennung messen, sondern Fehler in Messung
und Auswertung:

- **Ballbesitz 8 % richtig.** `possession_gt.csv` speichert den Ballhalter als Track-ID.
  Track-IDs sind zwischen `hb players`-Läufen nicht stabil: Nur 2 von 100 beschrifteten
  Halter-IDs liegen im aktuellen `tracks.csv` noch am geklickten Spieler. Über den Klick neu
  zugeordnet sind 33 von 100 Halter-Sekunden richtig.
- **stats: 0 s Ballbesitz, 0 Pässe.** `hb stats` liest nur `ball.csv` und `flights.json`
  (aus `hb ball`), die `hb analyze` nicht erzeugt; `possession.csv` bleibt ungenutzt.
- **Ziffernvorlagen ohne 0, 7, 9.** Die Vorlagen (`digits.json`, gelernt in `hb players`)
  nutzt nur `hb goals` beim Lesen der Torschützen (2 von 4 richtig). Der Vorlagen-Rückfall
  streicht Kadernummern mit untrainierter Ziffer und wählt unter den übrigen – ein Ausschnitt
  der 71 kann so sicher als 11 gelesen werden. Die 64 % richtiger Rückennummern in
  `hb players` betrifft das nicht.

Außerdem fehlte für `make m2-dist` der Run-Ordner im Repository.

## What Changes

- Auswertung Ballbesitz: Halter der Handbeschriftung über den geklickten Bildpunkt dem Weg
  im aktuellen `tracks.csv` zuordnen (gleiche Regel wie das Beschriftungswerkzeug), nicht
  über die gespeicherte Track-ID.
- `hb stats`: Ballbesitz und Ballwechsel aus `possession.csv`, wenn vorhanden; `ball.csv`
  und `flights.json` nur noch als Rückfall.
- Vorlagen-Rückfall: keine Antwort, wenn eine Kadernummer passender Länge nicht bewertbar
  ist (`Templates.Complete` gab es schon, ungenutzt).
- `hb goals`: einstellige Lesungen nur, wenn beide Leser sie lesen (wie in `hb players`); die
  falschen 7-Lesungen entschieden sonst knappe Torschützen.
- `make m2-dist` mit dem Leonberg-Run aus dem M2-Lauf.

## Capabilities

### New Capabilities
<!-- keine -->

### Modified Capabilities
- `ball-possession`: Messung gegen die Handbeschriftung unabhängig von Track-IDs.
- `match-analytics`: Ballbesitz und Pässe aus dem Ballort je Zeitpunkt.
- `player-identity`: Vorlagen-Rückfall (Torschützen) nur mit vollständigen Vorlagen.
- `m2-analysis`: Paket mit Run gebaut.

## Impact

- `internal/possession` (Auswertung, Zuordnung Klick → Weg), `internal/possessionui` (nutzt
  dieselbe Zuordnung), `internal/stats`, `internal/jersey`, `internal/goalscmd`.
- Keine neuen Run-Dateien; `possession_gt.csv` bleibt im Format gleich, die Spalte `track`
  gilt nur noch als Hinweis.
- Nach dem Change auf dem bestehenden Run neu rechnen: `hb possession`, `hb stats` (Sekunden),
  für die Torschützen `hb goals`.
