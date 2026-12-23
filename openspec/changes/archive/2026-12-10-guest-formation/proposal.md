# Proposal

## Why

Die Gast-Abwehr bekam fast immer „andere“. Die Einteilung zählte Spieler mit festen Tiefen:
über 2,5 m vor der 6-m-Linie hieß vorgezogen. Der Gast steht aber insgesamt vor: Seine erste
Linie liegt 0,9–1,7 m vor der 6-m-Linie, bei Heim sind es 0,2–0,4 m. Mit festen Schwellen
zerfällt so eine Linie in zwei Linien.

Weitere Merkmale trennen nicht. Nähe zum Gegenspieler, feste Paare und Tiefe, die dem
Gegenspieler folgt, sind bei Heim und Gast ähnlich. Eine Manndeckung lässt sich daher nicht
belegen.

Die Liste der Formen richtet sich nach den üblichen Abwehrsystemen (wie in Videocoach):
6:0, 5:1, 4:2, 3:3, 3:2:1, 1:5.

## What Changes

- **Je Moment mit sechs Abwehrspielern** bis 10 m vor der 6-m-Linie werden die Spieler nach
  Tiefe sortiert. Wo zwei Nachbarn mehr als 1,3 m auseinander stehen, beginnt eine neue Linie.
  Die Zahl der Spieler je Linie, vom Tor aus gezählt, ergibt die Form, z. B. 5-1 → 5:1.
- **Je Phase** gilt die häufigste Form, wenn sie in mindestens 30 % der Momente vorkommt,
  sonst „andere“. Bei weniger als 30 solchen Momenten bleibt die bisherige Einteilung nach
  Tiefen.
- **Neue Spalten in `formations.csv`:**
  - `share`: Anteil der Momente mit dieser Form.
  - `front_m`: vorderster Abwehrspieler vor der 6-m-Linie, im Median. Daran sieht man, ob die
    Abwehr vorgezogen steht.
  - `tip`: Nummer der Spitze bei 5:1 und 3:2:1.
- **Kategorien der Szenen:** Neben `gegen_6_0`, `gegen_5_1` und `gegen_3_2_1` gibt es jetzt
  auch `gegen_4_2`, `gegen_3_3` und `gegen_1_5`.

## Capabilities

### New Capabilities
(keine)

### Modified Capabilities
- `match-analytics`: Abwehrformation nach Linien.

## Impact

- `internal/stats/stats.go`, `internal/stats/run.go`, `internal/scenes/shots.go`.
