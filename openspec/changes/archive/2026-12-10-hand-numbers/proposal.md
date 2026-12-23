# Proposal

## Why

Manche Spieler zeigen der Kamera nie ihren Rücken. Der Bericht-Anker hilft nur bei
Torschützen. Wer nie trifft, bleibt ohne Nummer, und eine falsch gelesene Nummer lässt sich
bisher nicht korrigieren. Wer das Video sieht, erkennt den Spieler oft sofort an Position
und Laufweg.

## What Changes

- **Viewer:** Rechtsklick auf einen Feldspieler öffnet die Kaderliste seiner Mannschaft
  (aus `match.json`). Die gewählte Nummer gilt sofort für diesen Weg, solange er dieselbe
  Nummer trug wie an der geklickten Stelle. Dieselbe Nummer verschwindet in dieser Zeit von
  anderen Wegen der Mannschaft. Die Wahl wird in `number_edits.json` gespeichert
  (Mannschaft, Nummer, Zeit, Feldposition, Weg) und beim nächsten Öffnen wieder angewandt.
  „Entfernen“ löscht eine Handkorrektur an dieser Stelle.
- **`hb players`:** liest `number_edits.json`. Je Eintrag wird der Weg der Mannschaft
  gesucht, der zu dieser Zeit am nächsten an der Position steht (höchstens 1,5 m). Er
  bekommt dort eine Handlesung. Das Wegstück mit Handlesung trägt die Nummer fest: Die
  Zuordnung ändert sie nicht und gibt sie dort keinem anderen Stück. Über das Aussehen geht
  sie wie eine Anker-Nummer weiter. Eine Zeile je Eintrag meldet das Ergebnis.

## Capabilities

### New Capabilities
(keine)

### Modified Capabilities
- `player-identity`: Handkorrekturen als feste Nummern.
- `player-overlay`: Nummer per Rechtsklick setzen.

## Impact

- `internal/identity`: `NReading.Hand`, feste Stücke in `AssignGlobal`.
- `internal/players/hand.go` (neu): `number_edits.json` lesen, Lesungen setzen.
- `spielzug`: Kader laden, Menü, Speichern, Anwenden auf die geladenen Wege.
- Die Datei enthält nur Nummern und Positionen, keine Namen.
