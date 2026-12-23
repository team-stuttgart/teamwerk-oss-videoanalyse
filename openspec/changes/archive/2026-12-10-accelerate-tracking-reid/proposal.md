# Proposal

## Why

Der Spike `player-ball-tracking-spike` zeigt zwei Engpässe. **Rechenzeit:** `hb detect` braucht auf dem Intel-Mac 0,6 s je Frame (94 min für 5 min Video, hochgerechnet 15–20 h je Spiel), und das Video wird für Nummern und Tore mehrfach neu dekodiert. **Zeit bis zum guten Ergebnis:** Wege wechseln beim Kreuzen den Spieler, weil der Tracker Mitspieler nur über die Trikotfarbe unterscheidet; Rückennummern färben dadurch falsche Wege, die Torschützen wurden in 0 von 4 Fällen erkannt, und jede Korrektur kostet einen weiteren langen Lauf. Beides soll zusammen besser werden, lokal auf dem vorhandenen Rechner und schneller auf besserer Hardware (Apple-Silicon-Mac), ohne Cloud.

## What Changes

- **Inferenz-Schicht** mit Wahl des schnellsten lokalen Backends: ONNX Runtime auf der CPU (Intel-Mac) bzw. mit CoreML (Apple Silicon); OpenCV-DNN bleibt Rückfall. Die Schnittstelle bleibt offen für weitere Backends (z. B. Windows/DirectML), die nicht Teil dieser Change sind.
- **Ein Dekodierdurchlauf**: `hb detect` speichert die Ausschnitte großer Personen, die später für Rückennummern und Torschützen gebraucht werden; `hb players` und `hb goals` lesen das Video nicht mehr neu.
- **Re-ID-Embeddings** je erkannter Person (Erscheinungsbild unabhängig von der Trikotfarbe); der Tracker ordnet nach Ort und Embedding zu.
- **Identität statt Einzellesung**: Eine sichere Nummernlesung gilt für die ganze Identität, vorwärts und rückwärts; getrennt wird nur, wenn ein Spieler den Auswechselraum betritt. Je Mannschaft trägt eine Nummer zu jedem Zeitpunkt höchstens ein Spieler.
- **Profil-Automatik**: `hb detect` misst die Geschwindigkeit der Maschine und wählt das Profil; auf langsamer Hardware werden Spieler nur in jedem 2.–3. Frame erkannt und dazwischen über Kamerabewegung und Bildmerkmale weiterverfolgt, Ballkandidaten weiter in jedem Frame. Das gewählte Profil steht im Run.
- **Messung** vorher/nachher am Testausschnitt 0–300 s: Rechenzeit, Wegwechsel, Anteil sicher identifizierter Spieler, Torschützen.

Nicht Teil dieser Change:
- Windows-Port (nicht testbar) – nur die Backend-Schnittstelle bleibt offen.
- Besseres Nummern-Modell (geplante Folge-Change „C“, Auswahl anhand der Messung hier).
- Cloud-Inferenz.

## Capabilities

### New Capabilities
- `analysis-performance`: Lokale Inferenz mit automatischer Backend- und Profilwahl, ein Dekodierdurchlauf mit gespeicherten Ausschnitten, gemessene und protokollierte Rechenzeit.
- `player-identity`: Spieler über Verdeckungen, Lücken und Kreuzungen per Erscheinungsbild wiedererkennen und Rückennummern über die Identität halten, mit Trennung nur beim Wechsel im Auswechselraum.

### Modified Capabilities
<!-- keine: player-tracking, ball-tracking, match-analytics stehen bisher nur in der nicht archivierten Change player-ball-tracking-spike; deren Anforderungen bleiben gültig und werden hier ergänzt, nicht geändert -->

## Impact

- **Code**: neue Pakete für Inferenz-Schicht und Re-ID; Änderungen an `internal/detect`, `internal/mot`, `internal/players`, `internal/goalscmd` (Ausschnitte statt Video), `internal/identity`.
- **Abhängigkeiten**: ONNX Runtime (native Bibliothek je Plattform, über `make deps`), Go-Anbindung `onnxruntime_go`; Re-ID-Modell OSNet als ONNX (Lizenz der Gewichte prüfen). OpenCV-DNN bleibt.
- **Formate**: neue Datei mit Ausschnitten und Embeddings im Run-Verzeichnis; `detections.csv` erhält einen Verweis auf das Embedding; `run.json` erhält Backend und Profil. Bestehende Dateien bleiben lesbar.
- **Rechenzeit/Speicher**: Embeddings kosten ca. 2–5 ms je Person auf der CPU; die gespeicherten Ausschnitte belegen Plattenplatz (Größe in der Umsetzung messen und begrenzen).
- **Personenbezug**: Ausschnitte und Embeddings zeigen bzw. beschreiben Jugendliche; sie bleiben im gitignorierten Run-Verzeichnis.
