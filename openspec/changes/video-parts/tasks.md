# Tasks

## 1. Run und Zeitachse
- [x] 1.1 `hb_rundir`: Teileliste `parts.ffconcat` (D1), Summenwerte in `video`, Grenzen, Teil zu Bild/Zeit; Tests: einteiliger Run unverändert, Bild 45 000 → Teil 2
- [x] 1.2 Teile prüfen beim Anlegen (Auflösung, Nennbildrate, lesbar) mit Meldung je Teil; `hb` setup/`set-video --part n` mit Prüfung der Bildanzahl
- [x] 1.3 Testdaten: kurzes Testvideo ohne Neukodieren in drei Teile schneiden, dreiteiliger Test-Run neben dem einteiligen

## 2. Lesen über Teile
- [x] 2.1 `hb_video::Reader` und `FrameSource` über die Teileliste (D2): Gesamtbildnummer → Teil, Wechsel am Teilende, Gesamtzeiten; Tests: gleiche Bilder und Zeiten wie die zusammengefügte Datei
- [x] 2.2 Alle Aufrufer von `open_reader`/`new_frame_source` auf den Run umstellen (analysis, detect, goalscmd, inspect, keyframes, overlay, players, possessionui, scoreboard, shotsui, tracker, trackviz)

## 3. Kamera-Abschnitte
- [x] 3.1 `hb keyframes`: Grobverfolgung je Teil neu, Abgleich eines Teils mit den vorigen Teilen (Probebilder über den Teil verteilt), neuer Abschnitt als Unter-Run `cam<k>/`, `segments.json` (D3)
- [x] 3.2 `hb track` je Abschnitt in eine `poses.csv`; `hb_geometry::load_calibration` lädt alle Abschnitte, `CourtGeometry` wählt nach Bild; Aufrufer ohne Bildnummer umstellen
- [x] 3.3 Analyse hält mit „Eingabe nötig: Feldpunkte für Teil n“; Vermessungs-Bildschirm für einen Abschnitt mit Vorschlag über `hb_solve::transfer` und „gleiche Kamera wie Teil n−1“
- [x] 3.4 Genauigkeitsprüfung je Teil: `hb solve` zeigt den Restfehler je Teil und markiert Teile über der Schwelle
- [x] 3.5 Teil von Hand abtrennen: `hb split-camera --part n [--undo]`, `camera_splits.json` als Eingabe von „Schlüsselbilder“, Hinweis aus `hb solve`, Knopf „Teil n eigens vermessen“ (D3)
- [x] 3.6 Anzeigetafel in Abschnitten k > 0: Suche entlang der Sichtstrahlen (`hb_scoreboard::place`), Lesen mit Hallenposition; Positivtest (19.12. + 15.11., gleiche Halle, Kamera 1,2 m versetzt) und Negativtest (andere Halle)

## 4. Teilgrenzen in den Schritten
- [x] 4.1 Tracker ohne offene Wege über eine Grenze; `fill_gaps`, Überbrücken, Zusammenführen und Ballflüge schließen nicht über Grenzen (D4); Tests
- [x] 4.2 `hb_phases`: Pause der Länge 0 mit Quelle `teil` an jeder Grenze, kein zweiter Uhr-Sprung an der Grenze; Angriffe und Szenen getrennt; Tests
- [x] 4.3 `hb clips`: Eingabe über den concat-Demuxer, Ausschnitte über eine Grenze ohne Lücke (D6)
- [x] 4.4 Analyse-Archiv: Teileliste und Kamera-Abschnitte im Archiv, Prüfung der Teile beim Laden, Videos der Teile aus TeamWERK oder nach Länge, Hochladen an Teil 1 (D8)

## 5. Viewer
- [x] 5.1 `video.rs`: ffmpeg mit concat-Demuxer und Gesamtzeit, Wechsel der Teile ohne Halt (D5)
- [x] 5.2 Zeitleiste mit Teilgrenzen; `--video` nur für einteilige Runs
- [x] 5.3 Spieleliste: „Video fehlt: Teil n (datei)“, „Video wählen“ für einen Teil, Gesamtdauer
- [x] 5.4 Laden aus TeamWERK: Mehrfachauswahl, Reihenfolge mit ↑/↓, natürliche Sortierung nach Titel, Downloads nacheinander mit Gesamtfortschritt (D7)
- [x] 5.5 „Neues Spiel“ lokal: Mehrfachauswahl im Dateidialog (macOS, Windows), Reihenfolge änderbar

## 6. Abnahme
- [x] 6.1 19.12. auf einer Kopie in drei Teile geschnitten analysieren und mit dem einteiligen Run vergleichen (D9: Tore, Szenen ±2 je Art, Nummern-Anteil ±1 Pp, Kontrollpunkte)
- [x] 6.2 Teil aus einem Spiel einer anderen Halle angehängt: neuer Kamera-Abschnitt, Vermessung mit Vorschlag; Teil desselben Spiels: kein neuer Abschnitt
- [x] 6.3 Viewer: Abspielen über die Grenze ohne Halt, Sprung in Teil 3 unter 1 s, Playlist-Export mit Szenen aus Teil 1 und 3 (lokale Screenshots, nicht veröffentlichen)
- [x] 6.4 `cargo test --workspace`, `make viewer-test`, `make vet`
