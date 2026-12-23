# Spec Delta

## ADDED Requirements

### Requirement: Nummer per Rechtsklick setzen
Fährt die Maus über eine anklickbare Person, SHALL der Viewer die Bodenscheibe unter ihr
(Ringradius) halbtransparent in der Teamfarbe füllen und den Zeiger als Hand zeigen. Teile der
Scheibe hinter einem Körper, der näher an der Kamera steht, bleiben frei, auch hinter den
eigenen Beinen. Die Klickfläche reicht vom Kopf bis unter
den Nummern-Chip und ist mindestens 24 px breit. Trifft ein Klick keine Fläche, zählt die
nächste Fläche bis 14 px Abstand.

Ein Rechtsklick auf einen Feldspieler im Video SHALL ein Menü mit den Kadernummern seiner
Mannschaft aus `match.json` öffnen. Die aktuelle Nummer ist in den Farben der Nummern-Chips hervorgehoben
(Heim schwarz auf gelb, Gast weiß auf schwarz). Dasselbe gilt für die gewählte Person in der
Spielerauswahl der Kopfzeile. Der Klick, der das Menü öffnet, schließt es nicht. Fehlt der Kader,
SHALL das Menü die Nummern zeigen, die im Lauf vorkommen.

Nach der Wahl von N SHALL der Viewer drei Dinge tun:
- Den Weg ab der geklickten Stelle vorwärts und rückwärts auf N setzen, solange er die
  Nummer der geklickten Stelle trägt und höchstens 1 s fehlt.
- N in diesen Frames von anderen Wegen der Mannschaft entfernen.
- Den Eintrag in `number_edits.json` speichern. Ein Eintrag desselben Wegs innerhalb von
  0,5 s wird dabei ersetzt.

Beim Laden SHALL der Viewer alle Einträge so anwenden. „Entfernen“ SHALL den Eintrag an
dieser Stelle löschen. Er wirkt nach erneutem Laden.

#### Scenario: Unbekannten Spieler benennen
- **WHEN** man einen Gast-Spieler ohne Nummer rechts anklickt und 77 wählt
- **THEN** trägt sein Weg sofort die 77, das Spotlight folgt ihm als #77, und nach Neustart des Viewers ist es noch so
