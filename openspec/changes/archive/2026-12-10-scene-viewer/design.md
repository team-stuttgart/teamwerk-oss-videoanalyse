# Design

## Context

- `scenes.json` (Change `scenes-from-report`), `run.json` (Video, `fps_nominal`, `start_s`/`end_s`).
- Technik laut Entwurf Abschnitt 5 nach `../opencad`: eframe/egui 0.37 mit wgpu, Overlays mit dem egui-Painter, schwere Arbeit nicht im UI-Thread. Die Crates liegen in opencads Versionen im Cache.
- Testvideo: H.264 720p, variable Bildrate (nominal 30), 29 min, Video-PTS ab 0,044 s.

## Goals / Non-Goals

**Goals:**
- Kleines, klar geschnittenes Programm: `model` (Run und Szenen laden, Filter, Navigation; ohne UI, getestet), `video` (Dekoder-Thread), `timeline` (Abbildung Zeit ↔ x, Zeichnen), `theme` (Tokens, Schriften, Chips), `app` (Layout, Tasten).
- Das Aussehen von Screen B im Entwurf so weit, wie es die Stufe braucht.

**Non-Goals:**
- Kein Ton, keine Overlays aus dem Tracking (Stufe 3), keine Korrekturen (Bestätigen/Verwerfen kommt mit einem eigenen Change), kein Export aus der App, kein Proxy-Video.
- Keine eigene GPU-Pipeline: Das Bild ist eine egui-Textur (`TextureHandle::set`). Ein wgpu-Paint-Callback mit YUV-Shader lohnt erst bei 1080p und mehreren Ansichten.

## Decisions

**Dekodieren mit ffmpeg als Prozess (Rohbilder über eine Pipe).**
`ffmpeg -ss T -i video -an -vf scale=960:-2,fps=FPS -f rawvideo -pix_fmt rgba pipe:1`. Ein
Dekoder-Thread liest Bild für Bild (feste Bildgröße) und gibt die Bilder über einen begrenzten
Kanal (8 Bilder) an die UI. Jedes Bild trägt `t = T + i/FPS` und eine Generationsnummer. Ein
Sprung beendet den Prozess und startet einen neuen bei der Zielzeit. Bilder einer alten
Generation verwirft die UI.
Verworfen: `ffmpeg-next` (libav-Bindings). Das braucht die Bibliotheken zur Build-Zeit und
`unsafe`, und für Stufe 1 reicht die Pipe. Laut Entwurf kommt hinter dasselbe Interface später
AVFoundation.
Das `fps`-Filter macht aus der variablen eine feste Bildrate, dadurch ist `t` je Bild exakt
berechenbar. `-ss` vor `-i` springt bildgenau in Präsentationszeit wie bei `hb clips`.

**Abspieluhr in der UI.** Beim Abspielen gilt `playhead = t0 + (now − start)`. Die UI nimmt aus
dem Kanal alle Bilder mit `t ≤ playhead` und zeigt das letzte davon. Kommt der Dekoder nicht
nach, bleibt die Uhr stehen, bis Bilder da sind (kein Davonlaufen). Bei Pause zeigt die UI
das erste Bild nach dem Sprung, und der Dekoder hält wegen des vollen Kanals an.

**Szenen-Navigation rein im Modell.** `next(t)` liefert die erste gefilterte Szene mit
`start > t + 0,5 s`, `prev(t)` die letzte mit `start < t − 1 s` (wie bei Playern üblich: ein
zweites J springt eine weitere Szene zurück). `current(t)` ist die Szene mit
`start ≤ t ≤ end`, bei Überlappung die mit dem spätesten Beginn.

**Aussehen.** Tokens wie `entwurf-videotool.html`: Ink `#0f172a`, Akzent `#2dd4bf`, Fläche
Ink 5 %, Heim gelb, Rot für „prüfen“. Schriften eingebettet: Barlow SemiBold für den Text,
Barlow Condensed ExtraBold Italic für Titel, Chips und Zeiten (eigene `FontFamily::Name`).
Schräg gestellte Chips: ein konvexes Viereck mit −8° im Painter, darauf gerader Text.

**Bildschirmfoto:** `ViewportCommand::Screenshot` nach dem ersten angezeigten Bild (bzw. nach
dem Sprung mit `--at`). Das Ergebnis kommt als `Event::Screenshot` und wird mit `image` als PNG
gespeichert, danach schließt sich das Fenster.

**Symbole:** Barlow und die egui-Standardschriften haben keine Mediensymbole (⏮⏭⏸). Die Transport-Knöpfe zeichnen ihre Symbole deshalb selbst mit dem Painter.

**Versionen:** `eframe`/`egui` `=0.37.0` mit den Features `wgpu`, `default_fonts`,
`accesskit`. `serde` und `serde_json` wie in opencad. `image =0.25.10` nur mit `png`.

## Risks / Trade-offs

- [Sprunglatenz mit ffmpeg-Neustart] → Gemessen am Testvideo (Positionen 60/600/1200/1700 s): 0,17–0,20 s bis zum ersten Bild. Ein Proxy ist vorerst nicht nötig.
- [Kopieren von 960×540×4 Byte je Bild in die Textur] → rund 60 MB/s bei 30 B/s, für egui-Texturen unproblematisch. Die GPU-Pipeline kommt erst, wenn es nötig wird.
- [Kein Ton] → im Entwurf für Stufe 1 so vorgesehen.
