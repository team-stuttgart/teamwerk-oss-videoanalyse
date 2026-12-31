# Spec Delta

## ADDED Requirements

### Requirement: Trikotsätze der eigenen Mannschaft
Das System SHALL je Vereinsteam (Kurzname wie `mB2`) einen Heimsatz, einen Auswärtssatz und einen
oder mehrere Torwartsätze speichern, jeweils mit Trikot- und Hosenfarbe (sRGB). Gespeichert wird
in `trikots.json` im Spiele-Ordner. Alle Spiele dieses Teams in dem Ordner SHALL diese Sätze
nutzen, ohne sie erneut einzugeben.

#### Scenario: Einmal hinterlegt
- **WHEN** für `mB2` Heim „weiß/schwarz“, Auswärts „rot/rot“ und Torwart „gelb/schwarz“ hinterlegt sind und ein neues Spiel von `mB2` geladen wird
- **THEN** schlägt `hb teams` die Rollen mit diesen Farben vor, ohne dass etwas eingegeben wird

#### Scenario: Unvollständiger Satz
- **WHEN** für ein Team nur der Heimsatz hinterlegt ist und es auswärts spielt
- **THEN** nutzt das System den Heimsatz nur, wenn die gemessenen Farben dazu passen, und sonst den Rückfall ohne Trikotsätze

### Requirement: Satz je Spiel aus TeamWERK, bestätigt
Das System SHALL die Seite des Vereins (`club_side`: `heim` oder `gast`) beim Import aus TeamWERK
in `match.json` schreiben. Der Satz SHALL damit vorbelegt werden: Heimspiel heißt Heimsatz,
Auswärtsspiel heißt Auswärtssatz. Das System SHALL die Vorbelegung an den gemessenen Farben
prüfen und auf einen besser passenden Satz hinweisen. Die gewählte Variante SHALL als `kit` in
`match.json` stehen, sobald der Nutzer sie bestätigt.

#### Scenario: Auswärtsspiel im Heimtrikot
- **WHEN** das Spiel laut TeamWERK auswärts ist, die größte Familie auf dem Feld aber deutlich näher am Heimsatz liegt als am Auswärtssatz
- **THEN** zeigt der Bestätigungsbildschirm „Heimsatz passt besser“ und bietet den Wechsel an; ohne Bestätigung gilt das Spiel als nicht zugeordnet

#### Scenario: Spiel ohne TeamWERK
- **WHEN** `match.json` kein `club_side` enthält
- **THEN** fragt der Bestätigungsbildschirm, auf welcher Seite der Verein spielt, bevor er Trikotsätze nutzt

### Requirement: Rollen aus Farbe, Position und Anzahl
Ist ein Satz gewählt, SHALL `hb teams` jeder Farbgruppe eine Rolle geben, die den Regeln unten
folgt. Gezählt werden nur Personen im Feld, die nicht sitzen (Ausschluss siehe unten).
- Eigene Feldspieler: Farbgruppen, deren Trikot- und Hosenfarbe zum gewählten Satz passt.
- Eigener Torwart: Farbgruppen, die zu einem Torwartsatz passen und überwiegend im Torraum stehen.
- Gegner Feldspieler: unter den übrigen die Farbfamilie mit den meisten Personen gleichzeitig.
- Gegner Torwart: eine übrige Familie mit hohem Torraum-Anteil, im Mittel höchstens eine Person
  gleichzeitig.
- Schiri: eine übrige Familie mit wenig Torraum-Anteil, im Mittel höchstens 2,5 Personen
  gleichzeitig.
- Alle anderen Gruppen werden verworfen.
Die Rollen SHALL auf die bestehenden Werte von `teams.json` abgebildet werden (`heim`, `gast`,
`tw_heim`, `tw_gast`, `schiri`, `verwerfen`), mit `club_side` als Seite der eigenen Mannschaft.

#### Scenario: Gegner in ähnlicher Farbe wie die Schiris
- **WHEN** der Gegner dunkelrot und die Schiris grau tragen und beide Farbfamilien knapp beieinander liegen
- **THEN** wird die Familie mit etwa 6 Personen gleichzeitig Gegner und die mit etwa 2 Personen gleichzeitig Schiri

#### Scenario: Eigener Torwart im Feldspielertrikot
- **WHEN** die eigene Mannschaft mit 7 Feldspielern ohne Torwart spielt
- **THEN** bleiben diese Personen eigene Feldspieler; der Torwartsatz wird nicht ihren Positionen zugeordnet

#### Scenario: Zwei Torwartsätze
- **WHEN** für das Team zwei Torwartsätze hinterlegt sind und in der ersten Halbzeit der eine, in der zweiten der andere getragen wird
- **THEN** werden beide Farbgruppen eigener Torwart

### Requirement: Bank, Kampfgericht und Rand ausgeschlossen
Das System SHALL Personen außerhalb des Felds (mehr als 0,5 m hinter einer Linie), Sitzende
an den Seitenlinien (Bank, Kampfgericht) und Zuschauer auf der nahen Tribüne nicht für Anzahl,
Torraum-Anteil, Farbabgleich oder Beispielbilder einer Rolle verwenden.

#### Scenario: Auswechselspieler auf der Bank
- **WHEN** Auswechselspieler im Heimtrikot auf der Bank sitzen
- **THEN** zählen sie nicht zur Anzahl der eigenen Feldspieler gleichzeitig und erscheinen nicht als Beispielbild

### Requirement: Bestätigung mit Trefferanzeige
SpielWERK SHALL vor dem ersten `hb players` die fünf Rollen (eigene Feldspieler, eigener Torwart,
Gegner Feldspieler, Gegner Torwart, Schiri) als Karten mit Beispielbildern zeigen, die über das
ganze Video verteilt sind, dazu eine eingeklappte Karte „Verworfen“. Jede Karte SHALL zeigen,
wie gut die Wahl trifft:
- bei den eigenen Rollen hinterlegte und gemessene Farbe nebeneinander, mit Farbabstand und Ampel;
- die mittlere Anzahl gleichzeitig im Feld gegen die erwartete (6, 1, 6, 1, 2);
- den Anteil der Grenzfälle; die unsichersten Bilder stehen vorn.
Einzelne Bilder SHALL sich in eine andere Rolle legen lassen. Bestätigt wird mit einem Klick,
der `kit` in `match.json` und die Rollen in `teams.json` speichert.

#### Scenario: Rolle fehlt
- **WHEN** keine Familie die Regeln für den gegnerischen Torwart erfüllt
- **THEN** zeigt die Karte „Gegner Torwart“ „nicht gefunden“ und lässt sich durch Hineinlegen von Bildern füllen

#### Scenario: Anzahl auffällig
- **WHEN** die Rolle Schiri im Mittel 4 Personen gleichzeitig hat
- **THEN** ist die Anzahl auf der Karte rot markiert

### Requirement: Rückfall ohne Trikotsätze
Ohne Trikotsätze für das Team oder ohne bekannte Seite des Vereins SHALL das System die Rollen
wie bisher vorschlagen (Farbgruppen, Familien, frühere Spiele im Ordner). Nach der Bestätigung
SHALL SpielWERK anbieten, die gemessenen Farben der eigenen Rollen als Trikotsatz des Teams zu
speichern.

#### Scenario: Erstes Spiel eines Teams
- **WHEN** für `mB2` noch nichts in `trikots.json` steht und der Nutzer die Rollen bestätigt
- **THEN** bietet SpielWERK „Als Heimsatz von mB2 speichern“ (bzw. Auswärtssatz, je nach `club_side`) mit den gemessenen Trikot-, Hosen- und Torwartfarben an
