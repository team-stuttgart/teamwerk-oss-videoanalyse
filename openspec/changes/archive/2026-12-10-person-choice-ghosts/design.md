# Design

## Context

Messung an den 123 Wegen des Testlaufs (0–300 s):

| Art | Wege | Entscheidung |
|---|---|---|
| unter 1,5 s, auf einer anderen Person | 11 | Doppel, weg |
| unter 1,5 s, ohne Vorgänger und Nachfolger | 9 | Blitz, weg |
| unter 1,5 s, nur Vorgänger oder Nachfolger | 4 | An- oder Auslauf, weg |
| unter 1,5 s, Vorgänger und Nachfolger | 3 | Brücke, bleibt |
| stehend an der Seitenlinie | 2 | Erwachsene, weg |

## Decisions

- **Brücken bleiben:** Ein Spieler darf bei einer Kreuzung nicht verschwinden. Ein kurzer Weg
  zwischen zwei anderen ist ein Stück dieses Spielers.
- **Lange Doppel bleiben:** Rund die Hälfte der nahen gleichfarbigen Paare sind zwei echte
  Messungen 10–15 px auseinander. Das kann ein Doppelkasten sein, aber auch Körperkontakt.
  Ohne sicheres Merkmal würde Löschen Spieler bei Kreuzungen verschwinden lassen.
- **Laufweg über die Identität:** Die Track-Nummer wechselt bei Übergaben. Die Nummer ist
  die Person. Gegen falsche Lesungen schützt die Geschwindigkeitsgrenze, wie bei der
  Kontinuität der Identität (9 m/s + 1 m).
- **Klick:** Das Körperrechteck der Verdeckung, um 6/8 px erweitert, dient als Trefferfläche.
  Bei Überlappung gilt die vorderste Person.

## Ergebnis

| | vorher | nachher |
|---|---|---|
| Wege | 123 | 98 |
| Feldspieler-Positionen mit Nummer | 85,4 % | 86,6 % |
| Handbeschriftung Prüfsatz richtig / falsch | 115 / 1 | 115 / 1 |
| Holdout richtig / falsch | 51 / 1 | 51 / 1 |
| Identitätssprünge in 300 s | 89 | 88 |
| Nummern gehalten | – | 764 Positionen |

## Risks / Trade-offs

- [Rückennummer von der fernen Seite nicht lesbar, z. B. Gast #73 auf Rechtsaußen] → Bleibt
  offen. Als Weg wird ein Anker aus dem Spielbericht vorgeschlagen (Torschütze zur Torzeit).
