# Design

## Context

| Video | erfolgreiche Schritte der groben Spur | Neustarts | Schlüsselbilder | sichtbar |
|---|---|---|---|---|
| Leonberg 0–300 s | 100 % | – | 18 | 144° |
| Großwallstadt 0–300 s | 78 % | – | 3 | 72° |
| Großwallstadt 0–1500 s | – | 225 | 3 | 69° |
| Großwallstadt 0–300 s, Startwert k1 = −0,31 (Versuch) | 97 % | 14 | 23 | 174° |
| **Nach dem Change:** Leonberg 0–300 s | 99 %, ein Durchgang | 2 | 18 | 144° |
| **Nach dem Change:** Großwallstadt 0–300 s | 64 % → 90 %, zwei Durchgänge | 49 → 14 | 4 → 14 | 161°, beide Tore |

Die Spalte „erfolgreiche Schritte“ der ersten drei Zeilen stammt aus `kfdiag` (Paare
aufeinanderfolgender Stichproben), die der letzten aus der Kette in `keyframes`; daher 78 %
gegenüber 64 % für denselben Ausschnitt.

Fehlschläge bei Großwallstadt nach Drehung je Schritt: < 0,1° 3 %, 0,1–1° 52 %, 1–3° 71 %.
Zoom ausgeschlossen (Maßstab je Schritt median 1,0003). Größere RANSAC-Schwelle statt
Verzeichnung: 3 px → 93 %, aber ungenauere Drehungen; verworfen.

## Decisions

### 1. Zweiter Durchgang statt Verzeichnung in der groben Spur

Die grobe Spur selbst Verzeichnung schätzen zu lassen hieße, aus KLT-Paaren zwischen
benachbarten Frames (kleine Drehung) k1 zu bestimmen – schlecht bestimmt. Die
Bündelausgleichung des ersten Durchgangs hat auch aus wenigen Schlüsselbildern ein stabiles
Vorzeichen und eine ähnliche Größe geliefert (−0,26 bei 0–300 s, −0,31 bei 0–1500 s). Der
zweite Durchgang nutzt sie als Startwert für grobe Spur, Paarabgleich und Bündelausgleichung.

### 2. Schwelle und Auswahl

Zweiter Durchgang, wenn `OK / Samples < 0,9` (`Config.SecondPassBelow`). Behalten wird der
Durchgang mit dem höheren Anteil; bei Gleichstand der erste. Ein dritter Durchgang ist nicht
vorgesehen: Der erste Durchgang schätzte bei Großwallstadt k1 = −0,22, der zweite −0,30; ein
dritter mit −0,30 käme dem Versuch (174°) nahe, aber der zweite zeigt schon beide Tore, und
jeder Durchgang kostet eine volle Lesung des Videos.

### 3. Startwerte von Hand

`--intrinsics` liest das Objekt `intrinsics` (keyframes.json) oder `camera.intrinsics`
(calibration.json). Bildgröße muss passen, sonst Fehlermeldung. Mit Startwerten von Hand gibt
es keinen automatischen zweiten Durchgang: die Wahl ist bewusst.

### 4. Ausgabe

`coarse_track` in `keyframes.json` bekommt `passes` und `first_pass_ok_ratio` (nur bei zwei
Durchgängen) sowie `init` (`fov`, `first_pass` oder Dateipfad).
