//! `encoding/csv` with Go's default settings: comma separator, `\n` line endings on write,
//! empty lines skipped on read, `\r\n` accepted, quoted fields may span lines.

use std::fmt;
use std::io::{self, BufRead, Write};

/// A parse error like Go's `csv.ParseError`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub start_line: usize,
    pub line: usize,
    pub column: usize,
    pub msg: &'static str,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.msg == ERR_FIELD_COUNT {
            return write!(f, "record on line {}: {}", self.line, self.msg);
        }
        if self.start_line != self.line {
            return write!(
                f,
                "record on line {}; parse error on line {}, column {}: {}",
                self.start_line, self.line, self.column, self.msg
            );
        }
        write!(f, "parse error on line {}, column {}: {}", self.line, self.column, self.msg)
    }
}

impl std::error::Error for ParseError {}

pub const ERR_BARE_QUOTE: &str = "bare \" in non-quoted-field";
pub const ERR_QUOTE: &str = "extraneous or missing \" in quoted-field";
pub const ERR_FIELD_COUNT: &str = "wrong number of fields";

/// Reader with Go's defaults. `fields_per_record`: 0 = set by the first record,
/// negative = no check, positive = exact count.
pub struct Reader<R> {
    r: R,
    pub fields_per_record: i64,
    num_line: usize,
}

impl<R: BufRead> Reader<R> {
    pub fn new(r: R) -> Self {
        Reader { r, fields_per_record: 0, num_line: 0 }
    }

    /// Reads one line including its terminator ("\r\n" normalized to "\n").
    fn read_line(&mut self) -> io::Result<Option<String>> {
        let mut buf = Vec::new();
        let n = self.r.read_until(b'\n', &mut buf)?;
        if n == 0 {
            return Ok(None);
        }
        self.num_line += 1;
        // normalize \r\n to \n
        let l = buf.len();
        if l >= 2 && buf[l - 2] == b'\r' && buf[l - 1] == b'\n' {
            buf.truncate(l - 2);
            buf.push(b'\n');
        }
        Ok(Some(String::from_utf8_lossy(&buf).into_owned()))
    }

    /// Reads one record; Ok(None) at end of input.
    pub fn read(&mut self) -> anyhow::Result<Option<Vec<String>>> {
        // skip empty lines
        let mut line;
        loop {
            match self.read_line()? {
                None => return Ok(None),
                Some(l) => {
                    if l == "\n" {
                        continue;
                    }
                    line = l;
                    break;
                }
            }
        }
        let rec_line = self.num_line;
        let mut fields = Vec::new();
        let mut col = 1usize;
        let mut cur_line = self.num_line;
        let strip_nl = |s: &str| -> usize { if s.ends_with('\n') { s.len() - 1 } else { s.len() } };
        'field: loop {
            if !line.starts_with('"') {
                let (field, rest) = match line.find(',') {
                    Some(i) => (line[..i].to_string(), Some(line[i + 1..].to_string())),
                    None => (line[..strip_nl(&line)].to_string(), None),
                };
                if let Some(j) = field.find('"') {
                    return Err(ParseError {
                        start_line: rec_line,
                        line: self.num_line,
                        column: col + j,
                        msg: ERR_BARE_QUOTE,
                    }
                    .into());
                }
                col += field.len() + 1;
                fields.push(field);
                match rest {
                    Some(r) => {
                        line = r;
                        continue 'field;
                    }
                    None => break 'field,
                }
            } else {
                let mut field = String::new();
                line = line[1..].to_string();
                col += 1;
                loop {
                    if let Some(i) = line.find('"') {
                        field.push_str(&line[..i]);
                        line = line[i + 1..].to_string();
                        col += i + 1;
                        if line.starts_with('"') {
                            field.push('"');
                            line = line[1..].to_string();
                            col += 1;
                        } else if line.starts_with(',') {
                            line = line[1..].to_string();
                            col += 1;
                            fields.push(field);
                            continue 'field;
                        } else if line.is_empty() || line == "\n" {
                            fields.push(field);
                            break 'field;
                        } else {
                            return Err(ParseError {
                                start_line: rec_line,
                                line: cur_line,
                                column: col - 1,
                                msg: ERR_QUOTE,
                            }
                            .into());
                        }
                    } else if !line.is_empty() {
                        field.push_str(&line);
                        match self.read_line()? {
                            Some(l) => {
                                line = l;
                                cur_line += 1;
                                col = 1;
                            }
                            None => {
                                return Err(ParseError {
                                    start_line: rec_line,
                                    line: cur_line,
                                    column: col,
                                    msg: ERR_QUOTE,
                                }
                                .into());
                            }
                        }
                    } else {
                        return Err(ParseError {
                            start_line: rec_line,
                            line: cur_line,
                            column: col,
                            msg: ERR_QUOTE,
                        }
                        .into());
                    }
                }
            }
        }
        if self.fields_per_record > 0 {
            if fields.len() as i64 != self.fields_per_record {
                return Err(ParseError {
                    start_line: rec_line,
                    line: rec_line,
                    column: 1,
                    msg: ERR_FIELD_COUNT,
                }
                .into());
            }
        } else if self.fields_per_record == 0 {
            self.fields_per_record = fields.len() as i64;
        }
        Ok(Some(fields))
    }

    /// Reads all remaining records.
    pub fn read_all(&mut self) -> anyhow::Result<Vec<Vec<String>>> {
        let mut out = Vec::new();
        while let Some(r) = self.read()? {
            out.push(r);
        }
        Ok(out)
    }
}

fn field_needs_quotes(f: &str) -> bool {
    if f.is_empty() {
        return false;
    }
    if f == "\\." {
        return true;
    }
    if f.contains(',') || f.contains('"') || f.contains('\r') || f.contains('\n') {
        return true;
    }
    let c = f.chars().next().unwrap();
    c.is_whitespace()
}

/// Writer with Go's defaults (comma, "\n").
pub struct Writer<W: Write> {
    w: W,
}

impl<W: Write> Writer<W> {
    pub fn new(w: W) -> Self {
        Writer { w }
    }

    pub fn write<S: AsRef<str>>(&mut self, record: &[S]) -> io::Result<()> {
        for (n, f) in record.iter().enumerate() {
            let f = f.as_ref();
            if n > 0 {
                self.w.write_all(b",")?;
            }
            if !field_needs_quotes(f) {
                self.w.write_all(f.as_bytes())?;
                continue;
            }
            self.w.write_all(b"\"")?;
            let mut s = f;
            while !s.is_empty() {
                let i = s.find(['"', '\r', '\n']).unwrap_or(s.len());
                self.w.write_all(s[..i].as_bytes())?;
                s = &s[i..];
                if let Some(c) = s.chars().next() {
                    match c {
                        '"' => self.w.write_all(b"\"\"")?,
                        '\r' => self.w.write_all(b"\r")?,
                        '\n' => self.w.write_all(b"\n")?,
                        _ => unreachable!(),
                    }
                    s = &s[1..];
                }
            }
            self.w.write_all(b"\"")?;
        }
        self.w.write_all(b"\n")
    }

    pub fn write_all<S: AsRef<str>>(&mut self, records: &[Vec<S>]) -> io::Result<()> {
        for r in records {
            self.write(r)?;
        }
        self.w.flush()
    }

    pub fn flush(&mut self) -> io::Result<()> {
        self.w.flush()
    }

    pub fn into_inner(self) -> W {
        self.w
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let mut w = Writer::new(Vec::new());
        w.write(&["a", "b,c", "d\"e", " f", ""]).unwrap();
        w.write(&["1", "line\nbreak", "3", "4", "5"]).unwrap();
        let out = w.into_inner();
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            "a,\"b,c\",\"d\"\"e\",\" f\",\n1,\"line\nbreak\",3,4,5\n"
        );
        let mut r = Reader::new(&out[..]);
        let recs = r.read_all().unwrap();
        assert_eq!(recs[0], vec!["a", "b,c", "d\"e", " f", ""]);
        assert_eq!(recs[1][1], "line\nbreak");
    }

    #[test]
    fn field_count() {
        let mut r = Reader::new(&b"a,b\n\nc\n"[..]);
        r.read().unwrap();
        let e = r.read().unwrap_err();
        assert_eq!(e.to_string(), "record on line 3: wrong number of fields");
    }
}
