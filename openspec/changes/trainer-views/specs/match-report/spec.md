# Spec Delta

## ADDED Requirements

### Requirement: Auswertung in voller Breite
Der Viewer SHALL eine Ansicht AUSWERTUNG bieten, die statt des Videos die ganze Fläche links der
Seitenleiste nutzt, mit den Reitern Kurzbericht, Würfe, Spieler, Matrix. Ein Klick auf eine Zahl oder
einen Knopf „Szenen“ SHALL die Szenenliste auf diese Szenen beschränken und zum Video zurückkehren.
Alle Zeiten der Ansicht SHALL Spielzeit sein.

#### Scenario: Von der Zahl zur Szene
- **WHEN** der Nutzer im Kurzbericht bei „Techn. Fehler“ von Heim auf die Zahl klickt
- **THEN** zeigt der Viewer das Video und die Liste nur diese Ballverluste

### Requirement: Kurzbericht
Der Kurzbericht SHALL je Team nebeneinander zeigen: Tore, Angriffseffizienz (Tore je Angriff),
Wurfquote (Tore je Wurf), Ballverluste ohne Wurf, Gegenstoß-Tore, Torhüter (Würfe ohne Tor je Wurf
des Gegners), 7m (verwandelt/versucht), Überzahl (Tore je Angriff). Fehlen markierte Fehlwürfe, SHALL
statt Wurfquote und Torhüter „–“ mit dem Hinweis stehen, wie man sie erfasst. Die bessere Seite einer
Kennzahl SHALL farbig markiert sein.

#### Scenario: 19.12.
- **WHEN** der Nutzer die Auswertung des Spiels vom 19.12. öffnet
- **THEN** steht bei Tore „25 : 29“

#### Scenario: Ohne markierte Fehlwürfe
- **WHEN** kein Ballverlust als Fehlwurf markiert ist
- **THEN** steht bei Wurfquote „–“ mit dem Hinweis auf die Taste W

### Requirement: Auffälligkeiten und Abschnitte
Unter den Kennzahlen SHALL der Kurzbericht bis zu drei Auffälligkeiten nennen, jede mit einem Knopf zu
ihren Szenen, und die Tore je 10 Minuten Spielzeit beider Teams.

#### Scenario: Abschnitte
- **WHEN** die Halbzeit 25 Minuten dauert
- **THEN** sind die Abschnitte 0–10, 10–20, 20–30, 30–40, 40–50 Minuten Spielzeit

### Requirement: Würfe nach Position
Der Reiter Würfe SHALL ein Spielfeld mit den Wurfzonen zeigen, je Zone Tore/Würfe und Quote mit
Ampelfarbe (ab 60 % grün, ab 40 % gelb, sonst rot), eine Tabelle mit dem Gegner zum Vergleich und die
Gegentore des eigenen Torhüters je Torecke. Ein Klick auf eine Zone SHALL ihre Szenen zeigen.

#### Scenario: Zone anklicken
- **WHEN** der Nutzer auf die Zone Rückraum Mitte klickt
- **THEN** zeigt die Liste die Tore und Fehlwürfe aus Rückraum Mitte

### Requirement: Spieler-Tabelle
Der Reiter Spieler SHALL je Rückennummer eines Teams zeigen: Tore/Würfe, Quote, 7m, technische Fehler,
2 min, km, mit einem Knopf zu seinen Szenen. Es SHALL nur Nummern, keine Namen geben.

#### Scenario: Szenen eines Spielers
- **WHEN** der Nutzer bei #34 Heim auf „Szenen“ klickt
- **THEN** zeigt die Liste nur Szenen mit #34 Heim
