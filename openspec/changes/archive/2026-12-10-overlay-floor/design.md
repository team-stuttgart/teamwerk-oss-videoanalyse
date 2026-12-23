# Design

## Context

Messung am Testlauf (0–120 s): Unruhe des Ringmittelpunkts als zweite Differenz in Pixeln,
Abstand zum gemessenen Fußpunkt.

| Variante | Unruhe Median / p90 | Abstand zum Fuß Median / p90 |
|---|---|---|
| gemessener Fußpunkt (bisher) | 1,84 / 7,95 px | 0 |
| Projektion x_smooth | 0,11 / 0,61 px | 3,4 / 11,3 px |
| Projektion + Versatz-Median ±1 s | 0,20 / 0,97 px | 2,9 / 9,6 px |

## Decisions

- **Projektion + Versatz-Median ±1 s:** 9-mal ruhiger als bisher. Gegenüber der reinen
  Projektion gleicht sie einen festen Versatz je Weg aus (Kalibrierung, Feldrand). ±0,5 s
  folgt dem Fuß enger, zittert aber stärker (0,28 px). ±2 s ändert kaum noch etwas.
- **Silhouette als Rechteck:**
  - Ohne Segmentierung ist das die einfachste Form, die Beine und Rumpf abdeckt.
  - Die Breite 0,44 m (Schultern) ist schmaler als der Ring (0,9 m). Die Ringseiten bleiben
    sichtbar, wie bei echten Beinen.
  - Tiefe ist der Abstand entlang der Blickachse; Punkte innerhalb von 5 cm gelten als
    gleich tief.
- **Sichtbare Abschnitte:** Ring (32 Punkte) und Laufweg werden in sichtbare Abschnitte
  zerlegt. Beim geschlossenen Ring beginnt die Zerlegung hinter einem verdeckten Punkt,
  damit ein Abschnitt nicht am Übergang zerfällt.

## Risks / Trade-offs

- [Verbleibender Versatz von einigen Pixeln, z. B. bei Verdeckung durch das Geländer] → Die
  Erkennung selbst ist dort ungenau. Der Ring ist jetzt ruhig statt springend.
- [Rechteck statt Körperform] → An Armen und zwischen den Beinen ist die Verdeckung grob.
