# Design

## Context

- `goals.json` kennt je Tor die Berichtsnummer und den geschätzten Wurfzeitpunkt.
- `hb players` vergibt Nummern in einer globalen Zuordnung über Wegstücke. Grundlage sind
  Lesungen, Aussehen und Ausschluss.

Beim Tor von #73 (68,3 s) sind die Gast-Feldspieler 38, 54, 43, 32 und 77 erkannt. Weg 17
ist der einzige ohne Nummer und läuft aus der fernen Ecke (y ≈ 9,9) zum Tor.

## Decisions

- **Ausschluss statt nächster Angreifer:** Die Torsuche nimmt den nächsten Angreifer. Beim
  ersten Tor lag sie damit falsch (#7 statt #21). Der Anker verlangt deshalb zwei Dinge:
  Die Nummer fehlt überall, und genau ein Spieler ist ohne Nummer.
- **Anker als Lesungen:** Die vorhandene Zuordnung bleibt unverändert. Anker sind Lesungen
  mit p = 0,99, markiert als `Anchor`.
- **Nur-Anker-Nummern einschränken:** Im ersten Versuch sammelte der Ausschluss alle offenen
  Gast-Stücke bei der immer freien 73 (217 s, 20 Wege, 18 Sprünge). Jetzt nimmt eine Nummer
  ohne Kamera-Lesung nicht am Ausschluss teil. In der Hauptzuordnung geht sie ohne eigene
  Lesung nur bis zu einem Aussehensabstand von 0,3.
- **Reihenfolge:** `goals.json` entsteht nach `hb players`. Die Anker wirken beim nächsten
  Lauf von `hb players`. Ein eigener Schritt wäre nötig, wenn das zu umständlich wird.

## Ergebnis

| | vorher | Anker ohne Grenze | Anker mit Grenze |
|---|---|---|---|
| Feldspieler-Positionen mit Nummer | 86,6 % | 92,1 % | 90,6 % |
| #73 | 0 s | 217 s, 20 Wege, 18 Sprünge | 154 s, 14 Wege, 1 Sprung |
| Prüfsatz richtig / falsch | 115 / 1 | 115 / 1 | 115 / 1 |
| Holdout richtig / falsch | 51 / 1 | 51 / 1 | 51 / 1 |
| Torschützen laut Bericht im Video | 3 von 4 | – | 4 von 4 |

## Risks / Trade-offs

- [Ein anderer Spieler ohne Nummer ist gerade der einzige] → Der Anker fiele auf ihn. Die
  Ausschlussbedingung macht das unwahrscheinlich, die Meldung je Tor macht es prüfbar.
- [Keine Wahrheit für #73] → Sichtprüfung bei 270 s und 66,5 s.
