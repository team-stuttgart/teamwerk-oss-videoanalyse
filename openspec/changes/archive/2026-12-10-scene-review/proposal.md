# Proposal

## Why

`hb scenes` markiert unsichere Szenen mit `needs_review`, etwa bei einem Uhr-Anker weit weg
oder ohne Tafel. Bisher kann man sie nur ansehen. Der Entwurf (Prinzip „Prüfen statt
Eintragen“) sieht vor, dass der Trainer jede Szene mit einem Tastendruck bestätigt oder
verwirft. Diese Entscheidungen müssen einen neuen Lauf von `hb scenes` überstehen und sofort
in `hb clips` wirken. Damit ist Stufe 1 („Spielfilm“) vollständig.

## What Changes

- Neue Datei **`scene_edits.json`** im Run: Entscheidungen je Szene (`bestaetigt` /
  `verworfen`), Schlüssel aus Szenenart und Nummer im Spielbericht (`tor:3`), damit sie
  unabhängig von der laufenden Szenen-ID sind.
- `scenes.json` bekommt je Szene die Felder `key` und `review` (leer, `bestaetigt` oder
  `verworfen`).
- **`hb scenes`** wendet `scene_edits.json` nach dem Aufbau an. Bestätigte Szenen sind nicht
  mehr zu prüfen, verworfene bleiben in der Liste und sind als verworfen markiert.
  Entscheidungen, deren Szene es nicht mehr gibt, meldet der Befehl.
- **`hb clips`** lässt verworfene Szenen immer weg.
- **Viewer `spielzug`:** Taste B bestätigt und X verwirft die Szene am Abspielkopf; ein
  zweiter Druck nimmt die Entscheidung zurück. N springt zur nächsten offenen Prüfszene. Ein
  Chip „Prüfen n“ filtert auf offene Prüfszenen. Verworfene Szenen erscheinen blass und
  durchgestrichen. Jede Entscheidung wird sofort in `scene_edits.json` und `scenes.json`
  gespeichert.

## Capabilities

### New Capabilities
- `scene-review`: Szenen im Viewer bestätigen oder verwerfen, dauerhaft gespeichert und von
  `hb scenes` und `hb clips` berücksichtigt.

### Modified Capabilities
(keine; `scene-list`, `scene-clips` und `scene-viewer` liegen noch als offene Changes vor,
die Erweiterungen stehen hier)

## Impact

- Go: `internal/scenes` (Schlüssel, Edits laden und anwenden), `internal/rundir`
  (`SceneEditsJSON`), `internal/clips` (Auswahl).
- Rust: `spielzug/src/model.rs` (Schlüssel, Review, Speichern), `app.rs` (Tasten, Chip,
  Darstellung).
- Dateiformat `scenes.json` bleibt Version 1: Die neuen Felder sind optional, alte Leser
  ignorieren sie.
