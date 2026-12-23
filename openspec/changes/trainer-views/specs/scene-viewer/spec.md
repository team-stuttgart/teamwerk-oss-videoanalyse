# Spec Delta

## MODIFIED Requirements

### Requirement: Zeitleiste
Die Zeitleiste SHALL die ganze Videolänge zeigen, jede Szene als Marke in der Farbe ihrer Art,
zu prüfende Szenen hervorgehoben, und den Abspielkopf. Klicken SHALL an die entsprechende Zeit
springen; Ziehen in der Zeitzeile und im Ballbesitzband SHALL die Zeit mitziehen. Ziehen in den
Szenenbahnen SHALL bearbeiten (siehe timeline-editing).

#### Scenario: Klick in die Zeitleiste
- **WHEN** der Nutzer in der Mitte der Zeitleiste klickt
- **THEN** springt das Video zur Hälfte der Videolänge

### Requirement: Szenenliste mit Filter
Die Szenenliste SHALL standardmäßig nach Angriffen gruppiert sein (siehe possession-list) und auf
Wunsch alle Szenen zeitlich sortiert mit Spielzeit, Titel und Sicherheit zeigen. Filter nach Szenenart
(mit Anzahl) SHALL die Liste und die Sprungtasten einschränken. Die Szene, in der der Abspielkopf
steht, SHALL markiert sein.

#### Scenario: Filter auf Strafen
- **WHEN** der Nutzer in „alle Szenen“ nur die Art „Strafen“ wählt
- **THEN** zeigt die Liste nur Strafen, und J/K springen nur zwischen Strafen
