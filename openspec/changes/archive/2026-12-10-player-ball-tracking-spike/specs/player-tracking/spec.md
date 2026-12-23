# Spec Delta

## Purpose

Bestimmt für jeden Frame einer kalibrierten Aufnahme die Positionen aller sichtbaren Spieler, Torhüter und Schiedsrichter auf dem Feld (Meter), verkettet sie zu Wegen und ordnet jedem Weg Rolle und Rückennummer zu, mit Korrektur durch den Nutzer.

## ADDED Requirements

### Requirement: Personen je Frame erkennen und auf das Feld abbilden
Das System SHALL in jedem Frame des Videobereichs, dessen Kameraausrichtung den Status `ok` oder `interpoliert` hat, Personen erkennen und je Person den Fußpunkt im Bild sowie dessen Position auf dem Hallenboden in Feldkoordinaten (Meter) bestimmen. Personen, deren Position mehr als 1 m außerhalb des Spielfelds liegt (Bank, Tribüne, Zuschauer), SHALL das System verwerfen. Für Frames mit Status `fehlgeschlagen` SHALL das System keine Feldpositionen ausgeben und den Frame als nicht gemessen kennzeichnen. Die Ergebnisse SHALL im Run-Verzeichnis gespeichert werden, sodass Verfolgung und Analysen ohne erneute Erkennung laufen.

#### Scenario: Spieler auf dem Feld
- **WHEN** in einem `ok`-Frame ein Spieler im Torraum steht
- **THEN** enthält das Ergebnis eine Person mit Fußpunkt und Feldposition innerhalb des Torraums

#### Scenario: Person auf der Bank
- **WHEN** eine Person auf der Auswechselbank sitzt
- **THEN** ist sie im Ergebnis nicht als Person auf dem Feld enthalten

#### Scenario: Frame ohne Kameraausrichtung
- **WHEN** ein Frame den Status `fehlgeschlagen` hat
- **THEN** enthält das Ergebnis für diesen Frame keine Feldpositionen, und der Frame ist als nicht gemessen gekennzeichnet

#### Scenario: Erneuter Lauf ohne Erkennung
- **WHEN** die Erkennung für den Run bereits gelaufen ist und der Nutzer nur Verfolgung oder Analysen neu startet
- **THEN** verwendet das System die gespeicherten Erkennungen und erkennt nicht erneut

### Requirement: Wege über die Zeit
Das System SHALL die Personen über die Frames zu Wegen verketten, wobei jeder Weg eine Kennung und je Frame höchstens eine Feldposition hat. Die Verkettung SHALL in Feldkoordinaten erfolgen, sodass Kameraschwenks die Zuordnung nicht stören. Verschwindet eine Person kurz (Verdeckung, Bildrand) und taucht innerhalb von 2 s nahe der erwarteten Position wieder auf, SHALL das System den Weg fortsetzen. Länger nicht sichtbare Personen SHALL das System als Lücke im Weg kennzeichnen statt Positionen zu erfinden.

#### Scenario: Kameraschwenk
- **WHEN** die Kamera schwenkt, während ein Spieler stillsteht
- **THEN** bleibt der Weg des Spielers durchgehend, und seine Feldposition ändert sich um höchstens 0,3 m

#### Scenario: Kurze Verdeckung
- **WHEN** ein Spieler für 1 s hinter einem anderen verschwindet und danach wieder sichtbar ist
- **THEN** setzt das System seinen bisherigen Weg fort

#### Scenario: Spieler verlässt den Bildausschnitt
- **WHEN** ein Spieler den Bildausschnitt für 10 s verlässt
- **THEN** enthält sein Weg für diese Zeit keine Positionen und ist als Lücke gekennzeichnet

### Requirement: Rolle je Weg
Das System SHALL jedem Weg eine Rolle zuordnen: Heim, Gast, Torhüter Heim, Torhüter Gast, Schiedsrichter oder unbekannt. Grundlage sind die Trikotfarben, die das System aus dem Material selbst gruppiert; der Nutzer SHALL die Gruppen einmal je Video den Rollen zuordnen. Die Rolle SHALL über den ganzen Weg einheitlich sein.

#### Scenario: Zwei Mannschaften
- **WHEN** der Nutzer die Farbgruppen den Rollen zugeordnet hat
- **THEN** trägt jeder Weg eines Feldspielers die Rolle seiner Mannschaft, und Schiedsrichter sind keiner Mannschaft zugeordnet

### Requirement: Rückennummer je Weg
Das System SHALL die Rückennummer eines Wegs aus den Frames bestimmen, in denen sie lesbar ist, und je Weg die Nummer mit einer Sicherheit angeben. Ist keine Nummer lesbar, SHALL der Weg die Nummer „unbekannt“ tragen. Innerhalb einer Mannschaft SHALL das System melden, wenn zwei gleichzeitig sichtbare Wege dieselbe Nummer tragen.

#### Scenario: Lesbare Nummer
- **WHEN** ein Spieler in mehreren Frames mit dem Rücken zur Kamera steht und die Nummer lesbar ist
- **THEN** trägt sein Weg diese Nummer mit hoher Sicherheit

#### Scenario: Doppelte Nummer
- **WHEN** zwei gleichzeitig sichtbare Wege derselben Mannschaft dieselbe Nummer tragen
- **THEN** meldet das System den Konflikt mit beiden Wegen und dem Zeitpunkt

### Requirement: Korrektur durch den Nutzer
Das System SHALL ein Prüfwerkzeug bereitstellen, das Video mit eingeblendeten Wegen (Kennung, Rolle, Nummer) zeigt und in dem der Nutzer die Nummer und Rolle eines Wegs setzen, zwei Wege zu einem Spieler zusammenführen und einen Weg an einem Frame trennen kann. Korrekturen SHALL getrennt von den automatischen Ergebnissen gespeichert werden und bei einer erneuten automatischen Verfolgung erhalten bleiben, soweit die betroffenen Wege noch existieren; nicht mehr anwendbare Korrekturen SHALL das System melden.

#### Scenario: Wege zusammenführen
- **WHEN** der Nutzer zwei Wege mit derselben Nummer zusammenführt
- **THEN** erscheinen sie in Analysen als ein Spieler

#### Scenario: Verwechslung trennen
- **WHEN** zwei Spieler sich kreuzen und das System ihre Wege vertauscht hat und der Nutzer einen Weg am Kreuzungsframe trennt
- **THEN** entstehen zwei Wege, denen der Nutzer jeweils die richtige Nummer geben kann

#### Scenario: Korrekturen nach erneuter Verfolgung
- **WHEN** die automatische Verfolgung mit geänderten Einstellungen erneut läuft
- **THEN** wendet das System die gespeicherten Korrekturen wieder an und meldet die, die sich keinem Weg mehr zuordnen lassen

### Requirement: Genauigkeit am Testvideo
Das System SHALL am Testvideo (Ausschnitt 0–600 s) in zufällig gewählten `ok`-Frames mindestens 90 % der Feldspieler auf dem sichtbaren Spielfeld erkennen, und die Feldpositionen SHALL im Mittel höchstens 0,5 m von einem vom Nutzer geklickten Fußpunkt abweichen. Die Zahl der Verwechslungen (Weg wechselt auf eine andere Person) SHALL je Minute angegeben werden.

#### Scenario: Stichprobe
- **WHEN** der Nutzer in 20 zufällig gewählten `ok`-Frames fehlende Spieler markiert und je Frame zwei Fußpunkte klickt
- **THEN** meldet das System Erkennungsrate und mittlere Positionsabweichung, und beide erfüllen die Schwellen oder die Bewertung nennt die Ursache
