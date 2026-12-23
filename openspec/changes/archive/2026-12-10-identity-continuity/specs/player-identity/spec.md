# Spec Delta

## ADDED Requirements

### Requirement: Kontinuität der Identität
Nach der globalen Zuordnung SHALL `hb players` je Spieler (Team und Rückennummer) die Kette
der Wegstücke mit der größten Gesamtdauer bestimmen. In dieser Kette SHALL jedes Stück vom
vorigen aus erreichbar sein: Abstand höchstens 9 m/s × Zeitabstand + 1 m, keine Überlappung
in der Zeit. Stücke dieses Spielers außerhalb der Kette mit höchstens 1 s Dauer SHALL ihre
Nummer verlieren. Ein Stück ist eine Folge von Punkten eines Wegs mit derselben Nummer ohne
Lücke über 0,5 s.

#### Scenario: Flackern entfernt
- **WHEN** Nummer 8 von 10,0 bis 20,0 s auf Weg A bei x ≈ 0 liegt und von 14,0 bis 14,4 s zusätzlich auf Weg B 10 m entfernt
- **THEN** verliert Weg B von 14,0 bis 14,4 s die Nummer, Weg A behält sie

#### Scenario: Wechsel über erreichbare Stücke bleibt
- **WHEN** Nummer 8 bis 12,0 s auf Weg A liegt und ab 12,2 s auf Weg B 1 m weiter
- **THEN** behalten beide Stücke die Nummer

### Requirement: Sprünge im Qualitätsbericht
Der Qualitätsbericht von `hb players` SHALL die Identitätssprünge je Minute angeben: wie oft
die Position eines Spielers zwischen zwei Messungen schneller als 15 m/s springt.

#### Scenario: Testlauf
- **WHEN** `hb players` den Testlauf 0–300 s neu berechnet
- **THEN** meldet der Bericht deutlich weniger Sprünge als vorher (418 in 300 s), bei unveränderter Trefferquote an den Handlabels (113/118, Holdout 51/53)
