# scene-list Specification

## Purpose
Erzeugt aus Spielbericht, Anzeigetafel und Torsuche eines Runs ohne Handarbeit eine Szenenliste
mit Videozeiten, damit Viewer, Filter und Clip-Export auf einer gemeinsamen Datei aufbauen können.

## Requirements

### Requirement: Szenenliste erzeugen
Das System SHALL mit `hb scenes --run <dir>` die Datei `scenes.json` im Run schreiben. Sie SHALL
`format_version`, den Videobereich des Runs (`range_s`) und eine Liste `scenes` enthalten. Die
Liste SHALL je Ereignis des Spielberichts, dessen Zeitpunkt im Videobereich liegt, eine Szene
enthalten, nach Startzeit sortiert und fortlaufend nummeriert (`id` ab 1). Der Befehl SHALL nur
Spielbericht (`events.csv`, `match.json`) und Anzeigetafel (`scoreboard.csv`) voraussetzen.
`goals.json` SHALL genutzt werden, wenn die Datei vorliegt.

#### Scenario: Tore im Testausschnitt
- **WHEN** `hb scenes` für einen Run mit Bericht, Tafel und `goals.json` läuft, in dessen Bereich vier Tore des Berichts fallen
- **THEN** enthält `scenes.json` genau vier Szenen der Art `tor` mit Spielzeit, Stand und Rückennummer des Schützen laut Bericht

#### Scenario: Ereignis außerhalb des Videobereichs
- **WHEN** ein Berichtsereignis in Videozeit umgerechnet vor dem Start oder nach dem Ende des Runs liegt
- **THEN** erzeugt das System dafür keine Szene und zählt es in der Zusammenfassung als „außerhalb des Bereichs“

#### Scenario: Fehlgelesene Spieluhr
- **WHEN** einzelne Uhrwerte der Tafel falsch gelesen sind und nicht zum Verlauf der übrigen Uhrwerte passen
- **THEN** verankert das System keine Ereignisse über diese Werte, und spätere Ereignisse landen nicht fälschlich im Bereich

#### Scenario: Fehlender Spielbericht
- **WHEN** `events.csv` oder `scoreboard.csv` im Run fehlt
- **THEN** bricht der Befehl mit einer verständlichen Fehlermeldung ab und schreibt keine `scenes.json`

### Requirement: Szenenarten und Zeitbereiche
Jede Szene SHALL eine Art (`kind`) haben: `tor` (Tor und 7m-Tor), `7m` (7m ohne Tor),
`strafe` (Zeitstrafe, Verwarnung, Disqualifikation), `auszeit` oder `ueberzahl`. Jede Szene SHALL
`start_s`, `end_s` und `anchor_s` in Videosekunden haben, mit `start_s ≤ anchor_s ≤ end_s`, alle
innerhalb des Videobereichs. Für jede Zeitstrafe SHALL zusätzlich eine Szene `ueberzahl` für die
Mannschaft ohne Strafe entstehen, die die zwei Minuten Spielzeit der Strafe in Videozeit abdeckt.
Eine Auszeit SHALL vom Anhalten bis zum Wiederanlaufen der Spieluhr reichen, wenn die Tafel das
zeigt.

#### Scenario: Zeitstrafe erzeugt zwei Szenen
- **WHEN** der Bericht eine Zeitstrafe der Gastmannschaft enthält und die Spieluhr für die folgenden zwei Spielminuten gelesen wurde
- **THEN** gibt es eine Szene `strafe` (Mannschaft `gast`) um den Zeitpunkt der Strafe und eine Szene `ueberzahl` (Mannschaft `heim`), die zur Videozeit der Strafe beginnt und zur Videozeit von Spielzeit + 2:00 endet

#### Scenario: Auszeit mit stehender Uhr
- **WHEN** der Bericht eine Auszeit bei Spielzeit 11:59 enthält und die Tafel nach 70 Videosekunden wieder eine laufende Uhr ab 11:59 zeigt
- **THEN** beginnt die Szene `auszeit` beim Anhalten der Uhr und endet nach etwa 70 Sekunden

#### Scenario: Tor mit Wurfmoment
- **WHEN** `goals.json` für ein Tor einen Wurfmoment enthält
- **THEN** liegt `anchor_s` der Szene auf dem Wurfmoment, und die Szene beginnt einige Sekunden davor

### Requirement: Quelle und Sicherheit
Jede Szene SHALL ihre Quellen nennen (`sources`, Teilmenge von `bericht`, `tafel`, `uhr`,
`video`), eine Sicherheit `confidence` zwischen 0 und 1 und `needs_review` (wahr, wenn die
Sicherheit unter der Prüfschwelle liegt). Ein Tor, dessen Standwechsel auf der Tafel gefunden
wurde, SHALL als sicher gelten (keine Prüfung). Passt die Torfolge des Berichts nicht zur Tafel
(kein Standwechsel gefunden), SHALL die Szene eine niedrigere Sicherheit, `needs_review` und
einen Hinweis (`note`) bekommen. Szenen, die nur über die Spieluhr verankert sind, SHALL umso
weniger sicher sein, je weiter der nächste gelesene Uhrwert in Spielzeit entfernt ist.

#### Scenario: Tor mit Tafelwechsel
- **WHEN** für ein Tor des Berichts der passende Standwechsel auf der Tafel gefunden wurde
- **THEN** enthält `sources` `bericht` und `tafel`, `confidence` ist mindestens 0,9 und `needs_review` ist falsch

#### Scenario: Tor ohne Tafelwechsel
- **WHEN** zu einem Tor des Berichts kein Standwechsel auf der Tafel gefunden wurde
- **THEN** ist `needs_review` wahr und `note` nennt den fehlenden Tafelwechsel

#### Scenario: Weit entfernter Uhr-Anker
- **WHEN** eine Strafe nur über einen Uhrwert verankert werden kann, der mehr als zwei Spielminuten entfernt ist
- **THEN** ist `needs_review` wahr

### Requirement: Beteiligte und Verweise ohne Namen
Szenen zu Toren, 7m und Strafen SHALL den Beteiligten mit Rückennummer und Rolle nennen
(`schuetze`, `werfer`, `bestraft`), bei Toren zusätzlich den Weg im Video, wenn die Torsuche ihn
gefunden hat. Jede Szene SHALL auf ihr Berichtsereignis (`refs.event_seq`) und, falls vorhanden,
auf das Tor in `goals.json` (`refs.goal_seq`) verweisen. Jede Szene SHALL einen kurzen Titel
haben (z. B. „Tor #8 · 2:1“). `scenes.json` SHALL keine Spielernamen enthalten.

#### Scenario: Keine Namen in der Szenenliste
- **WHEN** der Spielbericht Namen der Torschützen enthält
- **THEN** stehen in `scenes.json` nur Rückennummern und Mannschaften, keine Namen

### Requirement: Teil der Analysekette
`hb analyze` SHALL `scenes` als Schritt nach `goals` ausführen und den Schritt mit Begründung
überspringen, wenn Anzeigetafel oder Spielbericht im Run fehlen. Der Befehl SHALL eine
Zusammenfassung ausgeben: Szenen je Art, Zahl der zu prüfenden Szenen und Zahl der
Berichtsereignisse außerhalb des Bereichs.

#### Scenario: Analyse ohne Spielbericht
- **WHEN** `hb analyze` für einen Run ohne `events.csv` läuft
- **THEN** wird der Schritt `scenes` übersprungen und der Grund ausgegeben
