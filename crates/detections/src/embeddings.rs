//! embeddings.bin: re-identification embeddings as float16. Port of
//! internal/detections/embeddings.go.

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, BufWriter, ErrorKind, Write};
use std::path::Path;

use anyhow::{Result, anyhow};

use crate::crops::read_full;
use crate::{go_io_msg, open_write};

/// EmbeddingDim is the length of a re-identification embedding (OSNet).
pub const EMBEDDING_DIM: usize = 512;

// embeddings.bin: repeated records of int32 frame, uint16 index, EmbeddingDim float16.
pub(crate) const EMB_RECORD: usize = 4 + 2 + 2 * EMBEDDING_DIM;

/// EmbeddingWriter appends embeddings (L2-normalised, stored as float16).
pub struct EmbeddingWriter {
    w: BufWriter<File>,
    pub bytes: i64,
}

/// CreateEmbeddings opens embeddings.bin (append mode continues an aborted run).
pub fn create_embeddings(path: impl AsRef<Path>, append_mode: bool) -> Result<EmbeddingWriter> {
    let f = open_write(path.as_ref(), append_mode)?;
    let size = f.metadata().map(|m| m.len() as i64).unwrap_or(0);
    Ok(EmbeddingWriter { w: BufWriter::with_capacity(1 << 20, f), bytes: size })
}

impl EmbeddingWriter {
    /// Write adds the embedding of person index in frame.
    pub fn write(&mut self, frame: i64, index: i64, v: &[f32]) -> Result<()> {
        if v.len() != EMBEDDING_DIM {
            return Err(anyhow!("Embedding mit {} Werten, erwartet {}", v.len(), EMBEDDING_DIM));
        }
        let mut b = [0u8; EMB_RECORD];
        b[0..4].copy_from_slice(&(frame as u32).to_le_bytes());
        b[4..6].copy_from_slice(&(index as u16).to_le_bytes());
        for (i, &x) in v.iter().enumerate() {
            b[6 + 2 * i..8 + 2 * i].copy_from_slice(&to_half(x).to_le_bytes());
        }
        let r = self.w.write_all(&b);
        self.bytes += EMB_RECORD as i64;
        r?;
        Ok(())
    }

    pub fn flush(&mut self) -> Result<()> {
        self.w.flush()?;
        Ok(())
    }

    pub fn close(mut self) -> Result<()> {
        self.w.flush()?;
        Ok(())
    }
}

/// ReadEmbeddings loads all embeddings keyed by (frame, index); ok=false if the file
/// does not exist (older runs).
pub fn read_embeddings(path: impl AsRef<Path>) -> Result<(HashMap<(i64, i64), Vec<f32>>, bool)> {
    let path = path.as_ref();
    let f = match File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok((HashMap::new(), false)),
        Err(e) => return Err(anyhow!("open {}: {}", path.display(), go_io_msg(&e))),
    };
    let mut r = BufReader::with_capacity(1 << 20, f);
    let mut out = HashMap::new();
    let mut b = vec![0u8; EMB_RECORD];
    loop {
        if read_full(&mut r, &mut b)? < EMB_RECORD {
            return Ok((out, true)); // a partial last record (aborted run) is ignored
        }
        let v: Vec<f32> = (0..EMBEDDING_DIM).map(|i| from_half(u16::from_le_bytes([b[6 + 2 * i], b[7 + 2 * i]]))).collect();
        let frame = u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as i64;
        let index = u16::from_le_bytes([b[4], b[5]]) as i64;
        out.insert((frame, index), v);
    }
}

/// to_half converts to IEEE 754 binary16 (round to nearest; embeddings lie in [-1, 1]).
pub(crate) fn to_half(f: f32) -> u16 {
    let bits = f.to_bits();
    let sign = ((bits >> 16) as u16) & 0x8000;
    let exp = ((bits >> 23) & 0xff) as i32 - 127 + 15;
    let mut mant = bits & 0x7fffff;
    if exp >= 31 {
        return sign | 0x7c00;
    }
    if exp <= 0 {
        if exp < -10 {
            return sign;
        }
        mant |= 0x800000;
        let shift = (14 - exp) as u32;
        let mut h = (mant >> shift) as u16;
        if (mant >> (shift - 1)) & 1 == 1 {
            h = h.wrapping_add(1);
        }
        return sign | h;
    }
    let mut h = sign | ((exp as u16) << 10) | ((mant >> 13) as u16);
    if mant & 0x1000 != 0 {
        h = h.wrapping_add(1);
    }
    h
}

pub(crate) fn from_half(h: u16) -> f32 {
    let sign = ((h & 0x8000) as u32) << 16;
    let exp = ((h >> 10) & 0x1f) as i32;
    let mant = (h & 0x3ff) as u32;
    if exp == 0 {
        if mant == 0 {
            return f32::from_bits(sign);
        }
        let s = ((sign as i32) | 1) as f64;
        return (mant as f64 / 1024.0 * 2f64.powi(-14)).copysign(s) as f32;
    }
    if exp == 31 {
        return f32::from_bits(sign | 0x7f800000 | (mant << 13));
    }
    f32::from_bits(sign | (((exp - 15 + 127) as u32) << 23) | (mant << 13))
}

/// CosineDistance of two L2-normalised vectors (0 = identical, 2 = opposite).
pub fn cosine_distance(a: &[f32], b: &[f32]) -> f64 {
    let mut s = 0.0;
    for i in 0..a.len() {
        s += a[i] as f64 * b[i] as f64;
    }
    1.0 - s
}

/// encode_embedding packs an embedding as base64 of little-endian binary16 (for JSON
/// files).
pub fn encode_embedding(v: &[f32]) -> String {
    use base64::Engine;
    let mut b = Vec::with_capacity(2 * v.len());
    for &x in v {
        b.extend_from_slice(&to_half(x).to_le_bytes());
    }
    base64::engine::general_purpose::STANDARD.encode(b)
}

/// decode_embedding reverses encode_embedding; None for anything but EMBEDDING_DIM values.
pub fn decode_embedding(s: &str) -> Option<Vec<f32>> {
    use base64::Engine;
    let b = base64::engine::general_purpose::STANDARD.decode(s).ok()?;
    if b.len() != 2 * EMBEDDING_DIM {
        return None;
    }
    Some(b.chunks_exact(2).map(|c| from_half(u16::from_le_bytes([c[0], c[1]]))).collect())
}

#[cfg(test)]
mod tests {

    #[test]
    fn embedding_codec_roundtrip() {
        let mut v = vec![0f32; EMBEDDING_DIM];
        v[11] = 1.0;
        v[3] = -0.25;
        let d = decode_embedding(&encode_embedding(&v)).unwrap();
        assert_eq!(d[11], 1.0);
        assert_eq!(d[3], -0.25);
        assert!(decode_embedding(&encode_embedding(&v[..10])).is_none());
        assert!(decode_embedding("kein base64!").is_none());
    }
    use super::*;

    #[test]
    fn embeddings_roundtrip() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("embeddings.bin");
        let mut rng = hb_mathrand::Rand::new(1);
        let mut v = vec![0f32; EMBEDDING_DIM];
        let mut n = 0.0f64;
        for x in v.iter_mut() {
            *x = rng.norm_float64() as f32;
            n += (*x * *x) as f64;
        }
        for x in v.iter_mut() {
            *x /= n.sqrt() as f32;
        }
        let mut w = create_embeddings(&p, false).unwrap();
        w.write(42, 3, &v).unwrap();
        w.close().unwrap();
        let (m, ok) = read_embeddings(&p).unwrap();
        assert!(ok && m.len() == 1, "ReadEmbeddings = {}, {}", m.len(), ok);
        let got = &m[&(42, 3)];
        let d = cosine_distance(&v, got);
        assert!(d <= 1e-4, "float16 roundtrip changed the embedding: cosine distance {d:.2}");
        assert!(cosine_distance(&v, &v) <= 1e-6, "distance of a vector to itself must be 0");
    }

    #[test]
    fn half_conversion() {
        for x in [0f32, 1.0, -1.0, 0.5, 0.123, -0.0007, 3e-6] {
            let y = from_half(to_half(x));
            assert!(((y - x) as f64).abs() <= 1e-3 * (x.abs() as f64).max(1.0), "half({x}) = {y}");
        }
    }
}

/// to_half / from_half bit for bit as Go on 4000 values (golden from a temporary Go
/// test; synthetic, in git).
#[cfg(test)]
#[test]
fn half_golden() {
    let Some(go) = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/testdata/half_go.json")).ok() else {
        return;
    };
    let mut hs = Vec::new();
    let mut back = Vec::new();
    for i in 0..4000 {
        let mut x = ((i as f64 * 0.731).sin() * 10f64.powf((i % 9) as f64 - 6.0)) as f32;
        if i % 13 == 0 {
            x = i as f32 * 31.7;
        }
        let h = to_half(x);
        hs.push(h);
        back.push(from_half(h).to_bits());
    }
    let rust = format!(
        "{{\"back\":[{}],\"half\":[{}]}}",
        back.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(","),
        hs.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(",")
    );
    assert_eq!(go, rust);
}
