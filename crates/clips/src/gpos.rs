//! GPOS pair kerning as golang.org/x/image/font/sfnt reads it (gpos.go): the lookups of the
//! `kern` feature of script `latn` (else `DFLT`), PairPos formats 1 and 2 with an X advance
//! on the first glyph only; the first lookup that covers a pair wins. ab_glyph only reads the
//! legacy `kern` table, so this is a translation of Go's parser on the raw table bytes.

const SCRIPT_LATN: u32 = 0x6c61746e;
const SCRIPT_DFLT: u32 = 0x44464c54;
const FEATURE_KERN: u32 = 0x6b65726e;

fn u16_at(b: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_be_bytes([*b.get(i)?, *b.get(i + 1)?]))
}

fn u32_at(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_be_bytes([*b.get(i)?, *b.get(i + 1)?, *b.get(i + 2)?, *b.get(i + 3)?]))
}

/// sort.Search(n, f)
fn search(n: usize, f: impl Fn(usize) -> bool) -> usize {
    let (mut i, mut j) = (0, n);
    while i < j {
        let h = (i + j) / 2;
        if !f(h) {
            i = h + 1;
        } else {
            j = h;
        }
    }
    i
}

enum Coverage<'a> {
    List { num: usize, list: &'a [u8] },
    Range { num: usize, ranges: &'a [u8] },
}

impl Coverage<'_> {
    fn parse(t: &[u8], off: usize) -> Option<Coverage<'_>> {
        match u16_at(t, off)? {
            1 => {
                let num = u16_at(t, off + 2)? as usize;
                Some(Coverage::List { num, list: t.get(off + 4..off + 4 + num * 2)? })
            }
            2 => {
                let num = u16_at(t, off + 2)? as usize;
                Some(Coverage::Range { num, ranges: t.get(off + 4..off + 4 + num * 6)? })
            }
            _ => None,
        }
    }

    fn index(&self, gi: u16) -> Option<usize> {
        match *self {
            Coverage::List { num, list } => {
                let g = |i: usize| u16_at(list, i * 2).unwrap_or(0);
                let idx = search(num, |i| gi <= g(i));
                (idx < num && g(idx) == gi).then_some(idx)
            }
            Coverage::Range { num, ranges } => {
                if num == 0 {
                    return None;
                }
                let r = |i: usize, k: usize| u16_at(ranges, i * 6 + k).unwrap_or(0);
                let mut idx = search(num, |i| gi <= r(i, 0));
                if idx < num && gi == r(idx, 0) {
                    return Some(r(idx, 4) as usize);
                }
                if idx > 0 {
                    idx -= 1;
                    let (start, end) = (r(idx, 0), r(idx, 2));
                    if gi >= start && gi <= end {
                        return Some(r(idx, 4).wrapping_add(gi).wrapping_sub(start) as usize);
                    }
                }
                None
            }
        }
    }
}

enum ClassDef<'a> {
    Format1 { start: u16, num: u16, ids: &'a [u8] },
    Format2 { num: usize, ranges: &'a [u8] },
}

impl ClassDef<'_> {
    fn parse(t: &[u8], off: usize) -> Option<ClassDef<'_>> {
        match u16_at(t, off)? {
            1 => {
                let start = u16_at(t, off + 2)?;
                let num = u16_at(t, off + 4)?;
                Some(ClassDef::Format1 { start, num, ids: t.get(off + 6..off + 6 + num as usize * 2)? })
            }
            2 => {
                let num = u16_at(t, off + 2)? as usize;
                Some(ClassDef::Format2 { num, ranges: t.get(off + 4..off + 4 + num * 6)? })
            }
            _ => None,
        }
    }

    fn class(&self, gi: u16) -> usize {
        match *self {
            ClassDef::Format1 { start, num, ids } => {
                if gi < start || gi >= start.wrapping_add(num) {
                    return 0;
                }
                u16_at(ids, (gi - start) as usize * 2).unwrap_or(0) as usize
            }
            ClassDef::Format2 { num, ranges } => {
                if num == 0 {
                    return 0;
                }
                let r = |i: usize, k: usize| u16_at(ranges, i * 6 + k).unwrap_or(0);
                let mut idx = search(num, |i| gi <= r(i, 0));
                if idx < num && gi == r(idx, 0) {
                    return r(idx, 4) as usize;
                }
                if idx > 0 {
                    idx -= 1;
                    if gi >= r(idx, 0) && gi <= r(idx, 2) {
                        return r(idx, 4) as usize;
                    }
                }
                0
            }
        }
    }
}

enum KernFunc<'a> {
    Glyph { cov: Coverage<'a>, num: usize, sub: &'a [u8] },
    Class { cov: Coverage<'a>, num1: usize, num2: usize, cdef1: ClassDef<'a>, cdef2: ClassDef<'a>, matrix: &'a [u8] },
}

/// Result of a kern function: Go's (value, nil), ErrNotFound and other errors.
enum Kern {
    Value(i16),
    NotFound,
    Invalid,
}

impl KernFunc<'_> {
    fn kern(&self, a: u16, b: u16) -> Kern {
        match self {
            KernFunc::Glyph { cov, num, sub } => {
                let Some(idx) = cov.index(a) else { return Kern::NotFound };
                if idx >= *num {
                    return Kern::NotFound;
                }
                let Some(offset) = u16_at(sub, 10 + idx * 2).map(|o| o as usize) else { return Kern::Invalid };
                if offset + 1 >= sub.len() {
                    return Kern::Invalid;
                }
                let count = u16_at(sub, offset).unwrap_or(0) as usize;
                for i in 0..count {
                    if offset + 2 + i * 4 + 4 > sub.len() {
                        return Kern::Invalid;
                    }
                    let second = u16_at(sub, offset + 2 + i * 4).unwrap_or(0);
                    if second == b {
                        return Kern::Value(u16_at(sub, offset + 2 + i * 4 + 2).unwrap_or(0) as i16);
                    }
                    if second > b {
                        return Kern::NotFound;
                    }
                }
                Kern::NotFound
            }
            KernFunc::Class { cov, num1, num2, cdef1, cdef2, matrix } => {
                if cov.index(a).is_none() {
                    return Kern::NotFound;
                }
                let (ia, ib) = (cdef1.class(a), cdef2.class(b));
                if ia >= *num1 || ib >= *num2 {
                    return Kern::Invalid;
                }
                match u16_at(matrix, (ib + ia * num2) * 2) {
                    Some(v) => Kern::Value(v as i16),
                    None => Kern::Invalid,
                }
            }
        }
    }
}

/// Kerning of a font from its GPOS table.
pub(crate) struct Gpos<'a> {
    funcs: Vec<KernFunc<'a>>,
}

impl<'a> Gpos<'a> {
    /// Parses the kern lookups; None if the table is missing or unsupported (Go then falls
    /// back to the kern table / fails to parse the font).
    pub(crate) fn parse(t: &'a [u8]) -> Option<Gpos<'a>> {
        if t.len() < 10 {
            return None;
        }
        if u16_at(t, 0)? != 1 || u16_at(t, 2)? > 1 {
            return None;
        }
        let script_list = u16_at(t, 4)? as usize;
        let feature_list = u16_at(t, 6)? as usize;
        let lookup_list = u16_at(t, 8)? as usize;

        let mut feature_idxs = script_features(t, script_list, SCRIPT_LATN)?;
        if feature_idxs.is_empty() {
            feature_idxs = script_features(t, script_list, SCRIPT_DFLT)?;
            if feature_idxs.is_empty() {
                return Some(Gpos { funcs: Vec::new() });
            }
        }
        let lookup_idx = features_lookup(t, feature_list, &feature_idxs, FEATURE_KERN)?;
        let num_lookups = u16_at(t, lookup_list)? as usize;

        let mut funcs = Vec::new();
        'lookups: for n in lookup_idx {
            if n > num_lookups {
                return None;
            }
            let table = lookup_list + u16_at(t, lookup_list + 2 + n * 2)? as usize;
            let lookup_type = u16_at(t, table)?;
            let flags = u16_at(t, table + 2)?;
            let num_sub = u16_at(t, table + 4)? as usize;
            let mut subs: Vec<usize> = (0..num_sub)
                .map(|i| u16_at(t, table + 6 + i * 2).map(|o| table + o as usize))
                .collect::<Option<_>>()?;
            match lookup_type {
                2 => {}
                9 => {
                    for s in subs.iter_mut() {
                        if u16_at(t, *s)? != 1 {
                            return None;
                        }
                        if u16_at(t, *s + 2)? != 2 {
                            continue 'lookups;
                        }
                        *s += u32_at(t, *s + 4)? as usize;
                    }
                }
                _ => continue,
            }
            if flags & 0x0010 > 0 {
                continue;
            }
            for off in subs {
                let format = u16_at(t, off)?;
                let cov = Coverage::parse(t, off + u16_at(t, off + 2)? as usize)?;
                let sub = t.get(off..)?;
                match format {
                    1 => {
                        if u16_at(sub, 4)? != 0x04 || u16_at(sub, 6)? != 0x00 {
                            continue;
                        }
                        let num = u16_at(sub, 8)? as usize;
                        funcs.push(KernFunc::Glyph { cov, num, sub });
                    }
                    2 => {
                        if u16_at(sub, 4)? != 0x04 || u16_at(sub, 6)? != 0x00 {
                            continue;
                        }
                        let num1 = u16_at(sub, 12)? as usize;
                        let num2 = u16_at(sub, 14)? as usize;
                        let cdef1 = ClassDef::parse(t, off + u16_at(sub, 8)? as usize)?;
                        let cdef2 = ClassDef::parse(t, off + u16_at(sub, 10)? as usize)?;
                        let matrix = sub.get(16..16 + num1 * num2 * 2)?;
                        funcs.push(KernFunc::Class { cov, num1, num2, cdef1, cdef2, matrix });
                    }
                    _ => {}
                }
            }
        }
        Some(Gpos { funcs })
    }

    /// Kerning of the glyph pair in font units; None = not found (Go: ErrNotFound or error,
    /// both give 0 in Face.Kern).
    pub(crate) fn kern(&self, a: u16, b: u16) -> Option<i16> {
        for f in &self.funcs {
            match f.kern(a, b) {
                Kern::NotFound => continue,
                Kern::Invalid => return None,
                Kern::Value(v) => return Some(v),
            }
        }
        None
    }
}

fn script_features(t: &[u8], off: usize, script: u32) -> Option<Vec<usize>> {
    let n = u16_at(t, off)? as usize;
    let mut script_off = 0usize;
    for i in 0..n {
        if u32_at(t, off + 2 + i * 6)? == script {
            script_off = u16_at(t, off + 2 + i * 6 + 4)? as usize;
            break;
        }
    }
    if script_off == 0 {
        return Some(Vec::new());
    }
    let def_lang = u16_at(t, off + script_off)? as usize;
    if def_lang == 0 {
        return Some(Vec::new());
    }
    let ls = off + script_off + def_lang;
    let nf = u16_at(t, ls + 4)? as usize;
    (0..nf).map(|i| u16_at(t, ls + 6 + i * 2).map(|v| v as usize)).collect()
}

fn features_lookup(t: &[u8], off: usize, feature_idxs: &[usize], feature: u32) -> Option<Vec<usize>> {
    let n = u16_at(t, off)? as usize;
    let mut out = Vec::new();
    for &fidx in feature_idxs {
        if fidx > n {
            return None;
        }
        if u32_at(t, off + 2 + fidx * 6)? != feature {
            continue;
        }
        let foff = off + u16_at(t, off + 2 + fidx * 6 + 4)? as usize;
        let nl = u16_at(t, foff + 2)? as usize;
        for i in 0..nl {
            out.push(u16_at(t, foff + 4 + i * 2)? as usize);
        }
    }
    Some(out)
}
