# Tasks

## 1. hb scenes

- [x] 1.1 `scenes/shots.go`: Shot-Typ, Zone, Ecke aus b/h, Formation für Zeitpunkt und Angriff; Tests
- [x] 1.2 Build: Wurf an Torszenen aus shots.json / goals.json / 7m-Punkt, Kategorien Zone und gegen_…, Angriffe mit gegen_…; `run.go` liest shots.json und stats/formations.csv; Tests
- [x] 1.3 Edits: `corner` in scene_edits.json (status optional), ApplyEdits setzt shot.corner; Tests

## 2. Viewer

- [x] 2.1 `model`: Shot an der Szene, Ecke speichern (scene_edits.json + scenes.json), Auswertung je Team/Spieler; Tests
- [x] 2.2 `app`: Tasten 1–9/0 für die Ecke, Ebenen auf Umschalt+1/2/3, Reiter „Wurfbild“ (Tor 3×3, halbes Feld mit Punkten, Zonen, Formation); clippy sauber
- [x] 2.3 README

## 3. Prüfung

- [x] 3.1 Testlauf: hb goals + hb scenes; Ecke per Taste setzen, hb scenes übernimmt sie; Bildschirmfoto Wurfbild; hb clips --kategorie rueckraum_mitte
