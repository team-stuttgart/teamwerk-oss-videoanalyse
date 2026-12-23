use super::*;
use std::io::Write;
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

/// One request as the test server saw it.
#[derive(Debug, Clone)]
pub(crate) struct Req {
    pub method: String,
    pub path: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Req {
    fn header(&self, k: &str) -> Option<&str> {
        self.headers.iter().find(|(n, _)| n.eq_ignore_ascii_case(k)).map(|(_, v)| v.as_str())
    }
}

type Handler = dyn Fn(&Req) -> (u16, String) + Send + Sync;

fn read_req(s: &mut TcpStream) -> Option<Req> {
    let mut buf = Vec::new();
    let mut tmp = [0u8; 8192];
    let head_end = loop {
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i;
        }
        let n = s.read(&mut tmp).ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&tmp[..n]);
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).to_string();
    let mut lines = head.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let method = first.next()?.to_string();
    let path = first.next()?.to_string();
    let headers: Vec<(String, String)> =
        lines.filter_map(|l| l.split_once(':').map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))).collect();
    let len: usize = headers.iter().find(|(k, _)| k.eq_ignore_ascii_case("content-length")).and_then(|(_, v)| v.parse().ok()).unwrap_or(0);
    let mut body = buf[head_end + 4..].to_vec();
    while body.len() < len {
        let n = s.read(&mut tmp).ok()?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&tmp[..n]);
    }
    Some(Req { method, path, headers, body })
}

/// A local HTTP server (like httptest.NewServer); records every request.
pub(crate) fn serve(h: Box<Handler>) -> (String, Arc<Mutex<Vec<Req>>>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = l.local_addr().unwrap();
    let log = Arc::new(Mutex::new(Vec::new()));
    let log2 = log.clone();
    std::thread::spawn(move || {
        for s in l.incoming() {
            let Ok(mut s) = s else { continue };
            let Some(r) = read_req(&mut s) else { continue };
            let (code, body) = h(&r);
            log2.lock().unwrap().push(r);
            let head = format!("HTTP/1.1 {code} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
            let _ = s.write_all(head.as_bytes());
            let _ = s.write_all(body.as_bytes());
        }
    });
    (format!("http://{addr}"), log)
}

// the tests set MLXLAB_HOME for the whole process
static ENV: Mutex<()> = Mutex::new(());

/// Only an ai-connector on this computer.
#[test]
fn new_local_only() {
    for u in ["http://127.0.0.1:8499", "http://localhost:8499/", "http://[::1]:8499"] {
        if let Err(e) = Client::new(u, "") {
            panic!("{u}: {e}");
        }
    }
    for u in ["http://192.168.1.5:8499", "https://example.com", "127.0.0.1:8499", "ftp://127.0.0.1"] {
        assert!(Client::new(u, "").is_err(), "{u} accepted");
    }
}

/// A batch becomes one job; its result's images map back to the frames.
#[test]
fn job() {
    let polls = Mutex::new(0);
    let (url, log) = serve(Box::new(move |r| match (r.method.as_str(), r.path.as_str()) {
        ("POST", "/api/jobs") => (200, r#"{"id":"j1","state":"queued"}"#.into()),
        (_, "/api/jobs/j1") => {
            let mut p = polls.lock().unwrap();
            *p += 1;
            if *p < 2 {
                return (200, r#"{"state":"running"}"#.into());
            }
            (200, r#"{"state":"done","result":{"images":[{"image":1,"detections":[{"text":"ball","box":[1,2,3,4],"score":0.8}]},{"image":0,"detections":[]}]}}"#.into())
        }
        _ => (404, "404 page not found\n".into()),
    }));
    let c = Client::new(&url, "").unwrap();
    let batch = [Frame { idx: 10, t: 0.3, url: "/files/a.jpg".into() }, Frame { idx: 15, t: 0.5, url: "/files/b.jpg".into() }];
    let dets = c.job(&batch, "ball", 0.15).unwrap();
    assert!(dets.len() == 1 && dets[0].frame == 15 && dets[0].time_s == 0.5 && dets[0].x2 == 3.0 && dets[0].score == 0.8, "{dets:?}");
    let reqs = log.lock().unwrap();
    let got: serde_json::Value = serde_json::from_slice(&reqs[0].body).unwrap();
    assert!(got["model"] == DEFAULT_MODEL && got["images"][1].as_str().unwrap().contains("b.jpg"), "job request {got}");
    // byte-exact Go json.Marshal of the map (sorted keys)
    assert_eq!(
        String::from_utf8_lossy(&reqs[0].body),
        r#"{"images":["/files/a.jpg","/files/b.jpg"],"model":"sam3.1","params":{"maxBoxes":50,"threshold":0.15},"texts":["ball"]}"#
    );
    assert_eq!(reqs[0].header("Content-Type"), Some("application/json"));
    assert_eq!(reqs[0].header("Authorization"), None);
}

/// Error responses and failed jobs carry the server's text.
#[test]
fn job_errors() {
    let (url, _) = serve(Box::new(|r| match r.path.as_str() {
        "/api/jobs" => (200, r#"{"id":"a/b"}"#.into()),
        "/api/jobs/a%2Fb" => (200, r#"{"state":"failed","error":"kaputt"}"#.into()),
        _ => (404, "404 page not found\n".into()),
    }));
    let c = Client::new(&url, "m").unwrap();
    let b = [Frame { idx: 0, t: 0.0, url: "u".into() }];
    assert_eq!(c.job(&b, "ball", 0.5).unwrap_err().to_string(), "ai-connector: Job a/b failed: kaputt");
    let e = c.upload("f000000.jpg", b"x").unwrap_err();
    assert_eq!(e.to_string(), "ai-connector: POST /api/upload: 404 page not found");
    let (url, _) = serve(Box::new(|_| (200, r#"{"id":"j","state":"done","result":{"images":[{"image":3}]}}"#.into())));
    let c = Client::new(&url, "").unwrap();
    assert_eq!(c.job(&b, "ball", 0.5).unwrap_err().to_string(), "ai-connector: Ergebnis nennt Bild 3 von 1");
}

/// Uploads are multipart/form-data with one part "file" (Go mime/multipart).
#[test]
fn upload_multipart() {
    let (url, log) = serve(Box::new(|_| (200, r#"{"url":"/files/x.jpg"}"#.into())));
    let c = Client::new(&format!("{url}/"), "").unwrap();
    assert_eq!(c.base, url, "trailing slash trimmed");
    assert_eq!(c.upload("f000012.jpg", b"JPEGDATA").unwrap(), "/files/x.jpg");
    let r = log.lock().unwrap()[0].clone();
    let ct = r.header("Content-Type").unwrap();
    let boundary = ct.strip_prefix("multipart/form-data; boundary=").unwrap();
    assert_eq!(boundary.len(), 60);
    let want = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"f000012.jpg\"\r\nContent-Type: application/octet-stream\r\n\r\nJPEGDATA\r\n--{boundary}--\r\n"
    );
    assert_eq!(String::from_utf8_lossy(&r.body), want);
}

/// "local" reads address and token from the discovery file; the token goes with every
/// request and frames are sent inline.
#[test]
fn local_discovery() {
    let _g = ENV.lock().unwrap();
    let dir = tempfile::tempdir().unwrap();
    unsafe { std::env::set_var("MLXLAB_HOME", dir.path()) };
    let e = Client::new(LOCAL, "").err().unwrap();
    assert!(hb_usererr::is(&e));
    assert!(e.to_string().starts_with("kein ai-connector auf diesem Rechner ("), "{e}");
    std::fs::write(dir.path().join("local-ai.json"), "{}").unwrap();
    assert!(Client::new(LOCAL, "").err().unwrap().to_string().ends_with("local-ai.json: nicht lesbar"));
    let (url, log) = serve(Box::new(|_| (200, r#"{"id":"j","state":"done","result":{"images":[]}}"#.into())));
    std::fs::write(dir.path().join("local-ai.json"), format!(r#"{{"url":"{url}","token":"tok"}}"#)).unwrap();
    let c = Client::new(LOCAL, "").unwrap();
    unsafe { std::env::remove_var("MLXLAB_HOME") };
    assert!(c.inline && c.base == url);
    c.job(&[Frame { idx: 0, t: 0.0, url: "u".into() }], "ball", 0.5).unwrap();
    for r in log.lock().unwrap().iter() {
        assert_eq!(r.header("Authorization"), Some("Bearer tok"), "{} {}", r.method, r.path);
    }
}

#[test]
fn helpers() {
    assert_eq!(path_escape("a b/c;d,e?f$&+=:@~"), "a%20b%2Fc%3Bd%2Ce%3Ff$&+=:@~");
    assert!(loopback("127.0.0.2") && loopback("::ffff:127.0.0.1") && !loopback("LOCALHOST") && !loopback("10.0.0.1"));
    assert!(Client::new("http://localhost:abc", "").is_err());
    // Deliberately stricter than Go: user info is rejected (parser differentials, see below).
    assert!(Client::new("http://user@127.0.0.1:1/x", "").is_err());
    assert!(Client::new("http://", "").is_err());
}

/// Detect: frames from, every step-th, up to to; batches become jobs; inline frames are
/// JPEG data URLs of the frame.
#[cfg(target_os = "macos")]
#[test]
fn detect_video() {
    let dir = tempfile::tempdir().unwrap();
    let video = dir.path().join("v.mp4").display().to_string();
    let mut w = hb_video::Writer::new(&video, 64, 48, 25.0).unwrap();
    for i in 0..12u8 {
        let img = hb_cv::MatU8::filled(48, 64, 3, [(i * 20) as f64, 100.0, 200.0, 0.0]);
        w.write(&img).unwrap();
    }
    w.close().unwrap();
    let (url, log) = serve(Box::new(|r| {
        if r.path == "/api/jobs" {
            let v: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
            let n = v["images"].as_array().unwrap().len();
            return (200, format!(r#"{{"id":"j{n}"}}"#));
        }
        // one detection on the last image of every job
        let n: usize = r.path.trim_start_matches("/api/jobs/j").parse().unwrap();
        (200, format!(r#"{{"state":"done","result":{{"images":[{{"image":{},"detections":[{{"box":[1,2,3,4],"score":0.9}}]}}]}}}}"#, n - 1))
    }));
    let mut c = Client::new(&url, "").unwrap();
    c.inline = true;
    c.batch = 2;
    let q = Query { video: video.clone(), from: 1, to: 9, step: 3, text: "ball".into(), threshold: 0.5, only: None };
    let mut got = Vec::new();
    c.detect(&q, &mut |d| {
        got.push(d.frame);
        Ok(())
    })
    .unwrap();
    // frames 1, 4, 7 → jobs [1,4] and [7]
    assert_eq!(got, vec![4, 7]);
    let reqs = log.lock().unwrap();
    let jobs: Vec<&Req> = reqs.iter().filter(|r| r.path == "/api/jobs").collect();
    assert_eq!(jobs.len(), 2);
    let v: serde_json::Value = serde_json::from_slice(&jobs[0].body).unwrap();
    let img = v["images"][0].as_str().unwrap();
    let b64 = img.strip_prefix("data:image/jpeg;base64,").unwrap();
    let jpg = base64::engine::general_purpose::STANDARD.decode(b64).unwrap();
    assert_eq!(&jpg[..3], &[0xFF, 0xD8, 0xFF]);
}

/// Addresses on which a Go-style parser and ureq's WHATWG parser could disagree about the
/// host must be rejected: frames (minors) must never leave this computer.
#[test]
fn rejects_parser_differentials() {
    for bad in [
        "http://127.0.0.1\\@evil.example/",
        "http://evil.example\\@127.0.0.1/",
        "http://user@127.0.0.1:8499",
        "http://127.0.0.1:8499@evil.example",
        "http://127.0.0.1 .evil.example",
        "http://127.0.0.1%2f@evil.example",
        "http://evil.example#@127.0.0.1",
        "http://127.0.0.1.evil.example",
    ] {
        assert!(Client::new(bad, "").is_err(), "accepted {bad}");
    }
    assert!(Client::new("http://127.0.0.1:8499", "").is_ok());
    assert!(Client::new("http://localhost:8499/", "").is_ok());
    assert!(Client::new("http://[::1]:8499", "").is_ok());
}
