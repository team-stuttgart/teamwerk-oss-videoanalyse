# Tasks

## 1. Schlüsselbund in hb

- [x] 1.1 `keyring` 3.6 (Features `apple-native`, `windows-native`) als zielabhängige Abhängigkeit in `crates/teamwerk/Cargo.toml` aufnehmen; prüfen: `cargo build -p hb` und `cargo check --target x86_64-pc-windows-msvc` (cargo-xwin) laufen durch
- [x] 1.2 Modul `vault.rs`: Trait `Vault` (get/set/delete, Fehler „nicht verfügbar“), `OsVault` (macOS/Windows), `NoVault` (sonst), `MemVault` (Tests), Konto-Schlüssel aus Server und E-Mail; Unit-Tests für Schlüssel und MemVault grün

## 2. Client und serve

- [x] 2.1 Client: Refresh-Token nach Login/Refresh in den Vault schreiben (nur bei Änderung), vor Refresh den Vault lesen und einen neueren Token übernehmen, bei 401 einmal mit neuerem Token aus dem Vault wiederholen, Refresh im Prozess serialisieren; Tests mit rotierendem Fake-Server (`refresh_token`, Path `/`) grün
- [x] 2.2 serve: `login` mit `remember` (Antwort `remembered`), neue Operation `resume`, `logout` löscht den Eintrag; Tests: resume mit gültigem/abgelaufenem/fehlendem Token, Server nicht erreichbar behält Eintrag, zwei Clients mit demselben Vault bleiben beide angemeldet

## 3. Viewer

- [x] 3.1 `Settings.remember` (Option<bool>, Vorgabe ja); Test: Einstellungsdatei enthält weiterhin weder Passwort noch Token
- [x] 3.2 Anmeldedialog mit Häkchen „Angemeldet bleiben“, Text ohne „Das Passwort wird nicht gespeichert“-Widerspruch; Start sendet `resume`, Dialog erst bei `expired`; Hinweis bei `remembered: false`; `SPIELWERK_TEST_LOGIN` mit `remember: false` und ohne `resume`; prüfen per `--screenshot` des Dialogs
- [x] 3.3 README (Abschnitt Anmeldung) und Hilfetext in `main.rs` anpassen

## 4. Prüfen und ausrollen

- [x] 4.1 `make test-all` grün; Ende-zu-Ende gegen einen lokalen Fake-Server mit echtem macOS-Schlüsselbund: anmelden mit Häkchen, Neustart ohne Dialog, Abmelden löscht den Eintrag (`security find-generic-password -s "SpielWERK TeamWERK"`)
- [x] 4.2 PR, Merge, Version 0.2.21, `make release VERSION=0.2.21`, über TeamWERK veröffentlichen (`deploy/publish-spielwerk.sh`)

## Workflow follow-up

- Nach dem ersten Praxistest gegen den echten TeamWERK-Server archivieren.
