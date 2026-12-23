# ball-possession Specification

## Purpose
Misst die Erkennung des Ballbesitzes (wer hat den Ball, je Zeitpunkt) gegen eine Handbeschriftung, unabhängig von den Weg-Nummern des Trackers.

## Requirements

### Requirement: Messung unabhängig von Track-IDs
Das System SHALL den Ballhalter der Handbeschriftung beim Messen über den geklickten Bildpunkt
dem Weg im aktuellen `tracks.csv` zuordnen, mit derselben Regel wie das
Beschriftungswerkzeug, und nicht über die beim Beschriften gespeicherte Track-ID. Sekunden,
deren Klick keinem Weg zuzuordnen ist, SHALL es als Spielsekunden zählen, nie als richtig, und
ihre Anzahl melden.

#### Scenario: Neu berechnete Wege
- **WHEN** `hb players` nach dem Beschriften erneut läuft und die Wege andere Nummern bekommen
- **THEN** misst `hb possession` gegen den Weg, der jetzt am geklickten Spieler liegt

#### Scenario: Kein Weg am Klick
- **WHEN** im beschrifteten Frame kein Weg am geklickten Bildpunkt liegt
- **THEN** zählt die Sekunde als falsch und die Ausgabe nennt die Anzahl solcher Sekunden
