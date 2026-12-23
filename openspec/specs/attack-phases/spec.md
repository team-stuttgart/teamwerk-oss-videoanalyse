# attack-phases Specification

## Purpose
Automatisch erkannte Angriffsphasen je Team und Spielpausen, damit Trainer das Netto-Spiel
ansehen und Angriffe eines Teams gezielt zusammenschneiden können.

## Requirements

### Requirement: Angriffsphasen aus der Aufstellung
`hb phases` SHALL aus `tracks.csv` in Schritten von 0,5 s den Schwerpunkt der Feldspieler beider
Teams bestimmen. Liegt er mindestens 4 m von der Mittellinie entfernt, SHALL das Team als
angreifend gelten, dessen Feldspieler im Mittel weiter vom Tor dieser Hälfte entfernt stehen.
Aufeinanderfolgende Schritte desselben Angreifers SHALL einen Angriff bilden. Ein Wechsel
SHALL erst nach 3 s gelten, Lücken in der Feldmitte SHALL zwischen zwei Angriffen geteilt
werden. Angriffe unter 4 s SHALL entfallen.

#### Scenario: Testlauf
- **WHEN** `hb phases` auf `runs/leonberg-2026-09-20-h1` läuft
- **THEN** liegen alle vier Tore jeweils in einem Angriff des treffenden Teams

#### Scenario: Kurzes Durcheinander
- **WHEN** der Schwerpunkt für 2 s in die andere Hälfte wandert und zurückkommt
- **THEN** bleibt es ein Angriff

### Requirement: Sicherheit der Angriffe
Jeder Angriff SHALL eine Sicherheit tragen: den Anteil der Schritte, in denen die Torhüter-Seite
denselben Angreifer ergibt (sofern Torhüter erkannt sind), multipliziert mit dem Anteil der
Schritte mit mindestens vier Feldspielern je Team. Angriffe unter 0,75 Sicherheit oder über
90 s Dauer SHALL zu prüfen sein.

#### Scenario: Widersprüchliche Merkmale
- **WHEN** in einem Angriff die Torhüter-Seite in der Hälfte der Schritte das andere Team ergibt
- **THEN** hat der Angriff höchstens 0,5 Sicherheit und ist zu prüfen

### Requirement: Pausen
`hb phases` SHALL Pausen aus den stimmigen Uhr-Ankern ableiten. Vor dem ersten Anker SHALL die
Zeit bis zum Anpfiff (Video − Spielzeit des Ankers) Pause sein. Wächst der Versatz zwischen
zwei Ankern um mehr als 5 s, SHALL eine Pause dieser Länge entstehen, gelegt in das Fenster mit
der geringsten mittleren Spielergeschwindigkeit dazwischen. Ohne Anzeigetafel SHALL es keine
Pausen geben, und der Befehl SHALL das melden. Angriffe SHALL nicht in Pausen hineinreichen.

#### Scenario: Vor dem Anpfiff
- **WHEN** der erste stimmige Anker Video 37,6 s und Spielzeit 25 s zeigt
- **THEN** ist 0–12,6 s eine Pause, und dort beginnt kein Angriff

#### Scenario: Auszeit
- **WHEN** der Versatz zwischen zwei Ankern von 13 s auf 73 s springt
- **THEN** gibt es dazwischen eine Pause von 60 s

### Requirement: Netto-Spielzeit
`phases.json` SHALL Brutto (Länge des Bereichs) und Netto (Brutto ohne Pausen) enthalten. Der
Viewer SHALL beides in der Kopfzeile zeigen.

#### Scenario: Kopfzeile
- **WHEN** der Viewer einen Run mit `phases.json` öffnet
- **THEN** steht in der Kopfzeile „Netto m:ss von m:ss“

### Requirement: Angriffe als Szenen
`hb scenes` SHALL Angriffe aus `phases.json` als Szenen der Art `angriff` aufnehmen. Seite ist
das angreifende Team, das Ergebnis kommt aus den Szenen, deren Anker im Angriff oder bis 2 s
danach liegt: `tor` bzw. `7m` des Angreifers, `strafe` gegen die Abwehr, sonst `ohne_tor`.
Fehlt `phases.json`, SHALL der Befehl wie bisher arbeiten.

#### Scenario: Angriff mit Tor
- **WHEN** ein Angriff Heim von 147 s bis 189 s läuft und das Tor Heim #8 bei 187,2 s fällt
- **THEN** gibt es eine Szene „Angriff Heim · Tor #8 · 2:1“ mit `detail` = `tor`

### Requirement: Besitz-Band und Pausen überspringen
Der Viewer SHALL Angriffe als Band in Teamfarbe und Pausen grau über der Zeitleiste zeigen. Mit
Taste P oder Schalter SHALL „Pausen überspringen“ umschalten. Ist es an und erreicht der
Abspielkopf beim Abspielen eine Pause, SHALL das Video an ihr Ende springen. Angriffe SHALL in
der Szenenliste als eigener Filter-Chip erscheinen, der anfangs aus ist.

#### Scenario: Über den Anpfiff springen
- **WHEN** „Pausen überspringen“ an ist und der Nutzer bei 0 s abspielt
- **THEN** springt das Video auf das Ende der Pause vor dem Anpfiff

### Requirement: Angriffsende am Ballverlust
`hb phases` SHALL das Ende eines Angriffs, auf den ein Angriff der anderen Mannschaft folgt, auf
den Ballverlust legen, wenn dieser im Angriff liegt und höchstens 8 s vor dessen bisherigem Ende.
Ballverluste SHALL sein: ein Tor der angreifenden Mannschaft mit Torzeitpunkt aus `goals.json`,
oder das gemeinsame Kehrtmachen aller Feldspieler wie beim Rückzug. Der Grund SHALL als
`end_source` (`tor`, `7m_tor`, `wechsel`) im Angriff stehen.

#### Scenario: Wechsel vorgezogen
- **WHEN** ein Angriff von Heim bei 40 s endet und der Ballverlust bei 36,5 s liegt
- **THEN** endet der Angriff bei 36,5 s, der folgende beginnt dort, und `end_source` ist `wechsel`

#### Scenario: Zu früh
- **WHEN** der Ballverlust mehr als 8 s vor dem Ende des Angriffs liegt
- **THEN** bleibt das Ende unverändert

### Requirement: Mannschaftsbesitz aus den Angriffsphasen
`hb stats` SHALL den Ballbesitz je Mannschaft in `stats/possession.csv` aus den Angriffsphasen
nehmen, wenn `phases.json` vorliegt, sonst aus den Ballfunden.

#### Scenario: Testlauf
- **WHEN** die Angriffsphasen am Leonberg-Run gegen `possession_gt.csv` gemessen werden
- **THEN** stimmt die Mannschaft in mindestens 80 % der Sekunden mit Ballhalter
