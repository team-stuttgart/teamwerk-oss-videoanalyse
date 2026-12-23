# Tasks

## 1. Ausgangslage

- [x] 1.1 Abstand M2 (64 % richtig) zu Intel (96 %) klären: dieselbe Programmversion auf beiden Rechnern, Backend `coreml` gegen `ort-cpu` auf dem M2, Vergleich von `detections.csv`, Embeddings und Lesungen. Prüfen: Ursache benannt; behoben oder als eigener Change festgehalten; Ausgangswerte für diese Change neu gemessen. Ergebnis 01.11.: Ziffernleser unter CoreML 76/9/29, auf der CPU 109/5/1; mit `MinDigitEv` 110/1/3, unabhängiger Satz 48/2/1. Rest sind Zuordnungsfehler.
- [ ] 1.2 Messung vom 30.10. als Werkzeug übernehmen (`.deps/tools/vlmeval`: Ausschnitte aus Prüfsätzen, Anfrage an die Gegenstelle, Auswertung nach Lesbarkeit) und zusätzlich ohne Trikotfarbe im Prompt messen. Prüfen: Tabelle aus `design.md` reproduziert; Wert ohne Farbe festgehalten.

- [ ] 1.3 Entscheidungspunkt: zweites Spiel mit Handbeschriftung (Prüfsatz wie `gt_numbers.csv`), Kette ohne dritten Leser, dann die Ausschnitte mit falscher oder fehlender Nummer mit dem Werkzeug aus 1.2 lesen. Prüfen: Gewinn in Positionen festgehalten; bei weniger als 3 % mehr richtigen Positionen wird die Change verworfen und Abschnitte 2–5 entfallen.

## 2. Ausschnitte

- [ ] 2.1 `hb detect` schreibt `crops_rgb.bin` (JPEG-Farbausschnitte der Person, Ränder wie gemessen) für dieselben Personen wie `crops.bin`. Prüfen: Test für Schreiben/Lesen und unvollständigen letzten Satz; Größe am Testausschnitt im README.

## 3. Leser

- [ ] 3.1 Paket für den Leser: OpenAI-kompatible Anfrage mit Bild, Prompt nach `design.md`, Antwort nur als Kadernummer, Token aus `HB_VLM_TOKEN`. Prüfen: Tests mit Test-Server (Antworten „31“, „none“, Nummer außerhalb des Kaders, Fließtext, Fehlerstatus, Zeitüberschreitung).
- [ ] 3.2 Nur lokale Gegenstellen (Loopback, RFC 1918, `fc00::/7`, `.local`). Prüfen: Test mit erlaubten und abgelehnten Adressen, Ablehnung vor dem ersten Ausschnitt.
- [ ] 3.3 `match.json` um optionales `jersey_colour` je Mannschaft erweitern. Prüfen: Test alter und neuer Dateien.

## 4. Einbau

- [ ] 4.1 `hb players --vlm-url/--vlm-model/--vlm-per-piece`: Auswahl je Wegstück (Ziffern laut PP-OCR, größte Kästen, ≥ 1 s Abstand), Meldung von Anfragen und Rechenzeit, Modell und Gegenstelle in `run.json`. Prüfen: Test der Auswahl; ohne `--vlm-url` unveränderte Ausgabe (Vergleich `tracks.csv`).
- [ ] 4.2 `jersey.Calibrated` um den dritten Leser erweitern, Wahrscheinlichkeiten am Prüfsatz mit dem Werkzeug aus 1.2 bestimmen. Prüfen: Test `TestCalibrated` erweitert.

## 5. Ergebnis

- [ ] 5.1 Kette am Testausschnitt mit und ohne dritten Leser auf dem M2, Prüfsatz und unabhängiger Satz. Prüfen: falsche Nummern nicht mehr als ohne den Leser, Anteil richtig höher; Rechenzeit `hb players` höchstens 10 min länger; Werte im README.
- [ ] 5.2 README: Einrichtung des ai-connector mit Qwen3-VL-8B-Instruct (Manifest für die Runtime `mlx-vlm`), Client-Token, Datenschutz-Hinweis.
