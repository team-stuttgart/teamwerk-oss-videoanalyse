# Tasks

## 1. Wahrheit

- [x] 1.1 `hb possession-label --run DIR --start S --end S`: Fenster, Eingaben wie in `design.md`, sofortiges Speichern, Fortsetzen; Abschnitt im README. Prüfen: Test der Dateilogik (Schreiben, Fortsetzen, Zuordnung Klick → nächster Weg) mit synthetischem Run; Fenster einmal am Testvideo geöffnet.
- [x] 1.2 Nutzer beschriftet 60–180 s; Kopie nach `runs/leonberg-2026-09-20-h1/possession_gt.csv`. Prüfen: 120 Sekunden beschriftet.

## 2. Messung

- [ ] 2.1 Messwerkzeug (Paket + `hb possession-eval` oder Ausgabe in `hb ball`): Anteil richtiger Spielsekunden, Pausen, Rechenzeit. Prüfen: Test mit synthetischer Wahrheit und Variante ergibt die erwarteten Zahlen.

## 3. Varianten

- [ ] 3.1 Variante A (Regeln). Prüfen: Ergebnis 60–120 s (Einstellung) und 120–180 s (Prüfung).
- [ ] 3.2 Variante B (+ Netz-Kandidaten, Anwürfe). Prüfen: wie 3.1.
- [ ] 3.3 Variante C (+ Ton). Prüfen: wie 3.1; Ton-Ereignisse an 20 Stellen von Hand gegengeprüft.
- [ ] 3.4 Variante D (Viterbi über alles, Pausen aus der Anzeigetafel). Prüfen: wie 3.1; Test mit synthetischen Wegen (Pass, Gegenstoß, Auszeit).

## 4. Ergebnis

- [ ] 4.1 Beste Variante in `hb ball` (`possession.csv`); README-Abschnitt „Ergebnis Ballbesitz“ mit allen Varianten. Prüfen: ≥ 90 % auf 120–180 s oder begründete Abweichung im README.
- [ ] 4.2 `ball-detection-spike`: Ergebnis (0 Treffer der fertigen Modelle, eigener Klassifikator) in README/design nachtragen, Aufgaben abhaken bzw. als entfallen begründen, auf diese Change verweisen. Prüfen: `openspec validate ball-detection-spike`.
