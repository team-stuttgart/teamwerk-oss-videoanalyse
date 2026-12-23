# Spec Delta

## Purpose

Lässt ein Spiel, das in mehreren Videodateien aufgenommen wurde (Halbzeiten, abgebrochene Aufnahmen), als eine Analyse mit einer gemeinsamen Zeitachse auswerten.

## ADDED Requirements

### Requirement: Teile in fester Reihenfolge
Ein Run SHALL aus einem oder mehreren Video-Teilen in fester Reihenfolge bestehen. Die
Teileliste des Runs SHALL je Teil Pfad, Bildanzahl und Dauer nennen. Ein Run mit einem Video SHALL ohne Angabe von
Teilen gültig bleiben und sich verhalten wie bisher.

#### Scenario: Drei Teile
- **WHEN** der Nutzer ein Spiel aus `teil1.mp4`, `teil2.mp4` und `teil3.mp4` anlegt
- **THEN** nennt die Teileliste die drei Teile in dieser Reihenfolge mit Bildanzahl und Dauer, und die Bildanzahl in `run.json` ist ihre Summe

#### Scenario: Alter Run
- **WHEN** ein Run aus der Zeit vor dieser Änderung mit einem Video geöffnet oder analysiert wird
- **THEN** arbeiten alle Schritte und der Viewer wie bisher, und `run.json` bleibt unverändert

### Requirement: Gemeinsame Zeitachse
Die Teile SHALL eine gemeinsame Zeitachse bilden: Teil n beginnt mit Bild und Zeit direkt nach
dem letzten Bild von Teil n−1. Alle Run-Dateien (Bilder, Zeiten, Szenen, Tore, Statistik,
Bearbeitungen) SHALL sich auf diese Gesamtzeit beziehen.

#### Scenario: Bild in Teil 2
- **WHEN** Teil 1 genau 45 000 Bilder bei 25 Bildern/s hat
- **THEN** ist Bild 45 000 der Gesamtzeit das erste Bild von Teil 2 bei 1800,0 s, und ein Tor in Teil 2 bei 300 s seiner Datei steht in `scenes.json` bei 2100 s

### Requirement: Teile prüfen
Beim Anlegen SHALL SpielWERK jeden Teil lesen und prüfen, dass alle Teile dieselbe Auflösung
und dieselbe Nennbildrate haben. Weicht ein Teil ab oder ist er nicht lesbar, SHALL das Anlegen
mit einer Meldung abbrechen, die den Teil und die Abweichung nennt.

#### Scenario: Andere Auflösung
- **WHEN** Teil 1 1920×1080 und Teil 2 1280×720 hat
- **THEN** bricht das Anlegen ab mit „Teil 2 (teil2.mp4) hat 1280×720, Teil 1 1920×1080“, und es entsteht kein Run

### Requirement: Kamera je Teil
Die Ausrichtung der Kamera SHALL für jeden Teil neu gefunden werden; eine Verfolgung SHALL nie
über eine Teilgrenze hinweg fortgesetzt werden. Lässt sich ein Teil im Panorama der vorigen Teile
wiederfinden, SHALL er deren Vermessung nutzen.

#### Scenario: Kamera bleibt stehen
- **WHEN** die Kamera in der Halbzeitpause am selben Platz bleibt
- **THEN** braucht Teil 2 keine eigene Vermessung, und seine Bilder haben Feldkoordinaten wie die von Teil 1

### Requirement: Kamera-Abschnitte
Lässt sich ein Teil nicht im Panorama der vorigen Teile wiederfinden, SHALL er einen neuen
Kamera-Abschnitt mit eigenen Schlüsselbildern, eigenem Panorama und eigener Vermessung beginnen.
Die Analyse SHALL dann „Eingabe nötig: Feldpunkte für Teil n“ zeigen. Die Vermessung SHALL
Feldpunkte aus dem vorigen Abschnitt vorschlagen und „gleiche Kamera wie Teil n−1“ anbieten.

#### Scenario: Kamera umgestellt
- **WHEN** die Kamera in der Pause an einen anderen Platz der Tribüne gestellt wurde
- **THEN** beginnt mit Teil 2 ein neuer Kamera-Abschnitt, die Analyse hält mit „Eingabe nötig: Feldpunkte für Teil 2“ an, und nach dem Klicken haben die Bilder von Teil 2 Feldkoordinaten mit derselben Genauigkeitsprüfung wie Teil 1

#### Scenario: Kamera nur wenig verschoben
- **WHEN** die Kamera in der Pause um gut einen Meter versetzt wurde, der Abgleich Teil 2 aber dem Abschnitt von Teil 1 zuordnet
- **THEN** zeigt „Kamera berechnen“ den Restfehler je Teil mit „Kamera ab Teil 2 vermutlich umgestellt“, und „Teil 2 eigens vermessen“ (oder `hb split-camera --part 2`) macht Teil 2 zu einem eigenen Abschnitt, der vermessen wird wie ein erkannter

#### Scenario: Anzeigetafel in einem anderen Abschnitt
- **WHEN** die Tafel im Bezugsbild von Abschnitt 0 markiert ist und die Kamera ab Teil 2 woanders steht
- **THEN** sucht „Anzeigetafel lesen“ die Tafel entlang der Sichtstrahlen in Bildern von Teil 2, liest sie dort, wenn sie wiedergefunden wird, und meldet sonst „nicht wiedergefunden“, ohne falsche Lesungen

#### Scenario: Kurzer Teil bei stehender Kamera
- **WHEN** ein Teil von 2 Minuten nach einem Akkuwechsel nur eine Hallenhälfte zeigt und nicht im Panorama wiedergefunden wird
- **THEN** hält die Analyse mit „Eingabe nötig: Feldpunkte für Teil 3“ an, und „gleiche Kamera wie Teil 2“ übernimmt die Vermessung, ohne Punkte zu klicken

### Requirement: Wege enden an der Teilgrenze
Wege von Spielern und Flugbahnen des Balls SHALL an einer Teilgrenze enden. Rückennummern und
Rollen SHALL einen Spieler über die Teile hinweg verbinden, wie über jede andere Lücke.

#### Scenario: Spieler über die Grenze
- **WHEN** Heim #8 am Ende von Teil 1 und am Anfang von Teil 2 zu sehen ist
- **THEN** gibt es keinen Weg, der Bilder beider Teile enthält, und die Statistik zählt beide Abschnitte für #8

### Requirement: Teilgrenze als Pause
Die Zeit zwischen zwei Teilen SHALL als Pause gelten: Eine Spielphase, ein Angriff oder eine
Szene SHALL nicht über eine Teilgrenze reichen, und die Netto-Spielzeit SHALL davon nicht
beeinflusst werden.

#### Scenario: Halbzeit in zwei Dateien
- **WHEN** die erste Halbzeit in Teil 1 und die zweite in Teil 2 liegt
- **THEN** zeigt der Viewer die Halbzeitpause an der Teilgrenze, und Netto-Spielzeit, Angriffe und Tore stimmen mit derselben Analyse aus einer zusammengefügten Datei überein

### Requirement: Zusammenschnitt über Teilgrenzen
Der Zusammenschnitt von Szenen SHALL Bilder aus dem richtigen Teil nehmen. Eine Szene, die eine
Teilgrenze überspannt (z. B. von Hand verlängert), SHALL ohne Lücke aus beiden Teilen geschnitten
werden.

#### Scenario: Tor in Teil 3
- **WHEN** der Nutzer eine Playlist mit einem Tor aus Teil 1 und einem aus Teil 3 exportiert
- **THEN** zeigt das Video beide Tore mit denselben Bildern wie die Originaldateien an diesen Stellen

### Requirement: TeamWERK-Upload mehrteiliger Analysen
Für ein Spiel aus mehreren Teilen SHALL SpielWERK die Analyse samt Kamera-Abschnitten am
TeamWERK-Video des ersten Teils ablegen und im Manifest die Videos aller Teile nennen. Beim Laden
SHALL SpielWERK prüfen, dass das Spiel hier dieselben Teile hat.

#### Scenario: Analyse zweier Halbzeiten teilen
- **WHEN** der Nutzer ein Spiel aus „1. HZ“ und „2. HZ“ aus TeamWERK geladen, analysiert und „Analyse in TeamWERK“ gewählt hat
- **THEN** liegt die Analyse am Video der 1. HZ, und ein anderer Trainer lädt sie in einem Spiel aus denselben beiden Videos

#### Scenario: Falsches Spiel beim Laden
- **WHEN** eine Analyse aus zwei Videos in ein Spiel aus einem Video geladen werden soll
- **THEN** wird nichts geschrieben, und der Viewer meldet, dass die Analyse zu zwei Videos gehört

#### Scenario: Älterer TeamWERK-Server
- **WHEN** der Server Analysen aus mehreren Videos noch nicht kennt
- **THEN** meldet der Viewer „TeamWERK nimmt Analysen aus mehreren Videos erst ab einer neueren Version an“

#### Scenario: Lokales Spiel aus Teilen
- **WHEN** das Spiel aus lokalen Dateien angelegt wurde und zu jedem Teil genau ein TeamWERK-Video gleicher Länge (±2 s) existiert
- **THEN** werden diese Videos als Teile genommen; passt keines oder mehrere, nennt der Hinweis den Teil
