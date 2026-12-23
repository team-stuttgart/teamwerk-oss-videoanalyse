# Proposal

## Why

Mit `scenes-from-report` gibt es eine Szenenliste (`scenes.json`), aber noch nichts, was ein
Trainer ansehen kann. Teil 3 von Stufe 1 im Entwurf (`entwurf-videotool.html`) ist der Export
„Auswahl als MP4“ mit Spielstand-Einblendung und Kapiteln. Damit liefert die Kette zum ersten
Mal ohne Handarbeit ein Video für die Mannschaft, etwa alle Tore einer Halbzeit. Er kommt vor
dem Viewer, weil er nur `hb` und ffmpeg braucht und sofort nutzbar ist.

## What Changes

- Neuer Befehl **`hb clips --run <dir>`**: schneidet die Szenen aus `scenes.json` aus dem
  Originalvideo und fügt sie zu einem Zusammenschnitt zusammen.
- Auswahl über Filter: Szenenart (`--kind tor,7m`), Mannschaft (`--side heim`), Rückennummer
  (`--number 8`), dazu optional ohne zu prüfende Szenen (`--sicher`). Vorlauf und Nachlauf
  sind einstellbar (`--before`, `--after`).
- Jede Szene bekommt eine Einblendung im Stil des Entwurfs: Titel der Szene (z. B.
  „TOR HEIM #8 · 2:1“) und Spielzeit, eingebrannt ins Bild.
- Das MP4 enthält je Szene ein Kapitel. Daneben entsteht eine WebVTT-Datei mit den
  Szenentiteln, die Player wie VLC oder ein Browser als Untertitel zeigen.
- Optional eine Datei je Szene statt eines Zusammenschnitts (`--einzeln`).
- Ton bleibt erhalten, wenn das Original Ton hat.

## Capabilities

### New Capabilities
- `scene-clips`: Zusammenschnitt und Einzelclips aus der Szenenliste, mit eingebrannter
  Einblendung, Kapiteln und WebVTT.

### Modified Capabilities
(keine)

## Impact

- Neues Paket `internal/clips` (Auswahl, Zeitplan, Einblendung als Bild, ffmpeg-Aufrufe) mit Tests.
- `cmd/hb/main.go`: neuer Befehl `clips`.
- Neue Abhängigkeit `golang.org/x/image` (BSD-3) für die Schrift. Die Schrift Barlow Condensed
  (SIL OFL 1.1) wird mit Lizenztext eingebettet.
- Benötigt ffmpeg mit `h264_videotoolbox` oder `libx264`. `drawtext` wird nicht vorausgesetzt.
- README: Befehl und Ausgaben beschreiben.
