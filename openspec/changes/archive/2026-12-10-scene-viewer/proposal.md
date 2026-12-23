# Proposal

## Why

Teil 2 von Stufe 1 im Entwurf (`entwurf-videotool.html`, Screen B): Mit `scenes.json` und
`hb clips` gibt es Szenen und Zusammenschnitte. Es fehlt aber eine Oberfläche, in der man das
ganze Spiel ansieht und per Klick zu jeder Szene springt. Der Viewer ist die Grundlage für
alle weiteren Stufen (Prüfen per Taste, Overlays aus dem Tracking, Auswertung). Technik nach
`../opencad`: Rust mit eframe/egui 0.37 (siehe Entwurf, Abschnitt 5).

## What Changes

- Neue Desktop-App **`spielzug`** (Rust, eframe/egui, eigenes Cargo-Projekt unter `spielzug/`),
  Aufruf `spielzug <run-dir> [--video <pfad>]`.
- **Player:** Video dekodiert über ffmpeg in einem eigenen Thread, Abspielen und Pause,
  Sprung ±5 s, Springen an beliebige Stellen. Ohne Ton (Stufe 1).
- **Zeitleiste** über die ganze Videolänge: Szenen als Marken nach Art, zu prüfende Szenen
  hervorgehoben, Abspielkopf, Klicken oder Ziehen zum Springen.
- **Szenenliste** rechts mit Filter-Chips je Szenenart (Anzahl im Chip). Klick springt zum
  Szenenbeginn, die aktuelle Szene ist markiert, Stempel „sicher“ oder Sicherheit in Prozent.
- **Tastatur:** Leertaste abspielen/anhalten, J/K vorige/nächste Szene, Pfeiltasten ±5 s.
- **Aussehen** nach teamwerk-oss/matchday: Ink-Kopfzeile, Akzent Türkis, Barlow und Barlow
  Condensed kursiv (OFL, eingebettet), schräg gestellte Chips.
- `--screenshot <png>` speichert nach dem Laden ein Bildschirmfoto des Fensters und beendet
  die App (für Prüfung und Doku).

## Capabilities

### New Capabilities
- `scene-viewer`: Desktop-Viewer für einen Run: Video mit Zeitleiste und Szenenliste aus
  `scenes.json`, Sprung zu Szenen per Klick und Tastatur.

### Modified Capabilities
(keine)

## Impact

- Neues Verzeichnis `spielzug/` (Cargo-Projekt, Edition 2024). Abhängigkeiten in den Versionen
  von opencad: `eframe`/`egui` 0.37 (wgpu), `serde`, `serde_json`, `image` (nur PNG für
  `--screenshot`). Schriften Barlow SemiBold und Barlow Condensed ExtraBold Italic (SIL OFL)
  mit Lizenz.
- Laufzeit: ffmpeg im Pfad (wie für `hb`).
- Keine Änderung an `hb` oder an den Dateien des Runs, der Viewer liest nur.
- README: Bauen und Starten des Viewers.
