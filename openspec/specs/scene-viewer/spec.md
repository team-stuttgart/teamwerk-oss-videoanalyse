# scene-viewer Specification

## Purpose
Ein Desktop-Viewer zeigt das Video eines Runs mit Zeitleiste und Szenenliste aus
`scenes.json`, damit Trainer ohne Handarbeit zu jeder Szene springen und das Spiel ansehen können.

## Requirements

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

### Requirement: Abspielen und Springen
Die App SHALL das Video in Originalgeschwindigkeit abspielen und anhalten können. Zeitangaben
SHALL sich wie in allen Run-Dateien auf die Präsentationszeit des Originals beziehen. Nach
einem Sprung SHALL innerhalb einer Sekunde das Bild der Zielzeit erscheinen. Angezeigt werden
SHALL die Videozeit und, falls die aktuelle Zeit in einer Szene liegt, deren Spielzeit und Titel.

#### Scenario: Sprung zu einer Szene
- **WHEN** der Nutzer in der Szenenliste „Tor Heim #8 · 2:1“ anklickt
- **THEN** springt das Video auf den Beginn der Szene (179,2 s), die Szene ist in Liste und Zeitleiste markiert, und das Video zeigt dasselbe Bild wie das Original bei dieser Zeit

#### Scenario: Abspielen und Anhalten
- **WHEN** der Nutzer die Leertaste drückt, 3 s wartet und sie erneut drückt
- **THEN** ist die Videozeit um etwa 3 s weiter, und das Bild bleibt stehen

### Requirement: Zeitleiste
Die Zeitleiste SHALL die ganze Videolänge zeigen, jede Szene als Marke in der Farbe ihrer Art,
zu prüfende Szenen hervorgehoben, und den Abspielkopf. Klicken oder Ziehen SHALL an die
entsprechende Zeit springen.

#### Scenario: Klick in die Zeitleiste
- **WHEN** der Nutzer in der Mitte der Zeitleiste klickt
- **THEN** springt das Video zur Hälfte der Videolänge

### Requirement: Szenenliste mit Filter
Die Szenenliste SHALL alle Szenen zeitlich sortiert mit Spielzeit, Titel und Sicherheit
zeigen. Filter-Chips je Szenenart (mit Anzahl) SHALL die Liste und die Sprungtasten
einschränken. Die Szene, in der der Abspielkopf steht, SHALL markiert sein.

#### Scenario: Filter auf Strafen
- **WHEN** der Nutzer nur den Chip „Strafen“ aktiviert
- **THEN** zeigt die Liste nur Strafen, und J/K springen nur zwischen Strafen

### Requirement: Tastatur
Die App SHALL folgende Tasten bieten: Leertaste (abspielen/anhalten), J und K (vorige/nächste
Szene der gefilterten Liste), Pfeil links/rechts (5 s zurück/vor).

#### Scenario: Nächste Szene
- **WHEN** der Abspielkopf bei 100 s steht und der Nutzer K drückt
- **THEN** springt das Video zur ersten Szene mit Beginn nach 100 s

### Requirement: Bildschirmfoto für Prüfung
Mit `--screenshot <png>` SHALL die App nach dem Laden des ersten Bilds (bei `--at <s>` nach dem
Sprung zu dieser Zeit) ein Bildschirmfoto des Fensters als PNG speichern und sich beenden.

#### Scenario: Foto bei einer Szene
- **WHEN** der Nutzer `spielwerk RUN --at 182.65 --screenshot out.png` startet
- **THEN** entsteht `out.png` mit dem Videobild bei 182,65 s, markierter Szene und Zeitleiste
