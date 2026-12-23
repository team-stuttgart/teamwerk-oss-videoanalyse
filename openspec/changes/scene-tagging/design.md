# Design

## Context

- `hb scenes` (`crates/scenes`) baut `scenes.json` neu aus Bericht, Uhr, `goals.json`,
  Angriffen und Mustern. Danach wendet `apply_edits` die Einträge aus `scene_edits.json` an,
  gesucht über den Schlüssel `key`. Ein Eintrag kennt heute `status`, `corner`, `outcome`,
  `shooter` und `xy`.
- Der Viewer (`spielwerk/src`) ändert Szenen im Speicher. `model::save_reviews` schreibt
  `scene_edits.json` und patcht `scenes.json` feldweise, ohne `hb scenes` aufzurufen.
- Die Torszene bekommt ihr Zeitfenster aus `goals.json` (`goal_s`, sonst Tafel- oder
  Uhrfenster). `hb phases` (Angriffsende), `hb stats` (`shots.csv`) und `hb players`
  (Bericht-Anker) lesen `goal_s` ebenfalls.
- Die Schritte der Analyse erkennen veraltete Ergebnisse über ihre Eingabedateien
  (`crates/library/src/graph.rs`). `scene_edits.json` zählt dabei bewusst nicht, weil
  `hb scenes` die Datei ohnehin bei jedem Lauf anwendet.
- Am 19.12. liegt `tor:1` bei 105–121 s. Die Tafel-Erkennung hat sich dort geirrt
  (`board_after_s` < `board_before_s`). Viele Tore stützen sich nur auf die Uhr.

## Goals / Non-Goals

**Goals:**
- Ein Datenmodell für Änderungen und eigene Szenen, das `hb scenes` beliebig oft übersteht.
- Ein verschobenes Berichtstor wirkt in der ganzen Kette: Torsuche, Phasen, Statistik,
  Wurfbild.
- Die Bedienung bleibt per Tastatur flüssig: S, I/O, E, M, Entf.

**Non-Goals:**
- Berichtsereignisse anlegen oder löschen. Der Spielbericht bleibt die Quelle für Tore, 7m und
  Strafen in der Statistik. Ein eigenes „Tor“ zählt dort nicht.
- Die Tafel-Erkennung vom 19.12. reparieren. Das ist eine eigene Untersuchung; dieser Change
  macht ihre Fehler nur von Hand korrigierbar.
- Mehrere Nutzer gleichzeitig am selben Run, Undo-Verlauf über die Einzelrücknahme hinaus.

## Decisions

### D1 Änderungen als Felder am Eintrag, eigene Szenen als eigene Liste
`scene_edits.json` behält `format_version` 1 und `edits`. Ein Eintrag bekommt diese optionalen
Felder:
- `start_s`, `end_s`, `anchor_s`, `kind`, `side`, `number`, `comment`;
- `goal_shooter` und `goal_xy` für den Werfer eines Tors.

Neu ist die Liste `added`. Sie enthält eigene Szenen als vollständige Szenenobjekte, mit
Schlüssel `hand:<n>` und denselben Feldern wie in `scenes.json`, sowie `next_hand`, den
Zähler für n. Fehlende Felder bedeuten „nicht geändert“.

*Alternative:* Eigene Szenen als `edits`-Einträge mit allen Feldern. Verworfen, weil dann jeder
Eintrag zugleich „ändern“ und „anlegen“ bedeuten könnte und `apply_edits` raten müsste.
*Alternative:* eine eigene Datei `hand_scenes.json`. Verworfen, weil der Viewer dann zwei
Dateien konsistent halten müsste und B/X/Ecke auf eigenen Szenen wieder in `scene_edits.json`
landen würden.

### D2 Notiz in neuem Feld `comment`
`Scene.note` ist schon belegt mit automatischen Hinweisen, etwa „kein Angreifer näher als
11 m“. Die Notiz des Trainers kommt in ein eigenes Feld `comment`. Der Titel bleibt
automatisch. Die Liste zeigt `Titel · comment`.

### D3 Art ändern = Titel und Kategorie neu bilden, Bezug bleibt
Ändert der Nutzer die Art einer automatischen Szene, bleiben `key`, `refs` und `sources`
erhalten. `hb scenes` setzt `kind` und bildet den Titel mit derselben Funktion wie beim Aufbau
neu. Tor-spezifische Felder (`shot`, `score`) entfallen, wenn die neue Art kein Tor ist. Die
Statistik aus dem Bericht ändert sich nicht. Der Editor zeigt bei Berichtsszenen den Hinweis
„Statistik zählt nach Spielbericht“.

### D4 Wurfzeitpunkt eines Berichtstors in `goal_edits.json`
Der Moment eines verschobenen Tors oder 7m-Tors steht zusätzlich in `goal_edits.json` im Run:

```json
{"format_version":1,"goals":[{"seq":1,"goal_s":1052.0}]}
```

Der Schlüssel ist die Berichtszeile. Die Datei ist Eingabe des Schritts `goals` in
`library/graph.rs`, genau wie `number_edits.json`. Nach einem Verschieben gelten `goals` und
die abhängigen Schritte deshalb als veraltet, und „Analyse fortsetzen“ rechnet sie neu.
`hb goals` setzt für solche Zeilen `goal_s` = Moment und `method` = `hand`, sucht den Schützen
mit der Berichtsnummer in ±2 s und lässt Tafel- und Uhrfenster für dieses Tor weg. Der
Szenen-Eintrag in `scene_edits.json` trägt dieselben Zeiten, damit `hb scenes` auch ohne neuen
`hb goals`-Lauf richtig liegt.

*Alternative:* `scene_edits.json` als Eingabe von `goals`. Verworfen, weil dann jedes B/X und
jede Ecke die Torsuche als veraltet markieren würde.

### D5 Welche Szene E, M und Entf treffen
E und Entf wirken auf die in der Liste gewählte Szene, wenn der Abspielkopf in ihr liegt, sonst
auf die Szene mit dem nächsten `anchor_s`, die den Abspielkopf enthält. Das ist dieselbe Regel
wie bei B/X. M wirkt immer auf die gewählte Szene, auch wenn der Abspielkopf außerhalb steht.
Nur so kann man eine falsch liegende Szene wählen, zur richtigen Stelle spulen und sie
herüberholen. Ohne Auswahl nutzt M die Regel von E.

### D6 Viewer speichert über einen `Store` mit `hb_scenes::apply_edit`
Der Viewer hält die Edits in `spielwerk/src/store.rs` (`Store`). Jede Änderung ändert die Zeile
der Szene in `edits` (bzw. bei eigenen Szenen das Objekt in `added`) und baut die Szene mit
derselben Funktion `hb_scenes::apply_edit` neu, die `hb scenes` verwendet. So gibt es nur eine
Stelle, die Edits anwendet. Den automatischen Stand speichert `hb scenes` als Schnappschuss
`auto` an jeder geänderten Szene in `scenes.json`. Das ist einfacher und genauer als „scenes.json
abzüglich Edits“, weil Edits nicht umkehrbar sind (z. B. löscht eine neue Art die Details).
Ältere `scenes.json` ohne `auto` nimmt der Store mit der Szene ohne Entscheidungen als Basis.
Danach sortiert er nach `start_s` und nummeriert die `id` neu. `scene_edits.json`,
`scenes.json` und (nur bei Änderung) `goal_edits.json` werden atomar geschrieben, unbekannte
Schlüssel in `scene_edits.json` bleiben erhalten.

### D7 Menü und Editor als egui-Fenster
Taggen und Bearbeiten nutzen ein Fenster mit zwei Modi, „Neu“ und „Bearbeiten“. Das Fenster
enthält:
- Art als Chips;
- Team als Umschalter;
- Nummer als Kaderliste, wie im Rechtsklick-Menü der Nummern;
- Notiz als Textfeld;
- drei Zeitzeilen (Beginn, Moment, Ende) mit „−0,5 s“, „+0,5 s“ und „= Abspielkopf“.

Solange das Fenster den Fokus hat, greifen die Kurztasten nicht. So gilt es schon heute über
`egui_wants_keyboard_input`. Space und J/K bleiben aktiv, damit man beim Einstellen der Zeiten
im Video suchen kann.

## Risks / Trade-offs

- [Automatischer Stand ändert sich nach einem Neulauf, z. B. weil ein Tor über die Tafel nun
  woanders liegt] → Von Hand gesetzte Zeiten haben Vorrang. Sie stehen absolut im Eintrag,
  nicht als Versatz.
- [Art geändert, aber `hb clips --kind` oder der Report nutzen noch die alte Kategorie] → Alle
  lesen `scenes.json`, nachdem `hb scenes` und der Viewer die neue Art geschrieben haben.
- [Eigene Tore führen zu doppelten Toren im Wurfbild, wenn das Berichtstor auch noch da ist]
  → Das Wurfbild zählt nur Szenen mit Berichtszeile oder Werfer von Hand. Beim Anlegen eines
  eigenen Tors nahe an einem Berichtstor (±30 s) schlägt der Viewer vor, stattdessen das
  Berichtstor zu verschieben.
- [Tastenbelegung: S, I, O, E, M, Entf sind neu] → Derzeit sind sie unbelegt (geprüft in
  `app.rs::keys`; Kalibrieransicht hat eigene Tasten). Die Hilfe-Zeile listet die Tasten.

## Migration Plan

Alte `scene_edits.json` bleiben gültig, weil alle neuen Felder optional sind. Ein älterer
Viewer schreibt beim Speichern nur `edits` und würde `added` sowie die neuen Felder verlieren.
Viewer und `hb` kommen deshalb im selben Release. Das neue Speichern nimmt unbekannte Felder
und Listen unverändert mit. Ein Rollback heißt: die alte Version installieren und vorher
`scene_edits.json` sichern.
