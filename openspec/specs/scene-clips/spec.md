# scene-clips Specification

## Purpose
Macht aus der Szenenliste eines Runs ohne Handarbeit ansehbare Videos: einen Zusammenschnitt
oder Einzelclips der ausgewählten Szenen, mit Einblendung, Kapiteln und Untertiteln.

## Requirements

### Requirement: Szenen auswählen
Das System SHALL mit `hb clips --run <dir>` die Szenen aus `scenes.json` des Runs exportieren.
Ohne Filter SHALL es alle Szenen exportieren. Filter nach Szenenart, Mannschaft und Rückennummer
SHALL kombinierbar sein (UND). Mehrere Werte eines Filters SHALL als ODER gelten. Mit `--sicher`
SHALL das System Szenen mit `needs_review` auslassen. Die Szenen SHALL in zeitlicher Reihenfolge
exportiert werden.

#### Scenario: Alle Tore der Heimmannschaft
- **WHEN** der Nutzer `hb clips --run DIR --kind tor --side heim` aufruft
- **THEN** enthält der Zusammenschnitt genau die Tor-Szenen der Heimmannschaft in zeitlicher Reihenfolge

#### Scenario: Spieler-Clip
- **WHEN** der Nutzer `--number 8` angibt
- **THEN** enthält der Export nur Szenen, in denen ein Beteiligter die Rückennummer 8 trägt

#### Scenario: Leere Auswahl
- **WHEN** kein Szene den Filtern entspricht
- **THEN** bricht der Befehl mit einer Meldung ab, die die Filter nennt, und schreibt keine Datei

#### Scenario: Video verschoben
- **WHEN** das Originalvideo nicht mehr unter dem Pfad aus `run.json` liegt
- **THEN** bricht der Befehl mit einer Meldung ab, die den Pfad nennt und auf `--video` verweist; mit `--video <pfad>` exportiert er aus dieser Datei

#### Scenario: Szenenliste fehlt
- **WHEN** im Run keine `scenes.json` liegt
- **THEN** bricht der Befehl ab und verweist auf `hb scenes`

### Requirement: Zusammenschnitt mit Kapiteln und Untertiteln
Das System SHALL je ausgewählter Szene den Bereich `start_s − Vorlauf` bis `end_s + Nachlauf`
aus dem Originalvideo schneiden, begrenzt auf die Videolänge. Zeitstempel SHALL die
Präsentationszeit des Originals sein, wie in allen Dateien des Runs. Überlappen sich die
Bereiche zweier aufeinanderfolgender Szenen, SHALL jede Szene trotzdem vollständig erscheinen.
Das Ergebnis SHALL ein MP4 (H.264, mit Ton, wenn das Original Ton hat) sein, das je Szene
ein Kapitel mit dem Szenentitel enthält. Daneben SHALL eine WebVTT-Datei gleichen Namens
entstehen, deren Untertitel je Szene den Titel über die Dauer ihres Abschnitts zeigen. Mit
`--einzeln` SHALL je Szene eine eigene Datei entstehen, deren Name Nummer, Spielzeit und
Art der Szene enthält.

#### Scenario: Vier Tore als ein Video
- **WHEN** der Nutzer für den Testlauf mit vier Tor-Szenen von je 11 s mit Vorlauf und Nachlauf 0 exportiert
- **THEN** ist das MP4 etwa 44 s lang, hat vier Kapitel mit den Titeln der Szenen und die WebVTT-Datei vier Untertitel mit passenden Zeiten

#### Scenario: Einzelclips
- **WHEN** der Nutzer `--einzeln` angibt
- **THEN** entsteht je Szene eine MP4-Datei, z. B. `03_02-55_tor.mp4`

### Requirement: Einblendung im Bild
Jeder Abschnitt SHALL eine eingebrannte Einblendung zeigen: den Titel der Szene in Versalien
und die Spielzeit, im Stil des Entwurfs (dunkle Fläche, Akzentfarbe, Barlow Condensed kursiv).
Die Einblendung SHALL ohne ffmpeg-Textfilter auskommen, damit sie mit jeder ffmpeg-Installation
funktioniert. Mit `--ohne-text` SHALL keine Einblendung gezeichnet werden.

#### Scenario: Titel im Bild
- **WHEN** eine Szene „Tor Heim #8 · 2:1“ bei Spielzeit 02:55 exportiert wird
- **THEN** zeigt jedes Bild ihres Abschnitts unten links den Titel und die Spielzeit, das übrige Bild bleibt unverändert

### Requirement: Kodierung ohne GPL-Encoder, wenn möglich
Das System SHALL den Hardware-Encoder `h264_videotoolbox` verwenden, wenn ffmpeg ihn anbietet,
und sonst `libx264`. Fehlt ffmpeg, SHALL der Befehl mit einer verständlichen Meldung abbrechen.

#### Scenario: Ohne ffmpeg
- **WHEN** ffmpeg nicht im Pfad liegt
- **THEN** meldet der Befehl, dass ffmpeg für den Export benötigt wird
