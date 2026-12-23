# Proposal

## Why

Die Szenenliste entsteht heute nur automatisch: aus Spielbericht, Anzeigetafel, Uhr und Video.
Im Viewer kann man eine Szene bestätigen oder verwerfen und bei Toren und Fehlwürfen Ecke,
Ausgang und Werfer setzen. Eine Szene, die fehlt oder an der falschen Stelle liegt, kann man
nicht korrigieren. Ein Beispiel ist das Spiel vom 19.12.2026 (Frid/Mühl): Das 1:0 von #34 aus
Berichtszeile 1 (Spielzeit 00:38) liegt bei 105–121 s im Video, und dort fällt kein Tor. Den
echten Torwurf kann man weder taggen, noch kann man die Szene dorthin verschieben. Trainer müssen
selbst taggen und alles an einer Szene ändern können, und die Änderung muss jeden neuen Lauf
überstehen.

## What Changes

- **Eigene Szenen taggen**, auf zwei Wegen:
  - **Schnell:** Taste S am Abspielkopf öffnet ein Menü für Art, Team, Rückennummer und Notiz.
    Die Szene reicht nach Art vor und nach dem Abspielkopf, beim Tor z. B. 8 s davor bis 3 s
    danach.
  - **Genau:** Mit I und O markiert man Beginn und Ende eines Bereichs, danach öffnet S dasselbe
    Menü für diesen Bereich.
  - Eigene Szenen bekommen einen stabilen Schlüssel `hand:<n>`, Quelle `hand` und Sicherheit 1.
    Man kann sie wieder löschen.
- **Jede Szene ändern**: Taste E öffnet am Abspielkopf einen Editor. Änderbar sind:
  - Art, Team, Rückennummer und eine Freitext-Notiz;
  - Beginn, Ende und Moment, jeweils mit „auf Abspielkopf“ oder in 0,5-s-Schritten.

  Taste M verschiebt die ganze Szene so, dass ihr Moment am Abspielkopf liegt. Geänderte Felder
  sind in Liste und Editor als „von Hand“ markiert und lassen sich einzeln zurücksetzen.
- **Berichtstore verschieben**: Verschiebt man ein Tor oder 7m-Tor aus dem Bericht (M oder
  Moment im Editor), bleibt es mit Berichtszeile, Schütze und Spielstand verbunden. Der neue
  Moment landet in `goal_edits.json`, und `hb goals` übernimmt ihn als Wurfzeitpunkt
  (`method` = `hand`). Danach rechnen `hb phases`, `hb stats` und `hb scenes` mit der neuen Zeit,
  ebenso Wurfbild und Statistik. Bis zum nächsten Lauf zeigt der Viewer die Szene schon an der
  neuen Stelle.
- **Werfer bei Toren per Rechtsklick**: Wie bei Fehlwürfen setzt der Rechtsklick auf einen
  Spieler „Werfer (Tor)“, also Nummer und Wurfposition. Das ist nötig, wenn die Torsuche den
  Schützen an der falschen Stelle gefunden hat.
- `scene_edits.json` speichert zusätzlich Zeiten, Art, Seite, Nummer, Notiz und die eigenen
  Szenen. Alte Dateien bleiben gültig. Das ist kein **BREAKING**: neue Felder sind optional.

## Capabilities

### New Capabilities
- `scene-tagging`: Eigene Szenen im Viewer anlegen, ändern, verschieben und löschen, Speicherung
  in `scene_edits.json` und `goal_edits.json`, Anwendung durch `hb scenes` und `hb goals`.

### Modified Capabilities
- `scene-review`: Der Szenenschlüssel kennt zusätzlich `hand:<n>`. „Entscheidungen überstehen
  einen neuen Lauf“ gilt auch für Änderungen und eigene Szenen.
- `shot-chart`: Neue Anforderungen: Die Wurfposition eines Tors kann von Hand kommen und hat
  dann Vorrang. Die Position aus `goals.json` gilt nur, wenn ihr Wurfzeitpunkt zum Moment der
  Szene passt.

## Impact

- `crates/scenes`: `Edit` und `EditsFile` bekommen neue Felder, `apply_edits` setzt sie, eigene
  Szenen kommen hinzu, Tests.
- `crates/goals` und `crates/hb/src/cmd/goals.rs`: `goal_edits.json` lesen, Moment von Hand.
- `crates/rundir`: Pfad `goal_edits.json`. `crates/library` (`graph.rs`, `analysis.rs`):
  Schritt `goals` gilt als veraltet, wenn sich die Datei ändert (wie `number_edits.json`).
- Viewer `spielwerk/src/app.rs`, `model.rs`, `timeline.rs`:
  - Tasten S, I, O, E, M und Entf;
  - Menü bzw. Editor (egui);
  - Speichern (`save_reviews` wird zu einem allgemeinen Speichern der Änderungen);
  - Markierung des I/O-Bereichs auf der Zeitleiste.
- `hb clips` und `hb report` übernehmen eigene Szenen ohne Änderung, weil sie `scenes.json`
  lesen. Die Notiz erscheint in der Liste des Reports.
- README: Abschnitt „Prüfen“ um Taggen und Ändern erweitern.
