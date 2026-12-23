# analysis-performance Specification

## Purpose
Hält die Analyse eines Spiels auf jedem vorhandenen lokalen Rechner in vertretbarer Zeit: das schnellste verfügbare Inferenz-Backend wird genutzt, die Arbeit an die Geschwindigkeit der Maschine angepasst und das Video nur einmal dekodiert.

## Requirements

### Requirement: Lokales Inferenz-Backend automatisch wählen
Das System SHALL neuronale Modelle ausschließlich lokal ausführen und beim Start das schnellste verfügbare Backend wählen: auf Apple Silicon die Hardwarebeschleunigung des Systems, sonst die CPU. Ist kein beschleunigtes Backend nutzbar, SHALL das System ohne Fehler auf die CPU zurückfallen. Das gewählte Backend SHALL auf der Konsole und im Run-Verzeichnis vermerkt werden. Der Nutzer SHALL ein Backend erzwingen können.

#### Scenario: Intel-Mac
- **WHEN** die Erkennung auf einem Intel-Mac startet
- **THEN** läuft sie auf der CPU, und der Run vermerkt das CPU-Backend

#### Scenario: Apple-Silicon-Mac
- **WHEN** die Erkennung auf einem Apple-Silicon-Mac startet
- **THEN** nutzt sie die Hardwarebeschleunigung, und die Ergebnisse stimmen im Rahmen der Rechengenauigkeit mit dem CPU-Backend überein

#### Scenario: Beschleunigung nicht verfügbar
- **WHEN** das beschleunigte Backend nicht geladen werden kann
- **THEN** meldet das System den Grund und rechnet auf der CPU weiter

### Requirement: Profil nach gemessener Geschwindigkeit
Das System SHALL zu Beginn der Erkennung die Zeit je Frame messen und daraus ein Profil wählen, das festlegt, wie oft Personen erkannt werden und welche Modellgröße verwendet wird. Auf langsamer Hardware SHALL das System Personen nicht in jedem Frame erkennen und die Frames dazwischen über die bekannte Kamerabewegung und Bildmerkmale überbrücken; Ballkandidaten SHALL es weiterhin in jedem Frame suchen. Die Ausgabeformate SHALL in allen Profilen gleich sein. Das Profil SHALL im Run vermerkt und vom Nutzer überschreibbar sein.

#### Scenario: Langsame Maschine
- **WHEN** die gemessene Zeit je Frame über der Grenze des schnellen Profils liegt
- **THEN** erkennt das System Personen nur in jedem n-ten Frame, liefert trotzdem für jeden Frame Positionen und vermerkt das Profil

#### Scenario: Gleiche Ausgabe
- **WHEN** derselbe Ausschnitt mit zwei Profilen verarbeitet wird
- **THEN** haben die Ergebnisdateien dieselben Spalten und lassen sich mit denselben Folgebefehlen auswerten

### Requirement: Video nur einmal dekodieren
Das System SHALL während der Erkennung die Bildausschnitte speichern, die spätere Schritte brauchen (Personen ab einer Mindestgröße für Rückennummern), und SHALL Rückennummern und Torschützen aus diesen Ausschnitten bestimmen, ohne das Video erneut zu lesen. Der Speicherbedarf der Ausschnitte SHALL begrenzt und auf der Konsole angegeben werden.

#### Scenario: Nummern ohne Video
- **WHEN** die Spielerverfolgung nach der Erkennung erneut läuft
- **THEN** liest sie Rückennummern aus den gespeicherten Ausschnitten, und das Video wird nicht geöffnet

### Requirement: Rechenzeit messen und berichten
Das System SHALL für jeden Schritt die Rechenzeit und die Zeit je Frame ausgeben und für die Erkennung eine Hochrechnung auf die Länge des Videos anzeigen. Am Testausschnitt (0–300 s) SHALL die Gesamtzeit der Kette auf dem Intel-Mac gegenüber dem Stand vor dieser Change mindestens halbiert sein.

#### Scenario: Vergleich am Testausschnitt
- **WHEN** die Kette Erkennung → Spieler → Tore am Testausschnitt auf dem Intel-Mac läuft
- **THEN** ist die gemessene Gesamtzeit höchstens halb so lang wie vorher (94 min Erkennung + 10–15 min Spieler), und die Werte stehen im Ergebnisbericht
