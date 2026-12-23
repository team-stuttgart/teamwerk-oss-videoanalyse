# Spec Delta

## ADDED Requirements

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
