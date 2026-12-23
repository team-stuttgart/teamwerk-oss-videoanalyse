# court-calibration Specification

## Purpose
Rechnet Bildpunkte eines Handballvideos von einer schwenkenden Stativkamera (ohne Zoom) in Feldkoordinaten in Metern um und umgekehrt, als geometrisches Fundament für Wurfpositionen und alle späteren Analysen.

## Requirements

### Requirement: Feldkoordinatensystem
Das System SHALL alle Feldpositionen in einem festen Koordinatensystem in Metern angeben: Ursprung im Mittelpunkt des 40 x 20 m Spielfelds, x-Achse entlang der Seitenlinien (von -20 bis +20), y-Achse entlang der Mittellinie mit positiver Richtung weg von der Kamera (von -10 bis +10), z-Achse nach oben (Hallenboden z = 0). Linke und rechte Seite beziehen sich auf die Sicht der Kamera.

#### Scenario: Mittelpunkt und Ecken
- **WHEN** die Position des Anwurfpunkts oder einer Spielfeldecke abgefragt wird
- **THEN** liefert das System (0, 0) für den Mittelpunkt und (±20, ±10) für die Ecken

#### Scenario: Torpfosten
- **WHEN** die Fußpunkte der Torpfosten des linken Tors abgefragt werden
- **THEN** liefert das System (-20, -1.5, 0) und (-20, +1.5, 0)

### Requirement: Videoeingabe mit Zeitbereich
Das System SHALL eine Videodatei als Eingabe akzeptieren und optional auf einen Zeitbereich (Start und Ende in Sekunden) beschränken. Alle Ausgaben SHALL sich auf die Frame-Nummern und Zeitstempel des Originalvideos beziehen, nicht auf den Ausschnitt.

#### Scenario: Ausschnitt verarbeiten
- **WHEN** der Nutzer ein Video mit Start 60 s und Ende 600 s angibt
- **THEN** verarbeitet das System nur Frames in diesem Bereich, und die Frame-Nummern in den Ausgaben entsprechen denen des Originalvideos

#### Scenario: Unlesbare Datei
- **WHEN** die angegebene Datei fehlt oder nicht als Video lesbar ist
- **THEN** bricht das System mit einer verständlichen Fehlermeldung ab, die den Pfad nennt, und erzeugt keine Ausgabedateien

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

### Requirement: Manuelle Zuordnung von Feldpunkten
Das System SHALL dem Nutzer die Schlüsselbilder anzeigen und ihn bekannte Feldpunkte aus einem festen Katalog (z. B. Spielfeldecken, Enden der Mittellinie, Torpfosten unten und oben, Schnittpunkte der 6m-Linie mit der Torlinie, 7m-Marken) per Mausklick zuordnen lassen. Derselbe Feldpunkt SHALL in mehreren Schlüsselbildern zugeordnet werden können. Zuordnungen SHALL gespeichert werden und bei einem erneuten Aufruf zum Bearbeiten wieder geladen werden.

#### Scenario: Punkt zuordnen
- **WHEN** der Nutzer im Katalog „linker Torpfosten links unten“ wählt und in einem Schlüsselbild auf dessen Position klickt
- **THEN** speichert das System die Zuordnung aus Feldpunkt, Schlüsselbild und Pixelposition

#### Scenario: Weiterarbeiten nach Unterbrechung
- **WHEN** der Nutzer die Zuordnung beendet und später erneut startet
- **THEN** sind alle bisherigen Zuordnungen sichtbar und können verschoben oder gelöscht werden

### Requirement: Kameramodell schätzen
Das System SHALL aus den Schlüsselbildern und den zugeordneten Feldpunkten ein Kameramodell schätzen: Brennweite, Linsenverzeichnung, Kameraposition im Feldkoordinatensystem und die Ausrichtung jedes Schlüsselbilds. Es SHALL für jeden zugeordneten Punkt den Restfehler in Pixeln ausgeben und Zuordnungen mit auffällig großem Fehler kennzeichnen.

#### Scenario: Ausreichende Zuordnungen
- **WHEN** mindestens 8 Feldpunkte zugeordnet sind, die beide Spielfeldhälften abdecken
- **THEN** schätzt das System das Kameramodell und gibt den mittleren Restfehler sowie den Fehler je Punkt aus

#### Scenario: Zu wenige Zuordnungen
- **WHEN** weniger als 8 Feldpunkte zugeordnet sind oder alle in einer Spielfeldhälfte liegen
- **THEN** verweigert das System die Schätzung und nennt, wie viele Punkte bzw. welche Spielfeldhälfte fehlen

#### Scenario: Fehlklick erkennen
- **WHEN** ein Feldpunkt versehentlich an einer falschen Stelle zugeordnet wurde
- **THEN** kennzeichnet das System diese Zuordnung mit ihrem Restfehler als auffällig, sodass der Nutzer sie korrigieren kann

### Requirement: Ausrichtung pro Frame
Das System SHALL für jeden Frame im verarbeiteten Zeitbereich die Kameraausrichtung bestimmen und mit einem Status versehen: `ok` (gemessen), `interpoliert` (aus Nachbarframes geschätzt, z. B. wegen Bewegungsunschärfe oder Verdeckung) oder `fehlgeschlagen` (keine verlässliche Schätzung möglich). Personen und andere bewegte Objekte im Bild sowie nahe Objekte wie das Tribünengeländer SHALL die Ausrichtung nicht verfälschen.

#### Scenario: Ruhige Spielphase
- **WHEN** ein Frame scharf ist und ausreichend Hallenhintergrund zeigt
- **THEN** hat der Frame den Status `ok`

#### Scenario: Schneller Schwenk
- **WHEN** ein Frame stark bewegungsunscharf ist, die Nachbarframes davor und danach aber `ok` sind
- **THEN** wird seine Ausrichtung aus den Nachbarframes interpoliert, und er erhält den Status `interpoliert`

#### Scenario: Person vor der Kamera
- **WHEN** eine Person für mehrere Sekunden einen Großteil des Bildes verdeckt
- **THEN** erhalten diese Frames den Status `interpoliert` oder `fehlgeschlagen`, und die Ausrichtung der Frames danach ist wieder korrekt, ohne dass sich ein Fehler fortpflanzt

#### Scenario: Viele Spieler im Bild
- **WHEN** sich viele Spieler gleichzeitig durch das Bild bewegen
- **THEN** weicht die bestimmte Ausrichtung nicht stärker ab als in Frames ohne Spieler

### Requirement: Umrechnung Pixel und Feld
Das System SHALL für einen Frame mit Status `ok` oder `interpoliert` einen Bildpunkt in die Feldposition auf dem Hallenboden (x, y in Metern) umrechnen können und umgekehrt einen Feldpunkt (x, y, z) in einen Bildpunkt. Für Bildpunkte, deren Sichtstrahl den Hallenboden nicht trifft, und für Frames mit Status `fehlgeschlagen` SHALL das System statt einer Position ausdrücklich „keine Position“ liefern.

#### Scenario: Fußpunkt auf dem Feld
- **WHEN** für einen Frame der Bildpunkt abgefragt wird, an dem die 7m-Marke zu sehen ist
- **THEN** liefert das System eine Feldposition nahe (±13, 0)

#### Scenario: Punkt oberhalb des Horizonts
- **WHEN** ein Bildpunkt an der Hallendecke abgefragt wird
- **THEN** liefert das System „keine Position“

### Requirement: Genauigkeitsnachweis
Das System SHALL die Genauigkeit der Kalibrierung mit Kontrollpunkten belegen. Das sind zugeordnete Feldpunkte, die der Nutzer als Kontrollpunkt markiert und die nicht in die Schätzung eingehen. Für den Spike gelten als Erfolgskriterium: mittlerer Restfehler der Schätzpunkte höchstens 3 Pixel (bei 1280×720) und mittlere Lageabweichung der Kontrollpunkte auf dem Boden höchstens 0,5 m.

#### Scenario: Bericht der Genauigkeit
- **WHEN** die Schätzung mit mindestens 3 Kontrollpunkten abgeschlossen ist
- **THEN** gibt das System für jeden Kontrollpunkt die Abweichung in Metern aus, dazu den Mittelwert, und ob die Erfolgskriterien erfüllt sind

### Requirement: Ergebnisse speichern
Das System SHALL das Kameramodell inklusive Zuordnungen und Restfehlern in einer Kalibrierungsdatei (JSON) und die Ausrichtung pro Frame mit Frame-Nummer, Zeitstempel, Schwenk- und Neigungswinkel und Status in einer Tabelle (CSV) speichern. Beide Dateien SHALL zusammen mit der Videodatei ausreichen, um ohne erneute Berechnung Pixel und Feldpositionen umzurechnen.

#### Scenario: Wiederverwendung
- **WHEN** ein späteres Werkzeug die Kalibrierungsdatei und die Frame-Tabelle lädt
- **THEN** kann es für jeden Frame die Umrechnung Pixel <-> Feld durchführen, ohne Panorama oder Registrierung neu zu berechnen
