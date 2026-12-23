# m2-analysis Specification

## Purpose
Liefert ein Paket, mit dem die Analyse auf einem Apple-Silicon-Rechner (M2) läuft: `hb`, Anleitung und ein kalibrierter Beispiel-Run.

## Requirements

### Requirement: Paket mit Run
Das System SHALL mit `make m2-dist` ein Paket bauen, das `hb` für Apple Silicon, die Anleitung
und den kalibrierten Leonberg-Run mit den Handbeschriftungen enthält.

#### Scenario: Paket bauen
- **WHEN** `runs/leonberg-2026-09-20-h1` vorliegt und `make m2-dist` läuft
- **THEN** entsteht `dist/hb-m2.tar.gz` mit `hb`, `M2.md` und dem Run
