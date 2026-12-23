# Numerical compatibility

`hb` was originally written in Go with OpenCV and was ported to Rust. The port reproduced the old
results, byte for byte where possible. Some code therefore looks more complicated than necessary. Keep
in mind when changing it:

- **`hb_cv`** imitates the rounding of OpenCV 4.13 on arm64, see
  [its README](../../crates/cv/README.md). Only the functions that `hb` needs exist.
- **`hb_gocompat`, `hb_mathrand`, `hb_gorand`** reproduce number formats, sorting of ties, JSON, CSV and
  random numbers of Go. Write result files with `hb_rundir::write_json` and `hb_gocompat::csv`, not
  directly with `serde_json`.
- **`mul_add`** stands where the original fused multiplication and addition. Replacing it changes last
  digits.
- **Random numbers** have fixed seeds; results are reproducible.
- `serde_json` needs the feature `float_roundtrip`; without it, values change when read and written.

Known deviations from the original:

| Area | Deviation |
|---|---|
| JPEG decoding | differs slightly from libjpeg; camera direction by 0.011° in the median, at most 0.19° |
| `solve` | end point differs by up to 2·10⁻⁷ relative |
| FLANN matching | OpenCV depended on thread placement; Rust keeps one state per thread |
| ties | Go used random map order; Rust uses a fixed order |
| rendered videos | other encoder, same frames and times |
