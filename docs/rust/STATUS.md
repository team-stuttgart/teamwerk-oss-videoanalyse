# Rust port: status and how to continue

Branch `feat/rust-port`. Conventions: `PORTING.md`. Per-crate validation results: `VALIDATION.md`.
Every commit on this branch builds and passes `cargo test --workspace` (golden tests that need
local fixture data skip themselves when the data is missing).

## Done (committed, validated against Go)

| Area | Crates | hb commands in Rust |
|---|---|---|
| Infrastructure | gocompat (Go float/JSON/CSV/sort/path), cliutil (Go flag), usererr, rundir, la, mathrand, gorand, testutil | `set-video` |
| Calibration | camera, court, npz, annotations, geometry, bundle, registration, kfgraph, kfdata, shotgeo, track, synth, solve | `solve`, `propose` |
| Base | events, timesync, boardtime, teams, ball, balltrack, mot, ballistics, modeldir, analyze, assets, sam3, setup, detectapi, doctor | `setup`, `doctor` |
| Tracking/possession | detections, tracks, identity, possession, goals | `keyframes`, `detect`, `players`, `possession`, `ball-sam3`, `goals`, `track`, `scoreboard`, `overlay`, `snapshot`, `tracking-video`, `analysis-video`, `shotmap`, `analyze`, `possession-label`, `annotate`, `shots` |
| Shots/ball | shots, shotviz, ballcmd | `ball` |
| Analyses | stats, report | `stats`, `report` |
| Replacements for C/C++ deps | cv (OpenCV core ops, drawing, KLT, SIFT, FLANN; pixel-exact), video (AVFoundation/MF, no ffmpeg), infer (ONNX Runtime 1.23.2 static, CoreML) | – |

## In progress / open (in this order)

1. ~~hb_cv extensions~~ done (drawing, text, KLT, SIFT, FLANN; exact vs OpenCV).
2. ~~detectapi, doctor~~ done (`setup`, `doctor`, `ball-sam3 --detect-url`).
3. **Vision-dependent packages**: all done (vision, jersey, detect, players, tracker, keyframes,
   overlay, scoreboard, trackviz, analysis, goalscmd). `analyze` done.
4. **Interactive windows**: all done (`possession-label`, `annotate`, `shots`).
   All hb commands of main (5dd02ca) are ported — see "Catch up with main" below.
   Manual checks: MANUAL_TESTS.md.
5. **Release packaging**: macOS done — `make m2` builds `bin/hb-m2` (41 MB, one file,
   only system frameworks linked, hb-sam3 embedded and unpacked to ~/Library/Caches/hb;
   `hb doctor` ok); `make m2-dist` → `dist/hb-m2.tar.gz`. Windows: `make windows`
   (cargo-xwin) prepared, not yet built: this Mac has Homebrew Rust without rustup, so no
   Windows target; needs `rustup` + `cargo install cargo-xwin` first.
6. **Windows verification** on real hardware: Media Foundation video backend, DirectML
   (DirectML.dll import at load time), SAM 3 has no Windows backend (MLX is macOS only).

## Catch up with main (done 2026-12-16)

All Go changes of `origin/main` up to 5dd02ca (`git log c1154dd..origin/main -- cmd internal`) are
ported: `hb` lists the same 36 commands with the same usage text as Go.

| Area | Crates | Commits | E2E vs Go |
|---|---|---|---|
| infra | events (MatchFile), cliutil (Strings), rundir | 7c3c965 | tests |
| analysis chain | patterns, scenes, phases (new); stats; hb `phases`, `scenes`, `analyze` | 61daa5e … 47b5680 | SAME (players.csv: Go nondeterministic) |
| identity/players/detect/jersey/infer/solve | identity, players, detect, jersey, infer, solve; `propose --from` | a7a8375 … 929e842 | players SAME (digits.json CLOSE), detect SAME, propose SAME/CLOSE, `--from` DIFF (JPEG decode, see VALIDATION.md) |
| game library | library (new); hb `status`, `step`, `reset`, `games`, `new`, `court`; `set-video` probes | 7d4c1c8 | 45 scenarios SAME; `court` CLOSE (court sin/cos via libm) |
| TeamWERK | teamwerk (new, ureq + rustls, Mozilla roots); hb `teamwerk serve` | c5314bd | fake-server session SAME; never tested against a real TeamWERK |
| clips | clips (new); hb `clips` | 0fae093 | outputs/VTT/chapters SAME; overlay rasterised with ab_glyph (1261 edge pixels differ) |

Decision taken while the owner was away (revisit if wanted): `clips` keeps calling external
`ffmpeg`/`ffprobe` exactly like Go (option a); every other command still needs no ffmpeg.

Not ported on purpose: `HB_CPUPROFILE` (Go pprof); the three-stage detect pipeline (no output
effect, see VALIDATION.md).

Findings in Go (fix there, Rust mirrors or deviates as noted):
- `hb phases` without scoreboard.csv failed although the code meant to continue with a hint;
  fixed in Go (d6c9d42) and in Rust (phases and scenes check for the file first).
- teamwerk stream: `master_url` is used without a same-host check, ffmpeg gets no protocol
  whitelist. Rust fixed both (VALIDATION.md); the same fix for Go is PR #2.

## Catch up with the last Go state (done 2026-12-17)

The Go commits after 5dd02ca up to the removal of Go (d6c9d42) are ported:

| Area | Crates | Go commits |
|---|---|---|
| colour groups before detection: `hb teams` (k-means groups, role proposal per colour family, example crops with Re-ID, teams_proposal.json); people on the keyframes and ±0.5/1 s when no detections exist; role by colour and look (exemplar classifier) in `hb teams` and `hb players`; `group_of`/`appearance` in teams.json; seated people at both sidelines are no examples | teams (appearance, propose), detect (keyframes), detections (embedding codec), players (teamsprop), video (`read_near`), hb `teams` | d7b4fa1, 99d63c4, 0b7a872, a0c333d |
| step order: teams right after solve; `about` text per step; `scoreboard: "keine"` in match.json | library | a0c333d, 61de086 |
| substitution zone on the bench side (match.json `bench_side` or detected), gaps away from the zone keep the number, one number per piece | court, events, identity, players | d3ffdcb, 199a78f |
| scoreboard keyframe-rotation fallback | scoreboard | 61de086 |
| `hb detect` resume trims what was written after the marker; marker written atomically | detections (resume), detect | 5718409 |

Effect on the test excerpt (C, 5 min): zone/gap linking cut identity jumps from 11.6 to
3.2 per minute; the look classifier then raises field positions with a number from 94.8 to
97.1 % and numbered tracks from 27 to 31, interpolated points −28 %, ghosts 3.6 → 3.0 %
(identity jumps 4.4 per minute).

Format note: teams_proposal.json writes `"samples": []` where Go wrote `null` (the viewer
reads lists only).

## Follow-ups found during validation

- JPEG decode not libjpeg-exact → `track` poses differ up to 0.19°. Fix: port libjpeg-turbo's
  decoder path (islow IDCT + fancy upsampling) into hb_cv for exact pixels.
- `track` ~7× slower than Go: parallelise SIFT (results are sorted afterwards, so safe).
- Residual tracker divergence at one anchor frame with identical pixels (max 0.0067°):
  likely an edge case in SIFT/FLANN/RANSAC, not investigated.
- JPEG encode uses 4:4:4; OpenCV uses 4:2:0 → switch hb_cv's encoder to 4:2:0 (closer to Go, smaller files).
- AA court lines in `snapshot`: a few hundred pixels per image differ (subpixel rounding, FMA/libm suspected).
- ORT CPU in Rust ~3× slower than Go for detect (static ORT build: MLAS/threading?); CoreML equal.
- Go FrameSource on VFR video: timestamps after seek differ from sequential decode (~11 frames);
  check whether the Rust FrameSource behaves the same (it mirrors AVFoundation) and whether it matters for `shots`.
- `hb setup` hashing 4× slower than Go (sha2 without ARMv8 SHA instructions?).

## Known deviations (details in VALIDATION.md)

- Go nondeterminism reproduced deterministically (map iteration ties), e.g. stats/players.csv.
- solve: LM end point differs ≤2e-7 relative (1-ulp effects, FMA, libm).
- No OpenCV-DNN backend; new backend `directml`; ORT_LIB obsolete.
- JPEG encode/decode not byte-identical to libjpeg.
- hb_assets `unpacks_go_archive` failed once during a parallel workspace build; not
  reproducible in 15 reruns.

## How to continue

```bash
cd rust
cargo test --workspace                  # everything green
cargo build --release -p hb
python3 validate/compare.py -- stats --run RUN   # Go vs Rust on the Leonberg run
```

Reference Go binary: `make build` (needs OpenCV from `make deps`). Fixture:
`~/hb/m2/runs/leonberg-2026-09-20-h1` (local only, personal data, never commit).
Port the next open item following PORTING.md, validate, add a VALIDATION.md row, update this
file, commit.
