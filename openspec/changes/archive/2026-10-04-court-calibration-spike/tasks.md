# Tasks

## 1. Projektgerüst

- [x] 1.1 Mit `uv` ein Projekt für Python 3.12 anlegen: `pyproject.toml`, `src/handball_analysis/` und die Abhängigkeiten `opencv-python`, `numpy`, `scipy` sowie `pytest` als Dev-Abhängigkeit. Prüfen: `uv run python -c "import cv2, numpy, scipy; print(cv2.SIFT_create())"` läuft ohne Fehler.
- [x] 1.2 Die CLI `hb` (argparse) als Einstiegspunkt mit leeren Unterbefehlen `keyframes`, `annotate`, `solve`, `track`, `overlay` und `snapshot` anlegen. Prüfen: `uv run hb --help` listet alle Unterbefehle.
- [x] 1.3 `.gitignore` für `runs/`, Videodateien (`*.mp4`, `*.mov`) und die `uv`-/Python-Artefakte anlegen. Prüfen: Die Datei enthält diese Muster.

## 2. Feldmodell

- [x] 2.1 `court.py` mit den IHF-Maßen im Koordinatensystem der Spec umsetzen: Ursprung in der Mitte, x entlang der Seitenlinien, y positiv weg von der Kamera, z nach oben. Dazu gehören die Polylinien (Seiten-, Tor- und Mittellinie, 6m-Torraum, gestrichelte 9m-Linie, 7m-, 4m- und Auswechsellinien) und die Torrahmen in 3D. Prüfen: Tests stellen sicher, dass Ecken bei (±20, ±10), Pfostenfüße bei (±20, ±1.5, 0) und die 7m-Linienmitten bei (±13, 0) liegen und dass jeder Punkt der Torraumlinie 6 m vom nächsten Pfosten bzw. von der Torlinie entfernt ist.
- [x] 2.2 Den benannten Katalog klickbarer Feldpunkte anlegen, einschließlich der Pfostenoberkanten bei z = 2 m und der Zuordnung jedes Punkts zu einer Feldhälfte. Prüfen: Tests stellen sicher, dass die Namen eindeutig sind und alle Punkte innerhalb bzw. auf den Feldgrenzen liegen.

## 3. Kameramodell und Geometrie

- [x] 3.1 `camera.py` umsetzen: Projektion Feld -> Pixel mit `f`, Hauptpunkt, `k1`, `k2`, `C` und `R`; Entzerrung Pixel -> Sichtstrahl (iterative Umkehr der Verzeichnung); Schnitt mit z = 0, wobei bei einem Strahl, der nicht nach unten zeigt, „keine Position“ (`None`) geliefert wird. Prüfen: Tests mit einer synthetischen Kamera zeigen, dass Feld -> Pixel -> Feld auf unter 1 mm zurückführt und ein Pixel an der Decke `None` liefert.
- [x] 3.2 Hilfsfunktionen für Rotationen umsetzen: Quaternion, Achse-Winkel, Ableitung von Schwenk/Neigung/Roll im Feldkoordinatensystem und Slerp. Prüfen: Tests zeigen, dass Umwandlungen hin und zurück verlustfrei sind und dass Slerp bei t = 0, 0,5 und 1 die erwarteten Rotationen liefert.

## 4. Rotationsschätzung

- [x] 4.1 Die RANSAC-Schätzung einer relativen Drehung aus Strahlpaaren umsetzen (2-Punkt-Stichprobe, Kabsch/SVD auf den Inliern, Winkelschwelle), mit Rückgabe von Rotation, Inlierzahl und Inlierquote. Prüfen: Ein Test mit 200 synthetischen Strahlpaaren und 50 % Ausreißern findet die Drehung auf 0,05° genau, und die Inlierquote liegt bei etwa 0,5.
- [x] 4.2 Die Merkmalsbausteine umsetzen: KLT-Verfolgung auf 640×360 für Frame-zu-Frame-Paare und SIFT mit Ratio-Test für Schlüsselbild-Paare. Beide liefern Pixelpaare für 4.1. Prüfen: Ein Test mit einem synthetisch rotierten Bild (über eine Rotations-Homographie gewarptes Testbild) ergibt die bekannte Drehung auf 0,1° genau.

## 5. Bündelausgleichung

- [x] 5.1 Die gemeinsame Optimierung mit `scipy.optimize.least_squares` umsetzen: Residuen (a) aus Merkmalspaaren zwischen Schlüsselbildern und (b) aus zugeordneten Feldpunkten, dünnbesetzte Jakobimatrix, Verlustfunktion `soft_l1`, wahlweise mit festgehaltenem `k2`. Zusätzlich einen Modus nur mit (a), der für die Panoramaerstellung `f`, `k1`, `k2` und die relativen Rotationen liefert. Prüfen: Ein Test mit einer synthetischen Szene (20 Schlüsselbilder, gestörter Startwert) findet `f` auf 0,5 %, `C` auf 5 cm und die Rotationen auf 0,05° genau.
- [x] 5.2 Die Initialisierung per `solvePnP` auf dem Schlüsselbild mit den meisten Zuordnungen umsetzen, mit Weitergabe an die übrigen Schlüsselbilder über die relativen Rotationen. Prüfen: Der Test aus 5.1 konvergiert auch, wenn die Initialisierung nur aus Klickpunkten kommt.

## 6. Video und Run-Verzeichnis

- [x] 6.1 Das Video-Lesen umsetzen (`cv2.VideoCapture`, sequenziell, Zeitbereich, Frame-Nummern des Originals, Warnung bei variabler Bildrate) sowie eine klare Fehlermeldung mit Pfad, wenn die Datei fehlt oder unlesbar ist; in diesem Fall entstehen keine Ausgaben. Prüfen: Ein Test mit einem kleinen, im Test erzeugten Video prüft Frame-Nummern und Zeitbereich; ein Test mit fehlender Datei prüft die Fehlermeldung.
- [x] 6.2 Das Video-Schreiben über eine `ffmpeg`-Pipe umsetzen (`libx264`, `yuv420p`, gleiche Auflösung und FPS). Prüfen: Ein Test schreibt 30 synthetische Frames, und `ffprobe` meldet H.264 mit der erwarteten Auflösung, FPS und Frame-Zahl.
- [x] 6.3 Das Run-Verzeichnis mit `run.json` (Videopfad, FPS, Auflösung, Zeitbereich) und Formatversion anlegen. Prüfen: Ein Test legt einen Run an und lädt ihn wieder.

## 7. Schlüsselbilder und Panorama (`hb keyframes`)

- [x] 7.1 Die grobe Spur umsetzen: 5 FPS, 640×360, KLT plus Rotations-RANSAC, Messung der Laplace-Schärfe. Danach die Auswahl je ca. 8° Schwenk (schärfstes Bild mit hoher Inlierquote) und das Speichern von `keyframes.json` und `keyframes/*.jpg`. Prüfen: Auf dem Testvideo (Ausschnitt 0–600 s) entstehen 15–30 scharfe Schlüsselbilder, die beide Tore zeigen (Sichtprüfung der JPGs).
- [x] 7.2 Den SIFT-Abgleich zwischen überlappenden Schlüsselbildern und die Bündelausgleichung nur mit (a) einbauen. Danach das equirektangulare `panorama.jpg` rendern und den Abdeckungsbereich in `keyframes.json` und auf der Konsole ausgeben, mit Hinweis bei unvollständiger Abdeckung. Prüfen: Das Panorama des Testvideos zeigt die ganze Halle mit beiden Toren ohne sichtbare Doppelkanten an Bannern und Pfeilern.
- [x] 7.3 Den Ablauf `hb keyframes` in einer `README.md` dokumentieren (Installation mit `uv`, Aufruf, Ausgaben im Run-Verzeichnis). Prüfen: Der dokumentierte Befehl läuft so, wie er dort steht.

## 8. Klick-Werkzeug (`hb annotate`)

- [x] 8.1 Das OpenCV-Fenster umsetzen: Schlüsselbild in voller Auflösung, Textleiste mit Katalog und Tasten, Navigation mit Pfeiltasten und Alternativtasten `a`/`d`, Katalogwahl mit `n`/`p`, Setzen per Klick, Verschieben per Ziehen, Löschen mit `Entf`, Kontrollpunkt mit `k`, Lupe. Jede Änderung wird automatisch in `annotations.json` gespeichert. Prüfen: Manuell Punkte setzen, das Fenster schließen, neu starten; alle Punkte sind wieder da und lassen sich verschieben und löschen.
- [x] 8.2 Liegt eine `calibration.json` vor, die projizierten Katalogpunkte als Vorschläge einblenden und Zuordnungen mit auffälligem Restfehler farblich hervorheben. Prüfen: Nach einem ersten `hb solve` (Gruppe 9) erscheinen die Vorschläge nahe den echten Feldpunkten, und ein absichtlicher Fehlklick wird rot markiert.
- [x] 8.3 Die Bedienung von `hb annotate` in `README.md` dokumentieren (Tasten, Kontrollpunkte, empfohlene Punktverteilung über beide Hälften und die Bildränder). Prüfen: Die Tastenliste in der README stimmt mit der Textleiste im Fenster überein.

## 9. Kameramodell schätzen (`hb solve`)

- [x] 9.1 `hb solve` umsetzen: Mindestbedingungen prüfen (mindestens 8 Schätzpunkte, beide Hälften; sonst Abbruch mit konkreter Angabe, was fehlt), initialisieren, gemeinsam optimieren, Restfehler je Punkt berechnen, Ausreißer markieren, `calibration.json` schreiben. Prüfen: Ein Test mit einer synthetischen `annotations.json` mit 6 Punkten liefert die erwartete Fehlermeldung; ein Test mit gültigen synthetischen Daten schreibt eine vollständige `calibration.json`.
- [x] 9.2 Den Genauigkeitsbericht umsetzen: Abweichung jedes Kontrollpunkts in Metern auf dem Boden, Mittelwerte und Erfüllung der Kriterien (mittlerer Restfehler höchstens 3 px, Kontrollpunkte höchstens 0,5 m), sowohl auf der Konsole als auch in `calibration.json`. Prüfen: Der synthetische Test aus 9.1 mit 3 Kontrollpunkten meldet „erfüllt“, und mit einem um 1 m verschobenen Kontrollpunkt meldet er „nicht erfüllt“.
- [x] 9.3 `geometry.py` als öffentliche Schnittstelle umsetzen: `load_calibration(run_dir)`, `pixel_to_court(frame, u, v)` und `court_to_pixel(frame, x, y, z)` auf Basis von `calibration.json` und `poses.csv`, mit `None` bei Frames mit Status `fehlgeschlagen`. Prüfen: Ein Test mit einem synthetischen Run zeigt, dass die Umrechnung ohne Neuberechnung funktioniert und Pixel -> Feld -> Pixel zurückführt.

## 10. Ausrichtung pro Frame (`hb track`)

- [x] 10.1 Die Verkettung Frame zu Frame (KLT plus RANSAC) und die Verankerung gegen die 1–2 nächsten Schlüsselbilder umsetzen: alle 15 Frames, bei zu wenigen Inliern und zwingend nach jeder Lücke. Prüfen: Ein synthetischer Test (Bildfolge aus einem Panorama mit bekannten Drehungen) zeigt nach 1000 Frames einen Drift unter 0,1°.
- [x] 10.2 Die Statuslogik umsetzen (`ok`, `interpoliert` per Slerp bei Lücken bis 3 s, `fehlgeschlagen` darüber; Unschärfe unter 50 % des gleitenden Medians über ±2 s), mit konfigurierbaren Schwellen. Danach `poses.csv` mit `frame, time_s, qw, qx, qy, qz, pan_deg, tilt_deg, roll_deg, status, inliers` schreiben. Prüfen: Ein synthetischer Test mit eingefügten unscharfen Frames (kurze Lücke) und einer 5-s-Verdeckung ergibt die erwarteten Status, und die Frames nach der Verdeckung sind wieder auf 0,1° genau.
- [x] 10.3 Den Ablauf `hb solve` und `hb track` sowie das Format von `calibration.json` und `poses.csv` in `README.md` dokumentieren. Prüfen: Die dokumentierten Spalten stimmen mit der Kopfzeile einer erzeugten `poses.csv` überein.

## 11. Overlay (`hb overlay`, `hb snapshot`)

- [x] 11.1 Das Zeichnen der Feldlinien und Torrahmen umsetzen: Abtastung alle 5 cm, Projektion mit Verzeichnung, Auftrennen an Punkten hinter der Kamera bzw. außerhalb des Bildes, Farbe nach Status, keine Linien bei `fehlgeschlagen`, Textfeld mit Frame, Zeit und Status (`cv2.putText`). Prüfen: Ein Test rendert einen synthetischen Frame mit bekannter Kamera und prüft, dass Linienpixel an den erwarteten Positionen liegen und ein `fehlgeschlagen`-Frame keine Linien enthält.
- [x] 11.2 `hb overlay` (Zeitbereich, ffmpeg-Pipe, Originalauflösung und -FPS) und `hb snapshot --at T ...` (Dateinamen mit Frame-Nummer und Zeitstempel) umsetzen. Prüfen: `hb snapshot` mit drei Zeitstempeln erzeugt drei JPGs mit passenden Namen, und `ffprobe` auf `overlay.mp4` meldet dieselbe Auflösung und FPS wie das Original.
- [x] 11.3 `hb overlay` und `hb snapshot` in `README.md` dokumentieren, mit Farblegende. Prüfen: Die Legende stimmt mit den Farben im erzeugten Video überein.

## 12. Abnahme am Testmaterial

- [x] 12.1 Den kompletten Ablauf am Testvideo (Leonberg, 1. Halbzeit, Ausschnitt von ca. 10 Minuten mit beiden Toren) durchspielen: `keyframes` -> `annotate` (mindestens 12 Schätzpunkte und 3 Kontrollpunkte, verteilt über beide Hälften und die Bildränder) -> `solve` -> `track` -> `overlay`. Prüfen: Der Genauigkeitsbericht meldet beide Erfolgskriterien als erfüllt.
- [x] 12.2 Die Sichtprüfung des Overlay-Videos durchführen: Die Linien bleiben bei Schwenks am Boden, die Torrahmen decken sich mit den Toren, und die Frames mit der Person vor der Kamera sind als `interpoliert` oder `fehlgeschlagen` markiert, ohne Folgefehler danach. Außerdem den Anteil an `ok`-, `interpoliert`- und `fehlgeschlagen`-Frames aus `poses.csv` ermitteln. Prüfen: Das Ergebnis wird mit Kennzahlen und 3–5 Snapshots in `README.md` (Abschnitt „Spike-Ergebnis“) festgehalten, einschließlich der Empfehlung, ob der Ansatz für Phase 2 trägt.
