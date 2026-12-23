# Design

## Context

- `tracks.csv`: je Bild und Weg `frame`, `time_s`, `track`, `role` (heim, gast, tw_heim,
  tw_gast, schiri, unbekannt), `number`, `x/y` und geglättet `x_smooth/y_smooth` (Meter,
  Feld), `u/v` (Fußpunkt in Pixel, leer bei vorhergesagten Zeilen). Leonberg 0–300 s: 116 000
  Zeilen, 8 MB.
- `poses.csv`: je Bild das Quaternion (w, x, y, z) der Drehung Welt → Kamera.
- `calibration.json` → `camera.intrinsics` (f, cx, cy, k1, k2), `camera.C`.
- Vorstudie: Die Projektion `R·(X−C)` → Normierung → radiale Verzeichnung trifft die
  gemessenen Fußpunkte im Median auf 3,1 px (90 % unter 10 px).

## Goals / Non-Goals

**Goals:** Overlay und Spotlight aus vorhandenen Daten; flüssig beim Abspielen; keine neuen
Abhängigkeiten.
**Non-Goals:** Einbrennen im Export, Korrekturen, Ball-Ebene (Ballort zu unsicher, 48 %).

## Decisions

**Projektion im Viewer statt vorberechneter Pixel.** Die gemessenen `u/v` reichen für die
Ringe, nicht aber für den Laufweg: Frühere Positionen müssen mit der Kamera des aktuellen Bildes
projiziert werden. Die Formel ist klein (Port von `camera.Project` und `MatrixFromQuat`), und
ein Test sichert sie gegen die gemessenen Fußpunkte ab.

**Daten-Layout:** Zeilen nach Bild sortiert, dazu ein Index Bild → Zeilenbereich und eine
sortierte Liste der Bildzeiten zum Suchen. Je Weg eine Liste von (Zeit, x, y) für den Laufweg.
Schiedsrichter und „unbekannt“ werden geladen, aber nur Schiedsrichter gezeichnet.

**Zeit → Bild:** binäre Suche nach der nächsten `time_s` zur Zeit des angezeigten Bildes, mit
höchstens 1/fps Abstand, sonst kein Overlay. Die Videobilder des Viewers haben feste Rate, die
Zeitstempel der Wege die echte Präsentationszeit. Die Suche gleicht das aus.

**Laden im Hintergrund:** Ein Thread parst die drei Dateien und schickt das Ergebnis über
einen Kanal. Bei einem ganzen Spiel (1 Mio. Zeilen) dauert das etwa 1 s, die UI bleibt
bedienbar.

**Spotlight-Ziel:** Auswahl (Team, Nummer) oder der erste Beteiligte der aktuellen Szene
(`players[0]`, Team = Seite der Szene; bei Strafen das bestrafte Team = Seite). Im aktuellen
Bild gilt der Weg mit Rolle = Team (oder `tw_` + Team) und dieser Nummer, bei mehreren der
nächstgelegene zum letzten Spotlight-Weg. Der Laufweg nutzt `x_smooth/y_smooth` der letzten 4 s
dieses Wegs.

**Kopf-Position:** Projektion der Feldposition in 1,9 m Höhe. So steht der Nummern-Chip über
dem Spieler, auch am Bildrand mit Verzeichnung.

**Auswahl-Filter:** `Filter.player: Option<(side, number)>`. Eine Szene passt, wenn ihre Seite
dem Team entspricht und `players` die Nummer enthält. Überzahl-Szenen führen keine Spieler und
passen nie.

**Laufwerte:** `stats/players.csv` (`team, number, …, distance_m, max_speed_ms, sprints`).
Mehrere Zeilen derselben Nummer (Wegbrüche) werden addiert, die Höchstgeschwindigkeit ist das
Maximum.

## Risks / Trade-offs

- [Nummernsprünge und falsch zugeordnete Wege (TODO.md)] → Das Spotlight kann kurz springen.
  Die Korrektur einer Spur folgt in einem eigenen Change.
- [Torhüter mit vertauschter Teamrolle] → Wird als „TW“ gezeichnet, die Farbe kann falsch
  sein. Das ist sichtbar und harmlos.
