# Tasks

## 1. Build für Apple Silicon

- [x] 1.1 OpenCV statisch für arm64 cross-bauen (`make m2-opencv`). Prüfen: `lipo -info` der Bibliotheken zeigt arm64; Go-Testprogramm mit gocv baut für darwin/arm64.
- [x] 1.2 Swift-Helfer `tools/sam3` (`hb-sam3 detect`): Video lesen, jeder n-te Frame, Textprompt, CSV nach stdout. Prüfen: baut für arm64 (`make m2-sam3`); Protokoll-Test mit Fake-Helfer in Go.
- [x] 1.3 Einbetten und Entpacken (`internal/assets`): ORT-dylib, `hb-sam3`, Bundles; Cache mit Prüfsumme. Prüfen: Go-Test entpackt ein Testarchiv, zweiter Aufruf entpackt nicht erneut.
- [x] 1.4 `hb setup` (Modelle laden, Prüfsummen) und `hb doctor` (Selbsttest, SAM-Zeit je Bild); Modellpfade mit Rückfall auf den Modellordner. Prüfen: Tests der Pfadwahl; `make m2` erzeugt eine arm64-Datei, ad-hoc signiert.
- [ ] 1.5 Stufe 1 auf dem M2 (Nutzer): `hb setup`, `hb doctor`. Prüfen: Ausgabe des Nutzers (Erfolg, Zeit je Bild).

## 2. Ball und Ballbesitz

- [x] 2.1 `hb ball-sam3 --run DIR [--step N]`: ruft den Helfer, schreibt `ball_sam3.csv` (Frame, Zeit, Bildpunkt, Feldpunkt, Sicherheit). Prüfen: Test mit Fake-Helfer.
- [x] 2.2 `hb possession --run DIR`: Ballhalter/freier Ball je 0,2 s, Messung gegen `possession_gt.csv`. Prüfen: Tests (Halter zwischen Funden, Pass, Lücke).
- [x] 2.3 Tracking-Video: Ballweg, Ballhalter hervorgehoben, Schiedsrichter gekennzeichnet. Prüfen: Einzelbild mit synthetischen Daten.

## 3. Gesamtlauf und Messung

- [x] 3.1 `hb analyze --run DIR` mit Laufzeit je Schritt, `timings.json`. Prüfen: Test mit Fake-Schritten.
- [x] 3.2 Paket für den M2: `hb` (arm64) plus Anleitung `M2.md` (Leonberg-Run kopieren, Großwallstadt kalibrieren). Prüfen: Datei und Anleitung vorhanden.
- [ ] 3.3 Stufe 2 und 3 auf dem M2 (Nutzer): Leonberg mit Messung (Nummern, Ballbesitz), Großwallstadt. Ergebnisse und Laufzeiten im README. Prüfen: Zahlen vom Nutzerlauf eingetragen.
