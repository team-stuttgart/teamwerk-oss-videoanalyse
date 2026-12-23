# Design

## Welche Dateien

Hochgeladen wird, was der Viewer zum Anzeigen liest, und nichts, was nur die Analyse selbst
braucht. Zwischenstände (`detections`, Embeddings, `jerseys.json` mit Ziffernlesungen,
Bildausschnitte, `keyframes/`, `panorama.jpg`) bleiben lokal: Sie sind groß, enthalten zum Teil
Bilder von Personen und werden zum Ansehen nicht gebraucht. `stats/*.png` rechnet der Viewer neu.

Größe beim Testspiel (60 min, B-Jugend): 21 MB gepackt (Spielerwege 20 MB).

`manifest.json`:

```json
{"format_version": 1, "spielwerk_version": "0.9.0", "created_at": "2026-12-17T20:00:00Z",
 "video_frames": 82850, "fps": 25}
```

Die Namensliste steht einmal in `crates/library` (`ANALYSIS_FILES`) und ist mit der des Servers
identisch. Ein Test vergleicht sie mit einer festen Liste, damit niemand sie auf einer Seite
allein erweitert.

## Keine Namen

`match.json` wird für das Archiv neu geschrieben: Aufstellung je Seite nur mit `number` und
`goalkeeper`, keine `name`-Felder. Heim/Gast, Datum und Halbzeitlänge bleiben. Beim Laden
schreibt SpielWERK `match.json` aus dem Import (mit Namen, sofern der Ladende Spielbericht bzw.
Kader sehen darf) und übernimmt aus dem Archiv nur `bench_side` und die Nummern der Gegenseite,
falls der Import keine hat.

## Ablauf Ablegen

1. Voraussetzung: `source.teamwerk.video_id` bekannt (gesetzt beim Video-Download; fehlt sie bei
   älteren Spielen, wählt man das Video im bestehenden Video-Dialog), Analyse fertig.
2. `GET /api/videos/{id}/analysis`: existiert eine Analyse mit anderem `sha256` als dem
   gespeicherten, fragt SpielWERK „In TeamWERK liegt eine neuere Analyse (Datum, von wem). Ersetzen?“.
3. Packen in eine temporäre Datei im Spielordner, `PUT` mit Fortschritt (ureq, Body aus Datei).
4. `sha256` in `match.json` merken.

## Ablauf Laden

1. Import-Dialog listet Videos; `analysis_at` aus der Video-Liste zeigt „Analyse vorhanden“.
2. „Analyse laden“: Import wie heute (Spielordner, `match.json`, `events.csv`), dann Archiv laden,
   prüfen, in einen temporären Ordner entpacken, Dateien einzeln an ihren Platz verschieben.
3. Video: HLS-Stream (vorhanden) oder später „Video laden“ wie bisher.
4. Liegt lokal schon eine Analyse mit anderem Stand, fragt SpielWERK vor dem Überschreiben.

## App-Bundle

```
SpielWERK.app/Contents/
  Info.plist        (CFBundleIdentifier org.spielwerk.viewer, LSMinimumSystemVersion 14.0)
  MacOS/spielwerk   (Viewer)
  MacOS/hb          (hb-m2 mit eingebettetem hb-sam3)
  Resources/AppIcon.icns
```

`find_hb` sucht bereits neben dem Viewer; im Bundle ist das `Contents/MacOS/hb`. Der Spiele-Ordner
bleibt `~/SpielWERK`, Modelle bleiben unter `~/Library/Application Support/hb/models`.
Ad-hoc-Signatur des ganzen Bundles (`codesign --deep -f -s -`), damit Gatekeeper nur einmal fragt.

## Release

`make release VERSION=x.y.z`: prüft sauberen Stand auf `main`, baut `make app`, taggt `vx.y.z`,
`gh release create vx.y.z dist/spielwerk-x.y.z-macos-arm64.zip`. Die Version kommt aus
`Cargo.toml` des Viewers, `make release` prüft die Übereinstimmung.
