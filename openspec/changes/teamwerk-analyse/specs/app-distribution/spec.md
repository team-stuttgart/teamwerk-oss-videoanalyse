# Spec Delta

## ADDED Requirements

### Requirement: SpielWERK als macOS-App
Das Projekt SHALL eine startfähige `SpielWERK.app` für macOS auf Apple Silicon bauen, die Viewer und Analyse (`hb` mit SAM 3.1) enthält, und sie als ZIP an ein GitHub-Release hängen.

#### Scenario: App bauen
- **WHEN** der Maintainer `make app` ausführt
- **THEN** entsteht `dist/spielwerk-<version>-macos-arm64.zip` mit einer ad-hoc signierten `SpielWERK.app`

#### Scenario: Erster Start ohne Modelle
- **WHEN** die App startet und die Modelle fehlen
- **THEN** bietet sie das Laden der Modelle mit Fortschritt an und zeigt vorher den Hinweis auf die SAM License
- **AND** abgelegte Analysen lassen sich auch ohne Modelle ansehen
