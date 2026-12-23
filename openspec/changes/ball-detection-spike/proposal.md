# Proposal

## Why

Die Ballerkennung aus `player-ball-tracking-spike` ist nicht brauchbar: Das YOLOX-Netz meldet
den Ball nur in 780 von 8866 Frames (9 %, Sicherheit 0,05–0,1) und übersieht ihn selbst, wenn er
frei im Mittelkreis liegt; die Bewegungskandidaten (~25 je Frame) sind überwiegend Arme und
Beine. Stichproben von `ball.csv` liegen auf Anzeigetafel, Bildrand oder Schiedsrichterfuß.
Ballbesitz, Pässe, Wurfbahnen und Torschützen hängen aber am Ball. Bevor eine größere Change
einen neuen Ballerkenner einbaut, soll gemessen werden, ob fertige Modelle helfen – ohne
Python: nur Modelle, die als ONNX vorliegen und in Go mit ONNX Runtime laufen.

## What Changes

- **Ball-Wahrheit** am Testausschnitt: mindestens 150 Frames von Hand beschriftet
  (Ballmittelpunkt oder „nicht sichtbar“), mit einem Hilfswerkzeug, das Frames vergrößert zeigt.
- **Messwerkzeug**: Trefferquote (≤ 10 px), Fehlfunde in Frames ohne sichtbaren Ball, Anteil der
  Frames mit Fund, Rechenzeit je Frame – für jede Variante gleich.
- **Vergleich ohne Training** auf derselben Wahrheit:
  - heutige Kette (`hb detect` + `hb ball`, neu gerechnet),
  - VballNet (Volleyball, 9 Graustufen-Frames → Heatmaps, ONNX, MIT),
  - sportcv-ballnet (Pickleball, 3 Farbframes → Heatmap, ONNX, Apache-2.0).
- **Entscheidung** mit Empfehlung im README-Abschnitt „Spike-Ergebnis Ballerkennung“: fertiges
  Modell einbauen (Folge-Change), oder klassischer Weg in Go (Kandidaten + in Go trainierter
  Klassifikator aus der Ball-Wahrheit), oder Training auf anderer Hardware.

Nicht Teil dieser Change: Einbau eines neuen Erkenners in `hb detect`/`hb ball`, Training von
Modellen, Python in irgendeiner Form.

## Capabilities

### New Capabilities
- `ball-detection-evaluation`: Messung von Ballerkennern gegen eine Handbeschriftung am
  Testausschnitt (Format der Beschriftung, Kennzahlen, Vergleichsbericht).

### Modified Capabilities
<!-- keine: die Anforderungen an die Ballverfolgung (Spec `ball-tracking` im noch nicht
     archivierten Spike) bleiben unverändert; diese Change misst nur -->

## Impact

- Neue Hilfswerkzeuge unter `.deps/tools/` (gitignoriert) für Beschriftung, Modell-Läufe und
  Messung; Ball-Wahrheit als CSV in `runs/leonberg-2026-09-20-h1/`.
- Modelle nur zur Messung in `models/` (nicht in `make models`, solange nicht entschieden).
- Kein Eingriff in `hb`-Befehle; README erhält den Ergebnis-Abschnitt.
