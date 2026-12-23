# Design

## Ballverlust

`patterns.Retreats(ts, attacks, losses, goalX)`:
- `losses` sind die Tore aus `goals.json` mit `goal_s ≥ 0`.
- Für Phasenwechsel ohne Tor der Mannschaft (in [Angriffsbeginn, Angriffsende + 3 s]) wird
  der Schwerpunkt aller Feldspieler in Schritten von 0,5 s gebildet. Die Geschwindigkeit über
  1 s wird in Richtung der eigenen Hälfte der verlierenden Mannschaft gemessen. Gesucht ist
  ein Lauf über 1,2 m/s, der beim Phasenwechsel (−1 s) noch andauert. Ein Lauf endet erst,
  wenn die Geschwindigkeit unter 0,3 m/s fällt. Der Moment ist der Beginn dieses Laufs.
- Die eigene Hälfte ergibt sich aus `goalX`, dem angegriffenen Tor je Mannschaft, wie bei den
  anderen Mustern.

## Warum „zu sehen“

Die Kamera schwenkt mit dem Ball. Weggedreht hat `tracks.csv` für einen Spieler keine Zeilen.
Gezählt wird nur, was zu sehen ist: Bei der Mannschaftszeit die sichtbaren Spieler, mit und
ohne Nummer. Bei Spielern der letzte Moment, in dem sie noch in der gegnerischen Hälfte zu sehen
sind. Damit sagt „zu spät“ nur aus, was im Bild belegt ist. Wer außer Bild vorn bleibt, bleibt
unbemerkt. Das ist bewusst so, denn ein falscher Vorwurf wiegt schwerer.

## Machbarkeit (Leonberg 0–300 s)

| Ballverlust | Mannschaft | 5 von 6 zurück |
|---|---|---|
| Tor 35,1 s | Heim | 1,9 s |
| Tor 68,3 s | Gast | 3,7 s |
| Wechsel 90,5 s | Heim | 4,5 s |
| Wechsel 141,5 s | Gast | 4,5 s |
| Tor 187,2 s | Heim | 3,3 s |
| 7m-Tor 252,0 s | Gast | 3,5 s |

Der kurze Heim-„Angriff“ 243,5–249,3 s (zu prüfen, vor dem 7m) wird ausgelassen: Beim
Wechsel standen alle Heim-Spieler schon in der eigenen Hälfte.

## Ergebnis nach Einbau

Messung im Test `TestLeonberg` und in `stats/retreat.csv`:
- **Tor 35,1 s, Heim:** außer Bild. Die Kamera zeigt nach dem Tor 5 s lang höchstens drei
  Heim-Spieler.
- **Tor 68,3 s, Gast:** 3,8 s.
- **Wechsel 91,2 s, Heim:** 4,1 s.
- **Wechsel 142,1 s, Gast:** 3,8 s.
- **Tor 187,2 s, Heim:** 3,0 s.
- **7m-Tor 252,0 s, Gast:** 2,4 s.

Kein Spieler wurde länger als 4,0 s vorn gesehen, keiner gilt als zu spät. Ein Wechsel bei
244,6 s entfällt: Gast hat den Ball behalten und per 7m getroffen. Den Wechsel bei 91,2 s
bestätigt das Bild: Der Gast-Torwart hat den Ball, alle laufen zurück.
