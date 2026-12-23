## Why

Die Analyse eines Spiels läuft in Schritten (Schlüsselbilder, Feldpunkte, Kamera, Erkennung,
Spieler, Ball, Anzeigetafel, Tore, Angriffsphasen, Statistik, Szenen). Ein Schritt gilt heute als
erledigt, sobald seine Ausgabe im Run liegt. Ist ein Ergebnis schlecht (z. B. die Kalibrierung)
oder ändern sich seine Eingaben (z. B. neue Rückennummer-Korrekturen, ein neues Video), gibt es
keinen Weg, es gezielt zu verwerfen und neu zu rechnen; die darauf aufbauenden Ergebnisse bleiben
stehen, obwohl sie nicht mehr passen. Man muss Dateien von Hand löschen und wissen, welche.

## What Changes

- Die Schritte bekommen feste Abhängigkeiten (welcher Schritt welche Ergebnisse und
  Handeingaben braucht).
- Jeder Lauf eines Schritts merkt sich den Stand seiner Eingaben. Ändert sich eine Eingabe
  (anderer Schritt neu gerechnet, Handeingabe geändert), gilt der Schritt als **veraltet**, und
  alle darauf aufbauenden ebenso. „Analysieren“ rechnet veraltete Schritte neu.
- **Verwerfen**: Ein Schritt lässt sich mit allen darauf aufbauenden verwerfen und neu rechnen.
  Die Dateien wandern in `verworfen/<Zeitpunkt>/` im Run (endgültig löschen auf Wunsch).
  Handeingaben (Feldpunkte, Farbgruppen, Anzeigetafel-Ecken, Korrekturen im Viewer) werden nur
  mit ausdrücklicher Wahl verworfen; sonst bleiben sie und werden beim Neurechnen wieder benutzt.
- Viewer: In der Spieleliste je Spiel die Schritte mit Stand (erledigt, veraltet, offen,
  übersprungen) und je Schritt „Verwerfen und neu rechnen“ mit Liste der betroffenen Schritte
  und Dateien vor dem Bestätigen.
- `hb reset --run DIR <schritt>` und `hb status` mit „veraltet“; Reihenfolge Statistik vor
  Szenen (Szenen lesen die Abwehrformationen aus der Statistik).
- Runs ohne gemerkten Stand (alle bisherigen, z. B. Leonberg) gelten weiter als aktuell, bis ein
  Schritt neu gerechnet wird.

## Capabilities

### New Capabilities

(keine)

### Modified Capabilities

- `game-library`: Analyse mit Abhängigkeiten, Stand „veraltet“, Verwerfen und Neurechnen.

## Impact

- `internal/library` (Schritte mit Eingaben/Ausgaben, Fingerabdrücke, Verwerfen), neue Datei
  `steps.json` im Run, `verworfen/` im Run.
- `hb status`, neu `hb reset`, neu `hb step` (führt einen Schritt aus und merkt den Stand).
- Viewer: Schrittliste und Verwerfen-Dialog in der Spieleliste; Analyse ruft `hb step`.
- Nicht verwaltet: Nebenprodukte außerhalb der Kette (`tracking.mp4`, `clips/`,
  `ball_sam3.csv`, `possession.csv`); sie bleiben liegen.
