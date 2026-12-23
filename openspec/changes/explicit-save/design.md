## Context

`Store` (store.rs) schreibt nach jeder Änderung drei Dateien. Rückennummern (`save_labels`) und Playlists (`pl::save`) schreiben ebenfalls sofort. Die Anzeige arbeitet schon heute aus dem Speicher (`Store::scenes`), nicht aus den Dateien.

## Decisions

### D1 Ein Schmutz-Merker je Quelle
`Store` merkt `dirty`; die App merkt `labels_dirty` und `playlists_dirty`. `unsaved()` ist das Oder. `Store::write` schreibt wie bisher atomar und löscht den Merker.

### D2 Verwerfen = neu laden
„Verwerfen“ lädt `Store`, Playlists und Rückennummern von der Platte. Weil Handnummern schon in den geladenen Wegen stecken, werden auch die Wege neu geladen (wie beim Öffnen, im Hintergrund).

### D3 Eine Rückfrage für alle Wege hinaus
`pending: Option<Leave>` mit `Leave::{Close, Back, Export}`. Schließen (`close_requested` → `CancelClose`) und „‹ Spiele“ bieten Speichern / Verwerfen / Abbrechen. `Export` braucht den gespeicherten Stand und bietet nur Speichern und fortfahren / Abbrechen.

### D4 Bedienung
Kopfzeile links neben VIDEO | AUSWERTUNG: „● UNGESPEICHERT“, „Speichern“, „Verwerfen“. ⌘S (macOS) / Strg+S speichert. Meldungen „… verschoben · Analyse fortsetzen sucht die Tore neu“ bleiben; die Torsuche liest `goal_edits.json` erst nach dem Speichern.

## Risks / Trade-offs

- Absturz verliert ungespeicherte Arbeit → bewusst so gewünscht; die Kopfzeile zeigt den Zustand deutlich.
