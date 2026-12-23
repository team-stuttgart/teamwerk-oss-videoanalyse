# Proposal

## Why

Viele Spiele liegen nicht als ein Video vor: Halbzeiten werden getrennt aufgenommen, und Aufnahmen brechen ab (Akku, Dateigröße), sodass ein Spiel aus zwei, drei oder mehr Dateien besteht. Heute gehört eine Analyse zu genau einem Video (`run.json` kennt einen Pfad). Jeder Teil würde eine eigene Analyse mit eigenem Spielstand, eigenen Szenen und eigener Statistik. Ein Spiel lässt sich so nicht als Ganzes auswerten.

## What Changes

- Eine Analyse kann aus **mehreren Video-Teilen in fester Reihenfolge** bestehen. Die Teile bilden eine gemeinsame Zeitachse: Teil 2 beginnt dort, wo Teil 1 endet. Alle Run-Dateien (Bilder, Zeiten, Szenen, Tore, Statistik) beziehen sich auf diese Gesamtzeit.
- Teile müssen dieselbe Auflösung und Bildrate haben; sonst meldet SpielWERK das beim Anlegen und nennt die Datei.
- Die Kamera wird **je Teil** neu gefunden. Passt ein Teil nicht zum Panorama der vorigen Teile, weil die Kamera in der Pause anders stand, beginnt ein neuer **Kamera-Abschnitt** mit eigener Vermessung. Die Vermessung schlägt die Feldpunkte aus dem vorigen Abschnitt vor.
- Wege von Spielern und Ball laufen nicht über eine Teilgrenze hinweg. Die Nummern verbinden die Spieler über die Teile.
- Die Lücke zwischen zwei Teilen gilt als Pause: Netto-Spielzeit und Spielphasen zählen sie nicht.
- Der Viewer spielt die Teile **nahtlos hintereinander** ab. Die Zeitleiste zeigt die Teilgrenzen, Springen funktioniert über alle Teile.
- Spieleliste: Beim Laden aus TeamWERK lassen sich **mehrere Videos eines Spiels** wählen und ordnen; beim lokalen Anlegen mehrere Dateien. „Video fehlt“ nennt den fehlenden Teil.
- Der Zusammenschnitt (`hb clips`) schneidet Szenen auch über eine Teilgrenze hinweg.
- Das Hochladen der Analyse zu TeamWERK bleibt bei Spielen aus mehreren Teilen vorerst gesperrt, mit Hinweis. TeamWERK hängt eine Analyse heute an genau ein Video, die Gegenstelle folgt in teamwerk-oss.
- Bestehende Runs mit einem Video bleiben unverändert gültig.

## Capabilities

### New Capabilities
- `video-parts`: Ein Spiel aus mehreren Video-Teilen: Reihenfolge, gemeinsame Zeitachse, Prüfung der Teile, Kamera-Abschnitte, Teilgrenzen für Wege und Pausen, Zusammenschnitt über Grenzen, Sperre des TeamWERK-Uploads.

### Modified Capabilities
- `court-calibration`: „Videoeingabe mit Zeitbereich“ nimmt auch mehrere Teile an; Frame-Nummern und Zeiten gelten auf der Gesamtzeitachse.
- `scene-viewer`: neue Anforderungen „Über Teile abspielen“ (nahtlos, Sprünge, Teilgrenzen in der Zeitleiste) und „Fehlender Teil“.
- `game-library`: neue Anforderungen „Mehrere Videos aus TeamWERK“ und „Mehrere Dateien lokal“ (Auswahl und Reihenfolge der Teile).

## Impact

- `crates/rundir` (`run.json` mit `parts`), `crates/video` (Lesen über Teile: `Reader`, `FrameSource`), `crates/vision`.
- Kamera: `crates/keyframes`, `crates/annotate`, `crates/solve`, `crates/geometry` (Kamera-Abschnitte), alle Nutzer von `calibration.json` und `poses.csv` (etwa 20 Stellen).
- Wege: `crates/tracker`, `crates/players`, `crates/ball`/`balltrack` (Grenze), `crates/phases` (Pause an der Grenze).
- `crates/clips` (Eingaben über Teilgrenzen), `crates/library` (Archiv-Sperre, Stand „Video fehlt“), `crates/setup`/`hb set-video` (Pfade je Teil).
- Viewer: `spielwerk/src/video.rs` (Decoder je Teil), `model.rs`, `timeline.rs`, `library.rs` (Auswahl und Reihenfolge).
- Kein Wechsel des Dateiformats für Runs mit einem Video; `run.json` bleibt `format_version` 1 mit optionalem Feld `parts`.
