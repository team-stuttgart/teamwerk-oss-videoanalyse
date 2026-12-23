# Tasks

## 1. Archiv
- [x] 1.1 `crates/library`: `ANALYSIS_FILES`, `pack_analysis(dir) -> zip`, `unpack_analysis(zip, dir)` (temporär entpacken, dann verschieben), Aufstellung ohne Namen; `TeamWerkSource` um `video_id`, `sha256`. Tests laut proposal.md.

## 2. TeamWERK-Client
- [x] 2.1 `crates/teamwerk`: `analysis_meta`, `upload_analysis` (Body aus Datei, Fortschritt), `download_analysis`; `analysis_at` in `Video`. Tests gegen Test-Server.
- [x] 2.2 serve-Ops `analysis_status`, `analysis_upload`, `analysis_download`; Video-Download merkt sich `video_id`.

## 3. Viewer
- [x] 3.1 Bibliothek: Aktion „In TeamWERK ablegen“, Status (aktuell / lokal geändert / in TeamWERK neuer), Rückfrage vor dem Ersetzen.
- [x] 3.2 Import-Dialog: „Analyse vorhanden (Datum)“, „Analyse laden“.
- [x] 3.3 Erster Start: Modelle fehlen → Dialog mit SAM-License-Hinweis, `hb setup` mit Fortschritt.
- [x] 3.4 Screenshots prüfen (Bibliothek, Import-Dialog, Modelle-Dialog).

## 4. App und Release
- [x] 4.1 `make app`: Bundle, Info.plist, Icon, `codesign --deep -s -`, ZIP.
- [x] 4.2 `make release VERSION=`: Prüfungen, Tag, `gh release create`.
- [x] 4.3 README/docs: Installation aus TeamWERK, erster Start, Ablegen/Laden.

## 5. Abschluss
- [x] 5.1 `make test-all`; Ende-zu-Ende gegen eine lokale TeamWERK-Instanz mit Testdaten (Ablegen, Laden in leerem Spiele-Ordner, Anzeige).
