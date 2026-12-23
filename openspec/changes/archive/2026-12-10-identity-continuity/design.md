# Design

## Context

- Die Nummer kommt je Wegstück aus `identity.AssignGlobal`: Lesungen, Aussehen und der
  Ausschluss gleichzeitiger Stücke.
- Es gibt keine Bedingung über die Bewegung. Hält ein falsches Stück kurz eine Nummer,
  entsteht ein Sprung über das halbe Feld.
- Vorstudie am Testlauf in Python auf `tracks.csv`, gemessen mit `gteval`:

| Variante | Sprünge | richtig (Labels / Holdout) | Abdeckung |
|---|---|---|---|
| vorher | 418 | 113/118, 51/53 | 90,1 % |
| Nachbarregel (Flackern ≤ 1 s) | 140 | 113, 51 | 87,7 % |
| Kette, verwerfen ≤ 1 s | 59 | 113, 51 | 87,2 % |
| Kette, verwerfen ≤ 2 s | 31 | 112, 51 | 86,0 % |
| Kette, alles verwerfen | 0 | 101, 47 | 76,4 % |

## Decisions

**Kette größter Dauer (dynamische Programmierung).**
- Je Identität werden die Stücke nach Start sortiert.
- dp[j] = Dauer(j) + max dp[i] über alle Vorgänger i, die vor j enden und von denen aus j
  erreichbar ist.
- Rückverfolgung vom besten Ende. Aufwand O(n²) je Identität, n im Testlauf etwa 100.
- Vorgänger, die mehr als 30 s zurückliegen, prüft die Suche nicht mehr.
- Gegenüber der Nachbarregel erfasst das auch Flackern zwischen zwei kurzen Stücken und
  Überlappungen.

**Nur kurze Stücke verwerfen (≤ 1 s).**
- Lange Stücke außerhalb der Kette sind oft eine zweite, richtige Phase des Spielers:
  Wechsel, Wiedereintritt nach Verdeckung, Kalibrierfehler am Bildrand.
- Sie zu verwerfen kostet richtige Nummern (siehe Tabelle).
- 1 s ist der größte Wert ohne Verlust an den Labels.

**Erreichbarkeit:** 9 m/s (Sprint im Jugendhandball) mal Zeitabstand plus 1 m für das
Positionsrauschen. Die Punkte sind die Rohpositionen, die `AssignGlobal` bekommt.

**Ort:** eine eigene Funktion `identity.Continuity(tracks, res, cfg)`, aufgerufen in `players`
direkt nach `AssignGlobal`. So bleibt die Zuordnung testbar wie bisher, und die Kontinuität
hat eigene Tests.

## Risks / Trade-offs

- [Abdeckung sinkt um ~3 Punkte] → Die entfernten Positionen waren überwiegend falsch. Für
  Muster und Spotlight ist eine Lücke besser als ein Sprung.
- [Wenige Labels (171 Positionen)] → Die Trefferquote misst grob. Die Sprünge sind das
  feinere Maß und gehen in den Bericht.
