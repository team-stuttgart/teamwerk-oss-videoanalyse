# Design

## Context
Entscheidungen auf dem vboard (Notizen des Nutzers, 21.12.): Tagging C, Sidebar B + C, Statistik A+B+C
statt Seitenleiste, Matrix A + Fehlerart. Daten: Angriffe tragen `categories` (Art, Über-/Unterzahl) und
`detail` (tor, 7m, strafe, ohne_tor); Ballverluste tragen die Fehlerart in `detail` (fehlwurf,
technischer_fehler, stuermerfoul; am 19.12. alle 55 unmarkiert). Würfe außer Toren gibt es nur über
markierte Fehlwürfe.

## Decisions
- D1 Zeitleiste: Zonen nach Höhe. Zeitzeile + Ballbesitzband = Scrubben wie bisher; Szenenbahnen =
  Bearbeiten. Treffer auf Blockrand (±4 px) = Kürzen, auf Block = Verschieben (ab 3 px Weg, sonst Klick
  = wählen + springen), frei = Bereich ziehen. Der Maßstab (Lupe) wird beim Drücken eingefroren.
  `timeline::show` liefert eine Aktion (`Seek`, `Select`, `Mark`, `Move`, `Trim`, `Edit`) statt `Option<f64>`;
  die App führt sie über den Store aus (`set_times`), eine Änderung erst beim Loslassen.
- D2 Fenster: `egui::Window` mit `pivot(CENTER_BOTTOM)` und fester Position über dem Bereich in der
  Zeitleiste (Rechteck aus der Zeitleiste gemerkt), nicht verschiebbar. Fehlerart-Chips bei Ballverlust;
  bei neuer Szene mit Fehlerart wird nach dem Anlegen `outcome` gesetzt.
- D3 Angriffsliste: reine Funktion `model::possessions(scenes, filter) -> Vec<Row>` (Angriff mit Kindern
  oder Einzelszene), Ergebnis aus `detail` bzw. der Fehlerart des Ballverlusts im Angriff (Moment im
  Angriffsbereich, gleiches Team). Testbar ohne UI.
- D4 Playlists: `playlists.rs` mit Laden/Speichern (`playlists.json`, `format_version` 1) und Wiedergabe
  (Index des laufenden Eintrags; am Ende der Szene Sprung zum nächsten Beginn). Export: `hb clips --keys a,b,c`
  (neu, Reihenfolge wie angegeben) als Job wie `hb shots`.
- D5 Auswertung: `app/report.rs` zeichnet in die zentrale Fläche, wenn die Auswertung offen ist (Knopf
  AUSWERTUNG oder Tab-Taste; Transport ausgeblendet, Wiedergabe angehalten). Zahlen aus `hb_matchstats`
  unverändert (der HTML-Bericht bleibt gleich) und `model::shot_chart`; was nur der Viewer braucht
  (10-min-Abschnitte über die Halbzeit hinweg, Trichter mit Fehlerart je Angriffsart, Schlüssel je Zahl)
  rechnet das reine Modul `analysis.rs`. Klicks setzen einen Filter (`Filter.only`: Liste von Schlüsseln mit
  Beschriftung) und schalten zurück aufs Video.
- D6 Auffälligkeiten: einfache Regeln, je Regel ein Wert und Schlüssel: meiste Ballverluste ohne Wurf im
  Vergleich, schwächste Zone (mind. 4 Würfe), schlechtester 10-min-Abschnitt (Tordifferenz). Höchstens drei.

## Risks / Trade-offs
- Ziehen in den Bahnen scrubbt nicht mehr: dafür Zeitzeile/Band; im Tooltip erklärt.
- Ohne markierte Fehlwürfe bleiben Wurfquote und Torhüter leer; der Kurzbericht sagt, wie man sie erfasst.
