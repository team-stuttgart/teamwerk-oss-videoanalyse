# Spec Delta

## MODIFIED Requirements

### Requirement: Stabiler Szenenschlüssel
Jede Szene in `scenes.json` SHALL einen Schlüssel `key` der Form `<kind>:<event_seq>` tragen,
der sich bei einem neuen Lauf von `hb scenes` mit demselben Spielbericht nicht ändert. Eine im
Viewer selbst getaggte Szene SHALL den Schlüssel `hand:<n>` tragen. n ist eine laufende Nummer
je Run, die nach dem Löschen einer Szene nicht wieder vergeben wird.

#### Scenario: Schlüssel eines Tors
- **WHEN** `hb scenes` ein Tor aus Zeile 3 des Spielberichts erzeugt
- **THEN** hat die Szene `key` = `tor:3`, auch wenn sich ihre `id` durch andere Szenen verschiebt

#### Scenario: Schlüssel eigener Szenen
- **WHEN** der Nutzer die Szenen `hand:1` und `hand:2` anlegt, `hand:2` löscht und eine weitere anlegt
- **THEN** hat die neue Szene den Schlüssel `hand:3`

### Requirement: Entscheidungen überstehen einen neuen Lauf
`hb scenes` SHALL `scene_edits.json` nach dem Aufbau anwenden: Entscheidungen, Änderungen an
Zeit, Art, Team, Nummer und Notiz sowie eigene Szenen. Einträge ohne passende Szene SHALL der
Befehl mit ihrem Schlüssel melden und in der Datei behalten.

#### Scenario: Neu berechnen
- **WHEN** eine Szene verworfen wurde und der Nutzer `hb scenes` erneut ausführt
- **THEN** steht die Szene in `scenes.json` wieder mit `review` = `verworfen`

#### Scenario: Geänderte Zeit bleibt
- **WHEN** der Nutzer das Ende einer Szene `ballverlust:heim:640` auf 645 s gesetzt hat und `hb scenes` erneut ausführt
- **THEN** endet die Szene in `scenes.json` bei 645,0 s
