# Spec Delta

## MODIFIED Requirements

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
