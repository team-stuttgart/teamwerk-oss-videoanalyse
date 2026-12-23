//! Resuming an aborted `hb detect`. Port of internal/detections/resume.go.
//!
//! An aborted run may have written a frame (CSV lines, crops, embeddings) but not yet its
//! marker. On resume that frame is detected again, so everything after the marker is cut
//! off first; a partial last line or record goes too.

use std::fs::OpenOptions;
use std::io::{BufRead, BufReader, ErrorKind, Read};
use std::path::Path;

use anyhow::Result;

use crate::crops::CROP_HEADER;
use crate::embeddings::EMB_RECORD;

/// trim_csv cuts a detections/ball CSV file after the last row of frame `marker`. The
/// rows are in frame order; the header stays. A missing file is fine.
pub fn trim_csv(path: &Path, marker: i64) -> Result<()> {
    trim(path, |r| {
        let mut off = 0u64;
        let mut first = true;
        let mut line = Vec::new();
        loop {
            line.clear();
            let n = r.read_until(b'\n', &mut line)?;
            if n == 0 || line.last() != Some(&b'\n') {
                return Ok(off); // a line without newline is partial
            }
            if !first {
                let field = match line.iter().position(|&b| b == b',') {
                    Some(i) => &line[..i],
                    None => &line[..],
                };
                match std::str::from_utf8(field).ok().and_then(|s| s.parse::<i64>().ok()) {
                    Some(f) if f <= marker => {}
                    _ => return Ok(off),
                }
            }
            first = false;
            off += n as u64;
        }
    })
}

/// trim_crops cuts crops.bin after the last record of frame `marker`.
pub fn trim_crops(path: &Path, marker: i64) -> Result<()> {
    trim(path, |r| {
        let mut off = 0u64;
        let mut h = [0u8; CROP_HEADER];
        loop {
            if !read_exact_or_eof(r, &mut h)? {
                return Ok(off);
            }
            let w = u16::from_le_bytes([h[6], h[7]]) as u64;
            let hh = u16::from_le_bytes([h[8], h[9]]) as u64;
            let frame = i32::from_le_bytes([h[0], h[1], h[2], h[3]]) as i64;
            if frame > marker {
                return Ok(off);
            }
            let n = w * hh;
            let skipped = std::io::copy(&mut r.by_ref().take(n), &mut std::io::sink())?;
            if skipped < n {
                return Ok(off);
            }
            off += CROP_HEADER as u64 + n;
        }
    })
}

/// trim_embeddings cuts embeddings.bin after the last record of frame `marker`.
pub fn trim_embeddings(path: &Path, marker: i64) -> Result<()> {
    trim(path, |r| {
        let mut off = 0u64;
        let mut b = vec![0u8; EMB_RECORD];
        loop {
            if !read_exact_or_eof(r, &mut b)? {
                return Ok(off);
            }
            if i32::from_le_bytes([b[0], b[1], b[2], b[3]]) as i64 > marker {
                return Ok(off);
            }
            off += EMB_RECORD as u64;
        }
    })
}

/// Fills buf; false at the end of the file (also after a partial record).
fn read_exact_or_eof(r: &mut impl Read, buf: &mut [u8]) -> Result<bool> {
    match r.read_exact(buf) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == ErrorKind::UnexpectedEof => Ok(false),
        Err(e) => Err(e.into()),
    }
}

/// trim truncates path to the length `keep` returns (only if that is shorter).
fn trim(path: &Path, keep: impl FnOnce(&mut BufReader<std::fs::File>) -> Result<u64>) -> Result<()> {
    let f = match OpenOptions::new().read(true).write(true).open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.into()),
    };
    let size = f.metadata()?.len();
    let mut r = BufReader::with_capacity(1 << 20, f.try_clone()?);
    let n = keep(&mut r)?;
    if n < size {
        f.set_len(n)?;
    }
    f.sync_all()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BallCandidate, Crop, EMBEDDING_DIM, Person, SRC_MOTION, create, create_crops, create_embeddings};
    use std::io::Write;

    fn write_frames(pp: &Path, bp: &Path, frames: std::ops::RangeInclusive<i64>) {
        let mut w = create(pp, bp, false).unwrap();
        for f in frames {
            let people = vec![Person { frame: f, ..Default::default() }, Person { frame: f, ..Default::default() }];
            let balls = vec![BallCandidate { frame: f, src: SRC_MOTION.into(), ..Default::default() }];
            w.write_frame(&people, &balls).unwrap();
        }
        w.close().unwrap();
    }

    // Frame 5 is finished (marker), frame 6 was begun when the run was aborted.
    #[test]
    fn trim_after_marker() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        let (pp, bp) = (d.join("detections.csv"), d.join("ball.csv"));
        write_frames(&pp, &bp, 4..=6);
        // a partial line of frame 7
        std::fs::OpenOptions::new().append(true).open(&pp).unwrap().write_all(b"7,0.1").unwrap();
        // reference sizes with frames 4 and 5 only
        let (rp, rb) = (d.join("ref.csv"), d.join("ref_ball.csv"));
        write_frames(&rp, &rb, 4..=5);
        for (p, r) in [(&pp, &rp), (&bp, &rb)] {
            trim_csv(p, 5).unwrap();
            assert_eq!(std::fs::metadata(p).unwrap().len(), std::fs::metadata(r).unwrap().len(), "{}", p.display());
        }
        let people = crate::read_people(&pp).unwrap();
        assert_eq!(people.len(), 4);
        assert_eq!(people[3].frame, 5);

        let cp = d.join("crops.bin");
        let mut cw = create_crops(&cp, false).unwrap();
        cw.write(&Crop { frame: 5, index: 0, w: 2, h: 2, pix: vec![1, 2, 3, 4] }).unwrap();
        cw.write(&Crop { frame: 6, index: 0, w: 1, h: 1, pix: vec![9] }).unwrap();
        cw.close().unwrap();
        trim_crops(&cp, 5).unwrap();
        assert_eq!(std::fs::metadata(&cp).unwrap().len(), (CROP_HEADER + 4) as u64);

        let ep = d.join("embeddings.bin");
        let mut ew = create_embeddings(&ep, false).unwrap();
        let v = vec![0f32; EMBEDDING_DIM];
        ew.write(5, 0, &v).unwrap();
        ew.write(6, 0, &v).unwrap();
        ew.close().unwrap();
        std::fs::OpenOptions::new().append(true).open(&ep).unwrap().write_all(&[1, 2]).unwrap();
        trim_embeddings(&ep, 5).unwrap();
        assert_eq!(std::fs::metadata(&ep).unwrap().len(), EMB_RECORD as u64);

        // missing files are fine
        trim_crops(&d.join("fehlt.bin"), 5).unwrap();

        let mp = d.join("detect_progress.txt");
        crate::write_marker(&mp, 5).unwrap();
        assert_eq!(crate::read_marker(&mp), 5);
        assert!(!d.join("detect_progress.txt.tmp").exists());
    }
}
