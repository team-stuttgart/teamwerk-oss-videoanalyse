# Spec Delta

## ADDED Requirements

### Requirement: Anmeldung an TeamWERK
Der Viewer SHALL eine Anmeldung mit Server, E-Mail und Passwort anbieten, bevor er Spiele aus
TeamWERK zeigt. Die Anmeldung SHALL über `hb teamwerk serve` gegen `POST /api/auth/login` laufen
und bei abgelaufenem Access-Token einmal `POST /api/auth/refresh` versuchen. Server und E-Mail
SHALL gemerkt werden, das Passwort und die Tokens SHALL NOT auf die Platte geschrieben werden.
Ohne Anmeldung SHALL die Liste nur lokale Spiele zeigen. Nur `https`-Server SHALL erlaubt sein,
außer Loopback-Adressen.

#### Scenario: Erfolgreiche Anmeldung
- **WHEN** der Nutzer gültige Zugangsdaten eingibt
- **THEN** zeigt die Spieleliste zusätzlich die Spiele der aktiven Saison aus TeamWERK, und die Einstellungsdatei enthält Server und E-Mail, aber kein Passwort und kein Token

#### Scenario: Falsches Passwort
- **WHEN** der Server mit 401 antwortet
- **THEN** meldet der Viewer „E-Mail oder Passwort falsch“ und bleibt im Anmeldedialog

#### Scenario: Sitzung abgelaufen
- **WHEN** auch der Refresh mit 401 scheitert
- **THEN** fordert der Viewer zur erneuten Anmeldung auf, lokale Spiele bleiben nutzbar

### Requirement: Spieleliste
Der Viewer SHALL ohne Run-Argument mit einer Spieleliste starten: lokale Spiele (Run-
Verzeichnisse mit `run.json` im Spiele-Ordner und in hinzugefügten Ordnern) und, nach Anmeldung,
die Spiele aus TeamWERK. Je Spiel SHALL Datum, Heim, Gast, Ergebnis (falls bekannt), Herkunft
(TeamWERK/lokal) und Stand der Analyse stehen. Ein TeamWERK-Spiel, das schon geladen ist, SHALL
nur einmal erscheinen, als lokales Spiel. Ein Klick auf ein lokales Spiel SHALL es öffnen.

#### Scenario: Leonberg als lokales Spiel
- **WHEN** der Ordner `runs/` hinzugefügt ist
- **THEN** steht der Leonberg-Run mit Stand „fertig“ in der Liste und öffnet sich per Klick

### Requirement: Spiel aus TeamWERK laden
Das Laden eines TeamWERK-Spiels SHALL einen Run im Spiele-Ordner anlegen und schreiben:
`match.json` mit Teams, Datum, Halbzeitlänge, Herkunft und Aufstellung (Nummer, Name und Zähler
je Spieler aus dem Spielbericht) sowie `roster`; `events.csv` aus dem Spielverlauf des Berichts.
Gibt es keinen Bericht, SHALL die Aufstellung aus dem Kader der eigenen Mannschaft kommen und
`events.csv` leer sein (nur Kopfzeile). Das Video SHALL wahlweise aus TeamWERK heruntergeladen
(mit Fortschritt; TeamWERK setzt die Datei beim Senden zusammen, ein abgebrochener Download
beginnt neu und hinterlässt keine Teildatei) oder als lokale Datei gewählt werden.

#### Scenario: Spiel mit Bericht
- **WHEN** der Nutzer ein Spiel lädt, zu dem TeamWERK einen Bericht mit 26 Spielern und 18 Ereignissen hat
- **THEN** enthält `match.json` 26 Einträge in `lineup`, `events.csv` 18 Zeilen, und `events.LoadMatch` liest beides ohne Fehler

#### Scenario: Trainingsspiel ohne Bericht
- **WHEN** TeamWERK für das Spiel 404 auf `bwhv-report` antwortet
- **THEN** kommt die Aufstellung aus dem Kader, `events.csv` hat keine Ereignisse, und der Viewer weist darauf hin, dass der Spielverlauf fehlt

### Requirement: Spiel lokal anlegen
Der Viewer SHALL ein Spiel ohne TeamWERK anlegen können: Heim, Gast, Datum, Halbzeitlänge,
Videodatei; die Aufstellung optional aus dem Kader einer TeamWERK-Mannschaft (wenn angemeldet).
Der Run SHALL im Spiele-Ordner entstehen; in TeamWERK SHALL nichts geschrieben werden.

#### Scenario: Trainingsspiel anlegen
- **WHEN** der Nutzer „Neues Spiel“ mit Heim, Gast, Datum und Video bestätigt
- **THEN** gibt es einen neuen Run mit `run.json` und `match.json`, und er steht in der Liste mit Stand „Kalibrierung offen“

### Requirement: Analyse starten und fortsetzen
Der Stand eines Spiels SHALL sich aus den Dateien im Run ergeben. „Analysieren“ SHALL die offenen
Schritte nacheinander als `hb`-Prozesse ausführen und Schritt, Fortschritt und letzte Meldungen
zeigen. Das Klicken der Feldpunkte SHALL das `hb annotate`-Fenster öffnen und auf dessen Ende
warten. Farbgruppen (`teams.json`) SHALL als „Eingabe nötig“ angehalten werden, mit Knöpfen zum
Öffnen der Dateien und zum Weitermachen. Fehlt die Anzeigetafel (`scoreboard.json`) oder der
Spielverlauf, SHALL die Analyse die davon abhängigen Schritte (Tafel, Tore, Szenen) mit Grund
überspringen. Abbrechen SHALL den laufenden Prozess beenden; ein
neuer Start SHALL beim ersten offenen Schritt fortsetzen. Es SHALL höchstens eine Analyse
gleichzeitig laufen.

#### Scenario: Farbgruppen zuordnen
- **WHEN** `hb players` beim ersten Lauf `teams.json` ohne Rollen angelegt hat
- **THEN** zeigt die Analyse „Eingabe nötig: Farbgruppen zuordnen“ mit „Dateien öffnen“ und „Weiter“

#### Scenario: Fortsetzen nach Abbruch
- **WHEN** der Nutzer die Analyse während `detect` abbricht und später erneut startet
- **THEN** beginnt sie wieder bei `detect`, und `detect` setzt an seinem Fortschritt fort

### Requirement: Anpassungen bleiben erhalten
Jede Anpassung im Viewer SHALL sofort im Run des Spiels gespeichert werden und beim nächsten
Öffnen des Spiels wieder da sein. Ein erneutes Laden aus TeamWERK SHALL vorhandene Anpassungen
(`scene_edits.json`, `number_edits.json` und spätere Korrekturdateien) nicht überschreiben.

#### Scenario: Spiel erneut öffnen
- **WHEN** der Nutzer in einem Spiel einen Ballverlust als Fehlwurf markiert, ein anderes Spiel öffnet und zurückkehrt
- **THEN** ist der Fehlwurf noch markiert
