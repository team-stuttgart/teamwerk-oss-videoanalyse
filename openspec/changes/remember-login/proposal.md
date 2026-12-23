# Proposal

## Why

Nach jedem Start fragt SpielWERK das TeamWERK-Passwort neu ab, weil Access-Token und Refresh-Cookie nur im Speicher liegen. Wer SpielWERK mehrmals am Tag öffnet, tippt das Passwort jedes Mal. Browser lösen das mit einem sicheren Speicher. SpielWERK soll es genauso machen, ohne das Passwort selbst zu speichern.

## What Changes

- Der Anmeldedialog bekommt das Häkchen „Angemeldet bleiben“. Es ist vorausgewählt, und die Einstellungen merken sich die Wahl.
- Mit Häkchen legt `hb teamwerk serve` nach der Anmeldung den **Refresh-Token** (nie das Passwort) im Schlüsselbund des Betriebssystems ab: macOS-Schlüsselbund bzw. Windows-Anmeldeinformationsverwaltung. Nach jeder Token-Erneuerung schreibt hb den neuen Token sofort zurück, denn TeamWERK tauscht ihn bei jedem Refresh aus.
- Beim Start meldet sich der Viewer mit dem gespeicherten Token still an (neue Operation `resume`). Ist der Token abgelaufen oder ungültig, löscht hb den Eintrag, und der Anmeldedialog erscheint wie bisher.
- „Abmelden“ löscht den Eintrag im Schlüsselbund.
- Laufen mehrere SpielWERK gleichzeitig, holt hb vor jedem Refresh den aktuellen Token aus dem Schlüsselbund. Sonst könnte ein bereits ausgetauschter Token TeamWERKs Wiederverwendungs-Erkennung auslösen, und die beendet alle Sitzungen des Kontos.
- Ohne Schlüsselbund (Linux ohne Secret Service, Fehler beim Zugriff) bleibt alles wie bisher: kein Speichern, keine Datei als Ersatz.

## Capabilities

### New Capabilities

(keine)

### Modified Capabilities

- `game-library`: Die Anforderung „Anmeldung an TeamWERK“ erlaubt den Refresh-Token im Schlüsselbund des Betriebssystems (weiterhin nie in einer Datei). Neu: „Angemeldet bleiben“ (stille Anmeldung beim Start, Abmelden löscht den Eintrag, Fortschreiben nach jedem Refresh).

## Impact

- `crates/teamwerk`: Client (Refresh-Token lesen, setzen und nach Login/Refresh melden), `serve.rs` (Operation `resume`, `login` mit `remember`, `logout` löscht den Eintrag), neues Modul für den Schlüsselbund.
- Neue Abhängigkeit `keyring` 3 (nur macOS und Windows, mit den nativen Speichern; keine C-Bibliotheken, Cross-Builds bleiben möglich).
- `spielwerk/src/library.rs` (Häkchen, stille Anmeldung beim Start), `settings.rs` (Feld `remember`, kein Geheimnis).
- Server: keine Änderung. Der Refresh-Token von TeamWERK gilt 2 Tage und verlängert sich mit jeder Erneuerung. Wer SpielWERK länger als 2 Tage nicht nutzt, gibt das Passwort also wieder ein.
- macOS: Ohne feste Signatur fragt der Schlüsselbund nach einem Update einmal, ob hb weiter zugreifen darf.
