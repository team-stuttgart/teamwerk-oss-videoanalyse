# Proposal

## Why

Rückmeldung zum Overlay (Stufe 3):
- Die Ringe zittern und springen, statt den flüssigen Bewegungen der Spieler zu folgen.
- Sie sollen am Boden kleben.
- Sie liegen über den Spielern, auch dort, wo deren Beine oder Spieler weiter vorn davor
  stehen müssten.

Ursache: Der Ring sitzt auf dem gemessenen Fußpunkt, der Unterkante des Erkennungskastens.
Die springt mit Beinstellung, Verdeckung und Kasten von Bild zu Bild: im Median 1,8 px, bei
10 % der Bilder 8 px. Gezeichnet wird über das ganze Bild ohne Tiefe.

## What Changes

- **Am Boden:** Ring und Laufweg kommen aus der geglätteten Feldposition, projiziert mit der
  Kamera des Bildes auf den Boden. Ein gleitender Median (±1 s) der Abweichung zum gemessenen
  Fußpunkt korrigiert einen festen Versatz je Weg, ohne dessen Zittern zu übernehmen.
- **Verdeckung:** Jede Person ist eine Silhouette, ein Rechteck vom Fuß bis 1,8 m Höhe und
  0,44 m breit, mit ihrem Abstand zur Kamera. Ring- und Laufwegpunkte hinter einer Person,
  die in deren Silhouette liegen, werden nicht gezeichnet. So liegt die hintere Ringhälfte
  hinter den eigenen Beinen, und Spieler weiter vorn verdecken Ringe dahinter.

## Capabilities

### New Capabilities
(keine)

### Modified Capabilities
- `player-overlay`: Ringe am Boden ohne Zittern, verdeckt von Personen davor.

## Impact

- Viewer: `tracks.rs` (Tiefe, Versatz je Weg), `overlay.rs` (Projektion, Silhouetten,
  sichtbare Abschnitte).
- Keine Datenänderung in `hb`.
