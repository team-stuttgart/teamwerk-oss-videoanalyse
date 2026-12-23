# Tasks

## 1. hb phases

- [x] 1.1 `internal/phases`: Rohlabel je Schritt (Schwerpunkt, Abwehrabstand, Torhüter-Gegenprobe, Abdeckung), Zustandsautomat zu Angriffen, Sicherheit/Prüfen; Tests mit synthetischen Wegen (Angriff, kurzes Durcheinander, Wechsel mit Mitte-Strecke, widersprüchliche Torhüter)
- [x] 1.2 Pausen aus Uhr-Ankern (Anpfiff, Versatzsprung über Bewegungsminimum), Angriffe an Pausen kürzen, Netto/Brutto; Tests (Anpfiff, Auszeit 60 s, ohne Anker)
- [x] 1.3 `Run`, `phases.json`, `rundir.PhasesJSON`, Befehl `hb phases`, Schritt in `hb analyze`, Zusammenfassung auf der Konsole

## 2. Szenen

- [x] 2.1 `hb scenes`: Angriffe aus `phases.json` als `angriff` mit Ergebnis und Titel, Schlüssel; Tests (Angriff mit Tor, Strafe gegen Abwehr, ohne `phases.json`)

## 3. Viewer

- [x] 3.1 `model`: `phases.json` laden, `pause_at`, Netto/Brutto; Kind `angriff` (Chip anfangs aus); Tests
- [x] 3.2 Zeitleiste mit Besitz-Band, P / Schalter „Pausen überspringen“, Sprung im Abspielen, Kopfzeile Netto; clippy sauber
- [x] 3.3 README

## 4. Prüfung

- [x] 4.1 Testlauf: `hb phases` + `hb scenes`; vier Tore in Angriffen des treffenden Teams; drei Wechselzeitpunkte am Video gegengeprüft; Viewer-Bildschirmfoto mit Band; `hb clips --kind angriff --side heim` erzeugt Kapitel je Angriff
