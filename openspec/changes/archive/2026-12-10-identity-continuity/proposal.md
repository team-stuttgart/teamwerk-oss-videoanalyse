# Proposal

## Why

Stufe 5 („Muster“: Kreuzen, 1:1, zu später Rückzug) braucht Spieler, die über die Zeit
dieselbe Person bleiben. Die globale Nummernzuordnung (`number-coverage`) stimmt an den
Handlabels zu 96 %. Trotzdem springt eine Nummer immer wieder kurz auf ein fremdes Wegstück.
Am Testlauf (0–300 s) gibt es 418 Sprünge schneller als 15 m/s, 356 davon sind Flackern von
Ø 0,6 s. Ein Muster wie „zwei Angreifer kreuzen“ sieht dann vor allem diese Sprünge.

## What Changes

- **Kontinuität je Identität** nach der globalen Zuordnung in `hb players`:
  - Je (Team, Nummer) werden die Wegstücke mit dieser Nummer zeitlich geordnet.
  - Gesucht wird die Kette mit der größten Gesamtdauer, in der jeder Übergang mit
    Laufgeschwindigkeit erreichbar ist (höchstens 9 m/s plus 1 m) und sich keine Stücke
    überlappen.
  - Stücke außerhalb dieser Kette verlieren die Nummer, wenn sie höchstens 1 s lang sind.
  - Längere Stücke bleiben, weil sie häufiger richtig sind als falsch (Vorstudie).
- `hb players` meldet die Zahl der entfernten Stücke. Der Qualitätsbericht (`MeasureNumbers`)
  meldet zusätzlich die Identitätssprünge je Minute.

## Capabilities

### New Capabilities
(keine)

### Modified Capabilities
- `player-identity`: Eine Rückennummer springt nicht mehr kurz auf unerreichbare Wegstücke.

## Impact

- `internal/identity` (neue Funktion `Continuity`), `internal/players` (Aufruf, Bericht).
- `tracks.csv` und alles, was darauf aufbaut, zeigt weniger Sprünge: Spotlight, Laufwerte,
  Formation, Muster.
- Die Abdeckung sinkt am Testlauf von 90,1 auf etwa 87 %, die Trefferquote an den
  Handlabels bleibt gleich.
