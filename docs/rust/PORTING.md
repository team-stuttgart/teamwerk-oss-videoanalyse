# Porting hb from Go to Rust

Goal: one self-contained `hb` binary for macOS (arm64) and Windows (x64), with the same
behaviour as the Go implementation. The Go code under `cmd/` and `internal/` stays the
reference until the port has caught up; every ported piece is validated against it.

## Layout

- `rust/crates/<pkg>` = Go package `internal/<pkg>`, crate name `hb_<pkg>`. Dependencies
  between crates mirror the Go imports (`hb_la = { path = "../la" }`).
- `rust/crates/hb` = `cmd/hb`. One module per sub command in `src/cmd/`, registered in
  `src/cmd/mod.rs`.
- Shared infrastructure:
  - `hb_usererr`: `user_err!(...)` / `hb_usererr::is(&err)` (Go `usererr.New` / `usererr.Is`).
  - `hb_gocompat`: Go-identical output. `format_g` (`%v`, `%g` of a float64),
    `format_g_prec` (`%.2g`), `format_f_shortest` (`strconv.FormatFloat(x, 'f', -1, 64)`),
    `quote` (`%q`), `json_marshal` / `json_marshal_indent` (encoding/json, incl. float
    format and HTML escaping), `csv::{Reader, Writer}` (encoding/csv),
    `sort::slice` (`sort.Slice`, same tie order as Go), `sort::sort_func` (`slices.SortFunc`).
  - `hb_cliutil`: Go `flag.FlagSet` port (same syntax, errors, usage text) and
    `parse_interspersed`.
  - `hb_rundir`: run.json, `write_json` (MarshalIndent "  ", atomic), `read_json`.
  - `hb_la`: `Vec2`/`Vec3`/`Mat3` as arrays with traits `V2`, `V3`, `M3` (method names as
    in Go, `madd`/`mscale` for matrix add/scale), `svd3`, `nearest_rotation`, `median`, …

## Rules

1. **Translate, don't redesign.** Same algorithms, same constants, same order of floating
   point operations, same file formats, same user-facing (German) messages. Keep the doc
   comments (English). Rust idioms are fine where they don't change results.
2. **Output must match byte for byte** where possible:
   - Floats in text: `%.2f` → `{:.2}` (identical rounding), `%v`/`%g` → `format_g`.
   - JSON: never `serde_json::to_string*` for output; use `hb_gocompat::json_marshal*` or
     `hb_rundir::write_json`. Go nil slices encode as `null`: model them as `Option<Vec<T>>`
     or use `serialize_with = "hb_gocompat::nil_if_empty"` where Go leaves them nil.
     Go maps encode with sorted keys → `BTreeMap`. `omitempty` → `skip_serializing_if`.
     Go decodes `null` into an empty slice → `deserialize_with = "hb_gocompat::null_as_empty"`.
   - CSV: `hb_gocompat::csv`.
   - Sorting: `sort.Slice`/`slices.SortFunc` → `hb_gocompat::sort::slice`/`sort_func`
     (unstable, Go tie order). `sort.SliceStable`/`slices.SortStableFunc` → `sort_by`.
   - Go map iteration is random; if Go code iterates a map and the result depends on the
     order, it is nondeterministic in Go too: note it, use a sorted order.
3. **Paths:** Go's `filepath.Join` cleans the result (`./X` + `a` → `X/a`). Where a joined
   path is printed or stored, use `hb_gocompat::join_path` / `clean_path`, not `Path::join`.
4. **Integers:** Go `int` is 64-bit → `i64` (or `usize` for indices). Integer division
   truncates toward zero in both languages. `math.Round` = `f64::round`.
5. **Errors:** `anyhow::Result`. `fmt.Errorf("%s: %w", p, err)` →
   `.with_context(|| p.to_string())` (prints `p: err` with `{:#}`). Keep message texts.
6. **Tests:** port every Go `_test.go` of the package to Rust tests (same cases, same
   expected values). Run with `cargo test -p hb_<pkg>`.
7. **End-to-end:** once a sub command exists in Rust, compare it with the Go binary on the
   Leonberg run:

   ```bash
   cd rust && cargo build --release
   python3 validate/compare.py -- stats --run RUN
   ```

   `compare.py` copies the fixture (`~/hb/m2/runs/leonberg-2026-09-20-h1`) twice, runs
   `bin/hb` (Go, `make build`) and `rust/target/release/hb`, and compares exit code,
   stdout/stderr and every written file: SAME (bytes), CLOSE (numbers within 1e-9
   relative), DIFF. Expected sources of CLOSE: Go fuses `a*b+c` into FMA on arm64 and has
   its own `math.Sin/Exp/Log/Pow`; Rust uses the system libm. A DIFF must be understood
   and either fixed or documented in `rust/VALIDATION.md`.
8. **No OpenCV.** Pure Rust crates only (image processing: `image`, `imageproc`; ONNX:
   `ort`; video: decided in the vision port). Packages that need gocv are ported last.

## Status

See `rust/VALIDATION.md`.
