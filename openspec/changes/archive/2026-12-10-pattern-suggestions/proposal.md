# Proposal

## Why

Stufe 5 im Entwurf („Muster“): Kreuzen, 1:1-Duelle und zu später Rückzug als eigene Szenen,
anfangs alle zu prüfen; bestätigte Szenen schärfen die Regeln. Eine erste Studie auf Weg-IDs
fand vor allem vertauschte Wege. Seit `identity-continuity` sind die Spieler über die
Rückennummer stabil genug: 89 statt 418 Sprünge in 5 min.

## What Changes

- Neues Paket `internal/patterns` mit Regeln auf den Wegen der Spieler mit Nummer, nur
  während eines Angriffs (`phases.json`):
  - **Kreuzen:** Zwei Angreifer bis 12 m vor dem Tor tauschen innerhalb von 1,4 s ihre
    seitliche Reihenfolge. Vorher und nachher sind sie mehr als 1 m auseinander, dazwischen
    kommen sie sich näher als 2 m.
  - **1:1:** Ein Angreifer 6–10 m vor dem Tor läuft schneller als 3 m/s auf das Tor zu
    (über 0,6 s), ein Verteidiger ist näher als 1,2 m.
  - Funde derselben Spieler innerhalb von 2 s gelten als ein Muster.
- `hb scenes` macht daraus Szenen `kreuzen` und `eins_gegen_eins` (Fenster −4/+2 s,
  Beteiligte mit Nummer und Rolle). Sicherheit 0,5, also immer „prüfen“. Schlüssel
  `<art>:<seite>:<sekunde>`.
- Der Viewer zeigt beide Arten mit eigenen Chips. `hb clips --kind kreuzen` funktioniert
  ohne Änderung.
- **Nicht enthalten:** zu später Rückzug. Dafür braucht es den Zeitpunkt des Ballverlusts.
  Angriffe beginnen erst an der Mittellinie, 4 s danach sind am Testlauf alle zurück.

## Capabilities

### New Capabilities
- `pattern-suggestions`: Muster aus den Wegen als Prüfvorschläge.

### Modified Capabilities
(keine)

## Impact

- `internal/patterns` (neu), `internal/scenes` (Musterszenen, Schlüssel, `run.go` liest
  `tracks.csv`), Viewer (`model.rs`, `theme.rs`), `cmd/hb` (Hilfe).
- `hb scenes` liest jetzt `tracks.csv` (8 MB am Testlauf, unter 1 s).
