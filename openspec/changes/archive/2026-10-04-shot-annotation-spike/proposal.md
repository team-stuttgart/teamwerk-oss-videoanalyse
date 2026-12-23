# Proposal

## Why

Die Feldkalibrierung trägt (Spike `court-calibration-spike`: Kontrollpunkte im Mittel 0,14 m, 98 % der Frames gemessen). Offen ist, ob sich darauf die eigentliche Analyse aufbauen lässt: **Von wo wird geworfen, und wohin ins Tor?** Bevor in einen Spielbericht-Import, Zeitabgleich-Automatik oder Erkennung investiert wird, prüft dieser Spike mit wenig Aufwand, ob die Kette Spielbericht → Videostelle → Wurfposition im Feld → Treffpunkt im Tor am echten Material funktioniert und ein brauchbares Ergebnis liefert.

## What Changes

- **Spielverlauf als Datei statt Import**: Die Ereignisse des Testspiels (Tore, 7m, Strafen, Auszeiten mit Spielzeit, Uhrzeit, Spielstand, Rückennummer, Name, Mannschaft) werden einmalig aus dem vorliegenden Spielbericht (PDF) in eine Datei im Run-Verzeichnis übertragen. Ein Import für beliebige Berichte ist nicht Teil der Change.
- **Zeitabgleich Spielzeit ↔ Videozeit**: Die Videozeit läuft bei Unterbrechungen weiter, die Spieluhr steht (Befund: bei Videozeit 450 s zeigt die Anzeigetafel 6:32). Der Nutzer liest an wenigen Stellen die Anzeigetafel ab; daraus schätzt das System für jedes Ereignis die Videozeit.
- **Wurfmarkierung je Tor**: Ein Werkzeug springt zur geschätzten Videostelle eines Tors. Der Nutzer wählt den Abwurfmoment und klickt den Fußpunkt des Werfers (→ Wurfposition in Feldmetern) und den Ball beim Überqueren der Torlinie (→ Treffpunkt im Tor als Breite × Höhe, berechnet über die bekannten Torecken).
- **Visualisierung im ganzen Video** (Ausschnitt 0–600 s): dauerhafter Spielstand, je Tor eine Infobox (Stand, Rückennummer, Name, Spielzeit, Tor/7m), Markierung des Abwurfpunkts am Boden mit Linie zum Treffpunkt, hervorgehobener Torrahmen mit Treffpunkt, Einblendungen Feldskizze mit allen bisherigen Würfen und Toransicht.
- **Wurfkarte als Bild**: Feld- und Toransicht mit allen markierten Würfen, je Mannschaft.
- **Bewertung** des Spikes: Aufwand je Tor, Genauigkeit, Grenzen, Empfehlung für Phase 2.

Bewusst **nicht** Teil dieser Change:
- Import von Spielberichten (Abruf, PDF-Parsing) – vorhanden in teamwerk (`internal/bwhv`), Übernahme später
- Automatische Erkennung von Wurf, Werfer oder Ball; Verfolgung des Werfers über mehrere Frames
- Fehlwürfe und gehaltene Würfe (stehen nicht im Spielbericht)
- Ganze Halbzeit bzw. ganzes Spiel (Ausschnitt 0–600 s mit ca. 9 Toren genügt für die Machbarkeit)

## Capabilities

### New Capabilities
- `shot-annotation`: Spielverlauf eines Spiels laden, Spielzeit und Videozeit abgleichen, je Tor Abwurfmoment, Wurfposition im Feld und Treffpunkt im Tor erfassen und speichern.
- `shot-visualization`: Würfe und Spielstand ins Video einblenden und eine Wurfkarte als Bild erzeugen.

### Modified Capabilities
<!-- keine: court-calibration und court-overlay werden nur genutzt, ihre Anforderungen ändern sich nicht -->

## Impact

- Neuer Code im Paket `handball_analysis` (neue Module und CLI-Unterbefehle); nutzt die Geometrie-Schnittstelle (`geometry.py`) und den Overlay-Zeichenpfad aus dem vorigen Spike. Keine neuen Abhängigkeiten.
- Setzt einen kalibrierten und verfolgten Run voraus (`runs/leonberg-2026-09-20-h1`, 0–600 s).
- **Personenbezug**: Spielbericht, Ereignisdatei und Ausgabevideo enthalten Namen von Jugendlichen. Sie bleiben im Run-Verzeichnis bzw. in gitignorierten Dateien; Testdaten im Repo verwenden erfundene Namen.
- Der vorige Spike `court-calibration-spike` ist umgesetzt, aber noch nicht archiviert; diese Change baut auf dessen Code auf, nicht auf dessen Specs.
