# Design

## Context

Siehe proposal.md. Die Runs speichern absolute Pfade: `run.json` → `video.path` und `parts.ffconcat` → `file '…'`. Ob ein Schritt veraltet ist, entscheidet ein Fingerabdruck der Eingabedateien (Größe und Änderungszeit). Wer `run.json` neu schreibt, macht sonst alle Schritte veraltet. `keep_steps_fresh` zieht den gemerkten Fingerabdruck mit, wenn eine Änderung nichts betrifft, was ein Schritt liest.

## Goals / Non-Goals

**Goals:** Das Update kommt ohne Handarbeit aus; keine Analyse muss neu gerechnet werden.

**Non-Goals:** `hb`, den Modellordner, die Crate-Namen und die Test-Variablen umbenennen. Alte Download-Namen bei TeamWERK (das macht der TeamWERK-Change).

## Decisions

1. **Der Umzug läuft im Viewer, einmal, vor dem Laden der Einstellungen.**
   - Der Viewer prüft: Gibt es den neuen Einstellungsordner nicht, den alten aber? Dann benennt er ihn um (fällt das aus, kopiert er), samt `settings.json` und `laufzeiten.json`.
   - Danach: Gibt es `~/SpielWERK`, aber kein `~/TeamWERK`, wird der Ordner umbenannt. Das ist auf demselben Laufwerk atomar, die Änderungszeiten bleiben erhalten.
   - Danach ruft der Viewer `hb relocate --from ~/SpielWERK --to ~/TeamWERK <ordner>…` für alle Spieleordner der Einstellungen. Die Präfixe in den Einstellungen schreibt er selbst um.
2. **`hb relocate` (hb_library::relocate)** durchsucht die Ordner nach Runs.
   - In `run.json` (`video.path`) und `parts.ffconcat` ersetzt es das Präfix. Es zählt nur an Pfadgrenzen: `~/SpielWERK2` bleibt unangetastet.
   - Jede Datei schreibt es über `keep_steps_fresh`, damit die gemerkten Eingabestände mitwandern.
   - Es ist idempotent: Ohne altes Präfix ändert es nichts.
   - Es läuft auch für Ordner außerhalb von `~/SpielWERK`, deren Runs auf Videos dort zeigen.
3. **Schlüsselbund:** Der neue Dienstname ist „TeamWERK-VideoAnalyse“. Findet `resume` dort nichts, liest es einmal den alten Dienst „SpielWERK TeamWERK“, schreibt den Token unter den neuen und löscht den alten.
4. **Paket und Ordner:** `spielwerk/` wird mit `git mv` zu `videoanalyse/`, das Cargo-Paket heißt `teamwerk-videoanalyse`, das Binary ebenso. Die macOS-App heißt `TeamWERK-VideoAnalyse.app` mit der Bundle-ID `org.teamwerk.videoanalyse`. Die Bundle-ID ändert sich, macOS sieht also eine neue App. Die Freigaben für den Schlüsselbund fragt es ohnehin nach jedem Update neu ab.

## Risks / Trade-offs

- [`~/SpielWERK` liegt auf einem anderen Laufwerk als `~/TeamWERK`, oder das Umbenennen scheitert] → Der Ordner bleibt, wo er ist, und wird als zusätzlicher Ordner geführt. Kein Kopieren von Videos über Gigabytes.
- [Ein Run ist gerade in Arbeit (ein laufendes `hb step`)] → Der Umzug läuft beim Start, bevor ein Schritt starten kann.
- [Externe Skripte erwarten `~/SpielWERK`] → Das betrifft nur Prüfläufe auf diesem Rechner, die Notiz kommt ins README.
- [TeamWERK kennt die neuen Dateinamen noch nicht] → Reihenfolge: zuerst den TeamWERK-Change deployen, dann das Release.

## Migration Plan

1. Den TeamWERK-Change deployen (Whitelist für beide Namen).
2. Release 0.3.0 als `teamwerk-videoanalyse-0.3.0-*.zip`.
3. Über TeamWERK veröffentlichen.

Zurückrollen: Eine alte Version findet ihre Einstellungen unter „SpielWERK“ nicht mehr und startet leer. Die Spiele bleiben unter `~/TeamWERK` und lassen sich als Ordner hinzufügen.
