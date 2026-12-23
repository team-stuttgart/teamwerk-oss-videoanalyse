# Spec Delta

## MODIFIED Requirements

### Requirement: Panorama aus Schlüsselbildern
Das System SHALL aus dem Video automatisch Schlüsselbilder auswählen, die zusammen den gesamten Schwenkbereich der Kamera abdecken. Unscharfe oder stark verdeckte Frames SHALL dabei ausgeschlossen werden. Für alle Schlüsselbilder SHALL das System die relative Drehung zueinander bestimmen und daraus ein Panoramabild der Halle zur Sichtkontrolle erzeugen. Gelingt die Verfolgung der Kamera in weniger als 90 % der Schritte, SHALL das System einen zweiten Durchgang mit der im ersten geschätzten Brennweite und Linsenverzeichnung ausführen und den besser verfolgten Durchgang behalten. Startwerte für Brennweite und Verzeichnung SHALL der Nutzer aus einem früheren Lauf vorgeben können.

#### Scenario: Ganze Halle abgedeckt
- **WHEN** die Kamera im verarbeiteten Zeitbereich beide Tore mindestens einmal zeigt
- **THEN** enthält das Panoramabild beide Tore und das gesamte dazwischenliegende Feld ohne sichtbare Lücken

#### Scenario: Unzureichender Schwenkbereich
- **WHEN** die Kamera im Zeitbereich nur einen Teil der Halle zeigt
- **THEN** erzeugt das System das Panorama für den abgedeckten Teil und weist in der Ausgabe darauf hin, welcher Schwenkbereich abgedeckt ist

#### Scenario: Stark verzeichnende Linse
- **WHEN** die Linse stark verzeichnet und die Verfolgung im ersten Durchgang in weniger als 90 % der Schritte gelingt
- **THEN** führt das System einen zweiten Durchgang mit der geschätzten Verzeichnung aus, meldet das in der Ausgabe und behält den Durchgang mit dem höheren Anteil

#### Scenario: Startwerte vorgeben
- **WHEN** der Nutzer eine `keyframes.json` oder `calibration.json` desselben Bildformats als Startwerte angibt
- **THEN** verwendet das System deren Brennweite und Verzeichnung von Anfang an und führt keinen automatischen zweiten Durchgang aus
