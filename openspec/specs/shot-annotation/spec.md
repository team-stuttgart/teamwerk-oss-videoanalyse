# shot-annotation Specification

## Purpose
Erfasst für die Tore eines Spiels, wann im Video geworfen wurde, von wo auf dem Feld (Meter) und wohin ins Tor (Breite × Höhe), auf Grundlage des Spielverlaufs aus dem Spielbericht und einer kalibrierten Aufnahme.

## Requirements

### Requirement: Spielverlauf aus Datei laden
Das System SHALL den Spielverlauf eines Spiels aus einer Datei im Run-Verzeichnis laden. Jedes Ereignis enthält laufende Nummer, Uhrzeit, Spielzeit (Minuten und Sekunden, über beide Halbzeiten fortlaufend), Ereignisart (Tor, 7m-Tor, 7m ohne Tor, Zeitstrafe, Verwarnung, Disqualifikation, Auszeit), Mannschaft (Heim oder Gast), Rückennummer und Name, soweit im Bericht vorhanden, sowie bei Toren den Spielstand danach. Das System SHALL beim Laden prüfen, dass die Spielstände aus der Folge der Tore hervorgehen.

#### Scenario: Gültiger Spielverlauf
- **WHEN** die Datei den Spielverlauf des Testspiels enthält
- **THEN** stehen alle Ereignisse in Reihenfolge zur Verfügung, und für jedes Tor ist der Spielstand danach bekannt

#### Scenario: Widersprüchlicher Spielstand
- **WHEN** ein Tor einen Spielstand trägt, der nicht aus dem vorherigen Stand und der werfenden Mannschaft folgt
- **THEN** bricht das System mit einer Fehlermeldung ab, die das Ereignis (laufende Nummer, Spielzeit) nennt

### Requirement: Abgleich von Spielzeit und Videozeit
Das System SHALL Anker speichern, die einer Videozeit die an der Anzeigetafel abgelesene Spielzeit zuordnen. Daraus SHALL es für jede Spielzeit ein Zeitfenster der Videozeit bestimmen, in dem das Ereignis liegen muss: Die Spieluhr läuft nie schneller als die Videozeit, kann aber bei Unterbrechungen stehen, während die Aufnahme weiterläuft. Widersprechen sich Anker (Spielzeit läuft zwischen zwei Ankern schneller als die Videozeit), SHALL das System dies melden.

#### Scenario: Ereignis zwischen zwei Ankern
- **WHEN** Anker bei Videozeit 100 s (Spielzeit 1:30) und 450 s (Spielzeit 6:32) vorliegen und ein Tor bei Spielzeit 5:09 gefallen ist
- **THEN** liefert das System das Fenster 319 s bis 367 s Videozeit (frühestens bei ununterbrochener Uhr ab dem ersten Anker, spätestens bei ununterbrochener Uhr bis zum zweiten Anker)

#### Scenario: Widersprüchliche Anker
- **WHEN** zwischen zwei Ankern mehr Spielzeit als Videozeit vergeht
- **THEN** weist das System die Anker mit einer Meldung zurück, die beide Anker nennt

#### Scenario: Ereignis außerhalb der Anker
- **WHEN** ein Ereignis vor dem ersten oder nach dem letzten Anker liegt
- **THEN** liefert das System ein einseitig offenes Fenster und kennzeichnet die Schätzung als unsicher

### Requirement: Wurf eines Tors erfassen
Das System SHALL für jedes Tor (auch 7m-Tor) im verarbeiteten Videobereich den Nutzer zur geschätzten Videostelle führen und ihn den Abwurfmoment (Frame) wählen und den Fußpunkt des Werfers anklicken lassen. Daraus SHALL es die Wurfposition auf dem Hallenboden in Feldkoordinaten (Meter) berechnen. Für Frames mit Status `fehlgeschlagen` SHALL das System keine Position berechnen und dies melden.

#### Scenario: Wurfposition aus Klick
- **WHEN** der Nutzer im Abwurfframe eines 7m-Tors auf die Füße des Werfers klickt
- **THEN** speichert das System Frame, Pixel und eine Wurfposition nahe der 7m-Linie (etwa 7 m vor dem Tor)

#### Scenario: Frame ohne Ausrichtung
- **WHEN** der gewählte Abwurfframe den Status `fehlgeschlagen` hat
- **THEN** speichert das System keine Wurfposition und fordert einen anderen Frame an

### Requirement: Treffpunkt im Tor erfassen
Das System SHALL den Nutzer den Frame wählen lassen, in dem der Ball die Torlinie überquert, und den Ball anklicken lassen. Daraus SHALL es über die bekannte Lage des Tors den Treffpunkt in Torkoordinaten berechnen: Breite von 0 bis 3 m vom linken Pfosten aus Sicht des Werfers, Höhe von 0 bis 2 m über dem Boden. Welches Tor gemeint ist, SHALL das System aus der Lage des Klicks bestimmen. Liegt der berechnete Punkt mehr als 0,3 m außerhalb des Torrahmens, SHALL das System ihn als unplausibel kennzeichnen.

#### Scenario: Ball im oberen rechten Eck
- **WHEN** der Nutzer den Ball beim Überqueren der Torlinie im oberen rechten Eck anklickt
- **THEN** speichert das System einen Treffpunkt mit Breite nahe 3 m und Höhe nahe 2 m für das richtige Tor

#### Scenario: Unplausibler Treffpunkt
- **WHEN** der berechnete Treffpunkt 0,5 m neben dem Pfosten liegt
- **THEN** speichert das System den Punkt mit Kennzeichnung „unplausibel“, und der Nutzer kann ihn korrigieren

### Requirement: Erfassung speichern und fortsetzen
Das System SHALL Anker und Wurferfassungen nach jeder Änderung speichern und bei einem erneuten Aufruf wieder laden. Jedes Tor SHALL einen Status haben: offen, erfasst oder übersprungen (mit Begründung, z. B. „Werfer verdeckt“). Das System SHALL anzeigen, wie viele Tore in welchem Status sind.

#### Scenario: Weiterarbeiten
- **WHEN** der Nutzer die Erfassung nach drei Toren beendet und später erneut startet
- **THEN** sind die drei Tore erfasst, und das System setzt beim nächsten offenen Tor fort

#### Scenario: Tor nicht im Bild
- **WHEN** ein Tor im Video nicht zu sehen ist (z. B. Kamera zeigt die andere Hälfte)
- **THEN** kann der Nutzer es mit Begründung überspringen, und es zählt nicht als offen
