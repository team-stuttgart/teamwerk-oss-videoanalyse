use super::*;
use std::path::PathBuf;

fn models_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../models")
}

// The models are downloaded by `make models` and not part of the repository; tests
// that need one are skipped without it.
fn model_spec(file: &str, in_shape: &[i64], out_shape: &[i64]) -> Option<Spec> {
    let p = models_dir().join(file);
    if std::fs::metadata(&p).is_err() {
        eprintln!("models/{file} fehlt (make models)");
        return None;
    }
    Some(Spec {
        path: p.to_string_lossy().into_owned(),
        in_shape: in_shape.to_vec(),
        out_shapes: vec![out_shape.to_vec()],
        ..Default::default()
    })
}

fn osnet_spec() -> Option<Spec> {
    model_spec("osnet_x0_25_msmt17.onnx", &[16, 3, 256, 128], &[16, 512])
}

/// Replaces Go's TestORTMatchesOpenCV (no OpenCV-DNN any more): the accelerated backend
/// of the platform must stay close to ORT on the CPU. Tolerance 5e-2 instead of Go's 1e-3
/// (CPU vs CPU there): CoreML computes in float16 on GPU/ANE; on osnet the difference is
/// 0.60 at max |out| 23.9 (2.5 %), the same in Go (bit-identical CoreML outputs).
#[test]
fn accelerated_matches_cpu() {
    let Some(spec) = osnet_spec() else { return };
    let accel = if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        COREML
    } else if cfg!(windows) {
        DIRECTML
    } else {
        eprintln!("kein beschleunigtes Backend auf dieser Plattform");
        return;
    };
    let mut a = open(&spec, ORT_CPU).unwrap();
    let mut b = match open(&spec, accel) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("{accel} nicht verfügbar: {e:#}");
            return;
        }
    };
    let mut rng = hb_mathrand::Rand::new(1);
    let n = a.input().len();
    for i in 0..n {
        let v = rng.norm_float64() as f32;
        a.input()[i] = v;
        b.input()[i] = v;
    }
    a.run().unwrap();
    b.run().unwrap();
    let (oa, ob) = (a.output(0), b.output(0));
    let (mut max_diff, mut max_abs) = (0f64, 0f64);
    for i in 0..oa.len() {
        max_diff = max_diff.max(((oa[i] - ob[i]) as f64).abs());
        max_abs = max_abs.max((oa[i] as f64).abs());
    }
    assert!(
        max_diff <= 5e-2 * max_abs.max(1.0),
        "ORT und {accel} weichen ab: max. Differenz {max_diff:.2e} (max. Betrag {max_abs:.2e})"
    );
}

#[test]
fn auto_backend() {
    let Some(spec) = osnet_spec() else { return };
    let s = open(&spec, AUTO).unwrap();
    let want = if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        COREML
    } else if cfg!(windows) {
        DIRECTML
    } else {
        ORT_CPU
    };
    // DirectML needs a D3D12 device; without one Auto falls back to the CPU.
    if cfg!(windows) && s.backend() == ORT_CPU {
        return;
    }
    assert_eq!(s.backend(), want);
}

#[test]
fn unknown_backend() {
    let Some(spec) = osnet_spec() else { return };
    let err = open(&spec, "gpu-magic")
        .err()
        .expect("unbekanntes Backend muss einen Fehler liefern");
    assert_eq!(
        err.to_string(),
        r#"unbekanntes Backend "gpu-magic" (erlaubt: auto, coreml, directml, ort-cpu)"#
    );
    // The OpenCV-DNN backend of the Go version no longer exists.
    assert!(open(&spec, "opencv-dnn").is_err());
}

#[test]
fn missing_model() {
    let spec = Spec {
        path: "models/does_not_exist.onnx".into(),
        in_shape: vec![1],
        out_shapes: vec![vec![1]],
        ..Default::default()
    };
    let err = open(&spec, AUTO).err().unwrap();
    assert_eq!(
        err.to_string(),
        "Modell fehlt: models/does_not_exist.onnx (make models)"
    );
}

#[test]
fn wrong_output_shape() {
    let Some(mut spec) = osnet_spec() else { return };
    spec.out_shapes = vec![vec![16, 511]];
    let err = open(&spec, ORT_CPU)
        .err()
        .expect("falsche Ausgabeform muss einen Fehler liefern");
    assert!(
        err.to_string()
            .starts_with("Backend ort-cpu nicht nutzbar: "),
        "{err:#}"
    );
}

fn read_f32(p: &std::path::Path) -> Vec<f32> {
    std::fs::read(p)
        .unwrap()
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| f32::from_le_bytes(*c))
        .collect()
}

/// Cross-check against outputs dumped by the Go implementation (onnxruntime_go + ORT
/// 1.23.2 dylib). Set HB_INFER_GOLDEN to the dump directory; skipped otherwise.
/// Inputs: seeded Go math/rand normals (regenerated here with hb_mathrand and compared
/// with Go's dump) or, for YOLOX, a letterboxed keyframe blob read from the dump.
#[test]
fn golden_vs_go() {
    let Some(dir) = std::env::var_os("HB_INFER_GOLDEN").map(PathBuf::from) else {
        eprintln!("HB_INFER_GOLDEN nicht gesetzt");
        return;
    };
    #[allow(clippy::type_complexity)]
    let cases: &[(&str, &str, &[i64], &[i64], i64)] = &[
        (
            "osnet",
            "osnet_x0_25_msmt17.onnx",
            &[16, 3, 256, 128],
            &[16, 512],
            1,
        ),
        (
            "ppocr",
            "ppocr_en_rec.onnx",
            &[1, 3, 48, 160],
            &[1, 20, 438],
            2,
        ),
        (
            "crnn",
            "text_recognition_CRNN_EN_2021sep.onnx",
            &[1, 1, 32, 100],
            &[24, 1, 37],
            3,
        ),
        (
            "yolox_s",
            "yolox_s.onnx",
            &[1, 3, 640, 640],
            &[1, 8400, 85],
            0,
        ),
        (
            "yolox_m",
            "yolox_m.onnx",
            &[1, 3, 640, 640],
            &[1, 8400, 85],
            0,
        ),
    ];
    let mut cpu_identical = true;
    for &(name, file, ins, outs, seed) in cases {
        let Some(spec) = model_spec(file, ins, outs) else {
            continue;
        };
        let go_in = read_f32(&dir.join(format!("{name}.in.f32")));
        if seed != 0 {
            let mut rng = hb_mathrand::Rand::new(seed);
            let mine: Vec<f32> = (0..numel(ins)).map(|_| rng.norm_float64() as f32).collect();
            assert!(
                mine.iter()
                    .zip(&go_in)
                    .all(|(a, b)| a.to_bits() == b.to_bits()),
                "{name}: Eingabe weicht ab"
            );
        }
        for backend in [ORT_CPU, COREML] {
            if backend == COREML && !cfg!(target_os = "macos") {
                continue;
            }
            let mut s = open(&spec, backend).unwrap();
            let mut prev: Option<Vec<f32>> = None;
            for run in 0..2 {
                s.input().copy_from_slice(&go_in);
                s.run().unwrap();
                let got = s.output(0);
                let want = read_f32(&dir.join(format!("{name}.{backend}.{run}.out0.f32")));
                assert_eq!(got.len(), want.len());
                let (mut ndiff, mut max_abs, mut max_rel, mut scale) = (0usize, 0f64, 0f64, 0f64);
                for (a, b) in got.iter().zip(&want) {
                    scale = scale.max((*b as f64).abs());
                    if a.to_bits() != b.to_bits() {
                        ndiff += 1;
                        let d = (*a as f64 - *b as f64).abs();
                        max_abs = max_abs.max(d);
                        max_rel = max_rel.max(d / (*b as f64).abs().max(1e-6));
                    }
                }
                let same_as_prev = prev.as_ref().map(|p| p == got);
                eprintln!(
                    "golden {name:8} {backend:7} run {run}: {ndiff}/{} values differ, max abs {max_abs:.3e}, max rel {max_rel:.3e} (max |out| {scale:.3e}), run-to-run same: {same_as_prev:?}",
                    got.len()
                );
                if backend == ORT_CPU && ndiff > 0 {
                    cpu_identical = false;
                }
                if backend == COREML {
                    // CoreML may pick other kernels/precision; stay close.
                    assert!(
                        max_abs <= 1e-2 * scale.max(1.0),
                        "{name} coreml: max abs {max_abs:.3e}"
                    );
                }
                prev = Some(got.to_vec());
            }
        }
    }
    assert!(cpu_identical, "ORT CPU nicht bitgleich mit Go");
}

#[test]
fn warmup_conv_model_runs() {
    // The hand-encoded model must load and run (on SME CPUs through KleidiAI).
    let c = 16;
    let mut sess = ort::session::Session::builder().unwrap().commit_from_memory(&conv_model(c)).unwrap();
    let x = Tensor::<f32>::from_array((vec![1, c, 3, 3], vec![1f32; (c * 9) as usize])).unwrap();
    let w = Tensor::<f32>::from_array((vec![2, c, 3, 3], vec![1f32; (2 * c * 9) as usize])).unwrap();
    let out = sess.run(ort::inputs!["X" => x, "W" => w]).unwrap();
    let (shape, y) = out["Y"].try_extract_tensor::<f32>().unwrap();
    assert_eq!(&**shape, &[1, 2, 3, 3]);
    // centre: all 9 taps inside, corner: 4 taps inside (padding counts zero)
    assert_eq!(y[4], (c * 9) as f32);
    assert_eq!(y[0], (c * 4) as f32);
    kleidiai_warmup();
}
