# Spec Delta

## ADDED Requirements

### Requirement: Ring am Boden
Mit Kamera SHALL der Viewer Ring, Nummer und Laufweg aus der geglätteten Feldposition auf
den Boden projizieren (z = 0), korrigiert um den gleitenden Median (±1 s) der Abweichung des
gemessenen Fußpunkts desselben Wegs. Die Unruhe des Ringmittelpunkts (zweite Differenz von
Bild zu Bild) SHALL am Testlauf im Median höchstens ein Viertel der Unruhe des gemessenen
Fußpunkts betragen.

#### Scenario: Ruhiger Ring
- **WHEN** ein Spieler gleichmäßig läuft und sein Erkennungskasten von Bild zu Bild um einige Pixel springt
- **THEN** gleitet der Ring flüssig mit, ohne die Sprünge des Kastens

### Requirement: Verdeckung durch Personen
Der Viewer SHALL Ring- und Laufwegpunkte auslassen, die weiter von der Kamera entfernt sind
als eine Person und in deren Silhouette liegen. Die Silhouette ist ein Rechteck vom Fußpunkt
bis zur Projektion in 1,8 m Höhe, 0,44 m breit. Nummern-Chips bleiben immer sichtbar.

#### Scenario: Hintere Ringhälfte hinter den Beinen
- **WHEN** ein Spieler auf seinem Ring steht
- **THEN** ist die vordere Ringhälfte vor den Füßen sichtbar und die hintere zwischen den Beinen verdeckt

#### Scenario: Spieler davor
- **WHEN** ein Spieler näher an der Kamera vor dem Ring eines anderen steht
- **THEN** fehlt der Ring dort, wo der vordere Spieler steht
