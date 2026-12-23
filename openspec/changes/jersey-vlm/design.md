# Design

## Context

Stand nach `number-coverage`: zwei Ziffernleser (PP-OCR, CRNN) auf Graustufen-Ausschnitten des
Nummernbereichs (`crops.bin`), kalibriert kombiniert (`jersey.Calibrated`), danach Wegstücke und
globale Zuordnung (`identity.AssignGlobal`).

Zwei Ergebnisse widersprechen sich:

| Lauf | Prüfsatz richtig / falsch / ohne | unabhängiger Satz |
|---|---|---|
| Intel-Mac, Profil `mittel` (README, „Ergebnis Nummern-Zuordnung“) | 96 % / 4 % / 0 % | 51 / 2 von 53 |
| M2, `hb analyze` am 07.10. (`runs/leonberg-2026-09-20-h1`, nachgerechnet mit der Regel von `players.MeasureNumbers`) | 76 / 9 / 29 von 118 (+4 nicht als Feldspieler) | 34 / 4 / 13 von 53 (+2) |

Der M2-Lauf nutzte CoreML (`run.json`: `backend coreml`, Profil `mittel`). Ob der Unterschied
aus dem Backend, aus Embeddings, aus der Programmversion des M2-Pakets oder aus etwas anderem
kommt, ist nicht untersucht.

### Messung vom 30.10. (Leser allein, ohne Zuordnung)

171 Ausschnitte (beide Prüfsätze, ohne Nicht-Spieler): je beschrifteter Position die Erkennung
mit dem nächsten Fußpunkt, Farbausschnitt der ganzen Person aus dem Video (Kasten +15 % links und
rechts, +8 % oben, +4 % unten; 66–188 px hoch). Ob die Nummer im Ausschnitt zu sehen ist, wurde
blind (ohne die Nummern) beschriftet: 68 klar lesbar, 36 teilweise, 67 ohne sichtbare Nummer.
Gemessen auf dem M2 Pro (32 GB), Antworten deterministisch (greedy).

| Modell | Prompt | klar: richtig / falsch / keine | teilweise: richtig / falsch | ohne Nummer: nennt eine | s je Ausschnitt |
|---|---|---|---|---|---|
| **Qwen3-VL-8B-Instruct 4-bit** (mlx-vlm 0.7.8) | **Kader + nicht raten** | **61 / 2 / 5** | 9 / 5 | **0 / 67** | 1,1 |
| Qwen3-VL-8B-Instruct | Kader | 66 / 2 / 0 | 17 / 15 | 12 / 67 | 1,1 |
| Qwen3-VL-8B-Instruct | nicht raten | 58 / 10 / 0 | 10 / 16 | 5 / 67 | 0,8 |
| Qwen3-VL-8B-Instruct | frei | 58 / 10 / 0 | 10 / 25 | 44 / 67 | 0,8 |
| Qwen3.5-9B (eingebaut im ai-connector, Branch `feat/builtin-vision`) | Kader | 64 / 4 / 0 | 17 / 18 | 51 / 67 | 1,7 |
| Qwen3.5-9B | nicht raten | 54 / 14 / 0 | 9 / 24 | 14 / 67 | 1,5 |
| Qwen3.5-4B (eingebaut) | Kader | 62 / 6 / 0 | 17 / 19 | 67 / 67 | 1,0 |

Die beiden Fehler bei klar lesbaren Nummern (Prompt „Kader“): eine kleine #29 als 7, eine #41
als 11. Insgesamt mit „Kader + nicht raten“: 70 richtige, 7 falsche Lesungen, sonst „keine“.

Einschränkungen: ein Spiel, eine Halle; die Lesbarkeit hat nicht der Nutzer beschriftet, sondern
das Werkzeug, mit dem gemessen wurde (Claude); Trikotfarbe und Mannschaft kamen aus der
Beschriftung, nicht aus der Farbzuordnung von `hb`. Skripte und Rohdaten liegen außerhalb des
Repositorys; Aufgabe 1.2 übernimmt sie als Werkzeug.

## Decisions

### 1. Gegenstelle: OpenAI-kompatibel, ai-connector als Referenz

Der Leser spricht `POST /v1/chat/completions` mit einem Bild als Data-URL und `temperature: 0`,
`max_tokens: 8`. Damit funktioniert er mit dem ai-connector (Client-Token `aic_…`) und mit jeder
anderen OpenAI-kompatiblen lokalen Gegenstelle (mlx-vlm-Server, LM Studio).

Konfiguration: `hb players --vlm-url URL --vlm-model NAME`, Token aus `HB_VLM_TOKEN`
(nicht auf der Befehlszeile, wo andere Benutzer des Rechners ihn lesen können). Ohne `--vlm-url`
kein dritter Leser.

Modell: Qwen3-VL-8B-Instruct. Die eingebauten Qwen3.5-Modelle des ai-connector raten bei
unsichtbaren Nummern deutlich öfter (Tabelle) und sind nicht die Empfehlung. Ollamas
`qwen3-vl:8b` scheidet aus: Es ist die Denk-Variante, die sich nicht abschalten lässt (geprüft am
26.10.). Im ai-connector kommt das Modell über ein Manifest für die Server-Runtime `mlx-vlm`
(Branch `feat/model-manifests`, noch nicht gemergt); die README beschreibt das Manifest.

### 2. Nur lokale Gegenstellen

Erlaubt sind Loopback, private Adressbereiche (RFC 1918, `fc00::/7`) und `.local`-Namen; jede
andere Adresse wird mit einer Fehlermeldung abgelehnt, ehe ein Ausschnitt gesendet wird. Kein
Schalter zum Umgehen: Wer eine entfernte Gegenstelle braucht, ändert den Code bewusst.

### 3. Farbausschnitte in `hb detect`

`crops.bin` speichert nur Graustufen des Nummernbereichs; das Modell braucht die ganze Person in
Farbe. `hb detect` schreibt für dieselben Personen wie bisher (große Personen) zusätzlich einen
JPEG-Ausschnitt (Qualität 90, Ränder wie in der Messung) in `crops_rgb.bin` (Satzformat wie
`crops.bin`, Nutzdaten JPEG statt Rohpixel). Erwartete Größe: einige KB je Ausschnitt; in Aufgabe
2.1 messen und im README nennen. Alte Runs ohne die Datei: dritter Leser aus, Hinweis.

### 4. Auswahl der Ausschnitte

Nur Ausschnitte, in denen PP-OCR überhaupt Ziffern sieht (wie heute für das CRNN), und je
Wegstück höchstens `--vlm-per-piece` (Vorgabe 3) – die mit der größten Kastenhöhe, zeitlich
mindestens 1 s auseinander. Die Rechenzeit ist damit durch die Zahl der Wegstücke begrenzt; Ziel
in Aufgabe 4.1: `hb players` am Testausschnitt höchstens 10 min länger.

### 5. Prompt

Wörtlich der gemessene Prompt „Kader + nicht raten“:

> The player in the centre wears a {colour} jersey. His number is one of: {squad}. Are digits
> clearly visible on his shirt? If not, or if you are not sure, answer none. If yes, answer only
> the number. Do not guess.

`{squad}` ist der Kader der Mannschaft, die die Farbzuordnung zeigt (`match.json`). `{colour}`
kommt aus einem neuen optionalen Feld `jersey_colour` je Mannschaft in `match.json` (englisches
Farbwort); fehlt es, entfällt der erste Satz. Ob die Antwort ohne Farbe so gut bleibt, ist nicht
gemessen (Aufgabe 1.2). Eine Antwort zählt nur, wenn sie genau eine Kadernummer ist; alles
andere ist „keine“.

### 6. Wahrscheinlichkeit und Kombination

Das Modell liefert keine Wahrscheinlichkeit. `jersey.Calibrated` bekommt den dritten Leser mit
festen Wahrscheinlichkeiten, ermittelt wie bisher am Prüfsatz mit dem Vergleichswerkzeug: einzeln,
in Übereinstimmung mit PP-OCR und im Widerspruch zu PP-OCR. Ausgangswert aus der Messung:
70 / 77 richtig, also p ≈ 0,9 für eine Antwort allein. Einstellige Nummern zählen wie bisher nur
mit Bestätigung durch einen zweiten Leser.

## Risks / Trade-offs

- **Ausgangslage unklar** (Context): Ist der M2-Abstand ein Fehler, kann seine Behebung allein
  mehr bringen als der neue Leser. Deshalb Aufgabe 1.1 vor allem anderen.
- **Überangepasst an einen Satz**: Prompt und Kalibrierung sind an Leonberg gemessen.
  Unabhängiger Satz wie bei `number-coverage`; eine zweite Halle (Großwallstadt) bleibt offen.
- **Abhängigkeit vom ai-connector**: Ohne Gegenstelle läuft `hb` wie heute. Mit Gegenstelle hängt
  das Ergebnis an Modell und Version; `run.json` hält beides fest.
- **Modell-Updates**: Ein anderes Modell oder eine andere Quantisierung braucht eine neue
  Kalibrierung. Der Leser prüft den Modellnamen gegen den kalibrierten und warnt bei Abweichung.
- **Plattenplatz** für Farbausschnitte (Aufgabe 2.1).
