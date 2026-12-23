# Spec Delta

## MODIFIED Requirements

### Requirement: Videoeingabe mit Zeitbereich
Das System SHALL eine Videodatei oder mehrere Video-Teile in fester Reihenfolge (Capability `video-parts`) als Eingabe akzeptieren und optional auf einen Zeitbereich (Start und Ende in Sekunden) beschränken. Alle Ausgaben SHALL sich auf die Frame-Nummern und Zeitstempel des Originalvideos beziehen, nicht auf den Ausschnitt; bei mehreren Teilen auf die gemeinsame Zeitachse der Teile.

#### Scenario: Ausschnitt verarbeiten
- **WHEN** der Nutzer ein Video mit Start 60 s und Ende 600 s angibt
- **THEN** verarbeitet das System nur Frames in diesem Bereich, und die Frame-Nummern in den Ausgaben entsprechen denen des Originalvideos

#### Scenario: Unlesbare Datei
- **WHEN** die angegebene Datei fehlt oder nicht als Video lesbar ist
- **THEN** bricht das System mit einer verständlichen Fehlermeldung ab, die den Pfad nennt, und erzeugt keine Ausgabedateien

#### Scenario: Zeitbereich über zwei Teile
- **WHEN** Teil 1 1800 s lang ist und der Nutzer Start 1700 s und Ende 1900 s angibt
- **THEN** verarbeitet das System die letzten 100 s von Teil 1 und die ersten 100 s von Teil 2, und die Frame-Nummern der Ausgaben zählen auf der gemeinsamen Zeitachse weiter
