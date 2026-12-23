# Proposal

## Why

Stufe 2 im Entwurf („Netto“): Ein Spielvideo besteht zu großen Teilen aus Zeit ohne Spiel
(vor dem Anpfiff, Auszeiten, Halbzeit). Gefragt ist außerdem „alle Angriffe Heim“ oder „alle
Abwehrphasen“ als Zusammenschnitt. Dafür braucht es Angriffsphasen je Team und Pausen,
automatisch und ohne Handarbeit.

Der Ballort ist für eine Erkennung über den Ball zu unsicher (Change `ball-possession`: 48 %
richtig). Die Aufstellung reicht aber aus: Im Positionsangriff steht das Spiel in einer
Hälfte, und die Abwehr steht näher am eigenen Tor als die Angreifer. Am Leonberg-Lauf
(0–300 s) stimmen zwei unabhängige Merkmale, Abwehr näher am Tor und Torhüter-Seite, in 96 %
der Sekunden überein, und vor allen vier Toren greift das Team an, das danach trifft.

## What Changes

- **`hb phases --run DIR`** schreibt `phases.json`:
  - Angriffe je Team (Beginn, Ende, Dauer, Sicherheit) aus `tracks.csv`;
  - Pausen: vor dem Anpfiff sowie Sprünge im Uhrversatz Video − Spielzeit (Uhr stand),
    jeweils dort angesetzt, wo sich die Spieler am wenigsten bewegen;
  - Netto- und Brutto-Spielzeit des Bereichs.
- **`hb scenes`** übernimmt die Angriffe als Szenenart `angriff`, sofern `phases.json` vorliegt.
  Das Ergebnis kommt aus den übrigen Szenen: `tor`, `7m`, `strafe` (gegen die Abwehr) oder
  `ohne_tor`. Titel zum Beispiel „Angriff Heim · Tor #8 · 2:1“, Schlüssel
  `angriff:<seite>:<beginn in s>`.
- **`hb analyze`**: Schritt `phases` vor `scenes`.
- **Viewer:**
  - **Besitz-Band** in der Zeitleiste: Angriffe in Teamfarbe, Pausen grau.
  - **Pausen überspringen:** Taste P oder Schalter. Beim Abspielen springt der Viewer über
    Pausen hinweg.
  - In der Kopfzeile steht „Netto m:ss von m:ss“.
  - Angriffe sind in der Liste ein eigener Chip, der anfangs aus ist (sonst etwa 20 Einträge
    je 10 min).
- **`hb clips --kind angriff --side heim`** funktioniert damit ohne weitere Änderung.

## Capabilities

### New Capabilities
- `attack-phases`: Angriffsphasen je Team und Pausen aus den Spielerwegen und der Spieluhr,
  als Szenen und Besitz-Band im Viewer, Pausen überspringbar.

### Modified Capabilities
(keine; Erweiterungen von `scene-list` und `scene-viewer` stehen hier, beide Changes sind noch
nicht archiviert)

## Impact

- Neues Paket `internal/phases` und Befehl `hb phases`, `rundir.PhasesJSON`; `internal/scenes`
  (Angriffe übernehmen, Ergebnis); `cmd/hb/analyze.go`.
- Viewer: `model.rs` (Phasen laden, Pausen, Netto), `timeline.rs` (Band), `app.rs`
  (P, Kopfzeile, Chip).
- Nicht enthalten: Angriffsart (Positionsangriff, Konter, 2. Welle) und die Matrix
  Angriffsart × Ergebnis. Die kommen in einem eigenen Change, ebenso Wurf und Ballverlust als
  Ergebnis.
