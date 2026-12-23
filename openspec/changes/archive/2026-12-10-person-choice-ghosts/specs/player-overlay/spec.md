# Spec Delta

## ADDED Requirements

### Requirement: Gewählte Person
Spotlight und Laufweg SHALL sich nur auf eine gewählte Person beziehen. Gewählt wird über
die Spielerauswahl, `--player` oder per Klick auf die Person im Video. Ohne Wahl SHALL kein
Spotlight und kein Laufweg erscheinen. Ein Klick auf die gewählte Person SHALL die Wahl
aufheben. Ein Klick ohne Person SHALL das Video starten oder anhalten.

#### Scenario: Klick wählt
- **WHEN** man im Video auf Gast #32 klickt
- **THEN** ist Gast #32 gewählt, mit Spotlight und Laufweg, und die Spielerauswahl zeigt Gast #32

#### Scenario: Person ohne Nummer
- **WHEN** man auf eine Person ohne Nummer klickt
- **THEN** folgen Spotlight und Laufweg ihrem Weg, der Chip zeigt „?“

#### Scenario: Keine Wahl
- **WHEN** eine Szene läuft und niemand gewählt ist
- **THEN** zeigt das Overlay nur Ringe und Nummern

### Requirement: Laufweg der Person
Der Laufweg SHALL der Identität (Seite, Nummer) folgen, auch über Wegwechsel. Steht die
Nummer in einem Bild auf mehreren Wegen, SHALL die Position gelten, die der vorigen am
nächsten liegt. Wo zwei Positionen weiter auseinander liegen, als ein Spieler in der Zeit
laufen kann (9 m/s + 1 m), SHALL der Laufweg unterbrochen werden.

#### Scenario: Wegwechsel
- **WHEN** #8 von Weg 1 auf Weg 3 übergeht
- **THEN** läuft der Laufweg ohne Lücke weiter

#### Scenario: Falsche Nummer weit weg
- **WHEN** die Nummer 8 kurz auf einem Weg 14 m entfernt steht
- **THEN** springt der Laufweg nicht dorthin
