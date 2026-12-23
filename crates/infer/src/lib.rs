//! Runs ONNX models locally on the fastest available backend: ONNX Runtime with CoreML on
//! Apple Silicon, with DirectML on Windows, ONNX Runtime on the CPU otherwise. A Session
//! has fixed input and output shapes (all models used here do). Port of internal/infer.
//!
//! Deviations from Go (deliberate):
//! - ONNX Runtime 1.23.2 (the version the Go build loads) is linked statically via the
//!   `ort` crate (pyke's prebuilt static libraries, CoreML EP on macOS, DirectML EP on
//!   Windows). There is no library to load at run time, so `ORT_LIB` and the
//!   `~/.local/onnxruntime` path are gone; `library_path()` describes the built-in runtime.
//! - The OpenCV-DNN fallback is dropped (no OpenCV). Auto tries CoreML → ORT CPU on Apple
//!   Silicon, DirectML → ORT CPU on Windows, ORT CPU elsewhere.
//! - New backend `directml` (Windows).

use std::collections::HashSet;
use std::path::Path;
use std::sync::Mutex;

use anyhow::{Result, anyhow, bail};
use ort::session::run_options::{HasSelectedOutputs, OutputSelector, RunOptions};
use ort::value::Tensor;

/// Backend names.
pub const AUTO: &str = "auto";
pub const COREML: &str = "coreml";
pub const DIRECTML: &str = "directml";
pub const ORT_CPU: &str = "ort-cpu";

/// Backends lists the selectable backends (for --backend).
pub const BACKENDS: &[&str] = &[AUTO, COREML, DIRECTML, ORT_CPU];

/// Version of the statically linked ONNX Runtime.
pub const ORT_VERSION: &str = "1.23.2";

/// Session runs one model. `input` fills the input tensor (NCHW float32), `run` computes,
/// `output(i)` returns output i. The buffers stay owned by the session; dropping it
/// closes it (Go: Close).
pub trait Session: Send {
    fn input(&mut self) -> &mut [f32];
    fn run(&mut self) -> Result<()>;
    fn output(&self, i: usize) -> &[f32];
    fn backend(&self) -> &'static str;
}

/// Spec describes a model and its fixed tensor shapes.
#[derive(Debug, Clone, Default)]
pub struct Spec {
    pub path: String,
    /// Tensor name ("" = first input).
    pub input: String,
    pub in_shape: Vec<i64>,
    /// Tensor names ("" = first output).
    pub outputs: Vec<String>,
    pub out_shapes: Vec<Vec<i64>>,
    /// ONNX Runtime threads of the session (0 = all cores)
    pub threads: usize,
    /// worker threads sleep when idle (sessions sharing the cores)
    pub no_spin: bool,
    /// CoreML: ML Program on the GPU instead of NeuralNetwork on all compute units (where
    /// CoreML prefers the Neural Engine). YOLOX is much faster on the GPU; OSNet is faster
    /// on the Neural Engine, and there it runs beside YOLOX instead of competing for the GPU.
    pub coreml_gpu: bool,
}

fn numel(s: &[i64]) -> usize {
    s.iter().product::<i64>() as usize
}

/// Describes where ONNX Runtime comes from (Go: the library path; for `hb doctor`).
pub fn library_path() -> String {
    if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        // Intel Mac: pyke has no static build; libonnxruntime.dylib lies next to hb
        format!("ONNX Runtime {ORT_VERSION}, libonnxruntime.dylib neben hb")
    } else {
        format!("eingebaut (ONNX Runtime {ORT_VERSION}, statisch gelinkt)")
    }
}

/// Whether ONNX Runtime is available (Go: the library file exists). Always true: it is
/// linked into the binary.
pub fn library_available() -> bool {
    true
}

/// Open creates a session on the requested backend. With Auto it tries the accelerated
/// backend of the platform (CoreML on Apple Silicon, DirectML on Windows), then ONNX
/// Runtime on the CPU, and reports why a faster backend was skipped (once per process).
pub fn open(spec: &Spec, backend: &str) -> Result<Box<dyn Session>> {
    let mut spec = spec.clone();
    spec.path = hb_modeldir::resolve(&spec.path)
        .to_string_lossy()
        .into_owned();
    if std::fs::metadata(&spec.path).is_err() {
        bail!("Modell fehlt: {} (make models)", spec.path);
    }
    let auto = backend.is_empty() || backend == AUTO;
    let mut try_: Vec<&str> = vec![backend];
    if auto {
        try_.clear();
        if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
            try_.push(COREML);
        }
        if cfg!(windows) {
            try_.push(DIRECTML);
        }
        try_.push(ORT_CPU);
    }
    let mut reasons: Vec<String> = Vec::new();
    for b in try_ {
        let res = match b {
            COREML => open_ort(&spec, COREML),
            DIRECTML => open_ort(&spec, DIRECTML),
            ORT_CPU => open_ort(&spec, ORT_CPU),
            _ => bail!(
                "unbekanntes Backend {} (erlaubt: {})",
                hb_gocompat::quote(b),
                BACKENDS.join(", ")
            ),
        };
        let err = match res {
            // Probe run: a backend that loads but cannot compute is skipped.
            Ok(mut s) => match s.run() {
                Ok(()) => {
                    note_fallback(&spec.path, &reasons);
                    return Ok(s);
                }
                Err(e) => e,
            },
            Err(e) => e,
        };
        reasons.push(format!("{b}: {err:#}"));
        if !auto {
            bail!("Backend {b} nicht nutzbar: {err:#}");
        }
    }
    bail!(
        "kein Backend nutzbar für {}: {}",
        spec.path,
        reasons.join("; ")
    )
}

static REPORTED: Mutex<Option<HashSet<String>>> = Mutex::new(None);

fn note_fallback(model: &str, reasons: &[String]) {
    let mut g = REPORTED.lock().unwrap();
    let reported = g.get_or_insert_with(HashSet::new);
    let base = Path::new(model)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    for r in reasons {
        if reported.insert(r.clone()) {
            println!("Hinweis: {r} übersprungen ({base})");
        }
    }
}

struct OrtSession {
    sess: ort::session::Session,
    in_name: String,
    input: Tensor<f32>,
    out_names: Vec<String>,
    outs: Vec<Vec<f32>>,
    opts: RunOptions<HasSelectedOutputs>,
    backend: &'static str,
    /// runs under ORT_RUN: on SME CPUs, unless every node runs on CoreML
    serial: bool,
}

/// KLEIDIAI_PAD_CHANNELS: input channels of the warm-up convolution (more than any
/// model of hb has; the buffer then holds 8192 floats = 32 KiB).
const KLEIDIAI_PAD_CHANNELS: i64 = 8192;

/// kleidiai_warmup sizes the padding buffer of ONNX Runtime's KleidiAI convolution
/// before any model runs. ONNX Runtime 1.23 sends 2D convolutions (batch 1, kernel at
/// least 3×3, more than one filter, symmetric padding) on CPUs with SME (Apple M4 and
/// later) to ArmKleidiAI::MlasConv. Its zero buffer for padded positions is a
/// function-local `static std::vector<float>` sized once, at the first such convolution
/// of the process, to max(256, input channels); later layers with more input channels
/// read past its end, so their padded border takes whatever lies behind the buffer on
/// the heap. Results then depend on the heap layout of the process: in `hb players` the
/// CRNN number reader returned nothing at all in about half of the runs (bit-identical
/// bad runs, the others good), PP-OCR lost its digits. Running one convolution with
/// KLEIDIAI_PAD_CHANNELS input channels first makes the buffer large enough for every
/// later layer. Without SME the convolution takes the regular MLAS path and only costs
/// a few milliseconds once.
fn kleidiai_warmup() {
    static DONE: std::sync::Once = std::sync::Once::new();
    DONE.call_once(|| {
        if !cfg!(target_arch = "aarch64") {
            return;
        }
        if let Err(e) = run_warmup_conv() {
            println!("Hinweis: Vorlauf für ONNX Runtime (KleidiAI) fehlgeschlagen: {e:#}");
        }
    });
}

fn run_warmup_conv() -> Result<()> {
    let c = KLEIDIAI_PAD_CHANNELS;
    let model = conv_model(c);
    let mut sess = ort::session::Session::builder()?.with_intra_threads(1)?.commit_from_memory(&model)?;
    let x = Tensor::<f32>::from_array((vec![1, c, 3, 3], vec![0f32; (c * 9) as usize]))?;
    let w = Tensor::<f32>::from_array((vec![2, c, 3, 3], vec![0f32; (2 * c * 9) as usize]))?;
    let _serial = ORT_RUN.lock().unwrap_or_else(|e| e.into_inner());
    sess.run(ort::inputs!["X" => x, "W" => w])?;
    Ok(())
}

/// conv_model encodes an ONNX model with a single Conv (inputs X [1,c,3,3] and weights W
/// [2,c,3,3], kernel 3×3, padding 1, output Y [1,2,3,3]) as protobuf.
fn conv_model(c: i64) -> Vec<u8> {
    fn varint(out: &mut Vec<u8>, mut v: u64) {
        while v >= 0x80 {
            out.push((v as u8) | 0x80);
            v >>= 7;
        }
        out.push(v as u8);
    }
    fn int(out: &mut Vec<u8>, field: u64, v: i64) {
        varint(out, field << 3);
        varint(out, v as u64);
    }
    fn bytes(out: &mut Vec<u8>, field: u64, b: &[u8]) {
        varint(out, (field << 3) | 2);
        varint(out, b.len() as u64);
        out.extend_from_slice(b);
    }
    let value_info = |name: &str, dims: &[i64]| {
        let mut shape = Vec::new();
        for &d in dims {
            let mut dim = Vec::new();
            int(&mut dim, 1, d); // dim_value
            bytes(&mut shape, 1, &dim);
        }
        let mut tensor = Vec::new();
        int(&mut tensor, 1, 1); // elem_type FLOAT
        bytes(&mut tensor, 2, &shape);
        let mut ty = Vec::new();
        bytes(&mut ty, 1, &tensor); // tensor_type
        let mut vi = Vec::new();
        bytes(&mut vi, 1, name.as_bytes());
        bytes(&mut vi, 2, &ty);
        vi
    };
    let ints_attr = |name: &str, vs: &[i64]| {
        let mut a = Vec::new();
        bytes(&mut a, 1, name.as_bytes());
        for &v in vs {
            int(&mut a, 8, v); // ints
        }
        int(&mut a, 20, 7); // type INTS
        a
    };
    let mut node = Vec::new();
    bytes(&mut node, 1, b"X");
    bytes(&mut node, 1, b"W");
    bytes(&mut node, 2, b"Y");
    bytes(&mut node, 4, b"Conv");
    bytes(&mut node, 5, &ints_attr("kernel_shape", &[3, 3]));
    bytes(&mut node, 5, &ints_attr("pads", &[1, 1, 1, 1]));
    let mut graph = Vec::new();
    bytes(&mut graph, 1, &node);
    bytes(&mut graph, 2, b"kleidiai_warmup");
    bytes(&mut graph, 11, &value_info("X", &[1, c, 3, 3]));
    bytes(&mut graph, 11, &value_info("W", &[2, c, 3, 3]));
    bytes(&mut graph, 12, &value_info("Y", &[1, 2, 3, 3]));
    let mut opset = Vec::new();
    bytes(&mut opset, 1, b"");
    int(&mut opset, 2, 13);
    let mut model = Vec::new();
    int(&mut model, 1, 8); // ir_version
    bytes(&mut model, 7, &graph);
    bytes(&mut model, 8, &opset);
    model
}

fn open_ort(spec: &Spec, backend: &'static str) -> Result<Box<dyn Session>> {
    use ort::ep;
    kleidiai_warmup();
    // no_fallback: every node must run on the execution provider (session creation fails
    // otherwise).
    let builder = |no_fallback: bool| -> Result<ort::session::builder::SessionBuilder> {
        let mut b = ort::session::Session::builder()?;
        // Go ignores the error of SetIntraOpNumThreads.
        b = match b.with_intra_threads(ort_threads(spec)) {
            Ok(b) => b,
            Err(e) => return Err(anyhow!("{e}")),
        };
        if !ort_spin(spec) {
            // idle worker threads sleep instead of busy-waiting: several sessions and other
            // work share the cores (hb detect runs YOLOX, Re-ID and image work side by side)
            b = b.with_intra_op_spinning(false)?;
        }
        if no_fallback {
            b = b.with_config_entry("session.disable_cpu_ep_fallback", "1")?;
        }
        match backend {
            COREML => {
                b = b.with_execution_providers([coreml_ep(spec.coreml_gpu).build().error_on_failure()])?;
            }
            DIRECTML => {
                // DirectML supports neither memory patterns nor parallel execution.
                b = b
                    .with_memory_pattern(false)?
                    .with_parallel_execution(false)?;
                b = b.with_execution_providers([ep::DirectML::default().build().error_on_failure()])?;
            }
            _ => {}
        }
        Ok(b)
    };
    // The ORT_RUN lock guards ONNX Runtime's CPU kernels (KleidiAI). A CoreML session
    // without any node on the CPU does not need it: on SME CPUs YOLOX and Re-ID then run
    // side by side (hb detect, Leonberg 60-90 s with the lock forced on an M2 Pro: 29.7
    // instead of 22.6 s).
    let mut serial = kleidiai_active();
    let mut sess = None;
    if serial && backend == COREML {
        if let Ok(s) = builder(true)?.commit_from_file(&spec.path) {
            sess = Some(s);
            serial = false;
        }
    }
    let sess = match sess {
        Some(s) => s,
        None => builder(false)?.commit_from_file(&spec.path)?,
    };
    if std::env::var_os("HB_ORT_DEBUG").is_some() {
        eprintln!("hb_infer: {} on {backend}, lock {serial}", spec.path);
    }
    let (in_name, out_names) = tensor_names(spec, &sess)?;
    let mut input = Tensor::<f32>::new(&ort::memory::Allocator::default(), spec.in_shape.clone())?;
    input.extract_tensor_mut().1.fill(0.0);
    // Outputs are written into preallocated tensors of the given shapes (Go:
    // AdvancedSession with bound outputs; ORT checks the shapes).
    let mut sel = OutputSelector::no_default();
    let mut outs = Vec::new();
    for (name, sh) in out_names.iter().zip(&spec.out_shapes) {
        let t = Tensor::<f32>::new(&ort::memory::Allocator::default(), sh.clone())?;
        sel = sel.with(name.clone()).preallocate(name.clone(), t);
        outs.push(vec![0f32; numel(sh)]);
    }
    let opts = RunOptions::new()?.with_outputs(sel);
    Ok(Box::new(OrtSession {
        sess,
        in_name,
        input,
        out_names,
        outs,
        opts,
        backend,
        serial,
    }))
}

/// coreml_ep: the CoreML execution provider; `gpu`: ML Program on the GPU, else
/// NeuralNetwork on all compute units. For YOLOX the NeuralNetwork format made CoreML run a
/// large part on the CPU (BNNS): `hb detect` on an M2 Pro took 105 ms per frame and 55 s
/// CPU for 10 s of video, with ML Program on the GPU 86 ms and 15 s CPU (boxes within 1 cm
/// on the court, scores within 0.003); ML Program on the Neural Engine was 3x slower.
/// OSNet (Re-ID) took 0.3 ms per person with NeuralNetwork, 0.5 ms with ML Program on the
/// GPU and up to 2.6 ms there beside YOLOX. HB_COREML_UNITS (all, ane, gpu, cpu),
/// HB_COREML_FORMAT (nn, mlprogram), HB_COREML_STATIC=1 and HB_COREML_FAST=1 override
/// both for performance checks.
fn coreml_ep(gpu: bool) -> ort::ep::CoreML {
    use ort::ep::coreml::{ComputeUnits, ModelFormat, SpecializationStrategy};
    let env = |k: &str| std::env::var(k).unwrap_or_default();
    let units = match env("HB_COREML_UNITS").as_str() {
        "all" => ComputeUnits::All,
        "ane" => ComputeUnits::CPUAndNeuralEngine,
        "gpu" => ComputeUnits::CPUAndGPU,
        "cpu" => ComputeUnits::CPUOnly,
        _ if gpu => ComputeUnits::CPUAndGPU,
        _ => ComputeUnits::All,
    };
    let format = match env("HB_COREML_FORMAT").as_str() {
        "nn" => ModelFormat::NeuralNetwork,
        "mlprogram" => ModelFormat::MLProgram,
        _ if gpu => ModelFormat::MLProgram,
        _ => ModelFormat::NeuralNetwork,
    };
    let mut e = ort::ep::CoreML::default().with_compute_units(units).with_model_format(format);
    if env("HB_COREML_STATIC") == "1" {
        e = e.with_static_input_shapes(true);
    }
    if env("HB_COREML_FAST") == "1" {
        e = e.with_specialization_strategy(SpecializationStrategy::FastPrediction);
    }
    e
}

/// ort_threads: threads of one session; HB_ORT_THREADS overrides (performance checks),
/// else spec.threads, else all cores.
fn ort_threads(spec: &Spec) -> usize {
    if let Some(v) = std::env::var("HB_ORT_THREADS").ok().and_then(|v| v.parse::<i64>().ok()).filter(|&v| v > 0) {
        return v as usize;
    }
    if spec.threads > 0 {
        return spec.threads;
    }
    std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1)
}

/// ort_spin: busy-waiting worker threads; HB_ORT_SPIN=0/1 overrides, else !spec.no_spin.
fn ort_spin(spec: &Spec) -> bool {
    match std::env::var("HB_ORT_SPIN").as_deref() {
        Ok("0") => false,
        Ok("1") => true,
        _ => !spec.no_spin,
    }
}

/// tensor_names fills empty names with the model's first input and its outputs in order.
fn tensor_names(spec: &Spec, sess: &ort::session::Session) -> Result<(String, Vec<String>)> {
    let mut name = spec.input.clone();
    if name.is_empty() {
        name = sess
            .inputs()
            .first()
            .ok_or_else(|| anyhow!("{} hat keine Eingabe", spec.path))?
            .name()
            .to_string();
    }
    let outs = sess.outputs();
    let mut names = Vec::new();
    for i in 0..spec.out_shapes.len() {
        let mut n = spec.outputs.get(i).cloned().unwrap_or_default();
        if n.is_empty() {
            if i >= outs.len() {
                bail!("{} hat nur {} Ausgaben", spec.path, outs.len());
            }
            n = outs[i].name().to_string();
        }
        names.push(n);
    }
    Ok((name, names))
}

/// ORT_RUN serialises inference across all ONNX Runtime sessions of the process on CPUs
/// where ONNX Runtime takes the KleidiAI convolution path ([`kleidiai_active`]). That
/// path of the bundled ONNX Runtime 1.23 (also behind CoreML for operators that fall back
/// to the CPU) keeps its packed weights and pointer tables in function-local static hash
/// maps without a lock: parallel number reading in `hb players` crashed in
/// `ArmKleidiAI::MlasConv` (SIGSEGV in the cache lookup). On other CPUs the lock only
/// cost time (`hb players` with 10 readers on an M2 Pro: 393 s instead of 58 s for one
/// minute of video). Code that wants parallel inference on SME CPUs runs it in separate
/// processes (each has its own static maps). See also kleidiai_warmup.
static ORT_RUN: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// kleidiai_active: whether ONNX Runtime 1.23 sends convolutions to KleidiAI's SME
/// kernels on this CPU (Apple M4 and later; `hw.optional.arm.FEAT_SME`). Then inference
/// must not run in parallel within one process. `HB_ORT_SME=0/1` overrides the detection
/// (checks of the SME code path on older Macs).
pub fn kleidiai_active() -> bool {
    static SME: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *SME.get_or_init(|| match std::env::var("HB_ORT_SME").as_deref() {
        Ok("0") => false,
        Ok("1") => true,
        _ => cpu_has_sme(),
    })
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn cpu_has_sme() -> bool {
    fn flag(name: &std::ffi::CStr) -> bool {
        let mut v: i32 = 0;
        let mut len = std::mem::size_of::<i32>();
        // SAFETY: name is NUL-terminated, v and len describe a valid i32 buffer.
        let rc = unsafe {
            libc::sysctlbyname(name.as_ptr(), (&mut v as *mut i32).cast(), &mut len, std::ptr::null_mut(), 0)
        };
        rc == 0 && v != 0
    }
    flag(c"hw.optional.arm.FEAT_SME") || flag(c"hw.optional.arm.FEAT_SME2")
}

/// Other ARM systems: no cheap check; assume SME (the safe side: serialised).
#[cfg(all(target_arch = "aarch64", not(target_os = "macos")))]
fn cpu_has_sme() -> bool {
    true
}

/// x86: no KleidiAI.
#[cfg(not(target_arch = "aarch64"))]
fn cpu_has_sme() -> bool {
    false
}

impl Session for OrtSession {
    fn input(&mut self) -> &mut [f32] {
        self.input.extract_tensor_mut().1
    }

    fn run(&mut self) -> Result<()> {
        let _serial = self.serial.then(|| ORT_RUN.lock().unwrap_or_else(|e| e.into_inner()));
        let res = self.sess.run_with_options(
            ort::inputs![self.in_name.as_str() => self.input.view()],
            &self.opts,
        )?;
        for (i, name) in self.out_names.iter().enumerate() {
            let v = res
                .get(name.as_str())
                .ok_or_else(|| anyhow!("Ausgabe {name} fehlt"))?;
            let (_, data) = v.try_extract_tensor::<f32>()?;
            if data.len() != self.outs[i].len() {
                bail!(
                    "Ausgabe {i}: {} Werte, erwartet {}",
                    data.len(),
                    self.outs[i].len()
                );
            }
            self.outs[i].copy_from_slice(data);
        }
        Ok(())
    }

    fn output(&self, i: usize) -> &[f32] {
        &self.outs[i]
    }

    fn backend(&self) -> &'static str {
        self.backend
    }
}

#[cfg(test)]
mod tests;
