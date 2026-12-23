# hb_cv

Pure-Rust replacement for the OpenCV 4.13 functions hb calls through gocv. Only the code
paths hb uses are implemented (depths, channel counts, interpolation, border modes as in
`grep -rn 'gocv\.' internal/`).

## Which OpenCV is the reference

The Go tool links the OpenCV built by `make opencv` (`~/.local/opencv/4.13.0-onnx`). On
arm64 that build contains two HALs, consulted before OpenCV's own code: **KleidiCV**
(first) and **carotene** (second). They round differently from OpenCV's generic code, so
this crate reproduces the dispatch:

| Operation (as hb calls it) | Implementation reproduced |
|---|---|
| `cvtColor` BGR2GRAY 8U | carotene `bgr2gray` (15-bit coefficients) |
| `cvtColor` BGR2Lab 8U | OpenCV `RGB2Lab_b` (integer, softfloat tables incl. its `cbrt`) |
| `resize` LINEAR 8UC1 | carotene `resizeLinearOpenCV` (7-bit weights; 11-bit "downsample" for scale in (1, 2]); KleidiCV for exact 2x/4x upscale and for exact 2x downscale of images >= 150000 px |
| `resize` LINEAR/CUBIC 8UC3, CUBIC 8UC1, NEAREST | OpenCV generic (fixed point, SIMD rounding of the vertical pass) |
| `resize` AREA 8U | carotene for scale exactly 2, 4, 0.5; OpenCV fast integer path; OpenCV generic area (float) |
| `addWeighted` 8U | carotene (f32, fused multiply-add, vector/scalar tail rounding) |
| `threshold` incl. OTSU, `absdiff`, `min`, `bitwise_*` | exact integer ops |
| `remap` LINEAR 8UC1 | KleidiCV float bilinear; 8UC3: OpenCV fixed point (1/32 px, 15-bit weights) |
| `warpPerspective` 8UC3 | OpenCV generic (block-wise double coordinates, fixed point sampling) |
| `getPerspectiveTransform` | OpenCV LU solve (contracted multiply-adds) |
| `connectedComponentsWithStats` | own union-find; labels numbered like Spaghetti (first 2x2 block in scan order) |
| `NMSBoxes`, `blobFromImage`, `Laplacian` (ksize 1, CV_64F), `meanStdDev`, `copyMakeBorder`, `hconcat`/`vconcat`, `morphologyEx` OPEN with 2x2 rect | OpenCV semantics |

### Drawing and features (`draw`, `klt`, `sift`, `flann`, `vision`)

| Operation (as hb calls it) | Implementation reproduced |
|---|---|
| `line`, `rectangle`, `circle`, `ellipse`, `polylines`, `drawMarker` (LINE_8, LINE_AA, any thickness, shift) | `drawing.cpp` integer rasterisers (`Line`, `Line2`, `LineAA`, `FillConvexPoly`, `FillEdgeCollection`, `Circle`, `EllipseEx`, `ThickLine`) |
| `putText` / `getTextSize` FONT_HERSHEY_SIMPLEX | Hershey glyphs for ASCII 32..126 (`hershey.rs`, generated from `hershey_fonts.cpp`); every non-ASCII byte is drawn as `'?'` (so "ü" = "??", "–" = "???"), like OpenCV |
| `goodFeaturesToTrack` (min eigenvalue) | separable Sobel 8U→32F (fused multiply-adds of `RowVec_8u32f` / `SymmColumnSmallVec_32f`), unnormalised box filter with double running sums, 4-lane NEON `calcMinEigenVal` + scalar tail, libc-free corner sort/grid |
| `calcOpticalFlowPyrLK` | `buildOpticalFlowPyramid` (pyrDown, reflect-101 padding by the window), Scharr derivatives (KleidiCV, integer), the NEON branch of `LKTrackerInvoker` (lane-wise float accumulators) |
| `SIFT::create(n)->detectAndCompute` | `enable_precise_upscale = false` (KleidiCV `resize_linear_f32` 2x), softfloat Gaussian kernels, float separable blur, KleidiCV `exp_f32`, carotene `phase` / `magnitude` (bit-exact `FRECPE`/`FRSQRTE` emulation in `neon.rs`), libc++ `sort` / `nth_element` / `partition` order |
| `FlannBasedMatcher(KDTreeIndexParams(5), SearchParams(64)).knnMatch(k=2)` | randomized KD-tree with OpenCV's `cv::theRNG()` (MWC), `randShuffle`, libc++ heap order; per-thread RNG state and pooled heap capacity in `FlannState` |
| `internal/vision` helpers | `vision.rs` (`Text`, `TextOutlined`, `FillRectBlend`, `PasteBlend`, `CopyInto`, `PolylinesAA`, `KLTPairs`, `SIFTFeatures`, `MatchSIFT`, `Remap`, `Sharpness`, ...) |

FLANN caveat: OpenCV draws the KD-tree randomness from a thread-local RNG that is never
reseeded, so the Go tool's matches depend on which OS thread runs the cgo call and on what
that thread matched before (about 1-1.5 % of the ratio-test pairs change between RNG
states on a keyframe pair). `match_flann` keeps one state per Rust thread, which equals
OpenCV when all matching runs on one thread; `match_flann_with_state` takes the state
explicitly.

OpenCV is compiled by Apple clang with the default `-ffp-contract=on`: scalar `a*b + c`
expressions (and `vmlaq_f32`) become fused multiply-adds. The Rust code uses `mul_add`
exactly where the C++ code is contracted; the golden tests confirm the choice where it
matters (carotene resize, generic INTER_AREA, LU solve, carotene addWeighted).

Not bit-exact: JPEG decoding (zune-jpeg vs libjpeg-turbo, mean abs diff ~0.12 on a
keyframe) and JPEG encoding (bytes differ; quality semantics kept). PNG is lossless.

## Golden tests

```bash
cd rust
cargo test -p hb_cv --release --test golden -- --nocapture     # core ops
cargo test -p hb_cv --release --test draw -- --nocapture       # drawing, vision helpers
cargo test -p hb_cv --release --test features -- --nocapture   # KLT, SIFT, FLANN
```

- `testdata/*.bin`: synthetic inputs and OpenCV outputs (in git, about 5 MB).
- `testdata/local/*.bin`: derived from a real keyframe of the Leonberg fixture and larger
  stress cases (git-ignored). Tests that need them skip with a note when they are missing.

Regenerate both (needs the OpenCV prefix above and a C++17 compiler):

```bash
rust/crates/cv/golden/gen.sh [path/to/keyframe.jpg [path/to/keyframe2.jpg]]
ONLY="draw feat" rust/crates/cv/golden/gen.sh   # only some generators
```

Generators: `gen.cpp` (core ops), `gen_draw.cpp` (drawing, vision helpers),
`gen_feat.cpp` (KLT, SIFT, FLANN, the HAL math functions); shared code in `common.hpp`.
Drawing cases are op lists (`ops/<case>`, one row per call) replayed by `tests/draw.rs`.

`golden/gen.cpp` writes each file as `"HBG1"`, `u32` count, then per item `u16` name
length, name, `i32` depth (0 = u8, 4 = i32, 5 = f32, 6 = f64), rows, cols, channels and the
raw little-endian data. Item names carry the parameters (e.g.
`rs/c1n37x23/linear/20x13` = resize input `in/c1n37x23` with INTER_LINEAR to 20x13).

Targets: integer outputs identical, float outputs within 1e-5 relative.
