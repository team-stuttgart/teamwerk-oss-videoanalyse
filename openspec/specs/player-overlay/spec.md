# player-overlay Specification

## Purpose
Spieler im Videobild kenntlich machen und einen Spieler über alle seine Szenen verfolgen, ohne
Handarbeit.

## Requirements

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

### Requirement: Ring am Boden
Mit Kamera SHALL der Viewer Ring, Nummer und Laufweg aus der geglätteten Feldposition auf
den Boden projizieren (z = 0), korrigiert um den gleitenden Median (±1 s) der Abweichung des
gemessenen Fußpunkts desselben Wegs. Die Unruhe des Ringmittelpunkts (zweite Differenz von
Bild zu Bild) SHALL am Testlauf im Median höchstens ein Viertel der Unruhe des gemessenen
Fußpunkts betragen.

#### Scenario: Ruhiger Ring
- **WHEN** ein Spieler gleichmäßig läuft und sein Erkennungskasten von Bild zu Bild um einige Pixel springt
- **THEN** gleitet der Ring flüssig mit, ohne die Sprünge des Kastens

### Requirement: Verdeckung durch Personen
Der Viewer SHALL Ring- und Laufwegpunkte auslassen, die weiter von der Kamera entfernt sind
als eine Person und in deren Silhouette liegen. Die Silhouette ist ein Rechteck vom Fußpunkt
bis zur Projektion in 1,8 m Höhe, 0,44 m breit. Nummern-Chips bleiben immer sichtbar.

#### Scenario: Hintere Ringhälfte hinter den Beinen
- **WHEN** ein Spieler auf seinem Ring steht
- **THEN** ist die vordere Ringhälfte vor den Füßen sichtbar und die hintere zwischen den Beinen verdeckt

#### Scenario: Spieler davor
- **WHEN** ein Spieler näher an der Kamera vor dem Ring eines anderen steht
- **THEN** fehlt der Ring dort, wo der vordere Spieler steht

### Requirement: Gewählte Person
Spotlight und Laufweg SHALL sich nur auf eine gewählte Person beziehen. Gewählt wird über
die Spielerauswahl, `--player` oder per Klick auf die Person im Video. Ohne Wahl SHALL kein
Spotlight und kein Laufweg erscheinen. Ein Klick auf die gewählte Person SHALL die Wahl
aufheben. Ein Klick ohne Person SHALL das Video starten oder anhalten.

#### Scenario: Klick wählt
- **WHEN** man im Video auf Gast #32 klickt
- **THEN** ist Gast #32 gewählt, mit Spotlight und Laufweg, und die Spielerauswahl zeigt Gast #32

#### Scenario: Person ohne Nummer
- **WHEN** man auf eine Person ohne Nummer klickt
- **THEN** folgen Spotlight und Laufweg ihrem Weg, der Chip zeigt „?“

#### Scenario: Keine Wahl
- **WHEN** eine Szene läuft und niemand gewählt ist
- **THEN** zeigt das Overlay nur Ringe und Nummern

### Requirement: Laufweg der Person
Der Laufweg SHALL der Identität (Seite, Nummer) folgen, auch über Wegwechsel. Steht die
Nummer in einem Bild auf mehreren Wegen, SHALL die Position gelten, die der vorigen am
nächsten liegt. Wo zwei Positionen weiter auseinander liegen, als ein Spieler in der Zeit
laufen kann (9 m/s + 1 m), SHALL der Laufweg unterbrochen werden.

#### Scenario: Wegwechsel
- **WHEN** #8 von Weg 1 auf Weg 3 übergeht
- **THEN** läuft der Laufweg ohne Lücke weiter

#### Scenario: Falsche Nummer weit weg
- **WHEN** die Nummer 8 kurz auf einem Weg 14 m entfernt steht
- **THEN** springt der Laufweg nicht dorthin

### Requirement: Nummer per Rechtsklick setzen
Fährt die Maus über eine anklickbare Person, SHALL der Viewer die Bodenscheibe unter ihr
(Ringradius) halbtransparent in der Teamfarbe füllen und den Zeiger als Hand zeigen. Teile der
Scheibe hinter einem Körper, der näher an der Kamera steht, bleiben frei, auch hinter den
eigenen Beinen. Die Klickfläche reicht vom Kopf bis unter
den Nummern-Chip und ist mindestens 24 px breit. Trifft ein Klick keine Fläche, zählt die
nächste Fläche bis 14 px Abstand.

Ein Rechtsklick auf einen Feldspieler im Video SHALL ein Menü mit den Kadernummern seiner
Mannschaft aus `match.json` öffnen. Die aktuelle Nummer ist in den Farben der Nummern-Chips hervorgehoben
(Heim schwarz auf gelb, Gast weiß auf schwarz). Dasselbe gilt für die gewählte Person in der
Spielerauswahl der Kopfzeile. Der Klick, der das Menü öffnet, schließt es nicht. Fehlt der Kader,
SHALL das Menü die Nummern zeigen, die im Lauf vorkommen.

Nach der Wahl von N SHALL der Viewer drei Dinge tun:
- Den Weg ab der geklickten Stelle vorwärts und rückwärts auf N setzen, solange er die
  Nummer der geklickten Stelle trägt und höchstens 1 s fehlt.
- N in diesen Frames von anderen Wegen der Mannschaft entfernen.
- Den Eintrag in `number_edits.json` speichern. Ein Eintrag desselben Wegs innerhalb von
  0,5 s wird dabei ersetzt.

Beim Laden SHALL der Viewer alle Einträge so anwenden. „Entfernen“ SHALL den Eintrag an
dieser Stelle löschen. Er wirkt nach erneutem Laden.

#### Scenario: Unbekannten Spieler benennen
- **WHEN** man einen Gast-Spieler ohne Nummer rechts anklickt und 77 wählt
- **THEN** trägt sein Weg sofort die 77, das Spotlight folgt ihm als #77, und nach Neustart des Viewers ist es noch so
