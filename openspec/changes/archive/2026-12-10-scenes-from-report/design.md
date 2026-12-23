# Design

## Context

Bestand (siehe proposal.md):
- `internal/events` lädt `events.csv` und `match.json` (`events.LoadMatch`). Ereignisse haben eine Spielsekunde, die über beide Halbzeiten läuft.
- `internal/boardtime` liefert aus `scoreboard.csv` bestätigte Spielstände, Standwechsel und Uhr-Anker (`ClockAnchors`). `ToVideoNear` rechnet eine Spielsekunde in Videozeit um und meldet, wie weit der Anker entfernt ist.
- `internal/goals` schreibt `goals.json`: je Tor im Bereich das Fenster des Tafelwechsels (`board_after_s`, `board_before_s`, -1 wenn nicht gefunden), den Wurfmoment `goal_s` (-1 unbekannt) und den Weg des Berichtsschützen (`report_track`).
- Im Testlauf deckt die Tafel 0–257 s Video ab (Spieluhr bis 4:01). Im Bereich 0–300 s liegen vier Tore, keine Strafe und keine Auszeit.

## Goals / Non-Goals

**Goals:**
- Reine Funktion `scenes.Build(Input) []Scene` ohne Dateizugriff und ohne OpenCV, damit alle Regeln mit künstlichen Daten testbar sind.
- Ein dünner Befehl, der die Dateien lädt, `Build` aufruft und `scenes.json` schreibt.

**Non-Goals:**
- Keine Szenen aus Tracking oder Ballbesitz (Angriffe, Würfe, Konter). Das kommt in späteren Stufen.
- Keine Korrekturdatei. `korrekturen.json` und der Status „bestätigt“ kommen mit dem Viewer.
- Kein Clip-Export.

## Decisions

**Dateiname und Schlüssel auf Englisch (`scenes.json`, `start_s`, …), Werte auf Deutsch (`tor`, `ueberzahl`).**
Das folgt den bestehenden Dateien (`goals.json` mit `game_time`, `side: heim`). Der Entwurf
zeigte `szenen.json` mit deutschen Schlüsseln. Das war nur zur Veranschaulichung gedacht.

**Tore zuerst aus `goals.json`, sonst aus der Spieluhr.**
`goals.json` hat den Tafelwechsel schon gegen die Torfolge geprüft. Das ist genauer als die Uhr,
die bei Unterbrechungen springt. Zuordnung über die Berichtsnummer (`seq`).
- Wurfmoment bekannt: `anchor = goal_s`, Bereich `[anchor − 8 s, anchor + 3 s]`.
- Nur der Tafelwechsel ist bekannt: Bereich = Fenster aus `goals.json`, `anchor` = dessen Ende minus `BoardLagS`/2, auf das Fenster begrenzt.
- Ohne `goals.json`-Eintrag: `anchor` = Videozeit der Spielsekunde über die Uhr, Bereich `[anchor − 10 s, anchor + 2 s]`. Die Berichtszeit liegt beim Torjubel, also nach dem Wurf.

Alternative: alle Szenen nur aus der Uhr. Verworfen, weil die Uhr bei Toren mehrere Sekunden
neben dem Wurf liegen kann und der Tafelabgleich schon vorhanden ist.

**Sicherheit als feste Stufen statt Modell.**

| Fall | Quellen | Sicherheit |
|---|---|---|
| Tor, Tafelwechsel gefunden | bericht, tafel (+ video bei Wurfmoment) | 0,95 |
| Tor in `goals.json`, kein Tafelwechsel | bericht, uhr | 0,6 + Hinweis |
| Über die Uhr, Anker ≤ 30 s entfernt | bericht, uhr | 0,85 |
| Über die Uhr, Anker ≤ 120 s entfernt | bericht, uhr | 0,6 |
| Über die Uhr, weiter entfernt | bericht, uhr | 0,4 |

Prüfschwelle `ReviewBelow = 0,75`. Die Stufen sind nachvollziehbar und leicht später gegen
bestätigte Szenen zu eichen. Ein gelerntes Maß lohnt sich bei vier Toren nicht.

**Weitere Zeitbereiche über die Uhr:** 7m `[t − 8, t + 3]`, Strafe `[t − 10, t + 3]`.
Überzahl: von der Videozeit der Strafe bis zur Videozeit von Spielsekunde + 120. Den Endpunkt
bestimmt der Uhr-Anker nahe an Spielsekunde + 120, so dass Unterbrechungen dazwischen mitzählen.
Auszeit: Beginn = Videozeit der Spielsekunde. Ende = erster bestätigter Uhr-Anker mit
Spielsekunde > t, der später im Video liegt, minus der seitdem gelaufenen Uhrzeit. Ohne solchen
Anker Beginn + 60 s und Sicherheit der Uhr-Stufe.

**Bereich und Begrenzung:** Eine Szene entsteht, wenn `anchor_s` im Videobereich des Runs liegt.
`start_s` und `end_s` werden auf den Bereich begrenzt. Bei einer Überzahl, deren Ende außerhalb
liegt, kommt ein Hinweis dazu.

**Uhr-Anker auf Stimmigkeit prüfen.** Beim ersten Lauf am Testspiel bestätigten sich zwei
fehlgelesene Uhrwerte gegenseitig (482 und 485 s Spielzeit bei 14 und 17 s Video). Dadurch
landeten Ereignisse ab 08:16 im Bereich 0–300 s (10 statt 4 Szenen). Ein Anker zählt deshalb nur,
wenn im Umkreis von ±20 s Video mindestens drei Anker und mindestens die Hälfte aller Anker
denselben Versatz Video − Spielzeit (±2 s) haben. Unterbrechungen ändern den Versatz nur
stufenweise, dazwischen tragen beide Seiten genug Anker. Verworfen: Anker mit höherer
Mindestsicherheit. Die Fehllesungen hatten Sicherheiten von 0,12–0,20, genau wie viele richtige Lesungen.

**Keine Namen:** Der Bericht enthält Namen (`Event.Name`). `Scene` hat dafür kein Feld.
Ein Test prüft, dass kein Name aus den Testdaten im JSON landet.

## Risks / Trade-offs

- [Uhr-Extrapolation über Unterbrechungen] → Sicherheit fällt mit dem Abstand zum Anker, `needs_review` ab 0,75.
- [Testlauf enthält nur Tore] → Strafen, Auszeiten und Überzahl werden mit künstlichen Uhr-Ankern in Unit-Tests abgedeckt. Ein längerer Lauf folgt mit der nächsten Analyse über die ganze Halbzeit.
- [Halbzeit-Grenze: die Spielsekunde des Berichts läuft über beide Halbzeiten] → Läuft auch die Tafel in der 2. HZ ab 25:00 weiter, passt das ohne Sonderbehandlung. Ob sie bei 0:00 neu beginnt, ist mit dem Testlauf (nur 1. HZ) nicht prüfbar. Bis dahin bleibt die Umrechnung unverändert. Die Abweichung zeigt sich dann als „außerhalb des Bereichs“ in der Zusammenfassung.
