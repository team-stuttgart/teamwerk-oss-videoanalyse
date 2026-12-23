# Spec Delta

## MODIFIED Requirements

### Requirement: Run öffnen
Die App SHALL mit `spielwerk <run-dir>` den Run laden: `run.json` (Video, Bildrate, Zeitbereich)
und `scenes.json`. Ohne Run-Argument SHALL sie mit der Spieleliste starten (Capability
`game-library`); „Spiele“ in der Kopfzeile SHALL dorthin zurückführen. Mit `--video <pfad>` SHALL
sie ein anderes Originalvideo verwenden. Fehlt `run.json` oder das Video, SHALL sie mit einer
verständlichen Meldung abbrechen bzw. in der Spieleliste den Stand „Video fehlt“ zeigen. Fehlt
`scenes.json`, SHALL sie das Video ohne Szenen zeigen und auf die Analyse hinweisen.

#### Scenario: Testlauf öffnen
- **WHEN** der Nutzer `spielwerk runs/leonberg-2026-09-20-h1 --video <pfad>` startet
- **THEN** zeigt das Fenster das erste Bild des Videos, die Zeitleiste mit vier Tor-Marken und die Szenenliste mit vier Toren

#### Scenario: Ohne Szenenliste
- **WHEN** im Run keine `scenes.json` liegt
- **THEN** startet die App mit Video und Zeitleiste, und die Szenenliste zeigt einen Hinweis auf die Analyse

#### Scenario: Start ohne Run
- **WHEN** der Nutzer `spielwerk` ohne Argument startet
- **THEN** zeigt das Fenster die Spieleliste mit Anmeldung an TeamWERK
