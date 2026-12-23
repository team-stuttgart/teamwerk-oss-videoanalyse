# Spec Delta

## ADDED Requirements

### Requirement: Vorlagen-Rückfall nur mit vollständigen Vorlagen
Das System SHALL beim Lesen mit Ziffernvorlagen (Torschützen in `hb goals`) keine Nummer
ausgeben, wenn für eine Kadernummer mit der Stellenzahl des Ausschnitts eine Ziffer keine
Vorlage hat.

#### Scenario: Keine Vorlage für 7
- **WHEN** der Kader die 71 enthält und keine Vorlage für die Ziffer 7 gelernt wurde
- **THEN** liefert der Vorlagen-Rückfall für zweistellige Ausschnitte keine Nummer

### Requirement: Einstellige Torschützen nur mit zwei Lesern
Das System SHALL beim Lesen der Torschützen eine einstellige Nummer nur zählen, wenn beide
Ziffernleser sie auf demselben Ausschnitt lesen.

#### Scenario: Streifen als 7
- **WHEN** der CRNN-Leser auf einem Ausschnitt eine 7 liest und PP-OCR keine oder eine andere Nummer
- **THEN** zählt die Lesung nicht als Stimme für die 7
