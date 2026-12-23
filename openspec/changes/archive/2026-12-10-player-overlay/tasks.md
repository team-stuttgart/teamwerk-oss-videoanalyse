# Tasks

## 1. Daten

- [x] 1.1 `tracks.rs`: Laden von `tracks.csv`, `poses.csv`, `calibration.json`; Index Bild/Zeit; Projektion; Tests: Projektion gegen gemessene Fußpunkte des Testlaufs (Median < 5 px, übersprungen ohne Run), Zeit → Bild, Laufweg
- [x] 1.2 `model`: Spieler-Filter, Spielerliste aus den Wegen, Laufwerte aus `stats/players.csv`; Tests

## 2. Viewer

- [x] 2.1 `overlay.rs`: Ringe, Nummern, SR/TW, Spotlight mit Chip und Laufweg; Ladethread
- [x] 2.2 `app`: Ebenen-Chips und Tasten 1/2/3, Spieler-Auswahl in der Kopfzeile mit Laufwerten, `--player heim:8` für Prüfskripte; clippy sauber
- [x] 2.3 README

## 3. Prüfung

- [x] 3.1 Testlauf: Bildschirmfoto bei 182,65 s (Ringe an den Füßen, Spotlight auf #8 über die Szene); mit `--player heim:8` Liste gefiltert; Kameraschwenk: Laufweg bleibt am Boden (Bild während eines Schwenks)
