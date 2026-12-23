# Spec Delta

## ADDED Requirements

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
