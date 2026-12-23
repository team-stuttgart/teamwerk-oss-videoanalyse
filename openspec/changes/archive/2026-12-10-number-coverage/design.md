# Design

## Context

Stand nach `accelerate-tracking-reid`: 39,5 % der Feldspieler-Positionen mit Nummer. Ein
Prüfsatz von Hand (122 Positionen an 30 Zeitpunkten, `gt_numbers.csv` im Run; Werkzeug
`.deps/tools/gtsheet` zeigt je Weg die Ausschnitte von −3 bis +3 s) ergab: 28 % richtig,
14 % falsch, 58 % ohne Nummer. Drei Ursachen: falsche, aber sichere Lesungen; Wege, die die
Person wechseln; Wissen über Ausschluss bleibt ungenutzt.

## Decisions

### 1. Zwei Leser, eigener Kader, kalibriert

Jeder Rückenausschnitt wird von PP-OCR (englisches Erkennungsmodell, ONNX, `make models`) und
vom bisherigen CRNN gelesen, beide gegen den Kader der Mannschaft, deren Trikotfarbe die
Erkennung zeigt (nicht beide Kader: so wurde die Gast-77 zur Heim-11). Gemessen an 3173
Ausschnitten um die beschrifteten Positionen (`.deps/tools/ocreval`):

| Leser | Lesungen ≥ 0,99 richtig/falsch |
|---|---|
| CRNN, beide Kader (bisher) | 155 / 3 (≥ 0,9: 246 / 27) |
| CRNN, eigener Kader | 161 / 0 |
| PP-OCR, eigener Kader | 322 / 2 |
| beide gleich | 236 / 1 (ab 0,5) |

`jersey.Calibrated` setzt daraus eine Wahrscheinlichkeit nach diesen Anteilen.
Einstellige Nummern zählen nur, wenn beide Leser sie lesen (Streifen und Aufdrucke werden
leicht als eine Ziffer gelesen; „7“ hatte 49 sichere Lesungen, kaum eine echt). CRNN läuft nur,
wo PP-OCR überhaupt Ziffern sieht (`hb players` 10 statt 14 min).

### 2. Wegstücke

Ein Weg endet im Auswechselraum, bei Lücken über 0,5 s und solange ein Mitspieler näher als
1 m ist (dort vertauscht der Tracker Spieler). Aufeinanderfolgende Stücke eines Wegs
bevorzugen dieselbe Nummer (Kosten 3 bei Abweichung), müssen sie aber nicht haben.

### 3. Globale Zuordnung

Je Mannschaft bekommen alle Stücke gemeinsam eine Nummer oder keine (`identity.AssignGlobal`,
iterierte bedingte Modi). Kosten je Stück und Nummer:

- Lesungen: −Σ log(p / q), q = (1 − p) / (K − 1);
- Erscheinungsbild: 4 · Dauer[s] · Kosinusabstand des Stück-Mittels zum Mittel der Stücke mit
  dieser Nummer, beides ohne das Mannschaftsmittel (ohne Vorbild: neutral 0,3);
- keine Nummer: 4 · Dauer[s].

Ein Stück darf eine gleichzeitig vergebene Nummer übernehmen, wenn die Gesamtkosten sinken; das
andere Stück wird dann „ohne Nummer“ (sonst blockieren kurze Fehllesungen lange Stücke).
Kandidaten sind nur Nummern mit mindestens 1,8 sicherer Lesungs-Summe im Run.

### 4. Ausschluss und Lückenfüllung

Stücke ohne Nummer bekommen Punkt für Punkt die gerade freie Nummer (keine andere Position der
Mannschaft hält sie), deren Vorbild am ähnlichsten ist (Abstand ≤ 1). Positionen außerhalb von
Stücken (Kontakt, zu kurze Stücke) zwischen zwei Nummern eines Wegs übernehmen bis 5 s die
Nummer davor (erste Hälfte) bzw. danach.

### 5. Spielbericht und Tracker (aus dem Ziel, geprüft)

- Tracker im Profil „langsam“: `hb detect` berechnet Embeddings bereits nur auf
  Erkennungsframes, weitergeführte Kästen haben keins – keine Änderung nötig.
- Torschützen aus dem Spielbericht als Anker: nicht umgesetzt. Die Zuordnung erreicht das Ziel
  ohne sie; die Torschützen-Erkennung selbst (1 von 4) bleibt eine eigene Baustelle, weil
  `hb goals` den Werfer über den nächsten Angreifer und eigene Nachlesungen bestimmt.

## Risks / Trade-offs

- Gewichte am Prüfsatz eingestellt; deshalb zweiter, unabhängiger Prüfsatz (55 Positionen an
  15 anderen Zeitpunkten, blind beschriftet, `gt_numbers_holdout.csv`).
- Der Prüfsatz enthält nur Positionen, an denen ein Mensch die Nummer im Umfeld ±3 s lesen
  kann; Positionen, die nur per Ausschluss eine Nummer bekommen, sind darin seltener.
- Nicht-Spieler (Schiedsrichter, Zuschauer am Rand), die als Feldspieler gelten, bekommen
  ebenfalls Nummern; sie zählen im Anteil mit.
