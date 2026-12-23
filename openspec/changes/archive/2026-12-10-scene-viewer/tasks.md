# Tasks

## 1. Projekt und Modell

- [x] 1.1 Cargo-Projekt `spielzug/` (Edition 2024, Abhängigkeiten exakt gepinnt wie opencad), Schriften mit OFL nach `spielzug/assets/fonts`; `cargo build` läuft durch
- [x] 1.2 `model`: `run.json` und `scenes.json` laden (fehlende Szenenliste ist kein Fehler), Szenenarten mit Label und Anzahl, Filter, `current`, `next`, `prev`, Zeitformat; `cargo test` deckt Navigation, Filter und Ladefehler ab

## 2. Video

- [x] 2.1 `video`: Dekoder-Thread mit ffmpeg-Pipe, Sprung mit Generationsnummer, begrenzter Kanal; Test für die ffmpeg-Argumente und einen kurzen echten Dekodierlauf (übersprungen ohne ffmpeg), der Bildgröße und Zeitstempel prüft

## 3. Oberfläche

- [x] 3.1 `theme`: Tokens, Schriften, schräger Chip und Stempel; `timeline`: Zeit ↔ x mit Test, Marken, Abspielkopf, Klick/Ziehen
- [x] 3.2 `app`: Kopfzeile, Video mit Szenen-Einblendung, Transportleiste, Zeitleiste, Szenenliste mit Filter-Chips, Tasten (Leertaste, J/K, Pfeile), `--video`, `--at`, `--screenshot`; `cargo clippy -- -D warnings` sauber
- [x] 3.3 README: Bauen (`cargo build --release` in `spielzug/`) und Starten, Tasten

## 4. Prüfung am Testlauf

- [x] 4.1 `spielzug runs/leonberg-2026-09-20-h1 --video <pfad> --at 182.65 --screenshot …`: Bildschirmfoto zeigt das Bild bei 182,65 s (Vergleich mit ffmpeg-Auszug), markierte Szene „Tor Heim #8 · 2:1“, vier Marken in der Zeitleiste; Sprunglatenz gemessen und notiert
