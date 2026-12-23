#!/bin/sh
# Regenerates the (local, git-ignored) goldens of hb_video from real OpenCV.
#
#   crates/video/golden/gen.sh [run_dir]
#
# Needs the OpenCV build the Go tool links (make opencv; default prefix
# ~/.local/opencv/4.13.0-onnx) and a C++17 compiler. Reads the video of the run
# (run.json → video.path; default: the Leonberg fixture) and its tracking.mp4 (an
# ffmpeg/libx264 output of the Go tool), writes crates/video/testdata/local/.
# The output contains frames of a video with minors: never commit it.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
prefix=${OPENCV_PREFIX:-$HOME/.local/opencv/4.13.0-onnx}
export PKG_CONFIG_PATH="$prefix/lib/pkgconfig${PKG_CONFIG_PATH:+:$PKG_CONFIG_PATH}"
run=${1:-$HOME/hb/m2/runs/leonberg-2026-09-20-h1}
video=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["video"]["path"])' "$run/run.json")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
c++ -std=c++17 -O1 "$here/gen.cpp" $(pkg-config --cflags --libs opencv4) \
    -Wl,-rpath,"$prefix/lib" -o "$tmp/gen"
out="$here/../testdata/local"
mkdir -p "$out"
rm -f "$out"/*.bgr "$out"/*.ops "$out"/*.seq
# frame times of some frames for Go's readAtTime (poses.csv: frame,time_s)
times=$(awk -F, 'NR>1 && ($1==1||$1==2||$1==100||$1==1740||$1==3486||$1==5000||$1==8867) {printf "%s%s:%s", sep, $1, $2; sep=","}' "$run/poses.csv")
printf '%s\n' "$video" > "$out/main.path"
HB_TIMES="$times" "$tmp/gen" "$video" "$out" main full
if [ -f "$run/tracking.mp4" ]; then
    printf '%s\n' "$run/tracking.mp4" > "$out/tracking.path"
    "$tmp/gen" "$run/tracking.mp4" "$out" tracking full
fi
