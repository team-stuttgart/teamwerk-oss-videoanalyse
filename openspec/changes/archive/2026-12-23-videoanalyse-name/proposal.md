# Proposal

## Why

SpielWERK und der Video-Encoder gehören zu TeamWERK und sollen das im Namen zeigen. Beide werden eigene Unterprojekte mit eigenem Repo. SpielWERK heißt künftig **TeamWERK-VideoAnalyse** (Repo `teamwerk-oss-videoanalyse`), der Encoder **TeamWERK-VideoEncoder** (Repo `teamwerk-oss-videoencoder`, eigener Change in teamwerk-oss). Dieser Change benennt die App um. Bestehende Installationen ziehen dabei ohne Zutun mit um.

## What Changes

- **Sichtbarer Name:** TeamWERK-VideoAnalyse in Fenstertitel, Kopfzeile, Texten, Hilfe und README.
- **App und Programm:**
  - macOS: `TeamWERK-VideoAnalyse.app` (Bundle-ID `org.teamwerk.videoanalyse`).
  - Programm `teamwerk-videoanalyse`, unter Windows `teamwerk-videoanalyse.exe` im Ordner `TeamWERK-VideoAnalyse\`.
- **Download-Dateien:** `teamwerk-videoanalyse-<version>-<plattform>.zip` statt `spielwerk-…`. **BREAKING** für TeamWERK: Die Whitelist der Downloads muss den neuen Namen kennen, bevor das erste Release so heißt.
- **Einstellungen:** im Ordner `TeamWERK-VideoAnalyse` statt `SpielWERK` (Application Support, %APPDATA%, `~/.config/teamwerk-videoanalyse`).
- **Spieleordner:** Vorgabe `~/TeamWERK/spiele` statt `~/SpielWERK/spiele`.
- **Umzug beim ersten Start:**
  - Einstellungen und Laufzeiten ziehen in den neuen Ordner.
  - `~/SpielWERK` wird zu `~/TeamWERK`, sofern es `~/TeamWERK` noch nicht gibt.
  - Die absoluten Videopfade in `run.json` und `parts.ffconcat` werden umgeschrieben, ohne dass ein Schritt als veraltet gilt.
  - Pfade in den Einstellungen (Ordner, zuletzt geöffnet) werden angepasst.
  - Die gespeicherte TeamWERK-Anmeldung zieht im Schlüsselbund unter den Dienst „TeamWERK-VideoAnalyse“ um.
- **User-Agent:** `hb (TeamWERK-VideoAnalyse)`.
- **Bleibt:**
  - das Werkzeug `hb` und seine Modelle (`…/hb/models`), die internen Crate-Namen und die Umgebungsvariablen `SPIELWERK_*` für Prüfläufe;
  - das Feld `spielwerk_version` im Analyse-Manifest (Vertrag mit TeamWERK);
  - der Repo-Ordner `crates/`.

## Capabilities

### New Capabilities

(keine)

### Modified Capabilities

- `game-library`: Neu ist die Anforderung zum Umzug bestehender Installationen, mit Spieleordner, Einstellungen und Anmeldung.

## Impact

- `spielwerk/` wird zu `videoanalyse/` (Cargo-Paket `teamwerk-videoanalyse`). Betroffen sind auch `Makefile`, `scripts/make-app.sh`, `make-windows.sh`, `release.sh` und das README.
- `crates/library`: neue Funktion zum Umschreiben der Pfade (`relocate`), Ordner der Laufzeiten; `crates/hb`: Befehl `hb relocate`; `crates/teamwerk`: Dienstname im Schlüsselbund, Umzug des Eintrags, User-Agent.
- TeamWERK (teamwerk-oss): Whitelist und Publish-Skript für die neuen Dateinamen, Anzeige der Namen. Eigener Change, muss vor dem ersten Release mit neuem Namen live sein.
- GitHub: `team-stuttgart/spielwerk-oss` wird zu `team-stuttgart/teamwerk-oss-videoanalyse` umbenannt (GitHub leitet alte URLs weiter).
