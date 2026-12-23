#!/bin/sh
# Regenerates the golden files of hb_cv from real OpenCV.
#
#   crates/cv/golden/gen.sh [keyframe.jpg [keyframe2.jpg]]
#
# Needs the OpenCV build the Go tool links (make opencv; default prefix
# ~/.local/opencv/4.13.0-onnx) and a C++17 compiler. Writes the synthetic goldens to
# crates/cv/testdata/ and, with a keyframe JPEG, the frame-derived ones to
# crates/cv/testdata/local/ (git-ignored). The second keyframe (default: the next one of
# the fixture) is the other image of the feature matching goldens.
#
# ONLY="draw feat" limits the run to some generators (base = gen.cpp, draw =
# gen_draw.cpp, feat = gen_feat.cpp).
set -eu
here=$(cd "$(dirname "$0")" && pwd)
prefix=${OPENCV_PREFIX:-$HOME/.local/opencv/4.13.0-onnx}
export PKG_CONFIG_PATH="$prefix/lib/pkgconfig${PKG_CONFIG_PATH:+:$PKG_CONFIG_PATH}"
kf=$HOME/hb/m2/runs/leonberg-2026-09-20-h1/keyframes
jpg=${1:-$kf/kf_00_f003486.jpg}
jpg2=${2:-$(ls "$kf"/kf_01_*.jpg 2>/dev/null | head -1)}
only=${ONLY:-base draw feat}
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
out="$here/../testdata"
for g in $only; do
    case $g in
        base) src=gen.cpp ;;
        *) src=gen_$g.cpp ;;
    esac
    c++ -std=c++17 -O1 "$here/$src" $(pkg-config --cflags --libs opencv4) \
        -Wl,-rpath,"$prefix/lib" -o "$tmp/gen_$g"
    if [ -f "$jpg" ]; then
        mkdir -p "$out/local"
        "$tmp/gen_$g" "$out" "$out/local" "$jpg" ${jpg2:+"$jpg2"}
    else
        echo "note: $jpg not found, only synthetic goldens" >&2
        "$tmp/gen_$g" "$out"
    fi
done
