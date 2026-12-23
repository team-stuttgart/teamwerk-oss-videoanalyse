# Spec Delta

## ADDED Requirements

### Requirement: Playlists anlegen
Der Reiter PLAYLISTS SHALL benannte Playlists zeigen, neue anlegen, umbenennen und löschen lassen. Eine
Playlist SHALL eine geordnete Liste von Szenen (nach Schlüssel) mit einer Notiz je Eintrag sein.
Einträge SHALL sich nach oben und unten verschieben und entfernen lassen. Taste L und das Kontextmenü (Rechtsklick) jeder
Szene der Liste SHALL die Szene der aktiven Playlist hinzufügen.

#### Scenario: Szene hinzufügen
- **WHEN** die Playlist „Besprechung Di“ aktiv ist und der Nutzer an der Szene „Ballverlust Heim #40“ L drückt
- **THEN** steht die Szene als letzter Eintrag in „Besprechung Di“

### Requirement: Speichern
Playlists SHALL in `playlists.json` im Run gespeichert werden und einen neuen Lauf der Analyse
überstehen. Ein Eintrag, dessen Szene fehlt, SHALL als „Szene fehlt“ sichtbar bleiben.

#### Scenario: Nach `hb scenes`
- **WHEN** der Nutzer eine Playlist angelegt hat und die Analyse neu läuft
- **THEN** enthält die Playlist dieselben Szenen in derselben Reihenfolge

### Requirement: Abspielen am Stück
„Abspielen“ SHALL die Einträge der Reihe nach abspielen, jeden vom Beginn bis zum Ende seiner Szene,
und die Notiz des laufenden Eintrags über dem Video zeigen.

#### Scenario: Weiter zum nächsten Clip
- **WHEN** beim Abspielen der Playlist das Ende des ersten Eintrags erreicht ist
- **THEN** springt das Video zum Beginn des zweiten Eintrags

### Requirement: Export als Video
„Als Video exportieren“ SHALL die Szenen der Playlist in ihrer Reihenfolge mit `hb clips` zu einem
Video schneiden und den Ort der Datei melden.

#### Scenario: Export
- **WHEN** der Nutzer eine Playlist mit 4 Einträgen exportiert
- **THEN** liegt im Run unter `clips/` ein Video mit 4 Kapiteln in der Reihenfolge der Playlist
