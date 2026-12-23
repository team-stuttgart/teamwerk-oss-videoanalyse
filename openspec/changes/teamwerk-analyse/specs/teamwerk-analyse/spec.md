# Spec Delta

## ADDED Requirements

### Requirement: Analyse in TeamWERK ablegen
SpielWERK SHALL für ein Spiel aus TeamWERK mit fertiger Analyse die Anzeigedateien als Archiv am zugehörigen TeamWERK-Video ablegen können. Das Archiv SHALL nur Dateien der festen Namensliste enthalten und keine Namen von Personen.

#### Scenario: Trainer legt eine Analyse ab
- **WHEN** ein Trainer in der Bibliothek „In TeamWERK ablegen“ wählt
- **THEN** lädt SpielWERK das Archiv mit Fortschrittsanzeige hoch
- **AND** das Spiel zeigt danach „in TeamWERK aktuell“

#### Scenario: In TeamWERK liegt ein anderer Stand
- **WHEN** in TeamWERK bereits eine Analyse mit anderem Stand liegt
- **THEN** fragt SpielWERK vor dem Ersetzen nach und nennt Datum und Hochladenden

#### Scenario: Keine Namen
- **WHEN** das Archiv gepackt wird
- **THEN** enthält `match.json` nur Seite, Rückennummer und Torwart-Kennzeichen

### Requirement: Analyse aus TeamWERK laden
SpielWERK SHALL eine in TeamWERK abgelegte Analyse laden und anzeigen können, ohne das Spiel neu zu analysieren und ohne installierte Modelle.

#### Scenario: Spiel mit Analyse laden
- **WHEN** im Dialog „Spiel aus TeamWERK“ bei einem Video mit Analyse „Analyse laden“ gewählt wird
- **THEN** legt SpielWERK den Spielordner an, entpackt die Analyse und zeigt das Spiel mit Szenen, Statistik und Spielerwegen
- **AND** die Namen der Spieler stammen aus TeamWERK

#### Scenario: Ungültiges Archiv
- **WHEN** das geladene Archiv einen Eintrag außerhalb der Namensliste oder mit Pfad enthält
- **THEN** schreibt SpielWERK nichts in den Spielordner und meldet den Fehler
