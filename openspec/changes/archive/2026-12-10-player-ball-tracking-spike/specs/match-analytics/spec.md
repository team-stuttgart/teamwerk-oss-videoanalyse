# Spec Delta

## Purpose

Leitet aus den Wegen der Spieler, dem Ball und dem Spielverlauf Kennzahlen, Karten und Videos ab: Laufleistung, Aufenthaltsorte, Formationen, Wurf und Ballflug, Ballbesitz und Pässe.

## ADDED Requirements

### Requirement: Laufleistung je Spieler
Das System SHALL je Spieler (Weg bzw. zusammengeführte Wege) Laufstrecke, mittlere und höchste Geschwindigkeit, Zeit in Geschwindigkeitsbereichen (Gehen, Traben, Laufen, Sprint) und die Zahl der Sprints berechnen. Grundlage SHALL nur die gemessene Zeit sein; die gemessene Dauer je Spieler SHALL mit ausgegeben werden. Messrauschen SHALL vor der Berechnung geglättet werden, sodass ein stillstehender Spieler keine Laufstrecke ansammelt.

#### Scenario: Stillstehender Spieler
- **WHEN** ein Spieler 10 s an einer Stelle steht
- **THEN** sammelt er in dieser Zeit höchstens 1 m Laufstrecke an

#### Scenario: Lücke im Weg
- **WHEN** ein Spieler 20 s außerhalb des Bildausschnitts ist
- **THEN** zählt diese Zeit weder zur Laufstrecke noch zur gemessenen Dauer

### Requirement: Heatmaps
Das System SHALL je Spieler und je Mannschaft eine Karte der Aufenthaltsorte auf dem Spielfeld als Bild erzeugen, getrennt nach eigenem Angriff und eigener Abwehr, soweit der Ballbesitz bekannt ist. Die Karte SHALL auf die gemessene Zeit normiert sein.

#### Scenario: Mannschaftskarte
- **WHEN** der Nutzer die Heatmap der Heimmannschaft erzeugt
- **THEN** zeigt das Bild das Spielfeld mit Linien und die Aufenthaltsdichte der Heimspieler, getrennt nach Angriff und Abwehr

### Requirement: Formationen
Das System SHALL für jeden Angriff der Gegenmannschaft die Abwehrformation der verteidigenden Mannschaft bestimmen (z. B. 6:0, 5:1, 3:2:1, 4:2) aus der Tiefe der Feldspieler vor dem eigenen Tor, mit Zeitraum und Sicherheit. Sind weniger als 5 Abwehrspieler gemessen, SHALL die Formation unbekannt sein. Zusätzlich SHALL das System die mittleren Positionen der Spieler je Angriff bzw. Abwehr als Bild ausgeben.

#### Scenario: Flache Abwehr
- **WHEN** alle sechs Abwehrspieler während eines Angriffs höchstens 2 m vor der 6m-Linie stehen
- **THEN** meldet das System für diesen Angriff die Formation 6:0

#### Scenario: Zu wenige Spieler gemessen
- **WHEN** während eines Angriffs nur 4 Abwehrspieler im Bild sind
- **THEN** meldet das System die Formation als unbekannt

### Requirement: Ballbesitz und Pässe
Das System SHALL je Zeitpunkt den Ballbesitz (Mannschaft und, soweit bekannt, Spieler) aus der Nähe des Balls zu den Spielern ableiten, Angriffe als zusammenhängenden Ballbesitz einer Mannschaft bilden und Pässe als freie Flüge zwischen zwei Spielern derselben Mannschaft erkennen. Es SHALL Ballbesitzanteile je Mannschaft, Ballbesitzzeit und Ballkontakte je Spieler, Pässe je Spieler sowie ein Passnetz (wer zu wem, wie oft) ausgeben. Flüge zum Gegner SHALL als Ballverlust zählen, nicht als Pass.

#### Scenario: Pass zwischen Mitspielern
- **WHEN** Spieler 7 den Ball zu Spieler 11 derselben Mannschaft wirft
- **THEN** zählt das System einen Pass von 7 zu 11 und setzt den Ballbesitz auf 11

#### Scenario: Abgefangener Ball
- **WHEN** ein Pass von einem Gegenspieler gefangen wird
- **THEN** zählt das System keinen Pass, sondern einen Ballverlust, und der Ballbesitz wechselt zur anderen Mannschaft

### Requirement: Wurf und Ballflug
Das System SHALL für jeden Wurf aufs Tor (erfasst oder als Flug zum Tor erkannt) Abwurfposition, Abwurfhöhe, Wurfgeschwindigkeit, Flugzeit und Treffpunkt bzw. Endpunkt ausgeben und die Würfe mit dem Spielverlauf verknüpfen, soweit Zeitpunkt und Mannschaft übereinstimmen. Die Flugbahnen SHALL in Wurfkarte und Analysevideo dargestellt werden.

#### Scenario: Tor mit erfasstem Wurf
- **WHEN** für ein Tor ein Wurf erfasst ist und eine 3D-Bahn vorliegt
- **THEN** enthält die Ausgabe Wurfgeschwindigkeit und Abwurfhöhe, und Wurfkarte und Video zeigen die gekrümmte Bahn statt einer Geraden

### Requirement: Ausgaben
Das System SHALL alle Kennzahlen als CSV-Dateien und die Karten als Bilder im Run-Verzeichnis ablegen und ein Video erzeugen, das Wege, Rollen, Nummern, Ball und Flugbahn ins Originalbild einblendet und eine Feldskizze von oben mit allen gemessenen Spielern und dem Ball zeigt. Spieler SHALL in allen Ausgaben über Mannschaft und Rückennummer bezeichnet sein, ohne Namen.

#### Scenario: Analyse eines Runs
- **WHEN** Erkennung und Verfolgung für einen Run gelaufen sind und der Nutzer die Analyse startet
- **THEN** liegen Kennzahlen-CSV, Heatmaps, Formationsbilder, Passnetz und das Analysevideo im Run-Verzeichnis
