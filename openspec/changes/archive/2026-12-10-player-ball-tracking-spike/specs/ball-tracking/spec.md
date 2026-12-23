# Spec Delta

## Purpose

Findet den Ball in jedem Frame einer kalibrierten Aufnahme, verkettet die Funde zu Flugabschnitten und schätzt für jeden freien Flug (Wurf, Pass) die Flugbahn im Raum (Meter, mit Höhe).

## ADDED Requirements

### Requirement: Ball je Frame finden
Das System SHALL in jedem Frame des Videobereichs höchstens eine Ballposition im Bild bestimmen, mit einer Sicherheit, oder „nicht gefunden“ melden. Bälle außerhalb des Spielfelds (Aufwärmbälle am Rand, Ball auf der Bank) SHALL das System nicht als Spielball melden, soweit sich das aus der Bodenposition oder dem Verlauf ergibt. Die Ergebnisse SHALL im Run-Verzeichnis gespeichert werden.

#### Scenario: Ball im Flug
- **WHEN** der Ball in einem Frame frei fliegt und im Bild sichtbar ist
- **THEN** meldet das System eine Ballposition im Bild, die höchstens 5 px vom Ballmittelpunkt abweicht

#### Scenario: Ball verdeckt
- **WHEN** der Ball in einem Frame vom Körper eines Spielers verdeckt ist
- **THEN** meldet das System „nicht gefunden“ statt einer geratenen Position

### Requirement: Flugabschnitte
Das System SHALL die Ballpositionen zu Abschnitten gliedern: freier Flug, Bodenkontakt (Prellen) und am Spieler (Ball in der Hand oder verdeckt nahe einem Spieler). Ein freier Flug beginnt mit dem Verlassen eines Spielers und endet mit Bodenkontakt, Annahme durch einen Spieler, Tor oder Verlassen des Spielfelds.

#### Scenario: Pass
- **WHEN** ein Spieler den Ball einem Mitspieler zuwirft
- **THEN** enthält das Ergebnis einen freien Flug, der beim Werfer beginnt und beim Mitspieler endet

#### Scenario: Prellen
- **WHEN** ein Spieler den Ball prellt
- **THEN** erscheinen die Bodenkontakte als eigene Abschnitte und nicht als Flug quer über das Feld

### Requirement: 3D-Flugbahn je freiem Flug
Das System SHALL für jeden freien Flug mit mindestens 5 Ballpositionen eine Flugbahn im Raum (Feldkoordinaten in Metern, Höhe über dem Boden) unter Schwerkraft schätzen und dazu Abwurfpunkt, Abwurfhöhe, Abfluggeschwindigkeit, Endpunkt und den mittleren Bildfehler der Bahn angeben. Liegt für den Flug ein erfasster Wurf vor (Abwurfposition und Treffpunkt aus der Wurferfassung), SHALL das System diesen in die Schätzung einbeziehen. Flüge, deren Bahn sich nicht eindeutig bestimmen lässt (zu wenige Punkte, Bewegung fast entlang des Sichtstrahls), SHALL das System als unbestimmt kennzeichnen statt eine Bahn auszugeben.

#### Scenario: Erfasster Wurf
- **WHEN** für ein Tor Abwurfposition und Treffpunkt erfasst sind und der Ball im Flug in mindestens 5 Frames gefunden wurde
- **THEN** verläuft die geschätzte Bahn höchstens 0,5 m am erfassten Treffpunkt im Tor vorbei, und die Abfluggeschwindigkeit liegt zwischen 30 und 130 km/h

#### Scenario: Zu wenige Punkte
- **WHEN** ein Flug nur in 3 Frames gefunden wurde
- **THEN** kennzeichnet das System den Flug als unbestimmt und gibt keine 3D-Bahn aus

### Requirement: Genauigkeit am Testvideo
Das System SHALL am Testvideo (Ausschnitt 0–600 s) melden, in welchem Anteil der Frames der Ball gefunden wurde, und in einer Stichprobe von mindestens 50 Frames, in denen der Nutzer den Ball sieht, den Anteil richtig gefundener Bälle (höchstens 10 px Abweichung) und falscher Funde angeben. Für die erfassten Tore SHALL es die Abweichung der Bahn vom erfassten Treffpunkt angeben.

#### Scenario: Stichprobe
- **WHEN** der Nutzer in 50 zufällig gewählten Frames den Ball anklickt oder „nicht sichtbar“ angibt
- **THEN** meldet das System Trefferquote und Fehlfunde
