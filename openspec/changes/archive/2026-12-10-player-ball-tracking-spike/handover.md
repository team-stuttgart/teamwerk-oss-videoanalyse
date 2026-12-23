# Übergabe: Stand der Umsetzung (2026-10-05)

Ziel (vom Nutzer per `/goal` gesetzt): Für die ersten 5 min des Videos (0–300 s) liegen Spieler,
Wege, Ballflugbahnen usw. vor, und die Tore und Torschützen werden passend zum Spielbericht
erkannt. **Noch nicht erreicht**: Daten für 0–300 s sind erst nach Abschluss von `hb detect`
vollständig; die Torzeitpunkte werden gefunden, die Torschützen-Nummern noch nicht zuverlässig.

## Stand nach vollständigem Lauf 0–300 s (Ende der Sitzung)

`hb detect` ist **fertig** (8869 Frames, 93,9 min). Danach gelaufen: `players`, `ball`,
`scoreboard --step 1`, `goals`, `stats`. Alle Ausgaben liegen im Run-Verzeichnis.

- Personen: 123 096 Erkennungen (12 728 Zuschauer verworfen); 65 Wege, mittlere Dauer 113 s,
  20 mit Rückennummer (23 670 Ausschnitte gelesen).
- Ball: in 6457 Frames, 133 Flüge, davon 9 mit 3D-Bahn.
- Statistik: Ballbesitz heim 181 s / gast 116 s, 37 Pässe, 37 Ballverluste (Ballspur verrauscht,
  daher nur grob); Formationen meist „andere“ (Kalibrierung an den Seiten ungenau).
- `hb goals`: genau die 4 Tore im Bereich, **Torschützen 0 von 4**:

| Tor | Torzeitpunkt | Schütze laut Werkzeug |
|---|---|---|
| 1:0 #21 heim | 32,7 s (im Video bestätigt) | Weg 18, keine Nummer |
| 1:1 #73 gast | 68,6 s (plausibel) | Weg 17, keine Nummer |
| 2:1 #8 heim | 187,2 s (ungeprüft) | Weg 13 → #7 |
| 2:2 7m #77 gast | 242,8 s, über 7m-Position (ungeprüft; Sichtung deutete auf ~251,5 s) | Weg 34 → #54 |

Nächster sinnvoller Schritt: Torzeitpunkte 3 und 4 im Video prüfen (`.deps/tools/frames.sh`),
dann Schritt 2 unten (Schützen im Bild per IoU verfolgen und dort Nummern lesen).

## Nachtrag (spätere Sitzung am 2026-10-05): Torschützen

Umgesetzt, Torschützen weiterhin 0 von 4 (Torzeitpunkte 4 von 4: 33,7 / 68,3 / 187,4 / 251–255 s):
- Tracker: keine Zuordnung über Heim/Gast hinweg (`Obs.Group`); Torwart = Erkennung < 4 m vor
  der Tormitte ohne Feldspielerfarbe, eigene Gruppe je Tor; Torwart-Rolle aus der Torseite
  (Heimseite aus dem Anwurf, Hinweis des Nutzers: Torhüter haben eigene Farben).
- Nummern: Dekodierung gegen beide Kader (Weg-Rolle kann falsch sein), Exklusivität je Nummer,
  Morphologisches Öffnen, zusätzlich Binärausschnitt als Eingabe; `Lenient`-Modus.
- `internal/identity`: Wegstücke an Lücken/Kontakten, Anker p ≥ 0,9, Weitergabe über
  plausible Anschlüsse. Gibt Nummern zu weit weiter, hilft den Torschützen nicht.
- `internal/goalscmd`: gezielte Lesung aller Ausschnitte des Schützen-Wegs ±15 s.

Befund: Die Schützen werfen von der fernen Seite (55–90 px hoch, Nummer 8–12 px); #21 und #73
wurden in 300 s nie gelesen. Die „77“ des 7m-Werfers ist bei 244 s mit bloßem Auge lesbar, das
CRNN liefert dort aber „1“/leer. Wege wechseln weiter Spieler (z. B. Weg 37 bei 186 s und 191 s).
Empfehlung an den Nutzer (Entscheidung offen): halbautomatische Bestätigung je Tor in
`hb goals` und/oder Aufnahmen in 1080p/4K; ggf. eigener Ziffernklassifikator statt CRNN.

## Nachtrag: Geisterspieler (Hinweis des Nutzers)

Wege, die quer übers Feld „fliegen“, kamen von zu langer Vorhersage (2 s mit voller
Geschwindigkeit) und von Linien über Lücken im Video. Jetzt: Vorhersage höchstens 0,8 s mit
abklingender Geschwindigkeit, Wiederaufnahme bis 12 s mit höchstens 6 m/s, Schweife im Video
werden an Lücken/Sprüngen unterbrochen, und je Frame gilt die Regel 6 Feldspieler + 1 Torwart
je Mannschaft, 2 Schiris (`players.MaxPerFrame`; überzählige Positionen fallen weg, zuerst
vorhergesagte, dann die kürzester Wege). `tracking.mp4` neu gerendert.

## Weitermachen

```bash
cd ~/Dev/video-analysis-test
R=runs/leonberg-2026-09-20-h1
make build                                   # OpenCV mit ONNX unter ~/.local/opencv/4.13.0-onnx
# hb detect ist fertig; nur nach Änderungen in internal/detect neu laufen lassen.
# Kette (jeweils nach Codeänderungen der Stufe neu):
bin/hb players --run $R      # ~2-3 min, nutzt teams.json (Rollen sind eingetragen)
bin/hb ball --run $R
bin/hb scoreboard --run $R --step 1
bin/hb goals --run $R        # Vergleich mit dem Bericht auf der Konsole, goals.json
bin/hb stats --run $R
bin/hb tracking-video --run $R --start 0 --end 300   # oder --frame N für Einzelbilder
```

Wurde `hb detect` neu gestartet, nachdem Code in `internal/detect` geändert wurde, vorher
`detections.csv`, `ball_candidates.csv`, `detect_progress.txt` löschen (sonst gemischte Stände).
Nach Änderungen an cgo-Flags/OpenCV: `go clean -cache` (sonst linkt Go die alte OpenCV).

## Run-Verzeichnis `runs/leonberg-2026-09-20-h1` (gitignoriert, enthält Personenbezug)

Neu aufgebaut, das alte war nicht mehr vorhanden:
- `hb keyframes … --start 0 --end 300`: 18 Schlüsselbilder.
- `annotations.json`: nur die 8 Torpfosten (unten/oben, beide Tore), aus Schlüsselbildern
  abgelesen (Hilfsskripte `.deps/tools/zoom.py`, `montage.py`). `hb solve`: C = (0,25 / −16,21 /
  4,23) m, Restfehler 3,1 px, keine Kontrollpunkte. An den Toren genau; in der Feldmitte und an
  den Seiten vermutlich 1–3 m daneben (Feldlinien im Overlay passen nicht). Die
  Handball-Linien der Halle sind dünne rote Linien zwischen vielen anderen; mit `hb annotate`
  plus 7m-/9m-Marken nachkalibrieren würde helfen.
- `poses.csv`: `hb track` 0–300 s, 98,3 % ok.
- `events.csv`, `match.json` aus `spielbericht-17.pdf` (Skript `.deps/tools/report2events.py`);
  `match.json` hat zusätzlich `"roster": {"heim": [...], "gast": [...]}` (Kaderlisten).
- `teams.json`: 8 Farbgruppen, Rollen eingetragen. **Heim (Leonberg) = gelb, Gast (Stuttgart)
  = schwarz**, Torwart orange (#22, rechtes Tor) = `tw_gast`, Torwart mint (linkes Tor) =
  `tw_heim`. Gruppe 6 (mint) enthält auch Schiedsrichter.
- `scoreboard.json`: Ecken der Anzeigetafel in Frame 1200 und Lage der Ziffernzellen.

## Neuer Code (alle Tests grün: `make test-pure`, `go vet ./...`)

| Paket / Befehl | Inhalt |
|---|---|
| `internal/detections` | Formate `detections.csv`, `ball_candidates.csv` (rein) |
| `internal/detect`, `hb detect` | YOLOX-S auf 2 Kacheln 704×704, Farbmerkmale, Bewegungskandidaten mit Kamerakompensation |
| `internal/mot` | Tracker in Feldkoordinaten (Kalman, Hungarian), Glättung (rein) |
| `internal/teams` | k-Means, Rollen, Mehrheit (rein) |
| `internal/jersey` | Rückennummer: Ziffern-Blobs suchen (beide Polaritäten), CRNN, CTC-Dekodierung auf Kadernummern |
| `internal/players`, `hb players` | Wege, Rollen, Zuschauerfilter (nahe Seitenlinie, scheinbare Größe), Nummern exklusiv je Zeitraum |
| `internal/tracks` | `tracks.csv` lesen (rein) |
| `internal/ball`, `internal/ballistics`, `internal/ballcmd`, `hb ball` | Ballspur, Abschnitte, 3D-Parabel mit Werfer-Prior |
| `internal/scoreboard`, `hb scoreboard` | Tafel entzerren, Siebensegment lesen |
| `internal/boardtime` | Spielstand-Zeitachse, Uhr-Anker (rein) |
| `internal/goals`, `hb goals` | Tore aus Bericht + Tafel + Uhr, Torzeitpunkt, Schütze, Abgleich |
| `internal/stats`, `hb stats` | Laufleistung, Formationen, Ballbesitz, Pässe, Heatmaps, Passnetz (rein) |
| `internal/trackviz`, `hb tracking-video` | Video/Einzelbilder mit Wegen, Nummern, Ball, Minimap |
| `internal/vision` | `ReadAt` sucht jetzt per Zeitstempel (AVFoundation positioniert per Frame-Nummer falsch) |

Build: `Makefile` baut OpenCV mit ONNX (gebündeltes Protobuf; Homebrew-`protobuf` wird
während des Baus entlinkt), `make models` (YOLOX-S/M, CRNN mit SHA-256), `make check-deps`
prüft ONNX-Import und Modelle. README Abschnitt 8 beschreibt die neuen Befehle.

## Ergebnisse bisher (mit Erkennung bis ~126 s)

Tore im Bereich 0–300 s laut Bericht: 1:0 #21 (heim), 1:1 #73 (gast), 2:1 #8 (heim),
2:2 7m #77 (gast).

| Tor | Tafelwechsel | gefundener Torzeitpunkt | Prüfung im Video | Schütze erkannt |
|---|---|---|---|---|
| 1:0 #21 | 37,3 → 38,6 s | 32,7 s | richtig (Wurf vom fernen Flügel ~32,9 s) | Weg 18, Nummer nie gelesen |
| 1:1 #73 | 42,9 → 72,8 s | 68,6 s | plausibel (Gast läuft ab 68,2 s zurück) | Weg 17 → #38 (falsch) |
| 2:1 #8 | einmal gelesen 192,6 s (Uhr 2:58) | – | – | Weg #8 wird gut gelesen (Weg 34) |
| 2:2 7m #77 | → 255,0 s | – | Tor vermutlich ~251,5 s am linken Tor | „77“ ist lesbar (0,98) |

Erkenntnisse:
- Anzeigetafel ist zuverlässig für Torzeitpunkte; sie wechselt bis ~6 s nach dem Wurf.
- Ball bei 720p: Erkenner findet fast nichts, Bewegungskandidaten sind meist Rauschen
  (Arme/Beine); die 3D-Flüge sind überwiegend unbrauchbar. Für die Torschützen nicht nutzbar.
- Rückennummern sind meist 15–20 px hoch; lesbar v. a. nahe der Kamera. Wege wechseln beim
  Kreuzen den Spieler (z. B. #77 als #54 beschriftet) – größte Fehlerquelle.

## Nächste Schritte (Vorschlag)

1. `hb detect` zu Ende laufen lassen, dann die Kette oben für 0–300 s ausführen und alle
   4 Tore prüfen (`goals.json`, Einzelbilder mit `hb tracking-video --frame`).
2. Torschützen robuster: den Schützen ab dem Torzeitpunkt im **Bild** kurzfristig verfolgen
   (IoU der Personenkästen, ±10 s), dabei alle Ausschnitte lesen, statt sich auf die
   Feld-Wege zu verlassen (die beim Kreuzen wechseln).
3. 7m-Tor: Prüfen, ob der Werfer auf der 7m-Marke gefunden wird (Toleranz 1,5 m).
4. Kalibrierung mit mehr Punkten verbessern (7m-/9m-Marken, Mittellinie orange).
5. Danach `tasks.md` abhaken, README-Abschnitt „Spike-Ergebnis Spieler- und Balltracking“.

Hilfsskripte (gitignoriert) in `.deps/tools/`: `zoom.py` (Ausschnitt mit Pixelraster),
`frames.sh T0 T1 STEP OUT [crop]` (Bildserie), `montage.py`, `report2events.py`,
`sbdebug`/`ocr` (Go-Debugprogramme für Tafel und Nummern).
