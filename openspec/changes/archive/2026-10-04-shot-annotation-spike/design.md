# Design

## Context

Grundlage ist der umgesetzte Spike `court-calibration-spike` (noch nicht archiviert):
- Paket `handball_analysis` mit CLI `hb`.
- `geometry.py` (`load_calibration`, `pixel_to_court`, `court_to_pixel`) auf Basis von `calibration.json` und `poses.csv`.
- `camera.py` (Projektion, Sichtstrahlen, Schnitt mit Ebenen) und `video.py`. `video.py` liest sequenziell mit Container-Zeitstempeln und springt per `read_at` gezielt zu einem Frame; geschrieben wird über eine ffmpeg-Pipe.
- `overlay.py` (Projektion von 3D-Polylinien, Info-Box) und `annotate.py` (OpenCV-Fenster, Lupe, ASCII-Texte, autosave).

Der Run `runs/leonberg-2026-09-20-h1` ist für 0–600 s kalibriert und verfolgt: 98 % `ok`, 0 % `fehlgeschlagen`.

Befunde am Material:
- Der Spielbericht (`spielbericht-17.pdf`, BWHV/H4A-Format) führt im Spielverlauf je Ereignis Uhrzeit, Spielzeit (`mm:ss`, über beide Halbzeiten fortlaufend), Spielstand und „Name (Nr., Mannschaft)“. In Videozeit 0–600 s liegen ca. 9 Tore bis Spielzeit 08:16, darunter zwei 7m-Tore, auf beide Tore verteilt.
- Die Videozeit läuft der Spielzeit voraus. Bei Videozeit 450 s zeigt die Anzeigetafel 6:32, also 392 s Spielzeit.
- Die Uhrzeiten des Berichts helfen nicht weiter, weil die Aufnahme pausiert wurde und keinen Aufnahmezeitstempel hat.

## Goals / Non-Goals

**Goals:**
- Ein Tor in unter 1 Minute erfassen, mit genau einem Klick je Messgröße.
- Wiederverwendbare Bausteine für Phase 2: Datenformat der Würfe, Zeitfenster-Logik, Torkoordinaten. Das Klick-Werkzeug selbst ist Spike-Qualität.

**Non-Goals:**
- Kein Parser für Spielberichte. Die Ereignisdatei wird einmalig von Hand bzw. mit einem Wegwerf-Skript außerhalb des Pakets erstellt.
- Keine Verfolgung des Werfers über mehrere Frames. Die Markierung sitzt am Abwurfpunkt auf dem Boden, nicht am Spieler.
- Keine Ballflugkurve. Die Linie vom Abwurf zum Treffpunkt ist eine Gerade zur Veranschaulichung.

## Decisions

### 1. Spielverlauf als `events.csv` im Run-Verzeichnis

Spalten: `seq, clock_time, game_time, game_second, kind, side, number, name, team, score_home, score_guest`.
- `kind` ∈ `tor, 7m_tor, 7m_kein_tor, zeitstrafe, verwarnung, disqualifikation, auszeit`.
- `side` ∈ `heim, gast`. Kopfdaten (Heim- und Gastname, Halbzeitdauer) stehen in einer kleinen Zusatzdatei `match.json`.
- Beim Laden wird der Spielstand nachgerechnet; bei Widerspruch bricht das Laden mit Angabe von Ereignis und Spielzeit ab (siehe Spec).

Erstellt wird die Datei einmalig aus `pdftotext -layout` des Berichts, mit einem Skript im Scratch-Verzeichnis, das nicht ins Repo gehört.

Die Spalten und Ereignisarten entsprechen bewusst dem Modell in teamwerk (`internal/bwhv`: `Event{ClockTime, GameSecond, ScoreHome, ScoreGuest, Kind, Side, Number, PlayerName}`). Ein späterer Import kann damit dieselbe Datei erzeugen.

*Alternativen:*
- PDF direkt parsen: Das wäre ein Import und ist ausgeschlossen.
- teamwerk-API anbinden: Das Spiel steht vermutlich nicht in der teamwerk-DB, und die Kopplung gehört in Phase 2.

### 2. Zeitfenster aus Anzeigetafel-Ankern

Ein Anker ist ein Paar aus Videozeit und abgelesener Spielzeit. Die Spieluhr läuft höchstens so schnell wie die Videozeit und steht bei Unterbrechungen. Für eine Spielzeit `g` zwischen den Ankern `a` und `b` gilt:

```
frühestens  = a.video + (g - a.game)      (Uhr lief seit a ohne Halt)
spätestens  = b.video - (b.game - g)      (Uhr lief bis b ohne Halt)
```

- Vor dem ersten bzw. nach dem letzten Anker ist das Fenster einseitig offen. Als Ersatzgrenze dienen der Videoanfang (Videozeit 0 = Anpfiff, Spielzeit 0) bzw. das Bereichsende; die Schätzung gilt dann als unsicher.
- Widerspruch: `b.game - a.game > b.video - a.video`.
- Das Werkzeug springt an den Anfang des Fensters. Ab dort sucht der Nutzer per Frame-Schritt; der Torjubel bzw. der Wechsel auf der Anzeigetafel helfen dabei.
- Jeder erfasste Wurf ist ein zusätzlicher Anker (Ballframe ↔ Spielzeit des Tors). Damit schrumpfen die Fenster der folgenden Tore automatisch.

*Nachtrag Umsetzung:* Die Spielzeiten im Bericht liegen einige Sekunden hinter der Anzeigetafel (beobachtet ca. 3 s, schwankend). Erfasste Tore wirken deshalb als Anker mit 5 s Toleranz statt als exakte Anker, Anker von der Anzeigetafel mit 1 s. Die Zeitfenster der Tore werden um diesen Berichtsversatz zu früheren Videozeiten erweitert. Ein Klick wird nie verworfen: Widerspricht ein erfasstes Tor den Ankern, wird es gespeichert, das Werkzeug warnt (rot im Bild) und nutzt für die Zeitfenster nur die Anker der Anzeigetafel. Auslöser war ein Fehler im Test mit dem Nutzer: Ball-Klicks wurden wegen eines Widerspruchs von 1 s still verworfen.

Anker werden im Werkzeug erfasst. Taste `t`, dann Spielzeit als Ziffern tippen (`632` → 6:32), `Enter`; das gilt für den aktuell angezeigten Frame. Gespeichert wird in `shots.json`.

*Alternative:* Uhrzeiten des Berichts plus Pausenerkennung im Video. Verworfen, weil die Pausen der Aufnahme unbekannt sind und die Anzeigetafel ohnehin sichtbar ist. Eine Texterkennung der Anzeigetafel wäre Phase 2.

### 3. Erfassungswerkzeug `hb shots --run DIR`

- **Fenster:** OpenCV-Fenster wie bei `hb annotate` (gleiche Lupe, ASCII-Texte, Tastentabelle als einzige Quelle für Leiste und README).
- **Textleiste:** aktuelles Tor (Nr., Name, Spielzeit, Stand, Fenster in Videozeit, Status), Fortschritt (offen, erfasst, übersprungen) und der Status des Frames aus `poses.csv`.
- **Navigation:**
  - ±1 Frame mit Pfeiltasten bzw. `a`/`d`, ±10 Frames mit `A`/`D` bzw. `,`/`.`, ±1 s mit `j`/`l`.
  - Nächstes bzw. voriges Tor mit `n`/`p`; dabei springt das Werkzeug an den Fensteranfang.
- **Erfassung:**
  - Taste `w`, dann Klick: Abwurfframe und Fußpunkt.
  - Taste `b`, dann Klick: Ballframe und Ballpunkt.
  - Taste `x`: Tor überspringen, Begründung per Zifferntaste aus einer festen Liste (1 = nicht im Bild, 2 = Werfer verdeckt, 3 = Ball nicht sichtbar, 4 = Kamera schwenkt zu schnell).
  - Jede Änderung wird sofort in `shots.json` gespeichert.
- **Frames lesen:** `read_at` (Sprung) und danach sequenziell vorwärts. Ein LRU-Cache der letzten 120 dekodierten Frames macht Rückwärtsschritte schnell. Rückwärts außerhalb des Caches wird neu gesprungen.

*Alternative:* das Video vorab in den Arbeitsspeicher dekodieren. Verworfen, das sind 2,7 MB je Frame und damit Gigabytes für ein Zeitfenster.

### 4. Wurfposition und Treffpunkt

- **Wurfposition:** `pixel_to_court` am Fußpunkt (z = 0) im Abwurfframe. Bei Status `fehlgeschlagen` gibt es keine Position (siehe Spec). Bei `interpoliert` wird erfasst, aber markiert, weil die Genauigkeit in schnellen Schwenks geringer ist (10–30 px).
- **Treffpunkt:** Den Sichtstrahl des Ballklicks mit den Torebenen x = −20 und x = +20 schneiden. Gewählt wird das Tor, dessen Schnittpunkt vor der Kamera und am nächsten am Torrahmen liegt. Das ist die Rechnung „über die bekannten Torecken“, denn die Ebene und der Rahmen kommen aus Kalibrierung und Feldmodell.
- **Torkoordinaten aus Sicht des Werfers:** Breite `b` von 0 bis 3 m ab dem linken Pfosten, Höhe `h` von 0 bis 2 m.
  - Linkes Tor (x = −20): Der Werfer blickt in −x-Richtung, sein linker Pfosten liegt bei y = +1,5. Also `b = 1,5 − y`.
  - Rechtes Tor (x = +20): Der linke Pfosten liegt bei y = −1,5. Also `b = y + 1,5`.
- **Plausibilität:** Liegt der Treffpunkt mehr als 0,3 m außerhalb des Rahmens, wird er als „unplausibel“ markiert (siehe Spec).
- **Fehlerquelle:** Der Ball ist beim Klick selten exakt in der Torebene. Ein Abstand von 0,5 m vor der Linie verschiebt den Punkt je nach Blickwinkel um wenige Dezimeter. Für Zonen wie „oben links“ reicht das.

### 5. Datenformat `shots.json`

```json
{"format_version": 1,
 "anchors": [{"video_s": 450.0, "frame": 13302, "game": "6:32"}],
 "shots": {"<seq>": {"status": "erfasst|uebersprungen",
   "skip_reason": null,
   "release": {"frame": 0, "time_s": 0.0, "u": 0, "v": 0, "x": 0.0, "y": 0.0, "frame_status": "ok"},
   "ball": {"frame": 0, "time_s": 0.0, "u": 0, "v": 0, "goal": "links|rechts",
            "b": 0.0, "h": 0.0, "plausible": true}}}}
```

Gespeichert werden Pixel und abgeleitete Größen. So lassen sich die Werte nach einer neuen Kalibrierung neu berechnen (Befehl `hb shots --recompute`).

### 6. Analysevideo `hb analysis-video --run DIR [--start --end]`

Der Zeichenpfad baut auf `overlay.py` auf. Je Frame werden folgende Ebenen gezeichnet, von unten nach oben:

1. Hervorgehobener **Torrahmen** des aktuellen Tors, dazu der Treffpunkt als gefüllter Kreis in der Torebene. Projiziert wird mit dem vollen Linsenmodell.
2. **Abwurfmarkierung:** ein Kreis mit 0,5 m Radius auf dem Boden, abgetastet und projiziert, sodass er perspektivisch als Ellipse erscheint. Dazu ein senkrechter Strich und die Rückennummer.
3. **Linie** vom Abwurfpunkt in 1,5 m Höhe zum Treffpunkt, gestrichelt.
4. **Infobox** oben links (Spielstand, Nr., Name, Mannschaft, Spielzeit, Tor/7m) und **Spielstand** dauerhaft oben rechts.
5. **Einblendungen** unten rechts: Feldskizze (Draufsicht, ca. 320×160 px) mit allen bisherigen Abwurfpunkten und Toransicht (ca. 180×120 px) mit allen Treffpunkten. Beide sind halbtransparent hinterlegt, das aktuelle Tor ist größer und umrandet.

Weitere Festlegungen:
- **Farben:** Heim und Gast in zwei deutlich unterscheidbaren Farben (Heim gelb, Gast blau, angelehnt an die Trikots). Die Feldlinien des Prüfvideos werden nicht gezeichnet, damit das Bild ruhig bleibt.
- **Zeitraum** je Tor: von Abwurf − 2 s bis Ball + 3 s (siehe Spec). Bei Status `fehlgeschlagen` erscheint nur die Infobox.
- **Spielstand-Zeitleiste:** Videozeit der Ballframes der erfassten Tore; für nicht erfasste Tore die Fenstermitte.
- **Ausgabe:** `analysis.mp4` im Run-Verzeichnis mit nominaler Bildrate und Originalauflösung, Schreibweg wie bisher (ffmpeg-Pipe).
- **Namen:** Umlaute werden für die OpenCV-Schrift umschrieben (ä → ae).

### 7. Wurfkarte `hb shotmap --run DIR`

Ein PNG (`shotmap.png`), gezeichnet mit OpenCV, ohne neue Abhängigkeit. Je Mannschaft eine Zeile mit Feldhälfte (Draufsicht mit Torraum, 9m-Linie und Abwurfpunkten mit Rückennummer) und Toransicht (3 × 2 m mit 3×3-Raster und Treffpunkten mit Rückennummer). 7m-Tore haben eine eigene Markerform.

### 8. Tests

Es gibt nur synthetische Tests, die Namen sind erfunden:
- Zeitfenster: Werte aus dem Spec-Szenario, Widerspruch, einseitig offene Fenster, erfasste Würfe als zusätzliche Anker.
- Laden von `events.csv` mit Spielstandprüfung.
- Torkoordinaten: synthetische Kamera aus `conftest.py`, Projektion bekannter Torpunkte, Rückrechnung von `b`/`h` für beide Tore, Plausibilitätsgrenze.
- Rendering: Einblendung in einem synthetischen Frame an der erwarteten Stelle; bei `fehlgeschlagen` nur die Infobox; Spielstand-Wechsel im Ballframe.
- Wurfkarte: Datei entsteht, enthält je Mannschaft die erwartete Zahl Marker.
- Das Klick-Werkzeug wird wie `annotate` mit getrennter, getesteter Ablage und einem dünnen Fenster umgesetzt.

## Risks / Trade-offs

- [Anzeigetafel nicht lesbar (Bewegungsunschärfe, nicht im Bild)] → Anker nur in ruhigen Frames setzen; jeder erfasste Wurf wird selbst zum Anker.
- [Großes Zeitfenster vor dem ersten Anker oder bei langen Unterbrechungen] → zusätzliche Anker; Sprung an den Fensteranfang und Frame-Suche mit 1-s-Schritten.
- [Werfer im Abwurfmoment verdeckt oder in der Luft (Sprungwurf)] → Fußpunkt als senkrechte Projektion des Körperschwerpunkts auf den Boden schätzen; die Ungenauigkeit von ca. 0,3–0,5 m ist für eine Wurfkarte unkritisch. Ist der Werfer gar nicht zu sehen: überspringen mit Begründung.
- [Ball beim Überqueren der Torlinie unscharf oder verdeckt] → Klick auf die beste Schätzung; Plausibilitätsprüfung; sonst überspringen.
- [Interpolierte Frames im Abwurf- oder Ballmoment] → erfassen, aber markieren; die Bewertung zählt sie getrennt.
- [Personenbezogene Daten im Video] → nur im Run-Verzeichnis (siehe Spec); keine Weitergabe ohne Rücksprache.
- [Werkzeug-Aufwand im Spike] → Der Fokus liegt auf Erfassung und Darstellung; Komfortfunktionen wie das Sprungziel per Klick auf eine Zeitleiste entfallen.

## Open Questions

- Startwerte für Anzeigedauer und Größe der Einblendungen werden am Video justiert; sie ändern weder Spec noch Ansatz.
