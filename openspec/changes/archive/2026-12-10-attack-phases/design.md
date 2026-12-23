# Design

## Context

- `tracks.csv` liefert je Bild die Spieler mit Rolle (`heim`, `gast`, `tw_heim`, `tw_gast`,
  `schiri`) und Feldposition in Metern (Tore bei x = ±20, geglättet `x_smooth`).
- Uhr-Anker (`boardtime.ClockAnchors` + `scenes.ConsistentClock`) liefern Paare aus Video- und
  Spielzeit. Am Testlauf gibt es sie nur bis 257 s.
- Vorstudie am Leonberg-Lauf (0–300 s, Sekundenraster):
  - Regel „Abwehr näher am Tor“ und Regel „Torhüter-Seite“ stimmen in 258 von 268 Sekunden
    überein. Die vier Tore liegen jeweils im Angriff des treffenden Teams.
  - Die Ballbesitz-Wahrheit `possession_gt.csv` stimmt nur in 51 von 96 Sekunden. Ihre
    Zuordnung Klick → Weg → Team hängt am aktuellen `tracks.csv` und taugt hier nicht als
    Maßstab.
  - Der Uhrversatz liegt bei 12,6 bis 15,7 s, die Uhr lief also fast durch. Pause ist nur die
    Zeit vor dem Anpfiff.

## Goals / Non-Goals

**Goals:** Angriffe je Team und Pausen ohne Handarbeit; Netto-Zeit; Viewer-Band und
Überspringen; Angriffe exportierbar über `hb clips`.

**Non-Goals:** Angriffsart (Konter, 2. Welle), Matrix, Ergebnis Wurf/Ballverlust, Ballbesitz
im engeren Sinn (wer den Ball hat).

## Decisions

**Angreifer aus der Abwehrstellung, Torhüter nur als Gegenprobe.** Die Torhüter-Rollen hängen
an einer eigenen Farbklasse und können vertauscht sein. Die Abstands-Regel braucht nur die
Feldspieler. Wo beide übereinstimmen, steigt die Sicherheit.

**Raster 0,5 s, Glättung als Zustandsautomat.** Rohlabel je Schritt: `heim`, `gast` oder
`mitte` (|Schwerpunkt| < 4 m) oder leer (weniger als vier Feldspieler je Team). Ein Wechsel des
Angreifers gilt erst, wenn der neue Angreifer 3 s (6 Schritte) in Folge vorliegt. `mitte` und
leer verlängern den laufenden Angriff. Der Wechselzeitpunkt ist die Mitte der Mitte-Strecke
vor dem neuen Angreifer, sonst der erste Schritt des neuen. Ein Angriff beginnt also beim
Ballgewinn in der Feldmitte, nicht erst beim Aufbau. Vor dem ersten Angriff und in Pausen gibt
es keinen Angriff.

**Pausen aus dem Uhrversatz.** Versatz `o = video − spielzeit` je stimmigem Anker. Erster
Anker: Pause `[Bereichsbeginn, video − spielzeit]`, falls positiv. Danach je Paar
benachbarter Anker mit `Δo > 5 s` eine Pause der Länge `Δo`. Sie wird in das Fenster gelegt,
in dem die mittlere Geschwindigkeit der Feldspieler (aus `x_smooth`/`y_smooth`) am
kleinsten ist. Bei einer Auszeit stehen die Spieler. Sicherheit: 0,9 vor dem Anpfiff, 0,6 bei
Lage über Bewegung. Nach dem letzten Anker gibt es keine Aussage.

**Ergebnis in `hb scenes`, nicht in `hb phases`.** Die Tore, 7m und Strafen stehen erst in
`hb scenes` fest. `hb phases` liefert nur Zeit und Seite, `hb scenes` verknüpft. So gibt es
keinen Kreisbezug.

**Schlüssel `angriff:<seite>:<beginn gerundet auf s>`.** Bei gleichem `tracks.csv` ist er
stabil. Ein neuer Lauf von `hb players` kann Beginnzeiten verschieben, dann gehen
Entscheidungen zu einzelnen Angriffen verloren. `hb scenes` meldet das, siehe `scene-review`.

**`phases.json`**:
`{"format_version":1,"range_s":[a,b],"step_s":0.5,"gross_s":…,"net_s":…,"attacks":[{"seq","side","start_s","end_s","confidence","needs_review"}],"pauses":[{"start_s","end_s","source":"anpfiff"|"uhr","confidence"}]}`.

**Viewer:** Das Band über den Szenenmarken zeigt Heim gelb und Gast schiefer, Pausen hellgrau
schraffiert. Liest `phases.json` direkt, fehlt sie, entfällt das Band. P schaltet
„Pausen überspringen“ (Standard: an, sobald es Pausen gibt). Beim Abspielen prüft `pump`,
ob der Abspielkopf in einer Pause liegt, und springt an ihr Ende.

## Risks / Trade-offs

- [Konter oder Ballgewinn mit sofortigem Rückpass verschieben die Wechsel] → Die 3 s Haltezeit
  verzögert den Wechsel nicht, der Beginn wird auf die Mitte-Strecke zurückgelegt.
- [Lange Angriffe über einen unbemerkten Wechsel] → über 90 s zu prüfen.
- [Pausen ohne Anzeigetafel nicht erkennbar] → Meldung. Eine Erkennung über Bewegung allein
  (alle stehen) kommt später, falls nötig.
- [Zweite Halbzeit: Seitenwechsel] → Die Abstands-Regel braucht keine feste Seite. Die
  Torhüter-Gegenprobe rechnet je Schritt mit der aktuellen Torhüterposition.
