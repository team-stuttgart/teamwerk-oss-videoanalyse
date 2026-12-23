//! Implements `hb setup`: downloads the models into the user model directory
//! (hb_modeldir::dir) and checks their SHA-256 checksums. No OpenCV. Port of internal/setup.

use std::fs;
use std::io::{Read, Write};
use std::path::Path;
use std::time::Instant;

use anyhow::{Result, anyhow};
use sha2::{Digest, Sha256};

/// File is one model file: target path relative to the model directory, URL and SHA-256.
#[derive(Debug, Clone, PartialEq)]
pub struct File {
    pub path: String,
    pub url: String,
    pub sha256: String,
    /// approximate, for the progress line (0 = unknown)
    pub size: i64,
}

/// SAM3Dir is the directory of the SAM 3.1 weights (MLX format) inside the model directory.
pub const SAM3_DIR: &str = "sam3.1";

const SAM3_REV: &str = "a992e302ea9b0f03f41dfd93414a4fd0e818f65b"; // mlx-community/sam3.1-bf16

/// Whether this hb can run SAM 3.1 (MLX, Apple Silicon only); elsewhere its weights are not loaded.
pub const WITH_SAM3: bool = cfg!(all(target_os = "macos", target_arch = "aarch64"));

/// Files are all models hb uses (same URLs and checksums as `make models`); the SAM 3.1
/// weights only where SAM 3.1 runs (WITH_SAM3).
pub fn files() -> Vec<File> {
    let mut v = all_files();
    if !WITH_SAM3 {
        v.retain(|f| !f.path.starts_with(SAM3_DIR));
    }
    v
}

fn all_files() -> Vec<File> {
    let f = |path: &str, url: &str, sha: &str, size: f64| File { path: path.into(), url: url.into(), sha256: sha.into(), size: size as i64 };
    vec![
        f("yolox_s.onnx", "https://github.com/Megvii-BaseDetection/YOLOX/releases/download/0.1.1rc0/yolox_s.onnx",
            "c5c2d13e59ae883e6af3b45daea64af4833a4951c92d116ec270d9ddbe998063", 36e6),
        f("yolox_m.onnx", "https://github.com/Megvii-BaseDetection/YOLOX/releases/download/0.1.1rc0/yolox_m.onnx",
            "21ff6cfdeb53b013bac2249599e55f00bff3cfdfdab37ed7a4620818c1d15b3f", 101e6),
        f("text_recognition_CRNN_EN_2021sep.onnx", "https://media.githubusercontent.com/media/opencv/opencv_zoo/main/models/text_recognition_crnn/text_recognition_CRNN_EN_2021sep.onnx",
            "a84b1f6e11a65c2d733cb0cc1f014aae3f99051e3f11447dc282faa678eee544", 34e6),
        f("osnet_x0_25_msmt17.onnx", "https://huggingface.co/kornia/osnet/resolve/main/osnet_x0_25_msmt17.onnx",
            "e78604f4ccda49b8f41cd0f8f7303800ce75d2361895ebb0729513c1bf53d277", 1e6),
        f("ppocr_en_rec.onnx", "https://huggingface.co/monkt/paddleocr-onnx/resolve/main/languages/english/rec.onnx",
            "4e16deb22c4da6468bdca539b2cd3c8687825538b67109177c47d359ab994cd7", 8e6),
        f(&format!("{SAM3_DIR}/config.json"), &format!("https://huggingface.co/mlx-community/sam3.1-bf16/resolve/{SAM3_REV}/config.json"),
            "898d892490cdbaefc9a7a6ba2ae5ce5b7f93915a2aa8d6d0d5601417ca0b4b03", 26e3),
        f(&format!("{SAM3_DIR}/model.safetensors"), &format!("https://huggingface.co/mlx-community/sam3.1-bf16/resolve/{SAM3_REV}/model.safetensors"),
            "a1b1c19dcc9bdd68438bcd74433fadc90740e73c37a1f386872672d134879c42", 3493016552.0),
    ]
}

/// The model files of dir that are missing or have the wrong size (fast: no checksum; `hb
/// setup` checks those). Files whose size is unknown count as present when they exist.
pub fn missing(dir: Option<&Path>) -> Vec<File> {
    let dir = dir.map(Path::to_path_buf).unwrap_or_else(hb_modeldir::dir);
    files()
        .into_iter()
        .filter(|f| match fs::metadata(dir.join(&f.path)) {
            Err(_) => true,
            // sizes in files() are approximate except for the SAM weights (exact, > 1 GB)
            Ok(m) => m.len() == 0 || (f.size > 1_000_000_000 && m.len() as i64 != f.size),
        })
        .collect()
}

fn file_sha(p: &Path) -> Result<String> {
    let mut f = fs::File::open(p)?;
    let mut h = Sha256::new();
    std::io::copy(&mut f, &mut h)?;
    Ok(hex::encode(h.finalize()))
}

/// Run downloads every missing or damaged file into dir (None: hb_modeldir::dir()).
pub fn run(dir: Option<&Path>) -> Result<()> {
    let dir = dir.map(Path::to_path_buf).unwrap_or_else(hb_modeldir::dir);
    println!("Modellordner: {}", dir.display());
    if WITH_SAM3 {
        println!(
            "Hinweis: SAM 3.1 (Meta) steht unter der SAM License; mit dem Laden stimmst du ihr zu: https://github.com/facebookresearch/sam3/blob/main/LICENSE"
        );
    }
    for f in files() {
        let p = dir.join(&f.path);
        if let Ok(sum) = file_sha(&p)
            && sum == f.sha256
        {
            println!("ok    {}", f.path);
            continue;
        }
        download(&f, &p).map_err(|e| anyhow!("{}: {:#}", f.path, e))?;
    }
    println!("Alle Modelle vorhanden.");
    Ok(())
}

fn download(f: &File, p: &Path) -> Result<()> {
    if let Some(parent) = p.parent() {
        fs::create_dir_all(parent)?;
    }
    println!("lade {} ({:.0} MB) ...", f.path, f.size as f64 / 1e6);
    let resp = match ureq::get(&f.url).call() {
        Ok(r) => r,
        Err(ureq::Error::Status(_, r)) => return Err(anyhow!("HTTP {} {}", r.status(), r.status_text())),
        Err(e) => return Err(anyhow!("Get {}: {}", go_quote(&f.url), e)),
    };
    if resp.status() != 200 {
        return Err(anyhow!("HTTP {} {}", resp.status(), resp.status_text()));
    }
    let mut tmp = p.as_os_str().to_owned();
    tmp.push(".part");
    let tmp = std::path::PathBuf::from(tmp);
    let mut out = fs::File::create(&tmp)?;
    let mut h = Sha256::new();
    let mut pr = Progress { n: 0, total: f.size, start: Instant::now(), last: None };
    let mut body = resp.into_reader();
    let mut buf = vec![0u8; 32 * 1024];
    let mut err: Option<anyhow::Error> = None;
    loop {
        let n = match body.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => {
                err = Some(e.into());
                break;
            }
        };
        if let Err(e) = out.write_all(&buf[..n]) {
            err = Some(e.into());
            break;
        }
        h.update(&buf[..n]);
        pr.write(n);
    }
    if let Err(e) = out.flush()
        && err.is_none()
    {
        err = Some(e.into());
    }
    drop(out);
    println!();
    if let Some(e) = err {
        return Err(e);
    }
    let sum = hex::encode(h.finalize());
    if sum != f.sha256 {
        let _ = fs::remove_file(&tmp);
        return Err(anyhow!("Prüfsumme falsch ({sum})"));
    }
    fs::rename(&tmp, p)?;
    Ok(())
}

/// Go's %q for a URL (ASCII).
fn go_quote(s: &str) -> String {
    format!("{s:?}")
}

struct Progress {
    n: i64,
    total: i64,
    start: Instant,
    last: Option<Instant>,
}

impl Progress {
    fn write(&mut self, len: usize) {
        self.n += len as i64;
        if self.last.is_none_or(|l| l.elapsed().as_secs_f64() > 1.0) {
            self.last = Some(Instant::now());
            let mbs = self.n as f64 / 1e6 / self.start.elapsed().as_secs_f64();
            if self.total > 0 {
                print!("\r  {:.0} / {:.0} MB ({:.1} MB/s)   ", self.n as f64 / 1e6, self.total as f64 / 1e6, mbs);
            } else {
                print!("\r  {:.0} MB ({:.1} MB/s)   ", self.n as f64 / 1e6, mbs);
            }
            let _ = std::io::stdout().flush();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_lists_absent_files() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(missing(Some(d.path())).len(), files().len());
        for f in files() {
            let p = d.path().join(&f.path);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(&p, b"x").unwrap();
        }
        // the SAM weights are far too small
        let m = missing(Some(d.path()));
        assert!(m.len() == 1 && m[0].path.ends_with("model.safetensors"), "{m:?}");
    }
    use std::net::TcpListener;

    /// Serves `body` to every request (like httptest.NewServer with a fixed handler).
    fn serve(body: &'static [u8]) -> String {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap();
        std::thread::spawn(move || {
            for s in l.incoming() {
                let Ok(mut s) = s else { continue };
                let mut req = [0u8; 4096];
                let _ = s.read(&mut req);
                let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = s.write_all(head.as_bytes());
                let _ = s.write_all(body);
            }
        });
        format!("http://{addr}")
    }

    #[test]
    fn download_checks_sha() {
        let body: &'static [u8] = b"model bytes";
        let url = serve(body);
        let sum = hex::encode(Sha256::digest(body));
        let dir = tempfile::tempdir().unwrap();
        let good = File { path: "a/m.onnx".into(), url: url.clone(), sha256: sum, size: 0 };
        download(&good, &dir.path().join(&good.path)).unwrap();
        assert_eq!(fs::read(dir.path().join("a/m.onnx")).unwrap(), body, "content");
        let bad = File { path: "b.onnx".into(), url, sha256: "00".into(), size: 0 };
        let e = download(&bad, &dir.path().join(&bad.path)).unwrap_err();
        assert!(e.to_string().starts_with("Prüfsumme falsch ("), "{e}");
        assert!(fs::metadata(dir.path().join("b.onnx")).is_err(), "bad download must not be kept");
        assert!(fs::metadata(dir.path().join("b.onnx.part")).is_err());
    }

    #[test]
    fn files_like_go() {
        let fs_ = all_files();
        assert_eq!(fs_.len(), 7);
        assert_eq!(fs_[6].path, "sam3.1/model.safetensors");
        assert_eq!(fs_[6].size, 3493016552);
        assert_eq!(fs_[5].size, 26000);
        assert_eq!(files().len(), if WITH_SAM3 { 7 } else { 5 }, "SAM 3.1 only where it runs");
    }
}
