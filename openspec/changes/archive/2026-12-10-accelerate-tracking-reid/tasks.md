# Tasks

> Alle Aufgaben erledigt (2026-10-06); Ergebnis im README-Abschnitt „Ergebnis Beschleunigung und Re-ID“.

## 1. Grundlagen und Spike

- [x] 1.1 Ausgangswerte am Testausschnitt 0–300 s festhalten: Rechenzeit je Schritt (detect, players, goals), Wegwechsel in 3 Stichproben à 30 s (im Tracking-Video gezählt), Anteil Feldspieler-Positionen mit Nummer, Torschützen. Prüfen: Werte stehen als „vorher“ in `design.md` (Nachtrag).
- [x] 1.2 ONNX Runtime verfügbar machen: Binaries für `darwin/amd64` und `darwin/arm64` in `make deps` (Download mit Prüfsumme, sonst Build aus Quellen), `make check-deps` prüft sie; Go-Anbindung `onnxruntime_go`. Prüfen: `make deps` auf dem Intel-Mac ohne Fehler, ein Mini-Programm lädt YOLOX-S über ORT.
- [x] 1.3 OSNet als ONNX beschaffen (Lizenz der Gewichte prüfen und in README nennen), `make models` erweitert. Spike: Embeddings für 3 Ausschnitte à 30 s, Abstände gleicher Spieler (benachbarte Frames) vs. Mitspieler (gleicher Frame), getrennt nah/fern. Prüfen: Ergebnis mit Verteilungen in `design.md` (Nachtrag), Entscheidung über Gewicht und Einsatz auf der fernen Seite.

## 2. Inferenz-Schicht

- [x] 2.1 Paket `internal/infer` mit Schnittstelle `Session` und Implementierungen ORT (CPU, CoreML auf arm64) und OpenCV-DNN; Backend-Wahl mit Probelauf und Rückfall, `--backend`. Prüfen: Tests mit einem kleinen ONNX-Modell liefern auf ORT-CPU und OpenCV-DNN dieselben Ausgaben (Toleranz); auf dem Intel-Mac wird ORT-CPU gewählt.
- [x] 2.2 YOLOX und CRNN auf `infer.Session` umstellen. Prüfen: `hb detect --snapshot` liefert auf ORT-CPU dieselben Kästen wie bisher (IoU > 0,95 auf 3 Frames); Zeit je Frame gemessen und in `design.md` notiert.

## 3. Ein Dekodierdurchlauf

- [x] 3.1 `hb detect` speichert Oberkörper-Ausschnitte (`crops.bin` + Index) mit Begrenzung je Frame und Größenangabe. Prüfen: Test mit synthetischem Video schreibt und liest Ausschnitte bitgleich; Größe für 0–300 s notiert.
- [x] 3.2 `hb players` und `hb goals` lesen Nummern aus `crops.bin`; ohne Datei Rückfall aufs Video mit Hinweis. Prüfen: Nummernergebnisse am Testausschnitt gleich wie vorher (gleiche Lesungen), Laufzeit von `hb players` notiert; alter Run ohne `crops.bin` läuft weiter.

## 4. Re-ID und Identität

- [x] 4.1 OSNet-Embeddings in `hb detect` für Personen auf dem Feld, `embeddings.bin` (float16) + Index. Prüfen: Test schreibt/liest Embeddings; Zeitkosten je Person notiert.
- [x] 4.2 Tracker: Zuordnungskosten aus Ort + Embedding, Wiederaufnahme nur bei passendem Embedding (Entscheidung 4). Prüfen: Tests mit synthetischen Wegen, bei denen sich zwei gleichfarbige Spieler kreuzen und nur das Embedding sie unterscheidet; bestehende `mot`-Tests bleiben grün.
- [x] 4.3 Identitäten über Weg-Grenzen per Embedding verknüpfen, Nummern je Identität mit Trennung im Auswechselraum (Entscheidung 5). Prüfen: Tests für die Spec-Szenarien „Eine sichere Lesung genügt“, „Wechsel im Auswechselraum“, „Doppelte Nummer“.

## 5. Profil-Automatik

- [x] 5.1 Messung zu Beginn von `hb detect`, Profilwahl, `--profile`, `backend`/`profile` in `run.json`. Prüfen: Test mit simulierter Zeit je Frame wählt die drei Profile richtig; `run.json` enthält beide Angaben.
- [x] 5.2 Profil „langsam“: Personen nur jeden 3. Frame, Kästen dazwischen per Kamerarotation + KLT fortschreiben, Ballkandidaten jeden Frame. Prüfen: Test mit synthetischem Video, in dem sich Personen bewegen: Positionen der Zwischenframes weichen < 0,3 m von der Erkennung in jedem Frame ab; gleiche Spalten in `detections.csv`.

## 6. Messung und Doku

- [x] 6.1 Kette am Testausschnitt auf dem Intel-Mac neu laufen lassen (Profil automatisch). Prüfen: Gesamtzeit höchstens halb so lang wie in 1.1; Wegwechsel, Anteil mit Nummer und Torschützen vorher/nachher im README-Abschnitt „Ergebnis Beschleunigung und Re-ID“.
- [x] 6.2 README: Backends, Profile, `--backend`/`--profile`, neue Dateien, Hinweis zum Test auf Apple Silicon (Vergleich CPU vs. CoreML auf 50 Frames, vom Nutzer auszuführen). Prüfen: beschriebene Befehle laufen wie dokumentiert.
