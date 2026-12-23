# Proposal

## Why

Das Wurfbild kennt nur Tore, denn der Spielbericht nennt keine Fehlwürfe. Wurfquoten je Zone,
Ecke oder Torhüter sind so nicht möglich. Den Ballhalter kann das System ohne Ball nicht
bestimmen (Leonberg 0–300 s: 18 % richtig, Raten 17 %). Die Mannschaft im Ballbesitz aber schon,
wenn der Angriff am Ballverlust endet statt erst an der neuen Aufstellung.

## What Changes

- **Angriffsende am Ballverlust:** `hb phases` legt das Ende eines Angriffs auf ein Tor
  (`goals.json`) oder das gemeinsame Kehrtmachen aller Feldspieler, höchstens 8 s vor dem
  bisherigen Ende. Der Grund steht in `end_source`.
- **Mannschaftsbesitz:** `hb stats` nimmt den Ballbesitz je Mannschaft aus den Angriffsphasen.
  Leonberg: 81 von 98 beschrifteten Spielsekunden richtig (83 %, vorher 76 %; aus den
  Ballfunden höchstens 48 %).
- **Szene „Ballverlust“:** je Angriffsende ohne Tor, 7m oder Strafe.
- **Ausgang von Hand:** Im Viewer setzen W/T/F Fehlwurf, technischer Fehler oder Stürmerfoul.
  Bei einem Fehlwurf setzt der Rechtsklick auf den Werfer Nummer und Wurfposition, 1–9 die
  Ecke. `scene_edits.json` speichert es, `hb scenes` übernimmt es.
- **Wurfbild mit Fehlwürfen:** Tore/Würfe je Ecke, Zone und Abwehr; Fehlwürfe als Ring. Ein
  gewählter Spieler zeigt seine Mannschaft.
- Die Zeitanzeige unter dem Video hat eine feste Breite, damit „Pausen überspringen“ nicht
  springt.

## Impact

- Go: `internal/phases`, `internal/patterns` (`LossMoments`), `internal/stats`,
  `internal/scenes` (`losses.go`, `edits.go`).
- Viewer: `model.rs`, `app.rs`, `shotchart.rs`.
- Nicht enthalten: automatische Einordnung der Ballverluste. Dafür braucht es die Einordnungen
  von Hand als Prüfsatz und den Lauf über das ganze Video.
