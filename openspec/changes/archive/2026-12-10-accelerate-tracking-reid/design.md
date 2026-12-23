# Design

## Context

Stand nach `player-ball-tracking-spike` (siehe dessen `handover.md`): `hb detect` (YOLOX-S über OpenCV-DNN, zwei Kacheln 704×704, 0,6 s/Frame auf dem Intel-Mac) → `hb players` (Tracker in Feldkoordinaten mit Farbmerkmal, Nummern per CRNN, liest das Video erneut, 10–15 min) → `hb goals` (liest das Video ein drittes Mal für die gezielte Schützen-Lesung). Identität hängt am Tracker-Weg; Wege wechseln bei Kreuzungen den Spieler. Neu seit dem Spike: Lückenfüllung bis 3 s, Nummern je Abschnitt (Trennung im Auswechselraum), Obergrenze 6+1 je Mannschaft. Zielhardware: Intel-Mac (vorhanden, testbar) und Apple-Silicon-Mac; Windows ist nicht testbar und bleibt außen vor.

## Goals / Non-Goals

**Goals:**
- Gesamtzeit der Kette auf dem Intel-Mac mindestens halbieren; auf Apple Silicon deutlich schneller ohne Codeänderung.
- Weniger Wegwechsel und mehr Positionen mit Nummer, gemessen vorher/nachher.

**Non-Goals:**
- Kein neues Nummern-Modell (Folge-Change C); CRNN und Ziffernvorlagen bleiben.
- Kein Windows-Backend, keine Cloud.
- Kein eigenes Training von Detektor oder Re-ID-Modell.

## Decisions

### 1. ONNX Runtime als Inferenz-Schicht, OpenCV-DNN als Rückfall

Schnittstelle `infer.Session` (Eingabe-Tensor rein, Ausgabe-Tensoren raus) mit Implementierungen:
- `ort` über `github.com/yalue/onnxruntime_go`: Execution Provider CPU; auf `darwin/arm64` zusätzlich CoreML.
- `ocvdnn`: bisheriger Weg über gocv, Rückfall, wenn die ONNX-Runtime-Bibliothek fehlt.

Wahl beim Start: CoreML, falls verfügbar und ein Probelauf gelingt, sonst ORT-CPU, sonst OpenCV-DNN. `--backend` erzwingt eines. YOLOX, OSNet und CRNN laufen alle über diese Schnittstelle.

*Alternativen:* OpenVINO (schneller auf Intel, aber schwerer Build und auf Apple Silicon nutzlos); nur OpenCV-DNN (kein CoreML). ONNX Runtime ist die einzige Laufzeit, die beide Macs mit denselben Modellen bedient.

*Prüfen in Aufgabe 1:* aktuelle ONNX-Runtime-Binaries für `darwin/amd64` (Microsoft hat Intel-Mac-Builds teils eingestellt; notfalls letzte verfügbare Version oder Build aus Quellen über `make deps`).

### 2. Ein Dekodierdurchlauf: Ausschnitt-Speicher

`hb detect` schreibt neben `detections.csv` eine Datei `crops.bin` (fortlaufende, komprimierte Graustufen-Ausschnitte des Oberkörpers, nur Personen ab 70 px Höhe, max. 64×96 px) mit Index (Frame, Erkennung → Offset). `hb players` und `hb goals` lesen Nummern nur noch daraus. Begrenzung: höchstens N Ausschnitte je Frame (größte zuerst); Größe auf der Konsole. Erwartung: wenige hundert MB je Halbzeit.

*Alternative:* Nummern direkt in `hb detect` lesen – koppelt die Nummernlogik an den teuren Schritt; jede Änderung am Lesen bräuchte dann einen neuen Erkennungslauf.

### 3. Re-ID-Embeddings mit OSNet

OSNet-x0.25 oder -x1.0 (torchreid, MIT), als ONNX, Eingabe 256×128, Ausgabe 512 Werte, L2-normiert. Berechnet in `hb detect` für jede Person auf dem Feld (nach dem Spielfeldfilter) und in `embeddings.bin` gespeichert (float16, Index wie oben). Kosten auf der CPU ca. 2–5 ms je Person (x0.25), im Profil „langsam“ nur für Erkennungs-Frames.

Erste Aufgabe ist ein **Spike**: An 3 Ausschnitten à 30 s aus dem Testvideo wird gemessen, ob Abstände desselben Spielers (benachbarte Frames) klar kleiner sind als zwischen Mitspielern im selben Frame, getrennt für nahe und ferne Seite. Fällt das für die ferne Seite durch, bleibt Re-ID dort nur ein schwaches Zusatzsignal.

### 4. Tracker: Ort + Erscheinungsbild

Kosten der Zuordnung = Ortsabstand (Mahalanobis wie bisher) + w · Kosinusabstand zum gleitenden Mittel der Embeddings des Wegs (Gedächtnis über die letzten ~2 s gemessener Frames). Wiederaufnahme pausierter Wege (bis 12 s) nur, wenn der Kosinusabstand unter einer Schwelle liegt. Die bestehenden Regeln (Mannschaftssperre, Torwart-Gruppen, 6+1-Obergrenze, Lückenfüllung) bleiben.

### 5. Nummern über die Identität

Weiterentwicklung der Abschnittslogik aus dem Spike: Abschnitt = Teil eines Wegs zwischen zwei Besuchen des Auswechselraums. Zusätzlich verknüpft das Embedding Abschnitte über Weg-Grenzen hinweg (gleicher Spieler nach einer Lücke > 12 s oder nach einem Weg-Abbruch): Abschnitte derselben Mannschaft mit kleinem Embedding-Abstand und ohne zeitliche Überlappung werden zu einer Identität zusammengefasst, bevor die Nummern verteilt werden. Verteilung wie bisher: sichere Lesungen (p ≥ 0,9) als Anker, stärkste zuerst, eine Nummer je Mannschaft gleichzeitig nur einmal.

### 6. Profil-Automatik

Messung über die ersten 30 Frames (Erkennung + Embeddings):

| Zeit je Frame | Profil | Personen erkennen | Modell |
|---|---|---|---|
| < 50 ms | schnell | jeder Frame | YOLOX-M |
| 50–200 ms | mittel | jeder Frame | YOLOX-S |
| > 200 ms | langsam | jeder 3. Frame | YOLOX-S |

Im Profil „langsam“ werden die Personenkästen der Zwischenframes aus dem letzten Erkennungsframe fortgeschrieben: Kamerarotation aus `poses.csv` + KLT-Verschiebung im Kasten (der Tracker hat KLT schon). Ballkandidaten (Bewegung) bleiben in jedem Frame. `run.json` erhält `backend` und `profile`; `--profile` überschreibt.

## Risks / Trade-offs

- [OSNet trennt Mitspieler auf der fernen Seite (60–90 px) schlecht] → Spike zuerst; Gewicht w nach Entfernung abstufen; schlimmstenfalls nur nahe Seite nutzen.
- [Keine ONNX-Runtime-Binaries für Intel-Mac] → Build aus Quellen in `make deps` oder Rückfall OpenCV-DNN für YOLOX und nur OSNet über ORT; im schlimmsten Fall alles über OpenCV-DNN (dann nur Ersparnis aus Entscheidung 2 und 6).
- [Profil „langsam“ verschlechtert die Wege] → Messung Wegwechsel je Profil; Schritt pro Profil konfigurierbar.
- [Plattenbedarf von Ausschnitten und Embeddings] → Begrenzung je Frame, float16, Größe im Bericht.
- [CoreML-Ergebnisse weichen ab] → Vergleichstest CPU vs. CoreML auf 50 Frames (Kästen, Embeddings) auf einem Apple-Silicon-Mac; das kann nur der Nutzer ausführen.

## Migration Plan

Neue Dateien im Run-Verzeichnis; bestehende Runs bleiben lesbar. Ohne `crops.bin`/`embeddings.bin` fallen `hb players`/`hb goals` auf das Video bzw. das Farbmerkmal zurück (mit Hinweis), damit alte Runs weiter funktionieren. Für die Messung „vorher“ dient der aktuelle Stand des Testruns.

## Nachtrag Umsetzung

### ONNX Runtime (Aufgabe 1.2)
Microsoft liefert ab 1.24 keine Intel-Mac-Pakete mehr. Verwendet wird **1.23.2 als
`universal2`** (eine Bibliothek für x86_64 und arm64, mit CoreML), Go-Anbindung
**onnxruntime_go v1.25.0** (C-API 1.23.2). `make onnxruntime` lädt nach
`~/.local/onnxruntime/` (SHA-256 geprüft); `hb` lädt die Bibliothek zur Laufzeit.

### Re-ID-Modell und Spike (Aufgabe 1.3)
Modell: `osnet_x0_25_msmt17.onnx` (Export von Kornia, Architektur/Code torchreid MIT),
Eingabe fest 16 × 3 × 256 × 128 (RGB, ImageNet-Normierung), Ausgabe 16 × 512. **Lizenz der
Gewichte:** trainiert auf MSMT17, das nur für Forschung freigegeben ist – für dieses private,
nicht-kommerzielle Projekt vertretbar, vor Veröffentlichung/kommerzieller Nutzung ersetzen.

Spike (3 × 30 s, Kosinusabstand der L2-normierten Embeddings, Identität aus `tracks.csv`
über 0,1 s):

| Seite | gleicher Spieler Median / P90 | Mitspieler P10 / Median | Mitspieler > P90(gleich) |
|---|---|---|---|
| nah | 0,069 / 0,176 | 0,161 / 0,253 | 85 % |
| fern | 0,080 / 0,174 | 0,159 / 0,252 | 84 % |

Entscheidung: Re-ID auf beiden Seiten mit gleichem Gewicht; Schwelle für „gleicher Spieler“
bei Wiederaufnahme ≈ 0,18 (P90), Kosten in der Zuordnung linear im Abstand.

### Ausgangswerte „vorher“ (Aufgabe 1.1, Testausschnitt 0–300 s, Intel-Mac)

| Messgröße | vorher |
|---|---|
| `hb detect` | 94 min (OpenCV-DNN, 0,6 s/Frame unter Last; frei gemessen 616 ms/Frame) |
| `hb players` | 19,8 min (liest Nummern aus dem Video) |
| `hb goals` | 0,5 min |
| Wegwechsel-Maß | 5,5 % der Paare im Abstand 1 s zeigen eine andere Person (3,3 je Weg-Minute) |
| Feldspieler-Positionen mit Nummer | 36,0 % |
| Torschützen passend zum Bericht | 0 von 4 |

**Abweichung von Aufgabe 1.1:** Wegwechsel werden nicht im Video gezählt, sondern automatisch
und wiederholbar gemessen: in den Spike-Abschnitten (30–60, 120–150, 240–270 s) je Weg die
OSNet-Embeddings gemessener Positionen im Abstand 1 s; Kosinusabstand > 0,35 (über dem
Mitspieler-Median 0,25) gilt als Wechsel. Dasselbe Werkzeug misst „nachher“
(`.deps/tools/reidspike`).

### Inferenz-Schicht und Ausschnitte (Aufgaben 2.x, 3.x)
- YOLOX auf ORT-CPU: identische Kästen wie OpenCV-DNN (IoU 1,000 auf 3 Frames), **303 ms
  statt 616 ms je Frame** (frei gemessen).
- `crops.bin`: Rückenausschnitte ab 50 px Kastenhöhe, 18 MB je 30 s (≈ 180 MB je 5 min).
  `hb players` liest daraus 237 von 244 Lesungen identisch wie aus dem Video; die übrigen
  unterscheiden sich nur in der Wahrscheinlichkeit nahe der Schwelle – zwei Dekodierdurchläufe
  von AVFoundation liefern minimal verschiedene Pixel. Für 30 s: 160 s statt 190 s.

### Profil „langsam“ (Aufgabe 5.2)
Auf dem Intel-Mac wählt die Automatik „langsam“ (Personen jeden 3. Frame, dazwischen KLT).
Vergleich mit Erkennung in jedem Frame (30–60 s): Abweichung der Feldposition Median 0,08 m,
Mittel 0,18 m, 90 % unter 0,46 m; 3 % der Personen fehlen in Zwischenframes (der nächste
Erkennungsframe holt sie zurück).

### Abschlussmessung und Nachjustierung (Aufgabe 6.1)
- Fairer Vergleich mit Erkennung in jedem Frame (Profil `mittel`): Wegwechsel vorher 4,8 %,
  Tracker mit Sperre 0,45 4,1 % bei 37 s mittlerer Weglänge, ohne Sperre (Gewicht 6,
  Wiederaufnahme 0,30) 4,5 % bei 48 s, ohne Sperre mit Gewicht 3 / Wiederaufnahme 0,35
  4,7 % bei 56 s, aber nur 30,6 % Positionen mit Nummer. Gewählt: ohne Sperre, Gewicht 6,
  Wiederaufnahme 0,30 (`mot.DefaultConfig`).
- **Abweichung von Entscheidung 5:** Rohe OSNet-Embeddings trennen Mitspieler im gleichen
  Trikot kaum (Mittel je Weg: alle Paare einer Mannschaft unter 0,10; bei Schwelle 0,15 hatten
  nur 32 % der verknüpften Paare dieselbe Nummer, also Zufall). Die Verknüpfung zieht jetzt das
  mittlere Embedding der Mannschaft ab, fasst Identitäten nach ihrem Mittel über alle
  Abschnitte zusammen (nächstes Paar zuerst) und verbindet nie zwei Identitäten mit
  verschiedenen sicheren Nummern. Schwelle 0,25 (`players.IdentityLinkDist`): bei versteckten
  Lesungen 4 von 4 übertragenen Nummern richtig (0,30: 4 von 6; alt: 4 von 10).
- Ergebnisse siehe README „Ergebnis Beschleunigung und Re-ID“.
