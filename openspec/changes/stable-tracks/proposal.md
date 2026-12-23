# Proposal

## Why

Im Viewer tauchen Spieler-Ringe auf und verschwinden wieder („Geisterspieler“), z. B. am 19.12. gegen Friedingen in Minute 8. Die Prüfung von `tracks.csv` zeigt: 6343 Weg-Stücke von höchstens 0,5 s im ganzen Spiel (etwa 108 je Minute), 98 % ohne Nummer, 81 % auf echten Erkennungen. Ursache sind zwei Wege derselben Person, die sich unter der Obergrenze von 6 Feldspielern je Team Bild für Bild abwechseln (1669 Wechsel), und kurze Stücke aus reinen Schätzungen an Stellen, an denen niemand steht. Der Viewer zeichnet jede Zeile ungefiltert.

## What Changes

- `hb players` führt Wege derselben Rolle zusammen, die sich nie gleichzeitig zeigen, sich abwechseln und räumlich nahtlos ineinander übergehen, bevor die Obergrenze je Bild greift.
- Die Obergrenze je Bild hält auch Wege ohne Nummer stabil: Wer im vorigen Bild einen Platz hatte, behält ihn gegen einen gleichrangigen anderen Weg.
- `hb players` verwirft Weg-Stücke unter 0,5 s ohne Nummer, die nur aus geschätzten Positionen bestehen.
- `hb inspect --flicker` meldet die Zahl kurzer Stücke und der Hin-und-her-Wechsel, damit sich die Wirkung messen lässt.
- Der Viewer zeigt Wege ohne Nummer erst, wenn sie mindestens 0,5 s bestehen, und hält einen Ring über Lücken bis 0,5 s an der geschätzten Stelle, statt ihn ausgehen zu lassen.

## Capabilities

### New Capabilities

### Modified Capabilities
- `player-tracking`: neue Anforderungen „Abwechselnde Wege zusammenführen“, „Plätze je Bild stabil vergeben“, „Kurze Schätz-Stücke verwerfen“, „Flackern messen“.
- `player-overlay`: neue Anforderung „Ruhige Ringe“ (Mindestdauer für Wege ohne Nummer, kurze Lücken überbrücken).

## Impact

- `crates/players` (Zusammenführen vor `cap_identified`, Rangfolge in `cap_identified`, Ghost-Regeln in `ghosts.rs`), `crates/trackviz` bzw. `hb inspect` (Kennzahlen).
- `spielwerk/src/tracks.rs`, `spielwerk/src/overlay.rs` (Anzeige-Filter, Lückenbrücke).
- Bestehende Runs: Der Viewer-Teil wirkt sofort; der Tracking-Teil erst nach neuem `hb players` (etwa 45 min je Spiel; mit `HB_READINGS` schneller).
- Statistiken, die Positionen nutzen (Rückzug, Angriffsphasen), sehen weniger Bruchstücke; Szenen müssen danach mit `hb scenes` neu gebaut werden.
