# Design

## Context

Testausschnitt 0–300 s, 1280×720, ~29,6 fps, Run `runs/leonberg-2026-09-20-h1` mit Erkennung
in jedem Frame (Profil `mittel`). Der Ball ist dort 8–12 px groß, im Flug verwischt, oft in der
Hand oder verdeckt. Inferenz läuft in Go über `internal/infer` (ONNX Runtime, CPU auf dem
Intel-Mac; CoreML auf Apple Silicon). Vorgabe des Nutzers: kein Python, auch nicht als
Umwandlungs- oder Trainingswerkzeug.

## Goals / Non-Goals

**Goals:**
- Eine Ball-Wahrheit, die auch für spätere Erkenner (und ggf. Training) taugt.
- Vergleichbare Zahlen für die heutige Kette und zwei fertige ONNX-Modelle.
- Eine begründete Empfehlung für den nächsten Schritt.

**Non-Goals:**
- Einbau in `hb detect`/`hb ball`, 3D-Bahnen, Ballbesitz-Statistik.
- Training oder Umwandlung von Modellen.

## Decisions

### 1. Beschriftung: Format und Auswahl der Frames

`ball_gt.csv`: `frame,time_s,visible,u,v,phase` mit `visible` 0/1, Bildpixel des
Ballmittelpunkts, `phase` ∈ {`hand`, `boden`, `flug`, `unklar`}. Auswahl: 100 Frames gleichmäßig
zufällig über 0–300 s, dazu ≥ 50 Frames aus Flugphasen (Pässe, Würfe), gefunden durch Sichten
kurzer Sequenzen um Ballwechsel und die vier Tore. Beschriftet wird von Claude anhand
vergrößerter Bildausschnitte mit Nachbarframes (wie beim Nummern-Prüfsatz): ein Hilfswerkzeug
zeigt den Frame verkleinert mit Raster plus vergrößerte Kacheln, die Position wird in
Kachelkoordinaten abgelesen und umgerechnet. Unsichere Frames werden als `unklar` markiert und
nicht gewertet.
Alternative: Klick-Werkzeug für den Nutzer (wie `hb shots`) – genauer, kostet aber Zeit des
Nutzers; bleibt Rückfall, falls die Ablese-Genauigkeit (Ziel ≤ 3 px) nicht reicht.

### 2. Kennzahlen

Treffer ≤ 10 px (wie in der Spec `ball-tracking` des Spikes), Fehlfund = Meldung in Frame mit
`visible=0`. Liefert ein Erkenner eine Sicherheit, wird die Schwelle so gewählt, dass die
Fehlfund-Quote ≤ 10 % ist, und die Trefferquote bei dieser Schwelle berichtet (sonst ist der
Vergleich durch die Schwellenwahl verzerrt). Zusätzlich die volle Kurve Treffer/Fehlfund.

### 3. VballNet (asigatchov/fast-volleyball-tracking)

Eingang 9 Graustufen-Frames 288×512, Ausgang 9 Heatmaps. Zwei Varianten:
(a) ganzes Bild auf 512×288 verkleinert (Ball dann 3–5 px – vermutlich zu klein);
(b) Kacheln in Originalauflösung 512×288 mit Überlappung (3×3 Kacheln auf 1280×720), Maximum
über alle Kacheln. Die Normierung der Eingabe (0–1) und die Frame-Reihenfolge werden aus der
Modelldatei und Tests an einem Beispiel mit sichtbarem Ball bestimmt.

### 4. sportcv-ballnet (CondadosAI)

Eingang 1×9×1088×1920 (3 Farbframes), Ausgang Heatmap 272×480 + Versatz. Unser Frame wird auf
1920×1080 vergrößert und auf 1088 aufgefüllt. Erwartet langsam auf der CPU; gemessen wird auf
den beschrifteten Frames, nicht auf dem ganzen Ausschnitt.

### 4a. TrackNetV3 nur bei Bedarf

TrackNetV3-Gewichte gibt es nur als PyTorch-Dateien (`TanmaySarda/tracknetv3-weights`,
`rahulanantharama/TrackNetV3-badminton`, ohne Lizenzangabe), trainiert auf Badminton im
Fernsehbild. Ohne Python heißt das: `.pt` (ZIP mit Pickle und Rohdaten) in Go lesen und das Netz
als ONNX-Graph nachbauen – ohne Referenzausgabe, also nur indirekt prüfbar. Weil VballNet
dasselbe Prinzip (mehrere Frames, Heatmap, 288×512) in einer näheren Sportart bereits als ONNX
mitbringt, wird TrackNetV3 nur nachgebaut, wenn VballNet im Flug ≥ 40 % Treffer erreicht, das
Prinzip also trägt.

### 5. Heutige Kette als Referenz

`hb ball` auf den aktuellen Erkennungen neu rechnen; Ballposition aus `ball.csv` je Frame.
Zusätzlich die rohen Netz-Kandidaten (`det` in `ball_candidates.csv`) als eigene Zeile.

### 6. Entscheidungsregel

- Ein fertiges Modell erreicht bei ≤ 10 % Fehlfunden ≥ 60 % Treffer → Folge-Change zum Einbau.
- Sonst, wenn es ≥ 60 % Treffer im Flug erreicht → Einbau nur für Flugphasen erwägen.
- Sonst klassischer Weg in Go (Kandidaten + Klassifikator aus der Ball-Wahrheit) oder Training
  auf Apple Silicon/Create ML – Empfehlung mit Aufwand im README.

## Risks / Trade-offs

- [Ablesefehler beim Beschriften] → Positionen in vergrößerten Kacheln mit Raster ablesen;
  10 px Trefferradius ist großzügig gegenüber einigen Pixeln Ablesefehler.
- [Modell-Eingang falsch vorbereitet (Normierung, Farbreihenfolge)] → jede Variante zuerst an
  wenigen klar sichtbaren Bällen prüfen, bevor gemessen wird.
- [sportcv-ballnet zu langsam] → nur auf den beschrifteten Frames und ihren Vorgängern rechnen.
- [Wenige Flugframes] → gezielt Flugsequenzen beschriften (Decision 1).
