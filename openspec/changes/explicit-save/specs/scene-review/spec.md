## MODIFIED Requirements

### Requirement: Entscheidungen speichern
Der Viewer SHALL mit Taste B die Szene am Abspielkopf bestätigen und mit Taste X verwerfen.
Ein erneuter Druck derselben Taste SHALL die Entscheidung zurücknehmen. Änderungen SHALL erst
beim ausdrücklichen Speichern in `scene_edits.json` und `scenes.json` geschrieben werden. Eine
bestätigte Szene SHALL `review` = `bestaetigt` und `needs_review` = false haben. Eine verworfene
SHALL `review` = `verworfen` haben und in Liste und Zeitleiste blass erscheinen.

#### Scenario: Prüfszene bestätigen
- **WHEN** der Abspielkopf in einer Szene mit `needs_review` steht, der Nutzer B drückt und dann speichert
- **THEN** zeigt die Liste „bestätigt“, und `scene_edits.json` enthält `{"key": …, "status": "bestaetigt"}`

#### Scenario: Entscheidung zurücknehmen
- **WHEN** der Nutzer bei einer verworfenen Szene erneut X drückt und speichert
- **THEN** ist die Szene wieder offen, und ihr Eintrag in `scene_edits.json` ist entfernt

#### Scenario: Keine Szene am Abspielkopf
- **WHEN** der Nutzer B drückt und der Abspielkopf in keiner Szene steht
- **THEN** ändert sich nichts, und der Viewer zeigt einen kurzen Hinweis

## ADDED Requirements

### Requirement: Änderungen ausdrücklich speichern oder verwerfen
Alle Änderungen im Viewer (Prüf-Entscheidungen, Tags und Zeiten, verschobene Tore, Ergebnis,
Ecke, Wurfposition, Rückennummern von Hand, Playlists) SHALL im Speicher bleiben, bis der Nutzer
„Speichern“ oder ⌘S / Strg+S wählt. Solange etwas ungespeichert ist, SHALL die Kopfzeile das
zeigen und „Speichern“ und „Verwerfen“ anbieten. „Verwerfen“ SHALL den gespeicherten Stand neu
laden.

#### Scenario: Ungespeichert anzeigen
- **WHEN** der Nutzer eine Szene verschiebt
- **THEN** ändert sich keine Datei, und die Kopfzeile zeigt „Ungespeichert“ mit „Speichern“ und „Verwerfen“

#### Scenario: Speichern
- **WHEN** der Nutzer danach ⌘S drückt
- **THEN** stehen die Änderungen in `scene_edits.json` und `scenes.json`, und der Hinweis verschwindet

#### Scenario: Verwerfen
- **WHEN** der Nutzer stattdessen „Verwerfen“ wählt
- **THEN** zeigt die Liste wieder den gespeicherten Stand

### Requirement: Rückfrage vor dem Verlassen
Schließt der Nutzer das Fenster oder geht zur Spieleliste zurück, während etwas ungespeichert
ist, SHALL der Viewer fragen: Speichern, Verwerfen oder Abbrechen. Schritte, die die Dateien
lesen (Playlist als Video exportieren), SHALL vorher anbieten, zu speichern und fortzufahren,
oder abzubrechen.

#### Scenario: Fenster schließen
- **WHEN** der Nutzer mit ungespeicherten Änderungen das Fenster schließt
- **THEN** bleibt das Fenster offen und fragt, und erst „Speichern“ oder „Verwerfen“ schließt es

#### Scenario: Export braucht den gespeicherten Stand
- **WHEN** der Nutzer mit ungespeicherten Änderungen eine Playlist exportiert
- **THEN** fragt der Viewer, ob er speichern und fortfahren soll, und exportiert erst danach
