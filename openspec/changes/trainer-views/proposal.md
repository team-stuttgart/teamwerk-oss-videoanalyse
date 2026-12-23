# Proposal

## Why

Tagging, Seitenleiste, Statistik und Matrix sind unübersichtlich und die Bedienung unklar (Befunde und
Varianten auf dem vboard „SpielWERK – Tagging, Sidebar, Statistik & Matrix: Varianten für Trainer“).
Der Nutzer hat entschieden: Taggen direkt auf der Zeitleiste (das Fenster für eine neue Szene darf das
Spielfeld überdecken), Szenenliste nach Ballbesitz gruppiert plus Playlists, alle drei
Statistik-Ansichten statt der Statistik in der Seitenleiste, Matrix als Trichter je Angriffsart,
ergänzt um die Fehlerart.

## What Changes

- Zeitleiste: Ziehen auf freier Fläche der Szenenbahnen markiert einen Bereich und öffnet das Fenster
  „Neue Szene“ über dem Bereich; Szenenblock ziehen verschiebt die Szene, Ränder ziehen ändern Beginn
  und Ende, Doppelklick öffnet das Bearbeiten. Klicken springt weiter; Scrubben über Zeitzeile und
  Ballbesitzband wie bisher. Tasten bleiben als Abkürzung.
- Das Tag-Fenster steht über dem markierten Bereich der Zeitleiste und bietet bei Ballverlusten die
  Fehlerart (Fehlwurf, Technischer Fehler, Stürmerfoul).
- Seitenleiste: Reiter SZENEN · PLAYLISTS · WURFBILD. SZENEN zeigt eine Zeile je Angriff mit Ergebnis
  (Tor, Fehlwurf, Techn. Fehler, Stürmerfoul, 7m, 2 min, ohne Tor), die Einzelszenen aufklappbar;
  Szenen außerhalb von Angriffen als eigene Zeilen; Umschalter „alle Szenen“ für die bisherige Liste.
- Playlists: benannte, geordnete Sammlungen von Szenen mit Notiz je Eintrag, abspielen am Stück,
  Taste P fügt die Szene am Abspielkopf hinzu, gespeichert in `playlists.json`, als Video exportierbar.
- Neue Ansicht AUSWERTUNG in voller Breite (statt Video) mit Kurzbericht, Würfe nach Position mit
  Torhüter-Ecken, Spieler-Tabelle und Matrix (Trichter je Angriffsart mit Fehlerart). Jede Zahl führt
  per Klick zu den Szenen. **BREAKING** (Bedienung): Reiter MATRIX und STATISTIK verschwinden aus der
  Seitenleiste.
- `hb clips` wählt Szenen auch nach Schlüssel in fester Reihenfolge (`--keys`), für den Playlist-Export.

## Capabilities

### New Capabilities
- `timeline-editing`: Szenen auf der Zeitleiste anlegen, verschieben, kürzen und öffnen.
- `possession-list`: Szenenliste nach Ballbesitz mit Ergebnis je Angriff.
- `playlists`: Sammlungen von Szenen für die Besprechung, Abspielen und Export.
- `match-report`: Auswertungs-Ansicht mit Kurzbericht, Würfen nach Position, Spieler-Tabelle.

### Modified Capabilities
- `attack-matrix`: Matrix im Viewer wird zum Trichter je Angriffsart mit Fehlerart in der Auswertung.
- `scene-viewer`: Zeitleiste unterscheidet Springen und Bearbeiten; Szenenliste gruppiert.

## Impact

- `spielwerk/src/timeline.rs`, `app.rs`, `app/tagging.rs` (Zeitleiste, Fenster), neue Module
  `app/list.rs` (Angriffsliste), `playlists.rs` + `app/playlists.rs`, `analysis.rs` + `app/report.rs`
  (Auswertung); `statistics.rs` behält nur Eingabe und Spielverlauf.
- `crates/clips` und `hb clips` (`--keys`); `crates/matchstats` bleibt unverändert.
- Neue Datei `playlists.json` im Run; README.
