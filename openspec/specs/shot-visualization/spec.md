# shot-visualization Specification

## Purpose
Macht die erfassten Würfe sichtbar: als Einblendungen im Originalvideo (Spielstand, Werfer, Abwurfpunkt, Treffpunkt) und als Wurfkarte, damit sich die Analyse auf einen Blick prüfen und bewerten lässt.

## Requirements

### Requirement: Analysevideo rendern
Das System SHALL für den verarbeiteten Zeitbereich ein Video mit derselben Auflösung und Bildrate wie das Original erzeugen, in dem über jeden Frame der aktuelle Spielstand laut Spielverlauf eingeblendet ist. Maßgeblich für den Spielstand ist die Videozeit der erfassten Tore; für noch nicht erfasste Tore die Mitte ihres geschätzten Zeitfensters.

#### Scenario: Spielstand wechselt beim Tor
- **WHEN** ein Tor erfasst ist
- **THEN** wechselt der eingeblendete Spielstand in dem Frame, in dem der Ball die Torlinie überquert

### Requirement: Einblendung je Tor
Das System SHALL für jedes erfasste Tor von 2 s vor dem Abwurf bis 3 s nach dem Überqueren der Torlinie einblenden: eine Infobox mit Spielstand, Rückennummer, Name, Mannschaft, Spielzeit und Art (Tor oder 7m-Tor), eine Markierung des Abwurfpunkts auf dem Hallenboden (perspektivisch korrekt projiziert), eine Linie vom Abwurfpunkt zum Treffpunkt sowie den hervorgehobenen Torrahmen mit dem Treffpunkt. In Frames mit Status `fehlgeschlagen` SHALL nur die Infobox erscheinen.

#### Scenario: Abwurfpunkt bleibt am Boden
- **WHEN** die Kamera während der Einblendung schwenkt
- **THEN** bleibt die Markierung des Abwurfpunkts an derselben Stelle des Hallenbodens

#### Scenario: Fehlgeschlagener Frame während der Einblendung
- **WHEN** ein Frame innerhalb der Einblendung den Status `fehlgeschlagen` hat
- **THEN** zeigt er die Infobox, aber weder Markierung noch Linie noch Torrahmen

### Requirement: Feldskizze und Toransicht im Video
Das System SHALL in einer Bildecke eine Feldskizze (Draufsicht) mit den Abwurfpunkten aller bis zu diesem Frame erfassten Tore und eine Toransicht mit deren Treffpunkten einblenden. Die Farbe SHALL die Mannschaft erkennen lassen; das aktuelle Tor SHALL hervorgehoben sein.

#### Scenario: Würfe sammeln sich
- **WHEN** im Video das dritte erfasste Tor fällt
- **THEN** zeigen Feldskizze und Toransicht drei Würfe, der dritte hervorgehoben

### Requirement: Wurfkarte als Bild
Das System SHALL eine Bilddatei erzeugen, die für jede Mannschaft eine Feldansicht mit allen Abwurfpunkten und eine Toransicht mit allen Treffpunkten zeigt, beschriftet mit Rückennummern.

#### Scenario: Wurfkarte nach der Erfassung
- **WHEN** der Nutzer nach der Erfassung die Wurfkarte erzeugt
- **THEN** enthält das Bild alle erfassten Tore, getrennt nach Mannschaft, mit Rückennummern

### Requirement: Personenbezogene Daten bleiben lokal
Ausgaben mit Namen von Spielern (Analysevideo, Wurfkarte, Spielverlauf, Erfassungen) SHALL ausschließlich im Run-Verzeichnis abgelegt werden, das nicht versioniert wird. Testdaten im Repository SHALL erfundene Namen verwenden.

#### Scenario: Ausgaben im Run-Verzeichnis
- **WHEN** das Analysevideo und die Wurfkarte erzeugt werden
- **THEN** liegen beide im Run-Verzeichnis und erscheinen nicht als neue Dateien in der Versionsverwaltung
