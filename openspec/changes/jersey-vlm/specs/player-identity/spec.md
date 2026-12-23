# Spec Delta

## ADDED Requirements

### Requirement: Nummernleser über ein Sprachmodell mit Bildverständnis
Das System SHALL, wenn eine Gegenstelle konfiguriert ist, Rückennummern zusätzlich von einem
Sprachmodell mit Bildverständnis lesen lassen: auf Farbausschnitten der ganzen Person, mit dem
Kader der Mannschaft, deren Trikotfarbe die Erkennung zeigt, und mit der Anweisung, bei nicht
sichtbarer Nummer „keine“ zu antworten. Die Lesung SHALL mit einer am Prüfsatz kalibrierten
Wahrscheinlichkeit in die Zuordnung der Nummern eingehen.

#### Scenario: Antwort außerhalb des Kaders
- **WHEN** das Modell eine Nummer nennt, die nicht im Kader der Mannschaft steht, oder Text statt einer Nummer
- **THEN** zählt die Antwort als „keine Lesung“

#### Scenario: Run ohne Farbausschnitte
- **WHEN** der Run aus einer Version ohne Farbausschnitte stammt
- **THEN** läuft `hb players` ohne den dritten Leser und sagt, dass `hb detect` neu laufen muss, um ihn zu nutzen

### Requirement: Dritter Leser ist optional
Ohne konfigurierte Gegenstelle SHALL das System Rückennummern wie bisher bestimmen.

#### Scenario: Keine Gegenstelle
- **WHEN** `hb players` ohne Gegenstelle läuft
- **THEN** entstehen dieselben Nummern wie ohne diese Änderung, und der Lauf meldet, dass der dritte Leser aus ist

### Requirement: Nur lokale Gegenstelle für Personenausschnitte
Das System SHALL Personenausschnitte nur an Gegenstellen auf diesem Rechner oder im eigenen Netz
senden (Loopback, private Adressbereiche, `.local`-Namen) und jede andere Adresse ablehnen, bevor
ein Ausschnitt gesendet wird. Ein Zugangs-Token SHALL nicht über die Befehlszeile übergeben werden.

#### Scenario: Öffentliche Adresse
- **WHEN** als Gegenstelle eine öffentliche Adresse angegeben ist
- **THEN** bricht `hb players` vor dem ersten Ausschnitt mit einer Fehlermeldung ab

### Requirement: Rechenzeit des dritten Lesers begrenzt
Das System SHALL das Modell je Wegstück nur für eine begrenzte Zahl von Ausschnitten fragen
(Vorgabe 3, nur Ausschnitte, in denen ein Ziffernleser Ziffern sieht) und die Zahl der Anfragen
und ihre Rechenzeit im Lauf melden.

#### Scenario: Langes Wegstück
- **WHEN** ein Wegstück hundert Ausschnitte mit Ziffern hat
- **THEN** werden höchstens so viele gefragt, wie die Obergrenze erlaubt, die größten zuerst
