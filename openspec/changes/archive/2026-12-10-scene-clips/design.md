# Design

## Context

- `scenes.json` (Change `scenes-from-report`) liefert je Szene `start_s`, `end_s`, `title`,
  `game_time`, `kind`, `side`, `players`, `needs_review` in Präsentationszeit des Originals.
- Das Originalvideo steht in `run.json` (`video.path`). Das Testvideo hat eine variable
  Bildrate, Video ab PTS 0,044 s, AAC-Ton.
- Das installierte ffmpeg 9 hat kein `drawtext` und kein `subtitles` (ohne freetype/libass).
  `overlay`, `concat` und `h264_videotoolbox` sind vorhanden.
- `internal/vision.Writer` schreibt Videos über eine ffmpeg-Pipe (libx264), aber Bild für Bild
  aus OpenCV. Für reines Schneiden ist das unnötig langsam.

## Goals / Non-Goals

**Goals:**
- Schnitt und Einblendung in einem ffmpeg-Aufruf je Szene, dann verlustfreies Zusammenfügen.
- Reine, testbare Teile ohne ffmpeg: Auswahl, Zeitplan (Abschnitte, Kapitel, VTT), Bild der
  Einblendung, Argumentlisten.

**Non-Goals:**
- Keine Spotlight-, Laufweg- oder Feld-Einblendung (braucht Bild-für-Bild-Zeichnen, Stufe 3).
- Keine Zeitlupe, keine Vorlagen und keine Titelkarten. Das kommt mit dem Viewer.
- Keine Abhängigkeit von OpenCV: `internal/clips` bleibt ohne gocv.

## Decisions

**Ein ffmpeg-Aufruf je Szene, dann Concat-Demuxer.** Je Szene:
`ffmpeg -ss A -to B -i video -i overlay.png -filter_complex "[0:v][1:v]overlay=0:0,format=yuv420p" -c:v ENC -b:v 8M -c:a aac -b:a 128k -r R seg_NN.mp4`.
`-ss` vor `-i` mit Neukodierung schneidet bildgenau. Alle Abschnitte haben dieselben Parameter
(Auflösung, feste Bildrate = nominale Rate des Runs, gleiche Codecs). Deshalb fügt der
Concat-Demuxer sie mit `-c copy` ohne zweite Kodierung zusammen. Dabei kommen die Kapitel aus
einer FFMETADATA-Datei (`-i chapters.txt -map_metadata 1`).
Verworfen: ein einziger Filtergraph mit `trim`/`concat` über das ganze Video. Er dekodiert das
Video ab dem Anfang, braucht für jede Szene einen eigenen Overlay-Eingang und ist bei vielen
Szenen schwer zu debuggen.

**Feste Ausgaberate.** Das Original hat eine variable Bildrate. Ausgabe mit `-r` = nominale
Rate (30), damit die Abschnitte gleich zusammenpassen und Player sauber springen. Die
Kapitelzeiten kommen aus den tatsächlichen Abschnittslängen (ffprobe je Abschnitt). Das ist
genauer als die geplante Länge, weil die Rundung auf ganze Bilder in jeder Szene etwas
Abweichung erzeugt.

**Einblendung als PNG in Videogröße.** Go zeichnet je Szene ein transparentes PNG
(`image.NRGBA`): unten links eine schräg gestellte Fläche in Ink mit dem Titel in Weiß
(Barlow Condensed ExtraBold Italic, Versalien) und davor ein Akzentblock mit der Spielzeit.
Die Größen skalieren mit der Videohöhe. Der Rest bleibt transparent. ffmpeg legt das Bild mit
`overlay` über den Abschnitt. Schrift über `golang.org/x/image/font/opentype` aus einer
eingebetteten TTF (`internal/clips/fonts`, OFL-Lizenz liegt daneben).
Verworfen: gocv `PutText`, weil die Hershey-Schrift keine Umlaute kann („Überzahl“). Ebenfalls
verworfen: `drawtext`, weil es in der Installation fehlt.

**Encoder-Wahl:** Mit `ffmpeg -encoders` prüfen. `h264_videotoolbox -b:v 8M` bevorzugen,
sonst `libx264 -crf 20 -preset veryfast`.

**Ton:** Mit ffprobe prüfen, ob eine Tonspur da ist. Wenn ja, `-c:a aac -b:a 128k -ar 48000 -ac 2`
in jedem Abschnitt, damit der Concat passt. Wenn nein, `-an`.

**Ausgabeorte:** Standard ist `DIR/clips/<name>.mp4` und `.vtt`. `<name>` wird aus den Filtern
gebildet (z. B. `tor_heim`, sonst `alle`), mit `--out` frei wählbar. Zwischendateien liegen in
einem Temp-Ordner, der danach gelöscht wird.

**Video verschoben (`--video`):** Im Testlauf zeigt `run.json` auf einen Ort, an dem das Video
nicht mehr liegt. `run.json` bleibt unverändert, `--video` überschreibt den Pfad nur für den
Export.

**Überlappung:** Abschnitte werden nicht zusammengelegt. Jede Szene erscheint vollständig, auch
wenn Teile doppelt zu sehen sind. Das ist bei Szenen-Clips üblich, und Kapitel bleiben
eindeutig.

## Risks / Trade-offs

- [VideoToolbox-Qualität bei fester Bitrate] → 8 Mbit/s bei 720p reicht. Bei Bedarf `--crf` für libx264 freigeben.
- [Variable Bildrate und `-ss`] → Präsentationszeit ist die Bezugsgröße aller Run-Dateien, und `-ss` arbeitet auf ihr. Stichprobe am Testlauf: Wurfmoment von Tor 3 (187,2 s) muss im Clip 8 s nach Abschnittsbeginn liegen.
- [Neue Abhängigkeit golang.org/x/image] → Gehört zum Go-Projekt (BSD-3), keine CGO-Anteile.
