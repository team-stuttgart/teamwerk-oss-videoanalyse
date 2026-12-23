# Tasks

## 1. Messen

- [x] 1.1 Prüfsatz von Hand: 30 Zeitpunkte, Ausschnitte ±3 s je Weg (`.deps/tools/gtsheet`), `gt_numbers.csv` im Run. Prüfen: Ausgangswerte gemessen (28 % richtig, 14 % falsch, 39,5 % mit Nummer).
- [x] 1.2 `hb players` meldet Anteil mit Nummer und – mit Handbeschriftung – richtig/falsch/ohne. Prüfen: Test `TestMeasureNumbers`.

## 2. Lesen

- [x] 2.1 PP-OCR-Leser (`jersey.PPReader`), Modell in `make models` mit Prüfsumme. Prüfen: Vergleich der Leser am Prüfsatz (`.deps/tools/ocreval`).
- [x] 2.2 Decodierung gegen den Kader der Trikotfarbe, kalibrierte Kombination beider Leser, einstellige Nummern nur bei Übereinstimmung. Prüfen: Test `TestCalibrated`.

## 3. Zuordnen

- [x] 3.1 Wegstücke (Auswechselraum, Lücke, Kontakt) und globale Zuordnung mit Verdrängung (`identity.AssignGlobal`); alte Abschnittslogik entfernt. Prüfen: Tests für sichere Lesung, Auswechselraum, doppelte Nummer, Wegtausch, Erscheinungsbild.
- [x] 3.2 Ausschluss-Durchlauf und Lückenfüllung. Prüfen: Test `TestGlobalExclusionGivesFreeNumber`.

## 4. Ergebnis

- [x] 4.1 Kette am Testausschnitt (Profil `mittel` und `langsam`), Prüfsatz und unabhängiger Prüfsatz. Prüfen: ≥ 90 % mit Nummer, ≥ 90 % richtig; Werte im README.
