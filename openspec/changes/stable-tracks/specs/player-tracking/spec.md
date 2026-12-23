# Spec Delta

## ADDED Requirements

### Requirement: Abwechselnde Wege zusammenführen
`hb players` SHALL zwei Wege derselben Rolle zu einem Weg zusammenführen, wenn sie sich in
einem Zeitfenster abwechseln: Sie zeigen sich nie im selben Bild, jeder Übergang vom einen zum
anderen liegt höchstens 0,5 s auseinander und ist mit 9 m/s + 1 m erreichbar, und sie tragen
keine verschiedenen Rückennummern. Das geschieht vor der Obergrenze je Bild. Die Zahl der
Zusammenführungen SHALL in der Ausgabe stehen.

#### Scenario: Verdeckter Spieler hinter einem Mitspieler
- **WHEN** zwei Gast-Spieler hintereinander stehen und die Erkennung den hinteren in 1–5-Bild-Stücken abwechselnd zwei Wegen zuordnet
- **THEN** steht der hintere Spieler in `tracks.csv` als ein Weg mit einer Nummer und ohne Lücken unter 0,5 s

#### Scenario: Zwei Nummern bleiben getrennt
- **WHEN** sich zwei Wege abwechseln, von denen einer #10 und der andere #13 trägt
- **THEN** führt `hb players` sie nicht zusammen

### Requirement: Plätze je Bild stabil vergeben
Sind in einem Bild mehr Wege einer Rolle da als erlaubt, SHALL ein Weg, der im vorigen Bild
einen Platz hatte, ihn behalten, auch ohne Nummer. Identifizierte Wege gehen vor; unter ihnen
gemessen vor geschätzt. Ein nur geschätzter Inhaber ohne Nummer behält den Platz gegen einen
gemessenen Neuling, solange dieser keine 0,5 s am Stück gemessen ist oder näher als 2 m bei ihm
steht (dann ist es vermutlich dieselbe Person).

#### Scenario: Kein Wechsel Bild für Bild
- **WHEN** zwei Wege ohne Nummer um den sechsten Gast-Platz konkurrieren und beide gemessen sind
- **THEN** behält ihn der bisherige Inhaber, bis er keine Position mehr hat

#### Scenario: Neuling erst nach 0,5 s
- **WHEN** der sechste Platz von einem nur geschätzten Weg ohne Nummer gehalten wird und 5 m entfernt ein neuer Weg gemessen auftaucht
- **THEN** übernimmt der neue Weg den Platz erst, wenn er 0,5 s am Stück gemessen ist, und danach wechselt der Platz nicht zurück

### Requirement: Kurze Schätz-Stücke verwerfen
`hb players` SHALL Stücke eines Wegs ohne Nummer verwerfen, die kürzer als 0,5 s sind und nur
aus geschätzten Positionen bestehen.

#### Scenario: Ring hinter der Torlinie
- **WHEN** ein Weg ohne Nummer für 3 Bilder nur geschätzt hinter der Torlinie steht
- **THEN** fehlen diese Bilder in `tracks.csv`

### Requirement: Flackern messen
`hb inspect --flicker` SHALL für den gewählten Bereich ausgeben: Zahl der Weg-Stücke unter
0,5 s (mit und ohne Nummer, gemessen und geschätzt) und Zahl der Hin-und-her-Wechsel zweier
Wege derselben Rolle.

#### Scenario: Abnahme am 19.12.
- **WHEN** `hb players` mit dieser Änderung das Spiel vom 19.12. neu berechnet
- **THEN** meldet `hb inspect --flicker` für das ganze Spiel höchstens ein Viertel der vorherigen 6343 kurzen Stücke und höchstens ein Viertel der vorherigen 1669 Wechsel, und der Anteil der Positionen mit Nummer sinkt nicht
