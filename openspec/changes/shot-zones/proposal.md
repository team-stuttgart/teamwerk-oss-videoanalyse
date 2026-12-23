## Why

Das Wurfbild ist schwer zu lesen und schwer zu bearbeiten (vboard „Wurfbild bearbeiten & Zonen“, 21.12.):
- **Zonen:** Die 8 Zonen passen nicht zu den Linien, die Trainer kennen. „Kreis“ endet bei 7 m, der Rückraum beginnt bei 7 m.
- **Darstellung:** Genaue Punkte überladen das Bild.
- **Bearbeiten:** Ein Wurf wird an drei Orten bearbeitet. Ergebnis (gehalten, vorbei, geblockt) und Wurfart fehlen.

Der Nutzer hat entschieden: 10 Zonen, die Wurfart getrennt von der Zone, Bearbeiten nach Variante 3B (Würfe der Reihe nach erfassen) und Details erst beim Klick auf eine Zone.

## What Changes

- **10 Zonen** an der 6-m- und 9-m-Linie:
  - Außen links/rechts;
  - 6 m links/Mitte/rechts (bis 9 m);
  - Rückraum links/Mitte/rechts (9–13 m);
  - Fernwurf (ab 13 m);
  - 7m.

  Fasst man links, Mitte und rechts zusammen, ergeben sich die EHF-Kategorien Außen, 6 m, 9 m und 7m. **BREAKING:** Die Zonen `kreis` und die alten Rückraum-Grenzen entfallen. `hb scenes` berechnet die Zonen aus den gespeicherten Positionen neu.
- **Wurfart** als eigene Angabe: Positionsangriff (leer), Gegenstoß, 2. Welle, Durchbruch, leeres Tor. Gegenstoß und 2. Welle kommen aus dem Angriff der Szene, der Rest von Hand.
- **Ergebnis** je Wurf: Tor, gehalten, vorbei, geblockt. Tore sind immer „Tor“; ein Fehlwurf bekommt sein Ergebnis von Hand.
- **Zone und Wurfart von Hand** (`scene_edits.json`: `zone`, `shot_type`, `shot_result`). Eine Zone von Hand geht vor der berechneten.
- **Viewer-Wurfbild:** Zonen mit Tore/Würfe und Quote als Farbe. Ein Klick auf eine Zone zeigt die Details: genaue Absprungpunkte, Ecken aus der Zone, Würfe der Zone zum Abspielen und den Vergleich mit dem Gegner.
- **Würfe erfassen (3B)** im Viewer statt im eigenen `hb shots`-Fenster:
  - Ein Modus geht der Reihe nach durch die Würfe, denen etwas fehlt.
  - Das Video zeigt den Wurf in Schleife.
  - Rechts werden Zone, Ecke, Ergebnis, Wurfart und Werfer gesetzt.
  - Ist alles gesetzt, folgt der nächste Wurf.

## Capabilities

### New Capabilities

### Modified Capabilities
- `shot-chart`: Zonen, Wurfart, Ergebnis, Wurfbild mit Zonen und Detail, Erfassen der Reihe nach.

## Impact

- `crates/scenes` (shot.rs, edits.rs, losses.rs), `crates/matchstats` (Zonenliste), Viewer (`model.rs`, `shotchart.rs`, neuer Erfassen-Modus in `app`), Tests.
- `hb stats` (grobe Zonen aus den Wegen für die Spielerstatistik) bleibt unverändert.
