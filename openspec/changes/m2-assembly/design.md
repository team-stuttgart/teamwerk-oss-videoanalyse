# Design

## Context

Build-Rechner: Intel-Mac mit Xcode 26.3 / Swift 6.2, Go 1.27, CMake. Ziel: MacBook M2
(arm64, macOS ≥ 14). Bestehende Kette in Go (`hb`) mit cgo: OpenCV (gocv, dynamisch aus
`~/.local/opencv`), ONNX Runtime (dynamisch geladen über `ORT_LIB`). SAM 3.1 gibt es ohne
Python als Swift-Paket `sam31-swift` (MIT) auf `mlx-swift`; ein arm64-Build des CLI gelang
hier bereits (39 MB, `mlx-swift_Cmlx.bundle/default.metallib`, nur Systembibliotheken).
Laut Projekt: 2,5 s je Frame Tracking bei 1080p auf M4 Pro; M2 vermutlich 2–3× langsamer.

## Goals / Non-Goals

**Goals:** eine Datei; Ball über SAM 3.1; Ballbesitz je Sekunde; Laufzeiten je Schritt;
Test des arm64-Builds in kleinen, schnell prüfbaren Stufen auf dem M2.

**Non-Goals:** Universal-Binary für Intel; Notarisierung (Gatekeeper: einmal
`xattr -d com.apple.quarantine hb`); SAM 3.1 für Spieler (bleibt YOLOX + Tracker).

## Decisions

### 1. Eine Datei durch Einbetten

`hb` (Go, darwin/arm64, cgo) bindet OpenCV **statisch** ein (eigener Cross-Build mit
`CMAKE_OSX_ARCHITECTURES=arm64`, nur benötigte Module). ONNX Runtime (universal2-dylib) und der
SAM-Helfer (`hb-sam3` + zwei Ressourcen-Bundles) liegen per `go:embed` in der Datei und werden
beim ersten Bedarf nach `~/Library/Caches/hb/<Version>/` entpackt (Prüfsumme, sonst neu).
Alternative „Go als c-archive in Swift linken“: ein Prozess, aber zwei Toolchains in einem
Link-Schritt und MLX-Ressourcen-Bundle trotzdem nötig – verworfen.

### 2. SAM-Helfer als eigener Prozess

`tools/sam3/` (Swift-Paket) baut `hb-sam3`: liest das Video selbst (AVFoundation, Frames in
Dekodierreihenfolge = Frame-Nummern von `hb`), führt `detect(text:)` auf jedem n-ten Frame im
Bereich aus und schreibt Zeilen `frame,time_s,x1,y1,x2,y2,score` nach stdout; Fortschritt und
Zeiten nach stderr. `hb` ruft ihn mit Zeitbereich, Schritt, Prompt und Schwelle auf. So bleibt
das Videolesen ohne Kopie von Bildern zwischen Prozessen.

### 3. Modelle

`hb setup` lädt nach `~/Library/Application Support/hb/models/`: die bisherigen ONNX-Modelle
(Makefile-URLs/Prüfsummen) und `mlx-community/sam3.1-bf16` (`config.json`,
`model.safetensors`, 3,3 GB; SAM-Lizenz, Nutzer lädt selbst). Pfade in `hb` fallen auf diesen
Ort zurück, wenn `models/` im Arbeitsverzeichnis fehlt.

### 4. Ballbesitz

Je SAM-Fund (Bildpunkt) der Spieler, in dessen erweitertem Kasten der Ball liegt
(`possession.HolderAt`); kein Spieler → freier Ball (Feldposition aus der Kamera). Zwischen
zwei Funden mit demselben Halter bleibt er Halter; bei Wechsel liegt der Übergang in der Mitte
(Pass); Lücken > 4 s ohne Fund → unbekannt. Ausgabe `possession.csv` je 0,2 s; Messung je
Sekunde gegen `possession_gt.csv` (`possession.Evaluate`).

### 5. `hb analyze` und Laufzeit

Schritte: `detect` → `players` → `ball-sam3` → `possession` → `goals` (wenn Spielbericht da) →
`stats` → `tracking-video`. Je Schritt Wandzeit; `timings.json` und Tabelle mit Zeit,
Videolänge und Faktor. Vorhandene Ergebnisse werden mit `--skip` übersprungen.

### 6. Prüfen ohne M2

Logik (Einbetten/Entpacken, Helfer-Protokoll, Ballbesitz) wird hier mit Tests und einem
Fake-Helfer geprüft. Der arm64-Build wird hier gebaut (`file` zeigt arm64), läuft aber erst auf
dem M2: Stufe 1 = `hb doctor` (Start, Modelle, Metal, SAM-Zeit je Bild), Stufe 2 = Leonberg mit
Messung, Stufe 3 = Großwallstadt.

## Risks / Trade-offs

- [OpenCV-Cross-Build für arm64 scheitert an Abhängigkeiten] → nur Kernmodule, ohne
  FFmpeg (Video über AVFoundation-Backend), ohne Python/Java.
- [Gatekeeper blockiert unsignierte Datei] → ad-hoc-Signatur (`codesign -s -`), Hinweis zu
  `xattr`.
- [SAM 3.1 auf M2 zu langsam] → Schritt n und Bereich wählbar; `hb doctor` misst vorher.
- [Fehler erst auf dem M2 sichtbar] → kleine Stufen, ausführliche Fehlermeldungen,
  `hb doctor` als erster Kontakt.
