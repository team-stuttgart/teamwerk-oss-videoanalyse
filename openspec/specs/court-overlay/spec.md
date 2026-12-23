# court-overlay Specification

## Purpose
Macht die Qualität der Feldkalibrierung sichtbar, indem die erwarteten Handball-Feldlinien und Tore über das Originalvideo gezeichnet werden. So sind Fehler auf einen Blick erkennbar.

## Requirements

### Requirement: Overlay-Video rendern
Das System SHALL für einen Zeitbereich eines kalibrierten Videos ein Prüfvideo erzeugen, in dem über jeden Frame die Handball-Feldlinien gezeichnet sind: Seitenlinien, Torlinien, Mittellinie, 6m-Torraumlinie, gestrichelte 9m-Freiwurflinie, 7m-Linien, 4m-Torwartgrenzlinien, Auswechsellinien sowie die Torrahmen (3 x 2 m) als dreidimensionale Umrisse. Das Prüfvideo SHALL dieselbe Auflösung und Bildrate wie das Original haben.

#### Scenario: Linien bleiben am Boden
- **WHEN** die Kamera in einem korrekt kalibrierten Abschnitt schwenkt
- **THEN** liegen die gezeichneten Linien auch während des Schwenks deckungsgleich auf den Handball-Linien des Hallenbodens, und die Torumrisse decken sich mit den echten Toren

#### Scenario: Gebogene Linien bei Verzeichnung
- **WHEN** eine gerade Feldlinie nahe am Bildrand verläuft, wo die Linse verzeichnet
- **THEN** wird sie im Prüfvideo genauso gekrümmt gezeichnet, wie sie im Originalbild erscheint

### Requirement: Status sichtbar machen
Das Prüfvideo SHALL für jeden Frame Frame-Nummer, Zeitstempel und Status der Ausrichtung (`ok`, `interpoliert`, `fehlgeschlagen`) einblenden, und die Linienfarbe SHALL den Status erkennen lassen. Bei Status `fehlgeschlagen` SHALL keine Feldlinie gezeichnet werden.

#### Scenario: Interpolierter Frame
- **WHEN** ein Frame den Status `interpoliert` hat
- **THEN** sind seine Linien in einer anderen Farbe gezeichnet als bei `ok`, und der Status steht als Text im Bild

#### Scenario: Fehlgeschlagener Frame
- **WHEN** ein Frame den Status `fehlgeschlagen` hat
- **THEN** zeigt das Prüfvideo das Originalbild ohne Feldlinien und mit dem eingeblendeten Status

### Requirement: Einzelbilder exportieren
Das System SHALL für einzelne, vom Nutzer angegebene Frame-Nummern oder Zeitstempel das Overlay als Bilddatei exportieren können, ohne ein ganzes Video zu rendern.

#### Scenario: Stichprobe prüfen
- **WHEN** der Nutzer drei Zeitstempel angibt
- **THEN** erzeugt das System drei Bilddateien mit Overlay, deren Dateinamen Frame-Nummer bzw. Zeitstempel enthalten
