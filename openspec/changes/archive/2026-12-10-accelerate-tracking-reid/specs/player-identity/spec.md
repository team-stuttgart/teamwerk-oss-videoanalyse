# Spec Delta

## Purpose

Hält die Identität jedes Spielers über Verdeckungen, Lücken und Kreuzungen hinweg per Erscheinungsbild und überträgt eine einmal sicher gelesene Rückennummer auf alle Zeitpunkte dieses Spielers, bis er im Auswechselraum gewechselt werden kann.

## ADDED Requirements

### Requirement: Erscheinungsbild je Person
Das System SHALL für jede erkannte Person auf dem Feld ein Merkmal ihres Erscheinungsbilds bestimmen, das Personen im gleichen Trikot unterscheidet (Statur, Haare, Schuhe, Stutzen), und es mit der Erkennung speichern.

#### Scenario: Gleiches Trikot
- **WHEN** zwei Spieler derselben Mannschaft im selben Frame erkannt werden
- **THEN** liegen für beide Merkmale vor, die sich stärker unterscheiden als die Merkmale desselben Spielers in benachbarten Frames

### Requirement: Zuordnung nach Ort und Erscheinungsbild
Das System SHALL Erkennungen den Wegen nach Feldposition und Erscheinungsbild zuordnen. Nach einer Verdeckung, einer Lücke oder einem Verlassen des Bildausschnitts SHALL es einen Weg nur fortsetzen, wenn Ort, Zeit und Erscheinungsbild zusammenpassen; sonst SHALL es einen neuen Weg beginnen.

#### Scenario: Kreuzung zweier Mitspieler
- **WHEN** zwei Spieler derselben Mannschaft sich kreuzen und dabei kurz verdecken
- **THEN** folgt jeder Weg danach demselben Spieler wie vorher

#### Scenario: Rückkehr in den Bildausschnitt
- **WHEN** ein Spieler den Bildausschnitt für bis zu 12 s verlässt und wieder erscheint
- **THEN** setzt das System seinen Weg fort, sofern das Erscheinungsbild passt, und kennzeichnet die Zeit dazwischen als Lücke

### Requirement: Rückennummer über die Identität
Das System SHALL Rückennummern nur aus sicheren Lesungen ableiten und eine sichere Lesung auf den gesamten Abschnitt der Identität übertragen, vorwärts und rückwärts. Ein Abschnitt SHALL nur dort enden, wo der Spieler den Auswechselraum an der Bankseite betritt. Je Mannschaft SHALL eine Nummer zu jedem Zeitpunkt höchstens einem Spieler gehören; bei Widerspruch gewinnt der Abschnitt mit der stärkeren Evidenz, der andere bleibt ohne Nummer.

#### Scenario: Eine sichere Lesung genügt
- **WHEN** die Nummer eines Spielers einmal sicher gelesen wurde und er danach 60 s ohne Wechsel spielt
- **THEN** tragen alle Positionen dieses Abschnitts die Nummer, auch die vor der Lesung

#### Scenario: Wechsel im Auswechselraum
- **WHEN** ein Weg in den Auswechselraum führt und danach weitergeht
- **THEN** beginnt ein neuer Abschnitt, der seine Nummer aus eigenen Lesungen bekommt

#### Scenario: Doppelte Nummer
- **WHEN** zwei gleichzeitige Abschnitte einer Mannschaft dieselbe Nummer lesen
- **THEN** behält der Abschnitt mit mehr sicheren Lesungen die Nummer, der andere bleibt ohne Nummer

### Requirement: Qualität am Testausschnitt
Das System SHALL am Testausschnitt (0–300 s) melden, wie viele Wegwechsel (Weg folgt danach einer anderen Person) in drei Stichproben à 30 s vorkommen und welcher Anteil der Feldspieler-Positionen eine Nummer trägt; beide Werte SHALL gegenüber dem Stand vor dieser Change besser sein. Für die vier Tore des Testausschnitts SHALL der Bericht angeben, wie viele Torschützen passend zum Spielbericht erkannt werden.

#### Scenario: Vorher-nachher-Bericht
- **WHEN** die Messung nach der Umsetzung am Testausschnitt läuft
- **THEN** enthält der Ergebnisbericht Wegwechsel, Anteil mit Nummer und Torschützen jeweils vorher und nachher
