# Übergabe: accelerate-tracking-reid (Stand 2026-10-06, abgeschlossen)

Alle 14 Aufgaben erledigt. Ergebnis im README-Abschnitt „Ergebnis Beschleunigung und Re-ID“,
Nachjustierung in `design.md` („Abschlussmessung und Nachjustierung“).

Offen für eine Folge-Change:
- Im Profil `langsam` liegt der Anteil der Positionen mit Nummer (33,8 %) unter dem Stand vor
  der Change (36,0 %); im Profil `mittel` darüber (39,5 %). Ursache: Die neue Verknüpfung
  überträgt Nummern nur noch, wenn das Erscheinungsbild klar passt; die Wege sind kürzer.
- Torschützen 1 von 4: #21, #73, #77 werden in ihren Torszenen kaum sicher gelesen.

Gesicherte Stände in `runs/leonberg-2026-09-20-h1/`: `vorher/`, `nachher_langsam/` (vor der
Nachjustierung), `nachher_mittel_detect/` (Erkennung `mittel`). Der Run selbst enthält den
Endstand mit Erkennung `mittel`.

Hilfswerkzeuge (gitignoriert, `.deps/tools/`): `swapmetric`, `tunemot`, `identeval`
(Nummern-Übertragung mit versteckten Lesungen), `protoeval`, `linkeval`, `reidspike`, `detcmp`.
