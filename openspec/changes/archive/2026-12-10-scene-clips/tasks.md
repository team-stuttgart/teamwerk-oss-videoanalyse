# Tasks

## 1. Auswahl und Zeitplan (internal/clips, ohne ffmpeg)

- [x] 1.1 `scenes.json` lesen und `Select(scenes, Filter)` (Art, Mannschaft, Nummer, `--sicher`; ODER innerhalb, UND zwischen Filtern; zeitlich sortiert); Tests für Kombinationen und leere Auswahl
- [x] 1.2 `Plan`: Abschnitte mit Vor- und Nachlauf, begrenzt auf die Videolänge; Kapitel (FFMETADATA) und WebVTT aus den tatsächlichen Abschnittslängen; Dateinamen für `--einzeln` (`03_02-55_tor.mp4`); Tests prüfen Zeiten und Formate (VTT-Zeitformat `00:00:11.000`)

## 2. Einblendung

- [x] 2.1 Barlow Condensed ExtraBold Italic (TTF) und OFL-Lizenz nach `internal/clips/fonts` einbetten, `golang.org/x/image` aufnehmen; `go build ./internal/clips` läuft durch
- [x] 2.2 `RenderOverlay(w, h, title, gameTime)` zeichnet ein transparentes PNG mit schräger Ink-Fläche, Titel in Versalien und Akzentblock mit Spielzeit; Test: Größe stimmt, oberer Bildteil bleibt transparent, unten links deckend; Sichtprüfung eines Beispielbilds

## 3. ffmpeg und Befehl

- [x] 3.1 Encoder- und Tonprüfung (`ffmpeg -encoders`, ffprobe) und Argumentlisten je Abschnitt und für den Concat; Tests prüfen die Argumente für beide Encoder und mit/ohne Ton
- [x] 3.2 `clips.Run`: Abschnitte kodieren, Längen messen, zusammenfügen mit Kapiteln, VTT schreiben, Temp-Ordner aufräumen; `--einzeln` und `--ohne-text`; verständliche Fehler bei fehlendem ffmpeg, fehlender `scenes.json` und leerer Auswahl (Tests für die Fehlerfälle ohne ffmpeg)
- [x] 3.3 `hb clips` in `cmd/hb/main.go` mit `--kind`, `--side`, `--number`, `--sicher`, `--before`, `--after`, `--out`, `--einzeln`, `--ohne-text`; `go vet` und `make build` laufen durch
- [x] 3.4 README: Befehl, Filter und Ausgaben beschreiben

## 4. Prüfung am Testlauf

- [x] 4.1 `hb clips --run runs/leonberg-2026-09-20-h1 --kind tor --before 0 --after 0`: MP4 etwa 44 s, 4 Kapitel (ffprobe `-show_chapters`), VTT mit 4 Untertiteln; Einzelbild bei 8 s nach Beginn von Tor 3 zeigt Einblendung und Wurfszene
