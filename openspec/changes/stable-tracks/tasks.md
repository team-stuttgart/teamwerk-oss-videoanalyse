# Tasks

## 1. Messen
- [x] 1.1 `hb inspect --flicker`: kurze Stücke (< 0,5 s) nach Nummer und Status sowie Hin-und-her-Wechsel ausgeben; Test mit kleinem tracks-Beispiel
- [x] 1.2 Ausgangswerte für 19.12. (ganzes Spiel und 600–660 s) festhalten

## 2. Viewer
- [x] 2.1 `spielwerk/src/tracks.rs`: Stücke je Weg, Stücke ohne Nummer < 0,5 s ausblenden, Lücken ≤ 0,5 s interpolieren; Unit-Tests
- [ ] 2.2 `overlay.rs` nutzt die gefilterten Zeilen; Viewer-Screenshots 600–660 s prüfen (lokal, nicht veröffentlichen)

## 3. Spielererkennung
- [x] 3.1 Zusammenführen abwechselnder Wege vor `cap_identified` (D1); Tests: verschränkte Wege werden einer, verschiedene Nummern bleiben getrennt
- [x] 3.2 Haltebonus für Anonyme in `cap_identified` (D2); Test: kein Wechsel Bild für Bild
- [x] 3.3 Kurze Schätz-Stücke verwerfen (D3); Test
- [x] 3.4 Ausgabe der Zahlen in `hb players`

## 4. Abnahme
- [ ] 4.1 19.12. neu berechnen (`hb players`, `hb scenes`), Kennzahlen gegen 1.2 (≤ ¼, Nummern-Anteil nicht gesunken), `HB_HOLDOUT` vorher/nachher
- [x] 4.2 `cargo test --workspace`, `make viewer-test`
