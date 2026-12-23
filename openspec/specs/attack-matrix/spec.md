# attack-matrix Specification

## Purpose
Angriffe nach Art und Ergebnis zählen, die Zählung als Matrix zeigen und von jeder Zelle zu den
Szenen und in den Export kommen.

## Requirements

### Requirement: Angriffsart
`hb scenes` SHALL jeder Angriffs-Szene genau eine Art als Kategorie geben. Sei d die Zeit vom
Beginn des Angriffs bis zum Abschluss: der Anker des Ergebnisses (Tor, 7m, Strafe), sonst das
Ende des Angriffs. Die Art SHALL `konter` sein bei d ≤ 8 s, `zweite_welle` bei d ≤ 15 s, sonst
`positionsangriff`. Bei einem 7m als Ergebnis SHALL sie immer `positionsangriff` sein. Beginnt
der Angriff in einer Überzahl-Szene, SHALL zusätzlich `ueberzahl` (Angreifer in Überzahl) oder
`unterzahl` gesetzt sein.

#### Scenario: Schneller Gegenstoß
- **WHEN** ein Angriff bei 100 s beginnt und das Tor bei 106 s fällt
- **THEN** hat die Szene die Kategorie `konter`

#### Scenario: Unterzahl
- **WHEN** Heim eine Zeitstrafe hat (Überzahl Gast) und ein Angriff Heim in dieser Zeit beginnt
- **THEN** hat die Szene die Kategorien `positionsangriff` (bzw. die Art) und `unterzahl`

#### Scenario: Testlauf
- **WHEN** `hb scenes` auf dem Leonberg-Lauf läuft
- **THEN** sind die drei Angriffe mit Feldtor Positionsangriffe (21 s, 31 s und 41 s bis zum Tor)

### Requirement: Export nach Kategorie und Ergebnis
`hb clips` SHALL die Filter `--kategorie` und `--ergebnis` bieten. Innerhalb eines Filters gilt
ODER, zwischen den Filtern UND, wie bei den anderen Filtern. Der Dateiname SHALL die Werte
enthalten.

#### Scenario: Tore aus Positionsangriffen
- **WHEN** der Nutzer `hb clips --kind angriff --side heim --kategorie positionsangriff --ergebnis tor` ausführt
- **THEN** enthält `clips/angriff_heim_positionsangriff_tor.mp4` die Heim-Angriffe mit Tor, je ein Kapitel

### Requirement: Matrix im Viewer
Der Viewer SHALL einen Reiter „Matrix“ bieten. Er zeigt je Team die Kennzahlen (Angriffe,
Anteil mit Tor, mittlere Dauer, Konter) und die Matrix mit den Zeilen Positionsangriff, Konter,
2. Welle, Überzahl, Unterzahl und den Spalten Tor, 7m, 2 min, ohne Tor. Ein Angriff in Über- oder
Unterzahl SHALL in deren Zeile zählen, sonst in der Zeile seiner Art. Verworfene Angriffe SHALL
nicht zählen.

#### Scenario: Zellen des Testlaufs
- **WHEN** der Nutzer im Leonberg-Lauf den Reiter „Matrix“ für Heim öffnet
- **THEN** steht in „Positionsangriff × Tor“ eine 2

### Requirement: Von der Zelle zu den Szenen
Ein Klick auf eine Zelle mit Angriffen SHALL die Szenenliste auf genau diese Angriffe
beschränken, zum Reiter „Szenen“ wechseln und einen Chip mit der Auswahl zeigen. Ein Klick auf
den Chip SHALL die Auswahl aufheben. J/K SHALL innerhalb der Auswahl springen.

#### Scenario: Zelle anklicken
- **WHEN** der Nutzer auf „Positionsangriff × Tor“ (Heim) klickt
- **THEN** zeigt die Liste nur diese Angriffe, und K springt zum nächsten von ihnen
