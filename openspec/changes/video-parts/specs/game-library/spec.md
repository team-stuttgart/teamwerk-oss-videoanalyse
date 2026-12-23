# Spec Delta

## ADDED Requirements

### Requirement: Mehrere Videos aus TeamWERK
Hat ein Spiel in TeamWERK mehrere Videos, SHALL der Nutzer beim Laden eines oder mehrere wählen
können. Mehrere SHALL als Teile eines Runs (Capability `video-parts`) geladen werden, in einer
Reihenfolge, die der Nutzer vor dem Laden ändern kann. Vorgeschlagen SHALL die Reihenfolge nach
Titel sein (Zahlen im Titel der Größe nach), bei gleichem Titel nach Hochladezeit.

#### Scenario: Zwei Halbzeit-Videos
- **WHEN** das Spiel in TeamWERK die Videos „1. HZ“ und „2. HZ“ hat und der Nutzer beide wählt
- **THEN** lädt der Viewer beide herunter, und der Run hat zwei Teile in der Reihenfolge „1. HZ“, „2. HZ“

#### Scenario: Nur ein Video gewählt
- **WHEN** der Nutzer von drei Videos eines Spiels nur eines wählt
- **THEN** entsteht ein Run mit einem Video wie bisher

### Requirement: Mehrere Dateien lokal
„Neues Spiel“ und „Video wählen“ SHALL mehrere Videodateien annehmen. Sie SHALL als Teile in
einer Reihenfolge angelegt werden, die der Nutzer ändern kann; vorgeschlagen SHALL die
Reihenfolge nach Dateiname sein. Die Spieleliste SHALL die Gesamtdauer aller Teile zeigen.

#### Scenario: Abgebrochene Aufnahme
- **WHEN** der Nutzer „Neues Spiel“ mit `GX020042.MP4`, `GX010042.MP4` und `GX030042.MP4` bestätigt
- **THEN** hat der Run drei Teile in der Reihenfolge `GX010042`, `GX020042`, `GX030042`, und die Spieleliste zeigt die Summe ihrer Dauern
