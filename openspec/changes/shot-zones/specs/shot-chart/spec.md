## MODIFIED Requirements

### Requirement: Wurfzone
Die Zone SHALL aus der Position und dem angegriffenen Tor folgen. Links und rechts gelten aus
Sicht des Schützen. Mit dem Abstand d zum Tormittelpunkt und dem Winkel w zur Torlinie
(0° links, 90° mittig) gilt, in dieser Reihenfolge:
- 7m-Tore: 7m.
- d ≥ 13 m: fernwurf.
- d < 9 m: aussen_links (w < 32°), aussen_rechts (w > 148°), sonst 6m_links (w < 72°),
  6m_mitte (bis 108°) oder 6m_rechts.
- Sonst rueckraum_links (w < 65°), rueckraum_mitte (bis 115°) oder rueckraum_rechts.
Eine Zone von Hand SHALL vor der berechneten gelten. Die Zone SHALL als Kategorie der Szene
erscheinen.

#### Scenario: Rückraum Mitte
- **WHEN** ein Heim-Tor auf das Tor bei x = 20 von (9; 1) geworfen wird
- **THEN** ist die Zone rueckraum_mitte

#### Scenario: 6 m Mitte
- **WHEN** ein Tor auf das Tor bei x = 20 von (12,7; 1,7) geworfen wird
- **THEN** ist die Zone 6m_mitte

#### Scenario: Außen links
- **WHEN** ein Tor auf das Tor bei x = 20 von (18; 7) geworfen wird
- **THEN** ist die Zone aussen_links

### Requirement: Wurfbild im Viewer
Der Viewer SHALL einen Reiter „Wurfbild“ mit Team-Auswahl haben, ohne verworfene Szenen:
- das Tor mit 3×3 Feldern und der Anzahl der Tore je Ecke;
- ein halbes Feld mit den 10 Zonen, je Zone Tore/Würfe und eine Farbe nach der Wurfquote;
- die Zahl der Würfe ohne Zone oder ohne Ecke und den Knopf „Würfe erfassen“.
Ein Klick auf eine Zone SHALL ihre Details zeigen: die genauen Absprungpunkte, die Ecken aus
dieser Zone, die Würfe der Zone (Zeit, Ergebnis, Werfer, Ecke; Klick spielt ab) und die Quote
des Gegners aus derselben Zone. Ist ein Spieler gewählt, SHALL nur dessen Würfe zählen und das
Wurfbild seine Mannschaft zeigen. Ein Satz SHALL sagen, dass dies die Gegentore des
gegnerischen Torhüters sind.

#### Scenario: Wurfbild Heim
- **WHEN** der Nutzer im Testlauf den Reiter „Wurfbild“ mit Heim öffnet
- **THEN** zählen die Zonen die Tore mit Position, und Tore ohne Ecke stehen als Zahl darunter

#### Scenario: Fehlwurf im Wurfbild
- **WHEN** ein Ballverlust von Gast als Fehlwurf von #54 mit Ecke 9 markiert ist und der Nutzer Gast #54 wählt
- **THEN** zeigt das Wurfbild Gast, Ecke 9 mit 0/1 und die Wurfquote 0 %

#### Scenario: Zonen statt Punkte
- **WHEN** der Nutzer im Testlauf den Reiter „Wurfbild“ mit Heim öffnet
- **THEN** zeigt das Feld 10 Zonen mit Tore/Würfe und keine einzelnen Punkte

#### Scenario: Detail einer Zone
- **WHEN** der Nutzer auf die Zone Rückraum Mitte klickt
- **THEN** zeigt das Detail die Absprungpunkte dieser Würfe, ihre Ecken und die Liste der Würfe

## ADDED Requirements

### Requirement: Wurfart und Ergebnis
Jeder Wurf SHALL eine Wurfart haben: Positionsangriff (leer), gegenstoss, zweite_welle,
durchbruch oder leeres_tor. Liegt der Wurf in einem Angriff der Art Konter bzw. 2. Welle, SHALL
`hb scenes` gegenstoss bzw. zweite_welle vorbelegen. Jeder Wurf SHALL ein Ergebnis haben: tor
bei Toren; bei Fehlwürfen gehalten, vorbei, geblockt oder leer (unbekannt). Wurfart, Ergebnis
und Zone SHALL von Hand gesetzt werden können (`scene_edits.json`: `shot_type`, `shot_result`,
`zone`) und einen neuen Lauf von `hb scenes` überstehen. Die Wurfart SHALL als Kategorie der
Szene erscheinen.

#### Scenario: Gegenstoß vorbelegt
- **WHEN** ein Tor am Ende eines Angriffs der Art Konter fällt
- **THEN** hat der Wurf die Wurfart gegenstoss und die Szene die Kategorie gegenstoss

#### Scenario: Ergebnis von Hand
- **WHEN** der Nutzer einen Fehlwurf als „gehalten“ markiert und `hb scenes` neu läuft
- **THEN** hat der Wurf das Ergebnis gehalten

### Requirement: Würfe der Reihe nach erfassen
Der Viewer SHALL einen Modus „Würfe erfassen“ haben, der der Reihe nach durch die Würfe des
gewählten Teams geht, denen Zone, Ecke oder (bei Fehlwürfen) Ergebnis fehlt. Das Video SHALL
jeden Wurf von 3 s davor bis 1 s danach in Schleife zeigen. Daneben SHALL Zone (Klick),
Ecke (1–9 oder Klick), Ergebnis, Wurfart und Werfer setzbar sein. Sind Zone, Ecke und bei
Fehlwürfen das Ergebnis gesetzt, SHALL der Modus zum nächsten Wurf gehen. Der Fortschritt
SHALL sichtbar sein; Zurück, Überspringen und Beenden SHALL jederzeit gehen.

#### Scenario: Durch die Würfe
- **WHEN** der Nutzer „Würfe erfassen“ wählt, im ersten Wurf auf Rückraum Mitte klickt und 7 drückt
- **THEN** hat der Wurf Zone rueckraum_mitte und Ecke 7, und der Modus zeigt den nächsten Wurf
