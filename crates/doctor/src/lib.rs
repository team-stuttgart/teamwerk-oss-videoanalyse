//! Implements `hb doctor`: a self-test of the single-file build on the target computer
//! (embedded files, models, ONNX Runtime with CoreML/DirectML, SAM 3.1 on the GPU).
//! Port of internal/doctor.
//!
//! Output as in Go, with these differences that follow from the Rust build:
//! - "ONNX Runtime: …" names the statically linked runtime (hb_infer::library_path)
//!   instead of a dylib path.
//! - The ONNX Runtime backend line names a backend of hb_infer (coreml, directml, ort-cpu);
//!   the OpenCV-DNN fallback of Go is gone.

use std::path::Path;
use std::process::Command;
use std::time::Instant;

use anyhow::{Result, anyhow};

fn sysctl(name: &str) -> String {
    match Command::new("sysctl").args(["-n", name]).output() {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).trim().to_string(),
        _ => "?".into(),
    }
}

/// Go's runtime.GOOS for the build target.
fn go_os() -> &'static str {
    match std::env::consts::OS {
        "macos" => "darwin",
        o => o,
    }
}

/// Go's runtime.GOARCH for the build target.
fn go_arch() -> &'static str {
    match std::env::consts::ARCH {
        "aarch64" => "arm64",
        "x86_64" => "amd64",
        "x86" => "386",
        a => a,
    }
}

/// Run prints the checks; video (optional, "" = none) is used for the SAM 3.1 timing.
/// Returns an error if a required check fails.
pub fn run(video: &str, from: i64) -> Result<()> {
    let mut ok = true;
    let mut fail = |msg: String| {
        ok = false;
        println!("FEHLER {msg}");
    };
    println!("System: {}/{}, {}, {} GB Speicher", go_os(), go_arch(), sysctl("machdep.cpu.brand_string"), mem_gb(&sysctl("hw.memsize")));
    match hb_assets::dir() {
        Err(e) => fail(format!("eingebettete Dateien: {e:#}")),
        Ok(None) => println!("Eingebettete Dateien: keine (kein Apple-Silicon-Build)"),
        Ok(Some(dir)) => println!("Eingebettete Dateien: {}", dir.display()),
    }
    println!("ONNX Runtime: {}", hb_infer::library_path());
    let md = hb_modeldir::dir();
    let md_s = md.to_string_lossy().into_owned();
    let files = hb_setup::files();
    let mut missing = 0;
    for f in &files {
        let in_models = hb_modeldir::resolve(hb_gocompat::join_path("models", &f.path));
        if std::fs::metadata(&in_models).is_err() && std::fs::metadata(Path::new(&hb_gocompat::join_path(&md_s, &f.path))).is_err() {
            missing += 1;
            fail(format!("Modell fehlt: {} (hb setup)", f.path));
        }
    }
    if missing == 0 {
        println!("Modelle: alle {} vorhanden ({})", files.len(), md.display());
    }
    // ONNX Runtime with the smallest model (re-identification), CoreML first.
    let t0 = Instant::now();
    let spec = hb_infer::Spec {
        path: "models/osnet_x0_25_msmt17.onnx".into(),
        in_shape: vec![16, 3, 256, 128],
        out_shapes: vec![vec![16, 512]],
        ..Default::default()
    };
    match hb_infer::open(&spec, hb_infer::AUTO) {
        Err(e) => fail(format!("ONNX Runtime: {e:#}")),
        Ok(mut s) => {
            let load = t0.elapsed();
            let t1 = Instant::now();
            const N: u32 = 10;
            for _ in 0..N {
                let _ = s.run();
            }
            // Go: float64(time.Since(t1).Milliseconds())/n (whole milliseconds)
            let ms = t1.elapsed().as_millis() as f64 / N as f64;
            println!("ONNX Runtime: Backend {}, Laden {:.1} s, Re-ID {:.1} ms je 16 Personen", s.backend(), load.as_secs_f64(), ms);
        }
    }
    match hb_sam3::helper() {
        Err(e) => println!("SAM 3.1: {e:#}"),
        Ok(h) if video.is_empty() => println!("SAM 3.1: Helfer {}; für die Zeitmessung --video angeben", h.display()),
        Ok(_) => match hb_sam3::bench(video, from, 5) {
            Err(e) => fail(format!("SAM 3.1: {e:#}")),
            Ok(line) => println!("SAM 3.1: {line}"),
        },
    }
    if !ok {
        return Err(anyhow!("Selbsttest mit Fehlern"));
    }
    println!("Selbsttest ok.");
    Ok(())
}

/// Memory in GB from sysctl hw.memsize (Go: fmt.Sscan into int64, 0 if unreadable).
fn mem_gb(memsize: &str) -> String {
    let b: i64 = memsize.split_whitespace().next().and_then(|s| s.parse().ok()).unwrap_or(0);
    format!("{:.0}", b as f64 / (1u64 << 30) as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn go_names() {
        if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
            assert_eq!((go_os(), go_arch()), ("darwin", "arm64"));
        }
        if cfg!(all(windows, target_arch = "x86_64")) {
            assert_eq!((go_os(), go_arch()), ("windows", "amd64"));
        }
    }

    #[test]
    fn mem() {
        assert_eq!(mem_gb("68719476736"), "64");
        assert_eq!(mem_gb("17179869184\n"), "16");
        assert_eq!(mem_gb("?"), "0");
    }
}
