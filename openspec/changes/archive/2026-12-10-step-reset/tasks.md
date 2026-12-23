## 1. Schrittgraph und Stand (Go)

- [x] 1.1 `internal/library`: Schritte mit Ausgaben, Abhängigkeiten, Handeingaben, weichen Eingaben; Reihenfolge `stats` vor `scenes`. Prüfen: Test, dass die Reihenfolge topologisch ist und jeder Schritt nur bekannte Vorgänger nennt.
- [x] 1.2 Fingerabdrücke und `steps.json` (lesen, schreiben, atomar); Status „veraltet“ inkl. Weitergabe an Nachfolger; ohne Eintrag wie bisher. Prüfen: Tests mit synthetischem Run (Eingabe geändert → Schritt und Nachfolger veraltet; `scene_edits.json` geändert → nichts veraltet; Run ohne `steps.json` → erledigt); `hb status` auf Leonberg meldet „fertig“.
- [x] 1.3 `hb step --run DIR <schritt>`: führt den Schritt aus und schreibt den Stand nur bei Erfolg. Prüfen: Test mit einem billigen Schritt (`phases` auf synthetischem Run).

## 2. Verwerfen (Go)

- [x] 2.1 `hb reset --run DIR <schritt> [--hand] [--delete] [--dry-run] [--json]`: Nachfolger transitiv, Verschieben nach `verworfen/<Zeitstempel>/`, Handausgaben nur mit `--hand`, `detect_progress.txt` und `run.json`-Block `detect` bei `detect`. Prüfen: Tests (solve verwerfen → annotations bleibt, Kette ab solve weg und Stand „offen: Kamera berechnen“; keyframes ohne `--hand` → annotate veraltet; `--delete` → kein `verworfen/`; `--dry-run` ändert nichts).
- [x] 2.2 `hb games`: Größe von `verworfen/` je Spiel. Prüfen: Test.

## 3. Viewer

- [x] 3.1 Analyse ruft `hb step`; veraltete Schritte werden neu gerechnet. Prüfen: Kopie des Leonberg-Runs, `number_edits.json` ändern nach einem `hb step players` → Liste zeigt veraltet, Analyse rechnet players…scenes neu (`SPIELWERK_TEST_ANALYSE`).
- [x] 3.2 Schrittliste je Spiel (aufklappbar, Stand je Schritt) und Verwerfen-Dialog (betroffene Schritte, Dateien mit Größe, Haken Handeingaben/endgültig löschen); gesperrt bei offenem Spiel oder laufender Analyse. Prüfen: Bildschirmfotos von Liste und Dialog an der Kopie.

## 4. Doku

- [x] 4.1 README: Stand „veraltet“, `steps.json`, `hb step`, `hb reset`, `verworfen/`.

## 5. Anhalten nach einem Schritt (Nachtrag)

- [x] 5.1 Viewer: „Nach diesem Schritt anhalten“ während eines Schritts; danach Stand „Angehalten nach …“ mit „Fortsetzen“; „Analysieren“ setzt später ebenso fort.
