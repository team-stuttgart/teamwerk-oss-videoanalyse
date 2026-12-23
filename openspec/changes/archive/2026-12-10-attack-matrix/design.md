# Design

## Context

Angriffe kommen aus `attack-phases`: Beginn ist die Mitte der Strecke, auf der das Spiel die
Mittellinie quert (ungefähr der Ballgewinn). Das Ergebnis mit Anker steht in `hb scenes`
fest. Überzahl-Szenen haben als Seite das Team in Überzahl.

## Goals / Non-Goals

**Goals:** Art je Angriff, nachvollziehbar und ohne Training; Matrix im Viewer mit Sprung zu
den Szenen; Export.
**Non-Goals:** Würfe (gehalten/vorbei), Ballverlust, mehrere Spiele.

## Decisions

**Art über die Zeit bis zum Abschluss, nicht über die Stellung der Spieler.** Vorstudie am
Leonberg-Lauf: Das Merkmal „Abwehrspieler zwischen dem vordersten Angreifer und dem Tor beim
Erreichen des 9-m-Raums“ ist wegen falsch zugeordneter Wege unbrauchbar. Es meldet schon 1,2 s
nach dem Wechsel einen freien Angreifer am Kreis und zählt 8–9 Abwehrspieler. Auch „Abwehr
steht“ (mindestens 4 im 10-m-Raum) trägt nicht: In der Jugend wird oft offensiv gedeckt. Die
Zeit bis zum Abschluss ist robust, und Trainer kennen sie („Konter = Abschluss in wenigen
Sekunden“). Grenzen 8 s und 15 s, beide in `Config` einstellbar.

**7m ist ein Standard.** Die Zeit von der Ausführung bis zum Tor sagt nichts über die Art. Die
Phasen-Erkennung teilt außerdem am Aufstellen zum 7m. Deshalb gilt bei 7m immer
`positionsangriff`.

**Kategorien als Liste (`categories`)** wie im Entwurf (`"kategorien": [...]`). Die Art steht
immer an erster Stelle, die Zahlenlage folgt. Andere Szenen haben keine Kategorien. Das Feld
ist optional, Format bleibt Version 1.

**Matrix-Zeilen exklusiv:** Über-/Unterzahl vor der Art, damit sich jede Zeile zur Zahl der
Angriffe aufsummiert. Spalten = `detail` des Angriffs.

**Viewer:** Reiter oben in der rechten Spalte (Szenen | Matrix). Die Auswahl der Matrix ist
Teil des `Filter` (`cell: Option<(side, row, col)>`). Ist sie gesetzt, zeigt der Filter nur
Angriffe dieser Zelle, unabhängig von den Art-Chips. Die Zellfarbe läuft von Ink 8 % bis 90 %
nach Anzahl, wie im Entwurf.

**Kennzahlen:** mittlere Dauer über `end_s − start_s`, „mit Tor“ = Ergebnis `tor` oder `7m`
(7m-Tor), da `7m` nur bei verwandeltem 7m als Ergebnis gesetzt wird.

## Risks / Trade-offs

- [Kein Konter im Testlauf] → Die Regel ist nur mit synthetischen Fällen geprüft. Die
  Grenzen stehen in `Config` und lassen sich am nächsten Spiel nachmessen.
- [Angriffsbeginn bei Ballgewinn in der eigenen Hälfte vor der Mittellinie] → d wird leicht
  unterschätzt, das macht eher zu viele Konter. Das ist unkritisch, die Zellen sind prüfbar.
