# Proposal

## Why

Stufe 4 im Entwurf („Würfe“): Wurfbild für Schützen und Torhüter und „Tore gegen 6:0 vs. 5:1“,
ohne dass jemand Wurfpositionen tippt. Ein Teil der Daten liegt schon im Run:
- `goals.json` kennt den Bericht-Schützen auf seinem Weg und seine Position beim Wurf.
- `stats/formations.csv` kennt die Abwehrformation je Abwehrphase.
- `shots.json` (`hb shots`) enthält, falls erfasst, Abwurf- und Treffpunkt von Hand.

Am Testlauf zeigte sich:
- Die Ballflüge reichen für die Ecke im Tor nicht. Nur 7 von 157 Flügen sind bestimmt, und
  keiner davon ist ein Torwurf.
- Fehlwürfe stehen nicht im Bericht.

Diese Stufe baut deshalb das Wurfbild der **Tore**. Die Ecke kommt aus `shots.json` oder wird
im Viewer per Zifferntaste erfasst.

## What Changes

- **`hb scenes`:** Torszenen (auch 7m-Tore) erhalten einen Wurf:
  - Position auf dem Feld, aus `shots.json` oder sonst vom Weg des Bericht-Schützen in
    `goals.json`, wenn plausibel. 7m-Tore stehen am 7m-Punkt.
  - Wurfzone: 7m, kreis, aussen_links, aussen_rechts, rueckraum_links, rueckraum_mitte,
    rueckraum_rechts, fernwurf. Links und rechts gelten aus Sicht des Schützen.
  - Ecke 1–9 wie auf dem Ziffernblock (7 oben links … 3 unten rechts), aus `shots.json`.
  - Abwehrformation des verteidigenden Teams zum Wurfzeitpunkt.
  - Zone und `gegen_6_0` / `gegen_5_1` / `gegen_3_2_1` werden Kategorien der Szene. Angriffe
    erhalten die Formation des Gegners ebenfalls als Kategorie. So filtert
    `hb clips --kategorie rueckraum_links` oder `--kategorie gegen_5_1`.
- **Ecke von Hand:** Im Viewer setzen die Tasten 1–9 die Ecke der Torszene am Abspielkopf,
  0 löscht sie. Gespeichert wird in `scene_edits.json` (Feld `corner`). `hb scenes` übernimmt
  sie beim nächsten Lauf und zieht sie den Werten aus `shots.json` vor.
- Die Ebenen-Tasten des Overlays wandern auf Umschalt+1/2/3.
- **Viewer, Reiter „Wurfbild“** je Team:
  - Tor mit 3×3 Ecken und Anzahl der Tore je Ecke, dazu die Zahl der Tore ohne Ecke.
  - Halbes Feld mit einem Punkt je Tor in Zonenfarbe; ein Klick springt zur Szene.
  - Tore je Zone und Tore je gegnerischer Abwehrformation.
  - Die Spieler-Auswahl gilt auch hier und zeigt das Wurfbild eines Schützen.
  - Das Wurfbild eines Teams ist zugleich das der Gegentore des gegnerischen Torhüters.
    Der Reiter sagt das ausdrücklich.

## Capabilities

### New Capabilities
- `shot-chart`: Wurf je Tor (Position, Zone, Ecke, Abwehrformation), Ecke von Hand im
  Viewer, Wurfbild-Auswertung.

### Modified Capabilities
(keine; Erweiterung der offenen Changes `scenes-from-report` und `scene-viewer`)

## Impact

- Go: `internal/scenes` (Wurf, Zonen, Formation, Ecke aus Edits), `scenes/run.go` liest
  `shots.json` und `stats/formations.csv`.
- Viewer: `model.rs` (Wurf, Speichern der Ecke), `app.rs` (Reiter, Tasten), README.
- Keine neuen Abhängigkeiten.
- Nicht enthalten:
  - Fehlwürfe und Wurfquote; dafür braucht es Wurferkennung aus Ballflügen und Torwart-
    Paraden.
  - Wurftempo.
  - Vorschlag-Chips an der Szene.
