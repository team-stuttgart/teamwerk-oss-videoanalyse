# TeamWERK Spielanalyse – Handball-Videoanalyse

Analysiert Handballspiele aus einem einzigen Video: eine Kamera auf einem Stativ auf der
Tribüne an der Seitenlinie, die nur schwenkt und neigt (kein Zoom). Aus dem Video entstehen
Positionen in Metern auf dem 40 × 20 m Spielfeld, Wege der Spieler, Würfe, Tore und
Statistiken.

**Was das Werkzeug `hb` kann**

| Bereich | Befehle | Ergebnis |
|---|---|---|
| Feldkalibrierung | `keyframes`, `annotate`, `propose`, `solve`, `track` | Bildpunkt ↔ Feldposition in jedem Frame (Genauigkeit am Testvideo 0,14 m) |
| Sichtprüfung | `overlay`, `snapshot` | Video/Bilder mit eingezeichneten Feldlinien |
| Prüfung der Erkennung | `inspect` | Kennzahlen (Abdeckung je Feldzone, Personen außerhalb des Felds, Flackern, Geisterpositionen) und Bilder mit Feldlinien, Detektor-Kacheln, Kästen, scheinbarer Standhöhe und Wegen |
| Wurfanalyse | `shots`, `analysis-video`, `shotmap` | Abwurfpunkt und Treffpunkt je Tor (von Hand erfasst), Video mit Einblendungen, Wurfkarte |
| Spieler und Ball | `detect`, `players`, `ball` | Wege aller Spieler mit Mannschaft, Torhütern, Schiris und Rückennummern; Ballflüge mit 3D-Bahn |
| Tore | `scoreboard`, `goals` | Spielstand und Spielzeit von der Anzeigetafel; Tore aus dem Spielbericht im Video gefunden |
| Analysen | `stats`, `tracking-video` | Laufleistung, Heatmaps, Formationen, Ballbesitz, Pässe; Video mit Wegen und Feldskizze |

**Stand:** Kalibrierung und Wurfanalyse sind erprobt. Spieler- und Balltracking ist ein
Spike: Wege, Torzeitpunkte und Statistiken liegen vor, Rückennummern und damit Torschützen
sind bei 720p noch unzuverlässig. Details und nächste Schritte:
`openspec/changes/player-ball-tracking-spike/handover.md`, geplante Verbesserung:
`openspec/changes/accelerate-tracking-reid/`.

Feldkoordinaten: Ursprung in der Spielfeldmitte, x entlang der Seitenlinien (-20 = linkes
Tor aus Sicht der Kamera, +20 = rechtes Tor), y entlang der Mittellinie (positiv weg von
der Kamera, -10 = nahe Seitenlinie), z nach oben (Hallenboden z = 0).

## Schnellstart

```bash
make deps            # einmalig: prüft Rust, installiert ffmpeg (Homebrew), lädt die Modelle
make build           # baut bin/hb (ohne SAM 3.1)
make m2              # Apple Silicon statt make build: bin/hb-m2 und bin/hb mit SAM 3.1 (braucht Xcode)
make viewer          # baut den Viewer bin/teamwerk-videoanalyse
bin/hb --help        # alle Befehle; Optionen eines Befehls: bin/hb BEFEHL -h
```

Danach die Befehle in der Reihenfolge unter [Ablauf](#ablauf).

## Installation

`hb` und der Viewer `teamwerk-videoanalyse` sind in Rust geschrieben und bilden einen Cargo-Workspace
(`Cargo.toml` im Wurzelverzeichnis, ein `Cargo.lock`, ein `target/`). `hb` ist eine einzige
ausführbare Datei: ONNX Runtime 1.23.2 ist statisch eingebaut, OpenCV wird nicht gebraucht.
Unter macOS liest `hb` die Videos über AVFoundation, unter Windows über Media Foundation,
sonst über `ffmpeg`.

Voraussetzungen:

- Rust (stabil, Edition 2024) über <https://rustup.rs>
- `ffmpeg`/`ffprobe` im `PATH` (der Viewer sucht zuerst neben sich, dann in Homebrew): für den Viewer (Videowiedergabe), `hb clips` (Szenen schneiden) und `hb` unter Linux
- Erkennungsmodelle unter `models/` (YOLOX-S/M: Apache-2.0, Megvii; CRNN-Texterkennung:
  Apache-2.0, OpenCV Model Zoo; PP-OCR-Texterkennung: Apache-2.0, PaddleOCR; OSNet-Re-ID
  `osnet_x0_25_msmt17`: Code/Architektur torchreid MIT, Gewichte auf dem Datensatz MSMT17
  trainiert, der nur für Forschung bzw. nicht-kommerzielle Nutzung freigegeben ist – vor
  einer Veröffentlichung ersetzen)
- für SAM 3.1 (`ball-sam3`) zusätzlich Xcode 26 mit Metal-Toolchain (`xcodebuild -downloadComponent MetalToolchain`) zum Bauen von `make m2` und die
  SAM-3.1-Gewichte (`hb setup`)

| Make-Ziel | Wirkung |
|---|---|
| `make deps` | prüft `cargo`, installiert `ffmpeg` per Homebrew (falls vorhanden), lädt die Modelle, prüft alles |
| `make models` | lädt die Modelle nach `models/` und prüft die SHA-256-Summen |
| `make check-deps` | prüft nur (cargo, Modelle; ffmpeg als Hinweis) |
| `make` / `make help` | Übersicht aller Ziele mit Beispielen |
| `make build` | `bin/hb` (ohne SAM 3.1) |
| `make viewer` | Viewer `bin/teamwerk-videoanalyse` (Release, `--locked`) |
| `make all` | `bin/hb` und `bin/teamwerk-videoanalyse` |
| `make viewer-run RUN=runs/<run> [VIDEO=…] [AT=…]` | Viewer bauen und starten |
| `make test` | Tests von `hb` (`cargo test --workspace`, ohne Viewer) |
| `make vet` | `cargo clippy` für `hb` |
| `make viewer-test` | Viewer: `cargo fmt --check`, clippy ohne Warnungen, Tests |
| `make test-all` | `vet`, `test` und `viewer-test` |
| `make fmt` | `cargo fmt` für den Viewer |
| `make m2` | Apple Silicon: `bin/hb-m2`, eine Datei mit eingebettetem SAM-3.1-Helfer `hb-sam3` (Swift + MLX; braucht Xcode); kopiert sie auch nach `bin/hb`, das der Viewer aufruft |
| `make m2-dist` | Paket `dist/hb-m2.tar.gz` mit `hb`, Anleitung `docs/M2.md` und dem Leonberg-Run |
| `make app` | macOS-App `dist/TeamWERK-VideoAnalyse.app` mit Viewer, `hb` (wie `make m2`) und ffmpeg, gepackt als `dist/teamwerk-videoanalyse-<version>-macos-arm64.zip`; `APP_ARCH=x64` baut auf dem Apple-Silicon-Mac die Intel-Variante `…-macos-x64.zip` (ohne SAM 3.1, ONNX Runtime als `libonnxruntime.dylib`, Rust-Toolchain unter `.deps/rustup`) |
| `make release VERSION=x.y.z` | prüft (main, sauber, Version in `Cargo.toml`, Tag neu), baut die App, setzt den Tag `vx.y.z` und legt das GitHub-Release mit dem ZIP an |
| `make windows` | Windows x64 auf dem Mac quer übersetzt (`cargo-xwin`, braucht `brew install llvm lld`): `dist/teamwerk-videoanalyse-<version>-windows-x64.zip` mit Viewer, `hb`, ffmpeg, DirectML und VC++-Laufzeit |

`hb` wählt für die Netze das schnellste Backend (siehe [Inferenz und Profile](#inferenz-und-profile)).
Golden-Tests, die mit lokalen Daten vergleichen (`crates/*/testdata/local/`, Personenbezug,
nicht in git), werden ohne diese Daten übersprungen.

## Projektstruktur

```
Cargo.toml            Workspace (alle crates/ und der Viewer)
crates/
  hb/                 Befehlszeile (ein Unterbefehl je Schritt)
  camera, geometry,   Kameramodell, Kalibrierung, Bildpunkt <-> Feldposition
  court, solve, ...
  keyframes, tracker  Schlüsselbilder, Ausrichtung je Frame
  annotate, shotsui   interaktive Fenster (Feldpunkte, Würfe)
  detect, detections  Personen- und Ballerkennung (YOLOX), Formate, Spielfeld-Prüfung
  mot, teams, jersey, Verfolgung in Feldkoordinaten, Mannschaften, Rückennummern,
  players, identity   Spieler-Wege und Identitäten
  inspect             Prüfung der Erkennung (hb inspect)
  ball, ballistics    Ballspur, Flugabschnitte, 3D-Wurfparabel
  scoreboard,         Anzeigetafel lesen, Spielstand-Zeitachse
  boardtime
  goals, goalscmd     Tore aus dem Spielbericht im Video finden, Torschützen
  stats, trackviz     Statistiken, Heatmaps, Tracking-Video
  infer, video, cv    ONNX Runtime, Video lesen/schreiben, Bildverarbeitung
videoanalyse/         Viewer TeamWERK-VideoAnalyse (eframe/egui)
tools/sam3/           SAM-3.1-Helfer hb-sam3 (Swift + MLX, für make m2)
openspec/             Anforderungen (specs/) und Changes (changes/) nach OpenSpec
docs/                 Anleitung für Apple Silicon (M2.md), Stand des Rust-Ports (rust/)
Makefile              Modelle, Build, Tests, Pakete
```

## TeamWERK-VideoAnalyse und TeamWERK

Trainer bekommen die TeamWERK-VideoAnalyse (früher SpielWERK) als App aus TeamWERK: im Menü „Video hochladen“ unter
„TeamWERK-VideoAnalyse“ (Apple Silicon ab macOS 14, Intel-Macs ab macOS 13.4, Windows 10/11 x64). TeamWERK
holt die ZIPs mit `make publish-videoanalyse` aus dem neuesten GitHub-Release dieses Repos. Intel
und Windows fehlt SAM 3.1 (MLX gibt es nur für Apple Silicon) und damit der optionale Schritt
„Torecken schätzen“; die Erkennung läuft auf Intel-Macs auf der CPU, unter Windows über
DirectML. Unter Windows: ZIP entpacken, `TeamWERK-VideoAnalyse\teamwerk-videoanalyse.exe` starten (nicht signiert,
SmartScreen: „Weitere Informationen“ → „Trotzdem ausführen“).

- **Installieren:** ZIP öffnen, `TeamWERK-VideoAnalyse.app` in „Programme“ ziehen. Die App ist ad hoc
  signiert, nicht notarisiert: beim ersten Mal Rechtsklick → „Öffnen“.
- **Erster Start:** fehlen die Erkennungsmodelle (3,7 GB, Intel ohne SAM 3.1 etwa 0,2 GB), fragt die App, ob sie sie lädt
  (`hb setup`, mit Fortschritt; SAM 3.1 steht unter der SAM License, der man damit
  zustimmt). Spiele ansehen und Analysen aus TeamWERK laden geht auch ohne.
- **Ablegen:** an einem fertigen Spiel aus TeamWERK „TeamWERK“ → „In TeamWERK ablegen“. Die
  Analyse geht als ZIP an das Video in TeamWERK, ohne Namen: `match.json` nur mit Seiten
  und Rückennummern, `events.csv` (Namen aus dem Spielbericht) bleibt hier, `run.json` ohne
  lokalen Videopfad. Die erlaubten Dateien stehen in `crates/library/src/analysis.rs`
  (`ANALYSIS_FILES`), gleich lautend mit TeamWERK. Eine vorhandene Analyse wird erst nach
  Rückfrage ersetzt. Sehen kann sie, wer das Video sehen darf; ablegen, wer dafür Videos
  hochladen darf.
- **Laden:** im Video-Dialog eines Spiels zeigt „Analyse“ eine vorhandene Analyse; „Mit
  Analyse laden“ holt sie und dann das Video. Das Spiel steht danach auf „aus TeamWERK“
  und muss nicht neu gerechnet werden. Der Dialog „TeamWERK“ zeigt den Stand (aktuell,
  hier geändert, in TeamWERK neuer) und lädt auf Wunsch neu.

Die App enthält ffmpeg als statischen GPL-Build ([ffmpeg-static](https://github.com/eugeneware/ffmpeg-static),
gepinnt in `scripts/make-app.sh`; Lizenz und Herkunft in `Contents/Resources/ffmpeg/`),
für die Videowiedergabe und das Laden aus TeamWERK.

## Datenschutz

Videos, Spielberichte und alle Ergebnisse (Run-Verzeichnisse mit Wegen, Rückennummern,
Bildausschnitten und Videos von Jugendlichen) bleiben lokal und stehen in `.gitignore`.
Die Erkennung läuft vollständig lokal, ohne Cloud-Dienste. Testdaten im Repository sind
synthetisch.

## Ablauf

Alle Ergebnisse einer Analyse liegen in einem **Run-Verzeichnis** (`runs/` und Videodateien
stehen in `.gitignore`). Das Video wird nicht kopiert; `run.json` enthält seinen Pfad.

```bash
R=runs/spiel-2026-09-20-h1
# 1. Kalibrierung (einmal je Video)
bin/hb keyframes VIDEO.mp4 --run $R --start 0 --end 600
bin/hb annotate --run $R          # Torpfosten und Feldpunkte klicken
bin/hb solve    --run $R
bin/hb track    --run $R
bin/hb overlay  --run $R          # Sichtprüfung
# 2. Wurfanalyse (Spielverlauf als events.csv + match.json im Run, siehe Abschnitt 6)
bin/hb shots          --run $R
bin/hb analysis-video --run $R
bin/hb shotmap        --run $R
# 3. Spieler, Ball, Tore, Analysen (Abschnitt 8)
bin/hb teams      --run $R        # Farbgruppen und Rollenvorschläge (Rollen in der VideoAnalyse bestätigen)
bin/hb detect     --run $R        # rechenintensiv, setzt nach Abbruch fort
bin/hb players    --run $R
bin/hb ball       --run $R
bin/hb scoreboard --run $R        # braucht scoreboard.json (Ecken der Anzeigetafel)
bin/hb goals      --run $R
bin/hb scenes     --run $R
bin/hb clips      --run $R --kind tor   # alle Tore als ein Video mit Kapiteln
bin/hb stats      --run $R
bin/hb report     --run $R
bin/hb tracking-video --run $R
```

Frame-Nummern und Zeitstempel beziehen sich immer auf das Originalvideo. Zeitstempel sind
die Präsentationszeitstempel des Containers: Das Testvideo verliert etwa alle 4 s zwei
Frames, `Frame / FPS` läge am Ende um bis zu 26 s daneben. Bei variabler Bildrate gibt `hb`
eine Warnung aus.

## 1. `hb keyframes` – Schlüsselbilder und Panorama

```bash
bin/hb keyframes VIDEO --run DIR [--start S] [--end S] [--intrinsics keyframes.json|calibration.json]
```

1. Grobe Spur mit ca. 5 FPS auf 640×360: KLT-Merkmale zwischen aufeinanderfolgenden
   Frames, Drehung per RANSAC auf Sichtstrahlen, Schärfe als Varianz des Laplace-Operators.
   Reißt die Spur länger als 2 s ab, ortet sie sich per SIFT an den bisherigen Kandidaten neu.
2. Je ca. 6° Schwenk ein Schlüsselbild: das schärfste Bild mit hoher Inlierquote.
3. SIFT-Abgleich aller Schlüsselbild-Paare in voller Auflösung, Bündelausgleichung von
   Brennweite `f`, Verzeichnung `k1`, `k2` und den Rotationen der Schlüsselbilder.
4. Panorama zur Sichtkontrolle und abgedeckter Schwenkbereich (Konsole und
   `keyframes.json`). Ist der sichtbare Schwenkbereich kleiner als 90°, weist die Konsole
   darauf hin, dass der Zeitbereich vermutlich nicht die ganze Halle zeigt.

Die grobe Spur beginnt mit einer verzeichnungsfreien Linse (70° Bildwinkel). Verzeichnet die
Linse stark, reißt sie bei jedem Schwenk ab. Verfolgt sie weniger als 90 % der Schritte,
läuft ein **zweiter Durchgang** mit Brennweite und Verzeichnung aus der Bündelausgleichung des
ersten; behalten wird der Durchgang mit dem höheren Anteil (`coarse_track.passes`,
`first_pass_ok_ratio`, `init` in `keyframes.json`). Großwallstadt (1080p, k1 ≈ −0,3),
0–300 s: erster Durchgang 64 %, 4 Schlüsselbilder; zweiter 90 %, 14 Schlüsselbilder, 161°,
beide Tore. Leonberg bleibt bei einem Durchgang (99 %). `--intrinsics` gibt die Startwerte
aus einem früheren Lauf desselben Bildformats vor; dann gibt es keinen zweiten Durchgang
(Change `keyframes-distortion`).

Ausgaben im Run-Verzeichnis:

| Datei | Inhalt |
|---|---|
| `run.json` | Videopfad, Auflösung, Bildrate (nominal und im Mittel), Zeitbereich, Formatversion |
| `keyframes.json` | Kameraparameter aus der Panorama-Bündelausgleichung; je Schlüsselbild Frame-Nummer, Zeit, Schärfe, Inlierquote, Rotation (Quaternion, Panorama-System), Schwenk/Neigung/Roll; Abdeckung; Statistik |
| `keyframes/kf_NN_fFFFFFF.jpg` | Schlüsselbilder in voller Auflösung |
| `keyframe_matches.npz` | Merkmalspaare (Inlier) zwischen Schlüsselbildern, Eingabe für `hb solve` |
| `panorama.jpg` | equirektangulares Schwenk/Neigungs-Panorama |

Die Rotationen in `keyframes.json` beziehen sich auf ein **Panorama-System** (erster Frame
als waagerecht angenommen). `hb solve` setzt es in Bezug zum Feld.

## 2. `hb annotate` – Feldpunkte zuordnen

```bash
bin/hb annotate --run DIR
```

Ein Fenster zeigt ein Schlüsselbild in voller Auflösung und rechts eine Textleiste:
Feldpunkt-Katalog (`*` = in diesem Schlüsselbild gesetzt, `(n)` = Anzahl Schlüsselbilder
mit diesem Punkt), gewählter Punkt mit Feldkoordinaten, Tastenbelegung und Zähler der
Schätz- und Kontrollpunkte. Eine 4-fach-Lupe folgt der Maus für pixelgenaues Klicken.

Jede Änderung wird sofort in `annotations.json` gespeichert. Beim nächsten Start sind alle
Zuordnungen wieder da und lassen sich verschieben oder löschen. Derselbe Feldpunkt darf in
mehreren Schlüsselbildern gesetzt werden.

### Tasten

| Taste | Aktion |
|---|---|
| Pfeil links/rechts, a/d | Schluesselbild wechseln |
| n / p | naechster / vorheriger Katalogpunkt |
| Klick in die Liste | Katalogpunkt waehlen |
| Linksklick ins Bild | Katalogpunkt setzen |
| Ziehen | Punkt verschieben |
| Entf / Backspace | Punkt loeschen |
| Leertaste | naechster Vorschlag |
| Enter / j | Vorschlag bestaetigen |
| k | Kontrollpunkt an/aus |
| v | Vorschlaege an/aus |
| s | speichern (auch automatisch) |
| q / Esc | beenden |

Die Texte im Fenster sind ohne Umlaute, weil die eingebauten Hershey-Schriften (wie in OpenCV) keine kennen. Ein Klick
auf einen vorhandenen Punkt (bis 7 px Abstand) verschiebt ihn, statt einen neuen zu setzen.
`Entf` und `k` wirken auf den Punkt unter der Maus, sonst auf den gewählten Katalogpunkt im
aktuellen Schlüsselbild.

Markierungen: grüner Kreis = Schätzpunkt, blaues Quadrat = Kontrollpunkt, rot = Schätzpunkt
mit auffälligem Restfehler (über 5 px und über dem 3-fachen Median, live aus dem letzten
`hb solve` berechnet). Nach einem ersten `hb solve` erscheinen alle Katalogpunkte als graue
Vorschläge an ihrer projizierten Position (`v` blendet sie aus und ein).

### Vorschläge prüfen statt selbst klicken

Sobald `hb solve` einmal gelaufen ist (mindestens 8 Punkte in beiden Hälften), schlägt
`hb propose` die übrigen Feldpunkte vor:

```bash
bin/hb propose --run DIR [--per-point 2]
bin/hb annotate --run DIR
```

`propose` schätzt die Kamera aus den bestätigten Klicks ohne die auffälligen und projiziert
jeden Katalogpunkt in bis zu 2 Schlüsselbilder: eines mit dem Punkt nahe der Bildmitte, eines
mit dem Punkt nahe am Bildrand. Die Vorschläge stehen mit `proposed: true` in
`annotations.json` und erscheinen im Fenster magenta mit „?“; eine zweite Lupe zeigt den
aktuellen Vorschlag vergrößert. `Leertaste` springt zum nächsten Vorschlag (auch über
Schlüsselbilder hinweg), `Enter` bestätigt, Ziehen korrigiert und bestätigt, `Backspace`
verwirft (z. B. wenn der Punkt verdeckt ist). `hb solve` verwendet nur bestätigte Punkte.
Ein erneuter Aufruf von `propose` ersetzt alle noch offenen Vorschläge.

### Empfohlene Punktverteilung

- Mindestens **8 Schätzpunkte** in **beiden Spielfeldhälften**, besser 12 oder mehr.
- Über das ganze Bild verteilen, auch an die **Bildränder** und in die Ecken, wo die
  Verzeichnung am größten ist; sonst lassen sich `f` und `k1` nicht trennen.
- Zusätzlich zu Bodenpunkten die **Pfostenoberkanten** beider Tore (z = 2 m) setzen; sie
  stabilisieren die Kamerahöhe.
- Mindestens **3 Kontrollpunkte** mit `k` markieren (z. B. 7m-Marken, 4m-Linien, eine Ecke),
  verteilt auf beide Hälften. Sie gehen nicht in die Schätzung ein und messen nur die
  Genauigkeit.
- Punkte auf der Mittellinie zählen für keine Hälfte.
- Die Auswechsellinien gibt es als Punkte an beiden Seitenlinien (`auswechsel_links` = fern,
  `auswechsel_links_nah` = Kameraseite); setzen nur dort, wo sie wirklich markiert sind.
- **Wechselzone:** In der VideoAnalyse unter „Spielfeld vermessen“ wählen, auf welcher Seitenlinie die
  Bänke sitzen („Kameraseite“, „gegenüber“, „weiß nicht“) – auch wenn die Zone in keinem Bild
  zu sehen ist; sie liegt nach den Regeln 4,5 m beidseits der Mittellinie. Steht in
  `match.json` als `"bench_side": "nah" | "fern"`; ändern macht nur Spieler und die Schritte
  danach veraltet.

## 3. `hb solve` – Kameramodell und Genauigkeitsbericht

```bash
bin/hb solve --run DIR [--fix-k2]
```

- Bei weniger als 8 Schätzpunkten oder fehlender Spielfeldhälfte bricht `solve` ab und
  nennt, was fehlt.
- Initialisierung: `solvePnP` auf dem Schlüsselbild mit den meisten Klicks (mindestens 4);
  die übrigen Schlüsselbilder folgen über ihre Panorama-Rotationen.
- Gemeinsame Bündelausgleichung aus Merkmalspaaren zwischen Schlüsselbildern und
  zugeordneten Feldpunkten. Parameter: `f`, `k1`, `k2` (`--fix-k2` hält `k2` bei 0),
  Kamerazentrum `C`, eine Rotation je Schlüsselbild; robuste Verlustfunktion (`soft_l1`).
- Bericht: Restfehler je Punkt (Ausreißer markiert), Abweichung jedes Kontrollpunkts in
  Metern (Klick mit dem Boden geschnitten, bei Pfostenoberkanten mit z = 2 m) und die
  Erfolgskriterien: mittlerer Restfehler ≤ 3 px (bei 1280×720) und mittlere Abweichung der
  Kontrollpunkte ≤ 0,5 m bei mindestens 3 Kontrollpunkten.

`calibration.json` (Formatversion 1):

| Schlüssel | Inhalt |
|---|---|
| `camera.intrinsics` | `f`, `cx`, `cy`, `k1`, `k2`, `width`, `height` |
| `camera.C` | Kamerazentrum in Feldkoordinaten (m) |
| `camera.panorama_to_court` | Rotation M mit R_Feld = R_Panorama · M |
| `keyframes[]` | `frame`, `quat_wxyz` (Feld -> Kamera), `pan_deg`, `tilt_deg`, `roll_deg` |
| `points[]` | jede Zuordnung: `name`, `frame`, `u`, `v`, `control`, `residual_px`, `outlier` bzw. `deviation_m` |
| `report` | Anzahlen, mittlerer/medianer Restfehler, Ausreißergrenze, `criteria` (Werte, Grenzen, erfüllt) |
| `optimizer` | Angaben zur Konvergenz |

Kameramodell: `x_cam = R (X - C)`; Pixel = `f · xn · (1 + k1 r² + k2 r⁴) + (cx, cy)` mit
`xn = x_cam[:2] / x_cam[2]` (wie OpenCV mit Verzeichnung `(k1, k2, 0, 0)`). Kameraachsen:
x nach rechts, y nach unten, z nach vorn.

## 4. `hb track` – Ausrichtung pro Frame

```bash
bin/hb track --run DIR
```

Für jeden Frame im Zeitbereich des Runs: Verkettung per KLT + RANSAC vom vorherigen Frame
(640×360). Alle 15 Frames, bei schwacher Verkettung und immer nach einer Lücke ersetzt eine
SIFT-Registrierung gegen die 1–2 nächsten Schlüsselbilder die verkettete Schätzung (kein
Drift).

Zwei Threads: Der Lese-Thread wandelt jeden Frame um (Grau, 640×360, Schärfe, KLT-Pyramide und
Ecken), während der Tracker den vorigen misst. Pyramide und Ecken eines Frames entstehen
einmal und dienen erst als aktueller, dann als vorheriger Frame. Ist eine Verankerung ohnehin
fällig, laufen ihre SIFT-Merkmale neben der Verkettung. Das FLANN-Matching zieht wie in
OpenCV aus einem Zufallszustand je Thread; der Tracker-Thread übernimmt ihn vom Aufrufer, die
Ergebnisse sind dieselben wie mit einem Thread.

Status je Frame:

- `ok`: mindestens 40 Inlier und Inlierquote ≥ 0,4 (Verankerung: ≥ 0,25), und der Frame ist
  nicht unscharf. Unscharf heißt: Die Laplace-Varianz liegt unter 50 % des Medians der Frames
  im Fenster ±2 s. Die Schwelle passt sich so der gerade sichtbaren Szene an.
- `interpoliert`: sonst, falls die Lücke zwischen den umgebenden `ok`-Frames höchstens 3 s
  beträgt; Rotation per Slerp.
- `fehlgeschlagen`: längere Lücken; keine Rotation.

Die Schwellen stehen in `TrackConfig` (`track.py`).

`poses.csv`, eine Zeile je Frame:

| Spalte | Inhalt |
|---|---|
| `frame` | Frame-Nummer im Originalvideo |
| `time_s` | Zeitstempel in Sekunden (Präsentationszeitstempel) |
| `qw` | Rotation Feld -> Kamera als Quaternion (leer bei `fehlgeschlagen`) |
| `qx` | |
| `qy` | |
| `qz` | |
| `pan_deg` | Schwenk: 0 = Blick entlang +y, positiv nach rechts (+x) |
| `tilt_deg` | Neigung: negativ = Blick nach unten |
| `roll_deg` | Rollwinkel um die Blickrichtung |
| `status` | `ok`, `interpoliert` oder `fehlgeschlagen` |
| `inliers` | Inlier der verwendeten Schätzung |

Nutzung in späteren Werkzeugen (ohne Neuberechnung, nur `calibration.json` und `poses.csv`):

```rust
let geo = hb_geometry::load_calibration("runs/leonberg-2026-09-20-h1")?;
let (xy, ok) = geo.pixel_to_court(9000, 640.0, 500.0);     // (x, y) in m
let (uv, ok) = geo.court_to_pixel(9000, -13.0, 0.0, 0.0);  // (u, v)
```

`ok == false` heißt „keine Position“: Der Frame ist fehlgeschlagen, der Sichtstrahl trifft den
Boden nicht, oder der Punkt liegt hinter der Kamera.

## 5. `hb overlay` und `hb snapshot` – Sichtprüfung

```bash
bin/hb overlay  --run DIR [--start S] [--end S] [--output DATEI]
bin/hb snapshot --run DIR --at T [--at T ...] [--frame N ...]
```

`overlay` schreibt `overlay.mp4` (H.264, Originalauflösung, nominale Bildrate) mit allen
Feldlinien und den Torrahmen (3 x 2 m, dreidimensional) über jedem Frame. Die Linien werden
alle 5 cm abgetastet und mit dem vollständigen Linsenmodell projiziert; gerade Linien am
Bildrand erscheinen deshalb genauso gekrümmt wie im Original. `snapshot` schreibt
Einzelbilder nach `snapshots/frameFFFFFF_tTTTT.TTTs.jpg` (Frame-Nummer und Zeitstempel im
Namen); `--at` wählt den Frame, der dem Zeitpunkt im verfolgten Bereich am nächsten liegt.

### Farblegende

| Status | Linien | Statustext |
|---|---|---|
| `ok` | grün | grün |
| `interpoliert` | gelb | gelb |
| `fehlgeschlagen` | keine | rot |
| `keine Ausrichtung` (Frame nicht verfolgt) | keine | weiß |

Das Feld oben links zeigt Frame-Nummer, Zeitstempel und Status.

## 6. `hb shots` – Würfe erfassen

Voraussetzungen: ein kalibrierter und verfolgter Run (`calibration.json`, `poses.csv`) und der
Spielverlauf im Run-Verzeichnis:

- `events.csv`: Spalten `seq, clock_time, game_time, game_second, kind, side, number, name, team,
  score_home, score_guest`; `kind` ist `tor`, `7m_tor`, `7m_kein_tor`, `zeitstrafe`, `verwarnung`,
  `disqualifikation` oder `auszeit`, `side` ist `heim` oder `gast`. Das Format entspricht dem
  Spielbericht-Modell von teamwerk.
- `match.json`: `home`, `guest`, `half_minutes`.

Beim Laden wird der Spielstand nachgerechnet; ein Widerspruch bricht mit Ereignis und
Spielzeit ab. Beide Dateien enthalten Namen und gehören nicht ins Repo.

```bash
bin/hb shots --run DIR              # erfassen
bin/hb shots --run DIR --recompute  # Positionen nach neuer Kalibrierung neu berechnen
```

Ablauf:

1. **Anker setzen**: In einem ruhigen Frame mit lesbarer Anzeigetafel `t` drücken, die Spielzeit
   als Ziffern tippen (`632` für 6:32) und `Enter`. Die Videozeit läuft bei Unterbrechungen weiter,
   die Spieluhr steht; aus den Ankern bestimmt das Werkzeug je Tor ein Zeitfenster, in dem es
   liegen muss. Videozeit 0 gilt als Anpfiff. Jedes erfasste Tor wird selbst zum Anker, die
   Fenster der folgenden Tore werden dadurch enger. Die Spielzeiten des Berichts laufen der
   Anzeigetafel einige Sekunden hinterher; erfasste Tore gelten deshalb mit 5 s Toleranz, und
   die Fenster reichen entsprechend früher. Widersprüchliche Anker von der Anzeigetafel werden
   abgelehnt; ein Klick auf Abwurf oder Ball wird nie verworfen, bei Widersprüchen erscheint
   eine rote Warnung im Bild.
2. **Tor suchen**: `n`/`p` springen an den Anfang des Fensters des nächsten bzw. vorigen Tors;
   mit `l` (1 s) und `.` (10 Frames) vorwärts bis zum Wurf.
3. **Absprung**: Im Moment des Absprungs `w` drücken und auf den Fußpunkt des Werfers klicken
   (beim Sprungwurf der letzte Bodenkontakt, außerhalb des Kreises). Daraus wird die
   Wurfposition in Feldmetern.
4. **Ball**: Im Frame, in dem der Ball die Torlinie überquert, `b` drücken und auf den Ball
   klicken. Daraus wird der Treffpunkt im Tor: Breite `b` 0–3 m vom linken Pfosten aus Sicht des
   Werfers, Höhe `h` 0–2 m. Liegt der Punkt mehr als 0,3 m außerhalb des Rahmens, ist er als
   unplausibel markiert (`!`).
5. **Überspringen**: `x` und eine Ziffer (1 nicht im Bild, 2 Werfer verdeckt, 3 Ball nicht
   sichtbar, 4 Kamera schwenkt zu schnell); `r` öffnet das Tor wieder.

Frames mit Status `fehlgeschlagen` werden für Abwurf und Ball abgelehnt. Jede Änderung wird
sofort in `shots.json` gespeichert (Anker, je Tor Pixel und abgeleitete Größen, Status).

### Tasten `hb shots`

| Taste | Aktion |
|---|---|
| Pfeil links/rechts, a/d | 1 Frame zurueck/vor |
| A/D oder , / . | 10 Frames zurueck/vor |
| j / l | 1 s zurueck/vor |
| n / p | naechstes/voriges Tor (Fensteranfang) |
| t, Ziffern, Enter | Anker: Spielzeit der Anzeigetafel |
| Entf / Backspace | Anker beim aktuellen Frame loeschen |
| w, Klick | Abwurf: Fusspunkt des Werfers |
| b, Klick | Ball beim Ueberqueren der Torlinie |
| x, 1-4 | Tor ueberspringen (Begruendung) |
| r | Tor wieder oeffnen |
| q / Esc | beenden |

## 7. `hb analysis-video` und `hb shotmap` – Würfe sichtbar machen

```bash
bin/hb analysis-video --run DIR [--start S] [--end S] [--output DATEI]
bin/hb shotmap --run DIR
```

`analysis-video` schreibt `analysis.mp4` (Originalauflösung, nominale Bildrate) mit:

- **Spielstand** oben rechts, dauerhaft. Er wechselt im Ballframe eines erfassten Tors bzw.
  in der Mitte des Zeitfensters eines nicht erfassten.
- je erfasstem Tor von 2 s vor dem Abwurf bis 3 s nach dem Ballframe:
  - **Infobox** oben links: Art, Spielstand, Spielzeit, Rückennummer, Name, Mannschaft.
  - **Abwurfmarkierung**: Kreis mit 0,5 m Radius auf dem Hallenboden mit senkrechtem Strich
    und Rückennummer.
  - **gestrichelte Linie** vom Abwurfpunkt (1,5 m Höhe) zum Treffpunkt.
  - **hervorgehobener Torrahmen** mit dem Treffpunkt als weißem Punkt.
  - In Frames mit Status `fehlgeschlagen` erscheint nur die Infobox.
- **Einblendungen** unten rechts: Feldskizze mit den Abwurfpunkten und Toransicht (aus Sicht des
  Werfers) mit den Treffpunkten aller bis dahin gefallenen Tore. Das aktuelle Tor ist größer und
  weiß umrandet.

`shotmap` schreibt `shotmap.png`: je Mannschaft die angegriffene Feldhälfte mit den
Abwurfpunkten und das Tor aus Sicht des Werfers mit den Treffpunkten, jeweils mit
Rückennummer.

### Farblegende Wurfanalyse

| Element | Farbe / Form |
|---|---|
| `heim` | gelb |
| `gast` | blau |
| Tor | Kreis |
| 7m-Tor | Quadrat |
| aktuelles Tor in den Einblendungen | weiß umrandet |

**Personenbezug:** `events.csv`, `shots.json`, `analysis.mp4` und `shotmap.png` enthalten
Namen bzw. Bilder von Jugendlichen. Sie liegen nur im Run-Verzeichnis (`runs/` ist in
`.gitignore`) und werden nicht weitergegeben.

## 8. Spieler, Ball, Tore und Analysen (Spike `player-ball-tracking-spike`)

Voraussetzung: kalibrierter und verfolgter Run (`hb solve`, `hb track`), `make models`.
Reihenfolge:

```bash
bin/hb teams      --run DIR   # Farbgruppen bilden, Rolle je Gruppe vorschlagen (vor oder nach detect)
bin/hb detect     --run DIR   # Personen und Ballkandidaten je Frame (teuer, einmal)
bin/hb players    --run DIR   # Wege, Rollen, Rückennummern (braucht die Rollen in teams.json)
bin/hb ball       --run DIR   # Ballspur, Flüge, 3D-Bahnen
bin/hb scoreboard --run DIR   # Spielzeit und Spielstand von der Anzeigetafel
bin/hb goals      --run DIR   # Tore im Video finden, Torschützen bestimmen, mit Bericht abgleichen
bin/hb phases     --run DIR   # Angriffe je Team und Pausen (phases.json)
bin/hb scenes     --run DIR   # Szenenliste aus Bericht, Tafel und Torsuche (scenes.json)
bin/hb clips      --run DIR [--kind tor --side heim --number 8 ...]  # Zusammenschnitt der Szenen (clips/)
bin/hb stats      --run DIR   # Kennzahlen und Bilder in DIR/stats
bin/hb report     --run DIR   # Auswertung: DIR/report.html (mit Video), DIR/report_teilen.html
bin/hb tracking-video --run DIR [--start S --end S | --frame N ...]
```

- **`hb detect`**: YOLOX-S (ONNX, siehe [Inferenz und Profile](#inferenz-und-profile)) auf 704×704-Kacheln, damit
  der Ball nahe der Originalauflösung bleibt; ca. 0,6 s je Frame auf einem Intel-Mac (CPU).
  Die untere Reihe liegt am unteren Bildrand; reicht das Spielfeld (bis 2,4 m Kopfhöhe) darüber
  hinaus, deckt eine zweite Reihe den Rest, auch wenn nur ein schmaler Streifen fehlt (720p:
  16 px). Höhere Kacheln würden die Personen im Netz (feste Eingabe 640 px) verkleinern: 2 %
  weniger Personen, weniger gelesene Rückennummern.
  Je Person Fußpunkt → Feldposition (`PixelToCourt`), Farbe von Oberkörper und Hose; Personen
  außerhalb Spielfeld + 1 m entfallen. Ballkandidaten aus dem Netz (`sports ball`) und aus
  Bewegung: die zwei vorigen Frames werden über die bekannte Kameradrehung exakt ins aktuelle
  Bild gerechnet, kleine bewegte Flecken über dem Spielfeld sind Kandidaten. Ein Abbruch setzt
  am letzten vollständigen Frame fort (`detect_progress.txt`). `--snapshot N` zeichnet die
  Erkennung einzelner Frames nach `snapshots/`.
- **`hb players`**: Verfolgung in Feldkoordinaten (Kalman, zweistufige Zuordnung), Pause statt
  erfundener Positionen, wenn ein Spieler den Bildausschnitt verlässt. Zuschauer auf der nahen
  Tribüne werden über ihre scheinbare Körpergröße verworfen (nicht an der fernen Linie: dort
  erscheinen Spieler in den Ecken nur 1,3–1,5 m groß, Leonberg). Geister fallen weg:
  - Wege unter 1,5 s, außer sie überbrücken zwei andere Wege (Spieler bei einer Kreuzung kurz
    verdeckt);
  - kurze Wege auf einer anderen Person (zweiter Kasten);
  - Stehende an oder hinter der Seitenlinie, etwa Trainer im dunklen Shirt.
  Fehlt in einem Weg die Nummer kürzer als 1 s zwischen gleichen Nummern, gilt sie weiter.
  Bericht-Anker: Liegt `goals.json` eines früheren Laufs im Run, prüft `hb players` je Tor, ob
  die Nummer des Schützen in den 3 s vor dem Wurf nirgends steht und genau ein Feldspieler der
  Mannschaft keine Nummer hat. Dann ist er der Schütze und bekommt die Nummer. Das hilft bei
  Spielern, deren Rücken die Kamera nie sieht (Rechtsaußen auf der fernen Seite). Ablauf:
  `hb players`, `hb goals`, nochmals `hb players`, dann `hb goals`, `hb phases`, `hb stats`,
  `hb scenes`.
  Handkorrekturen: Einträge aus `number_edits.json` (Rechtsklick im Viewer) gehen an den
  Feldspieler der Mannschaft, der zu dieser Zeit am nächsten steht (höchstens 1,5 m). Sein
  Wegstück trägt die Nummer fest, auch gegen Kamera-Lesungen, und kein anderes Stück bekommt
  sie zur selben Zeit. Je Eintrag meldet eine Zeile, welcher Weg sie bekam.
  Die Farbgruppen werden gleich nach der Kamera festgelegt (`hb teams`): solange es noch keine
  `detections.csv` gibt, erkennt `hb teams` die Personen auf den Schlüsselbildern und je 0,5 s und
  1 s davor und danach (Lage aus der Kamera des Schlüsselbilds), etwa eine halbe Minute. Danach
  laufen Erkennung und alle weiteren Schritte ohne Eingabe durch. Nur `hb players` liest
  `teams.json`: Rollen später ändern macht Spieler und Folgeschritte veraltet, die Erkennung nicht.
  Fehlt `teams.json` beim ersten `hb players`, entstehen
  `teams.json` (Farbgruppen), `teams_proposal.json` (vorgeschlagene Rolle je Gruppe mit
  Begründung), `teams_samples/` und `teams_samples.jpg` (Beispiele je Gruppe). Die Rollen
  bestätigt man in der VideoAnalyse („Farbgruppen zuordnen“, auch `teamwerk-videoanalyse --farbgruppen <run>`) oder
  trägt sie unter `"roles"` ein: `heim`, `gast`, `tw_heim`, `tw_gast`, `schiri` oder `verwerfen`.
  `hb teams --run <run>` rechnet die Vorschläge neu (teams.json bleibt): gleiche Farben bilden eine
  Familie; die zwei Familien mit den meisten Personen gleichzeitig im Feld sind die Mannschaften,
  Familien mit viel Torraum Torhüter (der Mannschaft, die im Mittel näher an ihrem Tor steht),
  kleine Familien im Feld Schiris. Heim/Gast entscheidet ein früheres Spiel derselben Mannschaft
  im selben Ordner; ohne eines ist es als „bitte prüfen“ markiert.
  Der Bildschirm zeigt je Rolle eine Karte (Heim, Gast, TW Heim, TW Gast, Schiri, Verworfen) mit
  einer Trikot- und einer Hosenfarbe, abgetastet aus den Pixeln aller Beispielbilder der Karte
  (Brust- bzw. Hosenbereich, Median). Stimmt eine nicht, Klick aufs Farbfeld und dann im Bild auf
  die richtige Stelle (Pipette); „abtasten“ nimmt wieder die Bildfarbe. Gewählte Farben stehen in
  `teams_colors.json` – nur zur Anzeige, sie machen keinen Schritt veraltet. Die Farbgruppen
  dahinter bleiben unsichtbar. Ein Klick markiert ein Beispielbild, das nicht passt; oben die
  richtige Rolle wählen (oder „Aussortieren“); „Gleiche Farbe dazu“ markiert alle Bilder derselben
  Farbgruppe, dann wechselt die ganze Gruppe die Rolle. Die Farbe des Bilds wird ein weiteres Zentrum einer
  Gruppe dieser Rolle (`group_of` in `teams.json`, Rollen bleiben je Zentrum). Gemessen wird erst
  mit „Anwenden und neu messen“; „Gruppen neu bilden …“ verwirft alle Gruppen. Rot unterstrichen
  sind „Grenzfälle“: die Bilder, die am ehesten zu einer anderen Gruppe gehören.
  Farbe und Aussehen: `hb teams` speichert je Beispielbild das Re-ID-Merkmal (OSNet). Verschobene
  Bilder und mit „Fertig“ alle Bilder der Karten kommen als Beispiele unter `"appearance"` in
  `teams.json`. Sobald jede Gruppe eine Rolle hat, entscheiden über die Rolle jeder Person ihre
  5 ähnlichsten Beispiele, Farbe und Aussehen zusammen (Abstand = Farbabstand + 30 × (1 − Kosinus
  der Re-ID-Merkmale)) – in `hb teams` beim Neumessen, auf den Schlüsselbildern wie nach
  `hb detect`, und gleich in `hb players`. Nur nach der Farbe verwechselt man Rollen ähnlicher
  Farbe (dunkelrotes Trikot mit weißer Nummer misst fast so grau wie das Schiri-Shirt), und eine
  einzeln verschobene Person zieht als eigenes Farbzentrum alle mit, die ihr in der Farbe am
  nächsten sind. Gemessen an 197 von Hand beschrifteten Beispielbildern (Frid/Mühl): 96 % richtig
  statt 84 %. Ohne Beispiele oder Merkmale entscheidet die Farbe allein.
  Beispiele von den Karten (nicht von Hand verschobene), deren 9 ähnlichste Beispiele zu
  mindestens 60 % einer anderen Rolle gehören, zählen nicht: eine Farbgruppe kann Personen
  einer anderen Rolle enthalten.
  Beispielbilder zeigen nur Personen im Feld, die nicht bis 1 m an einer Seitenlinie sitzen
  (scheinbare Größe unter 1,45 m; Waldau, ferne Linie: Sitzende 1,24 m im Median, Spieler
  1,76 m): Bank und Kampfgericht tauchen auf keiner Karte auf (`hb players` lässt sie als
  „Stehende am Rand“ weg). Sobald Beispiele unter `"appearance"`
  stehen, zeigen die Karten nach „Anwenden und neu messen“ auch, wen das Aussehen in eine andere
  Rolle legt (als Grenzfall in deren Gruppe).
  Rückennummern: jeder Rückenausschnitt wird von PP-OCR und CRNN gelesen, beide decodiert auf
  die Kaderliste der Mannschaft, deren Trikotfarbe die Erkennung zeigt (`"roster"` in
  `match.json`); eine Nummer je Spieler und Zeitpunkt. Ausgaben `tracks.csv` und
  `jerseys.json` (alle Lesungen mit Zeit). Am Ende meldet `hb players` den Anteil der
  Feldspieler-Positionen mit Nummer und, falls im Run eine Handbeschriftung `gt_numbers.csv`
  liegt (Spalten `frame,time_s,team,u,v,number`; `team` = `x` für Nicht-Spieler), wie viele
  beschriftete Positionen die richtige, eine falsche oder keine Nummer tragen.
- **`hb ball`**: Kandidaten als Blickrichtungen (unabhängig vom Schwenk) zu Spuren verkettet,
  je Frame höchstens ein Ball; Abschnitte „am Spieler“ und „Flug“; je Flug eine Wurfparabel
  unter Schwerkraft, gestützt auf die Position des Werfers. Flüge, deren Tiefe entlang des
  Sichtstrahls unbestimmt ist, bleiben ohne 3D-Bahn. `ball.csv`, `flights.json`.
- **`hb scoreboard`**: Die Ecken der Anzeigetafel stehen einmal je Video in
  `scoreboard.json` (Pixel in einem Referenzframe plus Lage der Ziffern); die Tafel wird in jedem
  Frame entzerrt und die Siebensegment-Ziffern gelesen. Gesetzt wird sie in der VideoAnalyse beim
  „Spielfeld vermessen“ (Abschnitt „Anzeigetafel“): vier Ecken auf einem Schlüsselbild anklicken,
  dann auf der entzerrten Tafel je einen Rahmen um Spielzeit, Tore Heim und Tore Gast ziehen; die
  Rahmen werden in die Ziffernkästchen geteilt (Uhr mit Doppelpunkt-Lücke). Beim Lesen wird jede
  entzerrte Tafel per Kreuzkorrelation auf die des Referenzbilds geschoben (die Kamerastellung
  ist auf der Tafel nur auf eine Drittelziffer genau); aus 60 Stichproben über das Spiel legt
  `hb scoreboard` die Kästchen dann selbst auf die Ziffern: wo über das Spiel Segmente leuchten,
  Neigung kursiver Ziffern, hellster oder mittlerer Farbkanal (überstrahlte LEDs, deren Glühen
  unbeleuchtete Segmente füllt), einstellige Tore links oder rechts; gewählt wird, was am
  meisten liest, mit Spielbericht nur Spielstände, die es gab. Gespeichert wird das nicht, die
  gezogenen Rahmen bleiben. Das Referenzbild darf
  ein Schlüsselbild sein (Kamera aus `calibration.json`, auch ohne `poses.csv`). „keine in der
  Halle“ schreibt `"scoreboard": "keine"` in `match.json`: Tafel und Torsuche entfallen. `--dump S` legt alle S Sekunden die
  entzerrte Tafel ab (zum Einstellen der Ziffernlage). Entzerrt wird mit Rand (oben und unten
  30 % der Tafelhöhe, seitlich 10 % der Breite): Ziffern, die über die geklickten Ecken
  hinausragen oder durch eine leicht verschobene Kamerastellung herausrutschen, bleiben im Bild
  (Frid/Mühl 19.12.: die Uhr oben abgeschnitten, plausible Uhrwerte 42 → 523). Multiplex-LED-Tafeln
  zeigen je Videobild nur einen Teil der Ziffern (Mössingen 05.12.: die Zifferngruppen wechseln
  sich etwa alle 15 Bilder ab). `hb scoreboard` erkennt das an einer Probe über das Spiel
  (weniger als 2 von 3 Feldern je Bild gelesen) und nimmt dann je Segment das hellste der
  letzten 6 Ablesungen (0,7 s); `--pool N` setzt das von Hand, `--pool 1` schaltet es ab. Bei
  ruhigen Tafeln bleibt es aus, weil es bei Kameraschwenks verschmiert. `scoreboard.csv` mit `conf`
  (unsicherste Ziffer der ganzen Tafel) und `score_conf` (nur die Ziffern des Spielstands, damit
  eine schlecht lesbare Uhr gut gelesene Spielstände nicht verwirft).
- **`hb goals`**: Die Spielstände der Tafel werden an die Folge der Spielstände im Bericht
  angelehnt: jede Ablesung gehört zu einem Stand, die Stände folgen der Reihenfolge des
  Berichts, und es gewinnt die Zuordnung, der die meisten Ablesungen zustimmen. Einzelne
  falsch gelesene oder flackernde Bilder erfinden so kein Tor und vertauschen keines; ein Stand,
  den die Tafel nie zeigte, liegt zwischen seinen Nachbarn. Die Konsole meldet, wie viele Stände
  die Tafel zeigte und wie viele Ablesungen widersprechen. Zeigt die Tafel weniger als 3 Stände
  des Berichts, gelten wie bisher nur mehrfach gleich gelesene Stände. Frid/Mühl 19.12.: 52 von
  54 Toren mit Tafelfenster (vorher 3, weil die unlesbare Uhr die Spielstände mit verwarf), alle
  in Berichtsreihenfolge; Mössingen 15.11.: 48 von 48 (vorher 45). Für jedes Tor des Berichts:
  Spielstandwechsel auf der Tafel (bis 8 s nach dem Wurf) und Spieluhr ergeben ein Zeitfenster. Darin sucht es den Moment, in dem die werfende
  Mannschaft zuletzt tief in der gegnerischen Hälfte stand, bevor sie geschlossen zum Anwurf in
  die eigene Hälfte zurückläuft (`retreat_s`; jedes Tor erzwingt das). Der Torzeitpunkt ist der
  Moment kurz davor, in dem der nächste Angreifer am Tor steht (7m: der Spieler auf der
  7m-Marke); dessen Rückennummer aus Lesungen nahe am Tor. Einstellige Nummern zählen nur,
  wenn beide Leser (CRNN, PP-OCR) sie lesen; Ziffernvorlagen (`digits.json`) helfen nur, wenn
  es für alle Kadernummern gleicher Länge Vorlagen gibt. `goals.json` und Vergleich mit dem
  Bericht auf der Konsole. Leonberg, ganze erste Halbzeit: 4 von 21 – der Werfer lässt sich
  aus Positionen und Ball nicht verlässlich erkennen. Verlässlich ist der umgekehrte Weg: Den
  Schützen nennt der Bericht, `hb goals` sucht im Fenster die Spur mit seiner Nummer und den
  Moment, in dem sie dem Tor am nächsten ist (7m: der Marke) – nahe am Rücklauf: jede Sekunde
  mehr als 3 s davon entfernt zählt wie 1,5 m Abstand, und einzelne Messpunkte ohne Nachbarn
  (Fehlzuordnungen) zählen nicht. Wurfposition ist der **Absprung**, immer außerhalb des
  Torraums: landet der Schütze im Kreis, die letzte Position vor der 6-m-Linie (bei einer
  Lücke in der Spur der Schnittpunkt seines Wegs mit der Linie, ohne Position davor die
  Landung auf die Linie geschoben); landet er davor, seine Position eine halbe Sekunde
  (höchstens 1,5 m) vor der Landung – `report_track`, `report_shot_s`, `report_shot_xy` in
  `goals.json`. Leonberg: 21 von 21 gefunden, 16 an plausibler Wurfposition (höchstens 12 m
  vor dem Tor, 7m höchstens 2 m neben der Marke; `report_plausible`). Mössingen (46 Tore): 42
  gefunden; der Rücklauf verlegt bei 6 Toren den Wurf (3 am Video geprüft, vorher am
  Fensteranfang bzw. beim Foul vor dem Tor), 8 Wurfpositionen lagen vorher im Torraum.
- **`hb scenes`**: Szenenliste `scenes.json`, ohne Handarbeit aus Spielbericht, Anzeigetafel und
  (falls vorhanden) `goals.json`. Eine Szene je Berichtsereignis im Videobereich des Runs: `tor`
  (auch 7m-Tor), `7m` (vergeben), `strafe` (Zeitstrafe, Verwarnung, Disqualifikation), `auszeit`
  (vom Anhalten bis zum Wiederanlaufen der Spieluhr) und `ueberzahl` (die zwei Minuten einer
  Zeitstrafe für die andere Mannschaft). Je Szene `start_s`, `end_s`, `anchor_s` (Videosekunden),
  `game_time`, `score`, `title` („Tor Heim #8 · 2:1“), `players` (Rückennummer, Rolle, bei Toren der
  Weg aus `goals.json`; keine Namen), `sources` (`bericht`, `tafel`, `uhr`, `video`), `confidence`,
  `needs_review` (unter 0,75), `note`, `refs` (`event_seq`, `goal_seq`) und, von Hand,
  `comment` (Notiz) und `auto` (automatischer Stand einer geänderten Szene). Tore mit Standwechsel
  auf der Tafel gelten als sicher (0,95). Was nur über die Spieluhr verankert ist, wird mit dem
  Abstand zum nächsten Uhrwert unsicherer. Uhrwerte, deren Versatz Video − Spielzeit nicht zu den
  Uhrwerten der Umgebung passt, gelten als Fehllesung. Leonberg, 0–300 s: 4 Tore, alle sicher. `hb analyze` führt den Schritt nach `goals` aus.
- **`hb phases`**: Angriffsphasen je Team und Pausen in `phases.json`, ohne Ballerkennung. Alle
  0,5 s zählt die Aufstellung der Feldspieler (`tracks.csv`): Steht der Schwerpunkt mindestens
  4 m von der Mittellinie entfernt, greift das Team an, dessen Spieler im Mittel weiter vom Tor
  dieser Hälfte stehen (die Abwehr steht näher). Die Torhüter-Seite ist die Gegenprobe und geht
  in die Sicherheit ein. Ein Wechsel gilt nach 3 s, die Mitte-Strecke dazwischen wird geteilt.
  Angriffe unter 0,75 Sicherheit oder über 90 s sind zu prüfen. Pausen kommen aus der Spieluhr:
  die Zeit vor dem Anpfiff sowie Sprünge im Versatz Video − Spielzeit (Uhr stand), gelegt dorthin,
  wo sich die Spieler am wenigsten bewegen. Ohne Anzeigetafel gibt es keine Pausen. Netto =
  Bereich ohne Pausen. `hb scenes` übernimmt die Angriffe als Szenenart `angriff` mit Ergebnis
  (Tor, 7m, Strafe gegen die Abwehr, ohne Tor), etwa für `hb clips --kind angriff --side heim`.
  Jeder Angriff bekommt eine Art als Kategorie (`categories`): `konter` (bis 8 s vom Beginn
  bis zum Abschluss), `zweite_welle` (bis 15 s), sonst `positionsangriff`; bei 7m immer
  `positionsangriff`. Abschluss ist der Anker von Tor, 7m oder Strafe, sonst das Ende des
  Angriffs. Beginnt der Angriff in einer Überzahl-Szene, kommt `ueberzahl` oder `unterzahl`
  dazu. `hb clips --kategorie konter --ergebnis tor` filtert danach.

  **Muster (Vorschläge):** Aus den Wegen der Spieler mit Rückennummer, nur während eines
  Angriffs, entstehen Szenen `kreuzen` (zwei Angreifer bis 12 m vor dem Tor tauschen in 1,4 s
  die Seite und kommen sich näher als 2 m) und `eins_gegen_eins` (Angreifer 6–10 m vor dem Tor
  läuft schneller als 3 m/s aufs Tor, Verteidiger näher als 1,2 m). Alle sind zu prüfen
  (Sicherheit 0,5); B/X im Viewer sind die Wahrheit für die nächste Regelversion. Leonberg
  0–300 s: 5 × Kreuzen, 5 × 1:1.

  **Rückzug:** Je Ballverlust eine Szene `rueckzug`. Ballverlust ist jedes Tor (Torzeitpunkt aus
  `goals.json`) und jeder Wechsel der Angriffsphase ohne Tor; dort ist der Moment das
  gemeinsame Kehrtmachen aller Feldspieler (Schwerpunkt schneller als 1,2 m/s Richtung der
  eigenen Hälfte der verlierenden Mannschaft). Trifft die Mannschaft innerhalb von 12 s selbst,
  war es kein Ballverlust. Gemessen über 12 s:
  - Mannschaftszeit, bis von mindestens vier sichtbaren Feldspielern höchstens einer in der
    gegnerischen Hälfte ist (Titel „Rückzug Heim 4,1 s“). Sind länger als 2 s weniger als
    vier im Bild, ist sie nicht messbar („außer Bild“).
  - Je Spieler mit Nummer, der beim Ballverlust vorn stand: wie lange er danach noch in der
    gegnerischen Hälfte zu sehen ist. Ab 6 s ist er zu spät („· #26 spät“), die Szene ist dann
    zu prüfen. Wer außer Bild vorn bleibt, gilt nicht als zu spät.

  Dieselben Werte stehen in `stats/retreat.csv` (`hb stats`). Leonberg 0–300 s: 6 Ballverluste,
  Mannschaft 2,4–4,1 s (einmal außer Bild), kein Spieler zu spät.

  **Würfe:** Jede Torszene (auch 7m-Tor) bekommt einen Wurf `shot`:
  - Position: aus `shots.json` (`hb shots`), sonst vom Weg des Bericht-Schützen in
    `goals.json` (wenn plausibel), bei 7m der 7m-Punkt. Die Quelle steht in `source`.
  - Zone, aus Sicht des Schützen: `7m`, `kreis` (bis 7 m vom Tor), `aussen_links/rechts`
    (unter 4 m vor der Torlinie, über 4 m seitlich), `rueckraum_links/mitte/rechts`
    (±2 m), `fernwurf` (über 13 m).
  - Ecke 1–9 wie auf dem Ziffernblock (7 oben links … 3 unten rechts), aus `shots.json` oder
    von Hand im Viewer.
  - Abwehrformation des Gegners aus `stats/formations.csv` (`hb stats`). Es zählen 6:0, 5:1,
    4:2, 3:3, 3:2:1 und 1:5, „andere“ gilt als unbekannt. Angriffe bekommen die Formation mit der längsten
    Überdeckung.
  Zone und `gegen_6_0` usw. sind Kategorien, also z. B. `hb clips --kategorie rueckraum_links`
  oder `--kategorie gegen_5_1`. Fehlwürfe stehen nicht im Bericht und fehlen deshalb.
  Leonberg: 3 von 4 Toren mit Position (Außen links, Rückraum Mitte, 7m).
  Leonberg 0–300 s: netto 4:47 von 5:00, 9 Angriffe, alle 4 Tore im Angriff des treffenden
  Teams, 1 zu prüfen (Aufstellung zum 7m). Die Ballbesitz-Wahrheit `possession_gt.csv` stimmt
  hier nur zu 53 % mit dem angreifenden Team überein. Ihre Zuordnung über `tracks.csv` taugt
  nicht als Maßstab, siehe `openspec/changes/attack-phases/design.md`.
- **`hb clips`**: schneidet Szenen aus `scenes.json` aus dem Originalvideo. Filter:
  `--kind` (z. B. `tor,7m`), `--side` (`heim`/`gast`), `--number` (Rückennummern der
  Beteiligten), `--sicher` (ohne zu prüfende Szenen); innerhalb eines Filters ODER, zwischen
  Filtern UND. `--keys a,b,c` nimmt genau diese Szenen in dieser Reihenfolge (Playlist). `--before`/`--after` verlängern jede Szene. Jede Szene bekommt unten links eine
  eingebrannte Einblendung mit Spielzeit und Titel (Barlow Condensed, SIL OFL; `--ohne-text`
  lässt sie weg). Sie wird von `hb` gezeichnet, ffmpeg braucht kein `drawtext`. Ergebnis:
  `clips/<filter>.mp4` mit einem Kapitel je Szene und `clips/<filter>.vtt` mit den Titeln als
  Untertitel. Mit `--einzeln` entsteht je Szene eine Datei (`01_02-55_tor.mp4`). Kodiert wird
  mit `h264_videotoolbox`, wenn vorhanden (sonst `libx264`), mit fester nominaler Bildrate und
  mit Ton. Schnitte sind bildgenau in Präsentationszeit. Liegt das Video nicht mehr am Ort aus
  `run.json`, gibt `--video` den neuen Pfad an. Leonberg, `--kind tor`: 4 Szenen, 44 s, etwa 7 s
  Rechenzeit.
- **Viewer `teamwerk-videoanalyse`** (TeamWERK-VideoAnalyse, früher SpielWERK; Rust, eframe/egui 0.37 wie `../opencad`, Ordner `videoanalyse/`): zeigt das
  Video eines Runs mit Zeitleiste über die ganze Länge und der Szenenliste aus `scenes.json`.
  Klick auf eine Szene oder in die Zeitleiste springt dorthin. Filter-Chips je Szenenart.
  Tasten: Leertaste abspielen/anhalten, J/K vorige/nächste Szene, Pfeil links/rechts ±5 s.
  Dekodiert wird mit ffmpeg über eine Pipe (ohne Ton), ein Sprung braucht etwa 0,2 s.

  ```sh
  make viewer          # oder: cargo build --release -p teamwerk-videoanalyse (nach target/release/)
  bin/teamwerk-videoanalyse                     # Spieleliste mit Anmeldung an TeamWERK
  bin/teamwerk-videoanalyse --spiele runs       # weiteren Ordner mit Spielen einbinden (wird gemerkt)
  bin/teamwerk-videoanalyse runs/<run> [--video <pfad>] [--at 182.65] [--screenshot out.png]
  ```

  **Spieleliste:** Ohne Run startet die App mit der Liste aller Spiele: Run-Verzeichnisse im
  Spiele-Ordner (Standard `~/TeamWERK/spiele`) und in hinzugefügten Ordnern, nach der Anmeldung
  zusätzlich die Spiele der aktiven Saison aus TeamWERK. Spalten: Datum (JJJJ-MM-TT), Jugend
  (Kurzname der Mannschaft in TeamWERK, z. B. `mB2`; `team` in `match.json`), Begegnung,
  Ergebnis, Herkunft, Stand der Analyse (Tooltip: alle Schritte). Ein Klick auf die Überschrift
  sortiert, ein zweiter dreht die Reihenfolge um.
- Halbzeitdauer: vorbelegt aus den Einstellungen in TeamWERK (Halbzeitdauer je Altersklasse,
  `/api/age-class-rules`, braucht Leserecht auf Kader); die Altersklasse kommt aus dem Kurznamen
  der Mannschaft (`mB2` → B-Jugend). Ohne Recht oder ohne Altersklasse (z. B. Aktive): 30 min.
- Spalte Videos: wie viele Videos zum Spiel auf dem TeamWERK-Server liegen (auch zugeordnete
  Spiele, die schon geladen sind); grün, wenn mindestens eines zum Laden bereit ist, Tooltip mit
  bereit/in Bearbeitung, „?“ wenn die Videos nicht lesbar sind.
- Videos: Der Dialog „Video laden“ listet alle Videos des Spiels (auch solche ohne Zuordnung,
  die zum Spieltag passen) mit Titel, Mannschaft, Hochgeladen, Dauer und Größe; ein Klick auf
  die Überschrift sortiert. `SPIELWERK_TEST_VIDEOS=<spiel>` öffnet den Dialog für Prüfungen.
  - *Anmeldung* wie beim TeamWERK-Video-Encoder: Server, E-Mail, Passwort. Server und E-Mail
    werden gemerkt (`~/Library/Application Support/TeamWERK-VideoAnalyse/settings.json`), Passwort und Token
    nie in einer Datei; die Sitzung hält der Hilfsprozess `hb teamwerk serve` im Speicher. Nur
    `https` (http nur für diesen Rechner). „Ohne Anmeldung weiter“ zeigt nur lokale Spiele.
  - *Umzug von SpielWERK:* Beim ersten Start nach dem Update auf den neuen Namen übernimmt die App
    die Einstellungen aus `…/SpielWERK`, benennt `~/SpielWERK` in `~/TeamWERK` um (wenn es das
    noch nicht gibt) und schreibt die Videopfade der Spiele mit `hb relocate` um, ohne dass ein
    Schritt veraltet. Der gemerkte Login zieht im Schlüsselbund mit um.
  - *Angemeldet bleiben* (vorausgewählt): hb legt den Refresh-Token von TeamWERK, nie das
    Passwort, im Schlüsselbund des Systems ab (macOS-Schlüsselbund bzw.
    Windows-Anmeldeinformationsverwaltung, Dienst „TeamWERK-VideoAnalyse“, Konto „Server E-Mail“) und
    schreibt ihn nach jeder Erneuerung fort. Beim nächsten Start meldet sich die App damit ohne
    Dialog an. Der Token gilt 2 Tage ab der letzten Nutzung; danach, nach „Abmelden“ (löscht den
    Eintrag) oder ohne Häkchen fragt der Dialog wieder. macOS fragt nach einem Update der App
    einmal, ob hb den Eintrag weiter lesen darf (ad-hoc-Signatur): „Immer erlauben“. Ohne
    Schlüsselbund (Linux) wird nichts gespeichert. `HB_VAULT=off` schaltet den Schlüsselbund für
    Skripte ab, `SPIELWERK_TEST_LOGIN` benutzt ihn nie.
  - *Laden* eines TeamWERK-Spiels legt `JJJJ-MM-TT-heim-gast` im Spiele-Ordner an: `match.json`
    mit Datum, Halbzeitlänge, Herkunft und Aufstellung (Nummer, Name, Tore, 7m, Strafen aus dem
    Spielbericht) und `events.csv` aus dem Spielverlauf. Ohne Bericht kommt die Aufstellung aus
    dem Kader der eigenen Mannschaft. Danach das Video aus TeamWERK laden (neu encodiert, Nummern
    schlechter lesbar; ein abgebrochener Download beginnt neu) oder eine lokale Datei wählen.
    Erneutes Laden überschreibt keine Korrekturen (`scene_edits.json`, `goal_edits.json`,
    `number_edits.json` …).
    In TeamWERK wird nichts geschrieben.
  - *Neues Spiel* (z. B. Trainingsspiel) nur lokal: Heim, Gast, Datum, Halbzeit, Video,
    optional der Kader einer TeamWERK-Mannschaft.
  - *Analysieren* führt die offenen und veralteten Schritte nacheinander aus (`hb status --run
    DIR` zeigt sie): Schlüsselbilder, Spielfeld vermessen (Vermessungs-Bildschirm im Viewer),
    Kamera, Anzeigetafel setzen (im selben Bildschirm, nur wenn noch nicht gesetzt und ein
    Spielverlauf da ist; gelesen wird sie erst nach dem Ball), Farbgruppen (Bildschirm „Farbgruppen zuordnen“ aus den Schlüsselbildern), Erkennung
    (mit Fortschritt, setzt nach Abbruch fort; ab hier ohne Eingabe), Spieler, Ball, Anzeigetafel, Tore, Angriffsphasen,
    Statistik, Szenen (Szenen lesen die Abwehrformationen der Statistik). Ohne `scoreboard.json`
    (oder mit „keine Anzeigetafel“) bzw. Spielverlauf werden Tafel, Tore und Szenen übersprungen; Angriffsphasen laufen dann ohne
    Pausenerkennung. Es läuft höchstens eine Analyse,
    auch während ein Spiel offen ist (Zeile in der Kopfzeile). „‹ Spiele“ führt zurück zur Liste.
  - *Nach diesem Schritt anhalten*: der laufende Schritt wird fertig gerechnet, dann hält die
    Analyse an; „Fortsetzen“ oder später „Analysieren“ macht beim nächsten Schritt weiter.
    *Abbrechen* beendet den laufenden Schritt sofort.
  - **Erklärung:** Der Mauszeiger auf einem Schritt unter „Schritte“ zeigt, was der Schritt tut
    (`about` in `hb status --json`).
  - **Laufzeit:** Je Schritt zeigt die Liste unter „Schritte“ eine Schätzung („grob“, solange
    auf diesem Rechner noch nicht gemessen) und die Dauer des letzten Laufs; oben steht, was
    insgesamt noch zu rechnen ist. `hb step` misst jeden Lauf und passt den Faktor (Sekunden je
    Videosekunde) in `~/Library/Application Support/TeamWERK-VideoAnalyse/laufzeiten.json` an (gleitender
    Mittelwert). Während eines Schritts rechnet die Analyse die Restzeit aus dem echten Fortschritt
    hoch (Erkennung), sonst aus der Schätzung, und zeigt „gesamt noch …“ sowie die folgenden
    Schritte mit ihrer Dauer.
  - **Stand „veraltet“:** Der Viewer führt Schritte über `hb step --run DIR <schritt>` aus; das
    merkt sich in `steps.json` Größe und Änderungszeit der Eingaben. Ändert sich eine Eingabe
    (z. B. `number_edits.json`, neu vermessene Feldpunkte, ein neu gerechneter Vorgänger), ist der
    Schritt veraltet, ebenso alles, was darauf aufbaut. `scene_edits.json` zählt nicht,
    `goal_edits.json` (verschobene Berichtstore) macht „Tore finden“ veraltet. Schritte
    ohne gemerkten Stand (ältere Runs) gelten als erledigt, solange ihre Ausgabe da ist.
    `hb step --mark` merkt den Stand eines von Hand erledigten Schritts (Vermessung).
  - **Verwerfen:** „Schritte“ in der Zeile eines Spiels zeigt den Stand je Schritt; „Verwerfen …“
    nennt die betroffenen Schritte und Dateien und verschiebt sie nach `verworfen/<Zeit>/` im Run
    (oder löscht sie endgültig). Handarbeit (Feldpunkte, Farbgruppen, Korrekturen) bleibt, außer
    man wählt sie ausdrücklich mit; ein Schritt mit behaltener Handarbeit wird dann „veraltet“ und
    zum Prüfen geöffnet. Auf der Kommandozeile: `hb reset --run DIR <schritt> [--hand]
    [--delete] [--dry-run] [--json]`. `verworfen/` wird nicht automatisch geleert.
  - Befehle dafür: `hb games --dir ORDNER` (Liste als JSON), `hb new --dir ORDNER --home … --guest
    … --date JJJJ-MM-TT [--half-minutes 30] [--video DATEI]`, `hb set-video` (liest bei einem
    Spiel ohne Video dessen Eigenschaften).
  - Namen aus Bericht und Kader stehen nur in den Run-Dateien auf diesem Rechner.
  - Für Prüfskripte: `SPIELWERK_SETTINGS` (andere Einstellungsdatei), `HB_BIN` (Pfad zu `hb`),
    `SPIELWERK_TEST_LOGIN="server|email|passwort"`, `SPIELWERK_TEST_ANALYSE=<spiel>`,
    `SPIELWERK_TEST_OPEN=<spiel>`, `SPIELWERK_TEST_STEPS=<spiel>` (Schritte aufklappen),
    `SPIELWERK_TEST_DISCARD="<spiel>|<schritt>"` (Verwerfen-Dialog).

  **Netto:** Mit `phases.json` zeigt die Zeitleiste ein Besitz-Band (Heim gelb, Gast dunkel,
  Pausen grau) und die Kopfzeile „Netto m:ss von m:ss“. P (oder der Schalter) überspringt beim
  Abspielen die Pausen. Angriffe stehen in der Liste unter dem Chip „Angriffe“, der anfangs aus
  ist.

  **Szenenliste nach Angriffen:** Der Reiter SZENEN zeigt je Angriff eine Zeile mit Spielzeit,
  Team, Dauer, Angriffsart und Ergebnis (Tor, 7m, 2 min, die Fehlerart des Ballverlusts, „Ballverlust“
  ohne Fehlerart, sonst „ohne Tor“). Darunter klappen die Szenen auf, deren Moment im Angriff liegt;
  der Angriff am Abspielkopf ist offen. „Alle Szenen“ zeigt die flache Liste, „Prüfen n“ die offenen
  Prüfszenen. Filter nach Team, Ergebnis und Szenenart; J/K springen je Angriff. Rechtsklick auf eine
  Zeile → „Zur Playlist“.

  **Zeitleiste:** In den Spuren legt Ziehen über freie Fläche eine neue Szene an (das Fenster steht
  über dem Bereich und darf das Video verdecken), Ziehen einer Szene verschiebt sie, Ziehen an
  ihrem Rand ändert Beginn oder Ende, Doppelklick öffnet sie zum Bearbeiten. Zeitzeile und
  Besitz-Band scrubben wie bisher. Bei Ballverlusten wählt das Fenster auch die Fehlerart.

  **Playlists:** Der Reiter PLAYLISTS sammelt Szenen für die Besprechung: L (oder Rechtsklick in der
  Liste) fügt die gewählte Szene bzw. die am Abspielkopf der aktiven Playlist hinzu, die erste
  entsteht dabei von selbst. Playlists lassen sich anlegen, umbenennen und löschen, Einträge
  ordnen, entfernen und mit einer Notiz versehen. „Abspielen“ spielt die Clips der Reihe nach,
  Name, Nummer und Notiz stehen dabei über dem Video. „Als Video exportieren“ ruft
  `hb clips --keys …` auf und schreibt `clips/playlist_<name>.mp4` mit einem Kapitel je Clip.
  Gespeichert wird in `playlists.json` im Run (nach Szenenschlüssel, übersteht `hb scenes`; eine
  verschwundene Szene steht als „Szene fehlt“ da). `--playlists` öffnet den Reiter direkt.

  **Auswertung:** Der Knopf AUSWERTUNG in der Kopfzeile (oder Tab) zeigt statt des Videos:
  - **Kurzbericht:** acht Kennzahlen Heim : Gast (Tore, Angriffseffizienz, Wurfquote, Ballverluste
    ohne Wurf, Gegenstoß-Tore, Torhüter, 7m, Überzahl; der bessere Wert hervorgehoben), bis zu drei
    Auffälligkeiten, Tore je 10 Minuten Spielzeit (über die Halbzeit hinweg) und der Spielverlauf.
  - **Würfe:** das Feld mit einer Kachel je Position (Tore/Würfe und Quote in Ampelfarbe), eine
    Tabelle mit dem Gegner zum Vergleich und die Gegentore des Torhüters nach Ecke.
  - **Spieler:** je Rückennummer Tore, Tore/Würfe, Quote, 7m, Ballverluste, Zeitstrafen, km.
  - **Matrix:** je Angriffsart ein Trichter Angriffe → Abschluss → Tor mit der Quote beider Teams
    und darunter, woran die übrigen Angriffe scheiterten (Fehlwurf, Techn. Fehler, Stürmerfoul, 7m,
    2 min, Ballverlust ohne Fehlerart, ohne Angabe).
  Jede Zahl mit Szenen lässt sich anklicken: die Liste zeigt dann genau diese Szenen, der Viewer
  springt zur ersten und zurück ins Video; der Chip über der Liste hebt die Auswahl auf. Tore, 7m
  und Strafen stammen aus dem Spielbericht, Angriffe, Ballverluste und Zonen aus dem Video. Würfe
  und Quoten gibt es erst, wenn Ballverluste als Fehlwurf markiert sind, sonst „–“ mit Hinweis.
  `--statistik` oder `--bericht kurz|wuerfe|spieler|matrix` öffnen die Auswertung, `--matrix` und
  `--cell heim:positionsangriff:tor` (Angriffe der Zelle in der Liste) wie bisher.

  **Spieler:** Liegen `tracks.csv`, `poses.csv` und `calibration.json` im Run, zeigt das Video
  Ringe an den Füßen (Heim gelb, Gast dunkel, SR, TW) mit Rückennummer. Die Ringe liegen auf
  dem Boden: geglättete Feldposition mit der Kamera des Bildes projiziert, korrigiert um den
  gleitenden Median (±1 s) der Abweichung zum gemessenen Fuß. Sie gleiten deshalb flüssig mit,
  statt mit dem Erkennungskasten zu springen. Beine und Spieler weiter vorn verdecken sie.
  Spotlight (Akzent-Ring, Nummer über dem Kopf) und Laufweg der letzten 4 s gelten der gewählten
  Person: über die Spielerauswahl in der Kopfzeile, `--player` oder per Klick auf die Person im
  Video. Ein zweiter Klick auf sie hebt die Wahl auf, ein Klick daneben startet oder stoppt das
  Video. Ohne Wahl gibt es kein Spotlight. Der Laufweg folgt der Nummer über Wegwechsel
  hinweg und bricht an unplausiblen Sprüngen ab. Eine Person ohne Nummer wird über ihren Weg
  verfolgt, ihr Chip zeigt „?“. Rechtsklick auf einen Feldspieler öffnet die Kadernummern
  seiner Mannschaft: Die gewählte Nummer gilt sofort für seinen Weg, solange dieser dieselbe
  Nummer trug, und landet in `number_edits.json`. Der nächste Lauf von `hb players` übernimmt
  sie fest (danach `hb goals`, `hb phases`, `hb stats`, `hb scenes`). „Korrektur entfernen“
  löscht sie wieder. Mit
  Auswahl zeigt die Liste nur dessen Szenen, daneben stehen Laufstrecke, Sprints und
  Höchstgeschwindigkeit aus `stats/players.csv`. Die Chips oben rechts bzw. Umschalt+1/2/3/4
  schalten Nummern, Spotlight, Laufweg und Feld. **Feld** (anfangs aus) zeigt unten rechts das
  Spielfeld von oben, so gedreht wie im Bild: die Spieler des aktuellen Frames mit Nummer in
  Teamfarbe (Torhüter mit Akzentrand, Schiedsrichter klein, gewählter Spieler mit Ring) und den
  Ball, wo `hb ball-sam3` ihn gefunden hat (`ball_sam3.csv`, Spur der letzten 2 s). Nur wer im
  Bild ist, steht auf dem Feld; der Ball ist nur selten gefunden (Leonberg 0–300 s: 72 Funde).
  Beispiel:

      bin/teamwerk-videoanalyse runs/<run> --video <pfad> --at 182.65 --player heim:8

  **Wurfbild:** Der Reiter „Wurfbild“ zeigt je Team:
  - das Tor mit 3×3 Ecken und der Anzahl Tore je Ecke;
  - das halbe Feld mit einem Punkt je Wurfposition (Absprung des Werfers) in Zonenfarbe; ein
    Klick öffnet die Szene;
  - Tore je Zone und je gegnerischer Abwehrformation.
  Oben filtern „Zeit“ (Spiel, 1. HZ, 2. HZ oder Spielminuten von–bis; die Halbzeitlänge aus
  `match.json`) und „Zone“ (eine oder mehrere; „alle“ hebt den Filter auf); Ecken, Punkte,
  Zonen und Abwehr zählen dann nur diese Würfe.
  Mit Spielerauswahl zeigt er nur dessen Tore. Die Tore eines Teams sind zugleich die
  Gegentore des anderen Torhüters. Eine Ecke gehört zur Tor- oder Fehlwurfszene am Abspielkopf (in der
  Szenenliste wählen, J/K): Klick auf das Feld im Tor oder Ziffer 1–9 setzt sie, 0 löscht sie; über
  dem Tor steht, welche Szene sie bekommt. Die Zahlen im Tor zählen die Ecken aller Szenen. Gespeichert wird sofort in `scene_edits.json` (`corner`), `hb scenes`
  übernimmt sie. `--wurfbild` öffnet den Reiter direkt. Wählt man einen Spieler, zeigt das
  Wurfbild seine Mannschaft.

  **Ballverluste und Fehlwürfe:** Jedes Angriffsende ohne Tor, 7m oder Strafe ist eine Szene
  „Ballverlust“ (Ende des Angriffs −8 s bis +3 s; nur aus der Aufstellung erkannt: zu prüfen).
  Am Abspielkopf setzt W „Fehlwurf“, T „Technischer Fehler“, F „Stürmerfoul“; derselbe
  Buchstabe nimmt es zurück. Bei einem Fehlwurf setzt der Rechtsklick auf den Werfer →
  „Werfer (Fehlwurf)“ seine Nummer und seine Position in diesem Moment als Wurfposition, die
  Ziffern 1–9 die Ecke. Gespeichert wird in `scene_edits.json` (`outcome`, `shooter`, `xy`,
  `corner`); `hb scenes` übernimmt es. Das Wurfbild zählt dann Tore/Würfe je Ecke, Zone und
  Abwehr; Fehlwürfe erscheinen als Ring. Am Leonberg-Ausschnitt (0–300 s): 4 Ballverluste.

  **Prüfen:** B bestätigt und X verwirft die Szene am Abspielkopf, ein zweiter Druck nimmt die
  Entscheidung zurück. N springt zur nächsten offenen Prüfszene, der Chip „Prüfen n“ filtert
  auf sie. Entscheidungen werden sofort in `scene_edits.json` gespeichert (Schlüssel
  `<art>:<berichtszeile>`, z. B. `tor:3`) und in `scenes.json` übernommen. `hb scenes` wendet
  sie bei jedem neuen Lauf wieder an, `hb clips` lässt verworfene Szenen weg.

  **Selbst taggen und nacharbeiten:** S legt am Abspielkopf eine eigene Szene an (Länge je Art,
  z. B. Tor −8 s bis +3 s). I und O setzen Beginn und Ende eines Bereichs, den S dann
  übernimmt; Esc löscht die Marken. Im Fenster wählt man Art (auch „Szene“ ohne
  Statistik-Bedeutung), Team, Nummer und eine Notiz; Enter legt an. Ein Klick in der Liste
  wählt eine Szene. E öffnet sie zum Bearbeiten: Art, Team, Nummer und Notiz sowie Beginn,
  Moment und Ende (±0,5 s oder „= Abspielkopf“). „auto“ setzt ein von Hand geändertes Feld
  zurück, „Alles zurücksetzen“ alle Tags (Entscheidungen bleiben). M verschiebt die gewählte
  Szene mit ihrem Moment an den Abspielkopf. Entf löscht eine eigene Szene; automatische
  Szenen verwirft man mit X. Eigene Szenen heißen `hand:<n>` und stehen in `scene_edits.json`
  unter `added`, Änderungen an automatischen Szenen als Felder ihrer Zeile in `edits`
  (`start_s`, `anchor_s`, `end_s`, `kind`, `side`, `number`, `comment`). `scenes.json`
  behält in `auto` den automatischen Stand einer geänderten Szene. Die Notiz erscheint in
  Liste, Clips und Bericht.

  **Berichtstor verschieben:** Liegt ein Tor aus dem Spielbericht im Video an der falschen
  Stelle (z. B. Tor 1:0 ohne Tor im Bild), spult man zum echten Tor und drückt M. Das Tor
  behält Berichtszeile, Schütze und Spielstand. Der Moment geht nach `goal_edits.json`
  (`{"goals":[{"seq":1,"goal_s":1052.0}]}`), dadurch gelten „Tore finden“ und alles danach
  als veraltet. „Analyse fortsetzen“ sucht dann den Schützen in ±2 s um den neuen Moment
  (Methode `hand`) und rechnet Wurfbild und Statistik neu.

  `--video` braucht man, wenn das Original nicht mehr am Ort aus `run.json` liegt.
  `--keys BXN…` drückt nach dem Laden Tasten (für Prüfskripte zusammen mit `--screenshot`).
  `--screenshot` speichert ein Bildschirmfoto des Fensters und beendet die App.
- **`hb stats`** in `stats/`: `players.csv` (Strecke, Geschwindigkeit, Zeit in Gehen < 2 m/s,
  Traben < 4, Laufen < 5,5, Sprint, Zahl der Sprints ≥ 1 s), `formations.csv` (Abwehrphasen mit
  6:0, 5:1, 4:2, 3:3, 3:2:1 oder 1:5. In jedem Moment mit sechs Abwehrspielern bis 10 m vor der
  6-m-Linie bilden die nach Tiefe sortierten Spieler Linien, getrennt wo zwei Nachbarn mehr
  als 1,3 m auseinander stehen. So bleibt eine vorgezogene Linie eine Linie. Die Phase bekommt
  die häufigste Form, wenn sie in mindestens 30 % der Momente gilt, sonst „andere“. Spalten
  `share` (Anteil der Momente), `front_m` (Median des vordersten Abwehrspielers vor der
  6-m-Linie: über etwa 1 m ist die Abwehr vorgezogen) und `tip` (Nummer der Spitze bei 5:1 und
  3:2:1). Abwehrspieler nach Identität gezählt, damit Wegstücke, Zuschauer und
  Schiedsrichter nicht mitzählen. Leonberg 0–300 s: Heim 3 × 6:0 (70–88 %), Gast 3 × 5:1 mit
  #77 vorn und 3 × vorgezogene 6:0 (37–47 %)), `possession.csv`, `passes.csv`, `flights.csv`, `heatmap_<team>.png`,
  `passnet_<team>.png`. Aus `goals.json` (nur plausible Wurfpositionen): `shots.csv` (je Tor
  Schütze, Zone, Position auf das Tor bei x = +20 gespiegelt), `scorers.csv` (je Schütze Tore,
  7m, mittlere Wurfentfernung, Tore je Zone) und `shots_<team>.png` (rot 6–9 m, gelb Rückraum
  ab 9 m, grün Außen ab |y| 5 m, weiß 7m).
- **`hb report`**: zwei eigenständige HTML-Seiten (Bilder eingebettet, ohne Netz) aus
  `goals.json`, `stats/` und dem Spielbericht. Oben eine **Szenenliste**: Tore (Moment des
  Wurfs), verworfene 7m, Zeitstrafen und Auszeiten (über die Spieluhr der Anzeigetafel; Szene
  beginnt 12 s vor dem Pfiff, Ereignisse > 90 s Spielzeit von einer bestätigten Uhrablesung
  entfernt fehlen), filterbar nach Team, Art, Wurfzone und Nummer. Darunter Wurfbilder,
  Torschützen, Laufleistung je Nummer, Aufenthalt, Abwehrformationen, die **Statistik** (wie
  im Viewer, siehe dort) und was davon wie belastbar ist. Nur Rückennummern, keine Namen aus
  dem Bericht.
  - Zu jeder Szene eine **Feldansicht** von oben, 10 Bilder je Sekunde, nur Rückennummern,
    Punkte in den Trikotfarben aus `teams.json` (Oberteil je Rolle, wie die Kamera es sieht).
    Der Tracker meldet je Frame nur einen Teil der Spieler, trägt einen Spieler abwechselnd
    auf zwei Spuren und gibt ihn bei Verlust an eine neue weiter. Deshalb wird jede Spur für
    sich abgetastet (Lücken bis 0,6 s interpoliert), Spuren einer Rolle werden zu Personen
    verbunden (gleichzeitig im Schnitt < 1 m auseinander, < 3 m bei derselben mehrfach
    gelesenen Nummer, oder anschließend binnen 1 s in Sprintweite) und geglättet. Danach
    gelten die Regeln (IHF 4:1, 16:3, 16:8): je Team höchstens 7 Plätze, höchstens einer
    davon im Tor (der Torwart darf gegen einen siebten Feldspieler wechseln), je Zeitstrafe
    oder Disqualifikation der letzten 2 Minuten einer weniger, dazu 2 Schiedsrichter. Ein
    Platz gleitet über Lücken, wechselt die Person nur, wenn seine verschwunden ist, und
    bewegt sich höchstens mit 8 m/s; überzählige Erkennungen fallen weg. Ist seine Person
    länger als 1,5 s weg und kommt jemand neu dazu, den kein Platz erreichen kann (Wechsel),
    geht der Platz vom Feld und ein neuer kommt dort hinzu. Wer erst nach über 1 s der
    Szene erkannt wird, erscheint erst dann.
  - Nummern: Jede Nummer trägt je Mannschaft nur ein Spieler zur selben Zeit; wer sie
    öfter abgelesen hat, behält sie, der andere zeigt seine nächste Nummer oder keine
    (vorher bei Leonberg in 610 von 3.027 Zeitpunkten eine Nummer doppelt, jetzt in keinem).
    Geht ein Platz an jemanden mit anderer Nummer, wird er ein neuer Punkt, statt die
    Nummer zu wechseln. Ohne Nummer: 16 % der Spielerpunkte.
  - Torhüter: Die Kamera zeigt meist nur ein Tor. Ein Torwart, der zuletzt am eigenen Tor
    stand (mehr als 12 m von der Mittellinie), ist aus dem Bild, nicht vom Feld: sein Platz
    bleibt, er wird blass gezeichnet und nie zum Feldspieler. Gegen einen siebten
    Feldspieler getauscht wird nur, wer zuletzt zum Wechselraum lief. Ist ein Torwart in der
    ganzen Szene nicht im Bild, steht er blass dort, wo er in den 60 s davor oder danach
    zuletzt gesehen wurde (Mittel der 15 zeitlich nächsten Erkennungen), und belegt einen der
    sieben Plätze; sieben Feldspieler gibt es dann nicht. Der Schütze laut Bericht hat einen weißen Ring, bei
    plausibler Wurfposition zeigt eine Linie den Wurf zum Tor. Einen Ball zeigt sie nicht.
  - `report.html` spielt die Szenen aus dem lokalen Video ab (Klick springt hinein, „Alle
    nacheinander“ spielt die gefilterten Szenen am Stück). Das Video zeigt Minderjährige:
    die Seite bleibt auf dem Rechner.
  - `report_teilen.html` ist dieselbe Seite ohne Video, zum Weitergeben; die Feldansicht läuft
    dort mit eigener Uhr (Abspielen, Schieberegler).
  - `--ball` zeigt in der Feldansicht auch den Ball und wer ihn hat (`possession.csv`). Der
    Ball ist eine Bahn über die Zeit (Paket `balltrack`): aus allen SAM-Funden je Bild
    (`ball_sam3_all.csv`, ab 0,05) wählt ein Viterbi zweiter Ordnung je 0,1 s einen Fund oder
    „kein Ball“; teuer sind geringe Sicherheit, Sprünge über 140 px, starke Beschleunigung und
    Funde, die sich über Sekunden nicht bewegen (Ersatzbälle). Ohne diese Datei gilt
    `ball_sam3.csv` (Funde ab 0,5). Lücken bis 0,5 s werden überbrückt, Funde ohne Nachbarn
    in Wurftempo von 25 m/s verworfen.
  - Daraus zeichnet `--ball` den Ball nach einem einfachen Modell: SAM sieht den Bodenpunkt
    unter dem Ball. Ein Ball in der Hand (0,3–2,2 m hoch) liegt auf der Linie von dort zur
    Kamera (`calibration.json`); geht dieses Stück an einem Spieler auf 1 m vorbei, hat er
    den Ball. Der Halter behält ihn, solange er dabei ist; ein neuer muss innerhalb von 1 s
    noch zweimal mit dem Ball gesehen werden (der Sehstrahl streift oft Angreifer und
    Abwehrspieler zugleich). Gehaltene Bälle gehen mit dem Spieler; nach 1 s ohne Fund
    endet das Halten. Liegen zwei Halter höchstens 1 s auseinander, fliegt der Ball
    geradlinig mit gleichbleibendem Tempo (von oben gesehen macht ein Wurf keine Kurve);
    davor behält ihn der erste, bis ein Pass mit 12 m/s gerade noch ankommt. Ein Tor fliegt
    mit 16 m/s vom Schützen ins Tor. Sonst zeigt die Feldansicht keinen Ball: lieber weniger
    als falsch.
  - Gemessen an den 345 Ball-Beschriftungen (3 Szenen; „gehalten“: der Ball liegt im Bild an
    der Figur eines Spielers):

    | | großzügig (Halten 2 s, Pass 3 s, 1 Bestätigung) | jetzt |
    |---|---|---|
    | Ball gehalten (157): Halter richtig / falsch / keiner | 63 / 32 / 62 | 41 / 20 / 96 |
    | Ball frei (81): mit falschem Halter | 33 | 17 |
    | kein Ball (107): mit Halter | 13 | 3 |
    | Ball in der Zeit / Halter in der Zeit | 64 % / 46 % | 41 % / 32 % |

    Die Grenze ist SAM: die Ballbahn enthält den beschrifteten Ball nur in 79 von 238
    Bildern. Die Ballgröße im Bild (11–19 px bei 18–25 m) trennt Spieler hintereinander
    nicht.
  - Gemessen an 345 von Hand beschrifteten Bildern aus 3 Leonberg-Szenen (02:55, 06:33, 18:14;
    238 mit Ball, Treffer bis 25 px): Bahn 90 richtig bei 23 Fehlgriffen, bester Fund je Bild
    (`pickBalls`) 69 bei 35. Der echte Ball ist in 169 Bildern unter den Funden. Die Parameter
    sind an denselben Szenen gewählt. Standardmäßig aus: beim Wurf ist der Ball klein und
    unscharf (Sicherheit 0,1–0,2), dort fehlt er oder die Bahn folgt etwas anderem. Ein Ball in
    der Luft liegt in der Draufsicht zu weit hinten (Bodenpunkt unter dem Ball). Der Halter
    kommt noch aus dem Einzelbild-Ball.
  - Nummern, die länger erfasst sind als das Video dauert oder sich über Minuten kaum bewegen
    (< 40 m je Minute), sind mit „?“ markiert; Geschwindigkeiten und Sprints fehlen (Sprünge im
    Tracking ergeben Spitzen über 30 km/h).

### Ballbesitz von Hand festlegen: `hb possession-label`

Wahrheit für die Ballbesitz-Messung (Change `ball-possession`): je volle Sekunde, wo der Ball
ist. Voraussetzung: `hb players` ist gelaufen.

```bash
bin/hb possession-label --run DIR --start 60 --end 180
```

Das Fenster zeigt den Frame der Sekunde mit allen erkannten Personen (Kasten, Nummer bzw.
`W<Weg>`). Jede Eingabe wird sofort in `possession_gt.csv` im Run gespeichert und springt zur
nächsten Sekunde; beim nächsten Start geht es bei der ersten offenen Sekunde weiter.

| Taste | Wirkung |
|---|---|
| Klick auf Spieler | Ballhalter |
| Klick daneben | Ball frei an dieser Stelle (Flug, Boden) |
| p | Pause (Spiel unterbrochen: Auszeit, Warten auf Anwurf, vor/nach dem Spiel) |
| ? | unklar (wird nicht gewertet) |
| Pfeil links/rechts, a/d | 1 s zurück/vor |
| , / . | 1 Frame zurück/vor (nur Ansicht) |
| Leertaste | 2 s abspielen, dann zurück |
| n | nächste offene Sekunde |
| z | Ansicht vergrößern (um den Mauszeiger) an/aus |
| q / Esc | beenden |

`hb possession` misst gegen diese Datei. Der Ballhalter wird dabei über den geklickten
Bildpunkt dem Weg im aktuellen `tracks.csv` zugeordnet (wie beim Beschriften), nicht über die
gespeicherte Spalte `track`: Track-IDs ändern sich mit jedem `hb players`-Lauf. Klicks ohne Weg
zählen als falsch und werden gemeldet (Change `measurement-fixes`; vorher 8 % statt 48 % am
Leonberg-Run, 0–300 s, M2-Lauf vom 07.10.2026).

`hb ball-sam3` (und `hb analyze`) sucht den Ball mit dem SAM-3.1-Helfer `hb-sam3`. Mit
`--detect-url http://127.0.0.1:<port>` (oder `$HB_DETECT_URL`) geht dieselbe Suche an ein
ai-connector auf diesem Rechner (`ai-connector serve`, Modell `sam3.1` der Art `detect`, siehe
dessen `docs/models.md`): die Frames gehen als JPEG-Uploads hin, je 16 als ein Job. Nur
Loopback-Adressen; die Uploads bleiben im Upload-Ordner des ai-connector liegen (0–300 s jeder
5. Frame: etwa 270 MB).

`--detect-url local` nimmt den laufenden ai-connector dieses Rechners (`ai-connector vboard`
oder `local`, ab 0.9) über seine Datei `~/.config/mlxlab/local-ai.json`: Adresse und Token
der Apps. Mit diesem Token darf hb nicht hochladen; die Frames gehen deshalb als `data:`-URLs
im Job mit. SAM 3.1 braucht dort die Runtime aus dessen `docs/examples` in
`~/.config/mlxlab/runtimes.d` und `MLXLAB_ALLOW_LOCAL_RUNTIMES=1`. Der ai-connector hält das
Modell zwischen den Jobs geladen; `--detect-batch` (Frames je Job, Standard 16) ändert an der
Dauer nichts Messbares. Auf einem M-Mac 2–6,5 s je Frame, Ursache der Schwankung offen. `hb ball-sam3 --scenes` prüft nur die Szenen von
`hb report` (Leonberg: 27 Szenen, jeder 3. Frame, 2.970 Frames, etwa 2 Stunden). Neben
`ball_sam3.csv` schreibt es `ball_sam3_all.csv` mit allen Funden ab 0,05 je Frame.

Den **Ballbesitz je Mannschaft** nimmt `hb stats` aus den Angriffsphasen (`phases.json`), sobald
es sie gibt: `hb phases` legt das Ende eines Angriffs auf den Ballverlust (Tor aus `goals.json`
oder Kehrtmachen aller Feldspieler, wie beim Rückzug), höchstens 8 s vor dem bisherigen Ende,
und vermerkt den Grund in `end_source`. Am Leonberg-Run stimmt die Mannschaft so in 81 von 98
beschrifteten Spielsekunden (83 %, vorher 76 %); aus den Ballfunden waren es höchstens 48 %. Die
übrigen Fehler sind kurze Gegenballphasen (Torwart hält, Ball geht sofort zurück) und dichte
Gruppen, in denen der Klick der Beschriftung nicht eindeutig einem Weg zugeordnet ist.

`hb stats` nimmt Ballhalter, Kontakte, Pässe und Ballverluste aus `possession.csv`, wenn
vorhanden (so im Gesamtlauf `hb analyze`), sonst aus `ball.csv`/`flights.json` von `hb ball`.
Ohne Ballflüge gilt jeder Halterwechsel zwischen zwei Wegen als Ballwechsel (Halter unter
0,4 s zählen nicht). Am Leonberg-Run: heim 167 s, gast 122 s, 50 Wechsel, 104 Pässe,
96 Ballverluste – die Ballverluste sind bei 48 % richtigem Ballort nicht belastbar.

### Inferenz und Profile

Alle Netze (YOLOX, OSNet-Re-ID, CRNN) laufen lokal über eine gemeinsame Schicht
(`crates/infer`, ONNX Runtime 1.23.2 statisch eingebaut), die das schnellste verfügbare Backend wählt:

| Backend | wann | Option |
|---|---|---|
| `coreml` | Apple-Silicon-Mac (Neural Engine/GPU über ONNX Runtime) | automatisch |
| `directml` | Windows (GPU über ONNX Runtime) | automatisch |
| `ort-cpu` | sonst, z. B. Intel-Mac (ONNX Runtime auf der CPU) | automatisch |

`--backend auto|coreml|directml|ort-cpu` erzwingt eines (`hb detect`, `hb players`,
`hb goals`). Die Rückennummern-Leser laufen immer auf der CPU (unter CoreML lasen sie
schlechter und langsamer).

Auf CPUs mit SME (Apple M4 und neuer) nimmt ONNX Runtime 1.23 für Faltungen den
KleidiAI-Weg. Dessen Puffer für die Bildränder wird nur einmal angelegt, passend zur ersten
Faltung im Prozess; breitere Schichten lasen danach über sein Ende hinaus, und die
Rückennummern fielen je nach Speicherlage in jedem zweiten Lauf fast ganz aus. `hb` lässt
deshalb vor jedem Modell einmal eine Faltung mit 8192 Kanälen laufen (`kleidiai_warmup`) und
serialisiert auf diesen CPUs alle ONNX-Runtime-Läufe eines Prozesses, weil KleidiAIs
Zwischenspeicher nicht threadsicher sind (`hw.optional.arm.FEAT_SME`; `HB_ORT_SME=0/1`
überschreibt die Erkennung). `hb players` liest die Rückennummern dort deshalb in eigenen
Prozessen (`hb players-reader`, einer je Kern), sonst in Threads; die Ergebnisse sind in beiden
Fällen gleich. Leonberg 60–120 s auf einem M2 Pro: 393 s mit der Sperre für alle CPUs, 60 s so.
CoreML-Sitzungen, die ganz auf CoreML laufen (ohne CPU-Ausweichknoten,
`session.disable_cpu_ep_fallback`), brauchen die Sperre nicht: YOLOX läuft so neben Re-ID
(`hb detect`, 60–90 s mit erzwungener Sperre auf dem M2 Pro: 23 statt 30 s). `HB_ORT_DEBUG=1`
zeigt je Modell Backend und Sperre.

`hb detect` misst in den ersten 20 Frames die Zeit des Detektors (YOLOX-S auf allen Kacheln)
je Frame und wählt ein Profil; die Ausgabedateien sind in allen Profilen gleich:

| Profil | Zeit je Frame | Personen erkennen | Modell |
|---|---|---|---|
| `schnell` | < 6 ms | jeder Frame | YOLOX-M |
| `mittel` | 6–200 ms | jeder Frame | YOLOX-S |
| `langsam` | > 200 ms | jeder 3. Frame, dazwischen weitergeführt (Bildmerkmale) | YOLOX-S |

YOLOX-M braucht etwa dreimal so lange wie YOLOX-S (M2 Pro: 0,25 statt 0,09 s je Frame). Die
Analyse soll höchstens doppelt so lange dauern wie das Video, `hb detect` davon höchstens die
Hälfte; YOLOX-M nur, wo es unter der halben Frame-Dauer bleibt. Bis Version 0.2.3 lag die
Schwelle bei 50 ms je Frame der ganzen Erkennung, und gerade schnelle Macs rechneten dann am
längsten. Ein M2 Pro misst etwa 20 ms.
`--profile` überschreibt die Wahl. Backend, Profil und gemessene Zeit stehen in `run.json`
(`detect`). Ballkandidaten aus Bewegung werden in jedem Profil in jedem Frame gesucht.

Zwei Stufen laufen nebeneinander: Die erste liest die Frames und lässt YOLOX auf den Kacheln
rechnen (CoreML als ML Program auf der GPU), die zweite bestimmt Farben, Feldpositionen,
Ballkandidaten aus Bewegung, Rückenausschnitte und Erscheinungsbild (OSNet, CoreML im Format
NeuralNetwork, meist auf der Neural Engine) und schreibt alles in Frame-Reihenfolge.

`hb step track` startet `hb detect` gleich mit, wenn die Erkennung als Nächstes ansteht und
noch nicht begonnen ist: Die Ausrichtung rechnet auf der CPU, YOLOX vor allem auf der GPU.
Jede Pose geht an die Erkennung, sobald sie feststeht (5 s Video später; die Unschärfe- und
Lückenregeln schauen nicht weiter), gerundet wie in `poses.csv`. Die Dateien sind dieselben
wie nacheinander. Leonberg 0–60 s auf einem M2 Pro: 101,6 s nacheinander, 75 s
nebeneinander. `HB_PIPELINE=0` schaltet das ab.

Neue Dateien von `hb detect`:

| Datei | Inhalt |
|---|---|
| `crops.bin` | Rückenausschnitte (Graustufen) aller Personen ab 50 px Höhe; `hb players` und `hb goals` lesen Nummern daraus statt erneut aus dem Video (fehlt die Datei, z. B. bei älteren Runs, lesen sie aus dem Video) |
| `embeddings.bin` | Erscheinungsbild je Person (OSNet, 512 Werte, float16) für die Wiedererkennung |

**Identität:** Der Tracker ordnet nach Ort und Erscheinungsbild zu. Für die Nummern werden
Wege in Stücke getrennt, wo sie die Person wechseln können: im Auswechselraum (`bench_side`,
an der Mittellinie; unbekannt: beide Seitenlinien), bei Lücken und solange ein Mitspieler
näher als 1 m ist. Spieler kommen und gehen nur über die Wechselzone: Stücke eines Wegs
bleiben über eine Lücke fern der Zone verbunden, eine andere Nummer dort kostet viel (der
Tracker folgte derselben Person); nur an einer Lücke nahe der Zone (3,5 m) ist der Wechsel
offen. Alle Stücke einer
Mannschaft bekommen ihre Nummern gemeinsam: aus den Lesungen (auch schwachen), dem
Erscheinungsbild (verglichen ohne den gemeinsamen Trikot-Anteil der Mannschaft mit den
Spielern, deren Nummer feststeht) und dem Ausschluss – je Mannschaft trägt eine Nummer zu
jedem Zeitpunkt höchstens ein Spieler; wer ohne Lesung auf dem Feld steht, bekommt für sein
ganzes Stück eine Nummer (die eines verbundenen Stücks desselben Wegs zuerst), die fast
durchgehend frei ist – nicht mehr von Punkt zu Punkt die gerade freie. Einstellige Nummern gelten nur, wenn beide Leser sie lesen.

**Test auf Apple Silicon:** Dort wählt `hb detect` CoreML. Zum Vergleich mit der CPU auf
einem kurzen Ausschnitt in zwei Kopien des Run-Verzeichnisses:

```bash
bin/hb detect --run KOPIE_A --start 30 --end 32 --backend coreml
bin/hb detect --run KOPIE_B --start 30 --end 32 --backend ort-cpu
diff <(cut -d, -f1,4-9 KOPIE_A/detections.csv) <(cut -d, -f1,4-9 KOPIE_B/detections.csv)
```

Die Kästen sollten bis auf Rundung übereinstimmen; die Zeit je Frame steht in `run.json`.

### Farblegende Tracking-Video

| Element | Farbe / Form |
|---|---|
| `heim` | gelb |
| `gast` | schwarz |
| `tw_heim` | mint |
| `tw_gast` | orange |
| `schiri` | hellblau |
| gemessene / vorhergesagte Position | Ellipse dick / dünn, Beschriftung `#Nummer` oder `W<Weg>` |
| Ball | magenta Kreis |
| 3D-Flugbahn | rot, mit km/h |

## Ergebnis Nummern-Zuordnung

Change `number-coverage`, Testausschnitt 0–300 s. Gemessen gegen zwei Handbeschriftungen:
den Prüfsatz (118 Spieler-Positionen an 30 Zeitpunkten, an ihm wurden die Gewichte
eingestellt) und einen unabhängigen, blind beschrifteten Satz (53 Positionen an 15 anderen
Zeitpunkten). Beschriftet sind nur Positionen, an denen ein Mensch die Nummer innerhalb ±3 s
lesen kann.

| Messgröße | vorher | nachher (`mittel`) | nachher (`langsam`) |
|---|---|---|---|
| Feldspieler-Positionen mit Nummer | 39,5 % | **90,1 %** | **90,2 %** |
| Prüfsatz richtig / falsch / ohne | 28 % / 14 % / 58 % | **96 %** / 4 % / 0 % | 61 / 1 / 0 von 62 vergleichbaren* |
| unabhängiger Satz richtig / falsch | – | **51 / 2** von 53 | 42 / 1 von 44 vergleichbaren* |
| `hb players` | 3,8 min | 10 min | 10 min |
| Torschützen passend | 1 von 4 | 1 von 4 | – |

Die Handbeschriftungen liegen nur lokal im Run-Verzeichnis, nicht im Repo (`gt_numbers.csv`,
`gt_numbers_holdout.csv`). Für den
Ball: `ball_labels.csv` (0–300 s; `frame,u,v,label`, 1 = Ball, 0 = beschrifteter Nicht-Ball-Kandidat)
und `ball_labels_half.csv` (383 Frames über die ganze Halbzeit, jeder 105. Frame ohne Überschneidung
mit dem ersten Satz; `frame,u,v,state,source`, `state` = `ball` | `none` | `unsure`, `source` =
übernommener SAM-Vorschlag oder Klick).

\* Im Profil `langsam` liegen die Kästen zwischen den Erkennungsframes anders; beschriftete
Positionen auf solchen Frames lassen sich nicht zuordnen.

Was es gebracht hat:

- **Eigener Kader statt beider Kader** beim Lesen: Fehllesungen ≥ 0,9 von 27 auf 7; zusammen
  mit **PP-OCR** als zweitem Leser doppelt so viele brauchbare Lesungen.
- **Wegstücke** (Trennung bei Kontakt mit Mitspielern): Wege wechseln oft mitten im Spiel die
  Person (z. B. war ein Weg nacheinander #26, #8, #29 und #41).
- **Globale Zuordnung mit Ausschluss**: Stücke ohne Lesung bekommen die Nummer über
  Erscheinungsbild und die gerade freien Nummern.

Offen: Torschützen bleiben bei 1 von 4 (`hb goals` bestimmt den Werfer über den nächsten
Angreifer und liest selbst nach); Schiedsrichter und Zuschauer am Rand, die als Feldspieler
gelten, bekommen ebenfalls Nummern; `hb players` braucht durch die zwei Leser 10 statt 4 min.

## Ergebnis Kontinuität der Identität

Change `identity-continuity`, Testausschnitt 0–300 s: Nach der globalen Zuordnung behält jede
Nummer nur die längste mit höchstens 9 m/s erreichbare Kette von Wegstücken; kurze Stücke
(≤ 1 s) außerhalb verlieren die Nummer.

| Messgröße | vorher | nachher |
|---|---|---|
| Identitätssprünge (> 15 m/s) in 300 s | 418 | **89** |
| Prüfsatz richtig / falsch / ohne | 113 / 5 / 0 | **115 / 1 / 2** |
| unabhängiger Satz richtig / falsch / ohne | 51 / 2 / 0 | **51 / 1 / 1** |
| Feldspieler-Positionen mit Nummer | 90,1 % | 85,4 % |

## Ergebnis Beschleunigung und Re-ID

Change `accelerate-tracking-reid`, Testausschnitt 0–300 s, Intel-Mac (Automatik wählt hier
Profil `langsam`). Wegwechsel = Anteil der Paare gemessener Positionen eines Wegs im Abstand
1 s, deren OSNet-Embeddings sich um mehr als 0,35 unterscheiden (`.deps/tools/swapmetric`).
„vorher“ ist mit denselben Erkennungen und Embeddings gemessen wie „nachher (mittel)“; die
Kästen sind mit ORT identisch zu vorher.

| Messgröße | vorher | nachher (`mittel`) | nachher (`langsam`) |
|---|---|---|---|
| Rechenzeit der Kette | ≈ 114 min (detect 94, players 19,8, goals 0,5) | ≈ 76 min (detect ≈ 72, players 3,8) | **≈ 39 min** (detect 33,8, players 3,8) |
| Wegwechsel | 4,8 % | **4,5 %** | 3,6 % (nur Erkennungsframes) |
| Wege / mittlere Dauer | 81 / 74 s | 123 / 48 s | 172 / 32 s |
| Feldspieler-Positionen mit Nummer | 36,0 % | **39,5 %** | 33,8 % |
| Torschützen passend zum Bericht | 0 von 4 | 1 von 4 (#8) | 1 von 4 (#77, 7m) |

Erkenntnisse:

- **Rohe Embeddings unterscheiden Mitspieler kaum:** Das gemeinsame Trikot dominiert, alle
  Abstände innerhalb einer Mannschaft liegen unter 0,10. Die Verknüpfung von Abschnitten
  rechnet deshalb das mittlere Embedding der Mannschaft heraus und vergleicht ganze
  Identitäten; Identitäten mit verschiedenen sicheren Nummern werden nie verknüpft. Mit
  versteckten Lesungen nachgeprüft (je Weg mit bekannter Nummer): neu 4 von 4 übertragenen
  Nummern richtig, mit rohen Embeddings nur 4 von 10. Der niedrigere Anteil mit Nummer im
  Profil `langsam` (33,8 % statt vorher 39,7 % mit der alten Verknüpfung) kommt daher, dass
  falsche Übertragungen wegfallen.
- **Keine harte Embedding-Sperre im Tracker:** Drehung und Verdeckung ändern das Embedding
  stark; mit Sperre 0,45 brachen die Wege ab (37 s statt 48 s im Mittel).
- **Torschützen:** #21, #73 und #77 werden in ihren Torszenen kaum oder gar nicht sicher
  gelesen. Mehr Torschützen brauchen mehr Lesungen, nicht nur bessere Verknüpfung.
- Das Profil `langsam` führt Kästen in 2 von 3 Frames fort; auf diesen Frames sind die
  Embeddings ungenauer, deshalb wird dort nur auf Erkennungsframes gemessen.

## Spike-Ergebnis

Testvideo: SV Leonberg/Eltingen – Team Stuttgart 2 (mC-BOL, 20.09.26), 1. Halbzeit,
Ausschnitt 0–600 s, Run `runs/leonberg-2026-09-20-h1` (nicht im Repo).

### Kennzahlen

| Schritt | Ergebnis |
|---|---|
| `hb keyframes` | 18 Schlüsselbilder, sichtbarer Schwenkbereich 144°, beide Tore; Merkmalspaare Median 0,46 px; 58 s Rechenzeit |
| Kameramodell | f = 1084 px (61° horizontal), k1 = +0,172, k2 = −0,330; Kamera bei (1,15 / −16,25 / 4,59) m |
| Zuordnungen | 24 Feldpunkte in 41 Zuordnungen über 12 Schlüsselbilder, die meisten aus `hb propose` bestätigt; 9 geratene Zuordnungen (Ecken, Auswechsellinie, verdeckte 7m-Marke) gelöscht |
| Restfehler Schätzpunkte | Mittel **0,83 px**, Median 0,40 px; keine auffälligen Zuordnungen (vor dem Löschen der geratenen Punkte: 4,3 px) |
| Kontrollpunkte | 3 unabhängig geklickt: 0,01 m, 0,10 m, 0,32 m; Mittel **0,14 m** |
| `hb track` | 17 736 Frames in 7 min: `ok` 98,3 %, `interpoliert` 1,7 %, `fehlgeschlagen` 0 % |

Erfolgskriterien laut Spec: mittlerer Restfehler (≤ 3 px) **erfüllt**, Kontrollpunkte
(≤ 0,5 m) **erfüllt**. Der Restfehler ist allerdings geschönt, weil unverändert bestätigte
Vorschläge per Konstruktion zum Modell passen; aussagekräftig sind die Kontrollpunkte. Die
gelöschten geratenen Punkte hatten die Kamera kaum verschoben (1 cm), nur die Kennzahl.

### Sichtprüfung (Einzelbilder in `snapshots/`)

- Ruhige Phasen (z. B. 65 s, 450 s): Mittellinie, ferne Seitenlinie, Torraumbögen und
  Torrahmen liegen auf den Hallenlinien; Abweichungen im Bereich weniger Pixel.
- Schnelle Schwenks (328,6–329,3 s, 503 s): Die Kamera dreht bis zu 2,7° pro Frame; die
  Linien bleiben auch in unscharfen Frames am Boden (Status `ok`).
- `interpoliert` (z. B. 72 s, 98,6 s, 190 s, 401 s, 571 s): ausschließlich Bewegungsunschärfe
  in schnellen Schwenks, Lücken bis ca. 1 s; die Linien liegen dort 10–30 px daneben.
- Eine längere Verdeckung (Person vor der Kamera) kommt im Ausschnitt nicht vor; dieses
  Szenario ist nur synthetisch getestet.

### Erkenntnisse

- Verlässliche Feldpunkte sind die **Torpfosten** (unten und oben) sowie 6m-, 7m- und
  4m-Marken nahe am Tor. Ecken, Mittellinienenden und Auswechsellinien sind weit weg, hinter
  dem Geländer oder mehrfach liniert und lassen sich nur raten.
- Der Ablauf „Pfosten klicken → `hb propose` → bestätigen → 3 Kontrollpunkte selbst klicken“
  braucht wenige Minuten je Video. Kamera und Halle wechseln, deshalb wird jedes Video
  einzeln kalibriert; `hb keyframes` schätzt Brennweite und Verzeichnung aus dem Video selbst.

### Empfehlung

Der Ansatz trägt für Phase 2 (Wurfpositionen):

- Bodenpositionen sind auf ca. 0,14 m genau (Kontrollpunkte), weit unter der Genauigkeit,
  mit der sich eine Wurfposition überhaupt anklicken lässt.
- 98 % der Frames sind gemessen; Drift tritt nicht auf, weil die Verankerung gegen die
  Schlüsselbilder alle 15 Frames greift.
- Für Wurfpositionen nur Frames mit Status `ok` verwenden; `interpoliert` liegt in schnellen
  Schwenks 10–30 px daneben.

Offen bzw. vor Phase 2 zu klären:

- Das Restfehler-Kriterium ist mit bestätigten Vorschlägen nicht aussagekräftig; als
  Abnahmekriterium nur die unabhängig geklickten Kontrollpunkte verwenden und geratene
  Punkte (Ecken, Auswechsellinien) gar nicht erst setzen.
- Verdeckung durch eine Person vor der Kamera ist am echten Material noch nicht gesehen
  worden (nur synthetisch getestet); beim nächsten Video gezielt prüfen.
- Rechenzeit für eine Halbzeit (ca. 29 min) hochgerechnet: `keyframes` ca. 3 min, `track`
  ca. 20 min, `overlay` ca. 12 min auf diesem Rechner.

## Spike-Ergebnis Wurfanalyse

Gleiches Testvideo, Ausschnitt 0–600 s, Spielverlauf aus dem Spielbericht (Spiel 213002)
von Hand nach `events.csv` übertragen. Ergebnisse in `runs/leonberg-2026-09-20-h1/`
(`shots.json`, `analysis.mp4`, `shotmap.png`; nicht im Repo, Personenbezug).

### Kennzahlen

| | Ergebnis |
|---|---|
| Tore im Bereich | 8 (bis 6:2; das 7:2 bei Spielzeit 08:16 liegt hinter 600 s) |
| erfasst | 7 |
| übersprungen | 1: 7m zum 2:2, Werfer verdeckt (der erfasste Abwurf lag nicht auf der 7m-Linie) |
| Anker | 7: 4 von der Anzeigetafel abgelesen, 3 vom Nutzer an Toren mit der Berichtszeit gesetzt; dazu die erfassten Tore. Zeitfenster damit 7–15 s |
| 7m-Kontrolle | 3:2 (#11): Abwurf 7,24 m vor der Torlinie, 0,14 m seitlich, also 0,24 m hinter der Linie (Kriterium ≤ 0,5 m erfüllt) |
| unplausible Treffpunkte | 1 von 7 (1:0: 0,45 m neben dem Pfosten; Ball vermutlich vor der Torlinie angeklickt) |
| Frames mit Status `interpoliert` bei Abwurf/Ball | 0 |
| Zeit je Tor | nicht gemessen |

### Sichtprüfung

- Infobox, Abwurfmarkierung, Linie zum Treffpunkt und hervorgehobener Torrahmen erscheinen
  zur richtigen Zeit; die Abwurfmarkierung bleibt bei Schwenks am Boden.
- Der Spielstand wechselt genau im Ballframe (geprüft Frame für Frame beim 4:2).
- Die Wurfkarte zeigt ein schlüssiges Bild: Heim trifft von Außen, vom Kreis und aus dem
  Rückraum, überwiegend halbhoch bis oben; Gast mit einem Tor von Außen.

### Erkenntnisse

1. **Die Kette trägt**: Spielbericht → Videostelle → Abwurfpunkt in Metern → Treffpunkt im Tor
   funktioniert am echten Material; die Darstellung im Video ist sofort prüfbar.
2. **Spielzeiten im Bericht laufen der Anzeigetafel nach** (ca. 3 s, schwankend). Erfasste
   Tore taugen deshalb nur als ungenaue Anker; als exakte Anker führten sie zu verworfenen
   Klicks (behoben: 5 s Toleranz, Klicks werden nie verworfen, Warnung rot im Bild).
3. **Die Anzeigetafel ist der beste Zeitanker**: Ihre Lage im Bild folgt aus der
   Kalibrierung; Spielzeit und Spielstand sind in ruhigen Frames gut lesbar. Ein
   Spielstandwechsel grenzt ein Tor auf 1–2 s ein. Im Ausschnitt stand die Uhr bei einer
   Zeitstrafe fast 90 s still; die Tafel zeigte zwischendurch kurz einen falschen Stand.
4. **Fehlerquellen liegen beim Klicken, nicht bei der Geometrie**: verdeckte Werfer (Klick auf
   einen anderen Spieler oder auf Brusthöhe verschiebt den Abwurf um 1 m und mehr) und der
   Ball vor der Torlinie (Treffpunkt neben dem Pfosten).
5. **Manuelles Erfassen durch Claude aus Standbildern funktioniert nicht zuverlässig**:
   Abwurfmoment, Ball und 7m-Situation waren in Bildserien nicht sicher zu erkennen.

### Empfehlung für Phase 2

- **Zuerst die Anzeigetafel automatisch lesen** (Spielzeit und Spielstand per Texterkennung an
  der aus der Kalibrierung bekannten Stelle). Damit werden Anker und die Tor-Zeitpunkte
  automatisch, und das Werkzeug springt direkt in die richtige Sekunde.
- Danach **Personen- und Ballerkennung** prüfen (eigener Spike): Fußpunkt des Werfers als
  Vorschlag, Ball an der Torlinie als Vorschlag, Nutzer bestätigt wie bei `hb propose`.
- Den Spielbericht-Import aus teamwerk (`bwhv`) übernehmen; das Format von
  `events.csv` ist dafür ausgelegt.

## Implementierungshinweise

- Bündelausgleichung: eigenes Levenberg-Marquardt mit Soft-L1-Verlust (IRLS); Rotationen
  werden multiplikativ aktualisiert.
- Initialisierung von `solve`: Alle Klicks werden über die Panorama-Rotationen als
  Sichtstrahlen in das Schlüsselbild mit den meisten Klicks übertragen und gemeinsam
  ausgewertet (Mehrfachstart über plausible Kamerapositionen). Damit reichen 4 Klicks
  insgesamt, auch wenn kein einzelnes Schlüsselbild 4 Klicks hat oder die Bodenpunkte auf
  einer Linie liegen.
- Zufallszahlen (RANSAC, Auswahl der Merkmalspaare) stammen aus Generatoren mit festem
  Startwert; Ergebnisse sind reproduzierbar.
