# Design

## Context

- `goals.json` (aktuelles `hb goals`) liefert je Tor `report_track`, `report_shot_s`,
  `report_shot_xy` und `report_plausible`. Leonberg: 3 von 4 plausibel; Tor 1:1 ohne
  Bericht-Schützen im Video.
- `shots.json` (`hb shots`, Handerfassung) enthält je Bericht-Zeile (`seq`):
  - `release.x/y` (Feld),
  - `ball.b/h` (Treffpunkt im Tor aus Sicht des Schützen, b 0–3 m, h 0–2 m),
  - `plausible`.
  Im Testlauf fehlt die Datei.
- `stats/formations.csv` (`hb stats`) enthält `defending_team, from_s, to_s, formation`.
  Leonberg: Heim 5:1 und 6:0, Gast nur „andere“, weil die Zählung Nicht-Spieler mitnimmt
  (bekanntes Risiko, TODO.md).
- Die 7m-Linie liegt 7 m vor der Torlinie, die Tore bei x = ±20, die Pfosten bei y = ±1,5.

## Goals / Non-Goals

**Goals:**
- Wurfposition und Zone automatisch, wo die Daten es tragen.
- Die Ecke mit einem Tastendruck.
- Wurfbild je Team und Schütze.
- Filter in `hb clips` über Kategorien.

**Non-Goals:**
- Fehlwürfe und Wurfquote.
- Ecke aus Ballflügen.
- Das Overlay des Wurfs im Video.

## Decisions

**Wurf als Feld der Torszene, nicht als eigene Szene.** Jeder bekannte Wurf ist ein Tor, und
die Torszene ist schon da (mit Schlüssel, Prüfung, Clip). Ein eigener Szenentyp „wurf“ kommt
mit der Wurferkennung für Fehlwürfe.

**Angegriffenes Tor:** `goals.json` liefert `attack_goal_x`. Fehlt es, gilt das Tor auf der
Seite der Position. Links für den Schützen: Beim Angriff auf x = +20 liegt die linke Seite bei
+y, beim Angriff auf x = −20 bei −y.

**Zonen-Grenzen** (siehe Spec): kreis bis 7 m, weil Würfe zwischen der 6-m-Linie und 7 m
Kreis- und Durchbruchswürfe sind. Am Testlauf liegt das Tor #8 bei 7,5 m. Der Rückraumwurf
dort wird damit richtig als rueckraum_mitte erkannt. Die Grenzen sind Konstanten und sollten
am nächsten Spiel nachgemessen werden.

**Ecke:** Ziffernblock-Layout, weil die Ziffern so liegen wie das Tor.
- Speicherort ist `scene_edits.json`, damit alle Handarbeit an einer Stelle liegt.
- Ein Eintrag hat `key` und mindestens eines der Felder `status` und `corner`.
- Der Viewer schreibt beide Felder je Szene. Go liest `corner` und setzt `shot.corner` mit
  `corner_source: "hand"`.

**Ebenen-Tasten:** Ziffern sind für die Ecke intuitiver und häufiger. Die Ebenen bleiben über
die Chips erreichbar, die Tasten wandern auf Umschalt+1/2/3.

**Formation:** Formationsphasen sind lang (bis 50 s) und überdecken Angriffe nur teilweise.
- Für Tore zählt die Phase, die den Wurfzeitpunkt enthält (`report_shot_s`, sonst Anker).
- Für Angriffe zählt die längste Überdeckung, mindestens ein Drittel des Angriffs.

**Wurfbild-Reiter:** Er nutzt die Scenes des Viewers, nicht die Matrix-Zellauswahl.
- Ein Klick auf einen Punkt springt zur Szene.
- Die Spieler-Auswahl filtert über `Scene::involves`.

## Risks / Trade-offs

- [Falscher Schütze im Bericht-Weg (Nummernsprung)] → Die Position kann falsch sein. Die
  Quelle steht am Wurf, in der Prüfung ist sie sichtbar.
- [Formation „andere“ für Gast am Testlauf] → `gegen_…` fehlt für Heim-Tore, bis die Zählung
  ohne Nicht-Spieler kommt.
- [Nur Tore] → Das Wurfbild zeigt keine Quote. Der Reiter sagt „Tore“, nicht „Würfe“.
