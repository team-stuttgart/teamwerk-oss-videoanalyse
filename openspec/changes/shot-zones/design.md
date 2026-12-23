## Context

`shot_zone` (crates/scenes/src/shot.rs) ordnet einer Position die Zone zu. Die Zone wird `shot.zone` und eine Kategorie der Szene. Der Viewer zeigt die Zonen in `shotchart.rs` aus `model::ZONES`. Ecke, Werfer und Position setzt man heute an drei Orten. `hb shots` ist ein eigenes OpenCV-Fenster.

## Decisions

### D1 Zonen nach Abstand und Winkel
`d` ist der Abstand zum Tormittelpunkt, `w` der Winkel zur Torlinie aus Sicht des Schützen (0° links an der Torlinie, 90° mittig).

| Bereich | Zone |
|---|---|
| d ≥ 13 m | `fernwurf` |
| d < 9 m, w < 32° | `aussen_links` |
| d < 9 m, w > 148° | `aussen_rechts` |
| d < 9 m, sonst | `6m_links` (< 72°), `6m_mitte` (72–108°), `6m_rechts` |
| 9 m ≤ d < 13 m | `rueckraum_links` (< 65°), `rueckraum_mitte` (65–115°), `rueckraum_rechts` |
| 7m-Tore | immer `7m` |

Die Grenzen sind Konstanten. Die Mitte ist im 6-m-Raum ±18° und im Rückraum ±25° breit; das entspricht etwa der Breite zwischen den Pfosten beziehungsweise einem Rückraum-Mitte-Spieler.

### D2 Wurfart und Ergebnis als Felder des Wurfs
`Shot.shot_type`: "", `gegenstoss`, `zweite_welle`, `durchbruch`, `leeres_tor`. `Shot.result`: `tor`, `gehalten`, `vorbei`, `geblockt` (Tore immer `tor`). Die Vorbelegung von Gegenstoß und 2. Welle kommt aus dem Angriff, der die Szene enthält (Angriffsart Konter bzw. 2. Welle). Die Wurfart wird eine Kategorie, wie die Zone.

### D3 Von Hand vor berechnet
`Edit.zone`, `Edit.shot_type`, `Edit.shot_result` (Option). `apply_edit` setzt sie nach der Berechnung. Eine Position von Hand (`xy`, `goal_xy`) berechnet die Zone neu, außer die Zone ist von Hand gesetzt.

### D4 Wurfbild aus Zonen
Das Halbfeld zeigt 10 Flächen mit „Tore/Würfe“ und eine Farbe nach Quote (grün ≥ 60 %, gelb ≥ 40 %, sonst rot; grau ohne Würfe). Ein Klick wählt eine Zone. Das Detail darunter zeigt:
- die Punkte der Zone;
- die Ecken aus der Zone;
- die Würfe der Zone mit Zeit, Ergebnis, Werfer und Ecke; ein Klick spielt den Wurf ab;
- die Quote des Gegners aus derselben Zone.

### D5 Erfassen der Reihe nach (3B)
`Würfe erfassen` öffnet einen Modus im Viewer.
- **Reihe:** alle Würfe des gewählten Teams (Tore und Ballverluste mit Ausgang Fehlwurf), denen Zone, Ecke oder (bei Fehlwürfen) Ergebnis fehlt, nach Zeit.
- **Video:** Es springt 3 s vor den Wurf und läuft bis 1 s danach in Schleife. R wiederholt, „½ Tempo“ wird umgeschaltet.
- **Rechts:** Zone (Klick in die Zonenfläche), Ecke (1–9 oder Klick), Ergebnis (bei Fehlwürfen H/V/G), Wurfart, Werfer (Nummern).
- **Weiter:** Sind Zone, Ecke und bei Fehlwürfen das Ergebnis gesetzt, geht es zum nächsten Wurf. ‹ Zurück und Überspringen › wechseln von Hand. Esc beendet den Modus.

`hb shots` bleibt als Befehl, der Viewer ruft ihn nicht mehr auf.

## Risks / Trade-offs

- **Andere Zonen:** Ältere Auswertungen werden nach `hb scenes` andere Zonen zeigen. Das ist gewollt; die Positionen bleiben erhalten.
- **Wurfart ungenau:** Die Vorbelegung aus Konter / 2. Welle hängt an der Angriffserkennung und ist von Hand änderbar.
