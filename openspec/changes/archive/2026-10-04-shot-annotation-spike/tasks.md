# Tasks

## 1. Spielverlauf

- [x] 1.1 `events.py` umsetzen: `events.csv` und `match.json` laden (Spalten und Ereignisarten wie in design.md, Entscheidung 1), Spielstand aus der Folge der Tore nachrechnen und bei Widerspruch mit laufender Nummer und Spielzeit abbrechen. Prüfen: Tests mit einer erfundenen Ereignisdatei laden alle Ereignisse in Reihenfolge; ein manipulierter Spielstand ergibt die erwartete Fehlermeldung.
- [x] 1.2 Den Spielverlauf des Testspiels einmalig aus `spielbericht-17.pdf` (`pdftotext -layout`) mit einem Wegwerf-Skript außerhalb des Repos nach `runs/leonberg-2026-09-20-h1/events.csv` und `match.json` übertragen. Prüfen: `events.py` lädt die Datei ohne Fehler; Endstand der 1. Halbzeit 15:6 und die Zahl der Tore stimmen mit dem Bericht überein; `git status` zeigt keine neuen Dateien mit Namen.

## 2. Zeitabgleich

- [x] 2.1 `timesync.py` umsetzen: Anker (Videozeit, Spielzeit), Zeitfenster je Spielzeit nach design.md (Entscheidung 2), einseitig offene Fenster mit Kennzeichnung „unsicher“ (Videoanfang = Anpfiff), Prüfung auf widersprüchliche Anker, erfasste Würfe als zusätzliche exakte Anker. Prüfen: Ein Test reproduziert das Spec-Szenario (Anker 100 s/1:30 und 450 s/6:32, Tor bei 5:09 → 319 s bis 367 s); weitere Tests decken Widerspruch, offene Fenster und das Schrumpfen der Fenster nach einem erfassten Wurf ab.

## 3. Geometrie der Würfe

- [x] 3.1 Wurfposition (Fußpunkt → Feld) und Treffpunkt (Ballklick → Schnitt mit Torebene x = ±20, Wahl des Tors, Torkoordinaten `b`/`h` aus Sicht des Werfers, Plausibilität ±0,3 m) als Funktionen auf Basis von `camera.py`/`geometry.py` umsetzen. Prüfen: Tests mit der synthetischen Kamera aus `conftest.py` rechnen projizierte Torpunkte (Ecken, Mitte, oberes rechtes Eck aus Werfersicht) für beide Tore auf `b`/`h` mit Abweichung unter 1 cm zurück; ein Punkt 0,5 m neben dem Pfosten wird als unplausibel markiert; ein Frame mit Status `fehlgeschlagen` liefert keine Wurfposition.

## 4. Erfassungswerkzeug

- [x] 4.1 Ablage `shots.json` (Format nach design.md, Entscheidung 5) mit Status je Tor (offen, erfasst, übersprungen mit Begründung), Ankern, autosave und Neuberechnung aus gespeicherten Pixeln (`--recompute`). Prüfen: Tests legen Anker und Würfe an, laden sie neu, überspringen ein Tor mit Begründung und prüfen die Statuszählung sowie die Neuberechnung nach geänderter Kalibrierung.
- [x] 4.2 Frame-Zugriff mit Sprung und LRU-Cache (120 Frames) für Vorwärts- und Rückwärtsschritte. Prüfen: Ein Test mit einem im Test erzeugten Video liefert für Sprünge sowie ±1/±10-Frame-Schritte die richtigen Frame-Nummern und Bilder.
- [x] 4.3 Fenster `hb shots --run DIR` nach design.md (Entscheidung 3): Textleiste mit Tor, Zeitfenster, Fortschritt und Frame-Status; Navigation; Anker per `t` und Zifferneingabe; Erfassung per `w`/`b` und Klick; Überspringen per `x` mit Begründung; Lupe; Tastentabelle als einzige Quelle. Prüfen: Ohne Fenster (wie bei `annotate`) simulierte Tasten und Klicks erzeugen die erwarteten Einträge in `shots.json`; manuell startet das Fenster beim ersten offenen Tor am Fensteranfang.
- [x] 4.4 Erfassung und Tasten von `hb shots` in `README.md` dokumentieren (Ablauf: Anker setzen, Tor suchen, Abwurf und Ball klicken, überspringen). Prüfen: Ein Test vergleicht die Tastentabelle der README mit der im Werkzeug.

## 5. Visualisierung

- [x] 5.1 Zeichenfunktionen für die Einblendungen nach design.md (Entscheidung 6): Spielstand dauerhaft, Infobox, Abwurfmarkierung als projizierter Bodenkreis mit Rückennummer, gestrichelte Linie zum Treffpunkt, hervorgehobener Torrahmen mit Treffpunkt, Feldskizze und Toransicht mit allen bisherigen Würfen (Farbe je Mannschaft, aktuelles Tor hervorgehoben); Umlaute umschreiben. Prüfen: Tests mit synthetischer Kamera und erfundenen Würfen finden die Markierung an der projizierten Bodenposition und den Treffpunkt im Torrahmen; ein `fehlgeschlagen`-Frame enthält nur die Infobox; die Einblendungen zeigen nach dem dritten Tor drei Marker.
- [x] 5.2 `hb analysis-video --run DIR [--start --end]`: Spielstand-Zeitleiste (Ballframe bzw. Fenstermitte), Einblendung je Tor von Abwurf − 2 s bis Ball + 3 s, Ausgabe `analysis.mp4` im Run-Verzeichnis mit Originalauflösung und nominaler Bildrate. Prüfen: Ein Test mit synthetischem Run und kurzem Testvideo zeigt den Spielstandwechsel im Ballframe und die Einblendung genau im vorgesehenen Zeitraum; `ffprobe` meldet Auflösung und Bildrate des Originals.
- [x] 5.3 `hb shotmap --run DIR` erzeugt `shotmap.png` nach design.md (Entscheidung 7). Prüfen: Ein Test mit erfundenen Würfen erzeugt die Datei mit je Mannschaft der erwarteten Zahl Marker; 7m-Tore haben eine eigene Markerform.
- [x] 5.4 `hb analysis-video` und `hb shotmap` in `README.md` dokumentieren, mit Farblegende und Hinweis auf Personenbezug. Prüfen: Ein Test vergleicht die Farblegende der README mit den Farbkonstanten.

## 6. Abnahme am Testvideo

- [x] 6.1 Anker setzen und alle Tore im Bereich 0–600 s mit `hb shots` erfassen oder mit Begründung überspringen; Zeit je Tor notieren. Prüfen: `hb shots` meldet keine offenen Tore; die 7m-Tore liegen auf der 7m-Linie (Wurfposition etwa 7 m vor dem Tor, Abweichung höchstens 0,5 m).
- [x] 6.2 `hb analysis-video` und `hb shotmap` am Testvideo erzeugen und sichten: Abwurfmarkierung bleibt bei Schwenks am Boden, Treffpunkte passen zum Video, Spielstand wechselt beim Tor. Prüfen: Ergebnis mit Kennzahlen (Tore erfasst/übersprungen, Zeit je Tor, unplausible Treffpunkte, Anteil interpolierter Frames) und Empfehlung für Phase 2 im README-Abschnitt „Spike-Ergebnis Wurfanalyse“ festgehalten.
