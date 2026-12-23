# Proposal

## Why

Kalibrierung (0,14 m am Boden) und Wurferfassung tragen, aber jede Position kommt bisher aus einem Klick. Für Analysen über das ganze Spiel (Laufwege, Formationen, Ballbesitz, Pässe, Ballflug) braucht es die Positionen **aller Spieler und des Balls in jedem Frame**, automatisch. Dieser Spike prüft am Testvideo, ob eine Erkennung mit vortrainierten Netzen auf dem vorhandenen Rechner (Intel-Mac, keine GPU) dafür gut genug und schnell genug ist, und liefert erste Analysen, an denen sich der Nutzen bewerten lässt.

## What Changes

- **Erkennung je Frame** (`hb detect`): Personen und Ball mit einem vortrainierten Objekterkenner (ONNX-Modell über OpenCV-DNN in Go). Je Person der Fußpunkt, umgerechnet in Feldmeter über die vorhandene Kalibrierung; Personen außerhalb des Spielfelds (Bank, Tribüne) werden verworfen.
- **Spielerverfolgung** (`hb players`): Verkettung der Erkennungen zu Wegen in Feldkoordinaten, sodass Kameraschwenks keine Rolle spielen. Rolle je Weg aus der Trikotfarbe: Heim, Gast, Torhüter Heim/Gast, Schiedsrichter.
- **Rückennummern**: automatische Erkennung, wo die Nummer lesbar ist; ein Prüfwerkzeug, in dem der Nutzer Nummern bestätigt, setzt, Wege zusammenführt oder an Verwechslungen trennt. Namen kommen später (Zuordnung über `events.csv`).
- **Ballverfolgung** (`hb ball`): Ball im Bild je Frame (Erkenner plus Bewegungskandidaten), Verkettung zu Flugabschnitten, **3D-Flugbahn** je freiem Flug als Wurfparabel unter Schwerkraft; bei erfassten Würfen gestützt durch Abwurfpunkt und Treffpunkt aus `shots.json`.
- **Analysen** (`hb stats`, Bilder und CSV): Laufstrecke, Geschwindigkeit und Sprints je Spieler; Heatmaps; Abwehrformation je Angriff; Wurfgeschwindigkeit, Abwurfhöhe und Flugbahn; Ballbesitz je Mannschaft und Spieler, Pässe und Passnetz.
- **Sichtprüfung**: Video mit eingeblendeten Wegen, Nummern, Ball und Flugbahn sowie eine Feldskizze von oben (Minimap).
- **Bewertung** mit Kennzahlen am Testvideo (Erkennungsrate, Verwechslungen, Ball gefunden, Rechenzeit) und Empfehlung für den nächsten Schritt.
- **Build**: OpenCV wird mit ONNX-Import gebaut (`make opencv` heute ohne Protobuf); Modelle lädt `make models`.

Bewusst **nicht** Teil dieser Change:
- Training oder Feintuning eigener Modelle (nur vortrainierte Netze; Feintuning ist die naheliegende Folge, falls die Erkennung nicht reicht)
- Namen der Spieler, Abgleich mit dem Spielbericht über Ereignisse hinaus
- Ganzes Spiel: Abnahme am Ausschnitt 0–600 s wie in den vorigen Spikes; die Rechenzeit wird auf ein Spiel hochgerechnet
- Spieler, die außerhalb des Bildausschnitts sind (die Kamera schwenkt): keine Schätzung, Lücke im Weg
- Echtzeit

## Capabilities

### New Capabilities
- `player-tracking`: Personen erkennen, auf das Feld abbilden, über die Zeit zu Wegen verketten, Rolle (Mannschaft, Torhüter, Schiedsrichter) und Rückennummer bestimmen und vom Nutzer korrigieren lassen.
- `ball-tracking`: Ball im Bild erkennen und verfolgen, Flugabschnitte bilden und je Flug eine 3D-Bahn schätzen.
- `match-analytics`: Aus Wegen, Ball und Spielverlauf Kennzahlen, Karten und Videos erzeugen (Laufleistung, Heatmaps, Formationen, Wurf und Ballflug, Ballbesitz und Pässe).

### Modified Capabilities
<!-- keine: court-calibration, court-overlay, shot-annotation und shot-visualization werden nur genutzt -->

## Impact

- Neue Pakete unter `internal/` und neue Unterbefehle von `hb`; nutzt `geometry` (`PixelToCourt`, `CourtToPixel`, Sichtstrahlen), `vision` (Video lesen/schreiben), `overlay`, `shots` und `events`.
- **Neue Abhängigkeiten**: vortrainierte ONNX-Modelle (Personen/Ball, Ziffernerkennung) als Download, nicht im Repo; Lizenz der Modelle muss eine Nutzung ohne Offenlegungspflicht erlauben.
- **Build**: `make opencv` braucht Protobuf für den ONNX-Import; der heutige Build schaltet es wegen eines Konflikts mit den Homebrew-Headern ab. Bestehende Befehle bleiben unverändert.
- **Rechenzeit**: Erkennung auf der CPU, grob 0,1–0,2 s je Frame; eine Halbzeit liegt damit im Bereich mehrerer Stunden. Ergebnisse werden je Schritt im Run-Verzeichnis gespeichert, sodass spätere Schritte ohne erneute Erkennung laufen.
- **Personenbezug**: Wege mit Rückennummern sind personenbezogen (Jugendliche). Sie bleiben im Run-Verzeichnis (gitignoriert); Testdaten im Repo sind synthetisch.
