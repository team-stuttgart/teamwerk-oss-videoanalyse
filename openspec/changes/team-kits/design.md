# Design

## Context

Heutiger Ablauf (Go `internal/teams`, `internal/players/teamsprop.go`, Rust gleichwertig,
SpielWERK `spielwerk/src/teams.rs`):

1. `hb teams` misst je Person die Lab-Mittel von Oberkörper und Hose (`detections.Person.Torso`,
   `.Shorts`), bildet mit k-means Farbzentren (`teams.json` → `centers`) und misst je Gruppe
   Anteil, Anzahl gleichzeitig, Anteil im Feld und Torraum-Anteil (`GroupStats`).
2. `teams.Propose` fasst ähnliche Farben zu Familien zusammen und rät die Rollen. Heim oder Gast
   entscheidet nur ein früheres Spiel im selben Ordner (`knownTeams`).
3. Im Bildschirm „Farbgruppen zuordnen“ bestätigt und korrigiert man. Verschobene Bilder werden
   Beispiele (`appearance`); der `Classifier` (Farbe + Re-ID) entscheidet danach je Person.
4. `hb players` liest nur `teams.json`.

Bekannt, aber bisher nicht genutzt: Beim TeamWERK-Import gibt `teamwerk.HomeGuest` die Seite des
Vereins zurück (`clubSide`). Sie wird nur benutzt, um den Kader einzusortieren, und landet nicht
in `match.json`. `match.json.team` enthält den Kurznamen des Vereinsteams (`mB2`).

## Goals / Non-Goals

**Goals**
- Die beiden eigenen Rollen hängen an hinterlegten Farben, nicht an einer Schätzung.
- Heim/Gast steht ohne früheres Spiel fest.
- Gegner und Schiri unterscheidet die Anzahl gleichzeitig, auch wenn ihre Farben nahe beieinander
  liegen.
- `teams.json` und alles danach bleiben unverändert.

**Non-Goals**
- Trikotsätze für Gegner.
- Ein neues Erkennungsmodell oder neue Farbmerkmale.

## Decisions

### D1 Speicherort `trikots.json` im Spiele-Ordner
```json
{ "format_version": 1,
  "teams": { "mB2": {
    "heim":      { "trikot": [240,240,240], "hose": [20,20,20] },
    "auswaerts": { "trikot": [180,20,30],  "hose": [180,20,30] },
    "torwart":   [ { "trikot": [250,220,0], "hose": [20,20,20] } ] } } }
```
Der Spiele-Ordner liegt neben den Runs, wird mit ihnen gesichert und von `library` ohnehin
gelesen. Schlüssel ist `match.json.team`. Es gibt mehrere Spiele-Ordner (`--spiele` mehrfach):
Jeder Ordner hat seine eigene Datei, gesucht wird im Elternordner des Runs (wie `knownTeams`).
*Alternative*: eine Nutzer-Konfiguration (`~/Library/Application Support`). Verworfen, weil
die Sätze dann nicht mit den Spielen mitwandern.

Farben stehen als sRGB, weil sie so im Farbwähler und in der Pipette vorliegen. Zum Abgleich
werden sie mit `teams.RGBToLab` umgerechnet.

### D2 Gemessene Farbe gegen hinterlegte Farbe
Die k-means-Zentren mitteln Haut, Schatten und Boden mit hinein. Sie liegen deshalb gegenüber
der Farbe, die man im Bild als Trikotfarbe wählt, systematisch verschoben. Verglichen wird
darum wie auf den Karten: Median der Brust- und Hosenpixel der Beispielbilder einer Gruppe
(`TorsoRGB`, `ShortsRGB` in `teams_proposal.json`, schon vorhanden). Daraus entsteht der Abstand
`d = torsoDist(Trikot) + 0.5 · torsoDist(Hose)` in Lab, mit gleicher Gewichtung wie `Feature`.
Schwellen (erste Werte, am Testmaterial festzulegen, Aufgabe 1.2): passt bis 25, fraglich bis 40.

Als Absicherung, falls der Median auf hellen Böden kippt: Die Zentren lassen sich auch
direkt gegen die hinterlegte Farbe abgleichen, wenn man je Kamera einmal den Versatz zwischen
Median und Zentrum misst. Das kommt nur dazu, wenn 1.2 es verlangt.

### D3 Regeln statt `Propose`, gleiche Bausteine
Neue Funktion `teams.ProposeWithKit(gs, kit, clubSide)`, die neben `Propose` steht und
`families`, `meanGoalDist` und die Konstanten wiederverwendet:
1. Gruppen, deren Abstand zum gewählten Feldsatz „passt“ und kleiner ist als zu jedem
   Torwartsatz, werden eigene Feldspieler. Gruppen, die zu einem Torwartsatz passen und einen
   Torraum-Anteil von mindestens `goalShareGK` haben, werden eigener Torwart. Ein Torwartsatz in
   derselben Farbe wie der Feldsatz kommt vor (bei 7 gegen 6 im Feldtrikot); dann entscheidet
   der Torraum-Anteil.
2. Die übrigen Gruppen bilden Familien. Unter den Familien im Feld wird die mit dem höchsten
   `PerFrame` der Gegner; erwartet sind 4 bis 7.
3. Unter den restlichen Familien wird die mit hohem Torraum-Anteil am Tor, an dem der Gegner
   verteidigt (`meanGoalDist` zum Gegner kleiner als zur eigenen Mannschaft), gegnerischer
   Torwart.
4. Kleine Familien mit wenig Torraum-Anteil und `PerFrame ≤ maxRefPerFrm` werden Schiri.
   Familien mit mehr Personen gleichzeitig gehen an die Mannschaft mit der nächsten Farbe
   (wie heute).
5. Der Rest wird `verwerfen`.

Jede Rolle bekommt eine Begründung und `sure` wie heute. Ohne Satz oder `club_side` wird
weiterhin `Propose` aufgerufen. So bleibt der Rückfall der heutige Code, unverändert.

**Satz prüfen**: Nach Schritt 2 wird der Abstand der größten Familie im Feld zu beiden Feldsätzen
gerechnet. Ist der nicht gewählte Satz um mehr als 10 näher und „passt“, schreibt
`teams_proposal.json` `kit_hint: "heim"` bzw. `"auswaerts"`.

### D4 Anzahl gleichzeitig als Kennzahl je Rolle
`teams_proposal.json` bekommt je Rolle `per_frame` (Summe über ihre Gruppen),
`expected_per_frame`, `kit_dist` (nur eigene Rollen) und `edge_share`. Die Karten rechnen nichts
selbst. Grenzwerte der Ampel:
- Anzahl: grün innerhalb ±30 % des Erwartungswerts, gelb bis ±60 %, sonst rot.
- Farbabstand: grün bis 25, gelb bis 40, sonst rot.

Erwartete Werte: eigene Feldspieler und Gegner je 6, Torwart je 1, Schiri 2. Feldspieler sehen
wegen Verdeckung und Bildausschnitt im Mittel weniger; die Ampel wird nach Aufgabe 1.2 geeicht.

### D5 Ausschluss nur über die vorhandenen Prüfungen
`onCourt`, `seatedSpectator` und `seatedAtSideline` gibt es schon. Neu ist nur, dass `groupStats`
die Kennzahlen ausschließlich aus Personen bildet, die diese Prüfungen bestehen. Bisher galt das
nur für die Beispielbilder, `PerFrame` zählte die Bank mit. Dadurch ändern sich auch die
Kennzahlen des Rückfalls leicht. Das ist gewollt, wird aber am Testmaterial verglichen.

### D6 SpielWERK
- **Editor für Trikotsätze** in der Spieleverwaltung (je Vereinsteam): vier Felder (Heim,
  Auswärts, Torwart 1, „+ Torwart“), je Trikot und Hose. Eingabe per Farbwähler oder per Pipette
  auf einem Beispielbild eines Spiels; die Pipette aus `teams.rs` wird wiederverwendet.
- **Bestätigungsbildschirm**: Der Bildschirm „Farbgruppen zuordnen“ wird umgebaut, nicht ersetzt.
  Oben steht die Satzwahl (Heim/Auswärts, vorbelegt, mit Hinweis aus `kit_hint`). Darunter
  liegen fünf Karten in fester Reihenfolge, eigene Mannschaft zuerst, mit Trefferanzeige (D4).
  Bilder umlegen und „Anwenden und neu messen“ bleiben. „Gruppen neu bilden …“ wandert in ein
  Menü „Erweitert“.
- Im Rückfall: dieselben Karten, aber ohne Soll-Farbe, dazu die Schaltfläche „Als Trikotsatz
  speichern“.

### D7 Go und Rust
Beide Implementierungen bleiben gleich (PORTING.md). Erst Go mit Tests, dann Rust mit denselben
Testfällen. Die Golden-Vergleiche `hb teams` Go gegen Rust werden um ein Run mit `trikots.json`
erweitert.

## Risks / Trade-offs

- **Licht und Kamera verfälschen die Farbe**: Dasselbe Trikot misst in jeder Halle anders.
  → Die Schwellen sind großzügig, und die Ampel zeigt den Abstand an, statt hart abzulehnen.
  Die Pipette erlaubt es, die Soll-Farbe aus einem Bild derselben Halle zu nehmen.
- **Gegner in ähnlicher Farbe wie die eigene Mannschaft**: Dann verschmelzen die k-means-Gruppen.
  → Wie heute über `appearance` und `Classifier` lösen, also Bilder umlegen. Die Karte des
  Gegners zeigt dabei eine zu kleine Anzahl gleichzeitig, und das wird sichtbar.
- **Wechselnder Torwart oder 7 gegen 6**: siehe D3, Punkt 1.
- **`club_side` fehlt in alten Runs**: Der Bildschirm fragt nach. Nach Bestätigung wird
  `club_side` in `match.json` geschrieben.

## Migration Plan

- `match.json`: neue optionale Felder `club_side` und `kit`. Unbekannte Felder bleiben schon
  heute erhalten (`MatchFile.extra`), alte Programme ignorieren sie.
- `hb teamwerk serve` schreibt beim (erneuten) Laden eines Spiels `club_side`.
- Bestehende `teams.json` bleiben gültig. Ein Run mit vollständigen Rollen wird nicht neu
  vorgeschlagen.

## Open Questions

- Gibt es Vereinsteams, die einen dritten Feldsatz tragen (Ausweichtrikot)? Das Format lässt
  weitere Schlüssel zu; der Editor zeigt zunächst nur Heim und Auswärts.
- Sollen die Trikotsätze später nach TeamWERK zurück, damit sie auf mehreren Rechnern gleich
  sind? Nicht in dieser Change.
