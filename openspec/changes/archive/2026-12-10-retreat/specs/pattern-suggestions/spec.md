# Spec Delta

## ADDED Requirements

### Requirement: Rückzug nach Ballverlust
`hb scenes` SHALL je Ballverlust einer Mannschaft M den Rückzug messen. Als Ballverlust gelten
zwei Fälle:
- Ein Tor von M mit Torzeitpunkt, der Moment ist der Torzeitpunkt.
- Ein Ende eines Angriffs von M ohne Tor, auf das ein Angriff der anderen Mannschaft folgt.
  Der Moment ist der Beginn des gemeinsamen Kehrtmachens: Der Schwerpunkt aller Feldspieler
  bewegt sich, gemittelt über 1 s, schneller als 1,2 m/s in Richtung der eigenen Hälfte von M.
  Gesucht wird ab 12 s vor bis 2 s nach dem Phasenwechsel.

Sind beim Ballverlust weniger als zwei Feldspieler von M in der gegnerischen Hälfte zu sehen,
SHALL kein Rückzug gemeldet werden.

Gemessen SHALL über 12 s nach dem Ballverlust werden:
- **Mannschaftszeit:** Sekunden bis zum ersten Moment, in dem mindestens vier Feldspieler von M
  zu sehen sind und höchstens einer davon in der gegnerischen Hälfte ist.
- **Je Spieler mit Nummer,** der beim Ballverlust in der gegnerischen Hälfte stand: der letzte
  Moment, in dem er dort noch zu sehen ist. Ist das 6 s oder länger nach dem Ballverlust, gilt
  sein Rückzug als zu spät. Ein Spieler außer Bild zählt nicht als zu spät.

Jeder Ballverlust SHALL eine Szene „Rückzug“ ergeben, von 2 s vor dem Ballverlust bis 1 s nach
dem Ende der Messung. Titel: „Rückzug Heim 4,5 s“, mit späten Spielern
„Rückzug Heim 4,5 s · #26 spät“. Die Notiz nennt Auslöser und Zeiten. Szenen mit spätem Spieler
SHALL zu prüfen sein, die anderen nicht.

`hb stats` SHALL dieselben Werte in `stats/retreat.csv` schreiben, eine Zeile je Ballverlust.

#### Scenario: Rückzug nach Fehlwurf
- **WHEN** Heim angreift, der Gast-Torwart den Ball hält und alle Feldspieler kehrtmachen
- **THEN** entsteht eine Szene „Rückzug Heim“ mit der Zeit, bis 5 der 6 Heim-Spieler in der eigenen Hälfte sind

#### Scenario: Ein Spieler bleibt vorn
- **WHEN** Heim #26 nach dem Ballverlust noch 7 s in der gegnerischen Hälfte zu sehen ist
- **THEN** nennt der Titel „#26 spät“ und die Szene ist zu prüfen

#### Scenario: Spieler außer Bild
- **WHEN** die Kamera dem Ball folgt und Heim #26 vorn außer Bild bleibt
- **THEN** gilt #26 nicht als zu spät

#### Scenario: Kein Rückzug nötig
- **WHEN** beim angeblichen Ballverlust alle Spieler der Mannschaft schon in der eigenen Hälfte stehen
- **THEN** entsteht keine Szene
