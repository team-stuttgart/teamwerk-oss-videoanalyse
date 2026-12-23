# scene-review Specification

## Purpose
Trainer bestätigen oder verwerfen automatisch erkannte Szenen mit einem Tastendruck. Die
Entscheidung bleibt erhalten und wirkt in allen Werkzeugen.

## Requirements

### Requirement: Stabiler Szenenschlüssel
Jede Szene in `scenes.json` SHALL einen Schlüssel `key` der Form `<kind>:<event_seq>` tragen,
der sich bei einem neuen Lauf von `hb scenes` mit demselben Spielbericht nicht ändert.

#### Scenario: Schlüssel eines Tors
- **WHEN** `hb scenes` ein Tor aus Zeile 3 des Spielberichts erzeugt
- **THEN** hat die Szene `key` = `tor:3`, auch wenn sich ihre `id` durch andere Szenen verschiebt

### Requirement: Entscheidungen speichern
Der Viewer SHALL mit Taste B die Szene am Abspielkopf bestätigen und mit Taste X verwerfen.
Ein erneuter Druck derselben Taste SHALL die Entscheidung zurücknehmen. Jede Änderung SHALL
sofort in `scene_edits.json` und `scenes.json` geschrieben werden. Eine bestätigte Szene SHALL
`review` = `bestaetigt` und `needs_review` = false haben. Eine verworfene SHALL `review` =
`verworfen` haben und in Liste und Zeitleiste blass erscheinen.

#### Scenario: Prüfszene bestätigen
- **WHEN** der Abspielkopf in einer Szene mit `needs_review` steht und der Nutzer B drückt
- **THEN** zeigt die Liste „bestätigt“, und `scene_edits.json` enthält `{"key": …, "status": "bestaetigt"}`

#### Scenario: Entscheidung zurücknehmen
- **WHEN** der Nutzer bei einer verworfenen Szene erneut X drückt
- **THEN** ist die Szene wieder offen, und ihr Eintrag in `scene_edits.json` ist entfernt

#### Scenario: Keine Szene am Abspielkopf
- **WHEN** der Nutzer B drückt und der Abspielkopf in keiner Szene steht
- **THEN** ändert sich nichts, und der Viewer zeigt einen kurzen Hinweis

### Requirement: Prüfen-Navigation
Der Viewer SHALL mit Taste N zur nächsten Szene springen, die `needs_review` hat und noch
nicht entschieden ist, nach dem Ende wieder von vorn. Ein Chip „Prüfen n“ SHALL die Liste auf
diese Szenen beschränken. n ist die Zahl der offenen Prüfszenen.

#### Scenario: Nächste offene Prüfszene
- **WHEN** zwei Szenen zu prüfen sind, die erste schon bestätigt ist und der Nutzer N drückt
- **THEN** springt das Video zum Beginn der zweiten

### Requirement: Entscheidungen überstehen einen neuen Lauf
`hb scenes` SHALL `scene_edits.json` nach dem Aufbau anwenden. Entscheidungen ohne passende
Szene SHALL der Befehl mit ihrem Schlüssel melden und in der Datei behalten.

#### Scenario: Neu berechnen
- **WHEN** eine Szene verworfen wurde und der Nutzer `hb scenes` erneut ausführt
- **THEN** steht die Szene in `scenes.json` wieder mit `review` = `verworfen`

### Requirement: Export ohne verworfene Szenen
`hb clips` SHALL Szenen mit `review` = `verworfen` nie exportieren. `--sicher` SHALL bestätigte
Szenen einschließen.

#### Scenario: Verworfenes Tor
- **WHEN** eines von vier Toren verworfen ist und der Nutzer `hb clips --kind tor` ausführt
- **THEN** enthält der Zusammenschnitt drei Kapitel
