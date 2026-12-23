# Proposal

## Why

Der Entwurf `entwurf-videotool.html` (Werkzeug „Spielzug“) baut alle Ansichten (Szenenliste,
Filter, Zeitleiste, Zusammenschnitt) auf **einer Szenenliste** auf. `hb` hat diese Liste noch
nicht. Es gibt nur Einzeldateien: `goals.json` für Tore, `events.csv` für den Spielbericht und
`scoreboard.csv` für die Anzeigetafel. Die sicherste erste Stufe braucht keine neue Erkennung.
Tore, 7m, Zeitstrafen und Auszeiten stehen im Spielbericht und lassen sich über die
Spieluhr der Anzeigetafel in Videozeit umrechnen. Damit gibt es nach jeder Analyse ohne
Handarbeit eine Liste von Szenen, zu denen man im Video springen kann. Auf dieser Liste bauen
der Viewer und der Clip-Export auf (die nächsten Teile von Stufe 1).

## What Changes

- Neuer Befehl **`hb scenes --run <dir>`**. Er schreibt `scenes.json` in den Run: eine Szene je
  Ereignis des Spielberichts, das im Videobereich des Runs liegt.
- Szenenarten: `tor` (Tor und 7m-Tor), `7m` (7m ohne Tor), `strafe` (Zeitstrafe, Verwarnung,
  Disqualifikation), `auszeit` und `ueberzahl` (die zwei Minuten einer Zeitstrafe, aus Sicht der
  Mannschaft in Überzahl).
- Jede Szene hat Start, Ende und Ankerzeit in Videosekunden, Spielzeit und Stand, Mannschaft,
  Beteiligte mit Rückennummer, die Quellen (`bericht`, `tafel`, `uhr`, `video`), eine
  Sicherheit von 0 bis 1 und `needs_review`. Verweise zeigen auf Bericht und `goals.json`.
- Tore übernehmen die Zeitpunkte aus `goals.json`, wenn die Datei vorliegt (Tafelwechsel,
  Wurfmoment, Schütze im Video). Sonst gilt allein die Spieluhr.
- Abgleich: Wenn die Torfolge des Berichts nicht zur Tafel passt (kein Tafelwechsel gefunden),
  sinkt die Sicherheit der Szene und sie bekommt einen Hinweis.
- `hb analyze` führt `scenes` als Schritt nach `goals` aus.
- Ausgabe einer Zusammenfassung: Szenen je Art, wie viele davon zu prüfen sind, und wie viele
  Berichtsereignisse außerhalb des Videobereichs liegen.

## Capabilities

### New Capabilities
- `scene-list`: Szenenliste eines Runs aus Spielbericht, Anzeigetafel und Torsuche
  (`scenes.json`), mit Zeitbereich, Kategorie, Quelle und Sicherheit je Szene.

### Modified Capabilities
(keine)

## Impact

- Neues Paket `internal/scenes` (ohne OpenCV, rein aus Dateien des Runs) mit Tests.
- `cmd/hb/main.go`: neuer Befehl `scenes`. `cmd/hb/analyze.go`: neuer Schritt `scenes`.
- `internal/rundir`: Pfad `ScenesJSON()`.
- README: Befehl und Dateiformat beschreiben.
- Keine neuen Abhängigkeiten. Bestehende Dateien werden nur gelesen.
