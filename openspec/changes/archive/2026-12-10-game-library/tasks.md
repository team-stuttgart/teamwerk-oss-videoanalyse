# Tasks

## 1. TeamWERK-Client (Go)

- [x] 1.1 `internal/teamwerk`: Client mit Anmeldung, Refresh, Cookie-Jar nur im Speicher, `https`-Zwang außer Loopback, User-Agent ohne Kontaktdaten. Prüfen: Tests mit `httptest` (Login ok/401/429, Refresh bei 401 einmal, Refresh 401 → Sitzung abgelaufen, http-Server abgelehnt).
- [x] 1.2 Lesende Aufrufe: aktive Saison, Spiele, Spiel, Spielbericht, Kader, Videos eines Spiels, Video-Download mit Fortschritt. Antwortformate nach `teamwerk-oss` (Commit im Code vermerkt). Prüfen: Tests mit Test-Server und erfundenen Daten; Download bricht ab und hinterlässt keine Datei (TeamWERK kennt kein `Range`, Neubeginn).
- [x] 1.3 Import: Bericht → `match.json` (mit `lineup`, `roster`, `source`, `date`) und `events.csv`; ohne Bericht Kader → `lineup`. Prüfen: Test: 26 Spieler/18 Ereignisse aus erfundenem Bericht, `events.LoadMatch` liest ohne Fehler; unbekannte Art meldet Hinweis; vorhandene Korrekturdateien bleiben unberührt.
- [x] 1.4 `events`: `match.json` mit `lineup`, `date`, `source` lesen und schreiben, alte Dateien bleiben lesbar. Prüfen: Test alter und neuer Dateien.

## 2. Hilfsprozess und Stand (Go)

- [x] 2.1 `hb teamwerk serve`: JSON-Zeilen-Protokoll (login, logout, games, import, teams, roster, videos, download, Fortschritt). Prüfen: Test mit Pipes und Test-Server; Passwort taucht in keiner Ausgabe auf.
- [x] 2.2 `hb status --run DIR [--json]`: Stand und nächster Schritt aus den Dateien. Prüfen: Tests mit synthetischen Runs (leer, kalibriert, detect halb, fertig); Leonberg-Run meldet „fertig“.
- [x] 2.3 `hb new --dir ORDNER --home --guest --date --half-minutes --video`: legt Run mit `run.json` und `match.json` an. Prüfen: Test; Name nach `JJJJ-MM-TT-heim-gast`.

## 3. Viewer

- [x] 3.1 Einstellungen (Server, E-Mail, Spiele-Ordner, weitere Ordner, zuletzt geöffnet) laden/speichern, ohne Passwort. Prüfen: Test.
- [x] 3.2 Startseite Spieleliste: lokale Spiele mit Stand, TeamWERK-Spiele nach Anmeldung, Dubletten zusammengeführt; Öffnen, „Spiele“ zurück. Prüfen: Bildschirmfoto mit Leonberg und Test-Server.
- [x] 3.3 Anmeldedialog und Hilfsprozess (`hb` finden, starten, beenden). Prüfen: Bildschirmfoto Fehlermeldung bei falschem Passwort gegen Test-Server.
- [x] 3.4 Laden-Dialog (Halbzeitlänge, Video aus TeamWERK oder Datei, Hinweis zur Qualität) und „Neues Spiel“. Prüfen: Spiel aus Test-Server geladen, Run angelegt.
- [x] 3.5 Analyse: Schritte, Fortschritt, letzte Meldungen, Eingabeschritte öffnen `hb`-Fenster, Abbrechen/Fortsetzen, nur eine gleichzeitig. Prüfen: Kopie des Leonberg-Runs ohne Szenen/Statistik läuft im Viewer bis „fertig“ (`SPIELWERK_TEST_ANALYSE`); Fortsetzen von `detect` ist dessen eigener Mechanismus (`detect_progress.txt`).

## 4. Doku

- [x] 4.1 README: Spieleliste, Anmeldung, Laden, Analyse; Datenschutz (Namen nur im Run, Passwort nie gespeichert).
