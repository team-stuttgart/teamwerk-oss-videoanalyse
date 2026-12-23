//! Reads and writes NumPy .npz archives (zip of .npy arrays) for the float64 and integer
//! arrays of keyframe_matches.npz, compatible with numpy.savez(_compressed).
//! Port of internal/npz. The zip container is handled here (stored and deflated entries,
//! zip64 extra fields as written by numpy); the deflate stream itself comes from flate2,
//! so written archives are not byte-identical to Go's but decode to the same arrays.

use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};

use anyhow::{Result, anyhow, bail};

/// A C-ordered array converted to f64.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Array {
    pub shape: Vec<i64>,
    pub data: Vec<f64>,
}

impl Array {
    /// The data as ints.
    pub fn ints(&self) -> Vec<i64> {
        self.data.iter().map(|&v| v as i64).collect()
    }
}

/// Finds `'key': <value>` in a .npy header dict; returns the text after the colon.
fn header_value<'a>(header: &'a str, key: &str) -> Option<&'a str> {
    let pat = format!("'{key}':");
    let i = header.find(&pat)?;
    Some(header[i + pat.len()..].trim_start())
}

fn parse_npy(data: &[u8]) -> Result<Array> {
    if data.len() < 10 || &data[..6] != b"\x93NUMPY" {
        bail!("keine .npy-Datei");
    }
    let major = data[6];
    let (hlen, off) = if major == 1 {
        (u16::from_le_bytes([data[8], data[9]]) as usize, 10)
    } else {
        if data.len() < 12 {
            bail!("keine .npy-Datei");
        }
        (u32::from_le_bytes([data[8], data[9], data[10], data[11]]) as usize, 12)
    };
    if data.len() < off + hlen {
        bail!("npy: Daten zu kurz");
    }
    let header = String::from_utf8_lossy(&data[off..off + hlen]).into_owned();
    let body = &data[off + hlen..];
    // 'descr':\s*'([^']+)'
    let descr = header_value(&header, "descr")
        .and_then(|v| v.strip_prefix('\''))
        .and_then(|v| v.find('\'').filter(|&e| e > 0).map(|e| v[..e].to_string()))
        .ok_or_else(|| anyhow!("npy: descr fehlt"))?;
    if let Some(v) = header_value(&header, "fortran_order") {
        if v.starts_with("True") {
            bail!("npy: fortran_order nicht unterstützt");
        }
    }
    // 'shape':\s*\(([^)]*)\)
    let shape_s = header_value(&header, "shape")
        .and_then(|v| v.strip_prefix('('))
        .and_then(|v| v.find(')').map(|e| v[..e].to_string()))
        .ok_or_else(|| anyhow!("npy: shape fehlt"))?;
    let mut shape = Vec::new();
    let mut n: i64 = 1;
    for part in shape_s.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let v: i64 = part.parse().map_err(|_| anyhow!("npy: shape {}", hb_quote(&shape_s)))?;
        shape.push(v);
        n *= v;
    }
    if descr.starts_with('>') {
        bail!("npy: big endian nicht unterstützt ({descr})");
    }
    let kind = descr.trim_start_matches(['<', '|', '=']);
    let n = n.max(0) as usize;
    let read = |size: usize, conv: &dyn Fn(&[u8]) -> f64| -> Result<Vec<f64>> {
        if body.len() < n * size {
            bail!("npy: Daten zu kurz");
        }
        Ok((0..n).map(|i| conv(&body[i * size..(i + 1) * size])).collect())
    };
    let data = match kind {
        "f8" => read(8, &|b| f64::from_le_bytes(b.try_into().unwrap()))?,
        "f4" => read(4, &|b| f32::from_le_bytes(b.try_into().unwrap()) as f64)?,
        "i8" => read(8, &|b| i64::from_le_bytes(b.try_into().unwrap()) as f64)?,
        "i4" => read(4, &|b| i32::from_le_bytes(b.try_into().unwrap()) as f64)?,
        "u8" => read(8, &|b| u64::from_le_bytes(b.try_into().unwrap()) as f64)?,
        _ => bail!("npy: Datentyp {descr} nicht unterstützt"),
    };
    Ok(Array { shape, data })
}

/// Go `%q` for the ASCII strings that occur here.
fn hb_quote(s: &str) -> String {
    format!("{s:?}")
}

fn u16_at(b: &[u8], i: usize) -> Result<u16> {
    b.get(i..i + 2).map(|s| u16::from_le_bytes([s[0], s[1]])).ok_or_else(|| anyhow!("zip: not a valid zip file"))
}

fn u32_at(b: &[u8], i: usize) -> Result<u32> {
    b.get(i..i + 4).map(|s| u32::from_le_bytes(s.try_into().unwrap())).ok_or_else(|| anyhow!("zip: not a valid zip file"))
}

fn u64_at(b: &[u8], i: usize) -> Result<u64> {
    b.get(i..i + 8).map(|s| u64::from_le_bytes(s.try_into().unwrap())).ok_or_else(|| anyhow!("zip: not a valid zip file"))
}

struct ZipEntry {
    name: String,
    method: u16,
    comp_size: u64,
    size: u64,
    offset: u64,
}

/// Lists the entries of a zip archive from its central directory.
fn zip_entries(b: &[u8]) -> Result<Vec<ZipEntry>> {
    let bad = || anyhow!("zip: not a valid zip file");
    // end of central directory record (comment up to 64 KiB)
    let lo = b.len().saturating_sub(22 + 65535);
    let eocd = (lo..=b.len().saturating_sub(22)).rev().find(|&i| b[i..].starts_with(b"PK\x05\x06")).ok_or_else(bad)?;
    let mut n = u16_at(b, eocd + 10)? as u64;
    let mut cd = u32_at(b, eocd + 16)? as u64;
    if (n == 0xffff || cd == 0xffff_ffff) && eocd >= 20 && b[eocd - 20..].starts_with(b"PK\x06\x07") {
        let z64 = u64_at(b, eocd - 20 + 8)? as usize;
        if !b.get(z64..).is_some_and(|s| s.starts_with(b"PK\x06\x06")) {
            return Err(bad());
        }
        n = u64_at(b, z64 + 32)?;
        cd = u64_at(b, z64 + 48)?;
    }
    let mut out = Vec::new();
    let mut p = cd as usize;
    for _ in 0..n {
        if !b.get(p..).is_some_and(|s| s.starts_with(b"PK\x01\x02")) {
            return Err(bad());
        }
        let method = u16_at(b, p + 10)?;
        let mut comp_size = u32_at(b, p + 20)? as u64;
        let mut size = u32_at(b, p + 24)? as u64;
        let name_len = u16_at(b, p + 28)? as usize;
        let extra_len = u16_at(b, p + 30)? as usize;
        let comment_len = u16_at(b, p + 32)? as usize;
        let mut offset = u32_at(b, p + 42)? as u64;
        let name = String::from_utf8_lossy(b.get(p + 46..p + 46 + name_len).ok_or_else(bad)?).into_owned();
        // zip64 extended information
        let extra = b.get(p + 46 + name_len..p + 46 + name_len + extra_len).ok_or_else(bad)?;
        let mut e = 0;
        while e + 4 <= extra.len() {
            let id = u16_at(extra, e)?;
            let len = u16_at(extra, e + 2)? as usize;
            if id == 0x0001 {
                let mut q = e + 4;
                if size == 0xffff_ffff {
                    size = u64_at(extra, q)?;
                    q += 8;
                }
                if comp_size == 0xffff_ffff {
                    comp_size = u64_at(extra, q)?;
                    q += 8;
                }
                if offset == 0xffff_ffff {
                    offset = u64_at(extra, q)?;
                }
            }
            e += 4 + len;
        }
        out.push(ZipEntry { name, method, comp_size, size, offset });
        p += 46 + name_len + extra_len + comment_len;
    }
    Ok(out)
}

fn zip_data(b: &[u8], e: &ZipEntry) -> Result<Vec<u8>> {
    let bad = || anyhow!("zip: not a valid zip file");
    let h = e.offset as usize;
    if !b.get(h..).is_some_and(|s| s.starts_with(b"PK\x03\x04")) {
        return Err(bad());
    }
    let start = h + 30 + u16_at(b, h + 26)? as usize + u16_at(b, h + 28)? as usize;
    let raw = b.get(start..start + e.comp_size as usize).ok_or_else(bad)?;
    match e.method {
        0 => Ok(raw.to_vec()),
        8 => {
            let mut out = Vec::with_capacity(e.size as usize);
            flate2::read::DeflateDecoder::new(raw).read_to_end(&mut out)?;
            Ok(out)
        }
        _ => bail!("zip: unsupported compression algorithm"),
    }
}

/// Loads all arrays of an .npz file by name (without the .npy suffix).
pub fn read(path: &str) -> Result<BTreeMap<String, Array>> {
    let b = fs::read(path).map_err(|e| anyhow!("open {path}: {}", io_msg(&e)))?;
    let mut out = BTreeMap::new();
    for e in zip_entries(&b)? {
        let data = zip_data(&b, &e)?;
        let a = parse_npy(&data).map_err(|err| anyhow!("{}/{}: {}", path, e.name, err))?;
        out.insert(e.name.strip_suffix(".npy").unwrap_or(&e.name).to_string(), a);
    }
    Ok(out)
}

fn io_msg(e: &std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::NotFound => "no such file or directory".into(),
        _ => e.to_string(),
    }
}

/// One array to write: f64 data, or i64 if `int` is set.
#[derive(Debug, Clone, Default)]
pub struct Entry {
    pub name: String,
    pub shape: Vec<i64>,
    pub data: Vec<f64>,
    pub int: bool,
}

fn encode_npy(e: &Entry) -> Vec<u8> {
    let descr = if e.int { "<i8" } else { "<f8" };
    let dims: Vec<String> = e.shape.iter().map(|d| d.to_string()).collect();
    let mut shape = dims.join(", ");
    if e.shape.len() == 1 {
        shape.push(',');
    }
    let mut header = format!("{{'descr': '{descr}', 'fortran_order': False, 'shape': ({shape}), }}");
    // pad so that magic + version + length + header + '\n' is a multiple of 64
    let total = 10 + header.len() + 1;
    header.push_str(&" ".repeat((64 - total % 64) % 64));
    header.push('\n');
    let mut buf = Vec::new();
    buf.extend_from_slice(b"\x93NUMPY\x01\x00");
    buf.extend_from_slice(&(header.len() as u16).to_le_bytes());
    buf.extend_from_slice(header.as_bytes());
    for &v in &e.data {
        if e.int {
            buf.extend_from_slice(&(v as i64).to_le_bytes());
        } else {
            buf.extend_from_slice(&v.to_le_bytes());
        }
    }
    buf
}

/// Stores the arrays as a compressed .npz (like numpy.savez_compressed), atomically.
pub fn write(path: &str, entries: &[Entry]) -> Result<()> {
    let mut out: Vec<u8> = Vec::new();
    let mut central: Vec<u8> = Vec::new();
    for e in entries {
        let name = format!("{}.npy", e.name);
        let raw = encode_npy(e);
        let mut crc = flate2::Crc::new();
        crc.update(&raw);
        let mut enc = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
        enc.write_all(&raw)?;
        let comp = enc.finish()?;
        let offset = out.len() as u32;
        let common = |v: &mut Vec<u8>| {
            v.extend_from_slice(&20u16.to_le_bytes()); // version needed
            v.extend_from_slice(&0x0800u16.to_le_bytes()); // flags: UTF-8 names
            v.extend_from_slice(&8u16.to_le_bytes()); // deflate
            v.extend_from_slice(&0u16.to_le_bytes()); // mod time
            v.extend_from_slice(&0x21u16.to_le_bytes()); // mod date 1980-01-01
            v.extend_from_slice(&crc.sum().to_le_bytes());
            v.extend_from_slice(&(comp.len() as u32).to_le_bytes());
            v.extend_from_slice(&(raw.len() as u32).to_le_bytes());
            v.extend_from_slice(&(name.len() as u16).to_le_bytes());
            v.extend_from_slice(&0u16.to_le_bytes()); // extra
        };
        out.extend_from_slice(b"PK\x03\x04");
        common(&mut out);
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(&comp);
        central.extend_from_slice(b"PK\x01\x02");
        central.extend_from_slice(&20u16.to_le_bytes()); // version made by
        common(&mut central);
        central.extend_from_slice(&0u16.to_le_bytes()); // comment
        central.extend_from_slice(&0u16.to_le_bytes()); // disk
        central.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
        central.extend_from_slice(&0u32.to_le_bytes()); // external attrs
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name.as_bytes());
    }
    let cd_off = out.len() as u32;
    out.extend_from_slice(&central);
    out.extend_from_slice(b"PK\x05\x06");
    out.extend_from_slice(&[0, 0, 0, 0]);
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&(central.len() as u32).to_le_bytes());
    out.extend_from_slice(&cd_off.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    let tmp = format!("{path}.tmp");
    fs::write(&tmp, &out)?;
    fs::rename(&tmp, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let dir = std::env::temp_dir().join(format!("hb-npz-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let p = dir.join("m.npz").display().to_string();
        write(
            &p,
            &[
                Entry { name: "ka".into(), shape: vec![3], data: vec![0.0, 1.0, 17.0], int: true },
                Entry { name: "pa".into(), shape: vec![3, 2], data: vec![1.5, 2.25, -3.0, 4.0, 5e-7, 6.0], int: false },
            ],
        )
        .unwrap();
        let z = read(&p).unwrap();
        let got = z["ka"].ints();
        assert!(got.len() == 3 && got[2] == 17, "ka = {got:?}");
        let a = &z["pa"];
        assert!(a.shape == vec![3, 2] && a.data[4] == 5e-7, "pa = {a:?}");
        fs::remove_dir_all(&dir).unwrap();
    }
}
