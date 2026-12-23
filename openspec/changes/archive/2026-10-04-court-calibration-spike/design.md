# Design

## Context

Das Repo enthält noch keinen Code, nur die OpenSpec-Struktur. Motivation und Testmaterial stehen in `proposal.md`, die Anforderungen in `specs/court-calibration/spec.md` und `specs/court-overlay/spec.md`.

Randbedingungen, die den Ansatz bestimmen:
- Stativkamera, nur Drehung (Schwenk/Neigung), kein Zoom: Die Bildgeometrie zwischen beliebigen Frames ist eine reine Rotation um ein festes Zentrum.
- Testvideo: 1280×720, nominal 30 FPS, Smartphone-Weitwinkel. Die Linsenverzeichnung ist unbekannt. *Nachtrag Umsetzung:* Die Bildrate ist nicht konstant; etwa alle 4 s fehlen 2 Frames (im Mittel 29,557 FPS, siehe Entscheidung 10).
- Mehrfach-Linierung auf dem Hallenboden. Feldpunkte werden deshalb manuell zugeordnet, nicht automatisch erkannt.
- Entwicklungsrechner: Mac, nur CPU (*Nachtrag:* tatsächlich Apple Silicon, nicht Intel; für den Code ohne Bedeutung). Python 3.14 ist systemweit installiert, ffmpeg ist vorhanden (ohne `drawtext`-Filter).

## Goals / Non-Goals

**Goals:**
- Ein einziges, konsistentes Kameramodell für den ganzen Ausschnitt: ein Satz Kameraparameter (Brennweite, Verzeichnung, Position) und pro Frame nur eine Drehung.
- Ein Geometriekern, der später unverändert für Wurfpositionen genutzt werden kann (Laden aus JSON/CSV, Umrechnung Pixel <-> Feld).
- Schnelle Iteration: Zuordnungen bleiben erhalten, die Schätzung lässt sich beliebig oft neu starten, Fehler sind im Overlay sichtbar.

**Non-Goals:**
- Kein Echtzeitbetrieb. Ein 10-Minuten-Ausschnitt darf auf der CPU einige Minuten rechnen.
- Keine Glättung der Kamerabewegung über die Messung hinaus. Gespeichert werden die gemessenen bzw. interpolierten Werte.
- Keine Wiederverwendung einer Kalibrierung über mehrere Spiele oder Videos (Hallenprofile kommen in einer späteren Phase).
- Keine grafische Oberfläche über ein einfaches OpenCV-Fenster hinaus.

## Decisions

### 1. Projektaufbau: `uv`, Python 3.12, `src`-Layout, eine CLI

- Paket `handball_analysis` unter `src/`, verwaltet mit `uv` (`pyproject.toml` und Lock-Datei) und gebunden an Python 3.12.
- Abhängigkeiten: `opencv-python` (enthält SIFT), `numpy`, `scipy`; zum Testen `pytest`.
- Eine CLI `hb` (über `argparse`, keine Zusatzbibliothek) mit Unterbefehlen, die den Arbeitsschritten entsprechen:

```
hb keyframes  VIDEO --run DIR [--start S --end S]   -> Schluesselbilder, Panorama
hb annotate   --run DIR                             -> Klick-Werkzeug
hb solve      --run DIR                             -> Kameramodell, Genauigkeitsbericht
hb track      --run DIR                             -> Ausrichtung pro Frame (CSV)
hb overlay    --run DIR [--start S --end S]         -> Pruefvideo
hb snapshot   --run DIR --at T [--at T ...]         -> Overlay-Einzelbilder
hb propose    --run DIR [--per-point N]             -> Feldpunkt-Vorschlaege (Nachtrag, siehe 6)
```

*Nachtrag Umsetzung:* Hinter einem Proxy, der TLS aufbricht, braucht `uv` den Schalter `--system-certs`.

- Alle Ergebnisse liegen in einem **Run-Verzeichnis** (z. B. `runs/leonberg-2026-09-20-h1/`). Der Videopfad wird in `run.json` gespeichert, das Video selbst wird nicht kopiert. `runs/` und Videodateien stehen in `.gitignore`.

*Alternativen:* Jupyter-Notebooks (schlecht wiederholbar und schwer testbar); `typer`/`click` (zusätzliche Abhängigkeit ohne echten Gewinn); systemweites Python 3.14 (OpenCV-/SciPy-Wheels sind dafür nicht verlässlich verfügbar).

### 2. Kameramodell: Lochkamera mit radialer Verzeichnung, festes Zentrum, Drehung pro Frame

```
Feldpunkt X (Meter)  --R_i (Frame i), C-->  Kamerakoordinaten  --K, k1, k2-->  Pixel
                     x_cam = R_i (X - C)
```

- **Fest für das ganze Video:** Brennweite `f` (quadratische Pixel), Hauptpunkt in der Bildmitte, radiale Verzeichnung `k1`, `k2`, Kamerazentrum `C` in Feldkoordinaten.
- **Pro Frame:** Rotation `R_i` von Feld- in Kamerakoordinaten, gespeichert als Quaternion. Für Menschen lesbar werden zusätzlich Schwenk (Drehung um die Feld-z-Achse), Neigung und Rollwinkel abgeleitet und mit ausgegeben.
- Pixel -> Feld: Pixel entzerren, Sichtstrahl `d = R_iᵀ K⁻¹ p` bilden und mit der Ebene z = 0 schneiden. Ist `d_z >= 0` (der Strahl zeigt nicht nach unten), gibt es „keine Position“.

*Alternative:* eine freie Homographie (8 Freiheitsgrade) pro Frame. Verworfen, weil sie Verzerrungen zulässt, die physikalisch unmöglich sind, und dadurch driftet. Zudem bildet sie nur die Bodenebene ab, sodass Torrahmen in 3D nicht prüfbar wären. Bei der reinen Rotation bleiben pro Frame 3 Freiheitsgrade, und der Rollwinkel ist beim Stativ nahezu konstant. Das ist die robusteste mögliche Parametrisierung.

### 3. Rotationsschätzung über Sichtstrahlen mit RANSAC

Alle Bildpaare (Frame zu Frame, Frame zu Schlüsselbild) werden gleich behandelt. Merkmalspunkte werden mit dem aktuellen `f`, `k1`, `k2` in Einheits-Sichtstrahlen umgerechnet, und die relative Drehung wird per RANSAC geschätzt. Die minimale Stichprobe sind 2 Strahlpaare; die Lösung erfolgt mit Kabsch/SVD auf den Inliern. Als Fehlermaß dient der Winkel zwischen den Strahlen mit einer Schwelle von ca. 1–2 Pixeln Bogenlänge.

Damit werden Spieler, Zuschauer und das nahe Geländer **ohne Maske** verworfen. Sie bewegen sich nicht wie der dominante ferne Hintergrund (Wände, Banner, Decke) und fallen deshalb als Ausreißer heraus. Die Inlierzahl und die Inlierquote dienen gleichzeitig als Qualitätsmaß.

*Alternative:* eine von Hand gezeichnete Vordergrundmaske. Verworfen: Das Geländer bewegt sich mit dem Schwenk durchs Bild, und bewegte Personen lassen sich ohne Personenerkennung nicht statisch maskieren. Die Personenerkennung ist aber erst Teil von Phase 2.

### 4. Schlüsselbilder und Panorama (`hb keyframes`)

Der Ablauf hat zwei Durchgänge:
1. **Grobe Spur:** Frames mit 5 FPS lesen, auf 640×360 verkleinern. Zwischen aufeinanderfolgenden Frames werden KLT-Merkmale verfolgt und Drehungen nach Entscheidung 3 geschätzt (mit Startwert für `f` bei ca. 70° horizontalem Bildwinkel). Daraus ergibt sich ein grober Schwenkverlauf. Die Bildschärfe wird als Varianz des Laplace-Operators gemessen.
2. **Auswahl:** Der Schwenkbereich wird in Abschnitte von ca. 8° eingeteilt, und pro Abschnitt wird das schärfste Bild mit hoher Inlierquote gewählt. So entstehen typischerweise 15–30 Schlüsselbilder mit gegenseitiger Überlappung.

Zwischen den Schlüsselbildern mit Überlappung werden SIFT-Merkmale in voller Auflösung abgeglichen (Ratio-Test, RANSAC nach Entscheidung 3). Eine **Bündelausgleichung** (Entscheidung 5, zunächst nur mit diesen Merkmalen) verfeinert `f`, `k1`, `k2` und die Rotationen der Schlüsselbilder.

*Nachtrag Umsetzung:*
- **Abschnitte von 6° statt 8°:** Mit 8° entstanden am Testvideo nur 14 Schlüsselbilder (Ziel 15–30); mit 6° sind es 18.
- **Neuverortung der groben Spur:** Reißt die KLT-Verkettung länger als 2 s ab (schnelle Schwenks, Verdeckung), wird der aktuelle Frame per SIFT gegen die bisherigen Kandidaten neu verortet. Ohne das verrutschten die Schwenkwinkel nach jedem Abriss, und es entstanden doppelte Schlüsselbilder mit Lücken dazwischen (am Testvideo 6 Abrisse, alle neu verortet).
- **Alle Paare statt nur überlappender:** SIFT wird für alle Schlüsselbild-Paare abgeglichen; Paare mit mindestens 40 Inliern bilden einen Graphen. Die Startrotationen kommen aus dessen maximalem Spannbaum (nach Inlierzahl), Paare mit mehr als 2° Widerspruch zum Baum werden verworfen (z. B. wiederholte Bannermuster). Die Überlappung muss so nicht aus der groben Spur vorhergesagt werden.

Das **Panoramabild** dient nur zur Sichtkontrolle. Es wird als Schwenk/Neigungs-Raster (equirektangular) gerendert: Für jedes Pixel des Rasters wird das Schlüsselbild mit dem Strahl am nächsten zur Bildmitte abgetastet. Der Abdeckungsbereich (minimaler und maximaler Schwenk) wird in `keyframes.json` und in der Konsolenausgabe angegeben.

*Alternative:* der `cv2.Stitcher` bzw. die `cv2.detail`-Pipeline von OpenCV. Verworfen, weil sie keine radiale Verzeichnung schätzt und keine Feldpunkte als Zusatzbedingung erlaubt. Außerdem wollen wir genau das Modell aus Entscheidung 2, kein Zwischenformat.

### 5. Eigene Bündelausgleichung mit `scipy.optimize.least_squares`

Eine einzige Zielfunktion mit zwei Residuentypen:
- **(a) Merkmalspaare zwischen Schlüsselbildern:** Der Punkt aus Schlüsselbild a wird über `R_b R_aᵀ` nach Schlüsselbild b projiziert, der Fehler ist der Pixelabstand. Dieser Teil hängt nicht von `C` ab.
- **(b) Zugeordnete Feldpunkte** (ohne Kontrollpunkte): Der Feldpunkt wird über `C`, `R_i`, `K`, `k1`, `k2` projiziert, der Fehler ist der Pixelabstand zum Klick.

Die Parameter sind `f`, `k1`, `k2`, `C` und eine Rotation pro Schlüsselbild (Achse-Winkel). Verwendet werden eine robuste Verlustfunktion (`soft_l1`) und eine dünnbesetzte Jakobimatrix (`jac_sparsity`), damit 30 Schlüsselbilder mit einigen tausend Residuen auf der CPU in Sekunden lösbar sind.

Ablauf in `hb solve`:
- Initialisierung: `solvePnP` auf dem Schlüsselbild mit den meisten Zuordnungen (mindestens 4) liefert `C` und dessen Rotation. Die übrigen Schlüsselbilder werden über die relativen Rotationen aus Schritt 4 mitgedreht.
- Anschließend erfolgt die gemeinsame Optimierung.
- Danach werden die Restfehler je Punkt berechnet und Ausreißer markiert (Restfehler über 3 × Median und über 5 px).
- Zum Schluss wird jeder Kontrollpunkt auf den Boden zurückprojiziert und seine Abweichung in Metern berechnet.

Die Mindestbedingungen aus der Spec (mindestens 8 Punkte, beide Feldhälften) werden vor dem Lösen geprüft.

*Nachtrag Umsetzung:* Unbestätigte Vorschläge (siehe 6) gehen nie in die Schätzung ein. Für `hb propose` darf die Schätzung ohne die Bedingung „beide Hälften“ laufen (mindestens 6 Punkte), weil Vorschläge nur eine brauchbare Kamera brauchen; die Kalibrierung selbst prüft die Bedingung weiterhin.

**Erkenntnis aus dem Testlauf:** Der mittlere Restfehler der Schätzpunkte taugt nur bedingt als Abnahmekriterium. Unverändert bestätigte Vorschläge passen per Konstruktion zum Modell und drücken ihn; geratene Punkte (Ecken, Auswechsellinien) treiben ihn hoch. Aussagekräftig sind die unabhängig geklickten Kontrollpunkte.

### 6. Klick-Werkzeug (`hb annotate`) im OpenCV-Fenster

- Ein Schlüsselbild wird in voller Auflösung angezeigt. Rechts steht eine Textleiste mit dem Feldpunkt-Katalog, dem aktuell gewählten Punkt und den Tastenbelegungen.
- Bedienung:
  - Pfeiltasten wechseln das Schlüsselbild.
  - `n`/`p` wählen den nächsten bzw. vorherigen Katalogpunkt.
  - Linksklick setzt den Punkt, Ziehen verschiebt ihn, `Entf` löscht ihn.
  - `k` schaltet „Kontrollpunkt“ um, `s` speichert.
- Eine **Lupe** (4-fach, nahe dem Mauszeiger) erlaubt pixelgenaues Klicken.
- Wenn bereits ein `solve` vorliegt, werden alle Katalogpunkte **als Vorschlag projiziert** angezeigt. Fehlklicks fallen so sofort auf, und weitere Punkte sind schneller gesetzt.
- Jede Änderung wird automatisch in `annotations.json` gespeichert. Beim Start werden vorhandene Zuordnungen geladen.

*Nachtrag Umsetzung:*
- **Feldskizze** in der Textleiste: Draufsicht des Felds mit der Kamera unten; der gewählte Katalogpunkt ist markiert, die im aktuellen Schlüsselbild gesetzten Punkte ebenfalls. Ohne Skizze waren Namen wie `pfosten_links_nah_unten` in der Praxis nicht zuzuordnen.
- **Katalogpunkt per Klick in die Liste** wählen (zusätzlich zu `n`/`p`); `v` blendet die Vorschläge aus, `Entf`/`Backspace` löschen.
- **Vorschlagsmodus (`hb propose`):** Aus den bestätigten Klicks ohne die auffälligen wird die Kamera geschätzt und jeder Katalogpunkt in bis zu 2 Schlüsselbilder projiziert (eines mit dem Punkt nahe der Bildmitte, eines nahe am Rand). Die Vorschläge stehen mit `proposed: true` in `annotations.json`, erscheinen magenta mit eigener Lupe; `Leertaste` springt zum nächsten, `Enter`/`j` bestätigt, Ziehen korrigiert und bestätigt, `Backspace` verwirft. Kontrollpunkte müssen trotzdem unabhängig (ohne Vorschläge) geklickt werden.
- Bewährter Ablauf am Testvideo: Torpfosten klicken (unten und oben), `hb propose`, bestätigen, 3 Kontrollpunkte selbst klicken. Ecken, Mittellinienenden und Auswechsellinien sind weit weg, verdeckt oder mehrfach liniert und lassen sich nur raten.
- Texte im Fenster sind ASCII, weil die OpenCV-Schriften keine Umlaute kennen.

*Alternativen:* eine Weboberfläche (mehr Aufwand, zusätzlicher Server) oder Matplotlib (träge bei 1280×720, unhandliche Tastenbelegung). OpenCV ist ohnehin eine Abhängigkeit.

### 7. Ausrichtung pro Frame (`hb track`): Verkettung plus Verankerung

```
Frame t-1 --KLT + RANSAC--> Frame t        (schnell, jeder Frame, 640x360)
                |
                +-- alle 15 Frames ODER Inlier < Schwelle:
                    SIFT-Abgleich gegen 1-2 naechste Schluesselbilder
                    (nach aktueller Schwenkschaetzung) -> absolute Rotation,
                    ersetzt die verkettete Schaetzung (kein Drift)
```

Status je Frame:
- `ok`: Die Schätzung erfüllt die Mindestinlierzahl (Startwert 40) und die Mindestinlierquote (Startwert 0,4), und der Frame ist nicht als unscharf markiert. Als unscharf gilt eine Laplace-Varianz unter 50 % des gleitenden Medians (Fenster ±2 s). Ein festes Perzentil über den ganzen Ausschnitt wurde verworfen: Es markiert immer einen festen Anteil der Frames als unscharf, auch wenn alle scharf sind, und versagt, sobald eine lange Verdeckung mehr Frames umfasst als dieser Anteil.
- `interpoliert`: Die Kriterien sind nicht erfüllt, aber innerhalb von höchstens 3 s davor und danach gibt es `ok`-Frames. Die Rotation wird per Slerp zwischen diesen beiden interpoliert.
- `fehlgeschlagen`: Die Lücke ist länger als 3 s. Nach einer Lücke startet die Verkettung neu, und zwar zwingend mit einer Verankerung gegen die Schlüsselbilder.

Die Schwellen sind Konfigurationswerte mit Startwerten und werden am Testmaterial justiert.

*Nachtrag Umsetzung:* Für die Verankerung gilt eine eigene Mindestinlierquote von 0,25 statt 0,4, weil SIFT-Paare gegen ein Schlüsselbild aus einer anderen Spielszene naturgemäß mehr Ausreißer (bewegte Spieler) enthalten als die Verkettung zwischen Nachbarframes.

### 8. Feldmodell und Katalog als Code

`court.py` enthält die Maße nach den IHF-Regeln im Koordinatensystem der Spec:
- **Polylinien für das Overlay:** Torraumlinie (zwei Viertelkreise mit Radius 6 m um die Pfosten plus 3 m Gerade), gestrichelte 9m-Linie, 7m-Linie (1 m lang), 4m-Linie (15 cm), Auswechsellinien (15 cm, 4,5 m von der Mittellinie), Torrahmen 3 × 2 m in 3D.
- **Benannter Katalog klickbarer Punkte**, z. B. `ecke_links_nah`, `pfosten_links_fern_unten`, `pfosten_links_fern_oben`, `torraum_links_torlinie_nah`, `7m_links`, `mitte_seitenlinie_fern`. Punkte auf Torpfostenhöhe (z = 2 m) stabilisieren die Höhe der Kamera.

### 9. Dateiformate im Run-Verzeichnis

| Datei | Inhalt |
|---|---|
| `run.json` | Videopfad, FPS (*Nachtrag:* nominal und im Mittel, Flag variable Bildrate), Auflösung, Zeitbereich |
| `keyframe_matches.npz` | *Nachtrag:* Inlier-Merkmalspaare zwischen Schlüsselbildern; Eingabe der Residuen (a) in `hb solve`, damit der SIFT-Abgleich nicht wiederholt wird |
| `keyframes.json` + `keyframes/*.jpg` | Frame-Nummer, Schärfe, vorläufige Rotation, Abdeckungsbereich |
| `panorama.jpg` | Sichtkontrolle |
| `annotations.json` | Zuordnungen: Feldpunkt-Name, Frame-Nummer, Pixel, Flag „Kontrollpunkt“, *Nachtrag:* Flag „Vorschlag (unbestätigt)“ |
| `calibration.json` | `f`, `k1`, `k2`, Hauptpunkt, `C`, Rotationen der Schlüsselbilder, Restfehler je Punkt, Kontrollpunkt-Abweichungen, Erfüllung der Erfolgskriterien, Formatversion |
| `poses.csv` | `frame, time_s, qw, qx, qy, qz, pan_deg, tilt_deg, roll_deg, status, inliers` |
| `overlay.mp4`, `snapshots/*.jpg` | Prüfausgaben |

Ein Modul `geometry.py` mit `load_calibration(run_dir)` und den Funktionen `pixel_to_court(frame, u, v)` bzw. `court_to_pixel(frame, x, y, z)` bildet die öffentliche Schnittstelle für spätere Phasen.

### 10. Videoein- und -ausgabe

- **Lesen:** über `cv2.VideoCapture`, sequenziell. ~~Der Zeitstempel ergibt sich aus Frame-Nummer / FPS, weil das Material eine konstante Bildrate hat.~~ *Nachtrag Umsetzung:* Der Zeitstempel ist der Präsentationszeitstempel des Containers (`CAP_PROP_POS_MSEC`). Das Testvideo verliert etwa alle 4 s zwei Frames; `Frame / FPS` läge am Ende um ca. 26 s daneben. Variable Bildrate wird per `ffprobe` erkannt (nominale gegen mittlere Rate) und beim Einlesen gewarnt. Zeitbereiche (`--start`, `--end`) beziehen sich ebenfalls auf diese Zeitstempel.
- **Schreiben:** Rohbilder werden per Pipe an `ffmpeg` übergeben (`libx264`, `yuv420p`), weil `cv2.VideoWriter` unter macOS keine zuverlässigen H.264-MP4 erzeugt. *Nachtrag:* Das Prüfvideo hat die nominale Bildrate (30 FPS) und konstante Frame-Abstände; bei Material mit fehlenden Frames ist es deshalb etwas kürzer als das Original (Testvideo: ca. 1,5 %). Zeitstempel im Bild sind die des Originals.
- **Texteinblendungen:** mit `cv2.putText`, nicht mit ffmpeg-`drawtext` (der Filter fehlt im installierten ffmpeg).

### 11. Overlay (`hb overlay`, `hb snapshot`)

Polylinien werden im Abstand von 5 cm abgetastet, mit dem vollständigen Modell (inklusive Verzeichnung) projiziert und als Linienzüge gezeichnet. Punkte hinter der Kamera oder weit außerhalb des Bildes trennen einen Linienzug auf. Die Farbe richtet sich nach dem Status: grün für `ok`, gelb für `interpoliert`; bei `fehlgeschlagen` wird keine Linie gezeichnet (*Nachtrag:* Statustext dann rot; Frames außerhalb von `poses.csv` erhalten den Status „keine Ausrichtung“ ohne Linien). Ein Textfeld zeigt Frame, Zeit und Status. `snapshot` nutzt denselben Zeichenpfad für einzelne Frames.

### 12. Tests

- **Synthetische Geometrie-Tests** mit `pytest`: Eine virtuelle Kamera mit bekannten `f`, `k1`, `k2`, `C` und Rotationen projiziert Katalogpunkte und Merkmale. Geprüft wird, dass die Bündelausgleichung die Parameter wiederfindet, dass RANSAC bei 50 % Ausreißern die richtige Drehung liefert und dass Pixel -> Feld -> Pixel wieder beim Ausgangspunkt ankommt.
- **Keine Tests mit dem echten Video im Testlauf** (Größe, Personenaufnahmen). Die Abnahme am echten Material erfolgt über den Genauigkeitsbericht aus `hb solve` und das Overlay-Video.

## Risks / Trade-offs

- [`f` und `k1` lassen sich bei wenigen, mittig liegenden Punkten schlecht trennen] → Klicks gezielt auch an den Bildrändern setzen. Die Merkmalspaare aus (a) stützen `f` zusätzlich über den ganzen Schwenkbereich. Bei Bedarf wird `k2` festgehalten.
- [Der Stativkopf dreht sich nicht exakt um das optische Zentrum; nahe Objekte zeigen Parallaxe] → RANSAC verwirft sie (Entscheidung 3). Für das Feld in 10–40 m Entfernung ist der Effekt kleiner als ein Pixel.
- [Drift bei langen Verkettungen ohne Verankerung] → Verankerung alle 15 Frames, und nach Lücken immer zuerst eine Verankerung (Entscheidung 7).
- [Lange Verdeckungen, z. B. eine Person vor der Kamera] → Status `fehlgeschlagen` statt einer falschen Schätzung. Die Spec verlangt ausdrücklich, dass sich kein Fehler fortpflanzt.
- [Wenige Merkmale in Bildbereichen mit viel Hallenboden] → Wände und Decke sind im Testmaterial praktisch immer im Bild. Bleibt die Inlierzahl dennoch zu niedrig, greift Interpolation bzw. `fehlgeschlagen`.
- [Eigenheiten von OpenCV-highgui unter macOS, z. B. die Tastencodes der Pfeiltasten] → Tastenbelegung zentral definieren und Alternativtasten (`a`/`d`) anbieten.
- [Auf Intel-CPUs langsam] → Für Verkettung und RANSAC reicht die verkleinerte Auflösung; SIFT in voller Auflösung läuft nur auf Schlüsselbildern und Verankerungen. Erwartet werden wenige Minuten für 10 Minuten Video.

## Open Questions

- *Nachtrag nach dem Testlauf:* Eine Person direkt vor der Kamera kam im Ausschnitt 0–600 s nicht vor; dieses Szenario ist nur synthetisch getestet und beim nächsten Video gezielt zu prüfen.
- *Nachtrag:* Lage der Auswechsellinien ist hallenabhängig (Bankseite); im Code als Annahme `BENCH_SIDE = "fern"`. Für die Kalibrierung sind diese Punkte ohnehin ungeeignet.
- Endgültige Schwellenwerte (Inlierzahl, Schärfe-Anteil und -Fenster, Verankerungsintervall) werden am Testmaterial justiert. Sie ändern weder die Spec noch den Ansatz.
