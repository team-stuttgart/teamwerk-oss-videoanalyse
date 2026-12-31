# Proposal

## Why

Heute werden die Rollen in jedem Spiel neu ermittelt. k-means bildet Farbgruppen,
`teams.Propose` rät daraus Mannschaften, Torhüter und Schiris, und im Bildschirm „Farbgruppen
zuordnen“ bestätigt man das von Hand. Dabei passieren immer wieder dieselben Fehler:

- **Heim oder Gast unklar**: Ob eine Farbe Heim oder Gast ist, entscheidet nur ein früheres
  Spiel im selben Ordner. Ohne ein solches Spiel steht der Vorschlag auf „bitte prüfen“.
- **Ähnliche Farben verschmelzen**: Ein dunkelrotes Trikot mit weißer Nummer misst fast so grau
  wie das Schiri-Shirt. Erst ein Abgleich mit Farbe und Aussehen (`Classifier`) trennt die beiden.
- **Viel Handarbeit**: Man denkt in Farbgruppen statt in Rollen, verschiebt Beispielbilder und
  baut die Gruppen neu.

Dabei ist das Wichtigste vorher bekannt: Die eigene Mannschaft trägt in jedem Spiel einen ihrer
wenigen Trikotsätze (Heim, Auswärts, Torwart). Aus TeamWERK wissen wir außerdem, ob das Spiel ein
Heim- oder ein Auswärtsspiel ist. Wenn diese Farben einmal hinterlegt sind, stehen zwei der fünf
Rollen schon vor der Messung fest. Die übrigen drei (gegnerische Feldspieler, gegnerischer
Torwart, Schiris) ergeben sich aus Position und Anzahl auf dem Feld.

## What Changes

- **Trikotsätze der eigenen Mannschaft**: Je Vereinsteam (Kurzname aus TeamWERK, z. B. `mB2`)
  hinterlegt man einmal den Heim- und den Auswärtssatz und einen oder mehrere Torwartsätze, jeweils
  mit Trikot- und Hosenfarbe. Gespeichert wird das in `trikots.json` im Spiele-Ordner. Eingeben
  kann man die Farben in SpielWERK per Farbwähler oder per Pipette aus einem Beispielbild.
- **Welcher Satz im Spiel**: `match.json` merkt sich die Seite des Vereins (`club_side`, beim
  Import aus TeamWERK). Daraus wird vorbelegt: Heimspiel heißt Heimsatz, Auswärtsspiel heißt
  Auswärtssatz. Das System prüft die Vorbelegung an den gemessenen Farben und schlägt den anderen
  Satz vor, wenn der besser passt. Der Nutzer bestätigt die Wahl einmal je Spiel (`kit` in
  `match.json`).
- **Rollen aus Farbe, Position und Anzahl**: `hb teams` setzt die Rollen nach diesen Regeln:
  - Die Personen in der Farbe des gewählten Satzes sind die eigenen Feldspieler. Wer im
    Torwartsatz meist im Torraum steht, ist der eigene Torwart.
  - Unter den übrigen Personen auf dem Feld ist die Farbfamilie mit den meisten Personen
    gleichzeitig der Gegner. Typisch sind bis zu 6 Feldspieler, bei leerem Tor 7.
  - Wer sonst meist im Torraum des Tors steht, an dem der Gegner verteidigt, ist der gegnerische
    Torwart, höchstens einer gleichzeitig.
  - Eine kleine Familie, die über das ganze Feld läuft und kaum in den Torraum kommt, sind die
    Schiris, höchstens 2 gleichzeitig.
  - Seite (Heim/Gast) und Rollenbezeichnung (`heim`, `gast`, `tw_heim`, `tw_gast`, `schiri`,
    `verwerfen`) folgen aus `club_side`. Die frühere Herleitung über andere Spiele im Ordner
    (`knownTeams`) entfällt, wenn Trikots hinterlegt sind.
- **Ausschluss**: Personen außerhalb des Felds, auf der Bank und am Kampfgericht (die heutigen
  Prüfungen `onCourt`, `seatedSpectator`, `seatedAtSideline`) zählen bei keiner Rolle mit und
  erscheinen nicht als Beispiel.
- **Bestätigungsbildschirm in SpielWERK**: Fünf Karten (eigene Feldspieler, eigener Torwart,
  Gegner Feldspieler, Gegner Torwart, Schiri) mit Beispielbildern über das Video verteilt und
  einer sechsten, eingeklappten Karte „Verworfen“. Jede Karte zeigt, wie gut die Wahl trifft:
  - hinterlegte und gemessene Farbe nebeneinander, mit Farbabstand und einer Ampel;
  - wie viele Personen dieser Rolle gleichzeitig im Feld stehen, gegen die erwartete Anzahl
    (6 / 1 / 6 / 1 / 2);
  - Anteil der Grenzfälle mit den unsichersten Beispielen zuerst.
  Einzelne Bilder lassen sich wie bisher in eine andere Rolle legen; das wird ein Beispiel des
  `Classifier`.
- **Rückfall**: Ist für die eigene Mannschaft nichts hinterlegt oder fehlt `club_side`, läuft
  alles wie heute (k-means, `Propose`, Farbgruppen-Bildschirm). Der Bildschirm bietet dann an,
  die gemessenen Farben als Trikotsatz zu speichern.

Nicht Teil dieser Change:
- Trikots von Gegnern hinterlegen. Der Gegner bleibt die andere große Farbfamilie.
- Änderungen an `teams.json` als Schnittstelle zu `hb players` und den späteren Schritten. Rollen
  und Zentren bleiben, wie sie sind.
- Änderungen am TeamWERK-Server.

## Capabilities

### New Capabilities
- `team-roles`: Trikotsätze der eigenen Mannschaft, Wahl des Satzes je Spiel, Rollen aus Farbe,
  Position und Anzahl, Ausschluss von Bank und Rand, Bestätigung mit Trefferanzeige.

### Modified Capabilities
<!-- keine: die Farbgruppen hatten bisher keine eigene Spec -->

## Impact

- Go: `internal/teams` (Satz-Abgleich, neue Regeln neben `Propose`), `internal/players/teamsprop.go`,
  `internal/events/file.go` (`club_side`, `kit`), `internal/teamwerk` (Import schreibt
  `club_side`), `internal/library` (`trikots.json`, Status).
- Rust: die gleichen Crates (`teams`, `players`, `events`, `teamwerk`, `library`), gleiche Ausgabe
  wie Go. In SpielWERK `spielwerk/src/teams.rs` (Bestätigung) und ein neuer Editor für
  Trikotsätze in der Spieleverwaltung.
- Dateien: neu `trikots.json` (Spiele-Ordner). `match.json` bekommt `club_side` und `kit`. Das
  Format von `teams.json` bleibt gleich. `teams_proposal.json` bekommt Kennzahlen je Rolle für die
  Trefferanzeige.
- README: Abschnitt „Farbgruppen“ neu schreiben.
