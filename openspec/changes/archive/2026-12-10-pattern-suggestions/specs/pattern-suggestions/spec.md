# Spec Delta

## ADDED Requirements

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
