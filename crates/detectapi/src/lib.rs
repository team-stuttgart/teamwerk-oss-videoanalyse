//! Finds things in video frames with a detect model of an ai-connector (kind "detect", e.g.
//! SAM 3.1 through mlx-vlm) instead of the hb-sam3 helper: the frames go as JPEG uploads to
//! the ai-connector's own API (`ai-connector serve`) and are sent in batches as jobs. Only an
//! address on this computer: the videos show minors. Port of internal/detectapi.
//!
//! Deviations from Go (deliberate, no effect on what the server receives):
//! - HTTP via `ureq` 2: other User-Agent/Accept headers than Go's net/http, and transport
//!   error texts read differently (`ai-connector: Post "URL": <cause>`).
//! - JPEG frames are encoded by hb_cv (the `image` crate) instead of OpenCV's libjpeg:
//!   same quality 92, other bytes.
//! - The address is checked by a small parser mirroring Go's url.Parse for the cases that
//!   matter (scheme, host, port), not by the WHATWG `url` crate (which would normalise e.g.
//!   `http://127.1`).

use std::io::Read;
use std::net::IpAddr;
use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Result, anyhow};
use base64::Engine;
use serde::{Deserialize, Serialize};

use hb_sam3::{Det, Query};
use hb_usererr::user_err;

/// DefaultModel is the ai-connector's SAM 3.1 (its docs/examples/models.d/sam3.1.json).
pub const DEFAULT_MODEL: &str = "sam3.1";

/// Batch: frames per job by default (one job loads nothing twice; a small batch keeps the
/// progress steady). The ai-connector keeps SAM 3.1 loaded between jobs; on an M Mac a
/// frame took 2–6.5 s whatever the batch (2026-11-03).
pub const BATCH: i64 = 16;

/// Local is the address that means the ai-connector running on this computer
/// (`ai-connector vboard` or `ai-connector local`), found through its discovery file.
pub const LOCAL: &str = "local";

/// Client talks to one ai-connector.
pub struct Client {
    /// e.g. http://127.0.0.1:8499
    pub base: String,
    pub model: String,
    /// frames per job; 0: BATCH
    pub batch: i64,
    /// Inline sends the frames inside the job as data: URLs: an application's token may not
    /// upload (ai-connector 0.9: the hub places them on the worker).
    pub inline: bool,
    /// Bearer token sent with every request ("" = none).
    token: String,
    agent: ureq::Agent,
}

/// discovery is <config>/local-ai.json, written by the running ai-connector (its
/// docs/api.md, "Local apps").
#[derive(Deserialize, Default)]
struct Discovery {
    #[serde(default)]
    url: String,
    #[serde(default)]
    token: String,
}

fn home_dir() -> Option<PathBuf> {
    let k = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var(k).ok().filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// localAI reads the discovery file: $MLXLAB_HOME, else ~/.config/mlxlab.
fn local_ai() -> Result<Discovery> {
    let dir = match std::env::var("MLXLAB_HOME").ok().filter(|v| !v.is_empty()) {
        Some(d) => d,
        None => {
            let home = home_dir().ok_or_else(|| anyhow!("$HOME is not defined"))?;
            hb_gocompat::join_path(&hb_gocompat::join_path(&home.to_string_lossy(), ".config"), "mlxlab")
        }
    };
    let path = hb_gocompat::join_path(&dir, "local-ai.json");
    let Ok(b) = std::fs::read(&path) else {
        return Err(user_err!(
            "kein ai-connector auf diesem Rechner ({path} fehlt): `ai-connector local` oder `ai-connector vboard` starten"
        ));
    };
    match serde_json::from_slice::<Discovery>(&b) {
        Ok(d) if !d.url.is_empty() => Ok(d),
        _ => Err(user_err!("{path}: nicht lesbar")),
    }
}

/// The parts of a URL that New checks (Go: url.Parse, u.Scheme, u.Host, u.Hostname()).
struct Url {
    scheme: String,
    host: String,
    hostname: String,
    path: String,
}

/// Parses an absolute URL like Go's url.Parse for what New needs; None where Go fails.
fn parse_url(s: &str) -> Option<Url> {
    // scheme: a letter, then letters, digits, + - . (Go getScheme); none: no scheme
    let (scheme, rest) = match s.find(':') {
        Some(i)
            if i > 0
                && s.as_bytes()[0].is_ascii_alphabetic()
                && s[..i].bytes().all(|c| c.is_ascii_alphanumeric() || c == b'+' || c == b'-' || c == b'.') =>
        {
            (s[..i].to_ascii_lowercase(), &s[i + 1..])
        }
        _ => {
            // Go: no scheme; a colon in the first path segment is an error
            let seg = s.split('/').next().unwrap_or("");
            if seg.contains(':') {
                return None;
            }
            (String::new(), s)
        }
    };
    let rest = rest.split('#').next().unwrap_or("");
    let rest = rest.split('?').next().unwrap_or("");
    let Some(after) = rest.strip_prefix("//") else {
        return Some(Url { scheme, host: String::new(), hostname: String::new(), path: rest.to_string() });
    };
    let (authority, path) = match after.find('/') {
        Some(i) => (&after[..i], &after[i..]),
        None => (after, ""),
    };
    let host = match authority.rfind('@') {
        Some(i) => &authority[i + 1..],
        None => authority,
    };
    let (hostname, port) = if let Some(h) = host.strip_prefix('[') {
        let end = h.find(']')?;
        let tail = &h[end + 1..];
        if !tail.is_empty() && !tail.starts_with(':') {
            return None;
        }
        (&h[..end], tail.strip_prefix(':').unwrap_or(""))
    } else {
        match host.rfind(':') {
            Some(i) => (&host[..i], &host[i + 1..]),
            None => (host, ""),
        }
    };
    if !port.bytes().all(|c| c.is_ascii_digit()) {
        return None; // Go: invalid port
    }
    if !host.starts_with('[') && hostname.contains(':') {
        return None;
    }
    Some(Url { scheme, host: host.to_string(), hostname: hostname.to_string(), path: path.to_string() })
}

/// Go net.ParseIP(host).IsLoopback(), or "localhost".
fn loopback(host: &str) -> bool {
    if host == "localhost" {
        return true;
    }
    match host.parse::<IpAddr>() {
        Ok(IpAddr::V4(a)) => a.is_loopback(),
        Ok(IpAddr::V6(a)) => a.is_loopback() || a.to_ipv4_mapped().is_some_and(|v4| v4.is_loopback()),
        Err(_) => false,
    }
}

/// The host as ureq will connect to it (WHATWG parser of the `url` crate, the one ureq uses)
/// is on this computer. Guards against parser differentials between the Go-style check in
/// `new` and the HTTP client: frames must never leave the machine.
fn ureq_host_is_loopback(full: &str) -> bool {
    let Ok(u) = url::Url::parse(full) else { return false };
    match u.host() {
        Some(url::Host::Domain(d)) => d.eq_ignore_ascii_case("localhost"),
        Some(url::Host::Ipv4(a)) => a.is_loopback(),
        Some(url::Host::Ipv6(a)) => a.is_loopback() || a.to_ipv4_mapped().is_some_and(|v4| v4.is_loopback()),
        None => false,
    }
}

/// Characters that make URL parsers disagree (or carry user info); rejected outright.
fn suspicious(base: &str) -> bool {
    base.chars().any(|c| c == '\\' || c == '@' || c.is_whitespace() || c.is_control())
}

impl Client {
    /// New checks that base is an address on this computer; LOCAL takes address and token
    /// from the running ai-connector's discovery file.
    pub fn new(base: &str, model: &str) -> Result<Client> {
        let mut base = base.to_string();
        let mut token = String::new();
        if base == LOCAL {
            let d = local_ai()?;
            base = d.url;
            token = d.token;
        }
        let u = parse_url(&base);
        let Some(u) = u.filter(|u| (u.scheme == "http" || u.scheme == "https") && !u.host.is_empty()) else {
            return Err(user_err!("ai-connector-Adresse {}: erwartet z. B. http://127.0.0.1:8499", hb_gocompat::quote(&base)));
        };
        if !loopback(&u.hostname) || suspicious(&base) || !ureq_host_is_loopback(&base) {
            return Err(user_err!(
                "ai-connector {base}: nur eine Adresse auf diesem Rechner (127.0.0.1, localhost) – die Videos zeigen Minderjährige"
            ));
        }
        let model = if model.is_empty() { DEFAULT_MODEL } else { model };
        let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(600)).build();
        let inline = !token.is_empty();
        Ok(Client { base: base.trim_end_matches('/').to_string(), model: model.to_string(), batch: 0, inline, token, agent })
    }

    /// Detect has the signature of sam3::detect: the same frames (from, every step-th, up to
    /// to; or the frames in only), the same detections (box in image pixels, score from
    /// threshold on).
    pub fn detect(&self, q: &Query, f: &mut dyn FnMut(Det) -> Result<()>) -> Result<()> {
        let mut r = hb_video::Reader::open(&q.video)?;
        let step = q.step.max(1);
        let size = (if self.batch != 0 { self.batch } else { BATCH }).max(1) as usize;
        let mut batch: Vec<Frame> = Vec::new();
        let mut done = false;
        let res = r.frames(None, None, 1, |idx, t, img| {
            if let Some(only) = &q.only {
                if !only.contains(&idx) {
                    return Ok(());
                }
            } else if idx < q.from || (idx - q.from) % step != 0 {
                return Ok(());
            }
            if q.to >= 0 && idx > q.to {
                done = true;
                return Err(anyhow!("done"));
            }
            let buf = hb_cv::imencode_jpeg(img, 92)?;
            let url = if self.inline {
                format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(&buf))
            } else {
                self.upload(&format!("f{idx:06}.jpg"), &buf)?
            };
            batch.push(Frame { idx, t, url });
            if batch.len() == size {
                return self.flush(&mut batch, q, f);
            }
            Ok(())
        });
        if let Err(e) = res
            && !done
        {
            return Err(e);
        }
        self.flush(&mut batch, q, f)
    }

    fn flush(&self, batch: &mut Vec<Frame>, q: &Query, f: &mut dyn FnMut(Det) -> Result<()>) -> Result<()> {
        if batch.is_empty() {
            return Ok(());
        }
        let res = self.job(batch, &q.text, q.threshold);
        batch.clear();
        for d in res? {
            f(d)?;
        }
        Ok(())
    }

    fn with_auth(&self, r: ureq::Request) -> ureq::Request {
        if self.token.is_empty() { r } else { r.set("Authorization", &format!("Bearer {}", self.token)) }
    }

    /// The URL path of base + suffix, as Go's resp.Request.URL.Path prints it.
    fn url_path(&self, suffix: &str) -> String {
        let p = parse_url(&self.base).map(|u| u.path).unwrap_or_default();
        format!("{p}{suffix}")
    }

    /// Full request URL; refuses anything ureq would send off this computer.
    fn request_url(&self, path: &str) -> Result<String> {
        let url = format!("{}{}", self.base, path);
        if !ureq_host_is_loopback(&url) {
            return Err(anyhow!("ai-connector: Anfrage an {url} verweigert (nicht auf diesem Rechner)"));
        }
        Ok(url)
    }

    fn post(&self, path: &str, content_type: &str, body: &[u8]) -> Result<Vec<u8>> {
        let url = self.request_url(path)?;
        let res = self.with_auth(self.agent.post(&url)).set("Content-Type", content_type).send_bytes(body);
        decode("POST", &self.url_path(path), "Post", &url, res)
    }

    fn get(&self, path: &str, err_path: &str) -> Result<Vec<u8>> {
        let url = self.request_url(path)?;
        let res = self.with_auth(self.agent.get(&url)).call();
        decode("GET", &self.url_path(err_path), "Get", &url, res)
    }

    fn upload(&self, name: &str, data: &[u8]) -> Result<String> {
        let mut rnd = [0u8; 30];
        getrandom::getrandom(&mut rnd).map_err(|e| anyhow!("{e}"))?;
        let boundary: String = rnd.iter().map(|b| format!("{b:02x}")).collect();
        let mut body = Vec::with_capacity(data.len() + 300);
        body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{}\"\r\nContent-Type: application/octet-stream\r\n\r\n",
                escape_quotes(name)
            )
            .as_bytes(),
        );
        body.extend_from_slice(data);
        body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
        let b = self.post("/api/upload", &format!("multipart/form-data; boundary={boundary}"), &body)?;
        #[derive(Deserialize)]
        struct Out {
            #[serde(default)]
            url: String,
        }
        let out: Out = serde_json::from_slice(&b)?;
        Ok(out.url)
    }

    fn job(&self, batch: &[Frame], text: &str, threshold: f64) -> Result<Vec<Det>> {
        // Go marshals a map: keys sorted
        #[derive(Serialize)]
        struct Params {
            #[serde(rename = "maxBoxes")]
            max_boxes: i64,
            threshold: f64,
        }
        #[derive(Serialize)]
        struct Req<'a> {
            images: Vec<&'a str>,
            model: &'a str,
            params: Params,
            texts: [&'a str; 1],
        }
        let req = Req {
            images: batch.iter().map(|f| f.url.as_str()).collect(),
            model: &self.model,
            params: Params { max_boxes: 50, threshold },
            texts: [text],
        };
        let body = hb_gocompat::json_marshal(&req)?;
        let b = self.post("/api/jobs", "application/json", &body)?;
        #[derive(Deserialize)]
        struct J {
            #[serde(default)]
            id: String,
        }
        let j: J = serde_json::from_slice(&b)?;
        loop {
            let b = self.get(&format!("/api/jobs/{}", path_escape(&j.id)), &format!("/api/jobs/{}", j.id))?;
            #[derive(Deserialize)]
            struct St {
                #[serde(default)]
                state: String,
                #[serde(default)]
                error: String,
                #[serde(default)]
                result: Option<serde_json::Value>,
            }
            let st: St = serde_json::from_slice(&b)?;
            match st.state.as_str() {
                "done" => {
                    let res: ResultJson = st
                        .result
                        .ok_or_else(|| anyhow!("unexpected end of JSON input"))
                        .and_then(|v| serde_json::from_value(v).map_err(Into::into))
                        .map_err(|e| anyhow!("ai-connector: Ergebnis von {}: {e:#}", self.model))?;
                    let mut out = Vec::new();
                    for im in res.images.unwrap_or_default() {
                        if im.image < 0 || im.image >= batch.len() as i64 {
                            return Err(anyhow!("ai-connector: Ergebnis nennt Bild {} von {}", im.image, batch.len()));
                        }
                        let f = &batch[im.image as usize];
                        for d in im.detections.unwrap_or_default() {
                            // Go [4]float64: missing elements stay 0, extra ones are ignored
                            let b = |i: usize| d.box_.as_ref().and_then(|v| v.get(i).copied()).unwrap_or(0.0);
                            out.push(Det { frame: f.idx, time_s: f.t, x1: b(0), y1: b(1), x2: b(2), y2: b(3), score: d.score });
                        }
                    }
                    return Ok(out);
                }
                "failed" | "canceled" => {
                    return Err(anyhow!("ai-connector: Job {} {}: {}", j.id, st.state, st.error));
                }
                _ => {}
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }
}

struct Frame {
    idx: i64,
    t: f64,
    url: String,
}

/// result is the detect result of SAM 3.1's runtime (the ai-connector's docs/api.md, "Detect").
#[derive(Deserialize)]
struct ResultJson {
    #[serde(default)]
    images: Option<Vec<ImageJson>>,
}

#[derive(Deserialize)]
struct ImageJson {
    #[serde(default)]
    image: i64,
    #[serde(default)]
    detections: Option<Vec<DetJson>>,
}

#[derive(Deserialize)]
struct DetJson {
    #[serde(rename = "box", default)]
    box_: Option<Vec<f64>>,
    #[serde(default)]
    score: f64,
}

/// Go decode: the body of a 2xx response, else `ai-connector: METHOD PATH: body`.
fn decode(method: &str, path: &str, verb: &str, url: &str, res: std::result::Result<ureq::Response, ureq::Error>) -> Result<Vec<u8>> {
    let (ok, resp) = match res {
        Ok(r) => (true, r),
        Err(ureq::Error::Status(_, r)) => (false, r),
        Err(ureq::Error::Transport(t)) => {
            let cause = std::error::Error::source(&t).map(|s| s.to_string()).unwrap_or_else(|| t.to_string());
            return Err(anyhow!("ai-connector: {verb} {}: {cause}", hb_gocompat::quote(url)));
        }
    };
    let ok = ok && resp.status() / 100 == 2;
    let mut b = Vec::new();
    let _ = resp.into_reader().read_to_end(&mut b);
    if !ok {
        return Err(anyhow!("ai-connector: {method} {path}: {}", String::from_utf8_lossy(&b).trim()));
    }
    Ok(b)
}

/// Go mime/multipart escapeQuotes.
fn escape_quotes(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

/// Go url.PathEscape.
fn path_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for &c in s.as_bytes() {
        let keep = c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b'.' | b'~' | b'$' | b'&' | b'+' | b'=' | b':' | b'@');
        if keep {
            out.push(c as char);
        } else {
            out.push_str(&format!("%{c:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests;
