## Why

Der Viewer schreibt heute jede Änderung sofort auf die Platte: Prüf-Entscheidungen, Tags, verschobene Szenen und Tore, Ergebnis und Fehlwurf, Ecken, Rückennummern von Hand und Playlists. Ein Fehlgriff (z. B. eine Taste, während das Fenster den Fokus hat) ist damit sofort gespeichert, und es gibt keinen Weg zurück zum letzten Stand. Der Nutzer möchte Änderungen ausdrücklich speichern oder verwerfen.

## What Changes

- Alle Änderungen im Viewer bleiben im Speicher, bis der Nutzer „Speichern“ (⌘S / Strg+S) drückt: `scene_edits.json`, `scenes.json`, `goal_edits.json`, `number_edits.json`, `playlists.json`.
- Kopfzeile: Bei ungespeicherten Änderungen erscheinen „● Ungespeichert“, „Speichern“ und „Verwerfen“. „Verwerfen“ lädt den Stand von der Platte neu.
- Schließen des Fensters und „‹ Spiele“ fragen bei ungespeicherten Änderungen nach: Speichern, Verwerfen oder Abbrechen.
- Schritte, die die Dateien lesen („Als Video exportieren“ mit `hb clips`), fragen vorher: Speichern und fortfahren oder Abbrechen.
- **BREAKING** für die Spec scene-review: „Jede Änderung SHALL sofort … geschrieben werden“ entfällt.
- Nicht betroffen: „Spielfeld vermessen“ und „Farbgruppen“ (eigene Werkzeuge mit eigenem „Fertig“), Einstellungen.

## Capabilities

### New Capabilities

### Modified Capabilities
- `scene-review`: Entscheidungen und alle Viewer-Änderungen werden ausdrücklich gespeichert oder verworfen.

## Impact

- `spielwerk/src/store.rs` (Änderungen nur im Speicher, `write`), `spielwerk/src/app.rs` (Kopfzeile, Rückfrage, ⌘S, Schließen), `spielwerk/src/app/playlists.rs`, `spielwerk/src/shell.rs` (Zurück zur Spieleliste).
