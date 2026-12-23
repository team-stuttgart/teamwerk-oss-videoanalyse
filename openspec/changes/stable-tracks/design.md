# Design

## Context

Befund am 19.12. (Friedingen), Bild 15 539: Gast #15 und ein Mitspieler stehen hintereinander, die
Erkennung liefert oft einen gemeinsamen Kasten. Der verdeckte Spieler hat zwei Wege (161, 248). Beide
ohne Nummer; `cap_identified` sortiert Anonyme nach „gemessen vor geschätzt“ und Länge, „behalten aus
dem Vorbild“ gilt nur für identifizierte. Wer im Bild gemessen ist, gewinnt – also wechseln die Wege.
Weg 161 zerfällt in über 30 Stücke; manche sind reine Schätzungen bis hinter die Torlinie.

## Decisions

### D1 Zusammenführen vor der Obergrenze
Nach `fill_gaps`/`drop_ghost_points` und den Nummern, vor `cap_identified`: Paare gleicher Rolle mit
verschränkten Stücken suchen (Übergänge ≤ 0,5 s, erreichbar mit 9 m/s + 1 m, keine Überlappung im
selben Bild, keine widersprüchlichen Nummern). Der längere Weg übernimmt die Punkte des kürzeren; die
Lücken bis 0,5 s füllt dieselbe Interpolation wie `fill_gaps`. Wiederholen, bis nichts mehr passt
(Ketten aus drei Wegen). Alternative „im MOT-Tracker verhindern“: mehr Wirkung, aber höheres Risiko
für Identitätswechsel; später möglich.

### D2 Haltebonus auch für Anonyme
In `cap_identified` gilt „kept“ für jeden Weg, der im Vorbild einen Platz hatte. Identifizierte:
gemessen vor Inhaber. Anonyme in Stufen: 0 gemessener Inhaber oder geschätzter Inhaber mit einem
gemessenen Neuling ≤ 2 m daneben (SAME_PERSON_M, wohl dieselbe Person); 1 geschätzter Inhaber oder
Neuling, der schon HOLD_S = 0,5 s am Stück gemessen ist; 2 junge Neulinge. Damit entscheidet nicht
mehr das Messrauschen, und ein echter neuer Spieler erscheint höchstens 0,5 s später.

Messung (19.12., Kopie, gleiche Lesungen, ohne Gegenprobe): nur „Inhaber zuerst“ innerhalb der
Klasse ließ 2887 kurze Stücke / 857 Wechsel; Inhaber stets vor Gemessenen 980 / 96, verlor aber
1,9 % der gemessenen Positionen (auch echte Spieler); die Stufen geben 1039 / 105 bei 1,7 %, davon
fast alles in anonymen Stücken unter 10 s.

### D3 Kurze Schätz-Stücke
Neue Regel in `ghosts.rs` nach der Obergrenze: Stücke ohne Nummer < 0,5 s, die nur geschätzt sind,
fallen weg. Gemessene kurze Stücke bleiben (es ist eine Person), sie sind nach D1 seltener.

### D4 Viewer-Filter unabhängig vom Neuberechnen
`Tracks::load` berechnet je Weg die zusammenhängenden Stücke; Stücke ohne Nummer < 0,5 s werden
nicht gezeichnet, Lücken ≤ 0,5 s mit linear interpolierter Feldposition gefüllt (projiziert mit der
Kamera des Bildes, Fußversatz wie bisher). Wirkt sofort auf alle Runs, ändert keine Dateien.

### D5 Messung
`hb inspect --flicker` bekommt zwei Zeilen: kurze Stücke nach Nummer/Status und Hin-und-her-Wechsel
(kurzes Stück, das ≤ 3 Bilder nach dem Ende eines anderen Wegs derselben Rolle ≤ 3 m entfernt beginnt).
Abnahme: ganzes Spiel 19.12. vorher/nachher, dazu der Anteil Positionen mit Nummer (darf nicht sinken).

## Risks / Trade-offs

- Falsches Zusammenführen zweier Personen → Nummer springt. Gegenmittel: keine widersprüchlichen
  Nummern, Geschwindigkeitsgrenze, Hold-out-Prüfung (`HB_HOLDOUT`) vor/nach.
- Viewer-Filter versteckt einen echten, kurz sichtbaren Spieler ohne Nummer: bei 0,5 s vertretbar.
