# player-tracking Specification

## Purpose
Verfolgt die Personen auf dem Feld als Wege und hält sie sauber: keine Geister-Wege von Zuschauern, Trainern oder Doppelerkennungen, keine kurz flackernden Nummern.

## Requirements

### Requirement: Geister entfernen
`hb players` SHALL Wege entfernen, die keine Person auf dem Feld sind, und die Zahl je Grund
ausgeben:
- Wege unter 1,5 s, die keine zwei anderen Wege überbrücken. Eine Brücke ist ein Weg, vor
  dessen Anfang ein anderer Weg endet und nach dessen Ende ein anderer beginnt, jeweils
  höchstens 1,5 s und mit 9 m/s + 1,5 m erreichbar.
- Wege unter 1,5 s, deren Median-Abstand zur nächsten anderen Person unter 0,8 m liegt.
- Wege von Feldspielern oder Unbekannten von mindestens 5 s, die zu 90 % bei |y| ≥ 9,3 m
  stehen und sich kaum bewegen (Ausdehnung p10–p90 unter 4 m entlang und 1 m quer).

#### Scenario: Brücke bleibt
- **WHEN** ein Spieler bei einer Kreuzung kurz verdeckt ist und sein Weg dort in drei Stücke zerfällt
- **THEN** bleibt das kurze Mittelstück erhalten

#### Scenario: Blitz fällt weg
- **WHEN** für 0,4 s ein Weg ohne Vorgänger und Nachfolger erscheint
- **THEN** fehlt er in `tracks.csv`

#### Scenario: Trainer am Rand
- **WHEN** ein Erwachsener im dunklen Shirt 20 s an der Seitenlinie steht
- **THEN** fehlt sein Weg in `tracks.csv`, der Schiedsrichter an derselben Linie bleibt

### Requirement: Nummer halten
Fehlt in einem Weg die Nummer kürzer als 1 s und steht davor und danach dieselbe Nummer,
SHALL `hb players` die Lücke mit dieser Nummer füllen.

#### Scenario: Flackern
- **WHEN** #8 in einem Weg für 0,5 s keine Nummer hat
- **THEN** steht in `tracks.csv` durchgehend 8
