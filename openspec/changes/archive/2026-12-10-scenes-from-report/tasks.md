# Tasks

## 1. Szenen-Regeln (internal/scenes)

- [x] 1.1 Typen `Scene`, `Player`, `Refs`, `Input` und Konstanten (Fenster, Sicherheitsstufen, `ReviewBelow`) in `internal/scenes/scenes.go` anlegen; `go build ./internal/scenes` läuft durch
- [x] 1.2 `Build` für Tore: aus `goals.json`-Einträgen (Wurfmoment, Tafelfenster, kein Tafelwechsel) und ohne Eintrag über die Uhr; Tests in `scenes_test.go` decken alle drei Fälle, Titel „Tor #8 · 2:1“ und Sicherheit/`needs_review` ab (`go test ./internal/scenes`)
- [x] 1.3 `Build` für 7m ohne Tor, Strafen (mit `ueberzahl` für die andere Mannschaft) und Auszeiten (Ende beim Wiederanlaufen der Uhr, sonst +60 s); Tests mit künstlichen Uhr-Ankern inkl. weit entferntem Anker → `needs_review`
- [x] 1.4 Bereich: Ereignisse außerhalb werden gezählt statt erzeugt, Zeiten auf den Bereich begrenzt, Sortierung nach Start und `id` ab 1; Test prüft `start_s ≤ anchor_s ≤ end_s` für alle Szenen
- [x] 1.5 Test: Kein Name aus den Testereignissen steht im serialisierten JSON

## 2. Befehl und Analysekette

- [x] 2.1 `rundir.Run.ScenesJSON()` und `scenes.Run(runDir)`: lädt Bericht, Tafel, Uhr-Anker, optional `goals.json`, schreibt `scenes.json` (format_version, range_s, scenes) und druckt die Zusammenfassung; fehlende `events.csv`/`scoreboard.csv` ergeben eine verständliche Fehlermeldung (Test mit leerem Run-Verzeichnis)
- [x] 2.2 `hb scenes --run <dir>` in `cmd/hb/main.go` registrieren; `go run ./cmd/hb scenes --run runs/leonberg-2026-09-20-h1` schreibt 4 Tor-Szenen
- [x] 2.3 Schritt `scenes` in `hb analyze` nach `goals`, übersprungen mit Grund ohne Tafel oder Bericht; `go build ./cmd/hb` und `go vet ./...` laufen durch
- [x] 2.4 README: Befehl `hb scenes` und Format von `scenes.json` beschreiben

## 3. Prüfung am Testlauf

- [x] 3.1 `scenes.json` des Testlaufs gegen den Bericht prüfen: 4 Tore (00:26, 00:59, 02:55, 03:57) mit richtigem Stand und Schützen-Nummer, alle mit Tafelwechsel ohne Prüfbedarf; `go test ./...` grün
