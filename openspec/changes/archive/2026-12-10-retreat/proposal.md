# Proposal

## Why

Stufe 5 im Entwurf nennt den „zu späten Rückzug“ als Muster. Bisher fehlte der Zeitpunkt des
Ballverlusts. Die Machbarkeitsmessung auf Leonberg 0–300 s zeigt zwei Quellen:
- **Tore:** Der Torzeitpunkt aus `goals.json` ist genau.
- **Andere Wechsel:** Alle Feldspieler machen gemeinsam kehrt. Bei 90,5 s stimmt das mit dem
  Bild überein: Der Gast-Torwart hat den Ball, alle laufen zurück.

`possession.csv` taugt dafür nicht: Bei 25 s meldet sie Gast-Besitz, obwohl Heim bis zum Tor bei
35 s angreift.

Gemessen bis 5 von 6 Feldspielern in der eigenen Hälfte sind, braucht eine Mannschaft 1,9 bis
4,5 s. Einzelne Spieler brauchen bis 7,9 s. Die Kamera folgt dem Ball, wer hinten bleibt, ist
oft außer Bild. Ein Spieler zählt deshalb nur als „zu spät“, wenn er tatsächlich noch in der
gegnerischen Hälfte zu sehen ist.

## What Changes

- **Ballverlust:**
  - Jedes Tor mit Torzeitpunkt (auch 7m-Tore). Die Mannschaft, die getroffen hat, muss zurück.
  - Jeder Wechsel der Angriffsphase ohne Tor. Der Moment ist das gemeinsame Kehrtmachen: Der
    Schwerpunkt aller Feldspieler läuft schneller als 1,2 m/s zur Hälfte der Mannschaft, die
    den Ball verloren hat, beginnend höchstens 12 s vor dem Phasenwechsel.
  - Sind beim Ballverlust weniger als zwei Spieler dieser Mannschaft in der gegnerischen Hälfte,
    gibt es keinen Rückzug zu messen.
- **Messung je Ballverlust, über 12 s:**
  - Mannschaft: Sekunden, bis höchstens ein sichtbarer Feldspieler in der gegnerischen Hälfte
    ist, bei mindestens vier sichtbaren.
  - Spieler mit Nummer, die beim Ballverlust in der gegnerischen Hälfte standen: wie lange sie
    danach noch dort zu sehen sind. Ab 6 s gilt der Rückzug als zu spät.
- **`hb scenes`:** Je Ballverlust eine Szene „Rückzug“. Der Titel nennt die Zeit der
  Mannschaft und gegebenenfalls die späten Spieler. Szenen mit spätem Spieler sind zu prüfen.
- **`hb stats`:** schreibt `stats/retreat.csv`, eine Zeile je Ballverlust.
- **Viewer:** Filter-Chip „Rückzug“.

## Capabilities

### New Capabilities
(keine)

### Modified Capabilities
- `pattern-suggestions`: Rückzug als Szene mit Messwert.

## Impact

- `internal/patterns/retreat.go` (neu), `internal/scenes`, `internal/stats`, `spielzug/src`
  (`model.rs`, `theme.rs`).
- `hb scenes` und `hb stats` lesen dafür zusätzlich `goals.json` und `phases.json`, sofern
  vorhanden.
