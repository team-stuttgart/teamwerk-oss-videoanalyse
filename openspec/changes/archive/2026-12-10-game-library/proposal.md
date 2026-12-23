# Proposal

## Why

SpielWERK kennt bisher genau einen Run, den jemand von Hand angelegt hat: Spielbericht als
`events.csv` abgetippt, Kalibrierung und Analyse über einzelne `hb`-Befehle im Terminal. Der
Nutzer will mehrere Spiele verwalten: aus TeamWERK laden oder lokal anlegen (Trainingsspiel ohne
Eintrag), analysieren lassen, bearbeiten und später wieder öffnen. Wie beim Video-Encoder von
TeamWERK meldet er sich dafür zuerst an TeamWERK an. TeamWERK hat die Spiele, den ausgewerteten
Spielbericht (Mannschaftslisten mit Nummer und Name, Spielverlauf), Kader und Videos.

## What Changes

- **Anmeldung an TeamWERK im Viewer:** Server und E-Mail werden gemerkt, das Passwort nie. Die
  Sitzung (Access-Token, Refresh-Cookie) lebt nur im Speicher eines Hilfsprozesses
  `hb teamwerk serve`, der wie der Encoder die bestehenden Routen `POST /api/auth/login` und
  `/api/auth/refresh` nutzt.
- **Spieleliste als Startseite:** lokale Spiele (Run-Verzeichnisse unter einem Spiele-Ordner) und
  Spiele aus TeamWERK (sichtbare Spiele der aktiven Saison), mit Stand der Analyse je Spiel.
- **Spiel aus TeamWERK laden:** legt einen Run an und schreibt `match.json` (Teams, Datum,
  Halbzeitlänge, Aufstellung mit Nummer, Name und Zählern) und `events.csv` aus dem Spielbericht
  (`GET /api/games/{id}/bwhv-report`). Ohne offiziellen Bericht: Aufstellung aus dem Kader der
  Mannschaft, Spielverlauf leer. Video wahlweise aus TeamWERK herunterladen oder als lokale Datei
  wählen.
- **Spiel lokal anlegen:** Teams, Datum, Halbzeitlänge, Video; Kader optional aus einer
  TeamWERK-Mannschaft übernehmen. In TeamWERK entsteht nichts.
- **Analyse starten und verfolgen:** die Schritte von `hb` in Reihenfolge, mit Fortschritt und
  Restzeit im Viewer; Schritte, die eine Eingabe brauchen (Feldpunkte, Farbgruppen,
  Anzeigetafel), öffnen das vorhandene Werkzeug und warten darauf. Abbruch und Fortsetzen.
- **Alles bleibt lokal:** TeamWERK wird nur gelesen. Jede Anpassung wird sofort im Run
  gespeichert und beim nächsten Öffnen wieder geladen.

## Capabilities

### New Capabilities
- `game-library`: Anmeldung an TeamWERK, Spieleliste, Spiel laden oder lokal anlegen, Analyse
  eines Spiels starten und fortsetzen.

### Modified Capabilities
- `scene-viewer`: Start ohne Run-Argument zeigt die Spieleliste; „Spiele“ führt dorthin zurück.

## Impact

- Neues Go-Paket `internal/teamwerk` (Client nach dem Vorbild von
  `teamwerk-oss/tools/video-encoder/internal/client`, nur lesend) und Befehl `hb teamwerk`.
- `match.json` bekommt `date`, `source` und `lineup`; `roster` bleibt für bestehende Leser.
- Viewer: Startseite, Anmeldedialog, Fortschritt der Analyse; startet `hb` als Kindprozess.
- Namen aus Bericht und Kader stehen nur im Run (`runs/` ist in `.gitignore`), nie in Code,
  Tests oder Doku. Tests nutzen erfundene Daten und einen Test-Server.
- Folge-Changes bauen darauf auf: Spielbericht im Viewer bearbeiten (`match-report`), Szenen
  anlegen (`manual-scenes`), Statistik (`match-stats`), Tracking korrigieren (`track-edits`).
