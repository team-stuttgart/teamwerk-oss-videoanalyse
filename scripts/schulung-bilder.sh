#!/usr/bin/env bash
# Bildschirmfotos der VideoAnalyse für die TeamWERK-Schulungsfolien, nur aus erfundenen Daten.
#
#   scripts/schulung-bilder.sh <bild-ordner> [server spiel-id video-id heim gast datum]
#
# Legt mit scripts/demo-spiel.py ein erfundenes, fertig analysiertes Spiel an und fotografiert
# die Ansichten (va-*.jpg). Mit Server-Angaben gilt das Spiel als „aus TeamWERK geladen“, und die
# Spieleliste zeigt, angemeldet als trainer@beispiel.de, die Spiele dieses (Demo-)Servers.
#
# Die App läuft dabei mit eigenem, leerem Benutzerordner: sie sieht weder die echten
# Einstellungen noch die echten Spiele noch den Schlüsselbund.
#
# Die Fenster müssen sichtbar gezeichnet werden: bei ausgeschaltetem Display oder gesperrtem
# Bildschirm kommt kein Bild. Auf dem Mac weckt das Skript das Display und hält es wach.
#
#   VIDEOANALYSE_BIN   Programm (Standard: target/release/teamwerk-videoanalyse)
#   HB_BIN             hb (Standard: target/release/hb)
#   SCHULUNG_LOGIN     E-Mail|Passwort für die Spieleliste (Standard: Trainer der TeamWERK-Schulung)
set -euo pipefail

OUT="${1:?Bild-Ordner fehlt}"
SERVER="${2:-}"; GAME="${3:-1}"; VIDEO="${4:-1}"
HEIM="${5:-SV Musterstadt}"; GAST="${6:-TV Musterbach}"; DATUM="${7:-}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
BIN="${VIDEOANALYSE_BIN:-$ROOT/target/release/teamwerk-videoanalyse}"
HB="${HB_BIN:-$ROOT/target/release/hb}"
LOGIN="${SCHULUNG_LOGIN:-trainer@beispiel.de|Schulung2026!}"
for f in "$BIN" "$HB"; do [ -x "$f" ] || { echo "schulung-bilder: $f fehlt (make release?)" >&2; exit 1; }; done
command -v ffmpeg >/dev/null || { echo "schulung-bilder: ffmpeg fehlt" >&2; exit 1; }

# Modelle: der Ordner des echten Benutzers, nur damit der Dialog „Modelle laden“ nicht erscheint
case "$(uname)" in
  Darwin) MODELS="$HOME/Library/Application Support/hb/models" ;;
  *) MODELS="${XDG_DATA_HOME:-$HOME/.local/share}/hb/models" ;;
esac

WORK="$(mktemp -d "${TMPDIR:-/tmp}/schulung-va.XXXXXX")"
trap 'rm -rf "$WORK"' EXIT
mkdir -p "$WORK/spiele" "$WORK/png" "$OUT"

args=(--heim "$HEIM" --gast "$GAST" --hb "$HB")
[ -n "$DATUM" ] && args+=(--datum "$DATUM")
[ -n "$SERVER" ] && args+=(--aus-teamwerk "$SERVER" --spiel-id "$GAME" --video-id "$VIDEO")
python3 -I "$ROOT/scripts/demo-spiel.py" "$WORK/spiele" "${args[@]}"
RUN="$(ls -d "$WORK"/spiele/*/ | head -1)"

# eigener Benutzerordner; der Spiele-Ordner nur als Anzeige, die Spiele liegen in „weitere“
CONF="$WORK/home/Library/Application Support/TeamWERK-VideoAnalyse"
mkdir -p "$CONF" "$WORK/home/.config/teamwerk-videoanalyse"
python3 -I - "$CONF/settings.json" "$WORK/home/.config/teamwerk-videoanalyse/settings.json" "$WORK/spiele" <<'EOF'
import json, sys
s = {"server": "", "email": "", "folder": "/Users/trainer/TeamWERK/spiele", "extra_folders": [sys.argv[3]], "last": None}
for p in sys.argv[1:3]:
    json.dump(s, open(p, "w"))
EOF

# eine Torszene um die 10. Minute als ausgewählte Szene
SEL="$(python3 -I - "$RUN/scenes.json" <<'EOF'
import json, sys
sc = [s for s in json.load(open(sys.argv[1]))["scenes"] if s["kind"] == "tor" and s["start_s"] > 600]
print(f'{sc[0]["key"]} {sc[0]["anchor_s"]:.0f}' if sc else "")
EOF
)"
KEY="${SEL% *}"; AT="${SEL#* }"

AWAKE=()
if command -v caffeinate >/dev/null; then
  caffeinate -u -t 2 || true
  AWAKE=(caffeinate -di)
fi

shot() {
  local name="$1"; shift
  "${AWAKE[@]}" env HOME="$WORK/home" XDG_CONFIG_HOME="$WORK/home/.config" SPIELWERK_TEST_MODELS_DIR="$MODELS" \
    timeout 180 "$BIN" "$@" --screenshot "$WORK/png/$name.png" >/dev/null 2>&1 \
    || { echo "schulung-bilder: kein Bild für $name — ist der Bildschirm an und entsperrt?" >&2; return 1; }
  echo "  $name.jpg"
}
echo "==> VideoAnalyse-Bildschirmfotos"
if [ -n "$SERVER" ]; then
  SPIELWERK_TEST_LOGIN="$SERVER|$LOGIN" shot va-spiele
else
  shot va-spiele
fi
shot va-szenen "$RUN" --select "$KEY" --at "$AT"
shot va-wurfbild "$RUN" --wurfbild --at "$AT"
shot va-kurzbericht "$RUN" --statistik
shot va-wuerfe "$RUN" --bericht wuerfe
shot va-spieler "$RUN" --bericht spieler
shot va-matrix "$RUN" --matrix
shot va-playlists "$RUN" --playlists --at "$AT"

# wie die Browser-Bilder: 1440 breit, JPEG
for f in "$WORK"/png/*.png; do
  b="$(basename "$f" .png)"
  if command -v sips >/dev/null; then
    sips -Z 1440 -s format jpeg -s formatOptions 85 "$f" --out "$OUT/$b.jpg" >/dev/null
  else
    ffmpeg -y -v error -i "$f" -vf "scale=1440:-2" -q:v 3 "$OUT/$b.jpg"
  fi
done
