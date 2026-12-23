#!/usr/bin/env bash
# make-windows.sh — TeamWERK-VideoAnalyse für Windows (x64) auf dem Mac quer übersetzen und als ZIP packen.
#
#   scripts/make-windows.sh <version>   → dist/teamwerk-videoanalyse-<version>-windows-x64.zip
#
# Das ZIP enthält einen Ordner TeamWERK-VideoAnalyse\ mit teamwerk-videoanalyse.exe (Viewer), hb.exe, ffmpeg.exe und
# den DLLs, die hb braucht: DirectML.dll (Microsoft.AI.DirectML 1.15.4 von NuGet, wie es ONNX
# Runtime 1.23.2 erwartet) und die Visual-C++-Laufzeit (msvcp140*.dll, vcruntime140*.dll,
# App-lokal aus dem offiziellen VS-Redist-Paket 14.44). ONNX Runtime ist statisch in hb.exe.
# Lizenzen und Herkunft liegen unter TeamWERK-VideoAnalyse\lizenzen\. Ohne SAM 3.1 (MLX gibt es nur für
# Apple Silicon): der optionale Schritt „Torecken schätzen“ fehlt.
#
# Werkzeuge (einmalig, alles außer llvm/lld projektlokal unter .deps/):
#   - Rust 1.100.1 mit Ziel x86_64-pc-windows-msvc unter .deps/rustup (wie make-app.sh x64)
#   - cargo-xwin unter .deps/cargo-tools; es lädt Microsofts CRT und Windows SDK nach
#     .deps/xwin-cache (XWIN_ACCEPT_LICENSE=1: Microsofts Lizenz dafür ist akzeptiert)
#   - clang-cl und lld-link aus Homebrew (brew install llvm lld)
#
# Nicht signiert: Windows SmartScreen warnt beim ersten Start („Weitere Informationen“ →
# „Trotzdem ausführen“).
set -euo pipefail

VERSION="${1:?Aufruf: $0 <version>}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
TARGET=x86_64-pc-windows-msvc

FFMPEG_TAG="b6.1.1"
FFMPEG_BASE="https://github.com/eugeneware/ffmpeg-static/releases/download/$FFMPEG_TAG"
FFMPEG_SUMS=(
  "ffmpeg-win32-x64.gz 8883a3dffbd0a16cf4ef95206ea05283f78908dbfb118f73c83f4951dcc06d77"
  "win32-x64.LICENSE 8ceb4b9ee5adedde47b31e975c1d90c73ad27b6b165a1dcd80c7c545eb65b903"
  "win32-x64.README a636a7183c58006351acbaf35303c0ed85c6e1320fd4e80de453ba6157de6311"
)
DML_VERSION="1.15.4"
DML_SUM="4e7cb7ddce8cf837a7a75dc029209b520ca0101470fcdf275c1f49736a3615b9"
VCRT_VERSION="14.44.17.14"
VCRT_URL="https://download.visualstudio.microsoft.com/download/pr/45d3b8dd-bced-4b37-9974-142f748d710c/4aaf54db0bfc9435f7c3660e1a00237a4b556042bfeea64bde44c2e0194e6ee5/Microsoft.VC.14.44.17.14.CRT.Redist.X64.base.vsix"
VCRT_SUM="4aaf54db0bfc9435f7c3660e1a00237a4b556042bfeea64bde44c2e0194e6ee5"
ORT_VERSION="1.23.2"
ORT_LICENSE_URL="https://raw.githubusercontent.com/microsoft/onnxruntime/v$ORT_VERSION/LICENSE"
ORT_LICENSE_SUM="2f07c72751aed99790b8a4869cf2311df85a860b22ded05fa22803587a48922c"
RUST_VERSION="1.100.1"
RUSTUP_DIR="$ROOT/.deps/rustup"
TOOLS="$ROOT/.deps/cargo-tools"
DEPS="$ROOT/.deps/windows-x64"

say() { printf '\033[1m==> %s\033[0m\n' "$*"; }
fail() { echo "make windows: $*" >&2; exit 1; }
fetch() { # fetch <url> <datei> <sha256>
  local url="$1" f="$2" sum="$3" got
  if [ ! -f "$f" ] || [ "$(shasum -a 256 "$f" | cut -d' ' -f1)" != "$sum" ]; then
    say "lade $(basename "$f")"
    curl -fsSL -o "$f.part" "$url"
    got="$(shasum -a 256 "$f.part" | cut -d' ' -f1)"
    [ "$got" = "$sum" ] || { rm -f "$f.part"; fail "Prüfsumme falsch: $(basename "$f") ($got)"; }
    mv "$f.part" "$f"
  fi
}

[ "$(uname -s)-$(uname -m)" = "Darwin-arm64" ] || fail "nur auf macOS mit Apple Silicon"
LLVM="$(brew --prefix llvm 2>/dev/null)/bin"
LLD="$(brew --prefix lld 2>/dev/null)/bin"
[ -x "$LLVM/clang-cl" ] && [ -x "$LLD/lld-link" ] || fail "clang-cl/lld-link fehlen: brew install llvm lld"

# ---- Toolchain
TC="$RUSTUP_DIR/home/toolchains/$RUST_VERSION-aarch64-apple-darwin"
if [ ! -d "$TC/lib/rustlib/$TARGET" ]; then
  say "Rust $RUST_VERSION mit Ziel $TARGET nach $RUSTUP_DIR"
  mkdir -p "$RUSTUP_DIR"
  if [ ! -x "$RUSTUP_DIR/cargo/bin/rustup" ]; then
    curl -fsSL -o "$RUSTUP_DIR/rustup-init" https://static.rust-lang.org/rustup/dist/aarch64-apple-darwin/rustup-init
    sum="$(curl -fsSL https://static.rust-lang.org/rustup/dist/aarch64-apple-darwin/rustup-init.sha256 | cut -d' ' -f1)"
    [ "$(shasum -a 256 "$RUSTUP_DIR/rustup-init" | cut -d' ' -f1)" = "$sum" ] || fail "rustup-init: Prüfsumme falsch"
    chmod +x "$RUSTUP_DIR/rustup-init"
    RUSTUP_HOME="$RUSTUP_DIR/home" CARGO_HOME="$RUSTUP_DIR/cargo" "$RUSTUP_DIR/rustup-init" -y --no-modify-path \
      --profile minimal --default-toolchain "$RUST_VERSION" >/dev/null
  fi
  RUSTUP_HOME="$RUSTUP_DIR/home" CARGO_HOME="$RUSTUP_DIR/cargo" "$RUSTUP_DIR/cargo/bin/rustup" target add \
    --toolchain "$RUST_VERSION" "$TARGET"
fi
if [ ! -x "$TOOLS/bin/cargo-xwin" ]; then
  say "cargo-xwin nach $TOOLS"
  cargo install -q --locked cargo-xwin --root "$TOOLS"
fi

# ---- Zutaten (gepinnt, geprüft, zwischengespeichert)
mkdir -p "$DEPS"
for entry in "${FFMPEG_SUMS[@]}"; do
  name="${entry%% *}"; fetch "$FFMPEG_BASE/$name" "$DEPS/$name" "${entry##* }"
done
[ -f "$DEPS/ffmpeg.exe" ] || gunzip -c "$DEPS/ffmpeg-win32-x64.gz" > "$DEPS/ffmpeg.exe"
fetch "https://api.nuget.org/v3-flatcontainer/microsoft.ai.directml/$DML_VERSION/microsoft.ai.directml.$DML_VERSION.nupkg" \
  "$DEPS/directml-$DML_VERSION.nupkg" "$DML_SUM"
fetch "$VCRT_URL" "$DEPS/vcrt-$VCRT_VERSION.vsix" "$VCRT_SUM"
fetch "$ORT_LICENSE_URL" "$DEPS/onnxruntime-LICENSE" "$ORT_LICENSE_SUM"

# ---- hb und Viewer
say "hb und Viewer ($TARGET)"
PATH="$TC/bin:$LLVM:$LLD:$TOOLS/bin:$PATH" RUSTC="$TC/bin/rustc" \
  XWIN_CACHE_DIR="$ROOT/.deps/xwin-cache" XWIN_ACCEPT_LICENSE=1 \
  "$TC/bin/cargo" xwin build --release --locked --target "$TARGET" -p hb -p teamwerk-videoanalyse

# ---- Ordner
OUT="$ROOT/dist/windows/TeamWERK-VideoAnalyse"
say "Ordner $OUT"
rm -rf "$ROOT/dist/windows"
mkdir -p "$OUT/lizenzen/ffmpeg" "$OUT/lizenzen/directml" "$OUT/lizenzen/onnxruntime" "$OUT/lizenzen/vc-redist"
cp "target/$TARGET/release/teamwerk-videoanalyse.exe" "target/$TARGET/release/hb.exe" "$DEPS/ffmpeg.exe" "$OUT/"
unzip -q -j -o "$DEPS/directml-$DML_VERSION.nupkg" 'bin/x64-win/DirectML.dll' -d "$OUT"
unzip -q -j -o "$DEPS/directml-$DML_VERSION.nupkg" 'LICENSE.txt' -d "$OUT/lizenzen/directml"
for dll in msvcp140.dll msvcp140_1.dll vcruntime140.dll vcruntime140_1.dll; do
  unzip -q -j -o "$DEPS/vcrt-$VCRT_VERSION.vsix" "Contents/VC/Redist/MSVC/*/x64/Microsoft.VC143.CRT/$dll" -d "$OUT"
done
cp LICENSE "$OUT/lizenzen/LICENSE"
cp "$DEPS/win32-x64.LICENSE" "$OUT/lizenzen/ffmpeg/LICENSE"
cp "$DEPS/win32-x64.README" "$OUT/lizenzen/ffmpeg/README"
printf 'ffmpeg %s aus %s\n' "$FFMPEG_TAG" "$FFMPEG_BASE" > "$OUT/lizenzen/ffmpeg/SOURCE"
printf 'DirectML.dll aus Microsoft.AI.DirectML %s (nuget.org)\n' "$DML_VERSION" > "$OUT/lizenzen/directml/SOURCE"
cp "$DEPS/onnxruntime-LICENSE" "$OUT/lizenzen/onnxruntime/LICENSE"
printf 'ONNX Runtime %s, statisch in hb.exe (Microsoft, MIT)\n' "$ORT_VERSION" > "$OUT/lizenzen/onnxruntime/SOURCE"
printf '%s\n' "msvcp140.dll, msvcp140_1.dll, vcruntime140.dll, vcruntime140_1.dll: Microsoft Visual C++" \
  "Redistributable $VCRT_VERSION (Microsoft.VC143.CRT), App-lokal weitergegeben nach den Lizenzbedingungen" \
  "von Visual Studio (Distributable Code)." > "$OUT/lizenzen/vc-redist/SOURCE"
# Windows-Zeilenenden für den Editor
sed 's/$/\r/' > "$OUT/LIESMICH.txt" <<TXT
TeamWERK-VideoAnalyse $VERSION für Windows (64 Bit, ab Windows 10)

Starten: teamwerk-videoanalyse.exe doppelklicken. Den Ordner TeamWERK-VideoAnalyse als Ganzes behalten, etwa unter
Dokumente oder Programme; hb.exe, ffmpeg.exe und die DLLs gehören dazu.

Die App ist nicht signiert: Windows SmartScreen warnt beim ersten Start. "Weitere
Informationen" und dann "Trotzdem ausführen" wählen.

Beim ersten Start lädt TeamWERK-VideoAnalyse nach Rückfrage die Erkennungsmodelle (etwa 0,2 GB) von ihren
Originalquellen. Die Erkennung nutzt die Grafikkarte über DirectML, sonst den Prozessor.
SAM 3.1 gibt es nur auf Macs mit Apple Silicon; der optionale Schritt "Torecken schätzen"
fehlt deshalb.

Windows 10/11 "N" (ohne Mediendienste): hb liest Videos über Media Foundation; dafür das
"Media Feature Pack" von Microsoft installieren.

Lizenzen der mitgelieferten Programme: Ordner lizenzen.
TXT

for f in "$OUT"/*.exe "$OUT"/*.dll; do
  file "$f" | grep -q "x86-64" || fail "$(basename "$f") ist keine x64-Datei"
done
ZIP="$ROOT/dist/teamwerk-videoanalyse-$VERSION-windows-x64.zip"
rm -f "$ZIP"
(cd "$ROOT/dist/windows" && COPYFILE_DISABLE=1 zip -q -r -X "$ZIP" TeamWERK-VideoAnalyse)
say "fertig: $ZIP ($(du -h "$ZIP" | cut -f1))"
