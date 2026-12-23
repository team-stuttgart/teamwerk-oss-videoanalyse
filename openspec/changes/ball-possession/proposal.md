# Proposal

## Why

Der Ball selbst ist in unserem 720p-Video kaum zu erkennen (Spike `ball-detection-spike`:
fertige Modelle 0 Treffer, eigener Klassifikator zu viele Fehlalarme; der Ball ist auch für
einen Menschen nur in gut der Hälfte der Frames sicher zu sehen). Für Ballbesitz, Angriffe,
Pässe und Torschützen genügt aber, **in jeder Sekunde des laufenden Spiels zu wissen, wo der
Ball ist** – meist bei einem Spieler. Ziel: mindestens 90 % der Spielsekunden richtig;
Spielunterbrechungen (Auszeit, Anpfiff-Wartezeit, vor/nach dem Spiel) zählen nicht.

## What Changes

- **Wahrheit**: Klick-Werkzeug `hb possession-label`, mit dem der Nutzer je Sekunde den
  Ballhalter (Klick auf Spieler), den freien Ball (Klick auf die Stelle), „Pause“ oder
  „unklar“ festlegt; Ergebnis `possession_gt.csv` im Run. Ausschnitt für die Messung:
  60–180 s des Testvideos.
- **Messwerkzeug**: Anteil richtiger Spielsekunden je Variante, getrennt nach Spiel und
  Pause, plus Rechenzeit.
- **Varianten**, nacheinander gemessen, ohne Training und ohne Python:
  - A: Regeln aus Spielerwegen (angreifende Mannschaft aus Laufrichtung/Feldhälfte,
    Ballhalter-Kandidaten, Abwehrverhalten),
  - B: + seltene sichere Ballfunde als Stützpunkte (Netz-Kandidaten, Anwurf nach Toren),
  - C: + Tonspur (Prellen am Ballhalter, Wurfknall),
  - D: + Viterbi-Pfad über die Zeit mit gesperrten Übergängen (nach PathCRF, aber mit
    festen Regeln statt Training), Pausen aus der Anzeigetafel.
- **Ergebnis** im README mit Empfehlung; die beste Variante wird Teil von `hb ball`
  (Ausgabe Ballhalter je Zeitpunkt), wenn sie das Ziel erreicht.
- `ball-detection-spike` wird mit seinem Ergebnis abgeschlossen und verweist hierher.

## Capabilities

### New Capabilities
- `ball-possession`: Ballhalter bzw. Ballort je Sekunde des laufenden Spiels, Wahrheit
  per Klick, Messung der Varianten.

### Modified Capabilities
<!-- keine -->

## Impact

- Neues Kommando `hb possession-label` (OpenCV-Fenster wie `hb shots`), neues Paket für die
  Ballbesitz-Schätzung, Erweiterung von `hb ball`.
- Tonspur wird gelesen (ffmpeg als Werkzeug zum Extrahieren, bereits installiert) –
  Abhängigkeit im README und in `make check-deps`.
- Neue Run-Datei `possession_gt.csv`; Kopie der Wahrheit nach `testdata/`.
