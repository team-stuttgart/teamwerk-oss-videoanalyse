#!/usr/bin/env bash
# make-app.sh — TeamWERK-VideoAnalyse.app für macOS bauen und als ZIP packen.
#
#   scripts/make-app.sh <version> [arm64|x64]   → dist/TeamWERK-VideoAnalyse.app, dist/teamwerk-videoanalyse-<version>-macos-<arch>.zip
#
# arm64 (Apple Silicon, Standard): Contents/MacOS/{teamwerk-videoanalyse,hb,ffmpeg}. hb ist die
# Apple-Silicon-Variante mit eingebettetem SAM-3.1-Helfer (make m2).
# x64 (Intel-Macs, ab macOS 13.4): auf dem Apple-Silicon-Mac quer übersetzt mit einer
# offiziellen Rust-Toolchain unter .deps/rustup (Homebrew-Rust hat kein x86_64-std). pyke
# liefert für Intel-Macs kein statisches ONNX Runtime: hb lädt die offizielle
# libonnxruntime.dylib (Microsoft, MIT) neben sich. Ohne SAM 3.1 (MLX läuft nur auf Apple
# Silicon); der optionale Schritt „Torecken schätzen“ fehlt dort.
#
# ffmpeg ist der gepinnte statische GPL-Build aus github.com/eugeneware/ffmpeg-static (Viewer:
# Videowiedergabe, hb: Video aus TeamWERK), Lizenz und Herkunft liegen unter
# Contents/Resources/ffmpeg/. Die Modelle sind nicht dabei: der Viewer lädt sie beim ersten
# Start nach Rückfrage über `hb setup` von ihren Originalquellen.
#
# Signatur: ad hoc (codesign -s -), keine Notarisierung. Aus dem Browser geladen öffnet
# macOS die App beim ersten Mal nur über Rechtsklick → Öffnen.
set -euo pipefail

VERSION="${1:?Aufruf: $0 <version> [arm64|x64]}"
ARCH="${2:-arm64}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

FFMPEG_TAG="b6.1.1"
FFMPEG_BASE="https://github.com/eugeneware/ffmpeg-static/releases/download/$FFMPEG_TAG"
case "$ARCH" in
  arm64)
    FFMPEG_SUMS=(
      "ffmpeg-darwin-arm64.gz 8923876afa8db5585022d7860ec7e589af192f441c56793971276d450ed3bbfa"
      "darwin-arm64.LICENSE cb48bf09a11f5fb576cddb0431c8f5ed0a60157a9ec942adffc13907cbe083f2"
      "darwin-arm64.README 05ba4b92c96605434b1aaae3eedf5a2c280c9607bf78ffca9a5b536d9af2dc6a"
    )
    MIN_OS=14.0; RUST_TARGET=aarch64-apple-darwin ;;
  x64)
    FFMPEG_SUMS=(
      "ffmpeg-darwin-x64.gz 929b375c1182d956c51f7ac25e0b2b0411fb01f6f407aa15c9758efeb4242106"
      "darwin-x64.LICENSE 2e1d16c72fd74e12063776371da757322f8b77589386532f4fd8634bde7de1af"
      "darwin-x64.README e88a0325f8e5b75210355e37341824f074d3cd82def2125be54c914b62848a36"
    )
    MIN_OS=13.4; RUST_TARGET=x86_64-apple-darwin ;;
  *) echo "make app: Architektur arm64 oder x64, nicht $ARCH" >&2; exit 2 ;;
esac
FF="darwin-$ARCH"
FFMPEG_DIR="$ROOT/.deps/ffmpeg-$FFMPEG_TAG-$FF"

# Intel: offizielle Rust-Toolchain und ONNX Runtime (gepinnt), beide unter .deps/
RUST_VERSION="1.100.1"
RUSTUP_DIR="$ROOT/.deps/rustup"
ORT_VERSION="1.23.2"
ORT_SUM="d10359e16347b57d9959f7e80a225a5b4a66ed7d7e007274a15cae86836485a6"
ORT_DIR="$ROOT/.deps/onnxruntime-osx-x86_64-$ORT_VERSION"

say() { printf '\033[1m==> %s\033[0m\n' "$*"; }

[ "$(uname -s)-$(uname -m)" = "Darwin-arm64" ] || { echo "make app: nur auf macOS mit Apple Silicon (auch für x64)" >&2; exit 1; }

fetch() { # fetch <url> <datei> <sha256>
  local url="$1" f="$2" sum="$3" got
  if [ ! -f "$f" ] || [ "$(shasum -a 256 "$f" | cut -d' ' -f1)" != "$sum" ]; then
    say "lade $(basename "$f")"
    curl -fsSL -o "$f.part" "$url"
    got="$(shasum -a 256 "$f.part" | cut -d' ' -f1)"
    [ "$got" = "$sum" ] || { rm -f "$f.part"; echo "Prüfsumme falsch: $(basename "$f") ($got)" >&2; exit 1; }
    mv "$f.part" "$f"
  fi
}

# ---- ffmpeg (gepinnt, geprüft, zwischengespeichert)
mkdir -p "$FFMPEG_DIR"
for entry in "${FFMPEG_SUMS[@]}"; do
  name="${entry%% *}"; sum="${entry##* }"
  fetch "$FFMPEG_BASE/$name" "$FFMPEG_DIR/$name" "$sum"
done
if [ ! -x "$FFMPEG_DIR/ffmpeg" ]; then
  gunzip -c "$FFMPEG_DIR/ffmpeg-$FF.gz" > "$FFMPEG_DIR/ffmpeg"
  chmod +x "$FFMPEG_DIR/ffmpeg"
fi

if [ "$ARCH" = arm64 ]; then
  # ---- hb (Apple Silicon, mit SAM-Helfer) und Viewer
  say "hb (make m2)"
  make m2 >/dev/null
  say "Viewer"
  MACOSX_DEPLOYMENT_TARGET=$MIN_OS cargo build --release --locked -p teamwerk-videoanalyse
  HB_BIN=bin/hb-m2
  VIEWER_BIN=target/release/teamwerk-videoanalyse
else
  # ---- Toolchain und ONNX Runtime für Intel
  TC="$RUSTUP_DIR/home/toolchains/$RUST_VERSION-aarch64-apple-darwin"
  if [ ! -d "$TC/lib/rustlib/$RUST_TARGET" ]; then
    say "Rust $RUST_VERSION mit Ziel $RUST_TARGET nach $RUSTUP_DIR"
    mkdir -p "$RUSTUP_DIR"
    curl -fsSL -o "$RUSTUP_DIR/rustup-init" https://static.rust-lang.org/rustup/dist/aarch64-apple-darwin/rustup-init
    sum="$(curl -fsSL https://static.rust-lang.org/rustup/dist/aarch64-apple-darwin/rustup-init.sha256 | cut -d' ' -f1)"
    [ "$(shasum -a 256 "$RUSTUP_DIR/rustup-init" | cut -d' ' -f1)" = "$sum" ] || { echo "rustup-init: Prüfsumme falsch" >&2; exit 1; }
    chmod +x "$RUSTUP_DIR/rustup-init"
    RUSTUP_HOME="$RUSTUP_DIR/home" CARGO_HOME="$RUSTUP_DIR/cargo" "$RUSTUP_DIR/rustup-init" -y --no-modify-path \
      --profile minimal --default-toolchain "$RUST_VERSION" --target "$RUST_TARGET" >/dev/null
  fi
  if [ ! -f "$ORT_DIR/lib/libonnxruntime.$ORT_VERSION.dylib" ]; then
    fetch "https://github.com/microsoft/onnxruntime/releases/download/v$ORT_VERSION/onnxruntime-osx-x86_64-$ORT_VERSION.tgz" \
      "$ROOT/.deps/onnxruntime-osx-x86_64-$ORT_VERSION.tgz" "$ORT_SUM"
    tar -xzf "$ROOT/.deps/onnxruntime-osx-x86_64-$ORT_VERSION.tgz" -C "$ROOT/.deps"
  fi
  say "hb und Viewer ($RUST_TARGET)"
  # die Cargo-Registry bleibt die übliche (~/.cargo): nur Compiler und std kommen von rustup
  PATH="$TC/bin:$PATH" RUSTC="$TC/bin/rustc" MACOSX_DEPLOYMENT_TARGET=$MIN_OS \
    ORT_LIB_LOCATION="$ORT_DIR/lib" ORT_PREFER_DYNAMIC_LINK=1 \
    CARGO_TARGET_X86_64_APPLE_DARWIN_RUSTFLAGS="-C link-arg=-Wl,-rpath,@executable_path" \
    "$TC/bin/cargo" build --release --locked --target "$RUST_TARGET" -p hb -p teamwerk-videoanalyse
  HB_BIN="target/$RUST_TARGET/release/hb"
  VIEWER_BIN="target/$RUST_TARGET/release/teamwerk-videoanalyse"
fi

# ---- Bundle
APP="$ROOT/dist/TeamWERK-VideoAnalyse.app"
say "Bundle $APP"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources/ffmpeg"
cp "$VIEWER_BIN" "$APP/Contents/MacOS/teamwerk-videoanalyse"
cp "$HB_BIN" "$APP/Contents/MacOS/hb"
if [ "$ARCH" = x64 ]; then
  # rust-objcopy der rustup-Toolchain findet libLLVM nicht: mit Xcodes strip nachholen
  strip -S "$APP/Contents/MacOS/teamwerk-videoanalyse" "$APP/Contents/MacOS/hb"
  cp "$ORT_DIR/lib/libonnxruntime.$ORT_VERSION.dylib" "$APP/Contents/MacOS/"
  mkdir -p "$APP/Contents/Resources/onnxruntime"
  cp "$ORT_DIR/LICENSE" "$ORT_DIR/ThirdPartyNotices.txt" "$APP/Contents/Resources/onnxruntime/"
  printf 'ONNX Runtime %s aus https://github.com/microsoft/onnxruntime/releases/tag/v%s\n' "$ORT_VERSION" "$ORT_VERSION" \
    > "$APP/Contents/Resources/onnxruntime/SOURCE"
fi
cp "$FFMPEG_DIR/ffmpeg" "$APP/Contents/MacOS/ffmpeg"
cp LICENSE "$APP/Contents/Resources/LICENSE"
cp "$FFMPEG_DIR/$FF.LICENSE" "$APP/Contents/Resources/ffmpeg/LICENSE"
cp "$FFMPEG_DIR/$FF.README" "$APP/Contents/Resources/ffmpeg/README"
printf 'ffmpeg %s aus %s\n' "$FFMPEG_TAG" "$FFMPEG_BASE" > "$APP/Contents/Resources/ffmpeg/SOURCE"

# Icon aus videoanalyse/assets/icon.png
ICONSET="$(mktemp -d)/TeamWERK-VideoAnalyse.iconset"
mkdir -p "$ICONSET"
for s in 16 32 128 256 512; do
  sips -z $s $s videoanalyse/assets/icon.png --out "$ICONSET/icon_${s}x${s}.png" >/dev/null
  sips -z $((s * 2)) $((s * 2)) videoanalyse/assets/icon.png --out "$ICONSET/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/TeamWERK-VideoAnalyse.icns"
rm -rf "$(dirname "$ICONSET")"

cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>TeamWERK-VideoAnalyse</string>
  <key>CFBundleDisplayName</key><string>TeamWERK-VideoAnalyse</string>
  <key>CFBundleIdentifier</key><string>org.teamwerk.videoanalyse</string>
  <key>CFBundleExecutable</key><string>teamwerk-videoanalyse</string>
  <key>CFBundleIconFile</key><string>TeamWERK-VideoAnalyse</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>LSMinimumSystemVersion</key><string>$MIN_OS</string>
  <key>LSArchitecturePriority</key><array><string>$( [ "$ARCH" = arm64 ] && echo arm64 || echo x86_64 )</string></array>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST

say "signieren (ad hoc)"
for lib in "$APP"/Contents/MacOS/*.dylib; do [ -e "$lib" ] && codesign --force --sign - "$lib"; done
codesign --force --deep --sign - "$APP"
codesign --verify --deep --strict "$APP"

ZIP="$ROOT/dist/teamwerk-videoanalyse-$VERSION-macos-$ARCH.zip"
rm -f "$ZIP"
ditto -c -k --keepParent "$APP" "$ZIP"
say "fertig: $ZIP ($(du -h "$ZIP" | cut -f1))"
