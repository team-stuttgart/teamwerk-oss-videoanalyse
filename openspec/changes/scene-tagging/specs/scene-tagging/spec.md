# Spec Delta

## Purpose

Trainer taggen im Viewer eigene Szenen und ändern jede Szene, automatisch oder eigen: Zeit,
Art, Team, Spieler und Notiz. Alle Änderungen überstehen einen neuen Lauf der Analyse.

## ADDED Requirements

### Requirement: Schnell taggen am Abspielkopf
Der Viewer SHALL mit Taste S ein Menü öffnen, wenn kein I/O-Bereich gesetzt ist. Das Menü
SHALL Art, Team (Heim/Gast), Rückennummer (Kader der Mannschaft, optional) und eine Notiz
abfragen. Mit „Anlegen“ (Enter) SHALL die Szene den Standardbereich ihrer Art um den
Abspielkopf bekommen, mit `anchor_s` am Abspielkopf. Das Menü SHALL sich mit Esc ohne
Änderung schließen.

#### Scenario: Tor am Abspielkopf taggen
- **WHEN** der Abspielkopf bei 1052,0 s steht und der Nutzer S drückt, „Tor“, „Heim“, #34 wählt und Enter drückt
- **THEN** steht in der Liste „Tor Heim #34“ mit Beginn 1044,0 s, Moment 1052,0 s und Ende 1055,0 s, Quelle „hand“

#### Scenario: Abbrechen
- **WHEN** das Menü offen ist und der Nutzer Esc drückt
- **THEN** ist keine Szene hinzugekommen, und `scene_edits.json` ist unverändert

### Requirement: Standardbereich je Art
Eine schnell getaggte Szene SHALL diesen Bereich um den Abspielkopf bekommen: Tor, 7m,
Ballverlust 8 s davor bis 3 s danach; Strafe 10 s davor bis 3 s danach; Angriff 20 s davor bis
2 s danach; Kreuzen, 1:1, Rückzug 3 s davor bis 3 s danach; Auszeit 0 bis 60 s danach. Der
Bereich SHALL auf den Videobereich des Runs begrenzt sein.

#### Scenario: Am Anfang des Videos
- **WHEN** der Nutzer bei 3,0 s ein Tor taggt
- **THEN** beginnt die Szene bei 0,0 s und endet bei 6,0 s

### Requirement: Bereich markieren
Taste I SHALL den Beginn, Taste O das Ende eines Bereichs auf den Abspielkopf setzen. Die
Zeitleiste SHALL den Bereich hervorheben. Ist ein Bereich gesetzt, SHALL S das Menü für genau
diesen Bereich öffnen, mit `anchor_s` am Abspielkopf, falls er im Bereich liegt, sonst am
Ende. Nach dem Anlegen oder mit Esc SHALL der Bereich verschwinden. Liegt O vor I, SHALL der
Viewer beide tauschen.

#### Scenario: Angriff genau markieren
- **WHEN** der Nutzer bei 600 s I und bei 637 s O drückt, dann S, „Angriff“ und „Gast“ wählt
- **THEN** steht in der Liste ein Angriff Gast von 600,0 bis 637,0 s

### Requirement: Arten eigener Szenen
Eine eigene Szene SHALL eine der Arten der Szenenliste haben: Angriff, Tor, Ballverlust, 7m,
Strafe, Überzahl, Auszeit, Kreuzen, 1:1, Rückzug. Dazu kommt die Art „Szene“ ohne
Statistikbedeutung. Titel SHALL aus Art, Team und Nummer gebildet werden wie bei
automatischen Szenen. Eine eigene Szene SHALL `sources` = [`hand`], `confidence` 1 und
`needs_review` falsch haben.

#### Scenario: Allgemeine Szene mit Notiz
- **WHEN** der Nutzer eine Szene der Art „Szene“ ohne Team mit der Notiz „Abwehr zu passiv“ anlegt
- **THEN** zeigt die Liste „Szene · Abwehr zu passiv“, und sie zählt in keiner Statistik

### Requirement: Szene bearbeiten
Taste E SHALL den Editor der Szene am Abspielkopf öffnen; liegen dort mehrere, die in der
Liste gewählte, sonst die mit dem nächsten Moment. Der Editor SHALL Art, Team, Rückennummer,
Notiz, Beginn, Moment und Ende ändern. Jede Zeit SHALL sich auf den Abspielkopf setzen und in
Schritten von 0,5 s verschieben lassen. Änderungen SHALL sofort gespeichert werden. Ohne Szene
am Abspielkopf SHALL der Viewer einen Hinweis zeigen.

#### Scenario: Ende verlängern
- **WHEN** der Nutzer im Editor eines Angriffs (600–637 s) bei 645 s „Ende auf Abspielkopf“ wählt
- **THEN** endet die Szene bei 645,0 s, in Liste, Zeitleiste und `scenes.json`

#### Scenario: Art ändern
- **WHEN** der Nutzer bei einer Szene „Ballverlust Heim“ die Art auf „Angriff“ ändert
- **THEN** heißt die Szene „Angriff Heim“ und erscheint unter dem Filter „Angriffe“

### Requirement: Gültige Zeiten
Für jede Szene SHALL `start_s ≤ anchor_s ≤ end_s` gelten, alle im Videobereich, und das Ende
SHALL mindestens 1 s nach dem Beginn liegen. Eine Eingabe, die das verletzt, SHALL der Editor
anpassen: Ein Moment außerhalb schiebt die nähere Grenze mit, ein Beginn hinter dem Ende wird
abgelehnt.

#### Scenario: Moment hinter dem Ende
- **WHEN** eine Szene 100–110 s den Moment 112 s bekommt
- **THEN** endet sie bei 112,0 s

### Requirement: Szene verschieben
Taste M SHALL die in der Liste gewählte Szene so verschieben, dass ihr Moment am Abspielkopf
liegt, auch wenn der Abspielkopf außerhalb der Szene steht. Ist keine Szene gewählt, SHALL M die
Szene am Abspielkopf (Auswahl wie bei E) verwenden. Die Abstände von Beginn und Ende zum Moment SHALL erhalten bleiben,
begrenzt auf den Videobereich. Ein zweites M in derselben Szene ohne Bewegung des Abspielkopfs
SHALL nichts ändern.

#### Scenario: Szene versetzen
- **WHEN** eine Szene 105,4–121,4 s mit Moment 113,4 s gewählt ist und der Nutzer bei 1052,0 s M drückt
- **THEN** liegt die Szene bei 1044,0–1060,0 s mit Moment 1052,0 s

### Requirement: Berichtstor verschieben
Wird bei einem Tor oder 7m-Tor aus dem Spielbericht der Moment geändert (M oder Editor),
SHALL die Szene ihren Schlüssel, ihre Berichtszeile, den Schützen und den Spielstand behalten.
Der Moment SHALL als Wurfzeitpunkt der Berichtszeile in `goal_edits.json` stehen. Bis `hb goals`
neu läuft, SHALL die Szene keine Wurfposition aus `goals.json` zeigen, und der Viewer SHALL auf
„Tore neu suchen“ hinweisen.

#### Scenario: 1:0 vom 19.12. an die richtige Stelle
- **WHEN** der Nutzer die Szene `tor:1` („Tor Heim #34 · 1:0“) wählt und am echten Torwurf M drückt
- **THEN** liegt die Szene dort, heißt weiter „Tor Heim #34 · 1:0“, und `goal_edits.json` enthält den Moment zu Berichtszeile 1

### Requirement: Moment von Hand in der Torsuche
`hb goals` SHALL `goal_edits.json` lesen. Für eine Berichtszeile mit Moment von Hand SHALL es
diesen als `goal_s` verwenden (`method` = `hand`), den Schützen mit der Berichtsnummer nur in
±2 s um diesen Moment suchen und keinen Tafel- oder Uhrabgleich für dieses Tor anwenden. Eine
Zeile, die es im Bericht nicht gibt, SHALL der Befehl melden und behalten.

#### Scenario: Neu suchen nach dem Verschieben
- **WHEN** `goal_edits.json` für Zeile 1 den Moment 1052,0 s enthält und `hb goals` läuft
- **THEN** hat das Tor 1 in `goals.json` `goal_s` 1052,0 und `method` hand

### Requirement: Änderungen zurücksetzen
Felder, die von Hand geändert sind, SHALL der Editor markieren, und jedes SHALL sich einzeln
auf den automatischen Wert zurücksetzen lassen. „Alles zurücksetzen“ SHALL alle Änderungen
einer automatischen Szene entfernen, einschließlich ihres Eintrags in `goal_edits.json`.

#### Scenario: Verschiebung zurücknehmen
- **WHEN** der Nutzer beim verschobenen Tor `tor:1` „Moment zurücksetzen“ wählt
- **THEN** liegt die Szene wieder an der berechneten Stelle, und `goal_edits.json` enthält Zeile 1 nicht mehr

### Requirement: Eigene Szene löschen
Im Editor einer eigenen Szene und mit Entf am Abspielkopf SHALL der Viewer sie löschen. Eine
automatische Szene SHALL sich nicht löschen lassen; Entf SHALL dort auf X (verwerfen)
hinweisen.

#### Scenario: Automatische Szene
- **WHEN** der Nutzer bei „Tor Gast #10 · 1:1“ Entf drückt
- **THEN** bleibt die Szene, und der Viewer zeigt „Automatische Szenen mit X verwerfen“

### Requirement: Speichern und neuer Lauf
Jede Änderung und jede eigene Szene SHALL sofort in `scene_edits.json` und `scenes.json`
stehen, Wurfzeitpunkte von Berichtstoren zusätzlich in `goal_edits.json`. `hb scenes` SHALL
die Änderungen nach dem Aufbau anwenden und eigene Szenen mit ihren Schlüsseln `hand:<n>`
einfügen. Die Liste SHALL danach nach Beginn sortiert und neu nummeriert sein.

#### Scenario: Neu rechnen
- **WHEN** der Nutzer eine eigene Szene und eine geänderte Notiz gespeichert hat und `hb scenes` erneut läuft
- **THEN** stehen beide unverändert in `scenes.json`

#### Scenario: Ältere Datei
- **WHEN** `scene_edits.json` nur Einträge mit `status` und `corner` enthält
- **THEN** liest `hb scenes` sie wie bisher

### Requirement: Eigene Szenen in Export und Report
`hb clips` SHALL eigene Szenen wie automatische exportieren und mit Filtern nach Art, Team und
Nummer auswählen. Die Einblendung und die Szenenliste von `hb report` SHALL die Notiz einer
Szene zeigen, wenn sie eine hat.

#### Scenario: Clip einer eigenen Szene
- **WHEN** es eine eigene Szene „Tor Heim #34“ gibt und der Nutzer `hb clips --kind tor --number 34` ausführt
- **THEN** enthält der Zusammenschnitt diese Szene
