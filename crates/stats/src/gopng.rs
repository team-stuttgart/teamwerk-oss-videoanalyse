//! PNG encoder producing the same bytes as Go's image/png `Encode` for an opaque
//! *image.RGBA: colour type truecolour 8 bit, per-row adaptive filter (Go's heuristic and
//! try order), zlib at DefaultCompression with Go's compress/flate (level 6, see
//! [`crate::goflate`]), IDAT chunks as Go's 32 KiB bufio.Writer cuts them.

use crate::images::Image;

const PNG_HEADER: &[u8] = b"\x89PNG\r\n\x1a\n";

const FT_NONE: usize = 0;
const FT_SUB: usize = 1;
const FT_UP: usize = 2;
const FT_AVERAGE: usize = 3;
const FT_PAETH: usize = 4;

fn crc32(parts: &[&[u8]]) -> u32 {
    static TABLE: std::sync::OnceLock<[u32; 256]> = std::sync::OnceLock::new();
    let t = TABLE.get_or_init(|| {
        let mut t = [0u32; 256];
        for (i, e) in t.iter_mut().enumerate() {
            let mut c = i as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xedb88320 ^ (c >> 1) } else { c >> 1 };
            }
            *e = c;
        }
        t
    });
    let mut c = !0u32;
    for p in parts {
        for &b in *p {
            c = t[((c ^ b as u32) & 0xff) as usize] ^ (c >> 8);
        }
    }
    !c
}

fn write_chunk(out: &mut Vec<u8>, b: &[u8], name: &[u8; 4]) {
    out.extend_from_slice(&(b.len() as u32).to_be_bytes());
    out.extend_from_slice(name);
    out.extend_from_slice(b);
    out.extend_from_slice(&crc32(&[name, b]).to_be_bytes());
}

fn abs8(d: u8) -> usize {
    if d < 128 { d as usize } else { 256 - d as usize }
}

fn paeth(a: u8, b: u8, c: u8) -> u8 {
    // This is an optimized version of the sample code in the PNG spec (Go's paeth).
    let mut pc = c as i32;
    let mut pa = b as i32 - pc;
    let mut pb = a as i32 - pc;
    pc = (pa + pb).abs();
    pa = pa.abs();
    pb = pb.abs();
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}

/// Go's `filter`: tries up, Paeth, none, sub, average and keeps the smallest sum of
/// absolute differences (early exit as in Go).
fn filter(cr: &mut [Vec<u8>; 5], pr: &[u8], bpp: usize) -> usize {
    let n = cr[0].len() - 1;
    let (c0, rest) = cr.split_at_mut(1);
    let cdat0 = &c0[0][1..];
    let pdat = &pr[1..];
    let [c1, c2, c3, c4] = rest else { unreachable!() };
    let (cdat1, cdat2, cdat3, cdat4) = (&mut c1[1..], &mut c2[1..], &mut c3[1..], &mut c4[1..]);

    // The up filter.
    let mut sum = 0;
    for i in 0..n {
        cdat2[i] = cdat0[i].wrapping_sub(pdat[i]);
        sum += abs8(cdat2[i]);
    }
    let mut best = sum;
    let mut filter = FT_UP;

    // The Paeth filter.
    sum = 0;
    for i in 0..bpp {
        cdat4[i] = cdat0[i].wrapping_sub(pdat[i]);
        sum += abs8(cdat4[i]);
    }
    for i in bpp..n {
        cdat4[i] = cdat0[i].wrapping_sub(paeth(cdat0[i - bpp], pdat[i], pdat[i - bpp]));
        sum += abs8(cdat4[i]);
        if sum >= best {
            break;
        }
    }
    if sum < best {
        best = sum;
        filter = FT_PAETH;
    }

    // The none filter.
    sum = 0;
    for &c in cdat0.iter().take(n) {
        sum += abs8(c);
        if sum >= best {
            break;
        }
    }
    if sum < best {
        best = sum;
        filter = FT_NONE;
    }

    // The sub filter.
    sum = 0;
    for i in 0..bpp {
        cdat1[i] = cdat0[i];
        sum += abs8(cdat1[i]);
    }
    for i in bpp..n {
        cdat1[i] = cdat0[i].wrapping_sub(cdat0[i - bpp]);
        sum += abs8(cdat1[i]);
        if sum >= best {
            break;
        }
    }
    if sum < best {
        best = sum;
        filter = FT_SUB;
    }

    // The average filter.
    sum = 0;
    for i in 0..bpp {
        cdat3[i] = cdat0[i].wrapping_sub(pdat[i] / 2);
        sum += abs8(cdat3[i]);
    }
    for i in bpp..n {
        cdat3[i] = cdat0[i].wrapping_sub(((cdat0[i - bpp] as u32 + pdat[i] as u32) / 2) as u8);
        sum += abs8(cdat3[i]);
        if sum >= best {
            break;
        }
    }
    if sum < best {
        filter = FT_AVERAGE;
    }
    filter
}

/// Go's bufio.Writer of 32 KiB in front of the encoder: every flush (or large direct
/// write) becomes one IDAT chunk.
pub(crate) struct ChunkWriter {
    buf: Vec<u8>,
    out: Vec<u8>,
}

const BUF_SIZE: usize = 1 << 15;

impl ChunkWriter {
    fn new(out: Vec<u8>) -> Self {
        ChunkWriter { buf: Vec::with_capacity(BUF_SIZE), out }
    }
    /// bufio.Writer.Write
    pub(crate) fn write(&mut self, mut p: &[u8]) {
        while p.len() > BUF_SIZE - self.buf.len() {
            if self.buf.is_empty() {
                // Large write, empty buffer: written directly.
                write_chunk(&mut self.out, p, b"IDAT");
                return;
            }
            let n = BUF_SIZE - self.buf.len();
            self.buf.extend_from_slice(&p[..n]);
            p = &p[n..];
            self.flush();
        }
        self.buf.extend_from_slice(p);
    }
    fn flush(&mut self) {
        if self.buf.is_empty() {
            return;
        }
        let b = std::mem::take(&mut self.buf);
        write_chunk(&mut self.out, &b, b"IDAT");
        self.buf = b;
        self.buf.clear();
    }
}

/// Encodes an opaque RGBA image like Go's `png.Encode`.
pub fn encode(img: &Image) -> Vec<u8> {
    let mut out = PNG_HEADER.to_vec();
    let mut ihdr = [0u8; 13];
    ihdr[0..4].copy_from_slice(&(img.width as u32).to_be_bytes());
    ihdr[4..8].copy_from_slice(&(img.height as u32).to_be_bytes());
    ihdr[8] = 8;
    ihdr[9] = 2; // ctTrueColor
    write_chunk(&mut out, &ihdr, b"IHDR");

    let opaque = img.pix.chunks_exact(4).all(|p| p[3] == 0xff);
    assert!(opaque, "gopng: only opaque images are supported");
    let w = img.width as usize;
    let sz = 1 + 3 * w;
    let mut cr: [Vec<u8>; 5] = std::array::from_fn(|i| {
        let mut v = vec![0u8; sz];
        v[0] = i as u8;
        v
    });
    let mut pr = vec![0u8; sz];
    let mut zw = crate::goflate::ZlibWriter::new(ChunkWriter::new(out));
    for y in 0..img.height as usize {
        let row = &img.pix[y * w * 4..(y + 1) * w * 4];
        for (x, p) in row.chunks_exact(4).enumerate() {
            cr[0][1 + 3 * x..4 + 3 * x].copy_from_slice(&p[..3]);
        }
        let f = filter(&mut cr, &pr, 3);
        zw.write(&cr[f]);
        std::mem::swap(&mut pr, &mut cr[0]);
        cr[0][0] = 0;
    }
    let mut cw = zw.close();
    cw.flush();
    let mut out = cw.out;
    write_chunk(&mut out, &[], b"IEND");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc_of_iend() {
        assert_eq!(crc32(&[b"IEND", b""]), 0xae426082);
    }
}

#[cfg(test)]
mod golden {
    use crate::images::Image;

    /// The synthetic pictures of the temporary Go test (gradient, noise, flat with dots),
    /// encoded by Go's image/png: same bytes.
    #[test]
    fn png_matches_go() {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata");
        for (name, w, h) in [("synth_small.png", 7i64, 5i64), ("synth_large.png", 640, 360)] {
            let mut img = Image::new(w, h);
            let mut s: u32 = 12345;
            for y in 0..h {
                for x in 0..w {
                    s = s.wrapping_mul(1103515245).wrapping_add(12345);
                    let (r, g, b) = if y < h / 3 {
                        (x as u8, y as u8, (x + y) as u8)
                    } else if y < 2 * h / 3 {
                        ((s >> 24) as u8, (s >> 16) as u8, (s >> 8) as u8)
                    } else if (x * 7 + y * 3) % 97 == 0 {
                        (255, 220, 0)
                    } else {
                        (60, 90, 140)
                    };
                    img.set(x, y, [r, g, b, 255]);
                }
            }
            let want = std::fs::read(base.join(name)).unwrap();
            assert!(super::encode(&img) == want, "{name}: other bytes than Go's image/png");
        }
    }
}
