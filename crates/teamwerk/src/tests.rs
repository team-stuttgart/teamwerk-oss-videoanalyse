//! Ports of client_test.go and serve_test.go with a small local HTTP server in place of
//! httptest.

use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::Arc;

use serde_json::{Value, json};

use super::*;

// ---------------------------------------------------------------------------------------------
// test HTTP server

struct Req {
    method: String,
    path: String,
    query: HashMap<String, String>,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

impl Req {
    fn header(&self, k: &str) -> &str {
        self.headers.get(&k.to_ascii_lowercase()).map(|s| s.as_str()).unwrap_or("")
    }
    fn cookie(&self, name: &str) -> Option<String> {
        self.header("cookie").split(';').find_map(|c| {
            let (k, v) = c.trim().split_once('=')?;
            (k == name).then(|| v.to_string())
        })
    }
}

#[derive(Default)]
struct Resp {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
    /// announce this length instead of the body's (a broken transfer)
    content_length: Option<usize>,
}

fn status(code: u16) -> Resp {
    Resp { status: code, ..Default::default() }
}

fn write_json(v: Value) -> Resp {
    let mut b = serde_json::to_vec(&v).unwrap();
    b.push(b'\n');
    Resp { status: 200, headers: vec![("Content-Type".into(), "application/json".into())], body: b, ..Default::default() }
}

type Handler = Arc<dyn Fn(&Req) -> Resp + Send + Sync>;

fn handle_conn(mut s: TcpStream, h: &Handler) -> Option<()> {
    let mut r = BufReader::new(s.try_clone().ok()?);
    let mut line = String::new();
    r.read_line(&mut line).ok()?;
    let mut parts = line.split_whitespace();
    let (method, target) = (parts.next()?.to_string(), parts.next()?.to_string());
    let mut headers = HashMap::new();
    loop {
        let mut l = String::new();
        r.read_line(&mut l).ok()?;
        let l = l.trim_end();
        if l.is_empty() {
            break;
        }
        if let Some((k, v)) = l.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }
    let n: usize = headers.get("content-length").and_then(|v| v.parse().ok()).unwrap_or(0);
    // like TeamWERK refusing an upload: answer before reading the body, then close
    if method == "PUT" && target.starts_with("/api/videos/5/") && n > 0 {
        let b = br#"{"error":"forbidden"}"#;
        let head = format!("HTTP/1.1 403 Forbidden\r\nConnection: close\r\nContent-Length: {}\r\n\r\n", b.len());
        s.write_all(head.as_bytes()).ok()?;
        s.write_all(b).ok()?;
        let _ = s.shutdown(std::net::Shutdown::Both);
        return Some(());
    }
    let mut body = vec![0; n];
    r.read_exact(&mut body).ok()?;
    let u = url::Url::parse(&format!("http://x{target}")).ok()?;
    let query = u.query_pairs().map(|(k, v)| (k.into_owned(), v.into_owned())).collect();
    let req = Req { method, path: u.path().to_string(), query, headers, body };
    let resp = h(&req);
    let reason = match resp.status {
        200 => "OK",
        307 => "Temporary Redirect",
        401 => "Unauthorized",
        404 => "Not Found",
        409 => "Conflict",
        429 => "Too Many Requests",
        503 => "Service Unavailable",
        _ => "X",
    };
    let mut head = format!("HTTP/1.1 {} {reason}\r\nConnection: close\r\n", resp.status);
    for (k, v) in &resp.headers {
        head += &format!("{k}: {v}\r\n");
    }
    head += &format!("Content-Length: {}\r\n\r\n", resp.content_length.unwrap_or(resp.body.len()));
    s.write_all(head.as_bytes()).ok()?;
    s.write_all(&resp.body).ok()?;
    s.flush().ok()
}

/// Starts a server on a loopback port; returns its URL.
fn start(h: Handler) -> String {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = l.local_addr().unwrap();
    std::thread::spawn(move || {
        for s in l.incoming() {
            let Ok(s) = s else { continue };
            let h = h.clone();
            std::thread::spawn(move || {
                let _ = handle_conn(s, &h);
            });
        }
    });
    format!("http://{addr}")
}

// ---------------------------------------------------------------------------------------------
// fake TeamWERK

/// fakeServer imitates the TeamWERK routes used here, with invented data.
#[derive(Default)]
struct FakeServer {
    /// current valid token number
    token: AtomicI32,
    logins: AtomicI32,
    refreshes: AtomicI32,
    refresh_dead: AtomicBool,
    /// refresh tokens like TeamWERK: swapped on every refresh; a used one coming back ends all
    /// sessions (reuse detection)
    refresh_seq: AtomicI32,
    refresh_valid: std::sync::Mutex<std::collections::HashSet<String>>,
    refresh_used: std::sync::Mutex<std::collections::HashSet<String>>,
    reuse_kills: AtomicI32,
    no_report: AtomicBool,
    video_bytes: Vec<u8>,
    /// the analysis stored at video 1 and the content type of the last PUT
    analysis: std::sync::Mutex<Option<Vec<u8>>>,
    put_type: std::sync::Mutex<String>,
}

fn analysis_meta_json(n: usize) -> Value {
    json!({"video_id": 1, "size_bytes": n, "unpacked_bytes": n, "format_version": 1, "spielwerk_version": "0.1.0",
        "sha256": "srv", "uploaded_by": 3, "uploaded_by_name": "Max Mustermann", "uploaded_at": "2026-12-17T20:00:00Z",
        "can_delete": true})
}

fn team9() -> Value {
    json!([{"id": 9, "name": "Heimverein 1", "display_short": "mB2", "display_long": ""}])
}

impl FakeServer {
    fn new_refresh(&self) -> String {
        let t = format!("r{}", self.refresh_seq.fetch_add(1, Ordering::SeqCst) + 1);
        self.refresh_valid.lock().unwrap().insert(t.clone());
        t
    }

    fn handle(&self, r: &Req) -> Resp {
        let seg: Vec<&str> = r.path.trim_start_matches('/').split('/').collect();
        let m = r.method.as_str();
        if m == "POST" && r.path == "/api/auth/login" {
            assert!(!r.header("user-agent").contains('@'), "User-Agent with contact data");
            let v: Value = serde_json::from_slice(&r.body).unwrap_or(Value::Null);
            let (email, pw) = (v["email"].as_str().unwrap_or(""), v["password"].as_str().unwrap_or(""));
            if pw == "viele" {
                return status(429);
            }
            if email != "trainer@example.org" || pw != "geheim" {
                return status(401);
            }
            self.logins.fetch_add(1, Ordering::SeqCst);
            let n = self.token.fetch_add(1, Ordering::SeqCst) + 1;
            let mut resp = write_json(json!({"access_token": format!("t{n}")}));
            resp.headers.push(("Set-Cookie".into(), format!("refresh_token={}; Path=/; HttpOnly", self.new_refresh())));
            return resp;
        }
        if m == "POST" && r.path == "/api/auth/refresh" {
            let got = r.cookie("refresh_token").unwrap_or_default();
            if self.refresh_used.lock().unwrap().contains(&got) {
                // reuse detection: every session of the account ends
                self.reuse_kills.fetch_add(1, Ordering::SeqCst);
                self.refresh_valid.lock().unwrap().clear();
                return status(401);
            }
            if !self.refresh_valid.lock().unwrap().remove(&got) || self.refresh_dead.load(Ordering::SeqCst) {
                return status(401);
            }
            self.refresh_used.lock().unwrap().insert(got);
            self.refreshes.fetch_add(1, Ordering::SeqCst);
            let n = self.token.fetch_add(1, Ordering::SeqCst) + 1;
            let mut resp = write_json(json!({"access_token": format!("t{n}")}));
            resp.headers.push(("Set-Cookie".into(), format!("refresh_token={}; Path=/; HttpOnly", self.new_refresh())));
            return resp;
        }
        if m != "GET" && m != "PUT" {
            return status(405);
        }
        if r.header("authorization") != format!("Bearer t{}", self.token.load(Ordering::SeqCst)) {
            return status(401);
        }
        if m == "PUT" {
            return match seg.as_slice() {
                ["api", "videos", "1", "analysis"] => {
                    *self.put_type.lock().unwrap() = r.header("content-type").to_string();
                    let had = self.analysis.lock().unwrap().replace(r.body.clone()).is_some();
                    let mut resp = write_json(analysis_meta_json(r.body.len()));
                    resp.status = if had { 200 } else { 201 };
                    resp
                }
                ["api", "videos", "5", "analysis"] => status(403),
                ["api", "videos", "2", "analysis"] => Resp {
                    status: 409,
                    body: br#"{"error":"video_not_ready"}"#.to_vec(),
                    ..Default::default()
                },
                _ => status(404),
            };
        }
        match seg.as_slice() {
            ["api", "videos", "1", "analysis"] => match &*self.analysis.lock().unwrap() {
                Some(b) => write_json(analysis_meta_json(b.len())),
                None => Resp {
                    status: 404,
                    body: br#"{"error":"not_found"}"#.to_vec(),
                    ..Default::default()
                },
            },
            ["api", "videos", "1", "analysis", "file"] => match &*self.analysis.lock().unwrap() {
                Some(b) => Resp {
                    status: 200,
                    body: b.clone(),
                    ..Default::default()
                },
                None => status(404),
            },
            ["api", "age-class-rules"] => write_json(json!([
                {"age_class": "B-Jugend", "half_duration_minutes": 25, "break_minutes": 10},
                {"age_class": "A-Jugend", "half_duration_minutes": 30, "break_minutes": 10}])),
            ["api", "seasons", "active"] => write_json(json!({"id": 4, "name": "2026/27", "start_date": "", "end_date": ""})),
            ["api", "games"] => {
                let off = r.query.get("offset").map(|s| s.as_str()).unwrap_or("");
                let items = if off != "0" {
                    json!([{"id": 12, "date": "2026-09-27T00:00:00Z", "opponent": "Auswärtsverein", "event_type": "auswärts", "teams": team9()}])
                } else {
                    json!([{"id": 11, "date": "2026-09-20", "opponent": "Gastverein", "event_type": "heim", "teams": team9()}])
                };
                write_json(json!({"items": items, "total": 2}))
            }
            ["api", "games", _id] => write_json(json!({"game": {"id": 11, "date": "2026-09-20T00:00:00Z",
                "opponent": "Gastverein", "event_type": "heim", "teams": team9()}})),
            ["api", "games", _id, "bwhv-report"] => {
                if self.no_report.load(Ordering::SeqCst) {
                    return Resp { status: 404, body: br#"{"error":"not_found"}"#.to_vec(), ..Default::default() };
                }
                write_json(serde_json::to_value(fake_report(13, 13, 18)).unwrap())
            }
            ["api", "teams", "my"] => write_json(team9()),
            ["api", "teams", _id, "roster"] => write_json(json!({"players": [
                {"name": "Spieler A", "jerseyNumber": 7}, {"name": "Spieler B", "jerseyNumber": null},
                {"name": "Spieler C", "jerseyNumber": 3}]})),
            ["api", "videos"] => {
                let items = match r.query.get("team_id").map(|s| s.as_str()) {
                    Some("9") => json!([{"id": 1, "game_id": 11, "status": "ready", "title": "HV vs. GV 1/2"},
                        {"id": 2, "game_id": 12, "status": "ready", "analysis_at": "2026-12-10T18:00:00Z"}]),
                    // the second team of the game: second half, and one without game on the day after
                    Some("10") => json!([{"id": 4, "game_id": 11, "status": "ready", "title": "HV vs. GV 2/2"},
                        {"id": 5, "status": "ready", "title": "ohne Spiel", "created_at": "2026-09-21 10:00:00"},
                        {"id": 6, "status": "ready", "title": "anderer Tag", "created_at": "2026-10-01 10:00:00"}]),
                    _ => json!(null),
                };
                let n = items.as_array().map_or(0, |a| a.len());
                write_json(json!({"items": items, "total": n}))
            }
            ["api", "videos", id, "play"] => {
                let master = match *id {
                    // a manipulated answer pointing elsewhere
                    "66" => "https://elsewhere.example/master.m3u8".to_string(),
                    _ => format!("/api/videos/{id}/hls/master.m3u8"),
                };
                write_json(json!({"token": "tok", "master_url": master}))
            }
            ["api", "videos", id, "download"] => match *id {
                "2" => status(409),
                // server busy: the stream is tried
                "7" => Resp { status: 503, headers: vec![("Retry-After".into(), "30".into())], ..Default::default() },
                // breaks off: announces more than it sends
                "3" => Resp { status: 200, body: b"abc".to_vec(), content_length: Some(1000), ..Default::default() },
                _ => Resp { status: 200, body: self.video_bytes.clone(), ..Default::default() },
            },
            _ => status(404),
        }
    }
}

/// fakeReport: invented players (numbers 1..) and nh home/guest players, ne events with a valid
/// score sequence plus one "other" event.
fn fake_report(nh: i64, ng: i64, ne: i64) -> Report {
    let mut r = Report { home_team: "Heimverein 1".into(), guest_team: "Gastverein".into(), ..Default::default() };
    for i in 0..nh + ng {
        let (side, num) = if i >= nh { ("guest", i - nh + 1) } else { ("home", i + 1) };
        r.players.push(ReportPlayer {
            name: format!("Spieler {i}"),
            side: side.into(),
            number: Some(num),
            goals: i % 3,
            ..Default::default()
        });
    }
    let (mut h, mut g) = (0, 0);
    for i in 0..ne {
        let side = if i % 2 == 1 { "guest" } else { "home" };
        let kind = if i % 5 == 4 { "two_min" } else { "goal" };
        if kind == "goal" {
            if side == "home" {
                h += 1;
            } else {
                g += 1;
            }
        }
        let mut e = ReportEvent {
            seq: i + 1,
            game_second: 60 * (i + 1),
            kind: kind.into(),
            side: side.into(),
            number: Some(i % 7 + 1),
            player_name: Some(format!("Spieler {i}")),
            ..Default::default()
        };
        if kind == "goal" {
            e.score_home = Some(h);
            e.score_guest = Some(g);
        }
        r.events.push(e);
    }
    r.events.push(ReportEvent { seq: ne + 1, game_second: 1500, kind: "other".into(), side: "home".into(), ..Default::default() });
    r
}

fn new_test(f: &Arc<FakeServer>) -> (Client, String) {
    let f2 = f.clone();
    let url = start(Arc::new(move |r| f2.handle(r)));
    (Client::new(&url).unwrap(), url)
}

fn no_cancel() -> AtomicBool {
    AtomicBool::new(false)
}

fn login(c: &Client) {
    c.login("trainer@example.org", "geheim", &no_cancel()).unwrap();
}

#[test]
fn new_server_address() {
    for ok in ["https://tw.example.org", "https://tw.example.org/", "http://localhost:8080", "http://127.0.0.1:1"] {
        assert!(Client::new(ok).is_ok(), "{ok}");
    }
    for bad in ["http://tw.example.org", "ftp://x", "tw.example.org", ""] {
        assert!(Client::new(bad).is_err(), "{bad} accepted");
    }
    assert_eq!(Client::new(" https://tw.example.org/ ").unwrap().server(), "https://tw.example.org");
}

#[test]
fn login_and_refresh() {
    let f = Arc::new(FakeServer::default());
    let (c, _) = new_test(&f);
    let nc = no_cancel();
    assert!(c.active_season(&nc).unwrap_err().is(Sentinel::SessionExpired), "before login");
    assert!(c.login("trainer@example.org", "falsch", &nc).unwrap_err().is(Sentinel::InvalidCredentials));
    assert!(c.login("trainer@example.org", "viele", &nc).unwrap_err().is(Sentinel::TooManyAttempts));
    c.login("trainer@example.org", "geheim", &nc).unwrap();
    assert_eq!(c.active_season(&nc).unwrap().id, 4);
    f.token.fetch_add(1, Ordering::SeqCst); // access token runs out: one refresh, then it works
    let gs = c.games(4, &nc).unwrap();
    assert!(gs.len() == 2 && gs[1].event_type == "auswärts", "{gs:?}");
    assert_eq!(f.refreshes.load(Ordering::SeqCst), 1, "refreshes");
    f.token.fetch_add(1, Ordering::SeqCst);
    f.refresh_dead.store(true, Ordering::SeqCst);
    let e = c.active_season(&nc).unwrap_err();
    assert!(e.is(Sentinel::SessionExpired) && !c.logged_in(), "dead refresh: {e}");
}

#[test]
fn report_to_match() {
    let f = Arc::new(FakeServer::default());
    let (c, _) = new_test(&f);
    login(&c);
    let r = c.report(11, &no_cancel()).unwrap();
    let (lineup, evs, notes) = from_report(&r);
    assert_eq!(lineup["heim"].len() + lineup["gast"].len(), 26, "players");
    assert!(evs.len() == 18 && notes.len() == 1 && notes[0].contains("other"), "events {} notes {notes:?}", evs.len());
    let dir = tempfile::tempdir().unwrap();
    let mut m = hb_events::MatchFile { home: r.home_team.clone(), guest: r.guest_team.clone(), ..Default::default() };
    m.set_lineup(lineup);
    hb_events::write_match_file(dir.path(), &m).unwrap();
    hb_events::write_events(dir.path(), &evs).unwrap();
    let mt = hb_events::load_match(dir.path()).unwrap();
    assert!(
        mt.events.len() == 18
            && mt.events[0].kind == "tor"
            && mt.events[4].kind == "zeitstrafe"
            && mt.events[1].side == "gast",
        "{:?}",
        &mt.events[..5]
    );
    f.no_report.store(true, Ordering::SeqCst);
    assert!(c.report(11, &no_cancel()).unwrap_err().is(Sentinel::NotFound), "no report");
}

#[test]
fn roster_games_videos() {
    let f = Arc::new(FakeServer { video_bytes: b"MP4DATA".to_vec(), ..Default::default() });
    let (c, _) = new_test(&f);
    login(&c);
    let nc = no_cancel();
    let ps = c.roster(9, &nc).unwrap();
    let l = from_roster(&ps);
    assert!(l.len() == 3 && l[0].number == 0 && l[1].number == 3 && l[2].number == 7, "{l:?}");
    let gs = c.games(4, &nc).unwrap();
    assert_eq!(gs[1].date, "2026-09-27");
    let (h, g, side) = home_guest(&gs[0]);
    assert!(h == "Heimverein 1" && g == "Gastverein" && side == "heim" && youth(&gs[0]) == "mB2");
    let (h, g, side) = home_guest(&gs[1]);
    assert!(h == "Auswärtsverein" && g == "Heimverein 1" && side == "gast");
    let game = Game {
        id: 11,
        date: "2026-09-20".into(),
        teams: vec![Team { id: 9, ..Default::default() }, Team { id: 10, ..Default::default() }],
        ..Default::default()
    };
    let vs = c.videos(&game, &nc).unwrap();
    assert!(
        vs.len() == 3 && vs[0].id == 1 && vs[1].id == 4 && vs[2].id == 5 && vs[2].unlinked && !vs[0].unlinked,
        "{vs:?}"
    );
    let t = tempfile::tempdir().unwrap();
    let dst = t.path().join("spiel.mp4").to_string_lossy().into_owned();
    let mut last = 0;
    c.download(1, &dst, &mut |n| last = n, &nc).unwrap();
    assert!(fs::read(&dst).unwrap() == b"MP4DATA" && last == 7, "{last}");
    let e = c.download(2, &format!("{dst}2"), &mut |_| {}, &nc).unwrap_err();
    assert!(e.msg.contains("nicht fertig"), "not ready: {e}");
    let t2 = tempfile::tempdir().unwrap();
    let bad = t2.path().join("kaputt.mp4").to_string_lossy().into_owned();
    let e = c.download(3, &bad, &mut |_| {}, &nc).unwrap_err();
    assert_eq!(e.msg, "Video laden abgebrochen: unexpected EOF");
    assert!(!Path::new(&bad).exists(), "broken download left a file");
    assert!(!Path::new(&format!("{bad}.part")).exists(), "broken download left a .part file");
}

#[cfg(unix)]
#[test]
fn stream_fallback() {
    let f = Arc::new(FakeServer::default());
    let (c, _) = new_test(&f);
    login(&c);
    // fake ffmpeg: checks the stream URL with token, writes the output and a progress line
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("ffmpeg");
    let body = r#"#!/bin/sh
for a in "$@"; do last="$a"; done
case "$*" in *"/api/videos/7/hls/master.m3u8?st=tok"*) ;; *) echo "bad url: $*" >&2; exit 1;; esac
printf 'STREAMED' > "$last"
echo total_size=8
"#;
    fs::write(&script, body).unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    }
    stream::set_ffmpeg(&script.to_string_lossy());
    let dst = dir.path().join("video.mp4").to_string_lossy().into_owned();
    let mut last = 0;
    c.download_or_stream(7, &dst, &mut |n| last = n, &no_cancel()).unwrap();
    assert!(fs::read(&dst).unwrap() == b"STREAMED" && last == 8, "{last}");
    // the stream token never goes to a foreign host
    let e = c.stream_url(66, &no_cancel()).unwrap_err();
    assert!(e.msg.contains("fremde Adresse") && !e.msg.contains("tok"), "foreign master_url: {e}");
    // not ready: no stream attempt, the error stays
    let e = c.download_or_stream(2, &format!("{dst}2"), &mut |_| {}, &no_cancel()).unwrap_err();
    assert!(!e.msg.contains("Stream"), "not ready: {e}");
    stream::set_ffmpeg("");
}

#[test]
fn age_class() {
    let t = |s: &str, l: &str| Team { display_short: s.into(), display_long: l.into(), ..Default::default() };
    for (team, want) in [
        (t("mB2", ""), "B-Jugend"),
        (t("wC", ""), "C-Jugend"),
        (t("M1", "Männer 1"), ""),
        (t("x", "männliche A-Jugend 1"), "A-Jugend"),
    ] {
        assert_eq!(team.age_class(), want, "{team:?}");
    }
}

#[test]
fn login_refuses_foreign_redirect() {
    let got = Arc::new(AtomicBool::new(false));
    let g2 = got.clone();
    let evil = start(Arc::new(move |_| {
        g2.store(true, Ordering::SeqCst);
        status(200)
    }));
    let target = format!("{evil}/api/auth/login");
    let srv = start(Arc::new(move |_| Resp {
        status: 307,
        headers: vec![("Location".into(), target.clone())],
        ..Default::default()
    }));
    let c = Client::new(&srv).unwrap();
    assert!(c.login("trainer@example.org", "geheim", &no_cancel()).is_err(), "redirected login accepted");
    assert!(!got.load(Ordering::SeqCst), "login body went to another host");
}

// ---------------------------------------------------------------------------------------------
// serve

/// A pipe: the writer side sends lines, the reader side is a BufRead.
struct ChanReader {
    rx: Receiver<Vec<u8>>,
    buf: Vec<u8>,
    pos: usize,
}

impl Read for ChanReader {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        let n = {
            let b = self.fill_buf()?;
            let n = b.len().min(out.len());
            out[..n].copy_from_slice(&b[..n]);
            n
        };
        self.consume(n);
        Ok(n)
    }
}

impl BufRead for ChanReader {
    fn fill_buf(&mut self) -> std::io::Result<&[u8]> {
        if self.pos >= self.buf.len() {
            match self.rx.recv() {
                Ok(b) => {
                    self.buf = b;
                    self.pos = 0;
                }
                Err(_) => return Ok(&[]),
            }
        }
        Ok(&self.buf[self.pos..])
    }
    fn consume(&mut self, n: usize) {
        self.pos += n;
    }
}

struct ChanWriter(Sender<Vec<u8>>);

impl Write for ChanWriter {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        let _ = self.0.send(b.to_vec());
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

struct PipeClient {
    tx: Option<Sender<Vec<u8>>>,
    out: ChanReader,
    raw: String,
    id: i64,
}

impl PipeClient {
    fn call(&mut self, mut req: Value) -> Response {
        self.id += 1;
        req["id"] = json!(self.id);
        let mut b = serde_json::to_vec(&req).unwrap();
        b.push(b'\n');
        self.tx.as_ref().unwrap().send(b).unwrap();
        loop {
            let mut line = String::new();
            if self.out.read_line(&mut line).unwrap() == 0 {
                panic!("serve ended");
            }
            self.raw += &line;
            let r: Response = serde_json::from_str(&line).unwrap();
            if r.id == self.id && r.progress.is_none() {
                return r;
            }
        }
    }
}

fn data<T: serde::de::DeserializeOwned>(r: &Response) -> T {
    serde_json::from_value(r.data.clone().unwrap_or(Value::Null)).unwrap()
}

#[test]
fn serve_session() {
    let f = Arc::new(FakeServer { video_bytes: b"MP4DATA".to_vec(), ..Default::default() });
    let (_, url) = new_test(&f);
    let (in_tx, in_rx) = channel();
    let (out_tx, out_rx) = channel();
    let probe: Probe = Arc::new(|_: &str| {
        Ok(hb_rundir::VideoInfo { width: 1920, height: 1080, frame_count: 100, fps: 25.0, ..Default::default() })
    });
    let done = std::thread::spawn(move || {
        serve(ChanReader { rx: in_rx, buf: vec![], pos: 0 }, ChanWriter(out_tx), probe)
    });
    let mut p = PipeClient { tx: Some(in_tx), out: ChanReader { rx: out_rx, buf: vec![], pos: 0 }, raw: String::new(), id: 0 };

    assert!(p.call(json!({"op": "games"})).expired, "games before login");
    let r = p.call(json!({"op": "login", "server": url, "email": "trainer@example.org", "password": "falsch"}));
    assert_eq!(r.error, Sentinel::InvalidCredentials.text());
    let r = p.call(json!({"op": "login", "server": url, "email": "trainer@example.org", "password": "geheim"}));
    assert!(r.ok, "{r:?}");
    let r = p.call(json!({"op": "games"}));
    #[derive(serde::Deserialize)]
    struct Games {
        games: Vec<GameEntry>,
    }
    let games: Games = data(&r);
    let g = &games.games;
    assert!(g.len() == 2 && g[0].home == "Heimverein 1" && g[0].team == "mB2" && g[0].half_minutes == 25 && g[0].team_id == 9, "{r:?}");
    assert!(g[0].videos == 1 && g[0].videos_ready == 1 && g[1].videos == 1, "{r:?}");
    assert!(g[0].analyses == 0 && g[1].analyses == 1, "{r:?}");
    let r = p.call(json!({"op": "teams"}));
    let teams: Vec<TeamEntry> = data(&r);
    assert!(teams.len() == 1 && teams[0].id == 9 && teams[0].age_class == "B-Jugend" && teams[0].half_minutes == 25, "teams {r:?}");

    let folder = tempfile::tempdir().unwrap();
    let fd = folder.path().to_string_lossy().into_owned();
    let r = p.call(json!({"op": "import", "game_id": 11, "folder": fd, "half_minutes": 25}));
    assert!(r.error.is_empty(), "{r:?}");
    let res: ImportResult = data(&r);
    assert!(res.has_report && res.videos.len() == 1 && res.dir.ends_with("/2026-09-20-heimverein-1-gastverein"), "{res:?}");
    let m = hb_events::load_match(&res.dir).unwrap();
    assert!(m.events.len() == 18 && m.half_minutes == 25 && m.home == "Heimverein 1", "{m:?}");
    let mf = hb_events::read_match_file(&res.dir).unwrap();
    assert!(
        mf.date == "2026-09-20"
            && mf.team == "mB2"
            && mf.source.as_ref().unwrap().teamwerk.as_ref().unwrap().game_id == 11
            && mf.lineup.as_ref().unwrap()["heim"].len() == 13
            && mf.roster.as_ref().unwrap()["gast"].as_ref().unwrap().len() == 13,
        "{mf:?}"
    );
    // hand corrections survive a second import without report
    fs::write(Path::new(&res.dir).join("scene_edits.json"), "[]").unwrap();
    f.no_report.store(true, Ordering::SeqCst);
    let r = p.call(json!({"op": "import", "game_id": 11, "folder": fd, "half_minutes": 25}));
    let res: ImportResult = data(&r);
    assert!(r.error.is_empty() && !res.has_report, "{r:?}");
    assert!(Path::new(&res.dir).join("scene_edits.json").exists(), "scene_edits.json lost");
    assert_eq!(hb_events::load_match(&res.dir).unwrap().events.len(), 18, "events.csv overwritten without report");

    let r = p.call(json!({"op": "download", "video_id": 1, "dir": res.dir}));
    assert!(r.error.is_empty(), "{r:?}");
    let st = hb_library::run_status(&res.dir).unwrap();
    assert!(st.state == "offen" && st.next.as_ref().unwrap().name == "keyframes", "{st:?}");
    // local game without login state needed, squad from TeamWERK
    let r = p.call(json!({"op": "new", "folder": fd, "home": "Heimteam", "guest": "Trainingsgegner",
        "date": "2026-10-05", "team_id": 9, "side": "heim"}));
    assert!(r.error.is_empty(), "{r:?}");
    let nd = format!("{fd}/2026-10-05-heimteam-trainingsgegner");
    let mf = hb_events::read_match_file(&nd).unwrap();
    assert!(mf.lineup.as_ref().unwrap()["heim"].len() == 3 && mf.source.is_none(), "{mf:?}");
    let r = p.call(json!({"op": "new", "folder": fd, "home": "Heimteam", "guest": "Trainingsgegner", "date": "2026-10-05"}));
    assert!(r.error.contains("schon"), "duplicate: {r:?}");
    let r = p.call(json!({"op": "set_video", "dir": nd, "video": format!("{}/video.mp4", res.dir)}));
    assert!(r.error.is_empty(), "{r:?}");
    assert_eq!(hb_library::run_status(&nd).unwrap().state, "offen");
    p.call(json!({"op": "logout"}));
    assert!(p.call(json!({"op": "games"})).expired, "after logout");
    p.tx = None; // close stdin
    done.join().unwrap().unwrap();
    assert!(!p.raw.contains("geheim"), "password in output");
}

#[test]
fn analysis_upload_and_download() {
    let f = Arc::new(FakeServer::default());
    let (c, _) = new_test(&f);
    login(&c);
    let nc = no_cancel();
    assert_eq!(c.analysis_meta(1, &nc).unwrap(), None, "no analysis yet");
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("a.zip").to_string_lossy().into_owned();
    let body: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
    fs::write(&src, &body).unwrap();
    // the token ran out: refresh once, the file goes again from the start
    f.token.fetch_add(1, Ordering::SeqCst);
    let mut last = 0;
    let m = c.upload_analysis(1, &src, &mut |n| last = n, &nc).unwrap();
    assert_eq!((m.sha256.as_str(), m.size_bytes, last), ("srv", 200_000, 200_000));
    assert_eq!(f.refreshes.load(Ordering::SeqCst), 1);
    assert_eq!(f.analysis.lock().unwrap().as_deref(), Some(body.as_slice()), "body");
    assert_eq!(*f.put_type.lock().unwrap(), "application/zip");
    assert_eq!(
        c.analysis_meta(1, &nc).unwrap().unwrap().uploaded_by_name,
        "Max Mustermann"
    );
    let dst = dir.path().join("b.zip").to_string_lossy().into_owned();
    c.download_analysis(1, &dst, &mut |_| {}, &nc).unwrap();
    assert_eq!(fs::read(&dst).unwrap(), body);
    assert!(!Path::new(&format!("{dst}.part")).exists());
    let e = c.upload_analysis(2, &src, &mut |_| {}, &nc).unwrap_err();
    assert!(e.msg.contains("noch nicht fertig verarbeitet"), "{e}");
    // refused before the body was read: the reason, not the broken transfer
    let big = dir.path().join("big.zip").to_string_lossy().into_owned();
    fs::write(&big, vec![7u8; 4 << 20]).unwrap();
    let e = c.upload_analysis(5, &big, &mut |_| {}, &nc).unwrap_err();
    assert_eq!(e.msg, "Analyse ablegen: keine Berechtigung");
    assert!(
        c.download_analysis(9, &dst, &mut |_| {}, &nc)
            .unwrap_err()
            .is(Sentinel::NotFound)
    );
}

#[test]
fn serve_analysis() {
    let f = Arc::new(FakeServer {
        video_bytes: b"MP4DATA".to_vec(),
        ..Default::default()
    });
    let (_, url) = new_test(&f);
    let (in_tx, in_rx) = channel();
    let (out_tx, out_rx) = channel();
    let probe: Probe = Arc::new(|_: &str| {
        Ok(hb_rundir::VideoInfo {
            width: 1920,
            height: 1080,
            frame_count: 100,
            fps: 25.0,
            ..Default::default()
        })
    });
    let done = std::thread::spawn(move || {
        serve(
            ChanReader {
                rx: in_rx,
                buf: vec![],
                pos: 0,
            },
            ChanWriter(out_tx),
            probe,
        )
    });
    let mut p = PipeClient {
        tx: Some(in_tx),
        out: ChanReader {
            rx: out_rx,
            buf: vec![],
            pos: 0,
        },
        raw: String::new(),
        id: 0,
    };
    assert!(
        p.call(json!({"op": "login", "server": url, "email": "trainer@example.org", "password": "geheim"}))
            .ok
    );
    let folder = tempfile::tempdir().unwrap();
    let fd = folder.path().to_string_lossy().into_owned();
    let res: ImportResult = data(&p.call(json!({"op": "import", "game_id": 11, "folder": fd, "half_minutes": 25})));
    let dir = res.dir.clone();
    // the downloaded video is the one the analysis belongs to
    assert!(
        p.call(json!({"op": "download", "video_id": 1, "dir": dir}))
            .error
            .is_empty()
    );
    let src = |d: &str| hb_events::read_match_file(d).unwrap().source.unwrap().teamwerk.unwrap();
    assert_eq!(src(&dir).video_id, 1);

    let r = p.call(json!({"op": "analysis_status", "dir": dir}));
    let st: AnalysisStatus = data(&r);
    assert!(!st.ready && st.video_id == 1 && st.remote.is_none(), "{r:?}");
    assert!(
        p.call(json!({"op": "analysis_upload", "dir": dir, "video_id": 1}))
            .error
            .contains("unvollständig")
    );

    fs::write(Path::new(&dir).join("scenes.json"), "[]").unwrap();
    fs::write(Path::new(&dir).join("tracks.csv"), "frame,track\n1,1\n").unwrap();
    let r = p.call(json!({"op": "analysis_upload", "dir": dir, "video_id": 1}));
    assert!(r.ok, "{r:?}");
    assert!(
        !Path::new(&dir).join(".teamwerk-analyse.zip").exists(),
        "archive left behind"
    );
    let zip = f.analysis.lock().unwrap().clone().unwrap();
    assert!(!String::from_utf8_lossy(&zip).contains("Spieler"), "names went out");
    let st: AnalysisStatus = data(&p.call(json!({"op": "analysis_status", "dir": dir})));
    assert!(
        st.ready && st.remote.is_some() && st.local_sha256 == "srv" && !st.changed,
        "{st:?}"
    );
    // a later change here
    let tracks = Path::new(&dir).join("tracks.csv");
    fs::write(&tracks, "frame,track\n1,2\n").unwrap();
    fs::File::options()
        .write(true)
        .open(&tracks)
        .unwrap()
        .set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(30))
        .unwrap();
    let st: AnalysisStatus = data(&p.call(json!({"op": "analysis_status", "dir": dir})));
    assert!(st.changed, "{st:?}");

    // load it again: the stored analysis comes back, the names from the import stay
    let r = p.call(json!({"op": "analysis_download", "dir": dir, "video_id": 1}));
    assert!(r.ok, "{r:?}");
    assert_eq!(fs::read_to_string(&tracks).unwrap(), "frame,track\n1,1\n");
    let mf = hb_events::read_match_file(&dir).unwrap();
    assert_eq!(mf.lineup.as_ref().unwrap()["heim"].len(), 13, "names lost");
    assert_eq!(src(&dir).analysis_sha256.len(), 64);
    let st: AnalysisStatus = data(&p.call(json!({"op": "analysis_status", "dir": dir})));
    assert!(!st.changed, "{st:?}");

    // a local game has no TeamWERK side
    let r = p.call(json!({"op": "new", "folder": fd, "home": "A", "guest": "B", "date": "2026-10-05"}));
    assert!(r.error.is_empty(), "{r:?}");
    let r = p.call(json!({"op": "analysis_status", "dir": format!("{fd}/2026-10-05-a-b")}));
    assert!(r.error.contains("nicht aus TeamWERK"), "{r:?}");
    p.tx = None;
    done.join().unwrap().unwrap();
}

#[test]
fn bad_request_lines_like_go() {
    let err = |l: &str| {
        let e = serde_json::from_slice::<Request>(l.as_bytes()).unwrap_err();
        serve::json_err(l.as_bytes(), &e)
    };
    assert_eq!(err("kein json"), "invalid character 'k' looking for beginning of value");
    assert_eq!(err(""), "unexpected end of JSON input");
    assert_eq!(err("  "), "unexpected end of JSON input");
    // a whole session over the pipe: bad lines answer with id 0, the session goes on
    let (out_tx, out_rx) = channel();
    let input = std::io::Cursor::new(b"kein json\r\n{\"id\":3,\"op\":\"games\"}".to_vec());
    serve(input, ChanWriter(out_tx), Arc::new(|_: &str| Ok(Default::default()))).unwrap();
    let out: String = out_rx.iter().map(|b| String::from_utf8(b).unwrap()).collect();
    assert_eq!(
        out,
        "{\"id\":0,\"error\":\"ungültige Anfrage: invalid character 'k' looking for beginning of value\"}\n\
         {\"id\":3,\"error\":\"Sitzung abgelaufen, bitte erneut anmelden\",\"expired\":true}\n"
    );
}

/// change video-parts: the TeamWERK video of each part of a game made from local files, by length.
#[test]
fn parts_find_their_videos_by_length() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path().to_str().unwrap();
    let list = t.path().join("parts.ffconcat");
    std::fs::write(
        &list,
        "ffconcat version 1.0\nfile '/v/a.mp4'\ninpoint 0\nduration 1500.08\n# frames 37502\nfile '/v/b.mp4'\ninpoint 0\nduration 1200.0\n# frames 30000\n",
    )
    .unwrap();
    std::fs::write(
        t.path().join("run.json"),
        format!(r#"{{"format_version":1,"video":{{"path":"{}","frame_count":67502,"fps":25}}}}"#, list.display()),
    )
    .unwrap();
    let v = |id: i64, d: i64| crate::api::Video { id, duration_sec: Some(d), status: "ready".into(), ..Default::default() };
    assert_eq!(crate::serve::match_parts(d, &[v(7, 1200), v(5, 1501)]).unwrap(), vec![5, 7]);
    let e = crate::serve::match_parts(d, &[v(5, 1501)]).unwrap_err();
    assert!(e.msg.contains("Teil 2"), "{}", e.msg);
    let e = crate::serve::match_parts(d, &[v(5, 1501), v(6, 1499), v(7, 1200)]).unwrap_err();
    assert!(e.msg.contains("mehrere"), "{}", e.msg);
}

// ---------------------------------------------------------------------------------------------
// change remember-login: refresh token in the vault

const EMAIL: &str = "trainer@example.org";

fn vault_client(url: &str, v: &Arc<MemVault>) -> Client {
    let c = Client::new(url).unwrap();
    c.set_vault(v.clone(), account(url, EMAIL));
    c
}

fn saved(v: &MemVault, url: &str) -> Option<String> {
    v.get(&account(url, EMAIL)).unwrap()
}

#[test]
fn vault_follows_every_swap() {
    let f = Arc::new(FakeServer::default());
    let (_, url) = new_test(&f);
    let v = Arc::new(MemVault::default());
    let nc = no_cancel();
    let c1 = vault_client(&url, &v);
    c1.login(EMAIL, "geheim", &nc).unwrap();
    assert_eq!(saved(&v, &url).as_deref(), Some("r1"), "after login");
    f.token.fetch_add(1, Ordering::SeqCst);
    c1.active_season(&nc).unwrap();
    assert_eq!(saved(&v, &url).as_deref(), Some("r2"), "after refresh");

    // a second process (a restart) signs in with the saved token, no password
    let c2 = vault_client(&url, &v);
    c2.resume(&nc).unwrap();
    assert!(c2.logged_in());
    assert_eq!(saved(&v, &url).as_deref(), Some("r3"));
    assert_eq!(f.logins.load(Ordering::SeqCst), 1, "resume must not log in");

    // the first still holds r2 (used up): it takes r3 from the vault instead of reusing r2
    f.token.fetch_add(1, Ordering::SeqCst);
    c1.active_season(&nc).unwrap();
    f.token.fetch_add(1, Ordering::SeqCst);
    c2.active_season(&nc).unwrap();
    assert_eq!(f.reuse_kills.load(Ordering::SeqCst), 0, "a used token went to the server");
    assert_eq!(saved(&v, &url).as_deref(), Some("r5"));
    assert!(c1.vault_error().is_none());
}

#[test]
fn vault_without_entry_or_with_dead_token() {
    let f = Arc::new(FakeServer::default());
    let (_, url) = new_test(&f);
    let v = Arc::new(MemVault::default());
    let nc = no_cancel();
    let e = vault_client(&url, &v).resume(&nc).unwrap_err();
    assert!(e.is(Sentinel::SessionExpired) && e.msg.is_empty(), "no entry: {e:?}");

    let c = vault_client(&url, &v);
    c.login(EMAIL, "geheim", &nc).unwrap();
    f.refresh_dead.store(true, Ordering::SeqCst);
    let e = vault_client(&url, &v).resume(&nc).unwrap_err();
    assert!(e.is(Sentinel::SessionExpired), "{e:?}");
    assert_eq!(saved(&v, &url), None, "a refused token stays saved");

    // server unreachable: the entry stays
    let dead = "http://127.0.0.1:1";
    v.set(&account(dead, EMAIL), "r9").unwrap();
    let e = vault_client(dead, &v).resume(&nc).unwrap_err();
    assert!(!e.is(Sentinel::SessionExpired), "{e:?}");
    assert_eq!(saved(&v, dead).as_deref(), Some("r9"));
}

#[test]
fn vault_logout_deletes() {
    let f = Arc::new(FakeServer::default());
    let (_, url) = new_test(&f);
    let v = Arc::new(MemVault::default());
    let c = vault_client(&url, &v);
    c.login(EMAIL, "geheim", &no_cancel()).unwrap();
    assert!(saved(&v, &url).is_some());
    c.logout();
    assert_eq!(saved(&v, &url), None);
}

/// A vault that fails like a denied keychain.
struct Denied;

impl Vault for Denied {
    fn get(&self, _: &str) -> VaultResult<Option<String>> {
        Err(VaultError::Failed("verweigert".into()))
    }
    fn set(&self, _: &str, _: &str) -> VaultResult<()> {
        Err(VaultError::Failed("verweigert".into()))
    }
    fn delete(&self, _: &str) -> VaultResult<()> {
        Err(VaultError::Failed("verweigert".into()))
    }
}

fn pipe(vault: Arc<dyn Vault>) -> PipeClient {
    let (in_tx, in_rx) = channel();
    let (out_tx, out_rx) = channel();
    let probe: Probe = Arc::new(|_: &str| Ok(Default::default()));
    let parts: ProbeParts = Arc::new(|_: &[String]| Err(anyhow::anyhow!("nein")));
    std::thread::spawn(move || {
        serve_vault(ChanReader { rx: in_rx, buf: vec![], pos: 0 }, ChanWriter(out_tx), probe, parts, vault)
    });
    PipeClient { tx: Some(in_tx), out: ChanReader { rx: out_rx, buf: vec![], pos: 0 }, raw: String::new(), id: 0 }
}

#[test]
fn serve_remember_resume_logout() {
    let f = Arc::new(FakeServer::default());
    let (_, url) = new_test(&f);
    let v = Arc::new(MemVault::default());
    let login = |p: &mut PipeClient, remember: bool| {
        p.call(json!({"op": "login", "server": url, "email": EMAIL, "password": "geheim", "remember": remember}))
    };
    let mut p = pipe(v.clone());
    let r = login(&mut p, true);
    assert!(r.ok && r.data.as_ref().unwrap()["remembered"] == json!(true), "{r:?}");
    assert!(saved(&v, &url).is_some());
    // the token never goes over the pipe
    assert!(!p.raw.contains("\"r1\"") && !p.raw.contains("refresh_token"), "{}", p.raw);

    // restart: resume without password
    let mut p2 = pipe(v.clone());
    let r = p2.call(json!({"op": "resume", "server": url, "email": EMAIL}));
    assert!(r.ok, "{r:?}");
    assert!(p2.call(json!({"op": "teams"})).ok);
    // logout deletes the entry, the next resume asks for the password (no message)
    assert!(p2.call(json!({"op": "logout"})).ok);
    assert_eq!(saved(&v, &url), None);
    let r = pipe(v.clone()).call(json!({"op": "resume", "server": url, "email": EMAIL}));
    assert!(!r.ok && r.expired && r.error.is_empty(), "{r:?}");

    // without the tick an earlier entry goes
    login(&mut p, true);
    assert!(saved(&v, &url).is_some());
    let r = login(&mut p, false);
    assert!(r.ok && r.data.as_ref().unwrap()["remembered"] == json!(false), "{r:?}");
    assert_eq!(saved(&v, &url), None);

    // no keychain or a denied one: signed in all the same, not remembered
    for vault in [Arc::new(NoVault) as Arc<dyn Vault>, Arc::new(Denied)] {
        let mut p = pipe(vault);
        let r = login(&mut p, true);
        assert!(r.ok && r.data.as_ref().unwrap()["remembered"] == json!(false), "{r:?}");
        assert!(p.call(json!({"op": "teams"})).ok);
        let r = p.call(json!({"op": "resume", "server": url, "email": EMAIL}));
        assert!(r.expired, "{r:?}");
    }
}
