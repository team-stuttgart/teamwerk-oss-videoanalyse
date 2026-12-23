# Spec Delta

## MODIFIED Requirements

### Requirement: Anmeldung an TeamWERK
Der Viewer SHALL eine Anmeldung mit Server, E-Mail und Passwort anbieten, bevor er Spiele aus
TeamWERK zeigt. Die Anmeldung SHALL über `hb teamwerk serve` gegen `POST /api/auth/login` laufen
und bei abgelaufenem Access-Token einmal `POST /api/auth/refresh` versuchen. Server und E-Mail
SHALL gemerkt werden, das Passwort und die Tokens SHALL NOT in eine Datei geschrieben werden;
nur der Refresh-Token SHALL mit „Angemeldet bleiben“ im Schlüsselbund des Betriebssystems liegen dürfen.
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

## ADDED Requirements

### Requirement: Angemeldet bleiben
Der Anmeldedialog SHALL ein Häkchen „Angemeldet bleiben“ anbieten, vorausgewählt, die Wahl
gemerkt. Mit Häkchen SHALL nach der Anmeldung der Refresh-Token im Schlüsselbund des
Betriebssystems liegen (macOS-Schlüsselbund, Windows-Anmeldeinformationsverwaltung), je Server
und E-Mail, nie das Passwort. Beim nächsten Start SHALL der Viewer sich damit ohne Dialog anmelden.

#### Scenario: Neustart ohne Passwort
- **WHEN** der Nutzer sich mit Häkchen angemeldet hat und SpielWERK innerhalb der Laufzeit des Refresh-Tokens neu startet
- **THEN** zeigt die Spieleliste die TeamWERK-Spiele ohne Anmeldedialog, und weder die Einstellungsdatei noch eine andere Datei enthält Passwort oder Token

#### Scenario: Ohne Häkchen
- **WHEN** der Nutzer das Häkchen abwählt und sich anmeldet
- **THEN** liegt kein Eintrag im Schlüsselbund, ein früherer Eintrag für Server und E-Mail ist gelöscht, und der nächste Start fragt das Passwort ab

#### Scenario: Token abgelaufen
- **WHEN** der gespeicherte Refresh-Token beim Start abgelehnt wird
- **THEN** löscht SpielWERK den Eintrag und zeigt den Anmeldedialog mit Server und E-Mail vorausgefüllt

#### Scenario: Server nicht erreichbar
- **WHEN** der Server beim Start nicht erreichbar ist
- **THEN** bleibt der Eintrag erhalten, und der Viewer zeigt die lokalen Spiele mit dem Hinweis, dass TeamWERK nicht erreichbar ist

### Requirement: Gespeicherten Token aktuell halten
TeamWERK tauscht den Refresh-Token bei jeder Erneuerung aus. Mit „Angemeldet bleiben“ SHALL
SpielWERK den neuen Token sofort im Schlüsselbund ablegen und vor jeder Erneuerung den dort
liegenden Token nehmen, falls ein anderes SpielWERK ihn inzwischen ausgetauscht hat. Ein bereits
ausgetauschter Token SHALL nicht erneut an den Server gehen.

#### Scenario: Zwei SpielWERK gleichzeitig
- **WHEN** zwei SpielWERK mit demselben gespeicherten Token laufen und das erste den Token erneuert hat
- **THEN** erneuert das zweite mit dem neuen Token aus dem Schlüsselbund, und beide bleiben angemeldet

### Requirement: Abmelden löscht den gespeicherten Token
„Abmelden“ SHALL den Eintrag für Server und E-Mail aus dem Schlüsselbund löschen.

#### Scenario: Abmelden und neu starten
- **WHEN** der Nutzer sich abmeldet und SpielWERK neu startet
- **THEN** erscheint der Anmeldedialog, und im Schlüsselbund liegt kein Eintrag mehr

### Requirement: Ohne Schlüsselbund
Steht kein Schlüsselbund zur Verfügung oder schlägt der Zugriff fehl, SHALL die Anmeldung wie
ohne Häkchen funktionieren. Der Token SHALL dann nicht gespeichert werden, auch nicht ersatzweise
in einer Datei, und der Viewer SHALL einmal darauf hinweisen.

#### Scenario: Linux ohne Secret Service
- **WHEN** der Nutzer sich mit Häkchen auf einem System ohne Schlüsselbund anmeldet
- **THEN** ist er angemeldet, sieht den Hinweis „Anmeldung kann auf diesem System nicht gespeichert werden“, und der nächste Start fragt das Passwort ab
