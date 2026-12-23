# Spec Delta

## ADDED Requirements

### Requirement: Bereich ziehen für eine neue Szene
Zieht der Nutzer auf der Zeitleiste in den Szenenbahnen über eine freie Stelle, SHALL der Viewer den
gezogenen Bereich als markierten Bereich (I/O) zeigen und beim Loslassen das Fenster „Neue Szene“ mit
diesem Bereich öffnen. Das Fenster SHALL über dem Bereich stehen und darf das Video überdecken.
Ein Klick ohne Ziehen SHALL an die Stelle springen.

#### Scenario: Bereich ziehen
- **WHEN** der Nutzer in der Lupe der Zeitleiste von 600 s bis 612 s über freie Fläche zieht und loslässt
- **THEN** öffnet sich „Neue Szene“ über diesem Bereich mit Beginn 600 s und Ende 612 s

### Requirement: Szene ziehen und kürzen
Zieht der Nutzer einen Szenenblock, SHALL die Szene um die gezogene Zeit verschoben werden, Beginn,
Moment und Ende gemeinsam. Zieht er den linken oder rechten Rand eines Blocks, SHALL sich nur Beginn
bzw. Ende ändern, mindestens die kürzeste Szenendauer bleibt. Während des Ziehens SHALL der Maßstab der
Zeitleiste stehen bleiben. Die Änderung SHALL wie jede Bearbeitung in `scene_edits.json` landen.
Der Mauszeiger SHALL über Rändern einen Größen-, über Blöcken einen Greif-Zeiger zeigen.

#### Scenario: Szene verschieben
- **WHEN** der Nutzer den Block „Ballverlust Gast“ (587–598 s) um 3 s nach rechts zieht
- **THEN** liegt die Szene bei 590–601 s und bleibt nach `hb scenes` dort

#### Scenario: Ende kürzen
- **WHEN** der Nutzer den rechten Rand desselben Blocks auf 595 s zieht
- **THEN** endet die Szene bei 595 s, Beginn und Moment bleiben

### Requirement: Doppelklick öffnet die Szene
Ein Doppelklick auf einen Szenenblock SHALL das Fenster „Szene bearbeiten“ für diese Szene öffnen,
über dem Block. Ein einfacher Klick auf einen Block SHALL die Szene wählen und an ihren Beginn springen.

#### Scenario: Doppelklick
- **WHEN** der Nutzer auf den Block einer Torszene doppelklickt
- **THEN** öffnet sich „Szene bearbeiten“ mit Art Tor und den Zeiten der Szene

### Requirement: Fehlerart im Fenster
Hat die Szene im Fenster die Art Ballverlust, SHALL das Fenster die Fehlerart bieten: Fehlwurf,
Technischer Fehler, Stürmerfoul oder keine. Die Wahl SHALL dasselbe bewirken wie die Tasten W, T, F.

#### Scenario: Technischer Fehler beim Taggen
- **WHEN** der Nutzer eine neue Szene Ballverlust Heim mit Fehlerart „Technischer Fehler“ anlegt
- **THEN** zählt sie in der Auswertung als technischer Fehler von Heim
