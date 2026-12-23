# Spec Delta

## MODIFIED Requirements

### Requirement: Matrix im Viewer
Die Auswertung SHALL einen Reiter „Matrix“ bieten. Er zeigt je Angriffsart (Positionsangriff, Konter,
2. Welle, Überzahl, Unterzahl) einen Trichter: Angriffe, davon mit Abschluss (Tor, Fehlwurf, 7m), davon
Tor, dazu die Effizienz (Tore je Angriff) beider Teams. Ein Angriff in Über- oder Unterzahl SHALL in
deren Spalte zählen, sonst in der seiner Art. Verworfene Angriffe SHALL nicht zählen.

#### Scenario: Zellen des Testlaufs
- **WHEN** der Nutzer im Leonberg-Lauf die Matrix für Heim öffnet
- **THEN** zeigt der Trichter Positionsangriff 2 Tore

### Requirement: Von der Zelle zu den Szenen
Ein Klick auf eine Zahl des Trichters oder der Fehlerart SHALL die Szenenliste auf genau diese Angriffe
beschränken, zum Video wechseln und einen Chip mit der Auswahl zeigen. Ein Klick auf den Chip SHALL die
Auswahl aufheben. J/K SHALL innerhalb der Auswahl springen.

#### Scenario: Zelle anklicken
- **WHEN** der Nutzer bei Positionsangriff Heim auf „Tor“ klickt
- **THEN** zeigt die Liste nur diese Angriffe, und K springt zum nächsten von ihnen

## ADDED Requirements

### Requirement: Fehlerart je Angriffsart
Unter jedem Trichter SHALL die Fehlerart der Angriffe ohne Tor stehen: Fehlwurf, Techn. Fehler,
Stürmerfoul, 7m raus, 2 min raus, nicht markiert. Die Fehlerart SHALL aus dem Ergebnis des Angriffs bzw.
dem markierten Ballverlust im Angriff kommen.

#### Scenario: Fehlerart
- **WHEN** ein Positionsangriff ohne Tor einen als Fehlwurf markierten Ballverlust enthält
- **THEN** zählt er unter Positionsangriff bei „Fehlwurf“

