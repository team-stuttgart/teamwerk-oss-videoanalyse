//! Resolves model file paths: a path that exists is used as given; otherwise the file is
//! looked up by its name in the user model directory that `hb setup` fills ($HB_MODELS,
//! default ~/Library/Application Support/hb/models). This lets the single-file build run
//! outside the repository. No OpenCV. Port of internal/modeldir.

use std::path::{Path, PathBuf};

/// Go's `os.UserConfigDir` (None where Go returns an error).
pub fn user_config_dir() -> Option<PathBuf> {
    let env = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty());
    if cfg!(windows) {
        env("AppData").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        env("HOME").map(|h| PathBuf::from(h).join("Library/Application Support"))
    } else {
        match env("XDG_CONFIG_HOME").map(PathBuf::from) {
            Some(d) if d.is_absolute() => Some(d),
            Some(_) => None,
            None => env("HOME").map(|h| PathBuf::from(h).join(".config")),
        }
    }
}

/// Dir is the user model directory.
pub fn dir() -> PathBuf {
    if let Some(d) = std::env::var_os("HB_MODELS").filter(|v| !v.is_empty()) {
        return PathBuf::from(d);
    }
    if let Some(d) = user_config_dir() {
        return d.join("hb").join("models");
    }
    PathBuf::from("models")
}

/// Resolve returns p if it exists, else the file of the same name in dir() if that
/// exists, else p unchanged (so that error messages name the expected path).
pub fn resolve(p: impl AsRef<Path>) -> PathBuf {
    let p = p.as_ref();
    if std::fs::metadata(p).is_ok() {
        return p.to_path_buf();
    }
    if let Some(name) = p.file_name() {
        let q = dir().join(name);
        if std::fs::metadata(&q).is_ok() {
            return q;
        }
    }
    p.to_path_buf()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_paths() {
        let user = tempfile::tempdir().unwrap();
        // SAFETY: the only test in this crate that touches the environment
        unsafe { std::env::set_var("HB_MODELS", user.path()) };
        std::fs::write(user.path().join("yolox_s.onnx"), "x").unwrap();
        let ld = tempfile::tempdir().unwrap();
        let local = ld.path().join("osnet.onnx");
        std::fs::write(&local, "x").unwrap();
        assert_eq!(resolve(&local), local, "existing path");
        assert_eq!(resolve("models/yolox_s.onnx"), user.path().join("yolox_s.onnx"), "fallback");
        assert_eq!(resolve("models/missing.onnx"), PathBuf::from("models/missing.onnx"), "missing");
    }
}
