# Proposal

## Why

Gast #73 spielt Rechtsaußen auf der fernen Seite und zeigt der Kamera fast immer Brust oder
Seite. In 84 Ausschnitten seines Wegs fand die Texterkennung keine einzige Nummer. Der Weg
wird erkannt, bekommt aber nie eine Nummer. Laut Spielbericht hat #73 ein Tor geworfen
(00:59, im Video bei 68,3 s).

## What Changes

- **Bericht-Anker:** `hb players` liest `goals.json` eines früheren Laufs: Torschütze laut
  Bericht und Wurfzeitpunkt. Ein Anker wird gesetzt, wenn in den 3 s vor dem Wurf zwei
  Bedingungen gelten:
  - Die Nummer steht auf keinem Weg.
  - Genau ein Feldspieler der Mannschaft ist ohne Nummer. Er muss mindestens die Hälfte
    des Fensters im Bild sein und zu 80 % ohne Nummer.

  Dieser Weg bekommt dann dort Anker-Lesungen (alle 0,5 s, p = 0,99). Danach läuft die
  globale Zuordnung erneut und trägt die Nummer über das Aussehen weiter.
- Eine Nummer, die nur aus Ankern stammt, geht ohne eigene Lesung nur an deutlich ähnlich
  aussehende Stücke. Sie nimmt nicht an der Ausschluss-Zuordnung teil, sonst sammelte die
  immer freie Nummer alle offenen Stücke der Mannschaft. Ein erster Versuch ohne diese
  Grenze gab der 73 20 Wege mit 18 Sprüngen.
- Je Tor meldet `hb players`, ob ein Anker gesetzt wurde oder warum nicht.

## Capabilities

### New Capabilities
(keine)

### Modified Capabilities
- `player-identity`: Nummern aus dem Spielbericht als Anker.

## Impact

- `internal/identity/anchors.go` (neu), `internal/players/anchors.go` (neu), Aufruf in
  `players.go`.
- Reihenfolge: Anker brauchen `goals.json`, das erst nach `hb players` entsteht. Wirksam
  sind sie beim zweiten Lauf von `hb players`, danach `hb goals`, `hb phases`, `hb stats`
  und `hb scenes` erneut ausführen.
