# Tasks

> **Abgelöst (2026-12-10):** Die offenen Aufgaben sind in späteren Changes umgesetzt
> (`hb detect`, `hb players` mit Farbgruppen und Nummern, `hb ball`, `hb stats`) oder durch sie
> überholt (Prüfwerkzeug → Nummer per Rechtsklick im Viewer, `hand-numbers`). Archiviert ohne
> Spec-Übernahme: die Deltas beschreiben den Spike-Stand, die gültigen Anforderungen stehen in
> `openspec/specs/` aus den späteren Changes.

> Stand und Abweichungen vom Plan: siehe `handover.md` (2026-10-05). Zusätzlich umgesetzt, aber
> nicht im Plan: Anzeigetafel lesen (`hb scoreboard`) und Tore/Torschützen finden (`hb goals`).

## 1. Build und Modelle

- [x] 1.1 `make opencv` auf ONNX-Import umstellen (design.md, Entscheidung 1: gebündeltes Protobuf und gebündelte Bildbibliotheken, Rückfall Homebrew-Protobuf), Installationsziel `~/.local/opencv/4.13.0-onnx`; `make check-deps` prüft den ONNX-Import mit einem kleinen Prüfprogramm. Prüfen: `make deps` baut ohne Fehler, `make check-deps` meldet `ok   onnx`, `make build` und `make test` laufen wie vorher.
- [x] 1.2 `make models`: YOLOX-m und CRNN (Ziffern) nach `models/` laden, SHA-256 prüfen, `models/` in `.gitignore`; Modelle und Lizenzen in `README.md` (Installation) nennen. Prüfen: zweiter Aufruf lädt nichts neu; eine manipulierte Datei wird erkannt und neu geladen.
- [ ] 1.3 Paket `internal/detect` mit `Detector` (YOLOX: Letterbox, Blob, Dekodierung der Ausgabe, NMS, Klassen `person`/`sports ball`). Prüfen: Test mit einem eingecheckten freien Beispielbild (eigene Aufnahme, keine Personen aus dem Spiel) findet die erwartete Zahl Personen; Laufzeit je Eingangsgröße 640/960/1280 auf 50 Frames des Testvideos gemessen und mit Personen- und Ballfunden in `design.md` (Nachtrag) festgehalten; Standardgröße danach gesetzt. Liegt OpenCV-DNN über dem Doppelten einer ONNX-Runtime-Vergleichsmessung, Entscheidung in `design.md` nachtragen, bevor es weitergeht.

## 2. Erkennung `hb detect`

- [ ] 2.1 Paket `internal/detections` (ohne OpenCV): Formate `detections.csv` und `ball_candidates.csv` schreiben/lesen, Filter Spielfeld + 1 m, Kennzeichnung „unsicher“ bei Kasten am unteren Bildrand. Prüfen: `make test-pure` mit synthetischer Kamera: Personen auf der Bank werden verworfen, im Torraum behalten; Lesen ergibt das Geschriebene.
- [ ] 2.2 Farbmerkmale des Oberkörpers und Bildbereich-Maske aus der Kalibrierung (Entscheidung 2 und 3). Prüfen: Test mit synthetischen Bildern (zwei Trikotfarben) trennt die Merkmale; die Maske schneidet oberhalb der projizierten hinteren Seitenlinie + 3 m ab.
- [ ] 2.3 Bewegungskandidaten für den Ball mit Kamerakompensation (Entscheidung 6). Prüfen: Test mit synthetischer Kamera, die schwenkt, und einem gezeichneten fliegenden Ball: Kandidat in jedem Frame ≤ 2 px am Ball, statischer Hintergrund erzeugt keine Kandidaten.
- [ ] 2.4 Befehl `hb detect --run DIR [--start --end --size --player-step]`: Dekodier-Goroutine, Erkennung, Ausgabe, Fortschritt mit Restzeit, Fortsetzen nach Abbruch, Frames mit Status `fehlgeschlagen` als nicht gemessen. Abschnitt in `README.md`. Prüfen: Test mit kurzem synthetischem Video und Run erzeugt beide Dateien; ein Abbruch nach der Hälfte und erneuter Start liefert dieselben Dateien wie ein Durchlauf am Stück.
- [ ] 2.5 `hb detect` am Testvideo 0–600 s laufen lassen. Prüfen: Rechenzeit notiert und auf eine Halbzeit hochgerechnet; Stichprobe von 5 Frames mit eingezeichneten Kästen per `hb snapshot`-ähnlicher Ausgabe gesichtet.

## 3. Spielerverfolgung `hb players`

- [x] 3.1 Paket `internal/mot` (ohne OpenCV): Kalman in Feldkoordinaten mit entfernungsabhängigem Rauschen, zweistufige Zuordnung, Sichtbarkeitsprüfung über `CourtToPixel`, Pausieren/Wiederaufnahme, RTS-Glättung, `tracks.csv` (Entscheidung 4). Prüfen: Tests mit synthetischen Wegen erfüllen die Spec-Szenarien Kameraschwenk (≤ 0,3 m), kurze Verdeckung (1 s, Weg fortgesetzt) und Bildausschnitt verlassen (10 s Lücke); zwei sich kreuzende Spieler unterschiedlicher Farbe werden nicht vertauscht.
- [ ] 3.2 Paket `internal/teams`: k-Means über Farbmerkmale, Zuordnungsfenster mit Beispielbildern je Gruppe, `teams.json`, Rolle je Weg per Mehrheit. Prüfen: Test mit synthetischen Merkmalen (5 Gruppen) findet die Gruppen; Rolle je Weg ist einheitlich; Fenster ohne Anzeige mit simulierten Tasten erzeugt `teams.json`.
- [ ] 3.3 Paket `internal/jersey`: Kandidatenauswahl (Kastenhöhe ≥ 120 px, verteilt), Ausschnitt, CRNN mit Ziffernvokabular, Mehrheitsentscheid, Konfliktmeldung bei gleicher Nummer gleichzeitig sichtbarer Wege einer Mannschaft. Prüfen: Test mit gerenderten Ziffern auf Trikotfarbe erkennt 1–99; Mehrheit und Konfliktmeldung mit synthetischen Stimmen getestet.
- [ ] 3.4 Befehl `hb players --run DIR` (Verfolgung + Rolle + Nummer, nutzt gespeicherte Erkennungen) und `--review` (Prüfwerkzeug nach Entscheidung 9, `player_edits.json`, Wiederanwendung nach erneuter Verfolgung mit Meldung nicht anwendbarer Korrekturen). Tasten in `README.md`, Tastentabelle als einzige Quelle. Prüfen: Tests ohne Fenster: Nummer setzen, zusammenführen, trennen; erneute Verfolgung mit geänderter Zuordnungsgrenze wendet die Korrekturen an und meldet eine absichtlich verwaiste; README-Tastentabelle stimmt mit dem Werkzeug überein.
- [ ] 3.5 Am Testvideo: Farbgruppen zuordnen, Nummern im Prüfwerkzeug vervollständigen. Prüfen: Anteil automatisch erkannter Nummern, Zahl der Korrekturen und Zeitaufwand notiert; keine offenen Nummernkonflikte.

## 4. Ballverfolgung `hb ball`

- [x] 4.1 Paket `internal/ball` (ohne OpenCV): Verkettung der Kandidaten per Viterbi im gleitenden Fenster, Abschnitte (am Spieler, Bodenkontakt, freier Flug), `ball.csv`. Prüfen: Tests mit synthetischen Pässen und Prellen inklusive Fehlkandidaten und Lücken: Spec-Szenarien Pass und Prellen; verdeckter Ball ergibt „nicht gefunden“.
- [x] 4.2 Paket `internal/ballistics` (ohne OpenCV): 3D-Bahn per Levenberg-Marquardt mit Zusatzbedingungen (Werfer, erfasster Wurf, Treffpunkt), Bestimmtheit aus der Kovarianz, `flights.json` (Entscheidung 7). Prüfen: Tests mit synthetischer Kamera: Würfe quer zur Kamera mit 1 px Rauschen ergeben Geschwindigkeit ±5 % und Treffpunkt ≤ 0,3 m; ein Wurf auf die Kamera zu wird `unbestimmt`; 3 Punkte ergeben `unbestimmt`.
- [ ] 4.3 Befehl `hb ball --run DIR` mit Ballfarbe per Klick (optional), Verknüpfung mit `shots.json`; Abschnitt in `README.md`. Prüfen: Test mit synthetischem Run erzeugt `ball.csv` und `flights.json`, ein erfasster Wurf ist verknüpft.

## 5. Analysen und Videos

- [x] 5.1 Paket `internal/stats` (ohne OpenCV): Laufleistung, Ballbesitz mit Hysterese, Angriffe, Pässe/Ballverluste, Formationen, Würfe (Entscheidung 8), CSV-Ausgaben unter `stats/`. Prüfen: Tests decken die Spec-Szenarien ab: stillstehender Spieler ≤ 1 m in 10 s, Lücke zählt nicht, Pass 7→11, abgefangener Ball, flache Abwehr = 6:0, 4 Abwehrspieler = unbekannt.
- [ ] 5.2 Bilder: Heatmaps je Mannschaft/Spieler (Angriff/Abwehr), Formationsbild, Passnetz, Wurfkarte mit gekrümmten Bahnen; Befehl `hb stats --run DIR`. Prüfen: Test mit synthetischen Wegen erzeugt alle Dateien; Heatmap-Masse liegt dort, wo die Wege verlaufen.
- [ ] 5.3 `hb tracking-video --run DIR [--start --end]` und gekrümmte Bahn in `hb analysis-video` (Entscheidung 9). Farblegende in `README.md`. Prüfen: Test mit synthetischem Run: Fußkreis an der projizierten Position, Ballmarke am Ball, Minimap zeigt alle gemessenen Spieler; Farblegende der README stimmt mit den Konstanten überein.

## 6. Abnahme am Testvideo

- [ ] 6.1 `hb evaluate --players --n 20` und `hb evaluate --ball --n 50` umsetzen (Entscheidung 9) und am Testvideo durchführen. Prüfen: Erkennungsrate Spieler, mittlere Positionsabweichung, Ball-Trefferquote, Fehlfunde und Bahnabweichung der erfassten Tore in `evaluation.json`; Verwechslungen je Minute aus 3 Ausschnitten à 30 s im Prüfwerkzeug gezählt.
- [ ] 6.2 `hb stats` und `hb tracking-video` am Testvideo erzeugen und sichten (Wege bleiben bei Schwenks am Spieler, Ballbahn plausibel, Formationen und Passnetz schlüssig). Prüfen: README-Abschnitt „Spike-Ergebnis Spieler- und Balltracking“ mit Kennzahlen (Erkennungsrate, Positionsfehler, Verwechslungen/min, Nummern automatisch/manuell, Ball gefunden, Bahnfehler, Rechenzeit je Schritt und hochgerechnet auf ein Spiel), Erkenntnissen und Empfehlung (u. a. ob Feintuning nötig ist).
