# Tasks

## 1. Zeitleiste und Fenster
- [x] 1.1 `timeline::show` liefert Aktionen; Zonen Scrubben/Bearbeiten; Maßstab beim Ziehen eingefroren; Zeiger; Tests für Treffer und Aktionen
- [x] 1.2 App führt Mark/Move/Trim/Select/Edit aus (Store, `scene_edits.json`)
- [x] 1.3 Tag-Fenster über dem Bereich der Zeitleiste; Fehlerart bei Ballverlust; Hilfezeile neu

## 2. Szenenliste nach Angriffen
- [x] 2.1 `model::possessions` mit Ergebnis und Kindern; Tests
- [x] 2.2 Reiter SZENEN mit Angriffszeilen, Aufklappen, Umschalter „alle Szenen“, Filter Team/Ergebnis; J/K je Angriff

## 3. Playlists
- [x] 3.1 `playlists.json` laden/speichern; Tests
- [x] 3.2 Reiter PLAYLISTS: anlegen, umbenennen, löschen, Einträge ordnen, Notiz, L und Kontextmenü zum Hinzufügen
- [x] 3.3 Abspielen am Stück mit Notiz über dem Video
- [x] 3.4 `hb clips --keys` (Reihenfolge); Export aus dem Viewer

## 4. Auswertung
- [x] 4.1 `analysis.rs`: Kennzahlen mit Schlüsseln, Abschnitte 10 min Spielzeit, Trichter mit Fehlerart je Angriffsart; Tests
- [x] 4.2 Ansicht AUSWERTUNG mit Reitern; Klick → Filter + Video
- [x] 4.3 Kurzbericht (8 Kennzahlen, Auffälligkeiten, Tore je 10 min)
- [x] 4.4 Würfe nach Position mit Torecken
- [x] 4.5 Spieler-Tabelle
- [x] 4.6 Matrix als Trichter mit Fehlerart; Reiter MATRIX/STATISTIK aus der Seitenleiste entfernen

## 5. Abschluss
- [x] 5.1 README, Hilfe
- [x] 5.2 `cargo test --workspace`, `make viewer-test`, Screenshots am 19.12. (lokal) und Mausbedienung prüfen
