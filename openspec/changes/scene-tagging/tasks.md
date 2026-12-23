# Tasks

## 1. Datenmodell und `hb scenes`

- [x] 1.1 `Scene` um `comment` erweitern; `Edit` um `start_s`, `end_s`, `anchor_s`, `kind`, `side`, `number`, `comment`, `goal_shooter`, `goal_xy`; `EditsFile` um `added` und `next_hand` (D1, D2), in `crates/scenes/src/lib.rs` und `edits.rs`. `load_edits` prüft Zeiten (`start ≤ anchor ≤ end`, Ende ≥ Beginn + 1 s), Art und Seite. Prüfen: Tests in `crates/scenes/src/tests/edits.rs` für alte Datei (nur `status`/`corner`), neue Felder, ungültige Zeiten, unbekannte Art.
- [x] 1.2 `apply_edits` setzt Zeiten, Art (Titel und Kategorien neu, Tor-Felder weg bei anderer Art, D3), Seite, Nummer und Notiz. Prüfen: Tests für Zeitänderung, Art Ballverlust → Angriff, Nummer am Tor, Eintrag ohne Szene wird gemeldet.
- [x] 1.3 Eigene Szenen aus `added` einfügen (`sources` = [hand], `confidence` 1), danach nach `start_s` sortieren und `id` neu vergeben; `hb scenes`-Zusammenfassung zählt eigene Szenen. Prüfen: Test mit zwei eigenen Szenen zwischen automatischen; `hb scenes` auf einem Testlauf mit handgeschriebener `scene_edits.json` gibt sie aus.
- [x] 1.4 Wurfposition von Hand bei Toren (`goal_shooter`/`goal_xy`, Quelle hand) und Regel „Position aus `goals.json` nur, wenn `goal_s` zum Moment passt (±1 s)“ in `shot.rs`. Prüfen: Tests für die Szenarien „Verschobenes Tor vor neuer Torsuche“ und „Werfer setzen“ aus `specs/shot-chart/spec.md`.
- [x] 1.5 Spec-Szenarien „Neu rechnen“, „Ältere Datei“ und „Geänderte Zeit bleibt“ als Tests in `crates/scenes/src/tests/run.rs`. Prüfen: `cargo test -p hb_scenes` grün.

## 2. Torsuche mit Moment von Hand

- [x] 2.1 `goal_edits.json`: Pfad in `crates/rundir`, Typ und Laden in `crates/goals`; unbekannte Berichtszeilen melden und behalten. Prüfen: Tests für fehlende Datei, gültige Datei, Zeile ohne Bericht.
- [x] 2.2 `hb goals` nutzt den Moment von Hand als `goal_s` (`method` = hand), sucht den Schützen in ±2 s und lässt Tafel/Uhr für dieses Tor weg (D4). Prüfen: Test in `crates/goals/src/tests.rs`; am Run vom 19.12. mit `goal_edits.json` für Zeile 1 steht in `goals.json` `method` hand.
- [x] 2.3 `goal_edits.json` als Eingabe des Schritts `goals` in `crates/library/src/graph.rs` und `analysis.rs`. Prüfen: Test in `crates/library/src/tests.rs`: Änderung der Datei macht `goals`, `phases`, `stats`, `scenes` veraltet, Änderung von `scene_edits.json` nicht.

## 3. Viewer: Speichern

- [x] 3.1 `model::save_reviews` zu `save_edits` umbauen (D6): automatischen Stand beim Laden merken, nur geänderte Felder schreiben, `added`/`next_hand` pflegen, unbekannte Felder behalten, `scenes.json` patchen inkl. eigener Szenen, sortieren und neu nummerieren; bei Berichtstoren zusätzlich `goal_edits.json`. Prüfen: Tests in `spielwerk/src/model.rs` (bestehender Test für Entscheidungen bleibt grün; neue Tests für Zeit, Art, eigene Szene, Löschen, Zurücksetzen, `goal_edits.json`). (Umgesetzt als `Store` in `spielwerk/src/store.rs`, siehe D6.)
- [x] 3.2 Funktionen am Modell: `tag_new(kind, side, number, comment, range|playhead)` mit Standardbereichen je Art, `set_times` mit der Regel „Gültige Zeiten“, `move_to(anchor)`, `reset_field`, `reset_all`, `delete_own`. Prüfen: Unit-Tests für die Spec-Szenarien „Tor am Abspielkopf taggen“, „Am Anfang des Videos“, „Moment hinter dem Ende“, „Szene versetzen“, „Schlüssel eigener Szenen“.

## 4. Viewer: Bedienung

- [x] 4.1 Tasten I/O mit Bereichsanzeige auf der Zeitleiste (`timeline.rs`), Esc löscht den Bereich. Prüfen: `spielwerk <run> --keys IO… --screenshot` zeigt den markierten Bereich.
- [x] 4.2 Fenster „Neu“ (Taste S): Art-Chips, Team, Kadernummer, Notiz; Enter legt an, Esc bricht ab (D7). Prüfen: Screenshot des Menüs; nach Anlegen steht die Szene in Liste, Zeitleiste und `scene_edits.json`.
- [x] 4.3 Fenster „Bearbeiten“ (Taste E) mit Zeitzeilen (0,5 s, „= Abspielkopf“), Hand-Markierung je Feld, Einzel- und Gesamt-Zurücksetzen, Löschen bei eigenen Szenen, Hinweis „Statistik zählt nach Spielbericht“ bei Berichtsszenen. Prüfen: am Run vom 19.12. Ende eines Angriffs verlängern und Art eines Ballverlusts ändern; Screenshot und Dateien geprüft.
- [x] 4.4 Taste M nach D5 und Entf (eigene löschen, sonst Hinweis auf X); Hinweis „Tore neu suchen“ nach Verschieben eines Berichtstors; Vorschlag „Berichtstor verschieben“ beim Anlegen eines eigenen Tors ±30 s neben einem Berichtstor. Prüfen: `tor:1` vom 19.12. in der Liste wählen, zum echten Torwurf spulen, M drücken; die Szene liegt dort, `goal_edits.json` enthält Zeile 1.
- [x] 4.5 Rechtsklick „Werfer (Tor)“ bei Torszenen am Abspielkopf (neben „Werfer (Fehlwurf)“ in `app.rs`). Prüfen: Wurfbild zeigt den Punkt des 1:0 in der Zone nach dem Setzen.
- [x] 4.6 Liste zeigt `Titel · Notiz` und eine Markierung „von Hand“; Hilfezeile nennt S, I, O, E, M, Entf. Prüfen: Screenshot der Liste mit eigener und geänderter Szene.
- [x] 4.7 README, Abschnitt Viewer „Prüfen“: Taggen, Bearbeiten, Verschieben, `goal_edits.json`; Abschnitt Run-Dateien um `goal_edits.json`. Prüfen: beschriebene Tasten stimmen mit `app.rs::keys` überein.

## 5. Export und Report

- [x] 5.1 `hb clips`: eigene Szenen mit Filtern, Einblendung zeigt die Notiz; `hb report`: Notiz in der Szenenliste. Prüfen: Tests in `crates/clips` und `crates/report/src/tests.rs` mit einer eigenen Szene; `hb clips --kind tor --number 34` auf einem Testlauf enthält sie.

## 6. Gesamtprüfung

- [ ] 6.1 Ablauf am Spiel vom 19.12.: 1:0 verschieben, eine eigene Szene taggen, eine Notiz setzen, Analyse fortsetzen (`goals` → `phases` → `stats` → `scenes`). Prüfen: Szene `tor:1` liegt am echten Torwurf, Wurfbild und Statistik zeigen das 1:0 mit Zone, eigene Szene und Notiz sind nach dem Neulauf unverändert; `make test` (bzw. `cargo test --workspace`) grün.
