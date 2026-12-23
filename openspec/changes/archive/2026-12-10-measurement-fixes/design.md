# Design

## Context

Übergabe aus dem M2-Lauf (`~/hb/m2/UEBERGABE.md`, 07.10.2026). Nachgemessen am Run
`leonberg-2026-09-20-h1`:

| Prüfung | Ergebnis |
|---|---|
| Beschriftete Halter-ID liegt im aktuellen `tracks.csv` am Klick | 2 von 100 |
| Halter-Sekunden richtig, Halter per Klick neu zugeordnet | 33 von 100 (52 falscher Halter, 15 als frei geschätzt) |
| Vorlagen je Ziffer 0–9 (`digits.json`) | 0 6 74 116 46 14 27 0 72 0 |

Nach dem Change, gleicher Run, gleiche `possession.csv`: **55 von 114 Spielsekunden richtig
(48 %)** statt 9 (8 %); alle Halter-Klicks fanden einen Weg. `hb stats`: heim 167 s, gast
122 s, 50 Wechsel, 104 Pässe, 96 Ballverluste.

## Decisions

### 1. Halter der Wahrheit über den Klick

`possession.HolderAt` ordnet einen Klick der Person zu, in deren (um 30 % erweiterten) Box er
liegt, bei mehreren der nächsten Box-Mitte. Das Beschriftungswerkzeug nutzt das bereits; die
Auswertung nutzt jetzt dieselbe Funktion auf den Personen des aktuellen `tracks.csv` im
beschrifteten Frame (±2 Frames, falls der Weg dort nur vorhergesagt ist). Die Personen-Liste
(`PeopleAt`) teilen sich Werkzeug und Auswertung, damit die Regel nicht zweimal existiert.
Findet sich kein Weg am Klick, zählt die Sekunde als Spielsekunde, aber nie als richtig, und
die Ausgabe nennt die Anzahl. Verworfen: Zuordnung über die Rückennummer (zu wenige Wege mit
Nummer) und die gespeicherte Track-ID als Rückfall (genau das ist falsch).

### 2. stats aus `possession.csv`

`possession.csv` hat je 0,2 s Zustand und Halter-Weg. `hb stats` liest daraus `BallAt`
(Halter oder −1 für frei/Pause); sortiert wird nach Zeit, da die Datei keine Frames hat.
Fehlt `flights.json`, entstehen Ballwechsel aus Halterwechseln: Halter, die kürzer als 0,4 s
den Ball haben, zählen nicht (Sprünge zwischen eng stehenden Spielern); aufeinanderfolgende
Halter mit verschiedenen Wegen ergeben einen Wechsel, den `Passes` wie bisher in Pass
(gleiche Mannschaft) und Ballverlust trennt. Weg-Wechsel derselben Person zählen dadurch
fälschlich als Pass – bekannte Einschränkung, solange die Wege die Person wechseln.

### 3. Vorlagen-Rückfall

Die Vorlagen lernt `hb players` aus sicheren Lesungen und gibt ihre Anzahl je Ziffer schon
aus; verwendet werden sie nur in `hb goals` (Lenient-Modus, Torschützen).
`Templates.Classify` liefert nichts, sobald eine Kadernummer der passenden Stellenzahl eine
Ziffer ohne Vorlage hat. Sonst wäre der Anteil `1/sum` über eine unvollständige Auswahl
gerechnet und eine sichere Falschlesung möglich (Test: 71 ohne Vorlage für 7 wurde vorher
als 11 gelesen). Folge am Leonberg-Run: Kader mit 0, 7, 9 in zweistelligen Nummern → der
Rückfall fällt für zweistellige Ausschnitte ganz weg. Warum die 7 nie sicher gelesen wird,
klärt dieser Change nicht.

Gemessen mit `hb goals` am Leonberg-Run (Stimmen je Nummer):

| Tor | Bericht | vorher | nur Vorlagen-Fix | + einstellig nur mit zwei Lesern |
|---|---|---|---|---|
| 1:0 | #21 | 7: 1,35, 8: 1,28 → #7 | → #7 | keine → **#?** |
| 1:1 | #73 | 30: 0,10 → #30 | → #30 | → #30 |
| 2:1 | #8 | 8: 14,9, 7: 14,1 → #8 | 7: 15,2, 8: 14,3 → #7 | 8: 0,09 → **#8** |
| 2:2 | #77 | 77: 4,4, **32: 3,4**, **22: 1,1** → #77 | 77: 5,7, 30: 0,2 → #77 | → #77 |
| richtig | | 2 von 4 | 1 von 4 | **2 von 4**, 1 falsch statt 2 |

Bei 2:2 zeigt sich der Fehler, den die Änderung behebt: Ausschnitte der 77 bekamen über die
Vorlagen die Stimmen 32 und 22. Das Tor 2:1 war vorher wie nachher eine knappe
Entscheidung zwischen 8 und 7 (unter 1 von etwa 29 Stimmen). Die Stimmen für die einstellige 7
stammen aus dem Lenient-Lesen, das einstellige Nummern ohne zweiten Leser zulässt.
`number-coverage` hat für `hb players` gezeigt, dass solche 7-Lesungen fast nie stimmen.

### 4a. Einstellige Torschützen nur mit zwei Lesern

`hb goals` liest im Lenient-Modus mit dem CRNN. Eine einstellige Lesung zählt jetzt nur, wenn
PP-OCR auf demselben Ausschnitt gegen denselben Kader dieselbe Nummer liest (PP-OCR läuft nur
für einstellige Lesungen, Rechenzeit unverändert). Das ist die Regel aus `hb players`
(`jersey.Calibrated`). Folge: 1:0 hat keine Nummer mehr statt einer falschen. Für 2:1 bleibt
die richtige 8, aber nur mit 0,09 Stimmen – ein knapper Beleg.

### 5. Einschränkung stats

Ballwechsel aus Halterwechseln erben die Fehler des Ballorts (48 % richtig): 96 Ballverluste
in 300 s sind zu viele. Die Zahlen sind jetzt vorhanden, aber nicht belastbar, bis der Ballort
besser wird.

### 4. m2-dist

`make m2-dist` kopiert aus `runs/leonberg-2026-09-20-h1`; der Ordner kommt aus
`~/hb/m2/runs/` (nicht versioniert, `runs/` steht in `.gitignore`).
