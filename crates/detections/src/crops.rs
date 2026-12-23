//! crops.bin: stored greyscale back-number crops. Port of internal/detections/crops.go.

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, BufWriter, ErrorKind, Read, Write};
use std::path::Path;

use anyhow::{Result, anyhow};

use crate::{go_io_msg, open_write};

/// Crop is a stored greyscale image of a person's back-number region, written by
/// `hb detect` so that later steps do not decode the video again. Key: frame and the
/// index of the person within that frame (order of detections.csv).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Crop {
    pub frame: i64,
    pub index: i64,
    pub w: i64,
    pub h: i64,
    /// row-major greyscale
    pub pix: Vec<u8>,
}

// crops.bin: repeated records of int32 frame, uint16 index, uint16 w, uint16 h, w*h bytes.
pub(crate) const CROP_HEADER: usize = 4 + 2 + 2 + 2;

/// CropWriter appends crops to crops.bin.
pub struct CropWriter {
    w: BufWriter<File>,
    pub bytes: i64,
}

/// CreateCrops opens crops.bin (append mode continues an aborted run).
pub fn create_crops(path: impl AsRef<Path>, append_mode: bool) -> Result<CropWriter> {
    let f = open_write(path.as_ref(), append_mode)?;
    let size = f.metadata().map(|m| m.len() as i64).unwrap_or(0);
    Ok(CropWriter { w: BufWriter::with_capacity(1 << 20, f), bytes: size })
}

impl CropWriter {
    /// Write adds one crop.
    pub fn write(&mut self, cr: &Crop) -> Result<()> {
        if cr.w <= 0 || cr.h <= 0 || cr.w > 65535 || cr.h > 65535 || cr.pix.len() as i64 != cr.w * cr.h {
            return Err(anyhow!("ungültiger Ausschnitt {}x{} ({} Bytes)", cr.w, cr.h, cr.pix.len()));
        }
        let mut h = [0u8; CROP_HEADER];
        h[0..4].copy_from_slice(&(cr.frame as u32).to_le_bytes());
        h[4..6].copy_from_slice(&(cr.index as u16).to_le_bytes());
        h[6..8].copy_from_slice(&(cr.w as u16).to_le_bytes());
        h[8..10].copy_from_slice(&(cr.h as u16).to_le_bytes());
        self.w.write_all(&h)?;
        let r = self.w.write_all(&cr.pix);
        self.bytes += (CROP_HEADER + cr.pix.len()) as i64;
        r?;
        Ok(())
    }

    /// Flush writes buffered crops (called after each frame, like the CSV files).
    pub fn flush(&mut self) -> Result<()> {
        self.w.flush()?;
        Ok(())
    }

    /// Close flushes and closes the file.
    pub fn close(mut self) -> Result<()> {
        self.w.flush()?;
        Ok(())
    }
}

/// Reads exactly buf.len() bytes; Ok(n) with n < len at end of input.
pub(crate) fn read_full(r: &mut impl Read, buf: &mut [u8]) -> std::io::Result<usize> {
    let mut n = 0;
    while n < buf.len() {
        match r.read(&mut buf[n..]) {
            Ok(0) => break,
            Ok(k) => n += k,
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(n)
}

/// ReadCrops loads all crops, keyed by (frame, index). ok=false if the file does not
/// exist (older runs).
pub fn read_crops(path: impl AsRef<Path>) -> Result<(HashMap<(i64, i64), Crop>, bool)> {
    let path = path.as_ref();
    let f = match File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok((HashMap::new(), false)),
        Err(e) => return Err(anyhow!("open {}: {}", path.display(), go_io_msg(&e))),
    };
    let mut r = BufReader::with_capacity(1 << 20, f);
    let mut out = HashMap::new();
    let mut h = [0u8; CROP_HEADER];
    loop {
        let n = read_full(&mut r, &mut h)?;
        if n < CROP_HEADER {
            // EOF, or a partial last record (aborted run) which is ignored.
            return Ok((out, true));
        }
        let frame = u32::from_le_bytes([h[0], h[1], h[2], h[3]]) as i64;
        let index = u16::from_le_bytes([h[4], h[5]]) as i64;
        let w = u16::from_le_bytes([h[6], h[7]]) as i64;
        let hh = u16::from_le_bytes([h[8], h[9]]) as i64;
        let mut pix = vec![0u8; (w * hh) as usize];
        if read_full(&mut r, &mut pix)? < pix.len() {
            return Ok((out, true));
        }
        out.insert((frame, index), Crop { frame, index, w, h: hh, pix });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::OpenOptions;

    #[test]
    fn crops_roundtrip_and_resume() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("crops.bin");
        let mut w = create_crops(&p, false).unwrap();
        let a = Crop { frame: 7, index: 2, w: 3, h: 2, pix: vec![1, 2, 3, 4, 5, 6] };
        w.write(&a).unwrap();
        w.close().unwrap();
        // Resume appends.
        let mut w = create_crops(&p, true).unwrap();
        let b = Crop { frame: 9, index: 0, w: 1, h: 1, pix: vec![200] };
        w.write(&b).unwrap();
        w.close().unwrap();
        // A partial record at the end (aborted run) is ignored.
        let mut f = OpenOptions::new().append(true).open(&p).unwrap();
        f.write_all(&[1, 2, 3]).unwrap();
        drop(f);
        let (m, ok) = read_crops(&p).unwrap();
        assert!(ok && m.len() == 2, "ReadCrops = {} crops, {}", m.len(), ok);
        let got = &m[&(7, 2)];
        assert!(got.w == 3 && got.pix == a.pix, "crop (7,2) = {got:?}");
        assert_eq!(m[&(9, 0)].pix, b.pix);
        let (_, ok) = read_crops(d.path().join("fehlt.bin")).unwrap();
        assert!(!ok, "missing file must report ok=false");
    }
}
