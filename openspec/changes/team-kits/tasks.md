# Tasks

## 1. Ausgangslage

- [ ] 1.1 Testmaterial festlegen: mindestens zwei Spiele mit vollständig zugeordnetem `teams.json` (davon eins auswärts, eins mit Gegner/Schiri in ähnlicher Farbe), Rollen von heute als Sollwert. Prüfen: Liste der Runs mit Rollen je Gruppe in `design.md` festgehalten.
- [ ] 1.2 Abstände messen: Median-Farbe (`TorsoRGB`/`ShortsRGB`) der Gruppen gegen per Pipette gewählte Soll-Farbe, je Halle; `PerFrame` je Rolle ohne Bank. Prüfen: Schwellen „passt“/„fraglich“ und Ampelgrenzen der Anzahl in `design.md` (D2, D4) mit Messwerten ersetzt.

## 2. Daten

- [ ] 2.1 `trikots.json`: Typ, Laden/Speichern, Prüfung der Farben, Suche im Elternordner des Runs (Go `internal/library` oder `internal/teams`). Prüfen: Tests für fehlende Datei, unbekanntes Team, mehrere Torwartsätze, ungültige Farbe.
- [ ] 2.2 `match.json` um `club_side` (`heim`/`gast`) und `kit` (`heim`/`auswaerts`) erweitern (`internal/events/file.go`, `matchKeys`). Prüfen: Test alter und neuer Dateien, unbekannte Felder bleiben erhalten.
- [ ] 2.3 TeamWERK-Import schreibt `club_side` aus `HomeGuest` (`internal/teamwerk/serve.go`). Prüfen: Test mit Fake-Server für Heim- und Auswärtsspiel.

## 3. Rollen

- [ ] 3.1 `groupStats` zählt nur Personen im Feld, die nicht sitzen (D5). Prüfen: Test mit Bank-Personen; Vergleich der Rollen des Rückfalls am Testmaterial aus 1.1 (keine Verschlechterung).
- [ ] 3.2 `teams.ProposeWithKit` nach D3 inkl. Satzprüfung (`kit_hint`). Prüfen: Tabellentests für die Szenarien der Spec (Gegner ähnlich Schiri, 7 gegen 6, zwei Torwartsätze, Auswärtsspiel im Heimtrikot, Rolle fehlt).
- [ ] 3.3 `ProposeTeams` wählt `ProposeWithKit` bei vorhandenem Satz und `club_side`, sonst `Propose`; `teams_proposal.json` um Kennzahlen je Rolle (D4) und `kit`, `kit_hint` erweitern. Prüfen: Test beider Wege; am Testmaterial aus 1.1 stimmen die vorgeschlagenen Rollen mit dem Sollwert überein (Ergebnis je Run notiert).

## 4. Rust

- [ ] 4.1 2.1–3.3 in den Crates `library`/`teams`, `events`, `teamwerk`, `players` nachziehen, gleiche Tests. Prüfen: `cargo test --workspace`; Golden-Vergleich `hb teams` Go gegen Rust auf einem Run mit `trikots.json` SAME (VALIDATION.md).

## 5. SpielWERK

- [ ] 5.1 Editor für Trikotsätze in der Spieleverwaltung (je Vereinsteam: Heim, Auswärts, Torwartsätze; Farbwähler und Pipette aus einem Beispielbild). Prüfen: Unit-Test Schreiben von `trikots.json`; manueller Test in MANUAL_TESTS.md.
- [ ] 5.2 Bestätigungsbildschirm umbauen (D6): Satzwahl mit Vorbelegung und Hinweis, fünf Rollenkarten plus „Verworfen“, Trefferanzeige (Soll/Ist-Farbe, Anzahl gegen Erwartung, Grenzfälle), Umlegen wie bisher, „Gruppen neu bilden“ unter „Erweitert“. Bestätigen schreibt `kit` (und ggf. `club_side`) in `match.json`. Prüfen: bestehende Tests in `teams.rs` angepasst, neuer Test für das Schreiben von `kit`; Bildschirmfoto im README.
- [ ] 5.3 Rückfall: „Als Trikotsatz speichern“ nach Bestätigung ohne Satz. Prüfen: Unit-Test; danach schlägt `hb teams` im nächsten Spiel desselben Teams mit Satz vor.

## 6. Abschluss

- [ ] 6.1 README-Abschnitt Farbgruppen neu schreiben (Trikotsätze, Satzwahl, Regeln, Trefferanzeige, Rückfall). Prüfen: Abschnitt beschreibt keinen entfallenen Ablauf mehr.
- [ ] 6.2 Ergebnisbericht: je Testrun Rollen vorher/nachher, Handgriffe bis zur Bestätigung vorher/nachher. Prüfen: in `design.md` unter „Ergebnis“.
