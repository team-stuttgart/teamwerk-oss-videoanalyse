#!/usr/bin/env bash
# release.sh — TeamWERK-VideoAnalyse-Release: Apps bauen (macOS Apple Silicon und Intel, Windows x64),
# Tag setzen, GitHub-Release mit den drei ZIPs anlegen.
#
#   scripts/release.sh <version>       (make release VERSION=<version>)
#
# Voraussetzungen (geprüft): auf main, sauber und gleich mit origin/main, die Version steht
# so in Cargo.toml (Workspace und Viewer), der Tag v<version> existiert noch nicht, gh ist
# angemeldet. TeamWERK holt das ZIP danach mit `make publish-videoanalyse` ab.
set -euo pipefail

VERSION="${1:-}"
[[ "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "Aufruf: make release VERSION=<x.y.z>" >&2; exit 2; }
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
fail() { echo "make release: $*" >&2; exit 1; }

[ "$(git branch --show-current)" = "main" ] || fail "nicht auf main"
git diff --quiet && git diff --cached --quiet || fail "ungesicherte Änderungen"
git fetch -q origin main
[ "$(git rev-parse HEAD)" = "$(git rev-parse origin/main)" ] || fail "main ist nicht gleich origin/main"
for f in Cargo.toml videoanalyse/Cargo.toml; do
  v="$(sed -n 's/^version = "\(.*\)"/\1/p' "$f" | head -1)"
  [ "$v" = "$VERSION" ] || fail "$f hat Version $v, nicht $VERSION"
done
git rev-parse -q --verify "refs/tags/v$VERSION" >/dev/null && fail "Tag v$VERSION gibt es schon"
gh auth status >/dev/null 2>&1 || fail "gh ist nicht angemeldet (gh auth login)"

cargo test --locked -q -p hb_library -p hb_teamwerk -p hb_setup -p teamwerk-videoanalyse
scripts/make-windows.sh "$VERSION"
ZIP_WIN="dist/teamwerk-videoanalyse-$VERSION-windows-x64.zip"
scripts/make-app.sh "$VERSION" x64
ZIP_X64="dist/teamwerk-videoanalyse-$VERSION-macos-x64.zip"
# arm64 zuletzt: dist/TeamWERK-VideoAnalyse.app bleibt die Apple-Silicon-App (FFmpeg-Version unten)
scripts/make-app.sh "$VERSION" arm64
ZIP="dist/teamwerk-videoanalyse-$VERSION-macos-arm64.zip"

git tag -a "v$VERSION" -m "TeamWERK-VideoAnalyse $VERSION"
git push origin "v$VERSION"
gh release create "v$VERSION" "$ZIP" "$ZIP_X64" "$ZIP_WIN" --title "TeamWERK-VideoAnalyse $VERSION" --notes "TeamWERK-VideoAnalyse $VERSION für macOS und Windows: macos-arm64 für Apple Silicon (ab macOS 14), macos-x64 für Intel-Macs (ab macOS 13.4; Erkennung auf der CPU, ONNX Runtime als libonnxruntime.dylib unter MIT-Lizenz), windows-x64 für Windows 10/11 (Erkennung über DirectML; mit DirectML.dll und der Visual-C++-Laufzeit von Microsoft, Lizenzen im Ordner lizenzen; nicht signiert, SmartScreen warnt beim ersten Start). Intel und Windows ohne SAM 3.1, also ohne den optionalen Schritt „Torecken schätzen“.

Enthält den Viewer, hb und ffmpeg ($(sed -n 's/^ffmpeg \([^ ]*\).*/\1/p' dist/TeamWERK-VideoAnalyse.app/Contents/Resources/ffmpeg/SOURCE), GPL; Lizenz in der App unter Contents/Resources/ffmpeg). Die Erkennungsmodelle (3,7 GB, auf Intel-Macs ohne SAM 3.1 etwa 0,2 GB) lädt TeamWERK-VideoAnalyse beim ersten Start nach Rückfrage von ihren Originalquellen.

Die Mac-App ist nicht notarisiert: beim ersten Öffnen Rechtsklick → Öffnen."
echo "Release v$VERSION angelegt. In TeamWERK: make publish-videoanalyse"
