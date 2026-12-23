# Design

## Context

- Der Viewer spricht TeamWERK nicht selbst an, sondern über den Kindprozess `hb teamwerk serve` (JSON-Zeilen über stdin/stdout, `crates/teamwerk/src/serve.rs`). Dort hält `Client` Access-Token und Cookie-Jar im Speicher.
- TeamWERK (teamwerk-oss `internal/auth`): `POST /api/auth/login` setzt das Cookie `refresh_token` (HttpOnly, Secure, Path `/`, 2 Tage gültig). `POST /api/auth/refresh` tauscht es bei jedem Aufruf aus (neues Cookie, wieder 2 Tage). Taucht ein ausgetauschter Token später als 60 s nach dem Tausch wieder auf, löscht der Server **alle** Sitzungen des Kontos (`detectRefreshReuse`). Der Access-Token gilt 15 Minuten.
- Die macOS-App ist nur ad hoc signiert. Der Schlüsselbund bindet die Zugriffsliste eines Eintrags an die Signatur des Programms, das ihn angelegt hat.

## Goals / Non-Goals

**Goals:**
- Der Refresh-Token liegt im Schlüsselbund und wird ausschließlich in hb gelesen und geschrieben. Er geht nie über die Pipe zum Viewer und landet nie in einer Datei.
- Ein bereits ausgetauschter Token geht nicht noch einmal an den Server, auch wenn zwei SpielWERK gleichzeitig laufen.

**Non-Goals:**
- Längere Laufzeit des Refresh-Tokens auf dem Server. Das wäre ein eigener Change in teamwerk-oss.
- Das Passwort speichern (Variante 2).
- Linux-Schlüsselbund (Secret Service über D-Bus). Er bräuchte eine C-Bibliothek, und SpielWERK wird für Linux nicht ausgeliefert.

## Decisions

1. **Der Schlüsselbund gehört hb, nicht dem Viewer.** hb tauscht die Tokens aus, also muss hb auch zurückschreiben, und zwar sofort. Läge der Schlüsselbund im Viewer, müsste der Token über die Pipe wandern und nach jedem Refresh zurückgemeldet werden. Verworfen.
2. **`keyring` 3.6 mit `apple-native` und `windows-native`, nur für macOS und Windows** (zielabhängige Abhängigkeit). Das Crate ist reines Rust bzw. nutzt Systembibliotheken, die Cross-Builds (Intel, cargo-xwin) bleiben also unverändert. Version 4 teilt sich in keyring-core und Store-Crates auf und ist noch jung. Version 3 deckt den Bedarf mit `Entry::new(service, user)`. Auf anderen Systemen meldet ein Ersatz-Speicher „nicht verfügbar“. Den Ersatz im Speicher, den keyring ohne Feature benutzt, nehmen wir bewusst nicht: Er würde ein Speichern vortäuschen.
3. **Eintrag:** Dienst `SpielWERK TeamWERK`, Konto `<normalisierte Server-Adresse> <E-Mail klein>`, Wert = Refresh-Token. So hat jeder Server und jedes Konto einen eigenen Eintrag.
4. **Abstraktion `Vault`** (get/set/delete; Fehlerarten „nicht verfügbar“ und „Fehler“) mit einer Implementierung für das Betriebssystem und einer im Speicher für Tests. `Server` bekommt den Vault beim Bau, `Client` bekommt optional (Vault, Konto).
5. **Fortschreiben im Client:**
   - Nach jedem erfolgreichen Login oder Refresh liest der Client das Cookie `refresh_token` aus dem Jar und schreibt es in den Vault, aber nur, wenn es sich geändert hat.
   - Vor jedem Refresh liest er den Vault. Steht dort ein anderer, nicht leerer Token, nimmt er diesen. Dann hat ein anderer Prozess ausgetauscht, und der eigene Token ist verbraucht.
   - Ein Mutex im Client verhindert zwei gleichzeitige Refreshes im selben Prozess.
6. **Neue Operation `resume` {server, email}:**
   - Token aus dem Vault ins Jar legen (Cookie `refresh_token`, Path `/`), dann Refresh.
   - Antwortet der Refresh mit 200, ist der Viewer angemeldet.
   - Bei 401: Eintrag löschen und `expired` melden.
   - Bei Transportfehler: Eintrag behalten, Fehler melden.
   - Ohne Eintrag: `expired` ohne Fehlertext. Der Viewer zeigt dann still den Dialog.
7. **`login` bekommt `remember`.** Bei `false` löscht hb einen vorhandenen Eintrag. Die Antwort trägt `remembered: bool`. Bei `false` trotz Häkchen zeigt der Viewer einmal den Hinweis.
8. **`logout` löscht den Eintrag** des angemeldeten Kontos.
9. **Viewer:**
   - `Settings.remember: Option<bool>`, fehlt der Wert, gilt `true`. Kein Geheimnis.
   - Beim Start mit `remember`, Server und E-Mail sendet der Viewer `resume`. Der Anmeldedialog bleibt zu, bis die Antwort da ist. Bei `expired` öffnet er sich, bei Transportfehler bleibt er zu, und eine Meldung erscheint.
   - `SPIELWERK_TEST_LOGIN` (Skripte) meldet sich mit `remember: false` an und überspringt `resume`. Prüfläufe fassen den Schlüsselbund also nie an.

## Risks / Trade-offs

- [hb stürzt zwischen dem Tausch beim Server und dem Schreiben in den Schlüsselbund ab, und der gespeicherte Token ist verbraucht] → Beim nächsten Start würde der alte Token die Wiederverwendungs-Erkennung auslösen und alle Sitzungen beenden. Das Zeitfenster ist sehr kurz: Der Token wird direkt nach dem Lesen der Antwort geschrieben, vor allem anderen. Die Folge ist nur eine erneute Anmeldung überall, kein Datenverlust.
- [Zwei Prozesse erneuern innerhalb derselben Sekunde mit demselben Token] → Der Server lässt nur einen gewinnen. Der andere bekommt 401, und die Wiederverwendungs-Erkennung schlägt erst nach 60 s an, also nicht in diesem Fall. Bei 401 liest der Verlierer den Vault noch einmal. Steht dort ein neuer Token, versucht er es damit einmal erneut, statt sich abzumelden.
- [macOS fragt nach jedem SpielWERK-Update einmal nach dem Passwort für den Schlüsselbund: neue ad-hoc-Signatur, neue Zugriffsliste] → „Immer erlauben“ beantwortet das bis zum nächsten Update. Lehnt der Nutzer ab, behandelt hb das wie einen fehlenden Eintrag, und der Anmeldedialog erscheint. Ganz beheben ließe es sich nur mit einer Developer-ID-Signatur.
- [Wer am entsperrten Rechner sitzt, kommt an den Token] → So ist es auch beim Browser. Der Token gilt höchstens 2 Tage ab der letzten Nutzung und verrät das Passwort nicht. Abmelden macht ihn wertlos.
- [Der Token gilt nur 2 Tage] → Wer SpielWERK seltener nutzt, tippt das Passwort weiterhin. Abhilfe bringt nur ein Server-Change (siehe Non-Goals).

## Migration Plan

Keine Migration nötig. Alte Einstellungen ohne `remember` gelten als „ja“, doch ein Eintrag entsteht erst bei der nächsten Anmeldung. Zurückrollen: Eine ältere Version ignoriert `remember` und den Schlüsselbundeintrag. Der Eintrag verfällt beim Server nach 2 Tagen.
