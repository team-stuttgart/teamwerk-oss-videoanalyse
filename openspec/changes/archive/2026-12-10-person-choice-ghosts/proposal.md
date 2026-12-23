# Proposal

## Why

Rückmeldung zum Overlay:
- Laufweg und Spotlight müssen sich immer auf eine Person beziehen, die man wählen kann.
  Bisher sprang das Spotlight ohne Wahl auf den ersten Spieler der Szene. Der Laufweg hing
  an der Track-Nummer und wechselte mit ihr die Person.
- Zwischendurch erscheinen Geisterkreise. Sicher erkannte Personen verschwinden nicht bei
  Kreuzungen und erscheinen nicht für Sekundenbruchteile.

Messung am Testlauf (123 Wege):
- 26 Wege sind kürzer als 1,5 s. Davon sind 3 echte Brücken (Spieler kurz verdeckt). Die
  übrigen sind zweite Kästen auf einer Person, Einzelblitze oder kurze An- und Ausläufe.
- Zwei lange Wege sind Erwachsene, die an der fernen Seitenlinie stehen. Ihr dunkles Shirt
  gilt als Gast; einer bekam sogar eine Nummer.
- In 153 Lücken unter 1 s fehlt mitten in einem Weg die Nummer, mit derselben Nummer davor
  und danach. Im Overlay flackert sie.

## What Changes

- **Person wählen (Viewer):**
  - Klick auf eine Person im Video wählt sie, ein Klick auf die gewählte hebt die Wahl auf.
    Ein Klick daneben startet oder stoppt das Video wie bisher.
  - Ein Spieler mit Nummer wird gewählt wie in der Spielerauswahl. Ein Weg ohne Nummer wird
    über den Weg verfolgt.
  - Spotlight und Laufweg nur für die gewählte Person, keine automatische Wahl mehr.
- **Laufweg der Person:** Der Laufweg folgt der Identität (Seite, Nummer) über Wegwechsel
  hinweg. Steht eine Nummer auf zwei Wegen, gilt der nähere. Bei unplausiblen Sprüngen
  (schneller als 9 m/s + 1 m) wird er unterbrochen.
- **Geister (`hb players`):**
  - Wege unter 1,5 s fallen weg, außer sie überbrücken zwei andere Wege.
  - Wege auf einer anderen Person (Median-Abstand unter 0,8 m) fallen immer weg.
  - Stehende am Rand fallen weg: mindestens 5 s, 90 % an oder hinter der Seitenlinie,
    kaum Bewegung. Ausgenommen sind Schiedsrichter und Torhüter.
- **Nummer halten:** Fehlt die Nummer in einem Weg kürzer als 1 s zwischen gleichen
  Nummern, gilt sie weiter.

## Capabilities

### New Capabilities
(keine)

### Modified Capabilities
- `player-overlay`: Person wählen, Laufweg der Person.
- `player-tracking`: Geister entfernen, Nummer halten.

## Impact

- Viewer: `tracks.rs` (`Who`, `row_of`, `person_trail`), `overlay.rs` (`Hit`, `Drawn`),
  `app.rs` (Klick, gewählte Person).
- `hb players`: neue Datei `internal/players/ghosts.go`. `tracks.csv` und `jerseys.json`
  ändern sich, ebenso alles danach (`hb stats`, `hb scenes`).
