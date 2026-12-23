# Tasks

## 1. Umbenennen

- [x] 1.1 `git mv spielwerk videoanalyse`, Cargo-Paket und Binary `teamwerk-videoanalyse`, Makefile, .gitignore; `make test-all` grün
- [x] 1.2 Sichtbare Texte: Titel, Kopfzeilen (`TEAMWERK-VIDEOANALYSE`), Hinweise, Hilfe; `git grep SpielWERK` außerhalb von openspec und dem Umzug leer
- [x] 1.3 Skripte: App-Bündel, Bundle-ID, ZIP-Namen, Windows-Ordner, Release-Text; `make app` baut `dist/TeamWERK-VideoAnalyse.app`

## 2. Umzug

- [x] 2.1 `hb_library::relocate` und `hb relocate` (Präfix nur an Pfadgrenzen, `keep_steps_fresh`, idempotent); Test: Run mit Teilen, nach dem Umzug keine Schritte veraltet
- [x] 2.2 Viewer: Einstellungsordner, Laufzeiten, `~/SpielWERK` → `~/TeamWERK`, Pfade in den Einstellungen, `hb relocate`; Tests mit temporärem HOME
- [x] 2.3 Schlüsselbund: Dienst „TeamWERK-VideoAnalyse“, Übernahme des alten Eintrags; User-Agent; Tests mit MemVault

## 3. Prüfen

- [x] 3.1 Ende-zu-Ende auf einer Kopie: temporäres HOME mit alten Einstellungen und einem Spiel, Start, Spiel öffnet mit Video, Status unverändert
- [x] 3.2 README und Hilfetext

## Workflow follow-up

- GitHub-Repo umbenennen in `teamwerk-oss-videoanalyse`, Remote anpassen.
- Release erst nach dem TeamWERK-Change, der die neuen Dateinamen kennt.
