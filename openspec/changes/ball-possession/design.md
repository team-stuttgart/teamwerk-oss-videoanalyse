# Design

## Context

Vorhanden: Spielerwege mit Mannschaft und Nummer (`tracks.csv`, 90 % mit Nummer), Kamera je
Frame (`poses.csv`), Anzeigetafel mit Spielständen und Uhr-Ankern (`scoreboard.csv`), seltene
Ball-Kandidaten des Netzes (`ball_candidates.csv`, Quelle `det`), Tonspur im Video (AAC,
Stereo). Vorgabe: kein Python, keine Cloud. Recherche (Explore): PathCRF (KDD 2026) leitet den
Ballbesitz-Pfad aus Spielerwegen ab (Fußball, ~70 % Kantengenauigkeit, trainiert);
geometrische Heuristik „Besitz ≤ 1,5 m“; Prell-/Aufprallgeräusche als Ereignisse.

## Goals / Non-Goals

**Goals:** Wahrheit vom Nutzer; messbare Varianten A–D; ≥ 90 % richtige Spielsekunden.

**Non-Goals:** Ballposition in jedem Frame, 3D-Flugbahnen, Training von Modellen.

## Decisions

### 1. Wahrheit: `hb possession-label`

OpenCV-Fenster wie `hb shots`. Je volle Sekunde ein Frame mit eingeblendeten Spielern (Box,
Weg, Nummer). Eingaben: Klick auf Spieler = Ballhalter (nächster Kasten zum Klick), Klick
daneben = freier Ball, `p` Pause, `?` unklar, Pfeile ±1 s, `,`/`.` ±1 Frame, Leertaste spielt
2 s ab und kehrt zurück. Speichern nach jeder Eingabe in `possession_gt.csv`
(`time_s,frame,state,track,u,v`). Der Pixel wird mitgespeichert, damit die Wahrheit nach
einem Neulauf von `hb players` (andere Weg-Nummern) über die Position zugeordnet werden kann.

### 2. Messung

Je Spielsekunde der Wahrheit: richtig, wenn die Variante denselben Spieler nennt (Zuordnung
über die Bildposition des Wegs in diesem Frame, ≤ 1,5 m) oder – bei freiem Ball – ≤ 2 m an
der Feldposition des Klicks liegt. Pausen getrennt (erkannt/verfehlt). Ein Ergebnis je
Variante plus Rechenzeit.

### 3. Varianten

- **A Regeln**: angreifende Mannschaft = die, deren Feldspieler mehrheitlich in der Hälfte
  des Gegners stehen bzw. dorthin laufen; Ballhalter = Angreifer, zu dem der nächste
  Abwehrspieler am wenigsten Abstand hat und der dem gegnerischen Tor am nächsten ist
  (Gewichte an der Wahrheit eingestellt).
- **B Stützpunkte**: Netz-Kandidaten mit hoher Sicherheit und Anwürfe (Ball im Mittelpunkt
  nach jedem Tor, Zeit aus der Anzeigetafel) legen den Halter für diese Zeitpunkte fest.
- **C Ton**: Energiespitzen in hohen Frequenzen; rhythmische Folgen (0,4–0,7 s) = Prellen,
  einzelne starke Spitze = Wurf/Aufprall. Zuordnung zum Halter über zeitliche Nähe.
- **D Viterbi**: Zustände je 0,2 s {Feldspieler, Flug, Pause}; Kosten aus A–C; gesperrt
  bzw. teuer: Wechsel zum Gegner ohne Flug, Flug schneller als ~30 m/s oder länger als
  nötig, Pause bei laufender Uhr. Lösung per Viterbi über den ganzen Bereich.

### 4. Ausgabe

Beste Variante in `hb ball`: `possession.csv` (`time_s,state,track,team,number,x,y`) je
0,2 s.

## Risks / Trade-offs

- [Wahrheit ist teuer] → Ausschnitt 60–180 s, 1 s-Raster, „unklar“ erlaubt.
- [Gewichte an der Wahrheit eingestellt → Überanpassung] → Gewichte an 60–120 s einstellen,
  an 120–180 s prüfen.
- [Ton in der Halle zu laut/hallig] → C ist optional; Ergebnis berichtet, ob es hilft.
- [Weg wechselt die Person] → Zuordnung der Wahrheit über die Position, nicht die Weg-ID.
