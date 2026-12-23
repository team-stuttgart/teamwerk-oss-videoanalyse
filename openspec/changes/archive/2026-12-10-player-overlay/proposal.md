# Proposal

## Why

Stufe 3 im Entwurf („Spieler“): „Alle Szenen von #8“ mit Ring um den Spieler, ohne ein
einziges Klicken. Bisher zeigt der Viewer das nackte Video. Die Daten dafür liegen schon im
Run: die Wege mit Rückennummer (`tracks.csv`), die Kamera je Bild (`poses.csv`) und die
Kalibrierung (`calibration.json`).

## What Changes

- **Overlay im Viewer** aus den Daten:
  - Ring am Fußpunkt jedes Spielers in Teamfarbe, Rückennummer darüber;
  - Schiedsrichter als „SR“, Torhüter als „TW“.
  - Die Ringe kommen aus den gemessenen Fußpunkten. Fehlen sie, projiziert der Viewer die
    Feldposition mit der Kamera dieses Bildes.
- **Spotlight:** Ein Spieler wird hervorgehoben, mit Ring in Akzentfarbe, Nummern-Chip über
  dem Kopf und Laufweg der letzten 4 s. Den Laufweg projiziert der Viewer mit der Kamera des
  aktuellen Bildes, so bleibt er auch bei Kameraschwenks am Boden.
  - Ohne Auswahl folgt das Spotlight dem ersten Beteiligten der Szene am Abspielkopf, zum
    Beispiel dem Torschützen.
  - Mit Auswahl folgt es dem gewählten Spieler.
- **Ebenen-Chips** über dem Video: Nummern, Spotlight, Laufweg; je mit Taste (1, 2, 3).
- **Spieler-Auswahl** in der Kopfzeile, „Heim #8“ usw. aus den Nummern der Wege:
  - Die Szenenliste zeigt dann nur Szenen mit diesem Spieler.
  - J/K springen zwischen diesen Szenen.
  - Neben der Auswahl stehen Laufstrecke, Sprints und Höchstgeschwindigkeit aus
    `stats/players.csv`, sofern vorhanden.
- Der Viewer lädt die Wege in einem eigenen Thread. Bis sie da sind, läuft das Video ohne
  Overlay.

## Capabilities

### New Capabilities
- `player-overlay`: Spieler im Videobild (Ring, Nummer, Team, SR/TW), Spotlight mit
  Laufweg, Spieler-Auswahl mit Szenenfilter und Laufwerten.

### Modified Capabilities
(keine; Erweiterung des offenen Changes `scene-viewer`)

## Impact

- Nur der Viewer: neue Module `tracks.rs` (Laden von `tracks.csv`, `poses.csv`,
  `calibration.json`; Projektion) und `overlay.rs` (Zeichnen); `app.rs`, `model.rs`.
- Keine neuen Abhängigkeiten (CSV einfach zeilenweise).
- Nicht enthalten:
  - Spotlight eingebrannt im Export (`hb clips`);
  - Nummer an einer Spur korrigieren;
  - Beteiligte wie „nächster Verteidiger“.
  Das kommt in eigenen Changes.
