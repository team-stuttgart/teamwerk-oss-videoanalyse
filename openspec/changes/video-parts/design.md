# Design

## Context

- `run.json` (`hb_rundir::VideoInfo`) kennt einen Pfad, Bildanzahl und Bildrate. Alle Schritte lesen Bilder über `hb_vision::open_reader` / `new_frame_source` (`hb_video::Reader`, `FrameSource`), etwa 14 Aufrufer. Bildnummern und Zeiten in allen Dateien sind die des einen Videos.
- Kamera: `hb keyframes` verfolgt die Kamera grob über das ganze Video, wählt Schlüsselbilder, baut ein Panorama. `annotate`/`solve` bestimmen aus geklickten Feldpunkten **eine** Kameraposition `C`, Intrinsik und `panorama_to_court`. `poses.csv` hält die Drehung je Bild. Fast alle Nutzer holen die Geometrie über `hb_geometry::load_calibration(run_dir) -> CourtGeometry`. `hb_solve::transfer` überträgt bereits eine Vermessung von einem anderen Spiel mit gleichem Kamerastandort.
- `hb_keyframes` kann sich nach Verlust neu orten (`relocalise`, SIFT gegen die Schlüsselbilder).
- Phasen: `hb_phases::pauses` leitet Pausen aus Sprüngen im Versatz Videozeit − Spieluhr ab; Angriffe werden an Pausen getrennt.
- Viewer: `spielwerk/src/video.rs` startet ffmpeg ab Zeit `t` für einen Pfad und liest RGBA-Bilder aus einer Pipe.
- TeamWERK kennt je Video Titel, Hochladezeit und Dauer, keine Aufnahmezeit. Das Analyse-Archiv hängt an genau einer Video-ID mit sha256.

## Goals / Non-Goals

**Goals:**
- Eine Zeitachse für alle Teile, sodass die Schritte ab `detect` (Spieler, Ball, Tore, Phasen, Szenen, Statistik, Bericht) unverändert auf Gesamtbildnummern rechnen.
- Kamera-Abschnitte nur dort, wo die Kamera wirklich umgestellt wurde.
- Runs mit einem Video bleiben Byte für Byte, wie sie sind.

**Non-Goals:**
- Teile mit unterschiedlicher Auflösung oder Nennbildrate (Abbruch mit Meldung, kein Umrechnen).
- Überlappende Teile oder mehrere Kameras gleichzeitig.
- Server-Seite des Hochladens mehrteiliger Analysen (eigene Änderung `spielwerk-analyse-teile` in teamwerk-oss; SpielWERK-Seite siehe D8).
- Automatisches Erkennen der Reihenfolge aus dem Bildinhalt.

## Decisions

### D1 Teileliste `parts.ffconcat`
Die Teile stehen in einer FFmpeg-concat-Liste `parts.ffconcat` im Run-Ordner: je Teil `file '<pfad>'`, `inpoint 0`, `duration <s>` und ein Kommentar `# frames <n>`. `inpoint 0` lässt ffmpeg die Zeitstempel jeder Datei unverändert übernehmen wie AVFoundation; ohne zieht der concat-Demuxer die Startzeit der Datei ab, und ein Teil, der bei 0,08 s beginnt, erscheint 2 Bilder zu früh. `run.json` bleibt `format_version` 1; `video.path` zeigt auf die Liste, `video.frame_count` ist die Summe. Teil n beginnt bei Bild `Σ frames(<n)` und Zeit `Σ duration(<n)`. `duration` ist die Zeit nach dem letzten Bild (letzte Präsentationszeit + 1 Bild), damit kein Bild doppelt oder doppeldeutig ist. Die Bildanzahl je Teil wird beim Anlegen durch Lesen jedes Teils bestimmt, nicht aus den Paketen geschätzt (AVFoundation liefert ein Bild mehr, als ffprobe Pakete zählt). `hb_rundir::Parts` liest und schreibt die Liste und bildet Bild und Zeit auf (Teil, lokal) ab; `Run::parts()`, `part_boundaries()`, `part_boundary_times()`.
*Warum statt `parts` in `run.json`:* ffmpeg (Viewer, `hb clips`) liest die Liste direkt mit `-f concat -safe 0` und liefert genau die Zeiten der gemeinsamen Zeitachse; ein Run mit einem Video hat keine Liste und bleibt Byte für Byte gleich.

### D2 Lesen über Teile in `hb_video`
`Capture` hat zwei Arten: ein Video oder eine Teileliste (`Multi`). `Multi` öffnet die Teile nacheinander, zählt Bilder und Zeiten ab Teilbeginn weiter und springt mit `seek` in den richtigen Teil. Weil AVFoundation das Ende eines Videos meldet, bevor die letzten Bilder geliefert sind, prüft `grab_frame` je Bild, ob wirklich eines kam. Alle Aufrufer von `open_reader`/`new_frame_source` bekommen damit Teile, ohne geändert zu werden. `Reader::part_boundaries()` nennt die Grenzen.
*Alternative:* Teile vorab mit ffmpeg zu einer Datei zusammenfügen. Verworfen (Nutzerentscheidung): verdoppelt den Platz, und Teile mit umgestellter Kamera würden darin unsichtbar.

### D3 Kamera-Abschnitte
`hb keyframes` verfolgt jeden Teil für sich: Die Grobverfolgung startet am Teilbeginn neu. Vorab prüft es für jeden Teil n > 1, ob er zum laufenden Abschnitt gehört: 5 Probebilder über den Teil verteilt werden mit SIFT gegen bis zu 40 Bilder der vorigen Teile des Abschnitts abgeglichen (nur Drehung, Schwelle 4 px). Finden sich mindestens 3 Probebilder wieder, gehört der Teil zum selben Abschnitt, sonst beginnt ein neuer Abschnitt k.
- Abschnitt 0 ist der Run selbst mit den bisherigen Dateinamen. Abschnitt k > 0 ist ein eigener Run-Ordner `cam<k>/` mit eigener `run.json` (Video: der Teil, bei mehreren Teilen `cam<k>/parts.ffconcat`), eigenen Schlüsselbildern, Panorama, `annotations.json` und `calibration.json`. Die Startwerte der Intrinsik kommen aus Abschnitt 0.
- `segments.json` im Run nennt die Abschnitte (`cam`, `parts`, `first_frame`, `end_frame`, `start_s`, `end_s`); bei nur einem Abschnitt gibt es die Datei nicht.
- `hb track` verfolgt jeden Abschnitt mit dessen Schlüsselbildern und Kalibrierung über seinen Zeitbereich; `poses.csv` bleibt eine Datei auf der Gesamtzeitachse mit Drehungen Feld → Kamera.
- `hb_geometry::load_calibration` lädt die Kalibrierungen aller Abschnitte; `CourtGeometry::calibration_at`, `intr_at`, `c_at` und die `_r`-Abbildungen wählen Kamera und Linse nach dem Abschnitt des Bildes. Alle Aufrufer, die bisher `c()`/`intr()` ohne Bild nutzten, übergeben das Bild.
- `hb status` zeigt nach „Kamera berechnen“ je neuem Abschnitt „Feldpunkte für Teil n“ und „Kamera berechnen (Teil n)“ mit dem Ordner des Abschnitts; die Analyse hält mit „Eingabe nötig: Feldpunkte für Teil n“. Der Vermessungs-Bildschirm schlägt Punkte aus dem vorigen Abschnitt vor (dann aus den übrigen Abschnitten und früheren Spielen) und bietet „Gleiche Kamera wie Teil n−1“: Vorschlag allein aus dem vorigen Abschnitt, bestätigt, Kamera berechnet.
- „Kamera je Bild“ hat die Eingabe „Kamera-Abschnitte“ (`segments.json`, Schlüsselbilder und Kalibrierung jedes `cam<k>/`): Eine neue Vermessung eines Abschnitts macht den Schritt und alles danach veraltet.
- Die Anzeigetafel ist im Bezugsbild eines Abschnitts markiert. Für die übrigen Abschnitte sucht `hb_scoreboard::place` sie entlang der Sichtstrahlen der vier Ecken: Für bis zu 6 Bilder des Abschnitts, in denen die Tafel nahe der Bildmitte liegt, wird die Entfernung (3–80 m, logarithmisch) durchgegangen, die Tafel mit 30 % Rand an jeder Entfernung in das Bild projiziert, entzerrt und mit der entzerrten Tafel des Bezugsbilds verglichen (NCC). Gilt, wenn mindestens 2 Bilder mit NCC ≥ 0,3 auf eine Entfernung (±10 %) kommen; dann liest `Board::quad` dort mit der Hallenposition der Ecken. Sonst „nicht wiedergefunden“ und keine Lesung in dem Abschnitt. *Warum nicht Triangulieren:* Zwischen zwei Kamerastandorten derselben Tribüne sind die Strahlen fast parallel (1,2 m Basis bei 17 m), die Schnittpunkte streuen um Meter.
- Wird ein umgestellter Teil vom Abgleich nicht erkannt (Verschiebung bei fast ebener Rückwand), zeigt `hb solve` den Restfehler je Teil und „Kamera ab Teil n vermutlich umgestellt“. `hb split-camera --part n` (im Vermessungs-Bildschirm „Teil n eigens vermessen“) schreibt n in `camera_splits.json`; `hb keyframes` beginnt dort einen Abschnitt, ohne abzugleichen. `camera_splits.json` ist Eingabe von „Schlüsselbilder“.
*Warum Unter-Runs statt `segments` in `keyframes.json` und einer Spalte `cam` in `poses.csv`:* Vermessung, Vorschlag und Lösen arbeiten unverändert auf einem Run-Ordner; der Vermessungs-Bildschirm öffnet einen Abschnitt wie ein Spiel.
*Alternative:* eine Kalibrierung je Teil immer. Verworfen: Bei stehender Kamera (Normalfall) müsste man ohne Not neu klicken.

### D4 Teilgrenzen in den Schritten
`hb_rundir::Run` liefert die Grenzen (`part_starts()`). Der MOT-Tracker beginnt an jeder Grenze ohne offene Wege; `fill_gaps`, das Überbrücken in `ghosts.rs`, Zusammenführen abwechselnder Wege und die Ballverfolgung schließen nie über eine Grenze. Rückennummern verbinden wie bisher. `hb_phases` fügt an jeder Grenze eine Pause der Länge 0 mit Quelle `teil` ein. Der Sprung des Uhrversatzes, der an einer Grenze liegt, ergibt keine zweite Pause. Angriffe und Szenen werden dadurch an der Grenze getrennt.

### D5 Viewer
`video.rs` startet ffmpeg für eine Teileliste mit `-f concat -safe 0 -ss <Gesamtzeit>`; der concat-Demuxer liefert die Bilder mit der Gesamtzeit und wechselt ohne Halt in den nächsten Teil. Die Zeitleiste zeichnet die Grenzen als feine Linie mit „Teil n“. Pausen der Länge 0 (Teilgrenzen) werden beim Überspringen von Pausen nicht angesprungen. `--video` gilt nur für einteilige Runs. Der Stand „Video fehlt“ nennt den ersten fehlenden Teil; „Video wählen“ setzt genau diesen Teil (`hb set-video --part n`, Prüfung der Bildanzahl).

### D6 Zusammenschnitt
`hb clips` liest eine Teileliste über denselben concat-Demuxer (`ffmpeg_input`): Ein Ausschnitt über eine Grenze kommt ohne Lücke aus beiden Teilen, ohne eigene Aufteilung.

### D7 Spieleliste
Laden aus TeamWERK: Die Videoliste bekommt Mehrfachauswahl und eine Reihenfolge mit ↑/↓. Vorschlag: natürliche Sortierung nach Titel („2. HZ“ nach „1. HZ“, „Teil 10“ nach „Teil 9“), bei gleichem Titel nach Hochladezeit. Die Downloads laufen nacheinander mit Gesamtfortschritt. Lokal: Der Dateidialog erlaubt Mehrfachauswahl (osascript `with multiple selections allowed`, Windows entsprechend), Vorschlag nach Dateiname natürlich sortiert. Die Prüfung aus „Teile prüfen“ läuft beim Anlegen über `hb` (ffprobe-Werte je Teil).

### D8 Analyse-Archiv
Für einen Run mit `parts` packt `hb_library::analysis` zusätzlich `segments.json` und je Abschnitt `cam<k>/{calibration,keyframes,annotations,scoreboard}.json`; das Manifest nennt `parts: [{video_id, video_frames}]`. Die TeamWERK-Videos der Teile merkt sich `match.json` (`source.teamwerk.video_ids`) beim Laden der Teile aus TeamWERK oder nach dem ersten Hochladen; für lokal angelegte Spiele ordnet „Analyse in TeamWERK“ jedem Teil das eine fertige Video gleicher Länge (±2 s) zu. Hochgeladen wird an das Video von Teil 1. Beim Laden prüft `unpack_analysis` vor dem Schreiben Anzahl und Bilder der Teile (±1 Bild) gegen das Spiel hier. Ein Server ohne Teile-Unterstützung lehnt mit `video_mismatch` ab; der Viewer meldet dann „TeamWERK nimmt Analysen aus mehreren Videos erst ab einer neueren Version an“.

### D9 Abnahme am 19.12.
Das Spiel vom 19.12. wird mit ffmpeg ohne Neukodieren in drei Teile geschnitten (Schnitt an Schlüsselbildern, die Summe der Bildanzahlen ist die Bildanzahl des Originals) und als dreiteiliger Run in einer Kopie neu analysiert. Vergleich mit dem einteiligen Run: Tore und Spielstand gleich, Szenen je Art ±2 an den Grenzen, Anteil Positionen mit Nummer ±1 Prozentpunkt, Feldkoordinaten an Kontrollpunkten wie in der Genauigkeitsprüfung. Für D3 wird ein Teil aus einem Spiel einer anderen Halle angehängt: Er muss einen neuen Abschnitt auslösen, ein Teil desselben Spiels nicht.

**Ergebnis (22.12.2026, 19.12. in drei Teile bei 1500,08 s und 2700,08 s geschnitten):**
- Lesen: Bilder und Zeiten über die Teile gleich dem Original (88 026 Bilder, 103 Stichproben, 0 abweichend); Viewer-Bilder vor, nach der Grenze und in Teil 3 pixelgleich; Zusammenschnitt über eine Grenze 151 von 151 Bildern gleich dem aus dem Original.
- Kamera: 86 471 gegen 86 472 Bilder „ok“, Drehung Median 0,0016°, P99 0,04° Abweichung; an den Grenzen kein Ausfall.
- Tore 54 = 54, Spielstand nach jedem Tor und Endstand 25:29 gleich; Netto-Spielzeit 2921,24 s gegen 2921,16 s.
- Szenen je Art: Angriff +3, Kreuzen +2, Ballverlust +1, übrige 0. Zwei Angriffe sind die gewollte Trennung an den Grenzen; der dritte und die übrigen sind Rauschen der spielweiten Schritte (Teamfarben, Nummern): Auch in Teil 1, fern jeder Grenze, weichen Ballverlust und Kreuzen um je 1 ab, obwohl die Erkennungen Bild für Bild gleich sind.
- Anteil Spielerpositionen mit Nummer 66,5 % gegen 67,4 % (−0,9 Pp). Kein Weg enthält Bilder zweier Teile.
- Kamera-Abschnitte: 4 min aus der Halle vom 05.12. angehängt → neuer Abschnitt `cam1`; nach Vermessung Feldkoordinaten im Median 0,46 m von denen des Originals vom 05.12. (Abschnitt 0: 0,21 m vom Original 19.12.). Teile desselben Spiels bilden keinen neuen Abschnitt. „Gleiche Kamera wie Teil n−1“ übernimmt eine passende Vermessung und lehnt einen Teil mit anderem Kamerastandort ab.

## Risks / Trade-offs

- [Kurze Teile (z. B. 2 min nach Akkuwechsel) zeigen nicht die ganze Halle; der Abgleich mit dem Panorama scheitert, obwohl die Kamera steht] → Probebilder über den ganzen Teil verteilen, nicht nur am Anfang; scheitert es, entscheidet der Nutzer im Vermessungs-Bildschirm „gleiche Kamera wie Teil n−1“.
- [Ein falsch erkannter „selber Abschnitt“ bei leicht verschobenem Stativ ergibt verschobene Feldkoordinaten] → Der Abgleich prüft nur Drehungen mit 4 px Schwelle, eine Verschiebung der Kamera fällt dadurch durch. `hb solve` zeigt zusätzlich den Restfehler je Teil und markiert einen Teil über der Schwelle. Einen Teil von Hand zum eigenen Abschnitt machen geht noch nicht (offene Frage).
- [Ältere SpielWERK-Versionen lesen einen Run mit `parts` falsch (Summe der Bilder, Pfad von Teil 1)] → Runs mit Teilen entstehen nur mit der neuen Version; das Archiv geht nicht zu TeamWERK (D8). Ein Wechsel auf `format_version` 2 wäre die Alternative, wenn alte Versionen parallel laufen.
- [Viele Aufrufer von `CourtGeometry` ohne Bildnummer] → Für einteilige Runs und Abschnitt 0 bleibt das alte Verhalten; die Umstellung je Aufrufer wird mit einem dreiteiligen Test-Run geprüft.
- [ffmpeg-Wechsel am Teilende kostet Zeit] → Der concat-Demuxer wechselt im laufenden Decoder; gemessen: kein Halt an der Grenze, Sprung in Teil 3 in 0,12 s.

## Migration Plan

Keine Migration nötig: Bestehende Runs haben kein `parts` und bleiben einteilig. Rücknahme durch Entfernen der Funktion; Runs mit `parts` wären dann nicht mehr lesbar und müssten neu angelegt werden.

## Open Questions

- Schwellen für den Abgleich (an D9 eingestellt): 5 Probebilder, 3 müssen sich wiederfinden, bis zu 40 Vergleichsbilder je Abschnitt, 4 px. Mit 8 Vergleichsbildern wurde ein Teil desselben Spiels fälschlich abgetrennt.
- Anzeigetafel in Abschnitten k > 0: gelöst über die Suche entlang der Sichtstrahlen (D3). Eine eigene Markierung je Abschnitt (`cam<k>/scoreboard.json`) wäre der Weg, wenn die Suche scheitert; das Archiv nimmt die Datei bereits mit.
- Teil von Hand abtrennen: gelöst mit `hb split-camera` (D3).
