# Development

Further topics: [command line](cli.md) · [how recognition works](detection.md) ·
[manual tests](manual-tests.md) · [numerical compatibility](numerics.md)

Code comments are in English; messages of `hb` and the app are in German. Requirements and changes are
kept in German under `openspec/`.

## Quick start

```bash
make deps        # check Rust, install ffmpeg (Homebrew), download the models
make all         # bin/hb and bin/teamwerk-videoanalyse
make viewer-run RUN=runs/<run> VIDEO=<path>
make test-all    # clippy, tests, viewer checks; before every commit
```

Requirements:

- stable Rust (edition 2024) from <https://rustup.rs>
- `ffmpeg` and `ffprobe`, for video playback and `hb clips`, on Linux also for reading videos
- for SAM 3.1: Apple Silicon, Xcode 26 and the Metal toolchain
  (`xcodebuild -downloadComponent MetalToolchain`)

`hb` is a single executable with ONNX Runtime linked statically. It reads videos through AVFoundation
on macOS and Media Foundation on Windows.

| Target | Result |
|---|---|
| `make build` | `bin/hb` without SAM 3.1 |
| `make m2` | Apple Silicon: `bin/hb-m2` with embedded SAM 3.1 helper, copied to `bin/hb` |
| `make viewer` | `bin/teamwerk-videoanalyse` |
| `make models`, `make check-deps` | download and check the models; check requirements only |
| `make test`, `make vet` | tests and clippy for `hb` |
| `make viewer-test`, `make fmt` | format check, clippy and tests of the viewer; format the viewer |
| `make app [APP_ARCH=arm64\|x64]` | macOS app as ZIP |
| `make windows` | Windows app as ZIP, cross-compiled on a Mac (`brew install llvm lld`) |
| `make m2-dist` | `hb` with [instructions](../M2.md) and a local reference run; contains personal data |

`make help` lists all targets.

## Structure

`hb` and the viewer form one Cargo workspace. The viewer runs every step by calling `hb`.

```
crates/
  hb                              command line, one module per command
  camera, geometry, court, solve  camera model, calibration, image point <-> court position
  keyframes, tracker              key images, camera direction per frame
  detect, detections, infer       people and ball (YOLOX), file formats, ONNX Runtime
  teams, mot, players, identity   roles, tracking, shirt numbers across tracks
  jersey, scoreboard, boardtime   reading digits, timeline of the score
  ball, ballistics, balltrack     ball track, flights, 3D parabola
  goals, goalscmd, corners        goals in the video, scorers, corners
  phases, patterns, scenes        attacks, patterns, list of scenes
  stats, matchstats, report       statistics, evaluation, HTML report
  clips, overlay, trackviz        cut and rendered videos
  annotate, shotsui, possessionui windows for manual input
  library, rundir, teamwerk       games, steps, run directory, connection to TeamWERK
  video, vision, cv               reading and writing video, image processing
videoanalyse/                     the viewer (eframe/egui)
tools/sam3/                       SAM 3.1 helper hb-sam3 (Swift and MLX)
openspec/                         requirements and changes
```

## Connection to TeamWERK

`hb teamwerk serve` holds the session in memory and talks to the viewer through JSON lines. Only
`https` is accepted, except for the local computer. If *Angemeldet bleiben* is active, the refresh
token is stored in the system keychain (service `TeamWERK-VideoAnalyse`); its lifetime is set by the
server.

An analysis is stored as a ZIP attached to the video. `ANALYSIS_FILES` in
`crates/library/src/analysis.rs` lists the permitted files. **It must match the list in teamwerk-oss.**
`events.csv` (names from the match report) is never included, `match.json` only with sides and shirt
numbers, `run.json` without the local video path.

The former name SpielWERK remains in technical places (`SPIELWERK_*` variables, API paths,
`spielwerk_version` in the manifest). Do not rename them on one side only.

## Models and licences

`make models` and `hb setup` download the models from their original sources and check SHA-256.

| Model | Use | Licence |
|---|---|---|
| YOLOX-S, YOLOX-M | people, ball | Apache-2.0 (Megvii) |
| CRNN, PP-OCR | shirt numbers | Apache-2.0 (OpenCV Model Zoo, PaddleOCR) |
| OSNet `osnet_x0_25_msmt17` | recognising people again | code MIT (torchreid); weights trained on MSMT17, **research and non-commercial use only**; replace before any other use |
| SAM 3.1 | ball around goals | SAM License (Meta), accepted on download |

The apps also contain ffmpeg as a static GPL build, the Windows app DirectML and the Visual C++
runtime. Licences and origin are included in the packages.

## Data and tests

Videos, match reports and run directories are in `.gitignore`. Do not commit them, and use no names of
people, clubs or matches in code, tests or documentation. Tests that compare with local data
(`crates/*/testdata/local/`) skip themselves if it is missing.

Variables for test scripts:

| Variable | Effect |
|---|---|
| `HB_BIN`, `HB_MODELS` | path to `hb`, model directory |
| `HB_VAULT=off` | do not use the keychain |
| `HB_PIPELINE=0` | do not run detection alongside camera tracking |
| `HB_ORT_DEBUG=1`, `HB_ORT_SME=0\|1` | show backend per model; override SME detection |
| `SPIELWERK_SETTINGS` | other settings file |
| `SPIELWERK_TEST_*` | open a dialog or game directly, see `videoanalyse/src/library.rs` |

The viewer option `--screenshot <png>` saves the window and quits; `--keys` presses keys first.

## Release

1. Set the version in `Cargo.toml` and `videoanalyse/Cargo.toml` and merge it to `main`.
2. Run `make release VERSION=x.y.z` on a clean, current `main`. It tests, builds the three packages, sets
   the tag and creates the GitHub release:
   `teamwerk-videoanalyse-<version>-{macos-arm64,macos-x64,windows-x64}.zip`.
3. To publish it on a server, run `make publish-videoanalyse` in teamwerk-oss.

The macOS app is signed ad hoc and not notarised, the Windows app is not signed. Intel and Windows have
no SAM 3.1, because MLX runs only on Apple Silicon.
