# Tasks

## 1. Ballbesitz-Messung

- [x] 1.1 `possession.PeopleAt` (Personen mit Box je Frame aus `tracks.csv` und `detections.csv`) für Werkzeug und Auswertung; Halter der Wahrheit per `HolderAt` am Klick, ±2 Frames; nicht zuordenbare Sekunden zählen als falsch und werden gemeldet. Prüfen: Test mit umnummerierten Wegen.
- [x] 1.2 Leonberg neu messen (`hb possession`). Prüfen: Ergebnis im README (48 %).

## 2. stats

- [x] 2.1 `hb stats` liest `possession.csv` (Rückfall `ball.csv`), Ballwechsel aus Halterwechseln, wenn `flights.json` fehlt. Prüfen: Test mit synthetischer `possession.csv` (Pass, Ballverlust, Kurzhalter).
- [x] 2.2 Leonberg neu rechnen (`hb stats`). Prüfen: Ballbesitz > 0 s je Mannschaft (heim 167 s, gast 122 s).

## 3. Ziffernvorlagen

- [x] 3.1 `Templates.Classify` ohne Antwort bei unvollständigen Vorlagen. Prüfen: Test mit fehlender Vorlage für 7 (schlägt mit dem alten Code fehl).
- [x] 3.2 `hb goals` auf Leonberg neu (Torschützen gegen den Bericht). Prüfen: Ergebnis in `design.md` (1 von 4 statt 2 von 4, Begründung dort).
- [x] 3.3 `hb goals`: einstellige Lesungen nur, wenn PP-OCR dieselbe Nummer liest. Prüfen: Test `TestOneDigitConfirmed`; Leonberg 2 von 4, 1 falsch statt 2.

## 4. Paket

- [x] 4.1 Run-Ordner nach `runs/`, `make m2-dist`. Prüfen: `dist/hb-m2.tar.gz` enthält `hb` und den Run.
