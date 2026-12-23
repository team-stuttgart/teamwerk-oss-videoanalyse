# Spec Delta

## ADDED Requirements

### Requirement: Über Teile abspielen
Bei einem Run aus mehreren Teilen (Capability `video-parts`) SHALL die App die Teile auf ihrer
gemeinsamen Zeitachse zeigen: Das Abspielen SHALL ohne Halt in den nächsten Teil übergehen, ein
Sprung SHALL innerhalb einer Sekunde das Bild aus dem richtigen Teil zeigen, und die Zeitleiste
SHALL die Teilgrenzen markieren.

#### Scenario: Über die Teilgrenze abspielen
- **WHEN** Teil 1 1800 s lang ist und der Nutzer bei 1795 s abspielt
- **THEN** zeigt das Video nach 1800 s ohne Halt das erste Bild von Teil 2, und die Videozeit läuft auf 1801 s, 1802 s … weiter

#### Scenario: Sprung in Teil 3
- **WHEN** der Nutzer in der Szenenliste ein Tor aus Teil 3 anklickt
- **THEN** erscheint innerhalb einer Sekunde das Bild der Szene aus der Datei von Teil 3

### Requirement: Fehlender Teil
Fehlt bei einem Run aus mehreren Teilen die Datei eines Teils, SHALL die Spieleliste
„Video fehlt“ mit Nummer und Dateiname des Teils zeigen, und „Video wählen“ SHALL nur den Pfad
dieses Teils setzen. Ein gewählter Ersatz SHALL dieselbe Bildanzahl haben wie der Teil in
der Teileliste, sonst SHALL er abgelehnt werden.

#### Scenario: Teil verschoben
- **WHEN** ein Run aus drei Teilen geöffnet wird und die Datei von Teil 2 verschoben wurde
- **THEN** zeigt die Spieleliste „Video fehlt: Teil 2 (teil2.mp4)“, und „Video wählen“ setzt den Pfad nur dieses Teils

#### Scenario: Falsche Datei
- **WHEN** der Nutzer für Teil 2 eine Datei mit anderer Bildanzahl wählt
- **THEN** lehnt der Viewer sie mit Nennung beider Bildanzahlen ab, und die Teileliste bleibt unverändert
