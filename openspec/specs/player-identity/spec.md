# player-identity Specification

## Purpose
Hält die Identität jedes Spielers über Verdeckungen, Lücken und Kreuzungen hinweg per Erscheinungsbild und überträgt eine einmal sicher gelesene Rückennummer auf alle Zeitpunkte dieses Spielers, bis er im Auswechselraum gewechselt werden kann.

## Requirements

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
Das System SHALL Rückennummern aus Lesungen beider Ziffernleser ableiten, die gegen den Kader
der Mannschaft decodiert werden, deren Trikotfarbe die Erkennung zeigt. Es SHALL Wege an
Stellen trennen, an denen sie die Person wechseln können (Auswechselraum, Lücke, enger Kontakt
mit einem Mitspieler), und die Nummern allen Wegstücken einer Mannschaft gemeinsam zuordnen:
aus der Wahrscheinlichkeit der Lesungen, dem Erscheinungsbild ohne den Trikot-Anteil der
Mannschaft und dem Ausschluss. Je Mannschaft SHALL eine Nummer zu jedem Zeitpunkt höchstens
einem Spieler gehören. Einstellige Nummern SHALL nur gelten, wenn beide Leser sie lesen.

#### Scenario: Eine sichere Lesung genügt
- **WHEN** die Nummer eines Spielers in einem Wegstück einmal sicher gelesen wurde und die Nummer in der Mannschaft insgesamt durch mehrere sichere Lesungen belegt ist
- **THEN** tragen alle Positionen dieses Wegstücks die Nummer, auch die vor der Lesung

#### Scenario: Wechsel im Auswechselraum
- **WHEN** ein Weg in den Auswechselraum führt und danach weitergeht
- **THEN** beginnt ein neues Wegstück, das seine Nummer aus eigenen Belegen bekommt

#### Scenario: Doppelte Nummer
- **WHEN** zwei gleichzeitige Wegstücke einer Mannschaft dieselbe Nummer lesen
- **THEN** behält das Wegstück mit den stärkeren Belegen die Nummer

#### Scenario: Kreuzung mit Wegtausch
- **WHEN** zwei Mitspieler sich nahe kommen und der Tracker ihre Wege danach vertauscht
- **THEN** folgen die Nummern nach dem Kontakt den dort gelesenen Nummern, nicht dem Weg

#### Scenario: Ausschluss
- **WHEN** ein Spieler ohne Lesung auf dem Feld ist und von den bekannten Nummern seiner Mannschaft nur eine zu diesem Zeitpunkt frei ist
- **THEN** bekommt er diese Nummer

### Requirement: Qualität am Testausschnitt
Das System SHALL am Testausschnitt (0–300 s) melden, welcher Anteil der
Feldspieler-Positionen eine Nummer trägt, und – wenn eine Handbeschriftung
(`gt_numbers.csv`: Frame, Fußpunkt, Nummer) vorliegt – wie viele beschriftete Positionen die
richtige, eine falsche oder keine Nummer tragen. Ziel: mindestens 90 % der
Feldspieler-Positionen mit Nummer, davon an den beschrifteten Positionen mindestens 90 %
richtig.

#### Scenario: Messung mit Handbeschriftung
- **WHEN** die Kette am Testausschnitt mit vorhandener Handbeschriftung läuft
- **THEN** meldet der Ergebnisbericht Anteil mit Nummer sowie richtig/falsch/ohne an den beschrifteten Positionen

#### Scenario: Vorher-nachher-Bericht
- **WHEN** eine Änderung an der Nummernzuordnung am Testausschnitt gemessen wird
- **THEN** nennt ihr Ergebnisbericht Anteil mit Nummer und richtig/falsch/ohne an den beschrifteten Positionen jeweils vorher und nachher

### Requirement: Vorlagen-Rückfall nur mit vollständigen Vorlagen
Das System SHALL beim Lesen mit Ziffernvorlagen (Torschützen in `hb goals`) keine Nummer
ausgeben, wenn für eine Kadernummer mit der Stellenzahl des Ausschnitts eine Ziffer keine
Vorlage hat.

#### Scenario: Keine Vorlage für 7
- **WHEN** der Kader die 71 enthält und keine Vorlage für die Ziffer 7 gelernt wurde
- **THEN** liefert der Vorlagen-Rückfall für zweistellige Ausschnitte keine Nummer

### Requirement: Einstellige Torschützen nur mit zwei Lesern
Das System SHALL beim Lesen der Torschützen eine einstellige Nummer nur zählen, wenn beide
Ziffernleser sie auf demselben Ausschnitt lesen.

#### Scenario: Streifen als 7
- **WHEN** der CRNN-Leser auf einem Ausschnitt eine 7 liest und PP-OCR keine oder eine andere Nummer
- **THEN** zählt die Lesung nicht als Stimme für die 7

### Requirement: Kontinuität der Identität
Nach der globalen Zuordnung SHALL `hb players` je Spieler (Team und Rückennummer) die Kette
der Wegstücke mit der größten Gesamtdauer bestimmen. In dieser Kette SHALL jedes Stück vom
vorigen aus erreichbar sein: Abstand höchstens 9 m/s × Zeitabstand + 1 m, keine Überlappung
in der Zeit. Stücke dieses Spielers außerhalb der Kette mit höchstens 1 s Dauer SHALL ihre
Nummer verlieren. Ein Stück ist eine Folge von Punkten eines Wegs mit derselben Nummer ohne
Lücke über 0,5 s.

#### Scenario: Flackern entfernt
- **WHEN** Nummer 8 von 10,0 bis 20,0 s auf Weg A bei x ≈ 0 liegt und von 14,0 bis 14,4 s zusätzlich auf Weg B 10 m entfernt
- **THEN** verliert Weg B von 14,0 bis 14,4 s die Nummer, Weg A behält sie

#### Scenario: Wechsel über erreichbare Stücke bleibt
- **WHEN** Nummer 8 bis 12,0 s auf Weg A liegt und ab 12,2 s auf Weg B 1 m weiter
- **THEN** behalten beide Stücke die Nummer

### Requirement: Sprünge im Qualitätsbericht
Der Qualitätsbericht von `hb players` SHALL die Identitätssprünge je Minute angeben: wie oft
die Position eines Spielers zwischen zwei Messungen schneller als 15 m/s springt.

#### Scenario: Testlauf
- **WHEN** `hb players` den Testlauf 0–300 s neu berechnet
- **THEN** meldet der Bericht deutlich weniger Sprünge als vorher (418 in 300 s), bei unveränderter Trefferquote an den Handlabels (113/118, Holdout 51/53)

### Requirement: Anker aus dem Spielbericht
Liegt `goals.json` im Run, SHALL `hb players` je Tor mit Berichtsnummer N der Mannschaft M und
Wurfzeitpunkt s prüfen, ob in [s − 3 s, s] zwei Bedingungen gelten:
- N steht nach der ersten Zuordnung auf keinem Weg.
- Genau ein Feldspielerweg von M ist mindestens die Hälfte des Fensters im Bild und zu
  mindestens 80 % seiner Punkte ohne Nummer.

Gelten beide, SHALL dieser Weg im Fenster Lesungen von N mit p = 0,99 im Abstand von 0,5 s
erhalten, und die globale Zuordnung SHALL erneut laufen. Nummern außerhalb des Kaders SHALL
nicht verankert werden. Je Tor SHALL eine Zeile das Ergebnis melden.

Eine Nummer, die nur aus Ankern stammt (keine sichere Kamera-Lesung im Lauf), SHALL ohne
eigene Lesungen nur an Wegstücke gehen, deren Aussehen höchstens 0,3 (Kosinus-Abstand) vom
Prototyp der Nummer entfernt ist. Sie SHALL nicht an der Ausschluss-Zuordnung teilnehmen.

#### Scenario: Rechtsaußen ohne lesbare Nummer
- **WHEN** der Bericht Gast #73 als Torschützen nennt, 73 nirgends erkannt ist und vor dem Wurf nur ein Gast-Feldspieler keine Nummer hat
- **THEN** trägt dieser Weg nach dem Lauf die 73, ebenso weitere Wegstücke mit ähnlichem Aussehen

#### Scenario: Mehrdeutig
- **WHEN** vor dem Wurf zwei Gast-Feldspieler ohne Nummer sind
- **THEN** wird kein Anker gesetzt und die Meldung nennt den Grund

#### Scenario: Keine Sammelnummer
- **WHEN** ein Gast-Stück ohne Nummer anders aussieht als #73
- **THEN** bekommt es die 73 nicht, auch wenn sie in diesem Moment frei ist

### Requirement: Handkorrekturen der Nummer
Liegt `number_edits.json` im Run, SHALL `hb players` je Eintrag (Mannschaft M, Nummer N,
Zeit t, Position x, y) den Feldspielerweg von M suchen, der zur Zeit t (±0,1 s) der Position
am nächsten ist, höchstens 1,5 m entfernt. Er SHALL dort eine Handlesung von N erhalten.

Das Wegstück der globalen Zuordnung, das die Handlesung enthält, SHALL die Nummer N tragen.
Die Zuordnung SHALL es nicht umnummerieren und SHALL N nicht an überlappende Stücke von M
vergeben. Eine Nummer außerhalb des Kaders SHALL ignoriert werden. Je Eintrag SHALL eine
Zeile melden, welcher Weg die Nummer bekam oder warum keiner.

#### Scenario: Spieler ohne lesbare Nummer
- **WHEN** ein Eintrag Gast #77 auf einen Weg ohne Nummer setzt
- **THEN** trägt das Stück dieses Wegs nach dem Lauf die 77

#### Scenario: Falsch gelesene Nummer
- **WHEN** die Kamera auf einem Stück mehrfach 43 liest und ein Eintrag dort 54 setzt
- **THEN** trägt das Stück die 54, und ein anderes Stück, das zur selben Zeit 54 hatte, verliert sie

#### Scenario: Niemand an der Stelle
- **WHEN** zur Zeit des Eintrags kein Weg der Mannschaft näher als 1,5 m ist
- **THEN** bleibt alles wie ohne Eintrag und die Meldung nennt den Grund
