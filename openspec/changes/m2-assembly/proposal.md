# Proposal

## Why

Auf dem Intel-Mac ist die Analyse zu langsam und der Ball nicht zuverlässig zu finden. SAM 3.1
findet den Ball präzise (altes Video: 9 von 12, neues Video: 4 von 4 Funden richtig, 0
Fehlfunde), braucht aber 30–120 s je Bild auf der Intel-CPU. Auf einem MacBook M2 läuft SAM 3.1
über MLX auf der GPU. Der Nutzer will die gesamte Analyse dort ausführen – als **eine einzige
ausführbare Datei**, ohne Python – und die Laufzeit messen.

## What Changes

- **Eine Datei `hb` für Apple Silicon (darwin/arm64)**, hier auf dem Intel-Mac gebaut:
  OpenCV statisch eingebunden; ONNX Runtime und der SAM-3.1-Helfer (Swift + MLX, aus
  `sam31-swift`, MIT) samt Metal-Shadern sind in die Datei eingebettet und werden beim ersten
  Start in einen Cache entpackt.
- **`hb setup`** lädt alle Modelle (YOLOX, OSNet, CRNN, PP-OCR, SAM 3.1 MLX-Gewichte) mit
  Prüfsummen; **`hb doctor`** prüft Datei, Modelle, Metal/GPU und misst SAM 3.1 an einem Bild.
- **Ballerkennung mit SAM 3.1** (`hb ball-sam3`): Textprompt „ball“ auf jedem n-ten Frame,
  sichere Funde als Stützpunkte.
- **Ballbesitz** (`hb possession`): Ballhalter je Zeitpunkt aus Ballfunden und Spielerwegen,
  dazwischen Ball beim Halter bzw. interpoliert; je Sekunde Ballort; Messung gegen
  `possession_gt.csv`, wo vorhanden.
- **`hb analyze`**: die ganze Kette (Erkennung, Spieler mit Schiedsrichtern, Nummern, Wege,
  Ball, Ballbesitz, Tracking-Video) mit **Laufzeit je Schritt** (`timings.json`, Tabelle).
- **Visualisierung** wie bisher (`tracking.mp4`, Feldskizze) plus Ballweg und Ballhalter.
- Zwei Videos: Leonberg (kalibriert, Run-Ordner wird mitgegeben, Messung gegen die
  Wahrheiten) und Großwallstadt (Kalibrierung auf dem M2 mit `hb keyframes/annotate/solve/track`).

Nicht Teil: Training von Modellen, Python, Windows.

## Capabilities

### New Capabilities
- `m2-analysis`: Analyse auf Apple Silicon als eine Datei, Ballerkennung mit SAM 3.1,
  Ballbesitz je Sekunde, Laufzeitmessung je Schritt.

### Modified Capabilities
<!-- keine: bestehende Befehle bleiben; Ballbesitz/Ball-Wahrheit siehe Change ball-possession -->

## Impact

- Neuer Swift-Helfer unter `tools/sam3/` (Swift-Paket, abhängig von `sam31-swift`, `mlx-swift`).
- Makefile: Ziele `m2` (Cross-Build OpenCV statisch arm64, Swift-Helfer, Go arm64),
  Werkzeuge auf dem Build-Rechner: Xcode 26, CMake, Go.
- Neue Pakete `internal/sam3`, `internal/possession` (Erweiterung), `internal/analyze`,
  `internal/assets` (eingebettete Dateien).
- Getestet werden kann der arm64-Build nur auf dem M2 (vom Nutzer); Logik wird hier mit Tests
  und Fake-Helfer geprüft.
