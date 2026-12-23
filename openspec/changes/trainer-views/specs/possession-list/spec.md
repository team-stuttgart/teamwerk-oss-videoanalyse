# Spec Delta

## ADDED Requirements

### Requirement: Eine Zeile je Angriff
Der Reiter SZENEN SHALL standardmäßig je Angriff eine Zeile zeigen: Spielzeit, Team, Dauer und ein
Ergebnis-Abzeichen. Das Ergebnis SHALL Tor, 7m, 2 min sein, wenn der Angriff es hat; bei „ohne Tor“
die Fehlerart des Ballverlusts im Angriff (Fehlwurf, Techn. Fehler, Stürmerfoul), „Ballverlust“ bei
einem Ballverlust ohne Fehlerart, sonst „ohne Tor“.

#### Scenario: Angriff mit Ballverlust
- **WHEN** ein Angriff Heim ohne Tor einen als Technischer Fehler markierten Ballverlust enthält
- **THEN** trägt seine Zeile das Abzeichen „TECHN. FEHLER“

#### Scenario: Ballverlust ohne Fehlerart
- **WHEN** ein Angriff Gast ohne Tor einen Ballverlust Gast ohne Fehlerart enthält
- **THEN** trägt seine Zeile das Abzeichen „BALLVERLUST“

### Requirement: Einzelszenen im Angriff
Einzelszenen, deren Moment im Angriff liegt, SHALL unter seiner Zeile aufklappbar stehen; der Angriff am
Abspielkopf SHALL aufgeklappt sein. Szenen außerhalb jedes Angriffs SHALL als eigene Zeilen in der
zeitlichen Reihenfolge stehen.

#### Scenario: Aufgeklappt am Abspielkopf
- **WHEN** der Abspielkopf in einem Angriff mit Kreuzen und Ballverlust steht
- **THEN** stehen Kreuzen und Ballverlust eingerückt unter der Angriffszeile

#### Scenario: Strafe außerhalb
- **WHEN** eine Strafe zwischen zwei Angriffen liegt
- **THEN** steht sie als eigene Zeile zwischen den beiden Angriffszeilen

### Requirement: Filter und alle Szenen
Ein Umschalter SHALL zwischen „nach Angriffen“ und „alle Szenen“ (bisherige Liste) wechseln. Filter
nach Team und Ergebnis SHALL die Angriffszeilen einschränken; die Filter nach Szenenart und „Prüfen“
SHALL wie bisher gelten. J/K SHALL in der Ansicht nach Angriffen von Angriff zu Angriff springen.

#### Scenario: Nur Heim mit Tor
- **WHEN** der Nutzer Team Heim und Ergebnis Tor wählt
- **THEN** zeigt die Liste nur Angriffe von Heim mit Tor, und K springt zum nächsten davon
