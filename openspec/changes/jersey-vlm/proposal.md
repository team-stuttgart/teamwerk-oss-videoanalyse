# Proposal

## Why

Stand 01.11. – die ursprüngliche Begründung trägt nicht mehr: Der M2-Lauf vom 07.10.
(`runs/leonberg-2026-09-20-h1`; von 118 beschrifteten Positionen 76 richtig, 9 falsch, 29 ohne
Nummer) lag nicht an den Lesern, sondern daran, dass die Ziffernleser unter CoreML liefen. Mit den
Lesern auf der CPU und einer strengeren Schwelle für einstellige Nummern (`identity.MinDigitEv`)
sind es 110 richtig, 1 falsch, 3 ohne Nummer (Prüfsatz) und 48/2/1 (unabhängiger Satz). Die
verbleibenden Fehler sind Zuordnungsfehler, keine Lesefehler. Ein dritter Leser kann am Prüfsatz
also höchstens 4 Positionen gewinnen; ob sich der Aufwand lohnt, entscheidet erst eine Messung auf
einem zweiten Spiel (Aufgabe 1.3). Ursprüngliche Begründung:

Rückennummern bleiben der schwächste Teil der Spieler-Identität: Im M2-Lauf vom 07.10.
tragen von 118 beschrifteten Positionen 76 die richtige, 9 eine
falsche und 29 keine Nummer. Die Ziffernleser (PP-OCR, CRNN) sehen nur einen Graustufen-Ausschnitt
des Nummernbereichs und lesen schräge, kleine oder kursive Nummern schlecht. Eine Messung am
30.10. zeigt, dass ein lokales Sprachmodell mit Bildverständnis (Qwen3-VL-8B-Instruct, Apache-2.0)
auf Farbausschnitten der ganzen Person deutlich besser liest und dabei nicht rät: von 68
Ausschnitten mit klar lesbarer Nummer 61 richtig und 2 falsch, von 67 ohne sichtbare Nummer
keinen einzigen mit Nummer beantwortet (Details in `design.md`). Das Modell läuft über den
ai-connector, der es mit seinem Manifest-Branch ohne Code anbieten kann.

## What Changes

- **Dritter Nummernleser** in `hb players`: Er fragt ein Sprachmodell mit Bildverständnis über
  eine OpenAI-kompatible Schnittstelle (ai-connector, `/v1/chat/completions`) nach der Nummer –
  mit Trikotfarbe und Kader der Mannschaft im Prompt und der ausdrücklichen Erlaubnis, „keine“
  zu antworten. Ohne Konfiguration bleibt alles wie heute.
- **Farbausschnitte**: `hb detect` speichert für große Personen zusätzlich einen
  JPEG-Farbausschnitt der ganzen Person, damit `hb players` das Video nicht erneut liest.
- **Auswahl**: Gefragt wird nur bei Ausschnitten, in denen PP-OCR Ziffern sieht, und je
  Wegstück höchstens bei einigen wenigen (die größten) – das Modell braucht ca. 1 s je Ausschnitt.
- **Kombination**: Die Antwort geht mit einer am Prüfsatz kalibrierten Wahrscheinlichkeit in die
  bestehende globale Zuordnung ein (`jersey.Calibrated`, `identity.AssignGlobal`).
- **Nur lokal**: Der Leser spricht nur mit Adressen auf diesem Rechner oder im eigenen Netz; die
  Ausschnitte zeigen Jugendliche.
- **Vorab klären** (erledigt 01.11.): Der Abstand M2 (64 %) zu Intel (96 %) kam von den
  Ziffernlesern unter CoreML; sie laufen jetzt immer auf der CPU (`jersey.readerBackend`).
- **Vor dem Bau messen**: Gewinn des dritten Lesers auf einem zweiten Spiel mit Handbeschriftung.
  Ohne messbaren Gewinn dort wird die Change verworfen.

Nicht Teil dieser Change:
- Ballerkennung (SAM 3.1 über den ai-connector ist gemessen gleichwertig zum Swift-Helfer, bringt
  auf demselben Rechner aber keinen Gewinn; eigener Change nach einem Test des Tracking-Modus).
- Änderungen am ai-connector selbst.
- Torschützen in `hb goals` (eigener Leseweg über Ziffernvorlagen).

## Capabilities

### New Capabilities
<!-- keine -->

### Modified Capabilities
- `player-identity`: zusätzlicher Nummernleser über ein Sprachmodell mit Bildverständnis,
  Farbausschnitte, nur lokale Gegenstelle. Die Capability entsteht in den noch nicht archivierten
  Changes `accelerate-tracking-reid` und `number-coverage`; diese Change setzt auf sie auf.

## Impact

- **Code**: `internal/detect` (Farbausschnitte), `internal/detections` (Format), neues Paket für
  den Leser (z. B. `internal/vlm`), `internal/jersey` (Kalibrierung), `internal/players`
  (Auswahl, Aufruf), `cmd/hb` (Optionen).
- **Abhängigkeiten**: keine neue Bibliothek in `hb` (HTTP und JSON aus der Standardbibliothek).
  Zur Laufzeit optional ein ai-connector mit Qwen3-VL-8B-Instruct (MLX, 4-bit, ca. 5,8 GB).
- **Formate**: neue Run-Datei mit Farbausschnitten; `run.json` vermerkt Modell und Gegenstelle
  des Lesers. Bestehende Runs bleiben lesbar (ohne Farbausschnitte kein dritter Leser).
- **Rechenzeit**: ca. 1,1 s je gefragtem Ausschnitt auf dem M2 Pro; Obergrenze je Wegstück.
- **Personenbezug**: Farbausschnitte zeigen Jugendliche deutlicher als die Graustufen des
  Nummernbereichs; sie bleiben im gitignorierten Run-Verzeichnis und gehen nur an eine lokale
  Gegenstelle.
