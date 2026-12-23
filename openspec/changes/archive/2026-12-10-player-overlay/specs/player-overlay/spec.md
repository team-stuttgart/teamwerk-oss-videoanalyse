# Spec Delta

## Purpose

Spieler im Videobild kenntlich machen und einen Spieler über alle seine Szenen verfolgen, ohne
Handarbeit.

## ADDED Requirements

### Requirement: Spieler im Bild
Liegen `tracks.csv`, `poses.csv` und `calibration.json` im Run, SHALL der Viewer für das
angezeigte Bild jeden Weg als Ring am Fußpunkt zeigen: Heim gelb, Gast dunkel, Schiedsrichter
grau mit „SR“, Torhüter mit „TW“ und Nummer. Bekannte Rückennummern SHALL über dem Ring stehen.
Fußpunkt ist der gemessene Bildpunkt (`u`, `v`). Fehlt er, SHALL die Feldposition mit der
Kamera dieses Bildes projiziert werden. Das Bild der Wege SHALL das zur Videozeit nächste sein,
höchstens eine Bilddauer entfernt, sonst SHALL kein Overlay erscheinen. Fehlen die Dateien,
SHALL der Viewer ohne Overlay arbeiten.

#### Scenario: Ringe bei 182,65 s
- **WHEN** der Viewer den Testlauf bei 182,65 s zeigt
- **THEN** liegen die Ringe an den Füßen der Spieler, und #11 Heim trägt seine Nummer

### Requirement: Projektion
Die Projektion SHALL der von `hb` entsprechen: Drehung aus dem Quaternion in `poses.csv`,
Zentrum und Linse (f, cx, cy, k1, k2) aus `calibration.json`. Am Testlauf SHALL die Projektion
der Feldposition im Median höchstens 5 px vom gemessenen Fußpunkt abweichen.

#### Scenario: Abgleich mit gemessenen Fußpunkten
- **WHEN** der Test für gemessene Zeilen des Testlaufs die Feldposition projiziert
- **THEN** liegt der Median der Abweichung unter 5 px

### Requirement: Spotlight mit Laufweg
Der Viewer SHALL einen Spieler hervorheben: Akzent-Ring, Nummern-Chip über dem Kopf (Projektion
von 1,9 m Höhe) und den Laufweg der letzten 4 s als Linie am Boden, projiziert mit der Kamera
des aktuellen Bildes. Ohne Auswahl SHALL das Spotlight dem ersten Beteiligten der Szene am
Abspielkopf folgen, gefunden über Team und Nummer im aktuellen Bild. Mit Auswahl SHALL es
dem gewählten Spieler folgen.

#### Scenario: Torschütze ohne Klick
- **WHEN** der Abspielkopf in der Szene „Tor Heim #8 · 2:1“ steht und #8 Heim im Bild erkannt ist
- **THEN** trägt #8 den Akzent-Ring mit Laufweg

### Requirement: Ebenen
Über dem Video SHALL es Chips für die Ebenen Nummern, Spotlight und Laufweg geben, umschaltbar
per Klick und mit den Tasten 1, 2 und 3. Alle drei sind anfangs an.

#### Scenario: Nummern aus
- **WHEN** der Nutzer 1 drückt
- **THEN** verschwinden die Ringe aller Spieler, das Spotlight bleibt

### Requirement: Spieler-Auswahl
Die Kopfzeile SHALL eine Auswahl aller Spieler mit Rückennummer je Team bieten. Ist ein Spieler
gewählt, SHALL die Szenenliste nur Szenen zeigen, die ihn als Beteiligten mit Nummer und Team
führen, und J/K SHALL nur zwischen diesen springen. Daneben SHALL der Viewer Laufstrecke,
Sprints und Höchstgeschwindigkeit des Spielers aus `stats/players.csv` zeigen, falls vorhanden
(Zeilen mit dieser Nummer und diesem Team zusammengezählt).

#### Scenario: Alle Szenen von #8
- **WHEN** der Nutzer „Heim #8“ wählt
- **THEN** zeigt die Liste das Tor #8 und den Angriff mit diesem Tor, wenn der Chip „Angriffe“ an ist; K springt zur nächsten Szene von #8
