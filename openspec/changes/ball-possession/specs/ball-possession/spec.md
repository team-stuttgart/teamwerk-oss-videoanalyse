# Spec Delta

## Purpose

Bestimmt für jede Sekunde des laufenden Spiels, wo der Ball ist – bei welchem Spieler oder
frei an welcher Stelle – und misst das gegen eine Handbeschriftung, auch wenn der Ball selbst
im Bild kaum zu erkennen ist.

## ADDED Requirements

### Requirement: Wahrheit per Klick
Das System SHALL ein Werkzeug bereitstellen, mit dem der Nutzer für einen Videobereich in
Schritten von 1 s festlegt: Ballhalter (Spieler, per Klick auf ihn), freier Ball (Bildpunkt),
Pause (Spiel unterbrochen) oder unklar. Der Nutzer SHALL vor- und zurückblättern, Einzelframes
ansehen und kurze Abschnitte abspielen können. Jede Eingabe SHALL sofort gespeichert werden,
sodass ein abgebrochener Durchgang fortgesetzt werden kann.

#### Scenario: Ballhalter festlegen
- **WHEN** der Nutzer in Sekunde t auf einen Spieler klickt
- **THEN** speichert das System für t den Zustand „Ballhalter“ mit dem Weg des Spielers und dem Bildpunkt

#### Scenario: Fortsetzen
- **WHEN** der Nutzer das Werkzeug schließt und erneut öffnet
- **THEN** sind alle bisherigen Eingaben vorhanden und das Werkzeug beginnt bei der ersten unbeschrifteten Sekunde

### Requirement: Ballort je Sekunde
Das System SHALL für jede Sekunde eines Videobereichs einen Ballort ausgeben: Ballhalter
(Weg), freier Ball (Feldposition) oder Pause. Spielunterbrechungen SHALL es aus der
Anzeigetafel (Spieluhr steht) erkennen.

#### Scenario: Anwurf nach Tor
- **WHEN** nach einem Tor der Anwurf in der Mitte ausgeführt wird
- **THEN** ist der Ball beim Anwerfer am Mittelpunkt

#### Scenario: Auszeit
- **WHEN** die Spieluhr steht
- **THEN** gibt das System für diese Sekunden „Pause“ aus

### Requirement: Qualität am Testausschnitt
Das System SHALL am Testausschnitt gegen die Wahrheit melden, in welchem Anteil der
Spielsekunden (Wahrheit nicht „Pause“, nicht „unklar“) der Ballort richtig ist: richtiger
Ballhalter, oder bei freiem Ball höchstens 2 m daneben. Ziel: mindestens 90 %.

#### Scenario: Vergleichsbericht
- **WHEN** die Messung für alle Varianten gelaufen ist
- **THEN** enthält der README-Abschnitt „Ergebnis Ballbesitz“ je Variante den Anteil richtiger Spielsekunden, die Erkennung von Pausen und die Rechenzeit
