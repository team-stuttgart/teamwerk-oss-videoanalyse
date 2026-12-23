//! Back-number reading in child processes. On CPUs where ONNX Runtime takes the KleidiAI
//! convolution path (SME, Apple M4 and later) inference within one process is serialised
//! (see `hb_infer::kleidiai_active`): ten reader threads then read on one core. Each
//! child process has its own KleidiAI state, so several of them read in parallel.
//!
//! The parent (`hb players`) starts `hb players-reader` once per worker and sends it one
//! crop at a time over stdin; the child answers each with the reading on its protocol
//! output. Results are applied in job order by the caller, so they do not depend on the
//! number of processes (bit-identical to the thread path).
//!
//! Protocol (little endian). Request: u8 has_squad, u32 n, n × i64 squad numbers, u32 w,
//! u32 h, w·h grey bytes. Response: [`Got`] as i64/f64/u8 fields, then u8 has_learned and,
//! if set, the templates (10 × i64 counts, u32 rows, u32 cols, rows·cols f64 sums).

use std::collections::BTreeSet;
use std::io::{BufReader, BufWriter, Read, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::{Context, Result, anyhow, bail};
use hb_cv::MatU8;
use hb_jersey::Templates;

use crate::{Config, Got, Readers, read_crop};

/// The hb command a reader process runs.
pub const READER_CMD: &str = "players-reader";

/// One crop to read: the squad its reader may choose from and the grey pixels.
pub(crate) struct Task<'a> {
    pub squad: Option<&'a BTreeSet<i64>>,
    pub w: usize,
    pub h: usize,
    pub pix: &'a [u8],
}

/// reader_exe: the hb binary to start reader processes from; None when this process is
/// not hb (tests), then the caller reads in threads.
pub(crate) fn reader_exe() -> Option<std::path::PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let name = exe.file_name()?.to_string_lossy().into_owned();
    (name == "hb" || name.starts_with("hb-") || name == "hb.exe").then_some(exe)
}

/// read_all reads every task in `workers` reader processes; `progress(done)` is called
/// after each crop. The result has one entry per task, in task order.
pub(crate) fn read_all(
    exe: &std::path::Path,
    cfg: &Config,
    tasks: &[Task],
    workers: usize,
    progress: &(dyn Fn(usize) + Sync),
) -> Result<Vec<Got>> {
    let mut children = Vec::new();
    for _ in 0..workers {
        children.push(Proc::start(exe, cfg)?);
    }
    let next = AtomicUsize::new(0);
    let done = AtomicUsize::new(0);
    let results: Vec<Result<Vec<(usize, Got)>>> = std::thread::scope(|sc| {
        let hs: Vec<_> = children
            .iter_mut()
            .map(|c| {
                let (next, done) = (&next, &done);
                sc.spawn(move || -> Result<Vec<(usize, Got)>> {
                    let mut got = Vec::new();
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        if i >= tasks.len() {
                            return Ok(got);
                        }
                        got.push((i, c.read(&tasks[i])?));
                        progress(done.fetch_add(1, Ordering::Relaxed) + 1);
                    }
                })
            })
            .collect();
        hs.into_iter()
            .map(|h| h.join().unwrap_or_else(|_| Err(anyhow!("Leser-Thread abgestürzt"))))
            .collect()
    });
    let mut out: Vec<Option<Got>> = (0..tasks.len()).map(|_| None).collect();
    for r in results {
        for (i, g) in r? {
            out[i] = Some(g);
        }
    }
    for c in children {
        c.finish()?;
    }
    out.into_iter()
        .enumerate()
        .map(|(i, g)| g.ok_or_else(|| anyhow!("Ausschnitt {i} nicht gelesen")))
        .collect()
}

struct Proc {
    child: Child,
    stdin: BufWriter<ChildStdin>,
    stdout: BufReader<ChildStdout>,
}

impl Proc {
    fn start(exe: &std::path::Path, cfg: &Config) -> Result<Proc> {
        let mut child = Command::new(exe)
            .args([
                READER_CMD,
                "--backend",
                &cfg.backend,
                "--jersey-model",
                &cfg.jersey_model,
                "--pp-model",
                &cfg.pp_model,
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .with_context(|| format!("Leser-Prozess {} nicht startbar", exe.display()))?;
        let stdin = BufWriter::new(child.stdin.take().expect("piped stdin"));
        let stdout = BufReader::new(child.stdout.take().expect("piped stdout"));
        Ok(Proc { child, stdin, stdout })
    }

    fn read(&mut self, t: &Task) -> Result<Got> {
        write_task(&mut self.stdin, t)?;
        self.stdin.flush().context("Leser-Prozess beendet")?;
        read_got(&mut self.stdout).context("Leser-Prozess antwortet nicht")
    }

    fn finish(mut self) -> Result<()> {
        drop(self.stdin); // EOF: the child ends its loop
        let st = self.child.wait()?;
        if !st.success() {
            bail!("Leser-Prozess endete mit {st}");
        }
        Ok(())
    }
}

/// worker: the loop of `hb players-reader`. Reads tasks from stdin until EOF and answers
/// each on the protocol output (the original stdout; prints of the readers go to stderr).
pub fn worker(cfg: &Config) -> Result<()> {
    let proto = protocol_output()?;
    let mut out = BufWriter::new(proto);
    // one thread per reader: the process is one of several side by side
    let mut r = Readers {
        rd: hb_jersey::Reader::with_threads(&cfg.jersey_model, &cfg.backend, 1)?,
        pp: hb_jersey::PPReader::with_threads(&cfg.pp_model, &cfg.backend, 1)?,
    };
    let mut inp = BufReader::new(std::io::stdin().lock());
    loop {
        let Some((squad, w, h, pix)) = read_task(&mut inp)? else {
            return Ok(());
        };
        let m = MatU8::from_slice(h, w, 1, &pix);
        let g = read_crop(&mut r, &m, squad.as_ref());
        write_got(&mut out, &g)?;
        out.flush()?;
    }
}

/// protocol_output: the process's stdout for the protocol, with fd 1 then pointing to
/// stderr, so `println!` of the readers cannot corrupt the answers.
#[cfg(unix)]
fn protocol_output() -> Result<std::fs::File> {
    use std::os::fd::FromRawFd;
    std::io::stdout().flush()?;
    // SAFETY: plain fd duplication; the new fd is owned by the returned File.
    unsafe {
        let fd = libc::dup(1);
        if fd < 0 || libc::dup2(2, 1) < 0 {
            bail!("stdout umlenken: {}", std::io::Error::last_os_error());
        }
        Ok(std::fs::File::from_raw_fd(fd))
    }
}

#[cfg(not(unix))]
fn protocol_output() -> Result<std::fs::File> {
    bail!("Leser-Prozesse gibt es nur unter macOS/Linux")
}

fn write_task(w: &mut impl Write, t: &Task) -> Result<()> {
    match t.squad {
        Some(sq) => {
            w.write_all(&[1])?;
            w.write_all(&(sq.len() as u32).to_le_bytes())?;
            for &n in sq {
                w.write_all(&n.to_le_bytes())?;
            }
        }
        None => w.write_all(&[0, 0, 0, 0, 0])?,
    }
    w.write_all(&(t.w as u32).to_le_bytes())?;
    w.write_all(&(t.h as u32).to_le_bytes())?;
    w.write_all(&t.pix[..t.w * t.h])?;
    Ok(())
}

type RawTask = (Option<BTreeSet<i64>>, usize, usize, Vec<u8>);

fn read_task(r: &mut impl Read) -> Result<Option<RawTask>> {
    let mut has = [0u8; 1];
    match r.read_exact(&mut has) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e.into()),
    }
    let n = u32_(r)? as usize;
    let mut sq = BTreeSet::new();
    for _ in 0..n {
        sq.insert(i64_(r)?);
    }
    let (w, h) = (u32_(r)? as usize, u32_(r)? as usize);
    let mut pix = vec![0u8; w * h];
    r.read_exact(&mut pix)?;
    Ok(Some(((has[0] == 1).then_some(sq), w, h, pix)))
}

fn write_got(w: &mut impl Write, g: &Got) -> Result<()> {
    for (n, p, ok) in [(g.num, g.pr, g.ok), g.cr, g.pp] {
        w.write_all(&n.to_le_bytes())?;
        w.write_all(&p.to_le_bytes())?;
        w.write_all(&[ok as u8])?;
    }
    match &g.learned {
        None => w.write_all(&[0])?,
        Some(t) => {
            w.write_all(&[1])?;
            for &n in &t.n {
                w.write_all(&n.to_le_bytes())?;
            }
            let cols = t.sum.first().map_or(0, |r| r.len());
            w.write_all(&(t.sum.len() as u32).to_le_bytes())?;
            w.write_all(&(cols as u32).to_le_bytes())?;
            for row in &t.sum {
                for &v in row {
                    w.write_all(&v.to_le_bytes())?;
                }
            }
        }
    }
    Ok(())
}

fn read_got(r: &mut impl Read) -> Result<Got> {
    let mut triple = || -> Result<(i64, f64, bool)> { Ok((i64_(r)?, f64_(r)?, u8_(r)? == 1)) };
    let (num, pr, ok) = triple()?;
    let cr = triple()?;
    let pp = triple()?;
    let learned = if u8_(r)? == 1 {
        let mut n = [0i64; 10];
        for v in &mut n {
            *v = i64_(r)?;
        }
        let (rows, cols) = (u32_(r)? as usize, u32_(r)? as usize);
        let mut sum = vec![vec![0f64; cols]; rows];
        for row in &mut sum {
            for v in row.iter_mut() {
                *v = f64_(r)?;
            }
        }
        Some(Templates { sum, n })
    } else {
        None
    };
    Ok(Got {
        num,
        pr,
        ok,
        learned,
        cr,
        pp,
    })
}

fn u8_(r: &mut impl Read) -> Result<u8> {
    let mut b = [0u8; 1];
    r.read_exact(&mut b)?;
    Ok(b[0])
}

fn u32_(r: &mut impl Read) -> Result<u32> {
    let mut b = [0u8; 4];
    r.read_exact(&mut b)?;
    Ok(u32::from_le_bytes(b))
}

fn i64_(r: &mut impl Read) -> Result<i64> {
    let mut b = [0u8; 8];
    r.read_exact(&mut b)?;
    Ok(i64::from_le_bytes(b))
}

fn f64_(r: &mut impl Read) -> Result<f64> {
    let mut b = [0u8; 8];
    r.read_exact(&mut b)?;
    Ok(f64::from_le_bytes(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_and_got_round_trip() {
        let sq: BTreeSet<i64> = [3, 7, 11].into_iter().collect();
        let pix: Vec<u8> = (0..12).collect();
        let mut buf = Vec::new();
        write_task(
            &mut buf,
            &Task {
                squad: Some(&sq),
                w: 4,
                h: 3,
                pix: &pix,
            },
        )
        .unwrap();
        write_task(
            &mut buf,
            &Task {
                squad: None,
                w: 2,
                h: 1,
                pix: &pix,
            },
        )
        .unwrap();
        let mut r = &buf[..];
        let (s, w, h, p) = read_task(&mut r).unwrap().unwrap();
        assert_eq!((s, w, h, p), (Some(sq), 4, 3, pix.clone()));
        let (s, w, h, p) = read_task(&mut r).unwrap().unwrap();
        assert_eq!((s, w, h, p), (None, 2, 1, vec![0, 1]));
        assert!(read_task(&mut r).unwrap().is_none());

        let mut t = Templates::default();
        t.n[4] = 2;
        t.sum[4][5] = 0.25;
        let g = Got {
            num: 14,
            pr: 0.9,
            ok: true,
            learned: Some(t.clone()),
            cr: (14, 0.8, true),
            pp: (0, 0.0, false),
        };
        let mut buf = Vec::new();
        write_got(&mut buf, &g).unwrap();
        write_got(
            &mut buf,
            &Got {
                learned: None,
                ..g.clone()
            },
        )
        .unwrap();
        let mut r = &buf[..];
        let a = read_got(&mut r).unwrap();
        assert_eq!(
            (a.num, a.pr, a.ok, a.cr, a.pp),
            (14, 0.9, true, (14, 0.8, true), (0, 0.0, false))
        );
        assert_eq!(a.learned, Some(t));
        assert!(read_got(&mut r).unwrap().learned.is_none());
    }
}
