# shot-chart Specification

## Purpose
Tore nach Wurfposition, Ecke und gegnerischer Abwehr auswerten, für Schützen und Torhüter.

## Requirements

### Requirement: Wurf an der Torszene
`hb scenes` SHALL jeder Torszene (Tor und 7m-Tor) ein Feld `shot` geben. Die Position SHALL
in dieser Reihenfolge kommen:
1. aus dem Abwurfpunkt in `shots.json`;
2. aus der Position des Bericht-Schützen in `goals.json` (`report_shot_xy`), wenn
   `report_plausible` gilt;
3. bei 7m-Toren der 7m-Punkt vor dem angegriffenen Tor.
Die Quelle SHALL im Feld `source` stehen (erfasst, bericht-weg, 7m-punkt). Ohne Position
SHALL `shot` trotzdem bestehen, ohne Position und Zone, damit eine Ecke erfasst werden kann.

#### Scenario: Position vom Weg des Bericht-Schützen
- **WHEN** goals.json für ein Tor `report_shot_xy` (12,7; 1,7) mit `report_plausible` enthält und shots.json fehlt
- **THEN** hat die Szene `shot.x` 12,7, `shot.y` 1,7 und `shot.source` bericht-weg

### Requirement: Wurfzone
Die Zone SHALL aus der Position und dem angegriffenen Tor folgen. Links und rechts gelten aus
Sicht des Schützen. Die Regeln, geprüft in dieser Reihenfolge:
- 7m-Tore: 7m.
- Mehr als 13 m vom Tormittelpunkt: fernwurf.
- Weniger als 4 m vor der Torlinie und mehr als 4 m seitlich: aussen_links oder aussen_rechts.
- Höchstens 7 m vom Tormittelpunkt: kreis.
- Sonst rueckraum_links (mehr als 2 m links), rueckraum_rechts (mehr als 2 m rechts) oder
  rueckraum_mitte.
Die Zone SHALL als Kategorie der Szene erscheinen.

#### Scenario: Rückraum Mitte
- **WHEN** ein Heim-Tor auf das Tor bei x = 20 von (12,7; 1,7) geworfen wird
- **THEN** ist die Zone rueckraum_mitte

#### Scenario: Außen links
- **WHEN** ein Tor auf das Tor bei x = 20 von (18; 7) geworfen wird
- **THEN** ist die Zone aussen_links

### Requirement: Ecke
Die Ecke SHALL eine Zahl 1–9 wie auf dem Ziffernblock sein: 7, 8, 9 oben, 4, 5, 6 Mitte,
1, 2, 3 unten, jeweils von links nach rechts aus Sicht des Schützen. Sie SHALL aus dem
Treffpunkt in `shots.json` kommen (Breite 0–3 m und Höhe 0–2 m je in Drittel), wenn dieser
plausibel ist. Eine Ecke in `scene_edits.json` SHALL Vorrang haben.

#### Scenario: Oben links aus shots.json
- **WHEN** shots.json für ein Tor den Treffpunkt b = 0,4 m, h = 1,8 m enthält
- **THEN** ist die Ecke 7

### Requirement: Ecke von Hand
Im Viewer SHALL eine Ziffer 1–9 die Ecke der Torszene am Abspielkopf setzen, 0 SHALL sie
löschen. Der Wert SHALL sofort in `scene_edits.json` (`corner` am Eintrag der Szene, neben
einem eventuellen `status`) und in `scenes.json` stehen. `hb scenes` SHALL die Ecke beim
nächsten Lauf übernehmen. Ist am Abspielkopf keine Torszene, SHALL der Viewer das melden und
nichts ändern. Die Overlay-Ebenen SHALL mit Umschalt+1/2/3 schalten.

#### Scenario: Ecke setzen und neu bauen
- **WHEN** der Nutzer in der Szene „Tor Heim #8“ die 9 drückt und danach `hb scenes` läuft
- **THEN** hat die Szene in scenes.json `shot.corner` 9

### Requirement: Abwehrformation
`hb scenes` SHALL einer Torszene die Formation des verteidigenden Teams geben, deren Phase in
`stats/formations.csv` den Wurfzeitpunkt enthält, und einem Angriff die Formation mit der
längsten Überdeckung. Nur 6:0, 5:1 und 3:2:1 zählen; „andere“ gilt als unbekannt. Die
Formation SHALL als Kategorie `gegen_6_0`, `gegen_5_1` bzw. `gegen_3_2_1` erscheinen.

#### Scenario: Tor gegen 5:1
- **WHEN** Gast im Zeitraum des Tors in einer 5:1-Phase verteidigt
- **THEN** hat die Heim-Torszene die Kategorie gegen_5_1

### Requirement: Wurfbild im Viewer
Der Viewer SHALL einen Reiter „Wurfbild“ mit Team-Auswahl haben, ohne verworfene Szenen:
- das Tor mit 3×3 Feldern und der Anzahl der Tore je Ecke;
- die Zahl der Tore ohne Ecke mit dem Hinweis auf die Tasten 1–9;
- ein halbes Feld mit einem Punkt je Tor mit Position, in Zonenfarbe;
- Tore je Zone und Tore je gegnerischer Formation.
Gibt es Fehlwürfe (Ballverluste mit Ausgang Fehlwurf), SHALL das Wurfbild je Ecke, Zone und
Formation Tore/Würfe zeigen, die Wurfquote nennen und Fehlwürfe als Ring zeichnen.
Ein Klick auf einen Punkt SHALL zur Szene springen. Ist ein Spieler gewählt, SHALL nur dessen
Würfe zählen und das Wurfbild seine Mannschaft zeigen. Ein Satz SHALL sagen, dass dies die
Gegentore des gegnerischen Torhüters sind.

#### Scenario: Wurfbild Heim
- **WHEN** der Nutzer im Testlauf den Reiter „Wurfbild“ mit Heim öffnet
- **THEN** zeigt das Feld die Tore mit Position als Punkte, die Zonen zählen sie, und Tore ohne Ecke stehen als Zahl darunter

#### Scenario: Fehlwurf im Wurfbild
- **WHEN** ein Ballverlust von Gast als Fehlwurf von #54 mit Ecke 9 markiert ist und der Nutzer Gast #54 wählt
- **THEN** zeigt das Wurfbild Gast, Ecke 9 mit 0/1, einen Ring an der Wurfposition und die Wurfquote 0 %

### Requirement: Szene Ballverlust
`hb scenes` SHALL je Angriff ohne Tor, 7m oder Strafe, der nicht am Ende des Run-Bereichs
abgeschnitten ist, eine Szene `ballverlust` erzeugen: 8 s vor bis 3 s nach dem Ende des
Angriffs, Schlüssel `ballverlust:<team>:<Sekunde>`, mit angegriffenem Tor und gegnerischer
Abwehrformation im Wurf. Endet der Angriff nicht an einem Ballverlust (`end_source` leer),
SHALL die Szene zu prüfen sein.

#### Scenario: Testlauf
- **WHEN** `hb scenes` auf dem Leonberg-Run läuft
- **THEN** gibt es 4 Szenen „Ballverlust“, eine davon zu prüfen

### Requirement: Ausgang eines Ballverlusts von Hand
Der Viewer SHALL am Abspielkopf mit W „Fehlwurf“, mit T „Technischer Fehler“ und mit F
„Stürmerfoul“ setzen; derselbe Buchstabe SHALL es entfernen. Bei einem Ballverlust am
Abspielkopf SHALL das Rechtsklick-Menü eines Spielers dieser Mannschaft „Werfer (Fehlwurf)“
anbieten: Nummer und Position des Spielers in diesem Moment werden Werfer und Wurfposition.
Ziffern 1–9 SHALL die Ecke eines Fehlwurfs setzen. Gespeichert SHALL in `scene_edits.json`
werden (`outcome`, `shooter`, `xy`, `corner`); `hb scenes` SHALL Titel, Spieler, Zone,
Entfernung und Kategorien daraus setzen und unbekannte Ausgänge ablehnen.

#### Scenario: Fehlwurf setzen
- **WHEN** der Nutzer bei einem Ballverlust von Heim W drückt, #21 bei (11, 5) als Werfer wählt und 9 drückt
- **THEN** heißt die Szene „Fehlwurf Heim #21“, Zone Rückraum links, 10,3 m, Ecke 9

#### Scenario: Technischer Fehler
- **WHEN** der Nutzer statt W die Taste T drückt
- **THEN** hat die Szene keinen Werfer, keine Wurfposition und keine Ecke
