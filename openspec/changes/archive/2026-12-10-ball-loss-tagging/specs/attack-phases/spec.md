# Spec Delta

## ADDED Requirements

### Requirement: Angriffsende am Ballverlust
`hb phases` SHALL das Ende eines Angriffs, auf den ein Angriff der anderen Mannschaft folgt, auf
den Ballverlust legen, wenn dieser im Angriff liegt und höchstens 8 s vor dessen bisherigem Ende.
Ballverluste SHALL sein: ein Tor der angreifenden Mannschaft mit Torzeitpunkt aus `goals.json`,
oder das gemeinsame Kehrtmachen aller Feldspieler wie beim Rückzug. Der Grund SHALL als
`end_source` (`tor`, `7m_tor`, `wechsel`) im Angriff stehen.

#### Scenario: Wechsel vorgezogen
- **WHEN** ein Angriff von Heim bei 40 s endet und der Ballverlust bei 36,5 s liegt
- **THEN** endet der Angriff bei 36,5 s, der folgende beginnt dort, und `end_source` ist `wechsel`

#### Scenario: Zu früh
- **WHEN** der Ballverlust mehr als 8 s vor dem Ende des Angriffs liegt
- **THEN** bleibt das Ende unverändert

### Requirement: Mannschaftsbesitz aus den Angriffsphasen
`hb stats` SHALL den Ballbesitz je Mannschaft in `stats/possession.csv` aus den Angriffsphasen
nehmen, wenn `phases.json` vorliegt, sonst aus den Ballfunden.

#### Scenario: Testlauf
- **WHEN** die Angriffsphasen am Leonberg-Run gegen `possession_gt.csv` gemessen werden
- **THEN** stimmt die Mannschaft in mindestens 80 % der Sekunden mit Ballhalter
