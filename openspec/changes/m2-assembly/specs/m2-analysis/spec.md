# Spec Delta

## Purpose

Führt die Spiel-Analyse (Spieler, Schiedsrichter, Nummern, Wege, Ball, Ballbesitz,
Visualisierung) auf einem Mac mit Apple Silicon als eine einzige ausführbare Datei aus und
misst dabei die Laufzeit jedes Schritts.

## ADDED Requirements

### Requirement: Eine ausführbare Datei
Das System SHALL für Apple Silicon als eine einzige ausführbare Datei geliefert werden, die
außer macOS (ab 14) nichts Vorinstalliertes braucht. Modelle SHALL die Datei auf Befehl
selbst herunterladen und mit Prüfsumme sichern. Ein Selbsttest SHALL melden, ob Modelle, GPU
und Ballerkennung funktionieren, und die Zeit je Bild der Ballerkennung messen.

#### Scenario: Erster Start
- **WHEN** der Nutzer die Datei auf einen M2 kopiert und `hb setup`, dann `hb doctor` startet
- **THEN** werden die Modelle geladen und der Selbsttest meldet Erfolg und die Zeit je Bild

### Requirement: Ballerkennung
Das System SHALL den Ball mit einem Textprompt-Segmentierungsmodell auf jedem n-ten Frame
suchen und nur Funde über einer Sicherheitsschwelle als Ballposition speichern.

#### Scenario: Freier Ball
- **WHEN** der Ball frei auf dem Feld liegt oder fliegt
- **THEN** liegt die gemeldete Ballposition höchstens 10 px vom Ballmittelpunkt entfernt

### Requirement: Ballbesitz je Sekunde
Das System SHALL für jede Sekunde des Spiels den Ballort angeben (Ballhalter oder freier Ball)
und – wenn eine Handbeschriftung vorliegt – den Anteil richtiger Sekunden melden.

#### Scenario: Ball zwischen zwei Funden beim selben Spieler
- **WHEN** der Ball in zwei Funden im Abstand von 2 s jeweils bei demselben Spieler ist
- **THEN** gilt dieser Spieler für die Zeit dazwischen als Ballhalter

### Requirement: Laufzeit je Schritt
Das System SHALL die Analyse als eine Kette ausführen und für jeden Schritt die Rechenzeit
sowie die Videolänge melden und in `timings.json` im Run speichern.

#### Scenario: Gesamtlauf
- **WHEN** der Nutzer `hb analyze` für einen kalibrierten Run startet
- **THEN** zeigt die Ausgabe am Ende je Schritt die Zeit und das Verhältnis zur Videolänge

### Requirement: Visualisierung
Das System SHALL das Ergebnis als Video mit Spielern (Mannschaft, Nummer, Schiedsrichter),
Laufwegen, Ball, Ballhalter und Feldskizze ausgeben.

#### Scenario: Ballhalter sichtbar
- **WHEN** ein Spieler zu einem Zeitpunkt den Ball hat
- **THEN** ist er im Video hervorgehoben und der Ball an seiner Position markiert
