//! Package teamwerk reads games, match reports, squads and videos from a TeamWERK instance
//! (change game-library). It only reads: nothing is written to TeamWERK.
//!
//! Login works like the TeamWERK video encoder and the web app: POST /api/auth/login returns an
//! access token and sets a refresh cookie; on 401 the client calls POST /api/auth/refresh once.
//! Token and cookie live in memory; with a vault (change remember-login) the refresh token also
//! lives in the operating system's keychain, written right after every login and refresh (the
//! server swaps it each time) and read before every refresh (another process may have swapped
//! it). The response formats follow teamwerk-oss at commit
//! df18ae8 (internal/games, internal/gamestats, internal/teams, internal/videos).
//!
//! HTTP: ureq 2 with rustls and the bundled Mozilla roots (webpki-roots), so the binary needs no
//! OpenSSL. Redirects are followed here (not by ureq) to keep Go's CheckRedirect: only within the
//! server, at most 5, never for login and refresh. Cookies: a minimal jar for the one server.

use std::collections::BTreeMap;
use std::io::Read;
use std::net::IpAddr;
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde::de::DeserializeOwned;
use url::Url;

use crate::error::{Error, Result, Sentinel};
use crate::vault::{Vault, VaultError};

/// UserAgent sent to the server: the tool and its version, no contact data.
pub const USER_AGENT: &str = "hb (TeamWERK-VideoAnalyse)";

/// Name of TeamWERK's refresh cookie (internal/auth).
pub const REFRESH_COOKIE: &str = "refresh_token";

/// One cookie of the jar.
#[derive(Debug, Clone)]
struct Cookie {
    name: String,
    value: String,
    path: String,
    secure: bool,
    seq: u64,
}

/// Client talks to one TeamWERK server.
pub struct Client {
    base: Url,
    server: String,
    agent: ureq::Agent,
    token: Mutex<String>,
    jar: Mutex<(Vec<Cookie>, u64)>,
    /// keychain and account of the refresh token ("stay signed in")
    vault: Mutex<Option<(Arc<dyn Vault>, String)>>,
    /// the refresh token last written to or read from the vault
    saved: Mutex<String>,
    vault_error: Mutex<Option<VaultError>>,
    /// one refresh at a time: the server swaps the token, a second one with the old would fail
    refresh_lock: Mutex<()>,
}

/// A response: status, the headers that matter and the body.
pub struct Response {
    pub status: u16,
    retry_after: Option<String>,
    reader: Box<dyn Read + Send>,
}

impl Response {
    pub fn body(&mut self) -> &mut (dyn Read + Send) {
        &mut *self.reader
    }

    /// drain: read up to 1 MB of the rest and close.
    fn drain(mut self) {
        let _ = std::io::copy(&mut (&mut self.reader).take(1 << 20), &mut std::io::sink());
    }
}

/// Request cancellation (Go's context). Checked before each request and between body reads.
pub type Cancel<'a> = &'a AtomicBool;

pub(crate) fn canceled(c: Cancel) -> bool {
    c.load(Ordering::SeqCst)
}

fn loopback(host: &url::Host<&str>) -> bool {
    match host {
        url::Host::Domain(d) => *d == "localhost",
        url::Host::Ipv4(ip) => IpAddr::V4(*ip).is_loopback(),
        url::Host::Ipv6(ip) => IpAddr::V6(*ip).is_loopback(),
    }
}

/// Go's url.Error text of a transport error: `Get "url": msg`.
fn url_err(method: &str, u: &Url, msg: &str) -> String {
    let m = match method {
        "GET" => "Get",
        "POST" => "Post",
        other => other,
    };
    format!("{m} {}: {msg}", hb_gocompat::quote(&redacted(u)))
}

/// URL.Redacted: the password replaced by xxxxx.
fn redacted(u: &Url) -> String {
    let mut u = u.clone();
    if u.password().is_some() {
        let _ = u.set_password(Some("xxxxx"));
    }
    u.to_string()
}

/// RFC 6265 default path of a request path.
fn default_path(p: &str) -> String {
    match p.rfind('/') {
        Some(0) | None => "/".into(),
        Some(i) => p[..i].into(),
    }
}

fn path_match(req: &str, cookie: &str) -> bool {
    req == cookie
        || (req.starts_with(cookie) && (cookie.ends_with('/') || req.as_bytes().get(cookie.len()) == Some(&b'/')))
}

impl Client {
    /// New checks the server address: https, or http only on a loopback address (tests, a local
    /// instance).
    pub fn new(server: &str) -> Result<Client> {
        let trimmed = server.trim().trim_end_matches('/').to_string();
        let invalid = || Error::new(format!("ungültige Server-Adresse {}", hb_gocompat::quote(server)));
        let u = Url::parse(&trimmed).map_err(|_| invalid())?;
        let Some(host) = u.host() else { return Err(invalid()) };
        match u.scheme() {
            "https" => {}
            "http" => {
                if !loopback(&host) {
                    return Err(Error::new(format!(
                        "Server-Adresse {}: nur https (http nur für diesen Rechner)",
                        hb_gocompat::quote(server)
                    )));
                }
            }
            _ => return Err(invalid()),
        }
        let agent = ureq::AgentBuilder::new()
            .redirects(0)
            .timeout_connect(Duration::from_secs(30))
            // Go: ResponseHeaderTimeout 2 min; ureq applies it to every read of the body too
            .timeout_read(Duration::from_secs(120))
            .user_agent(USER_AGENT)
            .build();
        Ok(Client {
            base: u,
            server: trimmed,
            agent,
            token: Mutex::new(String::new()),
            jar: Mutex::new((Vec::new(), 0)),
            vault: Mutex::new(None),
            saved: Mutex::new(String::new()),
            vault_error: Mutex::new(None),
            refresh_lock: Mutex::new(()),
        })
    }

    /// Keeps the refresh token of this account in the vault from now on.
    pub fn set_vault(&self, vault: Arc<dyn Vault>, account: String) {
        *self.vault.lock().unwrap() = Some((vault, account));
    }

    /// The last error of the vault (the session itself works without it).
    pub fn vault_error(&self) -> Option<VaultError> {
        self.vault_error.lock().unwrap().clone()
    }

    fn vault(&self) -> Option<(Arc<dyn Vault>, String)> {
        self.vault.lock().unwrap().clone()
    }

    /// The refresh cookie in the jar (the newest if the server set several paths).
    fn refresh_cookie(&self) -> Option<String> {
        let jar = self.jar.lock().unwrap();
        jar.0.iter().filter(|c| c.name == REFRESH_COOKIE).max_by_key(|c| c.seq).map(|c| c.value.clone())
    }

    fn set_refresh_cookie(&self, value: &str) {
        let secure = if self.base.scheme() == "https" { "; Secure" } else { "" };
        let mut jar = self.jar.lock().unwrap();
        jar.0.retain(|c| c.name != REFRESH_COOKIE);
        drop(jar);
        self.store_cookies(&self.base, &[format!("{REFRESH_COOKIE}={value}; Path=/{secure}")]);
    }

    /// Writes a changed refresh token to the vault, right away.
    fn persist(&self) {
        let Some((v, acc)) = self.vault() else { return };
        let Some(c) = self.refresh_cookie() else { return };
        let mut saved = self.saved.lock().unwrap();
        if c == *saved {
            return;
        }
        match v.set(&acc, &c) {
            Ok(()) => *saved = c,
            Err(e) => *self.vault_error.lock().unwrap() = Some(e),
        }
    }

    /// Takes the vault's refresh token if it differs from the jar's: another process swapped
    /// it, ours is used up. Reports whether it took one.
    fn adopt(&self) -> bool {
        let Some((v, acc)) = self.vault() else { return false };
        match v.get(&acc) {
            Ok(Some(t)) if !t.is_empty() && Some(&t) != self.refresh_cookie().as_ref() => {
                self.set_refresh_cookie(&t);
                *self.saved.lock().unwrap() = t;
                true
            }
            Ok(_) => false,
            Err(e) => {
                *self.vault_error.lock().unwrap() = Some(e);
                false
            }
        }
    }

    /// The server refused the refresh token: delete the entry if it still holds that token.
    fn forget_saved(&self) {
        let Some((v, acc)) = self.vault() else { return };
        if let Ok(Some(t)) = v.get(&acc)
            && Some(&t) == self.refresh_cookie().as_ref()
        {
            let _ = v.delete(&acc);
        }
        self.saved.lock().unwrap().clear();
    }

    /// Resume signs in with the refresh token in the vault, without the password. No entry or
    /// a refused token: SessionExpired (a refused one is deleted); an unreachable server keeps
    /// the entry.
    pub fn resume(&self, cancel: Cancel) -> Result<()> {
        let Some((v, acc)) = self.vault() else { return Err(Error::sentinel(Sentinel::SessionExpired)) };
        match v.get(&acc) {
            Ok(Some(t)) if !t.is_empty() => {
                self.set_refresh_cookie(&t);
                *self.saved.lock().unwrap() = t;
            }
            // nothing saved: no message, the viewer just asks for the password
            Ok(_) => return Err(Error { msg: String::new(), ..Error::sentinel(Sentinel::SessionExpired) }),
            Err(e) => {
                let mut err = Error::sentinel(Sentinel::SessionExpired);
                err.msg = format!("gespeicherte Anmeldung nicht lesbar ({e})");
                return Err(err);
            }
        }
        self.refresh(cancel, "")
    }

    /// Server is the normalised server address.
    pub fn server(&self) -> String {
        self.server.clone()
    }

    /// LoggedIn reports whether the client holds an access token.
    pub fn logged_in(&self) -> bool {
        !self.token.lock().unwrap().is_empty()
    }

    fn set_token(&self, t: &str) {
        *self.token.lock().unwrap() = t.to_string();
    }

    /// The URL of a path on the server; refuses another host.
    pub(crate) fn resolve(&self, path: &str) -> Result<Url> {
        let u = self.base.join(path).map_err(|e| Error::new(e.to_string()))?;
        if !self.same_host(&u) {
            return Err(Error::new(format!("Server verweist auf fremde Adresse {}", redacted(&u))));
        }
        Ok(u)
    }

    fn same_host(&self, u: &Url) -> bool {
        u.scheme() == self.base.scheme() && u.host_str() == self.base.host_str() && u.port() == self.base.port()
    }

    fn cookie_header(&self, u: &Url) -> Option<String> {
        let jar = self.jar.lock().unwrap();
        let mut cs: Vec<&Cookie> =
            jar.0.iter().filter(|c| path_match(u.path(), &c.path) && (!c.secure || u.scheme() == "https")).collect();
        if cs.is_empty() {
            return None;
        }
        cs.sort_by(|a, b| b.path.len().cmp(&a.path.len()).then(a.seq.cmp(&b.seq)));
        Some(cs.iter().map(|c| format!("{}={}", c.name, c.value)).collect::<Vec<_>>().join("; "))
    }

    fn store_cookies(&self, u: &Url, set_cookies: &[String]) {
        let mut jar = self.jar.lock().unwrap();
        for sc in set_cookies {
            let mut parts = sc.split(';');
            let Some((name, value)) = parts.next().and_then(|nv| nv.split_once('=')) else { continue };
            let name = name.trim().to_string();
            if name.is_empty() {
                continue;
            }
            let mut value = value.trim();
            if value.len() >= 2 && value.starts_with('"') && value.ends_with('"') {
                value = &value[1..value.len() - 1];
            }
            let (mut path, mut secure, mut remove) = (String::new(), false, false);
            for attr in parts {
                let (k, v) = attr.split_once('=').unwrap_or((attr, ""));
                let (k, v) = (k.trim().to_ascii_lowercase(), v.trim());
                match k.as_str() {
                    "path" if v.starts_with('/') => path = v.to_string(),
                    "secure" => secure = true,
                    "max-age" => {
                        if v.parse::<i64>().map(|n| n <= 0).unwrap_or(false) {
                            remove = true;
                        }
                    }
                    "expires" => {
                        if let Ok(t) = chrono::DateTime::parse_from_rfc2822(v)
                            && t < chrono::Utc::now()
                        {
                            remove = true;
                        }
                    }
                    _ => {}
                }
            }
            if path.is_empty() {
                path = default_path(u.path());
            }
            jar.0.retain(|c| !(c.name == name && c.path == path));
            if !remove {
                jar.1 += 1;
                let seq = jar.1;
                jar.0.push(Cookie { name, value: value.to_string(), path, secure, seq });
            }
        }
    }

    /// hc.Do: sends a request (with the jar's cookies and the given headers) and follows
    /// redirects within the server like Go's CheckRedirect.
    fn send(&self, method: &str, u: Url, body: Option<&[u8]>, auth: Option<&str>, cancel: Cancel) -> Result<Response> {
        let first_path = u.path().to_string();
        let (mut method, mut u, mut body) = (method.to_string(), u, body.map(|b| b.to_vec()));
        let mut via = 0;
        loop {
            if canceled(cancel) {
                return Err(Error::new(url_err(&method, &u, "context canceled")));
            }
            let mut req = self.agent.request_url(&method, &u).set("User-Agent", USER_AGENT);
            if body.is_some() {
                req = req.set("Content-Type", "application/json");
            }
            if let Some(a) = auth {
                req = req.set("Authorization", a);
            }
            if let Some(c) = self.cookie_header(&u) {
                req = req.set("Cookie", &c);
            }
            let res = match &body {
                Some(b) => req.send_bytes(b),
                None => req.call(),
            };
            let resp = match res {
                Ok(r) => r,
                Err(ureq::Error::Status(_, r)) => r,
                Err(ureq::Error::Transport(t)) => {
                    let msg = t.to_string();
                    return Err(Error::new(url_err(&method, &u, &msg)));
                }
            };
            let set: Vec<String> = resp.all("set-cookie").iter().map(|s| s.to_string()).collect();
            self.store_cookies(&u, &set);
            let status = resp.status();
            let location = resp.header("location").map(|s| s.to_string());
            let retry_after = resp.header("retry-after").map(|s| s.to_string());
            if matches!(status, 301 | 302 | 303 | 307 | 308)
                && let Some(loc) = location
            {
                let next = u.join(&loc).map_err(|e| Error::new(url_err(&method, &u, &e.to_string())))?;
                via += 1;
                // CheckRedirect: refuse → the redirect response is the answer
                if self.same_host(&next) && via < 5 && !first_path.starts_with("/api/auth/") {
                    let r = Response { status, retry_after, reader: Box::new(resp.into_reader()) };
                    r.drain();
                    if status != 307 && status != 308 {
                        if method != "HEAD" {
                            method = "GET".into();
                        }
                        body = None;
                    }
                    u = next;
                    continue;
                }
            }
            return Ok(Response { status, retry_after, reader: Box::new(resp.into_reader()) });
        }
    }

    /// Login signs in with e-mail and password.
    pub fn login(&self, email: &str, password: &str, cancel: Cancel) -> Result<()> {
        let body = hb_gocompat::json_marshal(&BTreeMap::from([("email", email), ("password", password)]))
            .map_err(|e| Error::new(e.to_string()))?;
        let u = self.resolve("/api/auth/login")?;
        let resp = self.send("POST", u, Some(&body), None, cancel).map_err(|e| unreachable(e))?;
        match resp.status {
            200 => {
                let r = self.take_token(resp, "Anmeldung");
                self.persist();
                r
            }
            401 => {
                resp.drain();
                Err(Error::sentinel(Sentinel::InvalidCredentials))
            }
            429 => {
                resp.drain();
                Err(Error::sentinel(Sentinel::TooManyAttempts))
            }
            _ => Err(status_error("Anmeldung", resp)),
        }
    }

    /// Logout forgets token and cookies and deletes the vault entry (the server session runs
    /// out by itself).
    pub fn logout(&self) {
        if let Some((v, acc)) = self.vault.lock().unwrap().take() {
            let _ = v.delete(&acc);
        }
        self.saved.lock().unwrap().clear();
        self.set_token("");
        self.jar.lock().unwrap().0.clear();
    }

    /// Refreshes the access token. stale: the access token a request was refused with; if
    /// another thread has refreshed meanwhile, nothing is sent.
    fn refresh(&self, cancel: Cancel, stale: &str) -> Result<()> {
        let _one = self.refresh_lock.lock().unwrap_or_else(|p| p.into_inner());
        {
            let t = self.token.lock().unwrap();
            if !stale.is_empty() && !t.is_empty() && *t != stale {
                return Ok(());
            }
        }
        self.adopt();
        let mut retried = false;
        loop {
            let u = self.resolve("/api/auth/refresh")?;
            let resp = self.send("POST", u, None, None, cancel).map_err(|e| unreachable(e))?;
            match resp.status {
                200 => {
                    let r = self.take_token(resp, "Token-Erneuerung");
                    // the server has swapped the token: save the new one before anything else
                    self.persist();
                    return r;
                }
                401 => {
                    resp.drain();
                    // lost a race with another process: try once with the token it saved
                    if !retried && self.adopt() {
                        retried = true;
                        continue;
                    }
                    self.forget_saved();
                    self.set_token("");
                    return Err(Error::sentinel(Sentinel::SessionExpired));
                }
                _ => return Err(status_error("Token-Erneuerung", resp)),
            }
        }
    }

    fn take_token(&self, mut resp: Response, op: &str) -> Result<()> {
        #[derive(serde::Deserialize, Default)]
        struct Out {
            #[serde(default, deserialize_with = "crate::api::nd")]
            access_token: String,
        }
        let out: std::result::Result<Out, _> = decode_first(resp.body());
        resp.drain();
        match out {
            Ok(o) if !o.access_token.is_empty() => {
                self.set_token(&o.access_token);
                Ok(())
            }
            _ => Err(Error::new(format!("{op}: unerwartete Antwort des Servers"))),
        }
    }

    /// do sends a GET of path with the access token; on 401 it refreshes once and sends it again.
    pub(crate) fn get(&self, path: &str, cancel: Cancel) -> Result<Response> {
        self.authed("GET", path, cancel)
    }

    /// Sends a request with the access token and no body; on 401 it refreshes once.
    pub(crate) fn authed(&self, method: &str, path: &str, cancel: Cancel) -> Result<Response> {
        if !self.logged_in() {
            return Err(Error::sentinel(Sentinel::SessionExpired));
        }
        let mut attempt = 0;
        loop {
            let u = self.resolve(path)?;
            let used = self.token.lock().unwrap().clone();
            let auth = format!("Bearer {used}");
            let resp = self.send(method, u, None, Some(&auth), cancel).map_err(|e| unreachable(e))?;
            if resp.status != 401 || attempt > 0 {
                return Ok(resp);
            }
            resp.drain();
            self.refresh(cancel, &used)?;
            attempt += 1;
        }
    }

    /// PUTs a file as the body (streamed, with Content-Length), with the access token; on 401
    /// it refreshes once and sends the file again from the start. Redirects are not followed
    /// (the body is gone): a redirect is the answer.
    pub(crate) fn put_file(
        &self,
        path: &str,
        file: Option<&str>,
        content_type: &str,
        progress: &mut dyn FnMut(i64),
        cancel: Cancel,
    ) -> Result<Response> {
        if !self.logged_in() {
            return Err(Error::sentinel(Sentinel::SessionExpired));
        }
        let mut attempt = 0;
        loop {
            let u = self.resolve(path)?;
            if canceled(cancel) {
                return Err(Error::new(url_err("PUT", &u, "context canceled")));
            }
            // None: an empty body (asks the server for its answer without sending the file)
            let (f, size): (Box<dyn Read>, u64) = match file {
                Some(file) => {
                    let f = std::fs::File::open(file)
                        .map_err(|e| Error::new(format!("open {file}: {}", crate::api::go_io_msg(&e))))?;
                    let size = f.metadata().map_err(|e| Error::new(format!("stat {file}: {e}")))?.len();
                    (Box::new(f), size)
                }
                None => (Box::new(std::io::empty()), 0),
            };
            let used = self.token.lock().unwrap().clone();
            let auth = format!("Bearer {used}");
            let mut req = self
                .agent
                .request_url("PUT", &u)
                .set("User-Agent", USER_AGENT)
                .set("Content-Type", content_type)
                .set("Content-Length", &size.to_string())
                .set("Authorization", &auth);
            if let Some(c) = self.cookie_header(&u) {
                req = req.set("Cookie", &c);
            }
            let body = ProgressReader {
                inner: f,
                n: 0,
                last: None,
                progress: &mut *progress,
                cancel,
            };
            let resp = match req.send(body) {
                Ok(r) => r,
                Err(ureq::Error::Status(_, r)) => r,
                Err(ureq::Error::Transport(t)) => {
                    let msg = if canceled(cancel) {
                        "context canceled".to_string()
                    } else {
                        t.to_string()
                    };
                    return Err(unreachable(Error::new(url_err("PUT", &u, &msg))));
                }
            };
            let set: Vec<String> = resp.all("set-cookie").iter().map(|s| s.to_string()).collect();
            self.store_cookies(&u, &set);
            let status = resp.status();
            let retry_after = resp.header("retry-after").map(|s| s.to_string());
            let resp = Response {
                status,
                retry_after,
                reader: Box::new(resp.into_reader()),
            };
            if status != 401 || attempt > 0 {
                return Ok(resp);
            }
            resp.drain();
            self.refresh(cancel, &used)?;
            attempt += 1;
        }
    }

    pub(crate) fn get_json<T: DeserializeOwned>(&self, op: &str, path: &str, cancel: Cancel) -> Result<T> {
        let mut resp = self.get(path, cancel)?;
        if resp.status == 404 {
            resp.drain();
            return Err(Error::sentinel(Sentinel::NotFound).wrap(op));
        }
        if resp.status != 200 {
            return Err(status_error(op, resp));
        }
        let v = decode_first::<T>(resp.body());
        resp.drain();
        v.map_err(|e| Error::new(format!("{op}: unerwartete Antwort des Servers ({path}): {e}")))
    }
}

/// A request body that reports the bytes sent (at most every 500 ms) and stops on cancel.
struct ProgressReader<'a, R: Read> {
    inner: R,
    n: i64,
    last: Option<std::time::Instant>,
    progress: &'a mut dyn FnMut(i64),
    cancel: Cancel<'a>,
}

impl<R: Read> Read for ProgressReader<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if canceled(self.cancel) {
            return Err(std::io::Error::other("context canceled"));
        }
        let k = self.inner.read(buf)?;
        self.n += k as i64;
        if k == 0
            || self
                .last
                .is_none_or(|t| t.elapsed() >= std::time::Duration::from_millis(500))
        {
            self.last = Some(std::time::Instant::now());
            (self.progress)(self.n);
        }
        Ok(k)
    }
}

/// "Server nicht erreichbar: …" for transport errors (not for refused addresses).
fn unreachable(e: Error) -> Error {
    if e.msg.starts_with("Server verweist") { e } else { Error::new(format!("Server nicht erreichbar: {}", e.msg)) }
}

/// json.NewDecoder(r).Decode(v): the first JSON value, trailing data ignored.
pub(crate) fn decode_first<T: DeserializeOwned>(r: &mut dyn Read) -> std::result::Result<T, String> {
    let mut it = serde_json::Deserializer::from_reader(r).into_iter::<T>();
    match it.next() {
        Some(Ok(v)) => Ok(v),
        Some(Err(e)) if e.is_eof() => Err("EOF".into()),
        Some(Err(e)) => Err(e.to_string()),
        None => Err("EOF".into()),
    }
}

pub(crate) fn status_error(op: &str, mut resp: Response) -> Error {
    #[derive(serde::Deserialize, Default)]
    struct E {
        #[serde(default, deserialize_with = "crate::api::nd")]
        error: String,
        #[serde(default, deserialize_with = "crate::api::nd")]
        code: String,
    }
    let status = resp.status;
    let mut b = Vec::new();
    let _ = resp.body().take(4096).read_to_end(&mut b);
    resp.drain();
    let e: E = serde_json::from_slice(&b).unwrap_or_default();
    let msg = if e.error.is_empty() { e.code } else { e.error };
    Error::new(match status {
        403 => format!("{op}: keine Berechtigung"),
        503 => format!("{op}: Server in Wartung"),
        _ if !msg.is_empty() => format!("{op}: Server antwortet {status} ({msg})"),
        _ => format!("{op}: Server antwortet {status}"),
    })
}

impl Client {
    pub(crate) fn retry_after(resp: &Response) -> bool {
        resp.retry_after.as_deref().is_some_and(|s| !s.is_empty())
    }
}
