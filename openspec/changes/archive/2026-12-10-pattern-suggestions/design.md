# Design

## Context

- Wege mit Rückennummer nach `identity-continuity`: Rest-Sprünge 89 in 5 min.
- Die Muster sind Regeln ohne Wahrheit. Der Entwurf sieht vor, dass anfangs alles geprüft
  wird und die Entscheidungen die Schwellen schärfen.

## Decisions

- **Spieler = (Team, Nummer):** Die Weg-ID wechselt bei engem Kontakt, gerade beim Kreuzen.
  Die erste Studie auf Weg-IDs fand deshalb vor allem Wegtausche (Mindestabstand 0,04 m).
- **Stichproben alle 0,2 s:** Das reicht für Laufbewegungen und hält die Paarprüfung klein.
- **Nur während eines Angriffs** und nur das angreifende Team. Das Tor kommt aus
  `goals.AttackGoalX` wie in `hb stats`.
- **Sicherheit 0,5:** Alles ist zu prüfen. Bestätigt/verworfen landet in
  `scene_edits.json` und ist die Wahrheit für die nächste Regelversion.
- **Rückzug fehlt bewusst:** Ohne Zeitpunkt des Ballverlusts misst eine Regel nur Rauschen.

## Risks / Trade-offs

- [Rest-Sprünge und verdeckte Spieler] → Falsche Vorschläge. Sie werden mit X verworfen,
  der Viewer zeigt die Liste der offenen Prüfungen.
- [Schwellen ohne Wahrheit] → Testlauf 0–300 s: 5 × Kreuzen, 5 × 1:1. Ein 1:1 (#8 gegen
  #32) liegt 0,8 s vor dessen Tor und ist plausibel. Ein Kreuzen ist aus Standbildern nicht
  sicher zu beurteilen.
