## MODIFIED Requirements

### Requirement: Analyse starten und fortsetzen
Der Stand eines Spiels SHALL sich aus den Dateien im Run und dem gemerkten Stand der Eingaben
jedes Schritts ergeben. Ein Schritt SHALL erledigt, veraltet, offen oder übersprungen sein.
„Analysieren“ SHALL die offenen und veralteten Schritte in Abhängigkeitsreihenfolge als
`hb`-Prozesse ausführen und Schritt, Fortschritt und letzte Meldungen zeigen. Das Klicken der
Feldpunkte SHALL den Vermessungs-Bildschirm des Viewers öffnen und auf dessen Ende warten. Farbgruppen
(`teams.json`) SHALL als „Eingabe nötig“ angehalten werden, mit Knöpfen zum Öffnen der Dateien
und zum Weitermachen. Fehlt die Anzeigetafel (`scoreboard.json`) oder der Spielverlauf, SHALL die
Analyse die davon abhängigen Schritte (Tafel, Tore, Szenen) mit Grund überspringen. Der Nutzer
SHALL die Analyse nach dem laufenden Schritt anhalten können. Abbrechen
SHALL den laufenden Prozess beenden; ein neuer Start SHALL beim ersten offenen oder veralteten
Schritt fortsetzen. Es SHALL höchstens eine Analyse gleichzeitig laufen.

#### Scenario: Farbgruppen zuordnen
- **WHEN** `hb players` beim ersten Lauf `teams.json` ohne Rollen angelegt hat
- **THEN** zeigt die Analyse „Eingabe nötig: Farbgruppen zuordnen“ mit „Dateien öffnen“ und „Weiter“

#### Scenario: Nach einem Schritt anhalten
- **WHEN** der Nutzer während eines Schritts „Nach diesem Schritt anhalten“ wählt
- **THEN** wird der Schritt fertig gerechnet, die Analyse hält danach an, und „Fortsetzen“ oder ein späteres „Analysieren“ beginnt beim nächsten offenen oder veralteten Schritt

#### Scenario: Fortsetzen nach Abbruch
- **WHEN** der Nutzer die Analyse während `detect` abbricht und später erneut startet
- **THEN** beginnt sie wieder bei `detect`, und `detect` setzt an seinem Fortschritt fort

## ADDED Requirements

### Requirement: Veraltete Schritte
Jeder über SpielWERK oder `hb step` ausgeführte Schritt SHALL sich den Stand seiner Eingaben
merken (Ergebnisse der Schritte, von denen er abhängt, und seine Handeingaben). Weicht der
aktuelle Stand davon ab, SHALL der Schritt als veraltet gelten, und jeder Schritt, der darauf
aufbaut, ebenfalls. Ein Schritt ohne gemerkten Stand (Runs von vor dieser Änderung) SHALL als
aktuell gelten, solange seine Ausgabe vorhanden ist. Korrekturen von Szenen im Viewer
(`scene_edits.json`) SHALL die Szenen NOT veralten lassen, da der Viewer sie selbst einträgt.

#### Scenario: Nummernkorrektur macht Spieler veraltet
- **WHEN** der Nutzer nach einer Analyse im Viewer eine Rückennummer von Hand setzt
- **THEN** zeigt die Spieleliste „Spieler und Nummern“ und alle darauf aufbauenden Schritte als veraltet, und „Analysieren“ rechnet sie neu

#### Scenario: Alter Run
- **WHEN** der Leonberg-Run ohne gemerkten Stand angezeigt wird
- **THEN** sind alle Schritte erledigt und keiner veraltet

### Requirement: Schritt verwerfen
Der Nutzer SHALL einen Schritt eines Spiels verwerfen können, im Viewer und mit
`hb reset --run DIR <schritt>`. Verworfen SHALL der Schritt mit allen Schritten werden, die
darauf aufbauen. Vor dem Bestätigen SHALL der Viewer die betroffenen Schritte und Dateien
nennen. Die Dateien SHALL nach `verworfen/<JJJJ-MM-TT-hhmmss>/` im Run verschoben werden; auf
ausdrücklichen Wunsch SHALL sie gelöscht werden. Handeingaben (Feldpunkte `annotations.json`,
Farbgruppen `teams.json`, Ecken der Anzeigetafel `scoreboard.json`, `number_edits.json`,
`scene_edits.json`, Spielbericht und Aufstellung) SHALL nur verworfen werden, wenn der Nutzer das
ausdrücklich wählt. Verwerfen SHALL NOT möglich sein, während eine Analyse dieses Spiels läuft
oder das Spiel geöffnet ist.

#### Scenario: Kalibrierung neu
- **WHEN** der Nutzer „Kamera berechnen“ verwirft
- **THEN** liegen `calibration.json`, `poses.csv`, die Erkennung und alle Ergebnisse danach in `verworfen/…`, `annotations.json` bleibt, und „Analysieren“ rechnet ab „Kamera berechnen“ neu

#### Scenario: Schlüsselbilder neu, Feldpunkte behalten
- **WHEN** der Nutzer „Schlüsselbilder“ verwirft, ohne die Feldpunkte mit zu verwerfen
- **THEN** bleibt `annotations.json`, der Schritt „Feldpunkte klicken“ ist veraltet, und die Analyse öffnet nach den neuen Schlüsselbildern das Fenster zum Prüfen der Feldpunkte

#### Scenario: Endgültig löschen
- **WHEN** der Nutzer beim Verwerfen „endgültig löschen“ wählt
- **THEN** entsteht kein Ordner unter `verworfen/`, und die Dateien sind entfernt
