# Spec Delta

## ADDED Requirements

### Requirement: Wurfposition von Hand hat Vorrang
Hat eine Torszene in `scene_edits.json` einen Werfer von Hand mit Position, SHALL `hb scenes`
diese Position vor allen anderen Quellen verwenden, mit `shot.source` hand. Zone und Kategorie
SHALL aus ihr folgen.

#### Scenario: Hand vor shots.json
- **WHEN** für ein Tor sowohl shots.json einen Abwurfpunkt als auch scene_edits.json eine Position von Hand enthält
- **THEN** hat die Szene die Position von Hand und `shot.source` hand

### Requirement: Position aus goals.json nur zum passenden Moment
`hb scenes` SHALL die Position des Bericht-Schützen aus `goals.json` nur verwenden, wenn der
Wurfzeitpunkt dort höchstens 1 s vom Moment der Szene abweicht. Sonst SHALL `shot` ohne
Position bestehen.

#### Scenario: Verschobenes Tor vor neuer Torsuche
- **WHEN** ein Tor von Hand an eine neue Stelle verschoben ist und `goals.json` noch den alten Wurfzeitpunkt enthält
- **THEN** hat die Szene keine Position aus `goals.json`, und `shot` besteht ohne Position

### Requirement: Werfer eines Tors von Hand
Bei einer Torszene am Abspielkopf (automatisch oder eigen) SHALL das Rechtsklick-Menü eines
Spielers der angreifenden Mannschaft „Werfer (Tor)“ anbieten. Die Auswahl SHALL Nummer und
Position des Spielers in diesem Moment als Werfer und Wurfposition setzen, mit `source` hand.
Zone und Titel SHALL sich anpassen. Der Wert SHALL sofort in `scene_edits.json` und
`scenes.json` stehen.

#### Scenario: Werfer setzen
- **WHEN** der Nutzer in der Szene „Tor Heim #34 · 1:0“ beim Absprung auf #34 rechtsklickt und „Werfer (Tor)“ wählt
- **THEN** hat die Szene eine Wurfposition mit `source` hand, und das Wurfbild zeigt den Punkt in der passenden Zone
