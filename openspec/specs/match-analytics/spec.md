# match-analytics Specification

## Purpose
Leitet aus den Wegen der Spieler und des Balls Kennzahlen eines Spiels ab: Ballbesitz, Abwehrformationen und weitere Statistik in `stats/`.

## Requirements

### Requirement: Ballbesitz aus dem Ballort je Zeitpunkt
Das System SHALL Ballbesitz, Ballkontakte, Pässe und Ballverluste aus `possession.csv`
(Ballhalter je Zeitpunkt aus `hb possession`) berechnen, wenn die Datei vorliegt, und nur
sonst aus `ball.csv` und `flights.json`. Ohne Ballflüge SHALL ein Wechsel des Halters zwischen
zwei Wegen als Ballwechsel gelten, Halter unter 0,4 s nicht.

#### Scenario: Gesamtlauf
- **WHEN** `hb analyze` durchgelaufen ist (ohne `hb ball`)
- **THEN** meldet `hb stats` Ballbesitz je Mannschaft, Pässe und Ballverluste aus `possession.csv`

#### Scenario: Kurzer Halter
- **WHEN** der Halter für 0,2 s zu einem Nachbarn springt und zurück
- **THEN** zählt das weder als Pass noch als Ballverlust

### Requirement: Abwehrformation nach Linien
`hb stats` SHALL je Abwehrphase die Form aus den Momenten bestimmen, in denen genau sechs
Abwehrspieler der Mannschaft bis 10 m vor der 6-m-Linie stehen. In jedem solchen Moment SHALL
der Ablauf so sein:
- Die Spieler werden nach ihrem Abstand vor der 6-m-Linie sortiert.
- Wo zwei Nachbarn mehr als 1,3 m auseinander liegen, beginnt eine neue Linie.
- Die Zahl der Spieler je Linie, vom Tor aus, ergibt die Form: 6 → 6:0, 5-1 → 5:1, 4-2 → 4:2,
  3-3 → 3:3, 3-2-1 → 3:2:1, 1-5 → 1:5. Andere Aufteilungen haben keine Form.

Die Phase SHALL die häufigste Form erhalten, wenn diese in mindestens 30 % der Momente gilt,
sonst „andere“. Bei weniger als 30 Momenten SHALL die bisherige Einteilung nach Tiefen gelten.

`formations.csv` SHALL zusätzlich drei Spalten enthalten:
- `share`: Anteil der Momente mit der gewählten Form.
- `front_m`: Median des vordersten Abwehrspielers vor der 6-m-Linie.
- `tip`: bei 5:1 und 3:2:1 die häufigste Nummer des einzelnen vordersten Spielers.

#### Scenario: Vorgezogene 5:1
- **WHEN** fünf Gast-Abwehrspieler 1–2,5 m vor der 6-m-Linie stehen und #77 4,5 m vor der 6-m-Linie
- **THEN** ist die Phase 5:1 mit `tip` 77, obwohl die erste Linie nicht an der 6-m-Linie steht

#### Scenario: Flache 6:0
- **WHEN** alle sechs Heim-Abwehrspieler höchstens 2 m vor der 6-m-Linie stehen, ohne Lücke über 1,3 m
- **THEN** ist die Phase 6:0
