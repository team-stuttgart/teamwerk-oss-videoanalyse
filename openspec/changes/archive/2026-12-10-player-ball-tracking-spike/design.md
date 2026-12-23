# Design

## Context

Vorhanden (Go, `cmd/hb`, `internal/…`):
- `geometry.LoadCalibration(runDir)` liefert je Frame Rotation und Status aus `poses.csv`; `PixelToCourt(frame, u, v)` (Boden, z = 0) und `CourtToPixel(frame, x, y, z)`. Die Kamera dreht nur, das Projektionszentrum `C` ist fest (`camera.PixelToWorldRay`, `IntersectPlane`).
- `vision.Reader` liest sequenziell (`Frames`) und gezielt (`ReadAt`), `vision.Writer` schreibt per ffmpeg-Pipe. OpenCV liest seit dem Umbau auf den eigenen Build über AVFoundation.
- `overlay` (Projektion, Infoboxen), `annotate`/`shots` (OpenCV-Fenster mit Lupe, Tastentabelle als einzige Quelle, autosave), `shots.json` mit Abwurf (Frame, u/v, x/y) und Treffpunkt (Tor, b/h), `events.csv` mit Rückennummer und Mannschaft.
- Testvideo `runs/leonberg-2026-09-20-h1`: 1280 × 720, ca. 29,6 Bilder/s, 0–600 s, 98 % `ok`. Spieler sind auf der nahen Seite ca. 150–250 px hoch, auf der fernen ca. 60–90 px; der Ball hat je nach Entfernung 6–15 px Durchmesser und ist im Flug oft verwischt.
- Rechner: Intel-Mac (x86_64, 6 Kerne), keine nutzbare GPU. OpenCV 4.13 aus `make opencv`, derzeit **ohne Protobuf** und damit ohne ONNX-Import.

## Goals / Non-Goals

**Goals:**
- Eine Pipeline aus getrennten Schritten mit Zwischenergebnissen im Run-Verzeichnis: Erkennung (teuer, einmal) → Verfolgung/Ball (Sekunden bis Minuten, beliebig oft) → Analysen.
- Am Ende des Spikes belastbare Zahlen: Wie gut sind Personen-, Ball- und Nummernerkennung mit vortrainierten Netzen, und wie lange dauert ein Spiel?
- Wiederverwendbare Formate (`tracks.csv`, `ball.csv`, `flights.json`) für Phase 2.

**Non-Goals:**
- Kein eigenes Training. Falls die Stichproben die Schwellen verfehlen, wird das als Ergebnis festgehalten (mit Empfehlung Feintuning und benötigter Datenmenge).
- Keine Optimierung der Rechenzeit über Bildausschnitt, Frame-Schritt und Threads hinaus (keine Quantisierung, kein Core-ML).
- Prüfwerkzeuge in Spike-Qualität wie `hb shots`.

## Decisions

### 1. Inferenz über OpenCV-DNN in Go, nicht Rust, nicht Python

Die Modelle laufen als ONNX über `gocv.ReadNetFromONNX` im bestehenden `hb`.
- OpenCV ist ohnehin gelinkt, die Vor- und Nachverarbeitung (Blob, NMS) gibt es in gocv. Ein Werkzeug, ein Build.
- *Rust* bringt keinen Vorteil: Die Inferenz läuft dort ebenfalls über C++-Bibliotheken (ONNX Runtime oder OpenCV), und der restliche Code ist Go.
- *ONNX Runtime* (`onnxruntime_go`) ist auf der CPU meist schneller als OpenCV-DNN, braucht aber eine zweite native Bibliothek; Microsoft liefert für macOS x86_64 nicht mehr in jeder Version Binaries. Rückfalloption, falls OpenCV-DNN ein Modell nicht lädt oder mehr als doppelt so langsam ist (Messung in Aufgabe 1).
- *Python/ultralytics*: vom Nutzer abgelehnt.

Die Netze werden hinter einer kleinen Schnittstelle `Detector` gekapselt (Bild rein, Kästen mit Klasse und Wert raus), sodass ein Wechsel der Laufzeit nur ein Paket betrifft.

**Build:** Der Konflikt im letzten Build entsteht, weil das gebündelte Protobuf von OpenCV über einen Include-Pfad `/usr/local/include` die neueren Homebrew-Header (protobuf mit abseil, C++17) findet. Lösung in dieser Reihenfolge:
1. Gebündeltes Protobuf behalten (`BUILD_PROTOBUF=ON`) und verhindern, dass `/usr/local/include` vor dem 3rdparty-Pfad landet: Drittbibliotheken, die OpenCV selbst mitbringt (zlib, libpng, libjpeg, libtiff, libwebp, openjpeg), ebenfalls gebündelt bauen (`BUILD_ZLIB=ON` usw.), sodass keine Homebrew-Bibliothek ihren Include-Pfad einträgt.
2. Falls das nicht reicht: Homebrew-Protobuf verwenden (`BUILD_PROTOBUF=OFF`, `PROTOBUF_UPDATE_FILES=ON`, C++17).
`make opencv` erkennt einen vorhandenen Build ohne ONNX-Import (Prüfprogramm, das ein Mini-ONNX lädt) und baut neu; `make check-deps` prüft den ONNX-Import mit.

### 2. Modelle

| Zweck | Modell | Lizenz | Begründung |
|---|---|---|---|
| Personen, Ball | **YOLOX-m** (COCO; Klassen `person`, `sports ball`), ONNX | Apache-2.0 | Gute Genauigkeit bei kleinen Objekten, freie Lizenz, offizielle ONNX-Exporte, beliebige Eingangsgröße (Vielfaches von 32). |
| Rückennummer | **Texterkennung CRNN** aus dem OpenCV-Model-Zoo (`text_recognition_CRNN_EN`), ONNX | Apache-2.0 | Läuft mit OpenCV-DNN (`TextRecognitionModel`), Vokabular auf Ziffern beschränkbar. |

- Verworfen: Ultralytics YOLOv8/11 (AGPL-3.0, Offenlegungspflicht bei Weitergabe), RT-DETR/D-FINE (besser, aber Transformer-Operatoren laufen in OpenCV-DNN nicht zuverlässig).
- `make models` lädt die Dateien nach `models/` (gitignoriert) und prüft SHA-256-Summen; die URLs stehen im Makefile.
- Eingangsgröße: Der Spike misst YOLOX-m mit 640, 960 und 1280 px Breite auf 50 Frames (Laufzeit, gefundene Personen, gefundene Bälle) und legt den Standard danach fest. Erwartung: 960 als Kompromiss; der Ball braucht eher 1280.
- Bildbereich: Oberhalb der projizierten hinteren Seitenlinie + 3 m Höhe (Tribüne, Decke) wird nicht ausgewertet; der Bereich folgt aus der Kalibrierung je Frame und spart ca. 20–30 % Fläche.

### 3. Erkennung `hb detect --run DIR [--start --end] [--size 960] [--player-step 1]`

Ein Durchlauf je Frame: dekodieren (eigene Goroutine, Puffer von 8 Frames) → Netz → NMS → Ergebnis.
- **Personen**: Fußpunkt = Mitte der Unterkante des Kastens, Feldposition über `PixelToCourt`. Berührt der Kasten den unteren Bildrand, gilt die Position als unsicher (Füße abgeschnitten). Verwerfen außerhalb Spielfeld + 1 m (Torraum und Tor zählen dazu).
- **Merkmale je Person**: Farbmerkmal des Oberkörpers (mittleres Drittel des Kastens in der Breite, 20–50 % der Höhe): Lab-Mittelwert und 16-Bin-Histogramm des Farbtons, für Teamzuordnung und Wiedererkennung. Wird hier berechnet, weil das Bild schon dekodiert ist.
- **Ball-Kandidaten**: alle `sports ball`-Kästen ab Wert 0,05 (absichtlich niedrig) plus Bewegungskandidaten (Entscheidung 6).
- Ausgabe: `detections.csv` (Frame, Zeit, Art, Wert, Kasten, Fußpunkt, x/y, unsicher, Farbmerkmale) und `ball_candidates.csv`; Fortschritt und Hochrechnung der Restzeit auf der Konsole. Abgebrochene Läufe setzen am letzten vollständig geschriebenen Frame fort.

*Alternative:* nur jeden 2. Frame erkennen. Möglich für Personen (`--player-step 2`), nicht für den Ball; deshalb bleibt der Standard jeder Frame, und die Messung zeigt, ob sich der Schritt lohnt.

### 4. Verfolgung in Feldkoordinaten `hb players --run DIR`

Verfahren nach ByteTrack, aber im Feld statt im Bild:
- Zustand je Weg: Kalman-Filter mit konstanter Geschwindigkeit in (x, y), Messrauschen abhängig von der Entfernung zur Kamera (ein Pixel Fehler am Fuß sind fern ca. 5 cm, nah ca. 1 cm).
- Zuordnung je Frame in zwei Stufen (erst sichere, dann unsichere Erkennungen), Kosten = Mahalanobis-Abstand + Gewicht × Farbabstand, ungarische Zuordnung, Grenze 1,5 m.
- **Sichtbarkeit**: Für jeden Weg prüft das System per `CourtToPixel`, ob die vorhergesagte Position im Bild liegt. Außerhalb des Bildausschnitts wird der Weg pausiert (Lücke, keine Vorhersage über mehr als 2 s); im Bild, aber nicht erkannt (Verdeckung), wird bis 2 s vorhergesagt und danach ebenfalls pausiert.
- **Wiederaufnahme** pausierter Wege: Ein neuer Weg wird einem pausierten zugeordnet, wenn Rolle und (falls bekannt) Nummer passen und die nötige Geschwindigkeit ≤ 8 m/s ist; sonst neuer Weg. So entstehen Bruchstücke statt falscher Zusammenführungen; das Zusammenführen erledigen Nummern und der Nutzer.
- Glättung der fertigen Wege mit Rauch-Tung-Striebel (Grundlage für Geschwindigkeiten).
- Ausgabe `tracks.csv`: Frame, Zeit, Weg, Spieler-ID (nach Korrekturen), Rolle, Nummer, x, y (roh und geglättet), u, v, Status (`gemessen`, `vorhergesagt`, `lücke`).

### 5. Rolle und Nummer

- **Rolle**: k-Means (k = 6) über die Farbmerkmale einer Stichprobe aller Erkennungen auf dem Feld. Ein kleines Fenster zeigt je Gruppe 12 Beispielbilder; der Nutzer weist per Taste Heim, Gast, TW Heim, TW Gast, Schiedsrichter oder „verwerfen“ zu → `teams.json`. Rolle je Weg = gewichtete Mehrheit seiner Erkennungen.
- **Nummer**: Je Weg bis zu 30 Kandidatenbilder mit Kastenhöhe ≥ 120 px, verteilt über den Weg; Oberkörper ausschneiden, auf 3× vergrößern, CRNN mit Ziffernvokabular. Gültig sind 1–99 mit Wert ≥ 0,7; Nummer des Wegs = Mehrheit mit mindestens 3 Stimmen, Sicherheit = Stimmenanteil. Die Bilder holt das System per `ReadAt` nach (nur ausgewählte Frames).
- Fern stehende Spieler (Kasten < 120 px) bekommen automatisch keine Nummer; erwartet wird, dass die automatische Erkennung nur einen Teil liefert und der Nutzer den Rest im Prüfwerkzeug setzt.

*Alternative:* spezialisierte Trikotnummer-Modelle (SoccerNet-Challenge). Verworfen für den Spike wegen uneinheitlicher Lizenzen und Export; Kandidat, falls CRNN zu wenig liefert.

### 6. Ball: Kandidaten, Verkettung, Flüge `hb ball --run DIR`

**Bewegungskandidaten** (in `hb detect` berechnet): Weil die Kamera nur dreht, lässt sich das vorige Bild exakt auf das aktuelle abbilden (Homographie `K R₂ R₁ᵀ K⁻¹`, Verzeichnung über eine Remap-Tabelle). Differenzbild → kleine, runde Flecken (3–20 px) außerhalb von Personenkästen bzw. am Rand → Kandidaten mit Größe, Rundheit und Farbabstand zur Ballfarbe (einmal vom Nutzer per Klick auf den Ball bestimmt, sonst ohne).

**Verkettung**: Dynamische Programmierung (Viterbi) über die Kandidaten aller Frames eines Fensters (2 s, gleitend) mit Bewegungsmodell „konstante Beschleunigung im Bild“; Kosten aus Vorhersagefehler, Kandidatenwert und Sprüngen. Fehlende Frames bis 5 in Folge sind erlaubt. Ergebnis: höchstens ein Ball je Frame → `ball.csv`.

**Abschnitte**: Ball in oder an einem Personenkasten (vergrößert um 20 %) ≥ 3 Frames → „am Spieler“; Richtungswechsel nach unten→oben nahe dem Fußpunktniveau → Bodenkontakt; dazwischen freier Flug.

### 7. 3D-Flugbahn

Unbekannte je Flug: Startpunkt `p₀` und Startgeschwindigkeit `v₀` (6 Werte), Bahn `p(t) = p₀ + v₀ t + ½ g t²` mit g = 9,81 m/s² nach unten; Luftwiderstand vernachlässigt (Flüge < 1,5 s).
- Weil die Schwerkraft bekannt ist, ist die Bahn mit **einer** Kamera bestimmbar: Die Fallbeschleunigung legt den Maßstab entlang des Sichtstrahls fest.
- Schätzung: Levenberg-Marquardt auf den Bildfehler (Projektion über `CourtToPixel`), Startwert aus Bodenposition des werfenden Spielers (Höhe 1,8 m) und des Fängers bzw. Tors.
- Zusatzbedingungen als weiche Terme: Start nahe dem Weg des Werfers (0,5 m, Höhe 0,5–2,6 m); bei erfassten Würfen Abwurfposition aus `shots.json` und Durchgang durch den Treffpunkt in der Torebene (x = ±20).
- Bestimmtheit: Aus der Kovarianz der Lösung die Unsicherheit der Position entlang des Sichtstrahls; > 1 m → `unbestimmt`. Zusätzlich unbestimmt bei < 5 Punkten oder Bildfehler > 4 px.
- Ausgabe `flights.json`: Frames, Art (Pass, Wurf, Prellen, unbekannt), `p₀`, `v₀`, Endpunkt, Geschwindigkeit in km/h, Bildfehler, Status, verknüpfter Wurf.

*Alternative:* nur 2D-Bahn im Bild plus Bodenprojektion. Reicht für Ballbesitz, nicht für Abwurfhöhe und Wurfgeschwindigkeit; deshalb 3D, mit Kennzeichnung unbestimmter Flüge.

### 8. Analysen `hb stats --run DIR`

- **Laufleistung**: auf geglätteten Wegen; Strecke nur über gemessene und vorhergesagte Frames (nicht über Lücken). Geschwindigkeitsbereiche Gehen < 2, Traben 2–4, Laufen 4–5,5, Sprint > 5,5 m/s; Sprint = ≥ 1 s über 5,5 m/s. Stillstand: Geschwindigkeit < 0,3 m/s zählt als 0 (Rauschschwelle).
- **Ballbesitz**: Je Frame der Spieler, an dem der Ball ist (Abschnitt „am Spieler“), sonst der letzte; Mannschaftsbesitz mit Hysterese (Wechsel erst nach 0,5 s eindeutigem Besitz). Angriff = Mannschaftsbesitz ≥ 3 s; endet mit Tor (Spielverlauf), Ballverlust oder Ball aus. Pass = freier Flug von Spieler A zu Spieler B derselben Mannschaft, Ballverlust = zu einem Gegner.
- **Formation**: Für jeden Angriff die Zeit, in der der Ball in der Hälfte der Abwehr ist; je Abwehrspieler der Median des Abstands zur eigenen Torlinienmitte minus 6 m. Regeln: Zahl der Spieler mit Abstand > 2,5 m (vorgezogen) und > 5 m (weit vorgezogen) → 0/0 = 6:0, 1/0 = 5:1, 2/0 = 4:2, 2/1 = 3:2:1, sonst „andere“. Torhüter und Schiedsrichter ausgenommen; < 5 gemessene Abwehrspieler → unbekannt.
- **Wurf**: Flüge zum Tor (Endpunkt nahe Torebene, Richtung aufs Tor) und alle erfassten Würfe; Abwurfhöhe, Geschwindigkeit, Flugzeit, Treffpunkt.
- Ausgaben: `stats/players.csv`, `stats/possession.csv`, `stats/passes.csv`, `stats/formations.csv`, `stats/throws.csv`; Bilder `heatmap_<team>.png`, `heatmap_<team>_<nr>.png`, `formations.png`, `passnet_<team>.png`; Zeichnung mit den vorhandenen Feld- und Torskizzen der Wurfkarte.

### 9. Videos und Prüfwerkzeuge

- `hb tracking-video --run DIR`: Originalbild mit Fußkreis in Rollenfarbe, Nummer bzw. Weg-ID, Schweif der letzten 2 s, Ball mit Bildspur und projizierter 3D-Bahn; unten rechts Feldskizze von oben mit allen gemessenen Spielern und Ball. Nutzt `overlay` und `vision.Writer`.
- `hb players --review`: Fenster wie `hb shots` (gleiche Navigation und Lupe). Klick wählt einen Weg; Ziffern + Enter setzen die Nummer; `r` + Ziffer die Rolle; `m` dann Klick auf zweiten Weg = zusammenführen; `s` = Weg am aktuellen Frame trennen; `c` = nächster Nummernkonflikt. Korrekturen in `player_edits.json`; jede Korrektur speichert Frame und Feldposition, um sie nach erneuter Verfolgung dem Weg zuzuordnen, der dort am nächsten ist (≤ 0,5 m).
- `hb evaluate --run DIR --players|--ball [--n 20|50]`: Stichprobenwerkzeug für die Genauigkeitsanforderungen. Zeigt zufällige `ok`-Frames mit den Erkennungen; Nutzer klickt fehlende Spieler, zwei Fußpunkte bzw. den Ball (`0` = nicht sichtbar); Ergebnis in `evaluation.json` und auf der Konsole. Zufallsauswahl mit festem Startwert, damit Läufe vergleichbar sind.

### 10. Paketstruktur

- `internal/detect` (Netz, Vor-/Nachverarbeitung, `Detector`), `internal/detections` (Formate, ohne OpenCV), `internal/mot` (Kalman, Zuordnung, Wege; ohne OpenCV, damit `make test-pure` es testet), `internal/teams`, `internal/jersey`, `internal/ball` (Verkettung, Abschnitte; ohne OpenCV), `internal/ballistics` (3D-Bahn, ohne OpenCV), `internal/stats` (ohne OpenCV), `internal/trackviz` (Videos, Bilder).
- Tests mit synthetischer Kamera wie bisher: erfundene Spielerwege und Ballwürfe werden in die Kamera projiziert, mit Rauschen versehen und zurückgerechnet.

## Risks / Trade-offs

- [Ball zu klein und verwischt für den COCO-Erkenner] → Bewegungskandidaten mit Kamerakompensation als zweite Quelle; Verkettung über Physik statt Einzelbild. Wenn die Stichprobe < 50 % liefert: Ergebnis mit Empfehlung „Ballerkenner feintunen“ (ca. 1 000–2 000 markierte Frames).
- [Pulks am Kreis: Personen überdecken sich, Fußpunkte falsch, Verwechslungen] → unsichere Positionen kennzeichnen, Wege eher brechen als falsch verbinden, Korrektur im Prüfwerkzeug; Verwechslungen je Minute als Kennzahl.
- [Rückennummern fern nicht lesbar] → automatische Nummern nur nah; Nutzerkorrektur ist eingeplant, Aufwand je Halbzeit wird gemessen.
- [Rechenzeit: YOLOX-m bei 960 px auf der CPU ca. 0,2–0,4 s je Frame → 0–600 s ≈ 1–2 h, Halbzeit 3–6 h] → Zwischenergebnisse, Fortsetzen nach Abbruch, Messung der Eingangsgrößen, `--player-step`; ONNX Runtime als Rückfall.
- [3D-Bahn schlecht bestimmt, wenn der Ball fast auf die Kamera zu oder von ihr weg fliegt] → Bestimmtheit aus der Kovarianz, `unbestimmt` statt falscher Werte; die Kamera steht an der Seitenlinie, Würfe gehen meist quer.
- [OpenCV-Build mit Protobuf schlägt wieder fehl] → zwei Wege (Entscheidung 1); notfalls ONNX Runtime für die Inferenz, dann ist Protobuf nicht nötig.
- [Kamera zeigt nur einen Teil des Feldes] → Kennzahlen immer mit gemessener Dauer; Formationen nur bei ≥ 5 gemessenen Abwehrspielern; Ballbesitz bleibt bei Ball außerhalb des Bildes beim letzten Besitzer, höchstens 3 s.
- [Personenbezug] → Wege mit Nummern nur im Run-Verzeichnis, keine Namen in Ausgaben, Testdaten synthetisch.

## Migration Plan

Keine Migration: neue Befehle und Dateien, bestehende Formate unverändert. `make opencv` baut OpenCV einmal neu (ca. 30–60 min); danach laufen alle bisherigen Befehle unverändert. Rückweg: alten Build behalten, bis der neue geprüft ist (Installationsverzeichnis `~/.local/opencv/4.13.0-onnx`, Umschalten über `OPENCV_PREFIX`).
