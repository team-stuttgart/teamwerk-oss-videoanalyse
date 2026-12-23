# pattern-suggestions Specification

## Purpose
Schlägt taktische Muster aus den Laufwegen als Szenen vor (Kreuzen, 1:1, Rückzug nach Ballverlust). Vorschläge mit unsicherer Regel sind zu prüfen; die Entscheidungen im Viewer sind der Maßstab für die nächste Regelversion.

## Requirements

### Requirement: Kreuzen
Während eines Angriffs SHALL `hb scenes` ein Kreuzen melden, wenn zwei Spieler des angreifenden
Teams mit Rückennummer bis 12 m vor dem angegriffenen Tor innerhalb von 1,4 s ihre seitliche
Reihenfolge tauschen. Vorher und nachher MUSS der seitliche Abstand jeweils mehr als 1 m
betragen, und dazwischen MÜSSEN sie sich näher als 2 m kommen. Funde desselben Paars innerhalb
von 2 s SHALL eine Szene sein.

#### Scenario: Zwei Rückraumspieler kreuzen
- **WHEN** Heim #26 von y = +3 nach −3 und #29 von −3 nach +3 läuft, beide 10 m vor dem Tor, während eines Heim-Angriffs
- **THEN** entsteht eine Szene „Kreuzen Heim #26 / #29“ um den Moment der größten Nähe

#### Scenario: Parallel laufen
- **WHEN** zwei Angreifer 3 m nebeneinander parallel laufen
- **THEN** entsteht keine Szene

### Requirement: 1:1
Während eines Angriffs SHALL `hb scenes` ein 1:1 melden, wenn ein Angreifer mit Rückennummer
6–10 m vor dem Tor über 0,6 s schneller als 3 m/s auf das Tor zuläuft und ein Feldspieler des
anderen Teams näher als 1,2 m ist. Der Verteidiger SHALL mit Nummer genannt werden, wenn er eine
hat.

#### Scenario: Durchbruch mit Gegenspieler
- **WHEN** Heim #8 mit 5 m/s von 10 m auf das Tor zuläuft und Gast #32 0,8 m neben ihm bleibt
- **THEN** entsteht eine Szene „1:1 Heim #8 gegen #32“

### Requirement: Prüfvorschlag
Musterszenen SHALL die Sicherheit 0,5 haben und damit zu prüfen sein. Ihr Schlüssel SHALL
`<art>:<seite>:<gerundete Sekunde>` sein, damit Entscheidungen im Viewer einen neuen Lauf
überstehen. Der Viewer SHALL sie mit eigenen Chips „Kreuzen“ und „1:1“ zeigen.

#### Scenario: Bestätigen
- **WHEN** der Nutzer ein Kreuzen mit B bestätigt und `hb scenes` erneut läuft
- **THEN** trägt die Szene den Status bestätigt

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
