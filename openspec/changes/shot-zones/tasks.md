# Tasks

## 1. Zonen und Wurfangaben (hb scenes)
- [x] 1.1 `shot_zone` mit 10 Zonen (D1), Konstanten, Tests (Szenarien der Spec)
- [x] 1.2 `Shot.shot_type`, `Shot.result`; Vorbelegung aus Konter / 2. Welle; Kategorien
- [x] 1.3 `Edit.zone`, `Edit.shot_type`, `Edit.shot_result` in `apply_edit`; Tests
- [x] 1.4 Zonenliste in `matchstats` und Bericht

## 2. Viewer-Wurfbild
- [x] 2.1 `model::ZONES` (10), Wurfart und Ergebnis im Modell
- [x] 2.2 Halbfeld mit Zonen-Flächen, Tore/Würfe, Quote-Farbe; Klick wählt Zone
- [x] 2.3 Detail einer Zone: Punkte, Ecken, Liste mit Abspielen, Gegner-Quote

## 3. Würfe erfassen (3B)
- [x] 3.1 Reihe der unvollständigen Würfe, Schleife im Video, Fortschritt
- [x] 3.2 Seitenleiste: Zone, Ecke, Ergebnis, Wurfart, Werfer; weiter, zurück, überspringen, beenden
- [x] 3.3 Store: Zone, Wurfart, Ergebnis, Werfer setzen

## 4. Abnahme
- [ ] 4.1 19.12. auf einer Kopie: `hb scenes`, Zonen plausibel, Wurfbild und Erfassen mit der Maus prüfen
- [ ] 4.2 `cargo test --workspace`, `make viewer-test`, `make vet`
