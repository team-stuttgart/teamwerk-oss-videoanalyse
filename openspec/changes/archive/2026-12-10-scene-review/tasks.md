# Tasks

## 1. hb

- [x] 1.1 `scenes`: Felder `key`/`review`, `Key(s)`, `LoadEdits`, `ApplyEdits` (meldet Schlüssel ohne Szene); `rundir.SceneEditsJSON`; `Run` wendet Edits an; Tests für Schlüssel, Anwenden und fehlende Szene
- [x] 1.2 `clips.Select` lässt verworfene Szenen weg; Test

## 2. Viewer

- [x] 2.1 `model`: `key`/`review`/`refs` laden, Edits setzen und zurücknehmen, `next_review`, atomar speichern (`scene_edits.json` und `scenes.json` per `Value`); Tests mit Temp-Run
- [x] 2.2 `app`: Tasten B/X/N, Chip „Prüfen n“, Stempel bestätigt/verworfen, blasse verworfene Szenen in Liste und Zeitleiste, Hinweis ohne Szene am Abspielkopf; clippy sauber
- [x] 2.3 README: Tasten und `scene_edits.json`

## 3. Prüfung

- [x] 3.1 Testlauf: Tor 2 im Viewer verwerfen (per `--screenshot` nach Edit-Datei), `hb scenes` neu → `review` = `verworfen` bleibt, `hb clips --kind tor` → 3 Kapitel; danach Entscheidung zurücknehmen
