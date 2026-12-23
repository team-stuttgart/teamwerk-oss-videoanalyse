# Spec Delta

## ADDED Requirements

### Requirement: Ruhige Ringe
Ein Weg ohne Nummer, dessen zusammenhängendes Stück kürzer als 0,5 s ist, SHALL im Viewer nicht
erscheinen. Fehlt ein Weg in Bildern zwischen zwei seiner Positionen, die höchstens 0,5 s
auseinanderliegen, SHALL sein Ring an der dazwischen geschätzten Stelle stehen bleiben.

#### Scenario: Kein Blinken in Minute 8
- **WHEN** der Viewer das Spiel vom 19.12. zwischen 600 s und 660 s Bild für Bild zeigt
- **THEN** erscheint kein Ring ohne Nummer für weniger als 0,5 s, und kein Ring verschwindet für weniger als 0,5 s

#### Scenario: Längere Lücke bleibt sichtbar
- **WHEN** ein Spieler 2 s lang verdeckt ist und sein Weg dort keine Positionen hat
- **THEN** zeigt der Viewer in dieser Zeit keinen Ring für ihn
