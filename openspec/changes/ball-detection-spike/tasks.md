# Tasks

## 1. Ball-Wahrheit

- [ ] 1.1 Hilfswerkzeug `.deps/tools/ballsheet`: Frame verkleinert mit Raster plus vergrößerte Kacheln und Nachbarframes; schreibt Kachel-Koordinaten zurück in Bildpixel um. Prüfen: an Frame 36 (Ball im Mittelkreis) liegt die abgelesene Position ≤ 3 px neben der von Hand bestimmten.
- [ ] 1.2 Frames auswählen (100 zufällig über 0–300 s, ≥ 50 aus Flugphasen) und beschriften; `runs/leonberg-2026-09-20-h1/ball_gt.csv`. Prüfen: ≥ 150 gewertete Frames, ≥ 30 Flug, ≥ 20 „nicht sichtbar“.

## 2. Messung

- [ ] 2.1 Messwerkzeug `.deps/tools/balleval`: liest die Ball-Wahrheit und Ballpositionen je Variante (Frame, u, v, Sicherheit), meldet Treffer, Fehlfunde, Treffer im Flug, Treffer bei ≤ 10 % Fehlfunden. Prüfen: Test mit synthetischen Eingaben (bekannte Treffer/Fehlfunde) ergibt die erwarteten Zahlen.
- [ ] 2.2 Referenz: `hb ball` auf den aktuellen Erkennungen neu rechnen; `ball.csv` und die rohen Netz-Kandidaten messen. Prüfen: Kennzahlen beider Zeilen liegen vor.

## 3. Fertige Modelle

- [ ] 3.1 VballNet über `internal/infer` (Eingang/Normierung an klaren Beispielen bestimmt), Varianten ganzes Bild und Kacheln; Ballpositionen auf den beschrifteten Frames schreiben, Rechenzeit je Frame. Prüfen: Kennzahlen beider Varianten aus `balleval`.
- [ ] 3.2 sportcv-ballnet ebenso (Bild auf 1920×1088 gebracht). Prüfen: Kennzahlen aus `balleval` und Rechenzeit je Frame.
- [ ] 3.3 Nur wenn VballNet (Kacheln) im Flug ≥ 40 % Treffer erreicht: Lizenz von TrackNetV3 prüfen, Gewichte (`.pt`) in Go lesen, Netz als ONNX nachbauen und auf der Ball-Wahrheit messen. Sonst als „nicht ausgeführt (Bedingung nicht erfüllt)“ mit dem VballNet-Wert abhaken. Prüfen: Kennzahlen aus `balleval` oder Begründung im README.

## 4. Ergebnis

- [ ] 4.1 README-Abschnitt „Spike-Ergebnis Ballerkennung“: Tabelle je Variante (Treffer, Fehlfunde, Treffer im Flug, Rechenzeit), Stichproben-Bilder, Empfehlung nach der Entscheidungsregel in `design.md`. Prüfen: Abschnitt vorhanden, Zahlen stimmen mit `balleval` überein.
