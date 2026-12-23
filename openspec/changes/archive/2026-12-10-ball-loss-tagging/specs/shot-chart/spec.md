# Spec Delta

## ADDED Requirements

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

## MODIFIED Requirements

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
