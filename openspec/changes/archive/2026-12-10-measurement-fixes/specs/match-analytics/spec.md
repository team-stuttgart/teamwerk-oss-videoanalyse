# Spec Delta

## ADDED Requirements

### Requirement: Ballbesitz aus dem Ballort je Zeitpunkt
Das System SHALL Ballbesitz, Ballkontakte, Pässe und Ballverluste aus `possession.csv`
(Ballhalter je Zeitpunkt aus `hb possession`) berechnen, wenn die Datei vorliegt, und nur
sonst aus `ball.csv` und `flights.json`. Ohne Ballflüge SHALL ein Wechsel des Halters zwischen
zwei Wegen als Ballwechsel gelten, Halter unter 0,4 s nicht.

#### Scenario: Gesamtlauf
- **WHEN** `hb analyze` durchgelaufen ist (ohne `hb ball`)
- **THEN** meldet `hb stats` Ballbesitz je Mannschaft, Pässe und Ballverluste aus `possession.csv`

#### Scenario: Kurzer Halter
- **WHEN** der Halter für 0,2 s zu einem Nachbarn springt und zurück
- **THEN** zählt das weder als Pass noch als Ballverlust
