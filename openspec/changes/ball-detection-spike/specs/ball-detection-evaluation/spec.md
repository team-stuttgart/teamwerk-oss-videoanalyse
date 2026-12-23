# Spec Delta

## Purpose

Misst Ballerkenner reproduzierbar gegen eine Handbeschriftung am Testausschnitt, damit die Wahl
eines Erkenners auf Zahlen statt auf Stichproben beruht.

## ADDED Requirements

### Requirement: Ball-Wahrheit
Das System SHALL eine Handbeschriftung des Balls für den Testausschnitt bereitstellen: mindestens
150 Frames, je Frame entweder der Ballmittelpunkt in Bildpixeln oder die Angabe „nicht
sichtbar“. Die Frames SHALL über den Ausschnitt verteilt sein und Phasen mit Ball in der Hand,
am Boden und im Flug enthalten. Die Beschriftung SHALL als CSV im Repository liegen.

#### Scenario: Beschriftung vollständig
- **WHEN** die Ball-Wahrheit geladen wird
- **THEN** enthält sie mindestens 150 Frames, davon mindestens 30 mit Ball im Flug und mindestens 20 mit „nicht sichtbar“

### Requirement: Kennzahlen je Erkenner
Das System SHALL für jeden Erkenner auf derselben Ball-Wahrheit melden: Anteil der Frames mit
sichtbarem Ball, in denen der gemeldete Ball höchstens 10 px vom beschrifteten Mittelpunkt
liegt (Treffer); Anteil dieser Frames mit Fund an falscher Stelle; Anteil der Frames ohne
sichtbaren Ball, in denen trotzdem ein Ball gemeldet wird (Fehlfund); Treffer getrennt nach
Flug und übrigen Phasen; Rechenzeit je Frame auf dem Intel-Mac.

#### Scenario: Vergleichsbericht
- **WHEN** die Messung für alle Varianten des Spikes gelaufen ist
- **THEN** enthält der README-Abschnitt „Spike-Ergebnis Ballerkennung“ eine Tabelle mit diesen Kennzahlen je Variante und eine Empfehlung für den weiteren Weg

#### Scenario: Ball nicht sichtbar
- **WHEN** ein Erkenner in einem als „nicht sichtbar“ beschrifteten Frame einen Ball meldet
- **THEN** zählt der Fund als Fehlfund und nicht als Treffer
