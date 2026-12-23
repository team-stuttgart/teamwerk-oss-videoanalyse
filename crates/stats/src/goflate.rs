//! Port of the parts of Go's compress/flate (Go 1.26+, the klauspost-based encoder) and
//! compress/zlib that `zlib.NewWriterLevel(w, zlib.DefaultCompression)` uses: level 6
//! (fastEncL6), the Huffman bit writer and the dynamic/Huffman-only/stored block choice.
//! Same output bytes and the same sequence of writes to the underlying writer (Go's
//! image/png cuts its IDAT chunks along them). Float32/float64 expressions that Go fuses
//! on arm64 (checked in the disassembly) use `mul_add`.

#![allow(clippy::excessive_precision)]

use crate::gopng::ChunkWriter;

// deflate.go
const MAX_MATCH_LENGTH: i32 = 258;
const MAX_STORE_BLOCK_SIZE: usize = 65535;

// deflatefast.go
const TABLE_BITS: u8 = 15;
const TABLE_SIZE: usize = 1 << TABLE_BITS;
const HASH_LONG_BYTES: u8 = 7;
const BASE_MATCH_OFFSET: i32 = 1;
const BASE_MATCH_LENGTH: i32 = 3;
const MAX_MATCH_OFFSET: i32 = 1 << 15;
const ALLOC_HISTORY: usize = MAX_STORE_BLOCK_SIZE * 5;
const BUFFER_RESET: i32 = ((1i64 << 31) - ALLOC_HISTORY as i64 - MAX_STORE_BLOCK_SIZE as i64 - 1) as i32;

// token.go
const LENGTH_SHIFT: u32 = 22;
const OFFSET_MASK: u32 = (1 << LENGTH_SHIFT) - 1;
const MATCH_TYPE: u32 = 1 << 30;
const MATCH_OFFSET_ONLY_MASK: u32 = 0xffff;

// huffman_bit_writer.go
const OFFSET_CODE_COUNT: usize = 30;
const END_BLOCK_MARKER: usize = 256;
const LENGTH_CODES_START: usize = 257;
const CODEGEN_CODE_COUNT: usize = 19;
const BAD_CODE: u8 = 255;
const MAX_PREDEFINED_TOKENS: u16 = 250;
const BUFFER_FLUSH_SIZE: usize = 246;
const LENGTH_EXTRA_BITS_MIN_CODE: u8 = 8;
const OFFSET_EXTRA_BITS_MIN_CODE: u32 = 4;

// huffman_code.go
const MAX_BITS_LIMIT: usize = 16;
const LITERAL_COUNT: usize = 286;

const MAX_INT32: i64 = i32::MAX as i64;

static LENGTH_CODES: [u8; 256] = {
    let mut t = [0u8; 256];
    // lengthCodes[len-3] per RFC 1951: base lengths of codes 257..285
    const BASE: [u16; 29] = [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
    let mut code = 0;
    let mut l = 0;
    while l < 256 {
        while code + 1 < 29 && (l + 3) as u16 >= BASE[code + 1] {
            code += 1;
        }
        t[l] = code as u8;
        l += 1;
    }
    t
};

fn length_codes1(l: u8) -> usize {
    LENGTH_CODES[l as usize] as usize + 1
}

static OFFSET_CODES: [u32; 256] = {
    let mut t = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        // code c covers offsets base(c) .. base(c+1)-1 (offset-1 coded)
        t[i] = if i < 4 { i as u32 } else { 2 * (31 - (i as u32).leading_zeros()) + (((i as u32) >> (30 - (i as u32).leading_zeros())) & 1) };
        i += 1;
    }
    t
};

fn offset_code(off: u32) -> u32 {
    if off < 256 {
        return OFFSET_CODES[off as usize];
    }
    OFFSET_CODES[((off >> 7) & 0xff) as usize] + 14
}

static LENGTH_EXTRA_BITS: [u8; 32] =
    [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0, 0, 0, 0];
static LENGTH_BASE: [u8; 32] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 10, 12, 14, 16, 20, 24, 28, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 255, 0, 0, 0,
];
static OFFSET_EXTRA_BITS: [i8; 32] =
    [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13, 14, 14];
static OFFSET_COMBINED: [u32; 32] = [
    0x0, 0x0, 0x0, 0x0, 0x401, 0x601, 0x802, 0xc02, 0x1003, 0x1803, 0x2004, 0x3004, 0x4005, 0x6005, 0x8006, 0xc006, 0x10007,
    0x18007, 0x20008, 0x30008, 0x40009, 0x60009, 0x8000a, 0xc000a, 0x10000b, 0x18000b, 0x20000c, 0x30000c, 0x40000d,
    0x60000d, 0x0, 0x0,
];
static CODEGEN_ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];

fn load_le32(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes(b[i..i + 4].try_into().unwrap())
}

fn load_le64(b: &[u8], i: usize) -> u64 {
    u64::from_le_bytes(b[i..i + 8].try_into().unwrap())
}

fn hash_len(u: u64, b: u8, n: u8) -> u32 {
    const PRIME4: u32 = 2654435761;
    const PRIME7: u64 = 58295818150454627;
    match n {
        7 => ((u << (64 - 56)).wrapping_mul(PRIME7) >> (64 - b)) as u32,
        _ => (u as u32).wrapping_mul(PRIME4) >> (32 - b),
    }
}

fn match_len(a: &[u8], b: &[u8]) -> usize {
    let mut n = 0;
    let mut left = a.len();
    while left >= 8 {
        let diff = load_le64(a, n) ^ load_le64(b, n);
        if diff != 0 {
            return n + (diff.trailing_zeros() >> 3) as usize;
        }
        n += 8;
        left -= 8;
    }
    let start = n;
    for i in start..a.len() {
        if a[i] != b[i] {
            break;
        }
        n += 1;
    }
    n
}

// ---------------------------------------------------------------- tokens

struct Tokens {
    extra_hist: [u16; 32],
    off_hist: [u16; 32],
    lit_hist: [u16; 256],
    n_filled: i64,
    n: u16,
    tokens: Vec<u32>,
}

impl Tokens {
    fn new() -> Self {
        Tokens { extra_hist: [0; 32], off_hist: [0; 32], lit_hist: [0; 256], n_filled: 0, n: 0, tokens: vec![0; 65536] }
    }
    fn reset(&mut self) {
        if self.n == 0 {
            return;
        }
        self.n = 0;
        self.n_filled = 0;
        self.lit_hist = [0; 256];
        self.extra_hist = [0; 32];
        self.off_hist = [0; 32];
    }
    fn add_literal(&mut self, lit: u8) {
        self.tokens[self.n as usize] = lit as u32;
        self.lit_hist[lit as usize] += 1;
        self.n += 1;
    }
    fn add_match_long(&mut self, mut xlength: i32, mut xoffset: u32) {
        let oc = offset_code(xoffset);
        xoffset |= oc << 16;
        while xlength > 0 {
            let mut xl = xlength;
            if xl > 258 {
                xl = if xl > 258 + BASE_MATCH_LENGTH { 258 } else { 258 - BASE_MATCH_LENGTH };
            }
            xlength -= xl;
            xl -= BASE_MATCH_LENGTH;
            self.extra_hist[length_codes1(xl as u8)] += 1;
            self.off_hist[(oc & 31) as usize] += 1;
            self.tokens[self.n as usize] = MATCH_TYPE | (xl as u32) << LENGTH_SHIFT | xoffset;
            self.n += 1;
        }
    }
    fn add_eob(&mut self) {
        self.tokens[self.n as usize] = END_BLOCK_MARKER as u32;
        self.extra_hist[0] += 1;
        self.n += 1;
    }
    fn estimated_bits(&self) -> i64 {
        let mut shannon = 0f32;
        let mut bits: i64 = 0;
        let mut n_matches: i64 = 0;
        let total = self.n as i64 + self.n_filled;
        if total > 0 {
            let inv_total = 1.0f32 / total as f32;
            for &v in &self.lit_hist {
                if v > 0 {
                    let n = v as f32;
                    shannon = (-m_fast_log2(n * inv_total)).max(1.0).min(15.0).mul_add(n, shannon);
                }
            }
            // Just add 15 for EOB
            shannon += 15.0;
            for (i, &v) in self.extra_hist[1..LITERAL_COUNT - 256].iter().enumerate() {
                if v > 0 {
                    let n = v as f32;
                    shannon = (-m_fast_log2(n * inv_total)).max(1.0).min(15.0).mul_add(n, shannon);
                    bits += LENGTH_EXTRA_BITS[i & 31] as i64 * v as i64;
                    n_matches += v as i64;
                }
            }
        }
        if n_matches > 0 {
            let inv_total = 1.0f32 / n_matches as f32;
            for (i, &v) in self.off_hist[..OFFSET_CODE_COUNT].iter().enumerate() {
                if v > 0 {
                    let n = v as f32;
                    shannon = (-m_fast_log2(n * inv_total)).max(1.0).min(15.0).mul_add(n, shannon);
                    bits += OFFSET_EXTRA_BITS[i & 31] as i64 * v as i64;
                }
            }
        }
        shannon as i64 + bits
    }
}

/// mFastLog2 (float32; both multiply-adds fused as in Go on arm64).
fn m_fast_log2(val: f32) -> f32 {
    let mut ux = val.to_bits() as i32;
    let mut log2 = (((ux >> 23) & 255) - 128) as f32;
    ux &= -0x7f800001;
    ux += 127 << 23;
    let uval = f32::from_bits(ux as u32);
    log2 += (-0.34484843f32).mul_add(uval, 2.02466578f32).mul_add(uval, -0.67487759f32);
    log2
}

// ---------------------------------------------------------------- huffman_code.go

type Hcode = u32;

fn hlen(h: Hcode) -> u8 {
    h as u8
}
fn code64(h: Hcode) -> u64 {
    (h >> 8) as u64
}
fn newhcode(code: u16, length: u8) -> Hcode {
    length as u32 | (code as u32) << 8
}
fn reverse_bits(x: u16, b: u8) -> u16 {
    (x << ((16 - b as u32) & 15)).reverse_bits()
}

#[derive(Clone, Copy, Default)]
struct LiteralNode {
    literal: u16,
    freq: u16,
}

#[derive(Clone, Copy, Default)]
struct LevelInfo {
    level: i32,
    last_freq: i32,
    next_char_freq: i32,
    next_pair_freq: i32,
    needed: i32,
}

#[derive(Clone)]
struct HuffmanEncoder {
    codes: Vec<Hcode>,
    bit_count: [i32; 17],
}

impl HuffmanEncoder {
    fn new(size: usize) -> Self {
        HuffmanEncoder { codes: vec![0; size], bit_count: [0; 17] }
    }

    fn bit_length(&self, freq: &[u16]) -> i64 {
        let mut total = 0i64;
        for (i, &f) in freq.iter().enumerate() {
            if f != 0 {
                total += f as i64 * hlen(self.codes[i]) as i64;
            }
        }
        total
    }

    fn can_encode_len(&self, freq: &[u16]) -> i64 {
        let mut total = 0i64;
        for (i, &f) in freq.iter().enumerate() {
            if f != 0 {
                let code = self.codes[i];
                if code == 0 {
                    return MAX_INT32;
                }
                total += f as i64 * hlen(code) as i64;
            }
        }
        total
    }

    fn bit_counts(&mut self, list: &mut Vec<LiteralNode>, mut max_bits: i32) -> Vec<i32> {
        assert!(max_bits < MAX_BITS_LIMIT as i32, "flate: maxBits too large");
        let n = list.len() as i32;
        list.push(LiteralNode { literal: u16::MAX, freq: u16::MAX });
        if max_bits > n - 1 {
            max_bits = n - 1;
        }
        let mut levels = [LevelInfo::default(); MAX_BITS_LIMIT + 1];
        let mut leaf_counts = [[0i32; MAX_BITS_LIMIT]; MAX_BITS_LIMIT + 1];
        for level in 1..=max_bits {
            levels[level as usize] = LevelInfo {
                level,
                last_freq: list[1].freq as i32,
                next_char_freq: list[2].freq as i32,
                next_pair_freq: list[0].freq as i32 + list[1].freq as i32,
                needed: 0,
            };
            leaf_counts[level as usize][level as usize] = 2;
            if level == 1 {
                levels[level as usize].next_pair_freq = i32::MAX;
            }
        }
        levels[max_bits as usize].needed = 2 * n - 4;
        let mut level = max_bits as usize;
        while level < 16 {
            let l = levels[level];
            if l.next_pair_freq == i32::MAX && l.next_char_freq == i32::MAX {
                levels[level].needed = 0;
                levels[level + 1].next_pair_freq = i32::MAX;
                level += 1;
                continue;
            }
            let prev_freq = l.last_freq;
            if l.next_char_freq < l.next_pair_freq {
                let nn = leaf_counts[level][level] + 1;
                levels[level].last_freq = l.next_char_freq;
                leaf_counts[level][level] = nn;
                let e = list[nn as usize];
                levels[level].next_char_freq = if e.literal < u16::MAX { e.freq as i32 } else { i32::MAX };
            } else {
                levels[level].last_freq = l.next_pair_freq;
                let save = leaf_counts[level][level];
                leaf_counts[level] = leaf_counts[level - 1];
                leaf_counts[level][level] = save;
                levels[(l.level - 1) as usize].needed = 2;
            }
            levels[level].needed -= 1;
            if levels[level].needed == 0 {
                if l.level == max_bits {
                    break;
                }
                levels[(l.level + 1) as usize].next_pair_freq = prev_freq + levels[level].last_freq;
                level += 1;
            } else {
                while levels[level - 1].needed > 0 {
                    level -= 1;
                }
            }
        }
        assert_eq!(leaf_counts[max_bits as usize][max_bits as usize], n, "leafCounts[maxBits][maxBits] != n");
        list.pop();
        let mut bits = 1;
        let counts = leaf_counts[max_bits as usize];
        let mut level = max_bits;
        while level > 0 {
            self.bit_count[bits] = counts[level as usize] - counts[level as usize - 1];
            bits += 1;
            level -= 1;
        }
        self.bit_count[..=max_bits as usize].to_vec()
    }

    fn assign_encoding_and_size(&mut self, bit_count: &[i32], list: &mut [LiteralNode]) {
        let mut code: u16 = 0;
        let mut end = list.len();
        for (n, &bits) in bit_count.iter().enumerate() {
            code <<= 1;
            if n == 0 || bits == 0 {
                continue;
            }
            let chunk = &mut list[end - bits as usize..end];
            chunk.sort_unstable_by_key(|a| a.literal);
            for node in chunk.iter() {
                self.codes[node.literal as usize] = newhcode(reverse_bits(code, n as u8), n as u8);
                code = code.wrapping_add(1);
            }
            end -= bits as usize;
        }
    }

    fn generate(&mut self, freq: &[u16], max_bits: i32) {
        let mut list: Vec<LiteralNode> = Vec::with_capacity(freq.len() + 1);
        for (i, &f) in freq.iter().enumerate() {
            if f != 0 {
                list.push(LiteralNode { literal: i as u16, freq: f });
            } else {
                self.codes[i] = 0;
            }
        }
        if list.len() <= 2 {
            for (i, node) in list.iter().enumerate() {
                self.codes[node.literal as usize] = newhcode(i as u16, 1);
            }
            return;
        }
        list.sort_unstable_by_key(|a| ((a.freq as i64) << 10) + a.literal as i64);
        let bit_count = self.bit_counts(&mut list, max_bits);
        self.assign_encoding_and_size(&bit_count, &mut list);
    }
}

fn fixed_literal_encoding() -> &'static HuffmanEncoder {
    static E: std::sync::OnceLock<HuffmanEncoder> = std::sync::OnceLock::new();
    E.get_or_init(|| {
        let mut h = HuffmanEncoder::new(LITERAL_COUNT);
        for ch in 0..LITERAL_COUNT as u16 {
            let (bits, size) = match ch {
                0..144 => (ch + 48, 8),
                144..256 => (ch + 400 - 144, 9),
                256..280 => (ch - 256, 7),
                _ => (ch + 192 - 280, 8),
            };
            h.codes[ch as usize] = newhcode(reverse_bits(bits, size), size);
        }
        h
    })
}

fn fixed_offset_encoding() -> &'static HuffmanEncoder {
    static E: std::sync::OnceLock<HuffmanEncoder> = std::sync::OnceLock::new();
    E.get_or_init(|| {
        let mut h = HuffmanEncoder::new(30);
        for ch in 0..30u16 {
            h.codes[ch as usize] = newhcode(reverse_bits(ch, 5), 5);
        }
        h
    })
}

fn huff_offset() -> &'static HuffmanEncoder {
    static E: std::sync::OnceLock<HuffmanEncoder> = std::sync::OnceLock::new();
    E.get_or_init(|| {
        let mut freq = [0u16; OFFSET_CODE_COUNT];
        freq[0] = 1;
        let mut h = HuffmanEncoder::new(OFFSET_CODE_COUNT);
        h.generate(&freq, 15);
        h
    })
}

fn histogram(b: &[u8], h: &mut [u16]) {
    for &t in b {
        h[t as usize] = h[t as usize].wrapping_add(1);
    }
}

// ---------------------------------------------------------------- huffman_bit_writer.go

/// Which encoder a block is written with.
#[derive(Clone, Copy, PartialEq)]
enum Enc {
    Fixed,
    Own,
}

struct HuffmanBitWriter {
    writer: ChunkWriter,
    bits: u64,
    nbits: u8,
    nbytes: u8,
    wrote_huffman: bool,
    literal_encoding: HuffmanEncoder,
    tmp_lit_encoding: HuffmanEncoder,
    offset_encoding: HuffmanEncoder,
    codegen_encoding: HuffmanEncoder,
    prev_header: i64,
    log_new_table_penalty: u32,
    bytes: [u8; 256 + 8],
    literal_freq: [u16; LENGTH_CODES_START + 32],
    offset_freq: [u16; 32],
    codegen_freq: [u16; CODEGEN_CODE_COUNT],
    codegen: [u8; LITERAL_COUNT + OFFSET_CODE_COUNT + 1],
}

impl HuffmanBitWriter {
    fn new(w: ChunkWriter) -> Self {
        HuffmanBitWriter {
            writer: w,
            bits: 0,
            nbits: 0,
            nbytes: 0,
            wrote_huffman: false,
            literal_encoding: HuffmanEncoder::new(LITERAL_COUNT),
            tmp_lit_encoding: HuffmanEncoder::new(LITERAL_COUNT),
            offset_encoding: HuffmanEncoder::new(OFFSET_CODE_COUNT),
            codegen_encoding: HuffmanEncoder::new(CODEGEN_CODE_COUNT),
            prev_header: 0,
            log_new_table_penalty: 0,
            bytes: [0; 256 + 8],
            literal_freq: [0; LENGTH_CODES_START + 32],
            offset_freq: [0; 32],
            codegen_freq: [0; CODEGEN_CODE_COUNT],
            codegen: [0; LITERAL_COUNT + OFFSET_CODE_COUNT + 1],
        }
    }

    fn can_reuse(&self, t: &Tokens) -> bool {
        for (i, &v) in t.off_hist[..OFFSET_CODE_COUNT].iter().enumerate() {
            if v != 0 && self.offset_encoding.codes[i] == 0 {
                return false;
            }
        }
        for (i, &v) in t.extra_hist[..LITERAL_COUNT - 256].iter().enumerate() {
            if v != 0 && self.literal_encoding.codes[256 + i] == 0 {
                return false;
            }
        }
        for (i, &v) in t.lit_hist.iter().enumerate() {
            if v != 0 && self.literal_encoding.codes[i] == 0 {
                return false;
            }
        }
        true
    }

    fn flush(&mut self) {
        if self.prev_header > 0 {
            self.write_code(self.literal_encoding.codes[END_BLOCK_MARKER]);
            self.prev_header = 0;
        }
        let mut n = self.nbytes as usize;
        while self.nbits != 0 {
            self.bytes[n] = self.bits as u8;
            self.bits >>= 8;
            if self.nbits > 8 {
                self.nbits -= 8;
            } else {
                self.nbits = 0;
            }
            n += 1;
        }
        self.bits = 0;
        if n > 0 {
            let b = self.bytes;
            self.writer.write(&b[..n]);
        }
        self.nbytes = 0;
    }

    fn write_bits(&mut self, b: i32, nb: u8) {
        self.bits |= (b as u32 as u64) << (self.nbits & 63);
        self.nbits += nb;
        if self.nbits >= 48 {
            self.flush_bits();
        }
    }

    fn write_bytes(&mut self, bytes: &[u8]) {
        let mut n = self.nbytes as usize;
        assert!(self.nbits & 7 == 0, "writeBytes with unfinished bits");
        while self.nbits != 0 {
            self.bytes[n] = self.bits as u8;
            self.bits >>= 8;
            self.nbits -= 8;
            n += 1;
        }
        if n != 0 {
            let b = self.bytes;
            self.writer.write(&b[..n]);
        }
        self.nbytes = 0;
        self.writer.write(bytes);
    }

    fn generate_codegen(&mut self, num_literals: usize, num_offsets: usize, lit: &HuffmanEncoder, off: &HuffmanEncoder) {
        self.codegen_freq = [0; CODEGEN_CODE_COUNT];
        let codegen = &mut self.codegen;
        for i in 0..num_literals {
            codegen[i] = hlen(lit.codes[i]);
        }
        for i in 0..num_offsets {
            codegen[num_literals + i] = hlen(off.codes[i]);
        }
        codegen[num_literals + num_offsets] = BAD_CODE;
        let mut size = codegen[0];
        let mut count: i32 = 1;
        let mut out_index = 0;
        let mut in_index = 1;
        while size != BAD_CODE {
            let next_size = codegen[in_index];
            if next_size == size {
                count += 1;
                in_index += 1;
                continue;
            }
            if size != 0 {
                codegen[out_index] = size;
                out_index += 1;
                self.codegen_freq[size as usize] += 1;
                count -= 1;
                while count >= 3 {
                    let n = 6.min(count);
                    codegen[out_index] = 16;
                    out_index += 1;
                    codegen[out_index] = (n - 3) as u8;
                    out_index += 1;
                    self.codegen_freq[16] += 1;
                    count -= n;
                }
            } else {
                while count >= 11 {
                    let n = 138.min(count);
                    codegen[out_index] = 18;
                    out_index += 1;
                    codegen[out_index] = (n - 11) as u8;
                    out_index += 1;
                    self.codegen_freq[18] += 1;
                    count -= n;
                }
                if count >= 3 {
                    codegen[out_index] = 17;
                    out_index += 1;
                    codegen[out_index] = (count - 3) as u8;
                    out_index += 1;
                    self.codegen_freq[17] += 1;
                    count = 0;
                }
            }
            count -= 1;
            while count >= 0 {
                codegen[out_index] = size;
                out_index += 1;
                self.codegen_freq[size as usize] += 1;
                count -= 1;
            }
            size = next_size;
            count = 1;
            in_index += 1;
        }
        codegen[out_index] = BAD_CODE;
    }

    fn codegens(&self) -> usize {
        let mut n = self.codegen_freq.len();
        while n > 4 && self.codegen_freq[CODEGEN_ORDER[n - 1]] == 0 {
            n -= 1;
        }
        n
    }

    fn header_size(&self) -> (i64, usize) {
        let n = self.codegens();
        (
            3 + 5 + 5 + 4 + (3 * n as i64)
                + self.codegen_encoding.bit_length(&self.codegen_freq)
                + self.codegen_freq[16] as i64 * 2
                + self.codegen_freq[17] as i64 * 3
                + self.codegen_freq[18] as i64 * 7,
            n,
        )
    }

    fn dynamic_reuse_size(&self) -> i64 {
        self.literal_encoding.bit_length(&self.literal_freq) + self.offset_encoding.bit_length(&self.offset_freq)
    }

    fn dynamic_size(&self, extra_bits: i64) -> (i64, usize) {
        let (header, n) = self.header_size();
        (
            header
                + self.literal_encoding.bit_length(&self.literal_freq)
                + self.offset_encoding.bit_length(&self.offset_freq)
                + extra_bits,
            n,
        )
    }

    fn extra_bit_size(&self) -> i64 {
        let mut total = 0i64;
        for (i, &n) in self.literal_freq[257..LITERAL_COUNT].iter().enumerate() {
            total += n as i64 * LENGTH_EXTRA_BITS[i & 31] as i64;
        }
        for (i, &n) in self.offset_freq[..OFFSET_CODE_COUNT].iter().enumerate() {
            total += n as i64 * OFFSET_EXTRA_BITS[i & 31] as i64;
        }
        total
    }

    fn fixed_size(&self, extra_bits: i64) -> i64 {
        3 + fixed_literal_encoding().bit_length(&self.literal_freq)
            + fixed_offset_encoding().bit_length(&self.offset_freq)
            + extra_bits
    }

    fn stored_size(input: Option<&[u8]>) -> (i64, bool) {
        match input {
            None => (0, false),
            Some(b) if b.len() <= MAX_STORE_BLOCK_SIZE => ((b.len() as i64 + 5) * 8, true),
            Some(_) => (0, false),
        }
    }

    fn write_code(&mut self, c: Hcode) {
        self.bits |= code64(c) << (self.nbits & 63);
        self.nbits += hlen(c);
        if self.nbits >= 48 {
            self.flush_bits();
        }
    }

    fn flush_bits(&mut self) {
        let bits = self.bits;
        self.bits >>= 48;
        self.nbits -= 48;
        let mut n = self.nbytes as usize;
        self.bytes[n..n + 8].copy_from_slice(&bits.to_le_bytes());
        n += 6;
        if n >= BUFFER_FLUSH_SIZE {
            let b = self.bytes;
            self.writer.write(&b[..n]);
            n = 0;
        }
        self.nbytes = n as u8;
    }

    fn write_dynamic_header(&mut self, num_literals: usize, num_offsets: usize, num_codegens: usize, is_eof: bool) {
        let first_bits = if is_eof { 5 } else { 4 };
        self.write_bits(first_bits, 3);
        self.write_bits((num_literals - 257) as i32, 5);
        self.write_bits((num_offsets - 1) as i32, 5);
        self.write_bits((num_codegens - 4) as i32, 4);
        for i in 0..num_codegens {
            let value = hlen(self.codegen_encoding.codes[CODEGEN_ORDER[i]]);
            self.write_bits(value as i32, 3);
        }
        let mut i = 0;
        loop {
            let code_word = self.codegen[i];
            i += 1;
            if code_word == BAD_CODE {
                break;
            }
            self.write_code(self.codegen_encoding.codes[code_word as usize]);
            match code_word {
                16 => {
                    self.write_bits(self.codegen[i] as i32, 2);
                    i += 1;
                }
                17 => {
                    self.write_bits(self.codegen[i] as i32, 3);
                    i += 1;
                }
                18 => {
                    self.write_bits(self.codegen[i] as i32, 7);
                    i += 1;
                }
                _ => {}
            }
        }
    }

    fn write_stored_header(&mut self, length: usize, is_eof: bool) {
        if self.prev_header > 0 {
            self.write_code(self.literal_encoding.codes[END_BLOCK_MARKER]);
            self.prev_header = 0;
        }
        // To write EOF, use a fixed encoding block. 10 bits instead of 5 bytes.
        if length == 0 && is_eof {
            self.write_fixed_header(is_eof);
            // EOB: 7 bits, value: 0
            self.write_bits(0, 7);
            self.flush();
            return;
        }
        self.write_bits(if is_eof { 1 } else { 0 }, 3);
        self.flush();
        self.write_bits(length as i32, 16);
        self.write_bits(!(length as u16) as i32, 16);
    }

    fn write_fixed_header(&mut self, is_eof: bool) {
        if self.prev_header > 0 {
            self.write_code(self.literal_encoding.codes[END_BLOCK_MARKER]);
            self.prev_header = 0;
        }
        self.write_bits(if is_eof { 3 } else { 2 }, 3);
    }

    fn write_block_dynamic(&mut self, tokens: &mut Tokens, eof: bool, input: Option<&[u8]>, sync: bool) {
        let sync = sync || eof;
        if sync {
            tokens.add_eob();
        } else {
            tokens.extra_hist[0] = 1;
        }
        if (self.wrote_huffman || eof) && self.prev_header > 0 {
            self.write_code(self.literal_encoding.codes[END_BLOCK_MARKER]);
            self.prev_header = 0;
            self.wrote_huffman = false;
        }
        if self.prev_header > 0 && !self.can_reuse(tokens) {
            self.write_code(self.literal_encoding.codes[END_BLOCK_MARKER]);
            self.prev_header = 0;
        }
        let (num_literals, num_offsets) = self.index_tokens(tokens);
        let mut extra_bits = 0;
        let (ssize, storable) = Self::stored_size(input);
        if storable || self.prev_header > 0 {
            extra_bits = self.extra_bit_size();
        }
        let mut size;
        if self.prev_header > 0 {
            let mut new_size = self.prev_header + tokens.estimated_bits();
            new_size += hlen(self.literal_encoding.codes[END_BLOCK_MARKER]) as i64 + (new_size >> self.log_new_table_penalty);
            let reuse_size = self.dynamic_reuse_size() + extra_bits;
            if new_size < reuse_size {
                self.write_code(self.literal_encoding.codes[END_BLOCK_MARKER]);
                size = new_size;
                self.prev_header = 0;
            } else {
                size = reuse_size;
            }
            if tokens.n < MAX_PREDEFINED_TOKENS {
                let pre_size = self.fixed_size(extra_bits) + 7;
                if pre_size < size {
                    if storable && ssize <= size {
                        self.write_stored_header(input.unwrap().len(), eof);
                        self.write_bytes(input.unwrap());
                        return;
                    }
                    self.write_fixed_header(eof);
                    if !sync {
                        tokens.add_eob();
                    }
                    self.write_tokens(tokens, Enc::Fixed);
                    return;
                }
            }
            if storable && ssize <= size {
                self.write_stored_header(input.unwrap().len(), eof);
                self.write_bytes(input.unwrap());
                return;
            }
        }
        if self.prev_header == 0 {
            self.literal_freq[END_BLOCK_MARKER] = 1;
            self.generate();
            let (lit, off) = (std::mem::replace(&mut self.literal_encoding, HuffmanEncoder::new(0)), std::mem::replace(&mut self.offset_encoding, HuffmanEncoder::new(0)));
            self.generate_codegen(num_literals, num_offsets, &lit, &off);
            self.literal_encoding = lit;
            self.offset_encoding = off;
            let cf = self.codegen_freq;
            self.codegen_encoding.generate(&cf, 7);
            let num_codegens;
            (size, num_codegens) = self.dynamic_size(extra_bits);
            if tokens.n < MAX_PREDEFINED_TOKENS {
                let pre_size = self.fixed_size(extra_bits);
                if pre_size <= size {
                    if storable && ssize <= pre_size {
                        self.write_stored_header(input.unwrap().len(), eof);
                        self.write_bytes(input.unwrap());
                        return;
                    }
                    self.write_fixed_header(eof);
                    if !sync {
                        tokens.add_eob();
                    }
                    self.write_tokens(tokens, Enc::Fixed);
                    return;
                }
            }
            if storable && ssize <= size {
                self.write_stored_header(input.unwrap().len(), eof);
                self.write_bytes(input.unwrap());
                return;
            }
            self.write_dynamic_header(num_literals, num_offsets, num_codegens, eof);
            if !sync {
                self.prev_header = self.header_size().0;
            }
            self.wrote_huffman = false;
        }
        if sync {
            self.prev_header = 0;
        }
        self.write_tokens(tokens, Enc::Own);
    }

    fn index_tokens(&mut self, t: &Tokens) -> (usize, usize) {
        self.literal_freq[..256].copy_from_slice(&t.lit_hist);
        self.literal_freq[256..288].copy_from_slice(&t.extra_hist);
        self.offset_freq = t.off_hist;
        if t.n == 0 {
            return (0, 0);
        }
        let mut num_literals = self.literal_freq.len();
        while self.literal_freq[num_literals - 1] == 0 {
            num_literals -= 1;
        }
        let mut num_offsets = self.offset_freq.len();
        while num_offsets > 0 && self.offset_freq[num_offsets - 1] == 0 {
            num_offsets -= 1;
        }
        if num_offsets == 0 {
            self.offset_freq[0] = 1;
            num_offsets = 1;
        }
        (num_literals, num_offsets)
    }

    fn generate(&mut self) {
        let lf = self.literal_freq;
        self.literal_encoding.generate(&lf[..LITERAL_COUNT], 15);
        let of = self.offset_freq;
        self.offset_encoding.generate(&of[..OFFSET_CODE_COUNT], 15);
    }

    /// Emits one 48-bit group (storeLE64 + write when the buffer is full).
    #[inline]
    fn emit48(&mut self, bits: &mut u64, nbits: &mut u8, nbytes: &mut usize) {
        self.bytes[*nbytes..*nbytes + 8].copy_from_slice(&bits.to_le_bytes());
        *bits >>= 48;
        *nbits -= 48;
        *nbytes += 6;
        if *nbytes >= BUFFER_FLUSH_SIZE {
            let b = self.bytes;
            self.writer.write(&b[..*nbytes]);
            *nbytes = 0;
        }
    }

    fn write_tokens(&mut self, tokens: &Tokens, enc: Enc) {
        let mut toks = &tokens.tokens[..tokens.n as usize];
        if toks.is_empty() {
            return;
        }
        let (len_codes, off_codes): (Vec<Hcode>, Vec<Hcode>) = match enc {
            Enc::Fixed => (fixed_literal_encoding().codes.clone(), fixed_offset_encoding().codes.clone()),
            Enc::Own => (self.literal_encoding.codes.clone(), self.offset_encoding.codes.clone()),
        };
        let mut defer_eob = false;
        if *toks.last().unwrap() == END_BLOCK_MARKER as u32 {
            toks = &toks[..toks.len() - 1];
            defer_eob = true;
        }
        let lits = &len_codes[..256];
        let offs = &off_codes;
        let lengths = &len_codes[LENGTH_CODES_START..];
        let (mut bits, mut nbits, mut nbytes) = (self.bits, self.nbits, self.nbytes as usize);
        for &t in toks {
            if t < 256 {
                let c = lits[t as usize];
                bits |= code64(c) << (nbits & 63);
                nbits += hlen(c);
                if nbits >= 48 {
                    self.emit48(&mut bits, &mut nbits, &mut nbytes);
                }
                continue;
            }
            let length = (t >> LENGTH_SHIFT) as u8;
            let len_code = LENGTH_CODES[length as usize] & 31;
            let c = lengths[len_code as usize];
            bits |= code64(c) << (nbits & 63);
            nbits += hlen(c);
            if nbits >= 48 {
                self.emit48(&mut bits, &mut nbits, &mut nbytes);
            }
            if len_code >= LENGTH_EXTRA_BITS_MIN_CODE {
                let extra_length_bits = LENGTH_EXTRA_BITS[len_code as usize];
                let extra_length = length.wrapping_sub(LENGTH_BASE[len_code as usize]) as i32;
                bits |= (extra_length as u64) << (nbits & 63);
                nbits += extra_length_bits;
                if nbits >= 48 {
                    self.emit48(&mut bits, &mut nbits, &mut nbytes);
                }
            }
            let offset = t & OFFSET_MASK;
            let off_code = (offset >> 16) & 31;
            let c = offs[off_code as usize];
            bits |= code64(c) << (nbits & 63);
            nbits += hlen(c);
            if nbits >= 48 {
                self.emit48(&mut bits, &mut nbits, &mut nbytes);
            }
            if off_code >= OFFSET_EXTRA_BITS_MIN_CODE {
                let comb = OFFSET_COMBINED[off_code as usize];
                bits |= ((offset.wrapping_sub(comb >> 8) & MATCH_OFFSET_ONLY_MASK) as u64) << (nbits & 63);
                nbits += comb as u8;
                if nbits >= 48 {
                    self.emit48(&mut bits, &mut nbits, &mut nbytes);
                }
            }
        }
        self.bits = bits;
        self.nbits = nbits;
        self.nbytes = nbytes as u8;
        if defer_eob {
            self.write_code(len_codes[END_BLOCK_MARKER]);
        }
    }

    fn write_block_huff(&mut self, eof: bool, mut input: &[u8], sync: bool) {
        self.literal_freq = [0; LENGTH_CODES_START + 32];
        if !self.wrote_huffman {
            self.offset_freq = [0; 32];
        }
        const NUM_LITERALS: usize = END_BLOCK_MARKER + 1;
        const NUM_OFFSETS: usize = 1;
        const GUESS_HEADER_SIZE_BITS: i64 = 70 * 8;
        histogram(input, &mut self.literal_freq[..NUM_LITERALS]);
        let (ssize, storable) = Self::stored_size(Some(input));
        if storable && input.len() > 1024 {
            // Quick check for incompressible content.
            let mut abs = 0f64;
            let avg = input.len() as f64 / 256.0;
            let max = (input.len() * 2) as f64;
            for &v in &self.literal_freq[..256] {
                let diff = v as f64 - avg;
                abs = diff.mul_add(diff, abs);
                if abs >= max {
                    break;
                }
            }
            if abs < max {
                self.write_stored_header(input.len(), eof);
                self.write_bytes(input);
                return;
            }
        }
        self.literal_freq[END_BLOCK_MARKER] = 1;
        let lf = self.literal_freq;
        self.tmp_lit_encoding.generate(&lf[..NUM_LITERALS], 15);
        let mut est_bits = self.tmp_lit_encoding.can_encode_len(&lf[..NUM_LITERALS]);
        if est_bits < MAX_INT32 {
            est_bits += self.prev_header;
            if self.prev_header == 0 {
                est_bits += GUESS_HEADER_SIZE_BITS;
            }
            est_bits += est_bits >> self.log_new_table_penalty;
        }
        if storable && ssize <= est_bits {
            self.write_stored_header(input.len(), eof);
            self.write_bytes(input);
            return;
        }
        if self.prev_header > 0 {
            let reuse_size = self.literal_encoding.can_encode_len(&lf[..256]);
            if est_bits < reuse_size {
                self.write_code(self.literal_encoding.codes[END_BLOCK_MARKER]);
                self.prev_header = 0;
            }
        }
        if self.prev_header == 0 {
            std::mem::swap(&mut self.literal_encoding, &mut self.tmp_lit_encoding);
            let lit = std::mem::replace(&mut self.literal_encoding, HuffmanEncoder::new(0));
            self.generate_codegen(NUM_LITERALS, NUM_OFFSETS, &lit, huff_offset());
            self.literal_encoding = lit;
            let cf = self.codegen_freq;
            self.codegen_encoding.generate(&cf, 7);
            let num_codegens = self.codegens();
            self.write_dynamic_header(NUM_LITERALS, NUM_OFFSETS, num_codegens, eof);
            self.wrote_huffman = true;
            self.prev_header = self.header_size().0;
        }
        let encoding: Vec<Hcode> = self.literal_encoding.codes[..256].to_vec();
        let (mut bits, mut nbits, mut nbytes) = (self.bits, self.nbits, self.nbytes as usize);
        while input.len() > 3 {
            if nbits >= 8 {
                let n = nbits >> 3;
                self.bytes[nbytes..nbytes + 8].copy_from_slice(&bits.to_le_bytes());
                bits >>= (n as u32 * 8) & 63;
                nbits -= n * 8;
                nbytes += n as usize;
            }
            if nbytes >= BUFFER_FLUSH_SIZE {
                let b = self.bytes;
                self.writer.write(&b[..nbytes]);
                nbytes = 0;
            }
            let (a, b) = (encoding[input[0] as usize], encoding[input[1] as usize]);
            bits |= code64(a) << (nbits & 63);
            bits |= code64(b) << ((nbits + hlen(a)) & 63);
            let c = encoding[input[2] as usize];
            nbits += hlen(b) + hlen(a);
            bits |= code64(c) << (nbits & 63);
            nbits += hlen(c);
            input = &input[3..];
        }
        for &t in input {
            if nbits >= 48 {
                self.emit48(&mut bits, &mut nbits, &mut nbytes);
            }
            let c = encoding[t as usize];
            bits |= code64(c) << (nbits & 63);
            nbits += hlen(c);
        }
        self.bits = bits;
        self.nbits = nbits;
        self.nbytes = nbytes as u8;
        if self.nbits >= 48 {
            self.flush_bits();
        }
        if eof || sync {
            self.write_code(self.literal_encoding.codes[END_BLOCK_MARKER]);
            self.prev_header = 0;
            self.wrote_huffman = false;
        }
    }
}

// ---------------------------------------------------------------- level6.go

#[derive(Clone, Copy, Default)]
struct TableEntryPrev {
    cur: i32,
    prev: i32,
}

struct FastEncL6 {
    hist: Vec<u8>,
    hist_cap: usize,
    cur: i32,
    table: Vec<i32>,
    b_table: Vec<TableEntryPrev>,
}

impl FastEncL6 {
    fn new() -> Self {
        FastEncL6 {
            hist: Vec::new(),
            hist_cap: 0,
            cur: MAX_STORE_BLOCK_SIZE as i32,
            table: vec![0; TABLE_SIZE],
            b_table: vec![TableEntryPrev::default(); TABLE_SIZE],
        }
    }

    fn add_block(&mut self, src: &[u8]) -> i32 {
        if self.hist.len() + src.len() > self.hist_cap {
            if self.hist_cap == 0 {
                self.hist = Vec::with_capacity(ALLOC_HISTORY);
                self.hist_cap = ALLOC_HISTORY;
            } else {
                assert!(self.hist_cap >= MAX_MATCH_OFFSET as usize * 2, "unexpected buffer size");
                let offset = self.hist.len() as i32 - MAX_MATCH_OFFSET;
                self.hist.copy_within(offset as usize..(offset + MAX_MATCH_OFFSET) as usize, 0);
                self.cur += offset;
                self.hist.truncate(MAX_MATCH_OFFSET as usize);
            }
        }
        let s = self.hist.len() as i32;
        self.hist.extend_from_slice(src);
        s
    }

    fn reset(&mut self) {
        if self.hist_cap < ALLOC_HISTORY {
            self.hist = Vec::with_capacity(ALLOC_HISTORY);
            self.hist_cap = ALLOC_HISTORY;
        }
        if self.cur <= BUFFER_RESET {
            self.cur += MAX_MATCH_OFFSET + self.hist.len() as i32;
        }
        self.hist.clear();
    }

    fn match_len_limited(&self, s: i32, t: i32, src: &[u8]) -> i32 {
        let (s, t) = (s as usize, t as usize);
        let a = &src[s..(s + MAX_MATCH_LENGTH as usize - 4).min(src.len())];
        match_len(a, &src[t..]) as i32
    }

    fn match_len_long(&self, s: i32, t: i32, src: &[u8]) -> i32 {
        match_len(&src[s as usize..], &src[t as usize..]) as i32
    }

    fn encode(&mut self, dst: &mut Tokens, src_in: &[u8]) {
        const INPUT_MARGIN: i32 = 12 - 1;
        const MIN_NON_LITERAL_BLOCK_SIZE: usize = 1 + 1 + INPUT_MARGIN as usize;
        const HASH_SHORT_BYTES: u8 = 4;

        // Protect against e.cur wraparound.
        while self.cur >= BUFFER_RESET {
            if self.hist.is_empty() {
                self.table.fill(0);
                self.b_table.fill(TableEntryPrev::default());
                self.cur = MAX_MATCH_OFFSET;
                break;
            }
            // Shift down everything in the table that isn't already too far away.
            let min_off = self.cur + self.hist.len() as i32 - MAX_MATCH_OFFSET;
            for v in self.table.iter_mut() {
                *v = if *v <= min_off { 0 } else { *v - self.cur + MAX_MATCH_OFFSET };
            }
            for v in self.b_table.iter_mut() {
                if v.cur <= min_off {
                    v.cur = 0;
                    v.prev = 0;
                } else {
                    v.cur = v.cur - self.cur + MAX_MATCH_OFFSET;
                    v.prev = if v.prev <= min_off { 0 } else { v.prev - self.cur + MAX_MATCH_OFFSET };
                }
            }
            self.cur = MAX_MATCH_OFFSET;
        }

        let mut s = self.add_block(src_in);

        // This check isn't in the Snappy implementation, but there, the caller
        // instead of the callee handles this case.
        if src_in.len() < MIN_NON_LITERAL_BLOCK_SIZE {
            // We do not fill the token table.
            // This will be picked up by caller.
            dst.n = src_in.len() as u16;
            return;
        }

        let src = std::mem::take(&mut self.hist);
        let ecur = self.cur;
        let mut next_emit = s;
        let s_limit = src.len() as i32 - INPUT_MARGIN;
        let mut cv = load_le64(&src, s as usize);
        let mut repeat: i32 = 1;
        'outer: loop {
            const SKIP_LOG: i32 = 7;
            const DO_EVERY: i32 = 1;
            let mut next_s = s;
            let mut l: i32 = 0;
            let mut t: i32;
            loop {
                let mut next_hash_s = hash_len(cv, TABLE_BITS, HASH_SHORT_BYTES) as usize;
                let mut next_hash_l = hash_len(cv, TABLE_BITS, HASH_LONG_BYTES) as usize;
                s = next_s;
                next_s = s + DO_EVERY + ((s - next_emit) >> SKIP_LOG);
                if next_s > s_limit {
                    break 'outer;
                }
                let s_candidate = self.table[next_hash_s];
                let mut l_candidate = self.b_table[next_hash_l];
                let next = load_le64(&src, next_s as usize);
                let entry = s + ecur;
                self.table[next_hash_s] = entry;
                let e_long = &mut self.b_table[next_hash_l];
                e_long.prev = e_long.cur;
                e_long.cur = entry;

                next_hash_s = hash_len(next, TABLE_BITS, HASH_SHORT_BYTES) as usize;
                next_hash_l = hash_len(next, TABLE_BITS, HASH_LONG_BYTES) as usize;

                t = l_candidate.cur - ecur;
                if s - t < MAX_MATCH_OFFSET {
                    if cv as u32 == load_le32(&src, t as usize) {
                        // Long candidate matches at least 4 bytes.
                        // Store the next match
                        self.table[next_hash_s] = next_s + ecur;
                        let e_long = &mut self.b_table[next_hash_l];
                        e_long.prev = e_long.cur;
                        e_long.cur = next_s + ecur;

                        // Check the previous long candidate as well.
                        let t2 = l_candidate.prev - ecur;
                        if s - t2 < MAX_MATCH_OFFSET && cv as u32 == load_le32(&src, t2 as usize) {
                            l = self.match_len_limited(s + 4, t + 4, &src) + 4;
                            let ml1 = self.match_len_limited(s + 4, t2 + 4, &src) + 4;
                            if ml1 > l {
                                t = t2;
                                l = ml1;
                                break;
                            }
                        }
                        break;
                    }
                    // Current value did not match, but check if previous long value does.
                    t = l_candidate.prev - ecur;
                    if s - t < MAX_MATCH_OFFSET && cv as u32 == load_le32(&src, t as usize) {
                        // Store the next match
                        self.table[next_hash_s] = next_s + ecur;
                        let e_long = &mut self.b_table[next_hash_l];
                        e_long.prev = e_long.cur;
                        e_long.cur = next_s + ecur;
                        break;
                    }
                }

                t = s_candidate - ecur;
                if s - t < MAX_MATCH_OFFSET && cv as u32 == load_le32(&src, t as usize) {
                    // Found a 4 match...
                    l = self.match_len_limited(s + 4, t + 4, &src) + 4;

                    // Look up next long candidate (at nextS)
                    l_candidate = self.b_table[next_hash_l];

                    // Store the next match
                    self.table[next_hash_s] = next_s + ecur;
                    let e_long = &mut self.b_table[next_hash_l];
                    e_long.prev = e_long.cur;
                    e_long.cur = next_s + ecur;

                    // Check repeat at s + repOff
                    const REP_OFF: i32 = 1;
                    let mut t2 = s - repeat + REP_OFF;
                    if load_le32(&src, t2 as usize) == (cv >> (8 * REP_OFF)) as u32 {
                        let ml = self.match_len_limited(s + 4 + REP_OFF, t2 + 4, &src) + 4;
                        if ml > l {
                            t = t2;
                            l = ml;
                            s += REP_OFF;
                            // Not worth checking more.
                            break;
                        }
                    }

                    // If the next long is a candidate, use that...
                    t2 = l_candidate.cur - ecur;
                    if next_s - t2 < MAX_MATCH_OFFSET {
                        if load_le32(&src, t2 as usize) == next as u32 {
                            let ml = self.match_len_limited(next_s + 4, t2 + 4, &src) + 4;
                            if ml > l {
                                t = t2;
                                s = next_s;
                                l = ml;
                                // This is ok, but check previous as well.
                            }
                        }
                        // If the previous long is a candidate, use that...
                        t2 = l_candidate.prev - ecur;
                        if next_s - t2 < MAX_MATCH_OFFSET && load_le32(&src, t2 as usize) == next as u32 {
                            let ml = self.match_len_limited(next_s + 4, t2 + 4, &src) + 4;
                            if ml > l {
                                t = t2;
                                s = next_s;
                                l = ml;
                                break;
                            }
                        }
                    }
                    break;
                }
                cv = next;
            }

            // Extend the 4-byte match as long as possible.
            if l == 0 {
                l = self.match_len_long(s + 4, t + 4, &src) + 4;
            } else if l == MAX_MATCH_LENGTH {
                l += self.match_len_long(s + l, t + l, &src);
            }

            // Try to locate a better match by checking the end-of-match...
            let s_at = s + l;
            if s_at < s_limit {
                // Allow some bytes at the beginning to mismatch.
                // Sweet spot is 2/3 bytes depending on input.
                // 3 is only a little better when it is but sometimes a lot worse.
                // The skipped bytes are tested in Extend backwards,
                // and still picked up as part of the match if they do.
                const SKIP_BEGINNING: i32 = 2;
                let e_long = self.b_table[hash_len(load_le64(&src, s_at as usize), TABLE_BITS, HASH_LONG_BYTES) as usize];
                // Test current
                let mut t2 = e_long.cur - ecur - l + SKIP_BEGINNING;
                let s2 = s + SKIP_BEGINNING;
                let off = s2 - t2;
                if off < MAX_MATCH_OFFSET {
                    if off > 0 && t2 >= 0 {
                        let l2 = self.match_len_long(s2, t2, &src);
                        if l2 > l {
                            t = t2;
                            l = l2;
                            s = s2;
                        }
                    }
                    // Test previous entry:
                    t2 = e_long.prev - ecur - l + SKIP_BEGINNING;
                    let off = s2 - t2;
                    if off > 0 && off < MAX_MATCH_OFFSET && t2 >= 0 {
                        let l2 = self.match_len_long(s2, t2, &src);
                        if l2 > l {
                            t = t2;
                            l = l2;
                            s = s2;
                        }
                    }
                }
            }

            // Extend backwards
            while t > 0 && s > next_emit && src[(t - 1) as usize] == src[(s - 1) as usize] {
                s -= 1;
                t -= 1;
                l += 1;
            }
            if next_emit < s {
                for &v in &src[next_emit as usize..s as usize] {
                    dst.add_literal(v);
                }
            }

            dst.add_match_long(l, (s - t - BASE_MATCH_OFFSET) as u32);
            repeat = s - t;
            s += l;
            next_emit = s;
            if next_s >= s {
                s = next_s + 1;
            }

            if s >= s_limit {
                // Index after match end.
                let mut i = next_s + 1;
                while i < src.len() as i32 - 8 {
                    let cv = load_le64(&src, i as usize);
                    self.table[hash_len(cv, TABLE_BITS, HASH_SHORT_BYTES) as usize] = i + ecur;
                    let e_long = &mut self.b_table[hash_len(cv, TABLE_BITS, HASH_LONG_BYTES) as usize];
                    e_long.prev = e_long.cur;
                    e_long.cur = i + ecur;
                    i += 2;
                }
                break 'outer;
            }

            // Store every long hash in-between and every second short.
            let mut i = next_s + 1;
            while i < s - 1 {
                let cv = load_le64(&src, i as usize);
                let t = i + ecur;
                let t2 = t + 1;
                let h_long = hash_len(cv, TABLE_BITS, HASH_LONG_BYTES) as usize;
                let h_long2 = hash_len(cv >> 8, TABLE_BITS, HASH_LONG_BYTES) as usize;
                self.table[hash_len(cv, TABLE_BITS, HASH_SHORT_BYTES) as usize] = t;
                let e = &mut self.b_table[h_long];
                e.prev = e.cur;
                e.cur = t;
                let e2 = &mut self.b_table[h_long2];
                e2.prev = e2.cur;
                e2.cur = t2;
                i += 2;
            }
            cv = load_le64(&src, s as usize);
        }

        // emitRemainder:
        if (next_emit as usize) < src.len() && dst.n != 0 {
            for &v in &src[next_emit as usize..] {
                dst.add_literal(v);
            }
        }
        self.hist = src;
    }
}

// ---------------------------------------------------------------- deflate.go + zlib

/// flate.Writer at level 6 (DefaultCompression).
struct Compressor {
    w: HuffmanBitWriter,
    window: Vec<u8>,
    window_end: usize,
    tokens: Tokens,
    fast: FastEncL6,
    sync: bool,
}

impl Compressor {
    fn new(w: ChunkWriter) -> Self {
        let mut hw = HuffmanBitWriter::new(w);
        hw.log_new_table_penalty = 7;
        let mut c = Compressor {
            w: hw,
            window: vec![0; MAX_STORE_BLOCK_SIZE],
            window_end: 0,
            tokens: Tokens::new(),
            fast: FastEncL6::new(),
            sync: false,
        };
        // NewWriterDict(w, level, nil) -> fillWindow(nil): encode of nothing.
        c.fast.encode(&mut c.tokens, &[]);
        c.tokens.reset();
        c
    }

    fn write_stored_block(&mut self, end: usize) {
        self.w.write_stored_header(end, false);
        let b = self.window[..end].to_vec();
        self.w.write_bytes(&b);
    }

    fn deflate_fast(&mut self) {
        // We only compress if we have maxStoreBlockSize.
        if self.window_end < self.window.len() {
            if !self.sync {
                return;
            }
            // Handle extremely small sizes.
            if self.window_end < 128 {
                if self.window_end == 0 {
                    return;
                }
                if self.window_end <= 32 {
                    self.write_stored_block(self.window_end);
                } else {
                    let b = self.window[..self.window_end].to_vec();
                    self.w.write_block_huff(false, &b, true);
                }
                self.tokens.reset();
                self.window_end = 0;
                self.fast.reset();
                return;
            }
        }
        let win = self.window[..self.window_end].to_vec();
        self.fast.encode(&mut self.tokens, &win);
        // If we made zero matches, store the block as is.
        if self.tokens.n == 0 {
            self.write_stored_block(self.window_end);
        } else if self.tokens.n as usize > self.window_end - (self.window_end >> 4) {
            // If we removed less than 1/16th, huffman compress the block.
            self.w.write_block_huff(false, &win, self.sync);
        } else {
            self.w.write_block_dynamic(&mut self.tokens, false, Some(&win), self.sync);
        }
        self.tokens.reset();
        self.window_end = 0;
    }

    fn write(&mut self, mut b: &[u8]) {
        while !b.is_empty() {
            if self.window_end == self.window.len() || self.sync {
                self.deflate_fast();
            }
            let n = b.len().min(self.window.len() - self.window_end);
            self.window[self.window_end..self.window_end + n].copy_from_slice(&b[..n]);
            self.window_end += n;
            b = &b[n..];
        }
    }

    fn close(mut self) -> ChunkWriter {
        self.sync = true;
        self.deflate_fast();
        self.w.write_stored_header(0, true);
        self.w.flush();
        self.w.writer
    }
}

/// zlib.Writer at DefaultCompression writing into the PNG encoder's buffered IDAT writer.
pub(crate) struct ZlibWriter {
    w: Option<ChunkWriter>,
    c: Option<Compressor>,
    s1: u32,
    s2: u32,
}

impl ZlibWriter {
    pub(crate) fn new(w: ChunkWriter) -> Self {
        ZlibWriter { w: Some(w), c: None, s1: 1, s2: 0 }
    }

    fn write_header(&mut self) {
        let mut w = self.w.take().unwrap();
        // 0x78, FLEVEL 2 (default), FCHECK
        let mut h = [0x78u8, 2 << 6];
        h[1] += (31 - (u16::from_be_bytes(h) % 31)) as u8;
        w.write(&h);
        self.c = Some(Compressor::new(w));
    }

    pub(crate) fn write(&mut self, p: &[u8]) {
        if self.c.is_none() {
            self.write_header();
        }
        if p.is_empty() {
            return;
        }
        self.c.as_mut().unwrap().write(p);
        self.adler(p);
    }

    fn adler(&mut self, mut p: &[u8]) {
        const MOD: u32 = 65521;
        const NMAX: usize = 5552;
        let (mut s1, mut s2) = (self.s1, self.s2);
        while !p.is_empty() {
            let n = p.len().min(NMAX);
            for &x in &p[..n] {
                s1 += x as u32;
                s2 += s1;
            }
            s1 %= MOD;
            s2 %= MOD;
            p = &p[n..];
        }
        self.s1 = s1;
        self.s2 = s2;
    }

    pub(crate) fn close(mut self) -> ChunkWriter {
        if self.c.is_none() {
            self.write_header();
        }
        let mut w = self.c.take().unwrap().close();
        let sum = (self.s2 << 16) | self.s1;
        w.write(&sum.to_be_bytes());
        w
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_match_go() {
        // spot checks against token.go
        assert_eq!(&LENGTH_CODES[..12], &[0, 1, 2, 3, 4, 5, 6, 7, 8, 8, 9, 9]);
        assert_eq!(LENGTH_CODES[255], 28);
        assert_eq!(LENGTH_CODES[254], 27);
        assert_eq!(&OFFSET_CODES[..17], &[0, 1, 2, 3, 4, 4, 5, 5, 6, 6, 6, 6, 7, 7, 7, 7, 8]);
        assert_eq!(OFFSET_CODES[255], 15);
        assert_eq!(OFFSET_CODES[128], 14);
        assert_eq!(OFFSET_CODES[192], 15);
        assert_eq!(OFFSET_CODES[127], 13);
        assert_eq!(offset_code(256), 16);
        assert_eq!(offset_code(32767), 29);
    }
}
