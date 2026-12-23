# game-library Specification

## Purpose
SpielWERK verwaltet mehrere Spiele: nach der Anmeldung an TeamWERK Spiele mit Bericht, Kader
und Video laden oder ein Spiel lokal anlegen, die Analyse starten und fortsetzen und Spiele
später wieder öffnen. Alles wird lokal im Run gespeichert; TeamWERK wird nur gelesen.

## Requirements

### Requirement: Anmeldung an TeamWERK
Der Viewer SHALL eine Anmeldung mit Server, E-Mail und Passwort anbieten, bevor er Spiele aus
TeamWERK zeigt. Die Anmeldung SHALL über `hb teamwerk serve` gegen `POST /api/auth/login` laufen
und bei abgelaufenem Access-Token einmal `POST /api/auth/refresh` versuchen. Server und E-Mail
SHALL gemerkt werden, das Passwort und die Tokens SHALL NOT auf die Platte geschrieben werden.
Ohne Anmeldung SHALL die Liste nur lokale Spiele zeigen. Nur `https`-Server SHALL erlaubt sein,
außer Loopback-Adressen.

#### Scenario: Erfolgreiche Anmeldung
- **WHEN** der Nutzer gültige Zugangsdaten eingibt
- **THEN** zeigt die Spieleliste zusätzlich die Spiele der aktiven Saison aus TeamWERK, und die Einstellungsdatei enthält Server und E-Mail, aber kein Passwort und kein Token

#### Scenario: Falsches Passwort
- **WHEN** der Server mit 401 antwortet
- **THEN** meldet der Viewer „E-Mail oder Passwort falsch“ und bleibt im Anmeldedialog

#### Scenario: Sitzung abgelaufen
- **WHEN** auch der Refresh mit 401 scheitert
- **THEN** fordert der Viewer zur erneuten Anmeldung auf, lokale Spiele bleiben nutzbar

### Requirement: Spieleliste
Der Viewer SHALL ohne Run-Argument mit einer Spieleliste starten: lokale Spiele (Run-
Verzeichnisse mit `run.json` im Spiele-Ordner und in hinzugefügten Ordnern) und, nach Anmeldung,
die Spiele aus TeamWERK. Je Spiel SHALL Datum, Heim, Gast, Ergebnis (falls bekannt), Herkunft
(TeamWERK/lokal) und Stand der Analyse stehen. Ein TeamWERK-Spiel, das schon geladen ist, SHALL
nur einmal erscheinen, als lokales Spiel. Ein Klick auf ein lokales Spiel SHALL es öffnen.

#### Scenario: Leonberg als lokales Spiel
- **WHEN** der Ordner `runs/` hinzugefügt ist
- **THEN** steht der Leonberg-Run mit Stand „fertig“ in der Liste und öffnet sich per Klick

### Requirement: Spiel aus TeamWERK laden
Das Laden eines TeamWERK-Spiels SHALL einen Run im Spiele-Ordner anlegen und schreiben:
`match.json` mit Teams, Datum, Halbzeitlänge, Herkunft und Aufstellung (Nummer, Name und Zähler
je Spieler aus dem Spielbericht) sowie `roster`; `events.csv` aus dem Spielverlauf des Berichts.
Gibt es keinen Bericht, SHALL die Aufstellung aus dem Kader der eigenen Mannschaft kommen und
`events.csv` leer sein (nur Kopfzeile). Das Video SHALL wahlweise aus TeamWERK heruntergeladen
(mit Fortschritt; TeamWERK setzt die Datei beim Senden zusammen, ein abgebrochener Download
beginnt neu und hinterlässt keine Teildatei) oder als lokale Datei gewählt werden.

#### Scenario: Spiel mit Bericht
- **WHEN** der Nutzer ein Spiel lädt, zu dem TeamWERK einen Bericht mit 26 Spielern und 18 Ereignissen hat
- **THEN** enthält `match.json` 26 Einträge in `lineup`, `events.csv` 18 Zeilen, und `events.LoadMatch` liest beides ohne Fehler

#### Scenario: Trainingsspiel ohne Bericht
- **WHEN** TeamWERK für das Spiel 404 auf `bwhv-report` antwortet
- **THEN** kommt die Aufstellung aus dem Kader, `events.csv` hat keine Ereignisse, und der Viewer weist darauf hin, dass der Spielverlauf fehlt

### Requirement: Spiel lokal anlegen
Der Viewer SHALL ein Spiel ohne TeamWERK anlegen können: Heim, Gast, Datum, Halbzeitlänge,
Videodatei; die Aufstellung optional aus dem Kader einer TeamWERK-Mannschaft (wenn angemeldet).
Der Run SHALL im Spiele-Ordner entstehen; in TeamWERK SHALL nichts geschrieben werden.

#### Scenario: Trainingsspiel anlegen
- **WHEN** der Nutzer „Neues Spiel“ mit Heim, Gast, Datum und Video bestätigt
- **THEN** gibt es einen neuen Run mit `run.json` und `match.json`, und er steht in der Liste mit Stand „Kalibrierung offen“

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

### Requirement: Anpassungen bleiben erhalten
Jede Anpassung im Viewer SHALL sofort im Run des Spiels gespeichert werden und beim nächsten
Öffnen des Spiels wieder da sein. Ein erneutes Laden aus TeamWERK SHALL vorhandene Anpassungen
(`scene_edits.json`, `number_edits.json` und spätere Korrekturdateien) nicht überschreiben.

#### Scenario: Spiel erneut öffnen
- **WHEN** der Nutzer in einem Spiel einen Ballverlust als Fehlwurf markiert, ein anderes Spiel öffnet und zurückkehrt
- **THEN** ist der Fehlwurf noch markiert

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

### Requirement: Name TeamWERK-VideoAnalyse
Die App SHALL TeamWERK-VideoAnalyse heißen: in Fenstertitel, Kopfzeile, Texten, App-Bündel, Programm und Download-Dateien (`teamwerk-videoanalyse-<version>-<plattform>.zip`). Der Standard-Spieleordner SHALL `~/TeamWERK/spiele` sein, die Einstellungen SHALL im Ordner `TeamWERK-VideoAnalyse` des Systems liegen.

#### Scenario: Neue Installation
- **WHEN** jemand die App zum ersten Mal auf einem Rechner ohne frühere Installation startet
- **THEN** zeigt das Fenster den Titel „TeamWERK-VideoAnalyse“, und neue Spiele landen in `~/TeamWERK/spiele`

### Requirement: Umzug einer früheren Installation
Beim ersten Start nach dem Update SHALL die App eine Installation unter dem alten Namen übernehmen: Einstellungen und Laufzeiten in den neuen Einstellungsordner, `~/SpielWERK` nach `~/TeamWERK` (nur wenn es `~/TeamWERK` noch nicht gibt), absolute Pfade in `run.json`, `parts.ffconcat` und in den Einstellungen auf den neuen Ort. Kein Schritt SHALL dadurch als veraltet gelten.

#### Scenario: Update mit vorhandenen Spielen
- **WHEN** unter `~/SpielWERK/spiele` analysierte Spiele liegen und die App nach dem Update startet
- **THEN** liegen sie unter `~/TeamWERK/spiele`, öffnen sich mit Video, und jeder vorher fertige Schritt ist weiter fertig

#### Scenario: Zielordner gibt es schon
- **WHEN** es `~/SpielWERK` und `~/TeamWERK` schon gibt
- **THEN** verschiebt die App nichts, und `~/SpielWERK/spiele` bleibt als zusätzlicher Ordner in der Liste

#### Scenario: Gespeicherte Anmeldung
- **WHEN** vor dem Update „Angemeldet bleiben“ aktiv war
- **THEN** meldet sich die App nach dem Update ohne Passwort an, und der Schlüsselbund-Eintrag liegt unter dem Dienst „TeamWERK-VideoAnalyse“
