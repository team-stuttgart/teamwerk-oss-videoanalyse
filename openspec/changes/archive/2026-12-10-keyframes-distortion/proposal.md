# Proposal

## Why

`hb keyframes` fand im Video Großwallstadt (1080p) über 0–300 s nur 3 Schlüsselbilder und
72° Schwenkbereich, über 0–1500 s 69°. Die Einzelbilder zeigen aber die ganze Halle. Ursache:
Die grobe Spur verfolgt die Drehung mit einer verzeichnungsfreien Linse (`camera.FromFOV`);
die Verzeichnung schätzt erst die Bündelausgleichung am Ende. Die Linse in Großwallstadt
verzeichnet stark (k1 ≈ −0,31, Leonberg +0,17). Bei jedem Schwenk passen die Punkte am
Bildrand nicht mehr auf eine reine Drehung, die Spur reißt ab (225 Neustarts in 1500 s),
und die Kandidaten verlieren ihre Überlappung.

Gemessen (Diagnose `.deps/tools/kfdiag`, 0–300 s): Schritte der groben Spur erfolgreich
Leonberg 100 %, Großwallstadt 78 %, mit der geschätzten Verzeichnung 97 %. Mit diesem
Startwert lieferte `keyframes` 23 Schlüsselbilder und 174°, beide Tore im Panorama.

## What Changes

- `hb keyframes` prüft nach dem ersten Durchgang, welcher Anteil der Schritte der groben Spur
  gelungen ist. Liegt er unter 90 %, läuft ein zweiter Durchgang mit Brennweite und
  Verzeichnung aus der Bündelausgleichung des ersten. Behalten wird der Durchgang mit dem
  höheren Anteil.
- Neue Option `--intrinsics DATEI`: Startwerte für Brennweite und Verzeichnung aus einer
  `keyframes.json` oder `calibration.json` (gleiche Bildgröße); dann kein zweiter Durchgang.
- `keyframes.json` vermerkt Durchgänge und Anteil des ersten Durchgangs.

## Capabilities

### New Capabilities
<!-- keine -->

### Modified Capabilities
- `court-calibration`: Panorama aus Schlüsselbildern auch bei stark verzeichnender Linse.

## Impact

- `internal/keyframes`, `internal/kfdata` (zusätzliche Felder, Format bleibt lesbar),
  `cmd/hb` (Option). Videos mit gut verfolgter Spur (Leonberg) laufen unverändert in einem
  Durchgang; bei schlechter Spur verdoppelt sich die Rechenzeit (Großwallstadt 0–300 s: ≈ 1 min).
