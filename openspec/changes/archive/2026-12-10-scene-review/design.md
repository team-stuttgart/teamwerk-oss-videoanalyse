# Design

## Context

`scenes.json` wird bei jedem Lauf von `hb scenes` neu geschrieben, und die `id` ist nur die
Reihenfolge. Handkorrekturen am Tracking liegen schon heute in einer eigenen Datei
(`player_edits.json`). Der Viewer liest `scenes.json` mit serde.

## Goals / Non-Goals

**Goals:** Entscheidungen per Taste, sofort gespeichert, robust gegen einen neuen Lauf und
ohne Zwischenschritt in `hb clips` wirksam.

**Non-Goals:** Szenengrenzen verschieben, Szenen von Hand anlegen, Titel ändern. Das kommt in
einem eigenen Change, falls es gebraucht wird.

## Decisions

**Schlüssel `<kind>:<event_seq>`.** `event_seq` ist die Zeile im Spielbericht und damit
stabil. Die Art gehört dazu, weil eine Zeitstrafe zwei Szenen erzeugt (`strafe` und
`ueberzahl`) und Tor und 7m-Tor dieselbe Zeile haben können. Szenen ohne Berichtszeile gibt
es in Stufe 1 nicht.

**Zwei Dateien, eine Wahrheit.** `scene_edits.json` ist die Quelle der Entscheidungen
(`{"format_version":1,"edits":[{"key":"tor:3","status":"verworfen"}]}`). Der Viewer schreibt
sie und setzt zusätzlich `review`/`needs_review` in `scenes.json`. Das geschieht über
`serde_json::Value`, damit alle anderen Felder unverändert bleiben. So sieht `hb clips` die
Entscheidung ohne neuen Lauf. `hb scenes` wendet die Datei nach `Build` an. Beide Wege führen
zum selben Ergebnis.

**Schreiben atomar.** Erst in eine temporäre Datei im Run-Verzeichnis schreiben, dann
umbenennen. Ein Absturz hinterlässt so keine halbe JSON-Datei.

**Verworfene bleiben in `scenes.json`.** So kann man sie im Viewer zurückholen. Nur der Export
lässt sie weg. Die Sicherheit (`confidence`) bleibt der automatisch berechnete Wert.
`review` zeigt die Entscheidung des Menschen.

**Tasten B / X / N** liegen neben J/K und sind auf deutscher und englischer Tastatur gleich.
Die Entscheidung gilt für die Szene am Abspielkopf (`current`), also dieselbe, die das Video
einblendet.

**`--keys` für Prüfskripte.** Der Viewer kann Tasten nach dem Laden selbst drücken, eine pro
Bild nach dem ersten Bild. Sie laufen über dieselbe Aktion wie echte Tasten. Zusammen mit
`--screenshot` lässt sich der Ablauf Laden → Taste → Speichern → Darstellung ohne
Klicksteuerung prüfen.

## Risks / Trade-offs

- [Spielbericht wird korrigiert, Zeilen verschieben sich] → Entscheidungen hängen dann an der
  falschen Szene. Das ist selten. `hb scenes` meldet Schlüssel ohne Szene, falsch zugeordnete
  aber nicht. Bei Bedarf kommt später ein Abgleich über die Spielzeit dazu.
- [Viewer und `hb scenes` laufen gleichzeitig] → Der letzte Schreiber gewinnt `scenes.json`.
  `scene_edits.json` bleibt korrekt, ein neuer Lauf von `hb scenes` stellt den Stand wieder her.
