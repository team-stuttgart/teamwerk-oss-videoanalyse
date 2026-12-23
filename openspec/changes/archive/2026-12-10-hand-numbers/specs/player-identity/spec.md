# Spec Delta

## ADDED Requirements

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
