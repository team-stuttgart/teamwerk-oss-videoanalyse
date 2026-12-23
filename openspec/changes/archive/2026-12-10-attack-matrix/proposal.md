# Proposal

## Why

Stufe 2, zweiter Teil im Entwurf: „erste Matrix: Angriffsart × Ergebnis“. Trainer fragen
nicht nach einzelnen Angriffen, sondern etwa: „Wie oft treffen wir aus dem Konter?“ oder
„Was passiert in Überzahl?“. Ein Klick auf eine Zelle soll die passenden Szenen zeigen und
exportierbar machen. Mit `attack-phases` gibt es Angriffe und ihr Ergebnis, es fehlt die Art.

## What Changes

- **Angriffsart** je Angriff in `hb scenes`, als Kategorie der Szene (`categories`):
  - `konter`: bis 8 s vom Beginn bis zum Abschluss;
  - `zweite_welle`: bis 15 s;
  - `positionsangriff`: länger, und immer bei einem 7m als Ergebnis (Standard);
  - zusätzlich `ueberzahl` / `unterzahl`, wenn der Angriff in einer Überzahl-Szene beginnt.
  Abschluss ist der Anker des Ergebnisses (Tor, 7m, Strafe), sonst das Ende des Angriffs.
- **`hb clips`** bekommt die Filter `--kategorie` (z. B. `konter,zweite_welle`) und
  `--ergebnis` (`tor,7m,strafe,ohne_tor`).
- **Viewer:** Die rechte Spalte erhält einen zweiten Reiter „Matrix“:
  - Kennzahlen je Team: Angriffe, Anteil mit Tor, mittlere Dauer, Konter.
  - Matrix mit den Zeilen Positionsangriff, Konter, 2. Welle, Überzahl, Unterzahl und den
    Spalten Tor, 7m, 2 min, ohne Tor.
  - Ein Klick auf eine Zelle filtert die Szenenliste auf diese Angriffe und wechselt zu
    „Szenen“. Ein Chip zeigt die Auswahl und hebt sie wieder auf. J/K springen innerhalb der
    Auswahl.

## Capabilities

### New Capabilities
- `attack-matrix`: Angriffsart je Angriff, Matrix Angriffsart × Ergebnis im Viewer mit
  Sprung zu den Szenen, Export nach Kategorie und Ergebnis.

### Modified Capabilities
(keine; Erweiterungen der offenen Changes `attack-phases`, `scene-clips` und `scene-viewer`
stehen hier)

## Impact

- Go: `internal/scenes` (Feld `categories`, Art im Angriff), `internal/clips` (Filter),
  `cmd/hb` (Flags), README.
- Rust: `model.rs` (Felder `detail`, `categories`, Matrix, Kennzahlen, Filter),
  `app.rs` (Reiter, Matrix, Auswahl-Chip).
- Nicht enthalten: Ergebnisse „gehalten“, „vorbei“ und „Ballverlust“ (brauchen Würfe bzw.
  Ballbesitz), Matrix über mehrere Spiele (Stufe 6).
