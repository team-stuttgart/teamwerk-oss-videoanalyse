# Proposal

## Why

Ziel des Projekts ist die Videoanalyse von Handballspielen über eine Saison: Von wo werden Tore geworfen, und wie verläuft das Spiel? Alles Weitere hängt davon ab, dass sich Bildpixel zuverlässig in Feldkoordinaten (Meter auf dem 40 x 20 m Spielfeld) umrechnen lassen. Das Material stammt von einer Kamera auf einem **Stativ**, erhöht auf der Tribüne an der Seitenlinie. Sie folgt dem Ball (schwenkt/neigt, **kein Zoom**) und zeigt immer nur einen Ausschnitt des Feldes. Ob das Feld-Mapping unter diesen Bedingungen funktioniert, ist die riskanteste Annahme des Gesamtvorhabens. Dieser Spike prüft sie, bevor in Spielbericht-Import, Tracking oder KI investiert wird.

## What Changes

- Neues Python-Werkzeug, das aus einem Videoausschnitt (5–10 Min., ein Spiel) ein **Panorama** der Halle zusammensetzt. Grundlage ist ein reines Rotationsmodell, das die feste Kameraposition und den fehlenden Zoom ausnutzt.
- **Einmalige manuelle Kalibrierung**: Der Nutzer klickt in den Schlüsselbildern des Panoramas bekannte Feldpunkte an (Ecken, Mittellinie, 6m-/9m-Linien, 7m-Marke, Torpfosten). Daraus entsteht ein Kameramodell (Brennweite, Verzeichnung, Position und Bezug zum Feld).
- **Pro Frame** werden nur Schwenk und Neigung bestimmt, durch Registrierung gegen die Schlüsselbilder des Panoramas. Damit ist jeder Bildpunkt in Feldmeter umrechenbar und umgekehrt.
- **Robuste Registrierung gegen Störungen im Bild**: Spieler, Zuschauer und nahe Objekte (Tribünengeländer) dürfen die Ausrichtung nicht verfälschen. Sie werden als Ausreißer verworfen, weil sie sich nicht wie der ferne, ruhende Hintergrund bewegen.
- **Frame-Qualitätsfilter**: Frames mit starker Bewegungsunschärfe (schnelle Schwenks) oder großflächiger Verdeckung (z. B. eine Person direkt vor der Kamera) werden erkannt. Sie werden nicht für Panorama und Registrierung verwendet, sondern ihre Schwenk/Neigung wird aus den Nachbarframes interpoliert.
- **Overlay-Video** als Erfolgsnachweis: Die Sollposition der Feldlinien wird über das Originalvideo gezeichnet. Erfolg heißt, dass die Linien beim Schwenken sichtbar „am Boden kleben“.
- Gespeichert werden Kameramodell und Schwenk/Neigung je Frame (z. B. als JSON/CSV), damit spätere Schritte sie wiederverwenden können.

Bewusst **nicht** Teil dieser Change (spätere Phasen):
- Import der Spielberichte (nuLiga/handball.net) und Zeitabgleich Spielzeit <-> Videozeit
- Klick-Tool für Schützenpositionen und Wurfkarten
- Spieler-/Ball-Erkennung, Tracking, Teamzuordnung
- Einbindung von Claude oder anderen KI-Modellen
- Plattformabstraktion (GPU, Apple Silicon, Windows). Der Spike läuft zunächst auf einem Intel-Mac mit CPU.
- Automatische Linienerkennung als alleinige Kalibrierung (Mehrfach-Linierung in Sporthallen macht sie unzuverlässig)

Kontext für die Einordnung: Im Gesamtplan bilden die offiziellen Spielberichte das Rückgrat (Tore, Zeiten, Rückennummern, Spielstand). Das Video soll später vor allem die Wurfposition je Tor liefern. Dieser Spike legt dafür das geometrische Fundament.

## Capabilities

### New Capabilities
- `court-calibration`: Panorama aus einem Spielvideo erzeugen, Feldpunkte einmalig manuell zuordnen, Kameramodell ableiten und pro Frame Schwenk/Neigung bestimmen. Ergebnis ist eine Abbildung Bildpixel <-> Feldkoordinaten in Metern.
- `court-overlay`: Ein Prüfvideo rendern, das die projizierten Feldlinien über das Originalvideo legt, um die Kalibrierung visuell zu verifizieren.

### Modified Capabilities
<!-- keine: das Projekt hat noch keine Specs -->

## Impact

- Neues Python-Projekt im Repo (bisher kein Code vorhanden). Abhängigkeiten: OpenCV (Feature-Matching, Bildverarbeitung, Videoein-/-ausgabe), NumPy, SciPy (Optimierung), ffmpeg (bereits installiert).
- Python-Umgebung: eigene Version (3.11/3.12) statt der systemweiten 3.14, empfohlen über `uv`, damit sie später auf Mac und Windows reproduzierbar ist.
- Eingabedaten: ein Videoausschnitt aus einem realen Spiel, vom Nutzer bereitgestellt. Videos sollten nicht ins Repo eingecheckt werden (Größe; Aufnahmen von Personen).
- Die Laufzeit auf CPU ist für einen 5–10-Minuten-Ausschnitt unkritisch. Bei Bedarf werden Frames für die Registrierung ausgedünnt.

### Erkenntnisse aus dem Testmaterial

Testmaterial: 1. Halbzeit SV Leonberg/Eltingen – Team Stuttgart 2 (mC-BOL, 20.09.26), dazu der Handball4all-Spielbericht.

- **Video**: 1280×720 Pixel, 30 FPS, ca. 29 Minuten, ohne Aufnahmezeitstempel in den Metadaten. Das Video beginnt exakt mit dem Anpfiff (Anzeigetafel zeigt `0:00`, `0:0`).
- **Hintergrund**: sehr merkmalsreich (Werbebanner, Anzeigetafel, Basketballkörbe, Pfeiler, Prallwände). Das ist günstig für Panorama und Registrierung.
- **Mehrfach-Linierung**: Auf dem Hallenboden liegen schwarze, gelbe, blaue und orange Linien mehrerer Sportarten. Das bestätigt die manuelle Kalibrierung per Klick; eine automatische Linienerkennung ist hier unzuverlässig.
- **Vordergrund**: Das Tribünengeländer schneidet regelmäßig ins Bild, Zuschauerköpfe und vereinzelt Personen verdecken große Teile. Daraus folgen die robuste Registrierung und der Qualitätsfilter (siehe oben).
- **Bewegungsunschärfe**: Bei schnellen Schwenks ist sie deutlich (z. B. ist die Anzeigetafel dann unlesbar). Bei ruhiger Kamera ist die Tafel gut lesbar. Für spätere Phasen bedeutet das: OCR ist nur auf ruhigen Frames ein verlässliches Bonus-Signal.
- **Stativ**: Die Kamera dreht sich nur, ohne Verschiebung. Das reine Rotationsmodell ist damit gerechtfertigt.

### Risiken

- Die Registrierung kann in Phasen mit wenig sichtbarem Hintergrund oder bei schnellen Schwenks scheitern. Gegenmittel sind Interpolation aus Nachbarframes und das Nachjustieren gegen das Panorama.
- Eine ungenaue Linsenverzeichnung (Smartphone-Weitwinkel) führt zu Lagefehlern am Bildrand. Sie muss mitgeschätzt werden; das Overlay-Video macht solche Fehler sichtbar.
- Nahe Objekte wie das Geländer (1–2 m vor der Kamera) zeigen leichte Parallaxe, weil sich der Stativkopf nicht exakt um das optische Zentrum dreht. Sie passen deshalb nicht genau zum Rotationsmodell und müssen als Ausreißer verworfen werden, statt die Ausrichtung zu verfälschen.

Hinweis für spätere Phasen, nicht Teil dieses Spikes: Videozeit und Uhrzeit aus dem Spielbericht laufen nicht synchron. Das letzte Ereignis der 1. Halbzeit liegt laut Uhrzeit ca. 30:44 nach Anpfiff, das Video ist aber nur ca. 29:11 lang. Die Aufnahme wurde vermutlich bei Unterbrechungen pausiert. Der spätere Zeitabgleich braucht daher mehrere Ankerpunkte statt eines festen Versatzes.
