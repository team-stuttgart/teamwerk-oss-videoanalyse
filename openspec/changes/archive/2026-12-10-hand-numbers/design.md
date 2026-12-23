# Design

## Datei

`number_edits.json` im Run, geschrieben vom Viewer:

```json
{"format_version": 1, "labels": [{"side": "gast", "number": 77, "time_s": 270.0, "x": 5.1, "y": 7.6, "track": 74}]}
```

Der Weg wird beim Einlesen über die Position gesucht, nicht über die Weg-Nummer: Diese kann
sich ändern, wenn `hb players` mit anderen Einstellungen läuft. `track` dient nur dem Viewer.

## Feste Stücke

Eine Handlesung (`NReading.Hand`) macht das Stück der globalen Zuordnung, das sie enthält,
fest. Liegt sie zwischen zwei Stücken, gilt das zeitlich nächste Stück des Wegs innerhalb
von 1 s.
- Die Kosten jeder anderen Nummer für ein festes Stück sind unendlich. Damit verdrängt es
  auch kein anderes Stück.
- Die Konfliktauflösung beim Start beginnt mit den festen Stücken.
- Hand-Nummern stehen immer in der Nummernliste der Mannschaft, auch ohne die sonst nötige
  Lesungsmenge.
- Ohne Kamera-Lesung gelten sie wie Anker-Nummern: Sie gehen nur an deutlich ähnliche Stücke
  und nehmen nicht an der Ausschluss-Zuordnung teil.

## Viewer

Die Wege liegen in `Arc<Tracks>`. Eine Korrektur klont die Wege (`Arc::make_mut`) und
schreibt die Nummern im Speicher um, wie im Spec beschrieben. Das ist eine Vorschau: Die
saubere Aufteilung in Stücke macht erst `hb players`.
