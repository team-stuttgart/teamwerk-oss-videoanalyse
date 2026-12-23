//! Unpacks the files embedded in the Apple-Silicon build of hb (ONNX Runtime, the SAM 3.1
//! helper hb-sam3 and its resource bundles) into a cache directory, once per payload.
//! Other builds embed nothing. No OpenCV. Port of internal/assets.
//!
//! The Go build tag `m2` is the cargo feature `payload` here: it embeds the tar.gz named
//! by the environment variable `HB_PAYLOAD` at build time.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use anyhow::{Result, anyhow};
use sha2::{Digest, Sha256};

#[cfg(feature = "payload")]
static PAYLOAD: &[u8] = include_bytes!(env!("HB_PAYLOAD"));
#[cfg(not(feature = "payload"))]
static PAYLOAD: &[u8] = &[];

/// Go's `os.UserCacheDir` (None where Go returns an error).
pub fn user_cache_dir() -> Option<PathBuf> {
    let env = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty());
    if cfg!(windows) {
        env("LocalAppData").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        env("HOME").map(|h| PathBuf::from(h).join("Library/Caches"))
    } else {
        match env("XDG_CACHE_HOME").map(PathBuf::from) {
            Some(d) if d.is_absolute() => Some(d),
            Some(_) => None,
            None => env("HOME").map(|h| PathBuf::from(h).join(".cache")),
        }
    }
}

/// Dir returns the directory with the unpacked payload of this build, unpacking it on
/// first use; None if the build embeds nothing.
pub fn dir() -> Result<Option<PathBuf>> {
    if PAYLOAD.is_empty() {
        return Ok(None);
    }
    let root = user_cache_dir().ok_or_else(|| anyhow!("neither $XDG_CACHE_HOME nor $HOME are defined"))?;
    Ok(Some(unpack(PAYLOAD, root.join("hb"))?))
}

/// Go's `filepath.Clean` on a slash-separated archive path.
fn clean(p: &str) -> String {
    let rooted = p.starts_with('/');
    let mut out: Vec<&str> = Vec::new();
    for part in p.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if out.last().is_some_and(|l| *l != "..") {
                    out.pop();
                } else if !rooted {
                    out.push("..");
                }
            }
            x => out.push(x),
        }
    }
    let s = out.join("/");
    if rooted {
        format!("/{s}")
    } else if s.is_empty() {
        ".".into()
    } else {
        s
    }
}

/// Unpack extracts a tar.gz archive into cache_root/<hash of the archive> unless that
/// directory is already complete (marker file). Returns the directory.
pub fn unpack(archive: &[u8], cache_root: impl AsRef<Path>) -> Result<PathBuf> {
    let sum = Sha256::digest(archive);
    let dir = cache_root.as_ref().join(hex::encode(&sum[..8]));
    let marker = dir.join(".complete");
    if fs::metadata(&marker).is_ok() {
        return Ok(dir);
    }
    let mut tmp = dir.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp)?;
    let mut gz = flate2::read::GzDecoder::new(archive);
    // check the gzip header first (Go: gzip.NewReader fails on a bad header)
    if gz.header().is_none() {
        return Err(anyhow!("eingebettete Dateien: gzip: invalid header"));
    }
    let mut ar = tar::Archive::new(&mut gz);
    let entries = ar.entries().map_err(|e| anyhow!("eingebettete Dateien: {e}"))?;
    for entry in entries {
        let mut entry = entry.map_err(|e| anyhow!("eingebettete Dateien: {e}"))?;
        let raw = String::from_utf8_lossy(&entry.path_bytes()).into_owned();
        let name = clean(&raw);
        if name.starts_with("..") || Path::new(&name).is_absolute() || name.starts_with('/') {
            return Err(anyhow!("eingebettete Dateien: ungültiger Pfad {}", go_quote(&raw)));
        }
        let p = tmp.join(&name);
        let et = entry.header().entry_type();
        if et.is_dir() || (et.as_byte() == b'\0' && raw.ends_with('/')) {
            fs::create_dir_all(&p)?;
        } else if et.is_file() {
            if let Some(parent) = p.parent() {
                fs::create_dir_all(parent)?;
            }
            let mode = entry.header().mode().unwrap_or(0o644);
            let mut f = fs::File::create(&p)?;
            let mut buf = Vec::new();
            entry.read_to_end(&mut buf)?;
            std::io::Write::write_all(&mut f, &buf)?;
            drop(f);
            set_mode(&p, mode & 0o755 | 0o600)?;
        }
    }
    fs::write(tmp.join(".complete"), b"")?;
    let _ = fs::remove_dir_all(&dir);
    fs::rename(&tmp, &dir)?;
    Ok(dir)
}

#[cfg(unix)]
fn set_mode(p: &Path, mode: u32) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(p, fs::Permissions::from_mode(mode))?;
    Ok(())
}

#[cfg(not(unix))]
fn set_mode(_: &Path, _: u32) -> Result<()> {
    Ok(())
}

/// Go's %q for the (ASCII) archive names.
fn go_quote(s: &str) -> String {
    format!("{s:?}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn archive(files: &[(&str, &str)]) -> Vec<u8> {
        let gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        let mut tw = tar::Builder::new(gz);
        for (name, body) in files {
            let mut h = tar::Header::new_ustar();
            h.set_mode(0o755);
            h.set_size(body.len() as u64);
            h.set_entry_type(tar::EntryType::Regular);
            // set the raw name (set_path rejects "..")
            let n = name.as_bytes();
            h.as_old_mut().name[..n.len()].copy_from_slice(n);
            h.set_cksum();
            tw.append(&h, body.as_bytes()).unwrap();
        }
        tw.into_inner().unwrap().finish().unwrap()
    }

    #[test]
    fn unpack_once() {
        let root = tempfile::tempdir().unwrap();
        let a = archive(&[("hb-sam3", "#!/bin/sh\n"), ("mlx-swift_Cmlx.bundle/Contents/Resources/default.metallib", "x")]);
        let dir = unpack(&a, root.path()).unwrap();
        let b = fs::read_to_string(dir.join("mlx-swift_Cmlx.bundle/Contents/Resources/default.metallib")).unwrap();
        assert_eq!(b, "x", "bundle file");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let st = fs::metadata(dir.join("hb-sam3")).unwrap();
            assert!(st.permissions().mode() & 0o100 != 0, "hb-sam3 not executable: {:o}", st.permissions().mode());
        }
        // second call does not unpack again
        fs::write(dir.join("hb-sam3"), "changed").unwrap();
        let dir2 = unpack(&a, root.path()).unwrap();
        assert_eq!(dir2, dir, "second unpack");
        assert_eq!(fs::read_to_string(dir.join("hb-sam3")).unwrap(), "changed", "unpacked again although complete");
    }

    #[test]
    fn unpack_rejects_escaping_path() {
        let a = archive(&[("../evil", "x")]);
        let root = tempfile::tempdir().unwrap();
        let e = unpack(&a, root.path()).unwrap_err();
        assert_eq!(e.to_string(), "eingebettete Dateien: ungültiger Pfad \"../evil\"");
    }

    #[test]
    fn hash_dir_name_like_go() {
        // Go: hex.EncodeToString(sha256.Sum256([]byte("abc"))[:8])
        let root = tempfile::tempdir().unwrap();
        let a = archive(&[("f", "1")]);
        let d = unpack(&a, root.path()).unwrap();
        let want = hex::encode(&Sha256::digest(&a)[..8]);
        assert_eq!(d.file_name().unwrap().to_str().unwrap(), want);
        assert_eq!(hex::encode(&Sha256::digest(b"abc")[..8]), "ba7816bf8f01cfea");
        let names: BTreeMap<_, _> = [("a/./b/../c", "a/c"), ("./x", "x"), ("..", ".."), ("a/../../b", "../b"), ("/etc", "/etc"), ("", ".")].into_iter().collect();
        for (i, w) in names {
            assert_eq!(clean(i), w, "{i}");
        }
        assert!(dir().unwrap().is_none() || cfg!(feature = "payload"));
    }

    /// Cross-check: an archive written by Go's archive/tar + compress/gzip (the Go test's
    /// helper, dumped by a throwaway Go test) unpacks into the same hash directory as in Go.
    #[test]
    fn unpacks_go_archive() {
        let td = Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata");
        let a = fs::read(td.join("go_payload.tar.gz")).unwrap();
        let want = fs::read_to_string(td.join("go_payload.json")).unwrap();
        let root = tempfile::tempdir().unwrap();
        let d = unpack(&a, root.path()).unwrap();
        assert_eq!(format!("{{\"dir\":\"{}\"}}", d.file_name().unwrap().to_str().unwrap()), want);
        assert_eq!(fs::read_to_string(d.join("hb-sam3")).unwrap(), "#!/bin/sh\necho hi\n");
        assert_eq!(fs::read_to_string(d.join("lib/sub/data.bin")).unwrap(), "payload");
        assert!(d.join(".complete").exists());
    }
}
