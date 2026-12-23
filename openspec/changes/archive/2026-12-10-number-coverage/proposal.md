# Proposal

## Why

Nach `accelerate-tracking-reid` tragen am Testausschnitt (0–300 s) nur 39,5 % der
Feldspieler-Positionen eine Rückennummer. Ein von Hand beschrifteter Prüfsatz (122 Positionen,
30 Zeitpunkte) zeigt außerdem: nur 28 % der geprüften Positionen tragen die richtige Nummer,
14 % eine falsche, 58 % keine. Ursachen:

- Der Ziffernleser (allgemeines Text-CRNN von 2021) liest kursive Nummern falsch und trotzdem
  sicher (Gast-77 als Heim-11 mit 0,99), weil gegen die Nummern beider Mannschaften decodiert
  wird.
- Wege wechseln mitten im Spiel die Person; eine Nummer je Weg-Abschnitt kann dann nicht
  stimmen.
- Klar lesbare Momente wirken nur auf den eigenen Abschnitt; das Wissen, dass je Mannschaft
  höchstens sechs Feldspieler gleichzeitig spielen und jede Nummer nur einmal vorkommt, wird
  nicht genutzt.

Ziel: für 90 % des Spielablaufs (Feldspieler-Positionen) eine Nummer, die überwiegend stimmt.

## What Changes

- **Prüfsatz und Messwerkzeug**: Handbeschriftung (Frame, Fußpunkt, Nummer) im Run
  (`gt_numbers.csv`); die Kette meldet Anteil mit Nummer und, falls vorhanden, richtig/falsch.
- **Besserer Ziffernleser**: PP-OCR-Erkennungsmodell über ONNX Runtime, Decodierung nur gegen
  den Kader der Mannschaft, deren Trikotfarbe die Erkennung zeigt.
- **Schwache Lesungen zählen**: Lesungen unter der Sicherheitsschwelle gehen als
  Wahrscheinlichkeit in die Zuordnung ein statt verworfen zu werden.
- **Wegstücke statt Wege**: Wege werden an Stellen getrennt, an denen sie die Person wechseln
  können (enger Kontakt mit einem Mitspieler, Lücke, Auswechselraum).
- **Globale Zuordnung**: Nummern werden allen Wegstücken einer Mannschaft gemeinsam zugeordnet –
  aus Lesungen, Erscheinungsbild (Vorbilder sicher gelesener Spieler) und dem Ausschluss
  (eine Nummer gleichzeitig nur einmal, höchstens sechs Feldspieler).
- **Spielbericht als Anker**: Torschützen von 7m-Toren (Position bekannt) gehen als Beleg ein.
- **Tracker im Profil „langsam“**: Erscheinungsbild nur auf Erkennungsframes vergleichen.

## Capabilities

### Modified Capabilities
- `player-identity`: Nummern über Wegstücke und globale Zuordnung, Prüfsatz-Messung.

## Impact

- `internal/jersey` (neuer Leser), `internal/identity` (Wegstücke, Zuordnung),
  `internal/players`, `internal/mot`, Makefile (`make models` lädt das PP-OCR-Modell).
- Neue optionale Run-Datei `gt_numbers.csv` (Handbeschriftung).
