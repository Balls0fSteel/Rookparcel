//! The Web UI and WebAPI over loopback: a real session plus the server, driven by a raw HTTP
//! client. Login and logout, the failed-login ban, CSRF and Host checks, adding torrents
//! (multipart file, magnet), `torrents/info`, `sync/maindata` diffs by rid, stop / start,
//! categories, delete, preferences, and the connection handling (keep-alive, pipelining,
//! `Expect: 100-continue`, size limits). Then the native API: the WebSocket upgrade and
//! frames with a raw socket client, and the session protocol (`hello`, `view` / `rows`,
//! `tick` diffs, `idle`) against the real engine and the 10,000-torrent mock profile, and the
//! detail tabs (`detail` subscriptions: General, Trackers, Files, Pieces, Speed, Peers) plus
//! `sync/torrentPeers` through the shim, and the native commands (`POST /pa/...`: start /
//! pause / stop in the cells, queue moves, limits, labels, "all" under a filter, remove with
//! data, the two-step add with the file tree, a magnet, the session limits, CSRF).

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use rookparcel_core::bencode::Entry;
use rookparcel_core::crypto::Sha1;
use rookparcel_core::{MockConfig, Session, SessionParams, Settings};
use rookparcel_nox::webui::json::{self, Json};
use rookparcel_nox::webui::{Config, LoginNote, STATE_FILE, WebUi};

const PASS: &str = "s3cret-pass";

fn temp_dir(name: &str) -> PathBuf {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u8(1);
    let d =
        std::env::temp_dir().join(format!("nox-webui-{name}-{}-{}", std::process::id(), h.finish() as u32));
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A two-file torrent (no data on disk) and its info-hash.
fn torrent() -> (Vec<u8>, String) {
    torrent_with(None)
}

/// The same torrent with a tracker (another info-hash is not needed: the tracker is outside
/// the info dictionary).
fn torrent_with(tracker: Option<&str>) -> (Vec<u8>, String) {
    torrent_named("webui-test", tracker)
}

/// The two-file torrent under another name (so another info-hash).
fn torrent_named(name: &str, tracker: Option<&str>) -> (Vec<u8>, String) {
    torrent_built(name, tracker, false)
}

/// The two files' contents, one after the other (`a.bin` is the first 40,000 bytes).
fn torrent_data() -> Vec<u8> {
    (0..50_000usize).map(|i| (i * 7 % 251) as u8).collect()
}

/// The two-file torrent, BEP 27 private when `private`.
fn torrent_built(name: &str, tracker: Option<&str>, private: bool) -> (Vec<u8>, String) {
    let piece = 16 * 1024;
    let sizes = [("a.bin", 40_000usize), ("b.bin", 10_000)];
    let data = torrent_data();
    let pieces: Vec<u8> = data.chunks(piece).flat_map(|c| Sha1::digest(c).0).collect();
    let mut info = Entry::new_dict();
    let mut list = Entry::new_list();
    for (name, len) in sizes {
        let mut f = Entry::new_dict();
        *f.key("length") = Entry::Int(len as i64);
        *f.key("path") = Entry::List(vec![Entry::Bytes(name.as_bytes().to_vec())]);
        list.list_mut().push(f);
    }
    *info.key("files") = list;
    *info.key("name") = Entry::Bytes(name.as_bytes().to_vec());
    *info.key("piece length") = Entry::Int(piece as i64);
    *info.key("pieces") = Entry::Bytes(pieces);
    if private {
        *info.key("private") = Entry::Int(1);
    }
    let hash = Sha1::digest(&info.bencode()).to_hex();
    let mut t = Entry::new_dict();
    if let Some(url) = tracker {
        *t.key("announce") = Entry::Bytes(url.as_bytes().to_vec());
    }
    *t.key("info") = info;
    *t.key("comment") = Entry::Bytes(b"made for a test".to_vec());
    *t.key("created by") = Entry::Bytes(b"the test".to_vec());
    *t.key("creation date") = Entry::Int(951_782_400);
    (t.bencode(), hash)
}

struct Harness {
    web: Arc<WebUi>,
    addr: SocketAddr,
    stop: Arc<AtomicBool>,
    pump: Option<JoinHandle<()>>,
    session: Option<Session>,
    dir: PathBuf,
    /// The TCP addresses the engine reported listening on (`ListenSucceeded`).
    listen: Arc<std::sync::Mutex<Vec<SocketAddr>>>,
}

impl Harness {
    fn start(name: &str) -> Harness {
        Harness::start_in(temp_dir(name), Some(PASS))
    }

    fn settings() -> Settings {
        Settings {
            listen_interfaces: "127.0.0.1:0".into(),
            tick_interval: 100,
            aio_threads: 2,
            enable_dht: false,
            enable_lsd: false,
            enable_upnp: false,
            enable_natpmp: false,
            ..Settings::default()
        }
    }

    fn start_in(dir: PathBuf, password: Option<&str>) -> Harness {
        Harness::start_rooted(dir, password, Vec::new())
    }

    /// [`Harness::start_in`] with `--webui-save-root` folders.
    fn start_rooted(dir: PathBuf, password: Option<&str>, save_roots: Vec<PathBuf>) -> Harness {
        let settings = Harness::settings();
        let session = Session::start(SessionParams {
            settings: settings.clone(),
            state_dir: None,
            ..Default::default()
        })
        .unwrap();
        Harness::with_session(dir, password, settings, session, save_roots, 2)
    }

    /// [`Harness::start`] with a password hash this many PBKDF2 rounds deep, so a login takes
    /// a while.
    fn start_slow(name: &str, iterations: u32) -> Harness {
        let settings = Harness::settings();
        let session = Session::start(SessionParams {
            settings: settings.clone(),
            state_dir: None,
            ..Default::default()
        })
        .unwrap();
        Harness::with_session(temp_dir(name), Some(PASS), settings, session, Vec::new(), iterations)
    }

    /// A real session with `settings` that keeps its torrents in `dir/engine`, so a harness
    /// started again on `dir` restores them.
    fn start_with(dir: PathBuf, settings: Settings) -> Harness {
        let state_dir = Some(dir.join("engine"));
        let session =
            Session::start(SessionParams { settings: settings.clone(), state_dir, ..Default::default() })
                .unwrap();
        Harness::with_session(dir, Some(PASS), settings, session, Vec::new(), 2)
    }

    /// The simulated engine with `n` synthetic torrents, `active` of them force-started; the
    /// rest are queued seeds or stopped, and with `limits` at zero nothing auto-managed runs,
    /// so nothing changes after the first update.
    fn start_mock(name: &str, n: usize, active: f64, limits: i32) -> Harness {
        let settings = Settings {
            active_downloads: limits,
            active_seeds: limits,
            active_limit: limits,
            ..Harness::settings()
        };
        let config = MockConfig { initial_torrents: n, active_fraction: active, ..MockConfig::default() };
        let session = Session::start_mock(settings.clone(), config);
        Harness::with_session(temp_dir(name), Some(PASS), settings, session, Vec::new(), 2)
    }

    fn with_session(
        dir: PathBuf,
        password: Option<&str>,
        settings: Settings,
        session: Session,
        save_roots: Vec<PathBuf>,
        iterations: u32,
    ) -> Harness {
        Harness::with_config(dir, password, settings, session, save_roots, iterations, false)
    }

    /// `remote_run_program`: started with `--webui-remote-run-program` (D67).
    fn with_config(
        dir: PathBuf,
        password: Option<&str>,
        settings: Settings,
        session: Session,
        save_roots: Vec<PathBuf>,
        iterations: u32,
        remote_run_program: bool,
    ) -> Harness {
        let h = session.handle();
        let mut c = Config::new("127.0.0.1:0".parse().unwrap(), settings, dir.join("dl").to_string_lossy());
        c.password = password.map(str::to_owned);
        c.save_roots = save_roots;
        c.state_dir = Some(dir.join("state"));
        c.pbkdf2_iterations = iterations;
        c.remote_run_program = remote_run_program;
        // peer countries (D82) from the built-in table: a test never downloads DB-IP's
        c.geoip_demo = true;
        let web = Arc::new(WebUi::start(h.clone(), c).unwrap());
        let addr = web.local_addr();
        let stop = Arc::new(AtomicBool::new(false));
        let listen = Arc::new(std::sync::Mutex::new(Vec::new()));
        let pump = {
            let (web, stop, listen) = (web.clone(), stop.clone(), listen.clone());
            std::thread::spawn(move || {
                let mut alerts = Vec::new();
                while !stop.load(Ordering::SeqCst) {
                    h.post_torrent_updates();
                    h.post_session_stats();
                    std::thread::sleep(Duration::from_millis(50));
                    h.pop_alerts(&mut alerts);
                    for a in &alerts {
                        if let rookparcel_core::Alert::ListenSucceeded { address, protocol } = a {
                            if format!("{protocol:?}") == "Tcp" {
                                listen.lock().unwrap().push(*address);
                            }
                        }
                    }
                    web.on_alerts(&alerts);
                    alerts.clear();
                }
            })
        };
        Harness { web, addr, stop, pump: Some(pump), session: Some(session), dir, listen }
    }

    fn host(&self) -> String {
        self.addr.to_string()
    }

    fn login(&self) -> String {
        let r = self.req(
            "POST",
            "/api/v2/auth/login",
            &[],
            Body::Form(&format!("username=admin&password={PASS}")),
        );
        assert_eq!((r.status, r.text().as_str()), (200, "Ok."));
        let c = r.header("set-cookie").expect("a session cookie");
        assert!(c.contains("HttpOnly") && c.contains("SameSite=Strict"), "{c}");
        c.split(';').next().unwrap().to_owned()
    }

    fn req(&self, method: &str, path: &str, headers: &[(&str, &str)], body: Body<'_>) -> Resp {
        let mut s = TcpStream::connect(self.addr).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        s.write_all(&raw_request(&self.host(), method, path, headers, body, true)).unwrap();
        let mut out = Vec::new();
        s.read_to_end(&mut out).unwrap();
        parse_response(&out).0
    }

    fn get(&self, sid: &str, path: &str) -> Resp {
        self.req("GET", path, &[("Cookie", sid)], Body::None)
    }

    fn post(&self, sid: &str, path: &str, form: &str) -> Resp {
        self.req("POST", path, &[("Cookie", sid)], Body::Form(form))
    }

    /// A native command: a JSON body with the CSRF header and a same-origin `Origin`.
    fn pa(&self, sid: &str, path: &str, body: &str) -> Resp {
        let origin = format!("http://{}", self.host());
        self.req(
            "POST",
            path,
            &[("Cookie", sid), ("Origin", &origin), ("X-Requested-With", "Rookparcel")],
            Body::Json(body),
        )
    }

    /// A native upload (`/pa/add`, `/pa/torrent-info`): the torrent as the `torrent` part and
    /// the options JSON as the `options` part.
    fn pa_upload(&self, sid: &str, path: &str, options: &str, torrent: &[u8]) -> Resp {
        let (body, boundary) = multipart_named(&[("options", options)], "torrent", torrent);
        let origin = format!("http://{}", self.host());
        self.req(
            "POST",
            path,
            &[("Cookie", sid), ("Origin", &origin), ("X-Requested-With", "Rookparcel")],
            Body::Multipart(&body, boundary),
        )
    }

    fn maindata(&self, sid: &str, rid: i64) -> Json {
        let r = self.get(sid, &format!("/api/v2/sync/maindata?rid={rid}"));
        assert_eq!(r.status, 200);
        r.json()
    }

    /// Polls `torrents/info` until the torrent is gone.
    fn wait_for_gone(&self, sid: &str, hash: &str) {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let list = self.get(sid, &format!("/api/v2/torrents/info?hashes={hash}")).json();
            if matches!(&list, Json::Arr(v) if v.is_empty()) {
                return;
            }
            assert!(Instant::now() < deadline, "{hash} still listed: {}", list.to_json());
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// Polls `torrents/info` until `f` holds for the torrent.
    /// The port the engine listens on for TCP peers: the one it reported, not the one asked
    /// for (a configured port that is taken is moved past, `max_retry_port_bind`).
    fn listen_port(&self) -> u16 {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(a) = self.listen.lock().unwrap().first() {
                return a.port();
            }
            assert!(Instant::now() < deadline, "the engine never reported a TCP listen socket");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn wait_for(&self, sid: &str, hash: &str, what: &str, f: impl Fn(&Json) -> bool) -> Json {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let list = self.get(sid, &format!("/api/v2/torrents/info?hashes={hash}")).json();
            if let Json::Arr(v) = &list {
                if let Some(t) = v.first() {
                    if f(t) {
                        return t.clone();
                    }
                }
            }
            assert!(Instant::now() < deadline, "timed out waiting for {what}: {}", list.to_json());
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

impl Drop for Harness {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(p) = self.pump.take() {
            let _ = p.join();
        }
        if let Some(s) = self.session.take() {
            s.shutdown();
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

enum Body<'a> {
    None,
    Form(&'a str),
    Json(&'a str),
    Multipart(&'a [u8], &'a str),
}

fn raw_request(
    host: &str,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: Body<'_>,
    close: bool,
) -> Vec<u8> {
    let mut r = format!("{method} {path} HTTP/1.1\r\nHost: {host}\r\n");
    for (n, v) in headers {
        r.push_str(&format!("{n}: {v}\r\n"));
    }
    if close {
        r.push_str("Connection: close\r\n");
    }
    let body: &[u8] = match body {
        Body::None => b"",
        Body::Form(f) => {
            r.push_str("Content-Type: application/x-www-form-urlencoded\r\n");
            f.as_bytes()
        }
        Body::Json(j) => {
            r.push_str("Content-Type: application/json\r\n");
            j.as_bytes()
        }
        Body::Multipart(b, boundary) => {
            r.push_str(&format!("Content-Type: multipart/form-data; boundary={boundary}\r\n"));
            b
        }
    };
    r.push_str(&format!("Content-Length: {}\r\n\r\n", body.len()));
    let mut out = r.into_bytes();
    out.extend_from_slice(body);
    out
}

struct Resp {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Resp {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }

    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    fn json(&self) -> Json {
        json::parse(&self.text()).unwrap_or_else(|e| panic!("{e}: {}", self.text()))
    }
}

/// One response from the start of `buf`, and the bytes it took.
fn parse_response(buf: &[u8]) -> (Resp, usize) {
    let end = buf.windows(4).position(|w| w == b"\r\n\r\n").expect("a response head") + 4;
    let head = String::from_utf8_lossy(&buf[..end]).into_owned();
    let mut lines = head.split("\r\n");
    let status = lines.next().unwrap().split(' ').nth(1).unwrap().parse().unwrap();
    let headers: Vec<(String, String)> = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(n, v)| (n.trim().to_owned(), v.trim().to_owned()))
        .collect();
    let len: usize = headers
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case("content-length"))
        .map_or(0, |(_, v)| v.parse().unwrap());
    (Resp { status, headers, body: buf[end..end + len].to_vec() }, end + len)
}

fn multipart(fields: &[(&str, &str)], torrent: &[u8]) -> (Vec<u8>, &'static str) {
    multipart_named(fields, "torrents", torrent)
}

fn multipart_named(fields: &[(&str, &str)], file_part: &str, torrent: &[u8]) -> (Vec<u8>, &'static str) {
    let b = "----noxtestboundary";
    let mut out = Vec::new();
    for (n, v) in fields {
        out.extend_from_slice(
            format!("--{b}\r\nContent-Disposition: form-data; name=\"{n}\"\r\n\r\n{v}\r\n").as_bytes(),
        );
    }
    out.extend_from_slice(
        format!(
            "--{b}\r\nContent-Disposition: form-data; name=\"{file_part}\"; filename=\"t.torrent\"\r\n\
Content-Type: application/x-bittorrent\r\n\r\n"
        )
        .as_bytes(),
    );
    out.extend_from_slice(torrent);
    out.extend_from_slice(format!("\r\n--{b}--\r\n").as_bytes());
    (out, b)
}

fn s(v: Option<&Json>) -> &str {
    v.and_then(Json::as_str).unwrap_or("")
}

/// A text frame's payload as JSON.
fn parse_text(payload: Vec<u8>) -> Json {
    let text = String::from_utf8(payload).unwrap();
    json::parse(&text).unwrap_or_else(|e| panic!("{e}: {text}"))
}

/// Whether a text frame's payload is a `tick` message.
fn is_tick(payload: &[u8]) -> bool {
    std::str::from_utf8(payload)
        .ok()
        .and_then(|t| json::parse(t).ok())
        .is_some_and(|m| s(m.get("t")) == "tick")
}

#[test]
fn login_logout_and_versions() {
    let t = Harness::start("login");
    assert_eq!(t.req("GET", "/api/v2/app/version", &[], Body::None).status, 403);
    let bad = t.req("POST", "/api/v2/auth/login", &[], Body::Form("username=admin&password=wrong"));
    assert_eq!((bad.status, bad.text().as_str()), (200, "Fails."));
    assert!(bad.header("set-cookie").is_none());
    assert_eq!(t.req("GET", "/api/v2/auth/login?username=admin&password=x", &[], Body::None).status, 405);

    let sid = t.login();
    let v = t.get(&sid, "/api/v2/app/version");
    assert_eq!((v.status, v.text().as_str()), (200, "v5.0.0"));
    assert_eq!(v.header("x-frame-options"), Some("SAMEORIGIN"));
    assert_eq!(t.get(&sid, "/api/v2/app/webapiVersion").text(), "2.11.2");
    let b = t.get(&sid, "/api/v2/app/buildInfo").json();
    assert_eq!(s(b.get("libtorrent")), "2.0.11.0");
    assert!(b.get("bitness").and_then(Json::as_i64).is_some());
    assert!(t.get(&sid, "/api/v2/app/defaultSavePath").text().ends_with("dl"));
    assert_eq!(t.get(&sid, "/api/v2/nope").status, 404);
    // a state change by GET
    assert_eq!(t.get(&sid, "/api/v2/torrents/stop?hashes=all").status, 405);
    assert_eq!(t.req("PUT", "/api/v2/app/version", &[("Cookie", &sid)], Body::None).status, 405);
    // the page needs no login (it holds no data)
    let page = t.req("GET", "/", &[], Body::None);
    assert_eq!(page.status, 200);
    assert!(page.text().contains("<title>Rookparcel</title>"));
    assert!(page.header("content-security-policy").is_some());

    assert_eq!(t.post(&sid, "/api/v2/auth/logout", "").status, 200);
    assert_eq!(t.get(&sid, "/api/v2/app/version").status, 403);
    assert_eq!(t.get("SID=forged", "/api/v2/app/version").status, 403);
}

#[test]
fn static_files_have_their_headers_and_no_inline_code() {
    let t = Harness::start("static");
    let files = [
        ("/", "text/html; charset=UTF-8"),
        ("/style.css", "text/css; charset=UTF-8"),
        ("/app.js", "text/javascript; charset=UTF-8"),
        ("/lang.js", "text/javascript; charset=UTF-8"),
    ];
    let mut total = 0;
    for (path, content_type) in files {
        // no login needed: the files hold no data
        let r = t.req("GET", path, &[], Body::None);
        assert_eq!(r.status, 200, "{path}");
        assert_eq!(r.header("content-type"), Some(content_type), "{path}");
        assert_eq!(r.header("x-content-type-options"), Some("nosniff"), "{path}");
        assert_eq!(r.header("x-frame-options"), Some("SAMEORIGIN"), "{path}");
        assert_eq!(r.header("referrer-policy"), Some("no-referrer"), "{path}");
        assert_eq!(r.header("cache-control"), Some("no-cache"), "{path}");
        assert_eq!(
            r.headers.iter().filter(|(n, _)| n.eq_ignore_ascii_case("cache-control")).count(),
            1,
            "{path}: one Cache-Control"
        );
        let etag = r.header("etag").unwrap_or_else(|| panic!("{path}: no ETag")).to_owned();
        assert!(etag.starts_with('"') && etag.ends_with('"') && etag.len() > 10, "{path}: {etag}");
        assert!(!r.body.is_empty());
        // the string table has a budget of its own
        if path == "/lang.js" {
            assert!(r.body.len() < 96 * 1024, "lang.js is {} bytes", r.body.len());
        } else {
            // counted without carriage returns, so a Windows checkout (CRLF) measures what a
            // Unix one does
            total += r.body.iter().filter(|&&b| b != b'\r').count();
        }
        // the browser's revalidation
        let again = t.req("GET", path, &[("If-None-Match", &etag)], Body::None);
        assert_eq!(again.status, 304, "{path}");
        assert!(again.body.is_empty(), "{path}");
        assert_eq!(again.header("etag"), Some(etag.as_str()), "{path}");
        let other = t.req("GET", path, &[("If-None-Match", "\"nope\", W/\"x\"")], Body::None);
        assert_eq!(other.status, 200, "{path}");
        // HEAD: the same head (Content-Length of the body included) and nothing after it
        let mut s = TcpStream::connect(t.addr).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        s.write_all(&raw_request(&t.host(), "HEAD", path, &[], Body::None, true)).unwrap();
        let mut out = Vec::new();
        s.read_to_end(&mut out).unwrap();
        let text = String::from_utf8_lossy(&out);
        assert!(text.starts_with("HTTP/1.1 200 OK\r\n"), "{path}: {text}");
        assert!(text.ends_with("\r\n\r\n"), "{path}: a body after a HEAD");
        assert!(text.contains(&format!("ETag: {etag}\r\n")), "{path}: {text}");
        assert!(text.contains(&format!("Content-Length: {}\r\n", r.body.len())), "{path}: {text}");
        assert_eq!(t.req("POST", path, &[], Body::Form("")).status, 405, "{path}");
    }
    // 200 KB until the torrent search's panel (2026-10-30), 220 KB until the search helper's
    // dialogs (D51, 2026-11-04); 236 KB confirmed by the owner 2026-11-04, until the Files
    // tab's folder tree (D62); 500 KB set by the owner 2026-11-07 (browsers cache the files,
    // so a reload does not fetch them again)
    assert!(total < 500 * 1024, "the three files are {total} bytes; the budget is 500 KB");
    let page = t.req("GET", "/", &[], Body::None);
    let csp = page.header("content-security-policy").expect("a CSP on the page");
    assert!(csp.starts_with("default-src 'self'") && !csp.contains("unsafe"), "{csp}");
    assert_eq!(t.req("GET", "/index.html", &[], Body::None).header("etag"), page.header("etag"));
    for other in ["/style.css", "/app.js", "/lang.js"] {
        assert!(t.req("GET", other, &[], Body::None).header("content-security-policy").is_none(), "{other}");
    }
    // the HTML: no inline script or style anywhere, and only our own files referenced
    let html = page.text();
    assert!(html.contains("<title>Rookparcel</title>"));
    let lower = html.to_ascii_lowercase();
    assert!(!lower.contains("<style"), "an inline <style> element");
    assert!(!lower.contains(" style=\""), "an inline style attribute");
    assert!(!lower.contains("javascript:"), "a javascript: URL");
    for (at, _) in lower.match_indices("<script") {
        let tag = &lower[at..at + lower[at..].find('>').unwrap()];
        assert!(
            tag.contains("src=\"app.js\"") || tag.contains("src=\"lang.js\""),
            "an inline <script>: {tag}"
        );
        assert!(lower[at..].trim_start_matches(tag).starts_with("></script>"), "a <script> with content");
    }
    for (at, _) in lower.match_indices(" on") {
        // onclick="..." and friends
        let rest = &lower[at + 3..];
        let name: String = rest.chars().take_while(|c| c.is_ascii_alphabetic()).collect();
        assert!(!rest[name.len()..].starts_with("=\""), "an inline event handler on{name}");
    }
    assert!(lower.contains("<link rel=\"stylesheet\" href=\"style.css\">"));
    assert!(
        !lower.contains("http://") && !lower.contains("https://"),
        "the page loads nothing from elsewhere"
    );
}

#[test]
fn failed_logins_get_the_address_banned() {
    let t = Harness::start("ban");
    for _ in 0..5 {
        let r = t.req("POST", "/api/v2/auth/login", &[], Body::Form("username=admin&password=nope"));
        assert_eq!(r.text(), "Fails.");
    }
    let r = t.req("POST", "/api/v2/auth/login", &[], Body::Form(&format!("username=admin&password={PASS}")));
    assert_eq!(r.status, 403);
    assert!(r.text().contains("banned"));
    assert_eq!(t.req("GET", "/api/v2/app/version", &[], Body::None).status, 403);

    // SEC-04: a banned address is answered at once, before it sends a request, so it holds a
    // slot only for the lingering close (before, it waited up to 20 s for a head)
    let mut s = TcpStream::connect(t.addr).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let start = Instant::now();
    let mut answer = String::new();
    s.read_to_string(&mut answer).expect("answered and closed without a request");
    assert!(answer.starts_with("HTTP/1.1 403 ") && answer.contains("banned"), "{answer}");
    assert!(start.elapsed() < Duration::from_secs(4), "{:?}", start.elapsed());
}

#[test]
fn csrf_and_host_header_checks() {
    let t = Harness::start("csrf");
    let sid = t.login();
    let host = t.host();
    let origin = format!("http://{host}");
    let ok = t.req("GET", "/api/v2/app/version", &[("Cookie", &sid), ("Origin", &origin)], Body::None);
    assert_eq!(ok.status, 200);
    let referer = format!("http://{host}/index.html");
    assert_eq!(
        t.req("GET", "/api/v2/app/version", &[("Cookie", &sid), ("Referer", &referer)], Body::None).status,
        200
    );
    for (n, v) in
        [("Origin", "http://evil.example"), ("Referer", "http://evil.example/x"), ("Origin", "null")]
    {
        let r = t.req("POST", "/api/v2/torrents/stop", &[("Cookie", &sid), (n, v)], Body::Form("hashes=all"));
        assert_eq!(r.status, 401, "{n}: {v}");
    }
    // a cross-site login attempt is refused too
    let r = t.req(
        "POST",
        "/api/v2/auth/login",
        &[("Origin", "http://evil.example")],
        Body::Form(&format!("username=admin&password={PASS}")),
    );
    assert_eq!(r.status, 401);

    // DNS rebinding: a request for another host name
    let mut s = TcpStream::connect(t.addr).unwrap();
    s.write_all(
        format!("GET /api/v2/app/version HTTP/1.1\r\nHost: rebind.example:{}\r\nCookie: {sid}\r\nConnection: close\r\n\r\n", t.addr.port())
            .as_bytes(),
    )
    .unwrap();
    let mut out = Vec::new();
    s.read_to_end(&mut out).unwrap();
    let refused = parse_response(&out).0;
    assert_eq!(refused.status, 400);
    // the answer says where to allow the name (an *arr in Docker names its client by host name)
    assert!(refused.text().contains("Server domains (webui.domain_list)"), "{}", refused.text());
    assert!(!refused.text().contains("rebind"), "the refused name is not echoed");

    // ... accepted once the name is in the domain list
    let prefs = format!(r#"{{"web_ui_domain_list":"*.example","web_ui_current_password":"{PASS}"}}"#);
    assert_eq!(t.post(&sid, "/api/v2/app/setPreferences", &format!("json={}", enc(&prefs))).status, 200);
    let mut s = TcpStream::connect(t.addr).unwrap();
    s.write_all(
        format!("GET /api/v2/app/version HTTP/1.1\r\nHost: rebind.example:{}\r\nCookie: {sid}\r\nConnection: close\r\n\r\n", t.addr.port())
            .as_bytes(),
    )
    .unwrap();
    let mut out = Vec::new();
    s.read_to_end(&mut out).unwrap();
    assert_eq!(parse_response(&out).0.status, 200);
}

fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}

#[test]
fn torrent_lifecycle_and_maindata_diffs() {
    let t = Harness::start("lifecycle");
    let sid = t.login();
    let (bytes, hash) = torrent();

    // rid 0: a full update with no torrents yet
    let d = t.maindata(&sid, 0);
    assert_eq!(d.get("full_update"), Some(&Json::Bool(true)));
    let rid = d.get("rid").and_then(Json::as_i64).unwrap();
    assert_eq!(d.get("torrents").map(|v| v.entries().len()), Some(0));
    assert!(d.get("server_state").and_then(|s| s.get("connection_status")).is_some());
    // qBittorrent's all-time fields: numbers and two strings, in server_state only
    let state = d.get("server_state").unwrap();
    for name in ["alltime_dl", "alltime_ul", "total_wasted_session"] {
        assert!(state.get(name).and_then(Json::as_i64).is_some(), "{name}: {state:?}");
    }
    // a new session has no ratio yet
    assert_eq!(s(state.get("global_ratio")), "-");
    assert_eq!(s(state.get("read_cache_hits")), "0");
    let info = t.get(&sid, "/api/v2/transfer/info").json();
    assert!(info.get("dl_info_data").is_some());
    for name in ["alltime_dl", "alltime_ul", "global_ratio", "total_wasted_session", "read_cache_hits"] {
        assert!(info.get(name).is_none(), "{name}: {info:?}");
    }
    assert_eq!(d.get("tags"), Some(&Json::Arr(vec![])));

    assert_eq!(
        t.post(&sid, "/api/v2/torrents/createCategory", "category=tv&savePath=%2Fsrv%2Ftv").status,
        200
    );
    assert_eq!(t.post(&sid, "/api/v2/torrents/createCategory", "category=tv").status, 409);
    assert_eq!(t.post(&sid, "/api/v2/torrents/createCategory", "category=").status, 400);

    let (body, boundary) = multipart(&[("category", "tv"), ("paused", "false")], &bytes);
    let r = t.req("POST", "/api/v2/torrents/add", &[("Cookie", &sid)], Body::Multipart(&body, boundary));
    assert_eq!((r.status, r.text().as_str()), (200, "Ok."));

    let info = t.wait_for(&sid, &hash, "the added torrent", |x| s(x.get("name")) == "webui-test");
    assert_eq!(s(info.get("category")), "tv");
    assert_eq!(info.get("total_size").and_then(Json::as_i64), Some(50_000));
    assert!(!s(info.get("state")).starts_with("paused"), "{}", info.to_json());

    // the diff since `rid`: the new torrent in full, the new category, no full_update
    let d = t.maindata(&sid, rid);
    assert_eq!(d.get("full_update"), None, "{}", d.to_json());
    let rid2 = d.get("rid").and_then(Json::as_i64).unwrap();
    assert!(rid2 > rid);
    let full = d.get("torrents").and_then(|m| m.get(&hash)).expect("the torrent");
    assert!(full.entries().len() > 40, "{}", full.to_json());
    assert_eq!(s(d.get("categories").and_then(|c| c.get("tv")).and_then(|c| c.get("savePath"))), "/srv/tv");

    // unchanged since: nothing about it, or only changed fields
    let d = t.maindata(&sid, rid2);
    let rid3 = d.get("rid").and_then(Json::as_i64).unwrap();
    if let Some(o) = d.get("torrents").and_then(|m| m.get(&hash)) {
        assert!(o.entries().len() < 10 && o.get("name").is_none(), "{}", o.to_json());
    }
    // a stale rid gets a full update
    let d = t.maindata(&sid, rid);
    assert_eq!(d.get("full_update"), Some(&Json::Bool(true)));
    let mut rid = d.get("rid").and_then(Json::as_i64).unwrap();
    assert!(rid > rid3);

    // per-torrent detail endpoints
    let p = t.get(&sid, &format!("/api/v2/torrents/properties?hash={hash}")).json();
    assert_eq!(s(p.get("comment")), "made for a test");
    assert_eq!(p.get("piece_size").and_then(Json::as_i64), Some(16 * 1024));
    assert_eq!(p.get("pieces_num").and_then(Json::as_i64), Some(4));
    assert_eq!(t.get(&sid, "/api/v2/torrents/properties?hash=00").status, 404);
    let files = t.get(&sid, &format!("/api/v2/torrents/files?hash={hash}")).json();
    let Json::Arr(files) = files else { panic!() };
    assert_eq!(files.len(), 2);
    assert_eq!(s(files[0].get("name")), "webui-test/a.bin");
    assert_eq!(files[1].get("size").and_then(Json::as_i64), Some(10_000));
    assert_eq!(files[1].get("priority").and_then(Json::as_i64), Some(1));
    let tr = t.get(&sid, &format!("/api/v2/torrents/trackers?hash={hash}")).json();
    let Json::Arr(tr) = tr else { panic!() };
    assert_eq!(s(tr[0].get("url")), "** [DHT] **");
    assert_eq!(tr.len(), 3);
    let pieces = t.get(&sid, &format!("/api/v2/torrents/pieceStates?hash={hash}")).json();
    assert_eq!(pieces, Json::Arr(vec![Json::Int(0); 4]));
    assert_eq!(
        t.post(&sid, "/api/v2/torrents/filePrio", &format!("hash={hash}&id=1&priority=0")).status,
        200
    );
    assert_eq!(
        t.post(&sid, "/api/v2/torrents/filePrio", &format!("hash={hash}&id=1&priority=3")).status,
        400
    );
    assert_eq!(
        t.post(&sid, "/api/v2/torrents/filePrio", &format!("hash={hash}&id=9&priority=0")).status,
        409
    );
    assert_eq!(
        t.post(&sid, "/api/v2/torrents/filePrio", &format!("hash={hash}&id=x&priority=0")).status,
        400
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let Json::Arr(f) = t.get(&sid, &format!("/api/v2/torrents/files?hash={hash}")).json() else {
            panic!()
        };
        if f[1].get("priority").and_then(Json::as_i64) == Some(0) {
            break;
        }
        assert!(Instant::now() < deadline, "file priority not applied");
        std::thread::sleep(Duration::from_millis(50));
    }

    // renameFile / renameFolder: refused names, then a file and the torrent's folder
    let rename = |what: &str, old: &str, new: &str| {
        let form = format!("hash={hash}&oldPath={}&newPath={}", enc(old), enc(new));
        t.post(&sid, &format!("/api/v2/torrents/{what}"), &form).status
    };
    let names = || -> Vec<String> {
        let Json::Arr(f) = t.get(&sid, &format!("/api/v2/torrents/files?hash={hash}")).json() else {
            panic!()
        };
        f.iter().map(|x| s(x.get("name")).to_owned()).collect()
    };
    let wait_names = |want: [&str; 2]| {
        let deadline = Instant::now() + Duration::from_secs(10);
        while names() != want {
            assert!(Instant::now() < deadline, "rename not applied: {:?}", names());
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    assert_eq!(t.post(&sid, "/api/v2/torrents/renameFile", &format!("hash={hash}&oldPath=x")).status, 400);
    assert_eq!(rename("renameFile", "webui-test/b.bin", "webui-test/../b.bin"), 409);
    assert_eq!(rename("renameFile", "webui-test/b.bin", "/abs/b.bin"), 409);
    assert_eq!(rename("renameFile", "webui-test/nope.bin", "webui-test/c.bin"), 409);
    assert_eq!(rename("renameFile", "webui-test/b.bin", "webui-test/a.bin"), 409);
    assert_eq!(t.get(&sid, &format!("/api/v2/torrents/renameFile?hash={hash}")).status, 405);
    assert_eq!(rename("renameFile", "webui-test/b.bin", "webui-test/sub/b2.bin"), 200);
    wait_names(["webui-test/a.bin", "webui-test/sub/b2.bin"]);
    assert_eq!(rename("renameFolder", "webui-test/nope", "x"), 409);
    assert_eq!(rename("renameFolder", "webui-test", "renamed-root"), 200);
    wait_names(["renamed-root/a.bin", "renamed-root/sub/b2.bin"]);
    assert_eq!(rename("renameFolder", "renamed-root/sub", "renamed-root/deeper/sub"), 200);
    wait_names(["renamed-root/a.bin", "renamed-root/deeper/sub/b2.bin"]);

    // torrents/info parameters
    let all = t
        .get(&sid, "/api/v2/torrents/info?filter=all&category=tv&sort=name&reverse=true&limit=5&offset=0")
        .json();
    assert!(matches!(&all, Json::Arr(v) if v.len() == 1));
    let none = t.get(&sid, "/api/v2/torrents/info?category=movies").json();
    assert_eq!(none, Json::Arr(vec![]));
    let none = t.get(&sid, "/api/v2/torrents/info?filter=stopped").json();
    assert_eq!(none, Json::Arr(vec![]));

    // stop: the state changes, and the diff carries it
    assert_eq!(t.post(&sid, "/api/v2/torrents/stop", &format!("hashes={hash}")).status, 200);
    t.wait_for(&sid, &hash, "pausedDL", |x| s(x.get("state")) == "pausedDL");
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let d = t.maindata(&sid, rid);
        assert_eq!(d.get("full_update"), None);
        rid = d.get("rid").and_then(Json::as_i64).unwrap();
        if s(d.get("torrents").and_then(|m| m.get(&hash)).and_then(|o| o.get("state"))) == "pausedDL" {
            break;
        }
        assert!(Instant::now() < deadline, "no state diff");
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(
        matches!(t.get(&sid, "/api/v2/torrents/info?filter=stopped").json(), Json::Arr(v) if v.len() == 1)
    );

    assert_eq!(t.post(&sid, "/api/v2/torrents/start", &format!("hashes={hash}")).status, 200);
    t.wait_for(&sid, &hash, "running", |x| !s(x.get("state")).starts_with("paused"));

    // category changes show in the diff
    assert_eq!(
        t.post(&sid, "/api/v2/torrents/setCategory", &format!("hashes={hash}&category=nope")).status,
        409
    );
    assert_eq!(t.post(&sid, "/api/v2/torrents/setCategory", &format!("hashes={hash}&category=")).status, 200);
    let d = t.maindata(&sid, rid);
    rid = d.get("rid").and_then(Json::as_i64).unwrap();
    assert_eq!(
        d.get("torrents").and_then(|m| m.get(&hash)).and_then(|o| o.get("category")),
        Some(&Json::from(""))
    );
    assert_eq!(t.post(&sid, "/api/v2/torrents/removeCategories", "categories=tv").status, 200);
    let d = t.maindata(&sid, rid);
    rid = d.get("rid").and_then(Json::as_i64).unwrap();
    assert_eq!(d.get("categories_removed"), Some(&Json::Arr(vec!["tv".into()])));

    // limits
    assert_eq!(
        t.post(&sid, "/api/v2/torrents/setDownloadLimit", &format!("hashes={hash}&limit=2048")).status,
        200
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    while t.post(&sid, "/api/v2/torrents/downloadLimit", &format!("hashes={hash}")).json().get(&hash)
        != Some(&Json::Int(2048))
    {
        assert!(Instant::now() < deadline, "limit not applied");
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(t.post(&sid, "/api/v2/torrents/recheck", &format!("hashes={hash}")).status, 200);
    assert_eq!(t.post(&sid, "/api/v2/torrents/reannounce", &format!("hashes={hash}")).status, 200);

    // delete: torrents_removed
    assert_eq!(
        t.post(&sid, "/api/v2/torrents/delete", &format!("hashes={hash}&deleteFiles=false")).status,
        200
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let d = t.maindata(&sid, rid);
        rid = d.get("rid").and_then(Json::as_i64).unwrap();
        if d.get("torrents_removed") == Some(&Json::Arr(vec![Json::from(hash.as_str())])) {
            break;
        }
        assert!(Instant::now() < deadline, "no torrents_removed");
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(t.get(&sid, "/api/v2/torrents/info").json(), Json::Arr(vec![]));
}

/// nox's update check (D43): Preferences > General > Privacy switches it, stored as the GUIs'
/// keys; a newer version found goes into the page's `hello` (no network here: the daemon's
/// loop does the fetching).
#[test]
fn update_check_preferences_and_the_hello() {
    let t = Harness::start("update");
    let sid = t.login();
    assert_eq!(t.web.update_options(), (true, false));
    let r = t.pa(&sid, "/pa/prefs", r#"{"update.check":false,"update.beta":true}"#);
    assert_eq!(r.status, 204, "{}", r.text());
    assert_eq!(t.web.update_options(), (false, true));
    let file = std::fs::read_to_string(t.dir.join("state").join(STATE_FILE)).unwrap();
    assert!(file.contains(r#""update.check":"0""#) && file.contains(r#""update.beta":"1""#), "{file}");

    let (_, hello) = Ws::connect(&t, &sid);
    assert!(hello.get("update").is_none());
    t.web.set_update(rookparcel_frontend::update::Version::parse("99.0.0").as_ref());
    t.web.log_line("Rookparcel 99.0.0 is available".into());
    let (_, hello) = Ws::connect(&t, &sid);
    let u = hello.get("update").expect("the newer version");
    assert_eq!(u.get("version").and_then(Json::as_str), Some("99.0.0"));
    assert_eq!(
        u.get("url").and_then(Json::as_str),
        Some("https://balls0fsteel.github.io/Rookparcel/download.html")
    );
    t.web.set_update(None);
    let (_, hello) = Ws::connect(&t, &sid);
    assert!(hello.get("update").is_none());
}

/// What's New (D105): a first start asks nothing; after an update (a state file an older
/// version wrote) the page is told and gets what is new until it answers; `?all=1` (Help >
/// What's New) gives every feature with its Preferences fields.
#[test]
fn whats_new_after_an_update() {
    use rookparcel_frontend::whats_new;
    let entries = |j: &Json| -> Vec<String> {
        match j.get("entries") {
            Some(Json::Arr(a)) => a.iter().map(|e| s(e.get("since")).to_owned()).collect(),
            _ => panic!("{j:?}"),
        }
    };
    let dir = temp_dir("whats-new");
    {
        let t = Harness::start_in(dir.clone(), Some(PASS));
        let sid = t.login();
        let (_, hello) = Ws::connect(&t, &sid);
        assert_eq!(hello.get("whats_new"), Some(&Json::Bool(false)), "a first start");
        assert!(entries(&t.get(&sid, "/pa/whats-new").json()).is_empty());
        let all = t.get(&sid, "/pa/whats-new?all=1").json();
        assert_eq!(entries(&all).len(), whats_new::ENTRIES.iter().filter(|e| e.web).count());
        assert_eq!(s(all.get("title")), "What's New");
        let Some(Json::Arr(list)) = all.get("entries") else { panic!() };
        assert_eq!(s(list[0].get("title")), "Add torrents");
        assert_eq!(list[0].get("fields"), Some(&Json::Arr(vec![Json::Str("ui.show_batch_dialog".into())])));
        assert_eq!(s(list[1].get("title")), "Auto Shutdown");
        assert_eq!(s(list[2].get("title")), "Scheduler");
        assert_eq!(list[2].get("fields"), Some(&Json::Arr(vec![])));
        assert_eq!(s(list[3].get("title")), "Transfer Cap");
        assert_eq!(list[3].get("fields"), Some(&Json::Arr(vec![Json::Str("transfer_cap_enabled".into())])));
        assert_eq!(s(list[4].get("title")), "Selected Size");
        assert_eq!(list[4].get("fields"), Some(&Json::Arr(vec![])));
        assert_eq!(list[5].get("fields"), Some(&Json::Arr(vec![Json::Str("disk_in_order".into())])));
        assert!(!s(list[0].get("title")).is_empty() && !s(list[0].get("text")).is_empty());
        // every field is one the Preferences model has
        let prefs = t.get(&sid, "/pa/prefs").json();
        for e in list {
            let Some(Json::Arr(fields)) = e.get("fields") else { panic!() };
            for f in fields {
                assert!(prefs.get("fields").and_then(|p| p.get(s(Some(f)))).is_some(), "{f:?}");
            }
        }
        // keep the directory for the second run: the harness removes this one instead
        let mut t = t;
        t.dir = temp_dir("whats-new-scratch");
    }
    // the file as 1.3.14 left it: its stamp, no What's New key
    let path = dir.join("state").join(STATE_FILE);
    let mut doc = rookparcel_nox::webui::json::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
    if let Json::Obj(top) = &mut doc {
        for (k, v) in top.iter_mut() {
            if let (true, Json::Obj(options)) = (k == "options", v) {
                options.retain(|(k, _)| k != whats_new::SEEN_KEY && k != "check.version");
                options.push(("check.version".into(), Json::Str("1.3.14".into())));
            }
        }
    }
    std::fs::write(&path, doc.to_json()).unwrap();
    // a start that nobody answers (a restart before a browser came) saves, stamping this
    // version: what is new stays new
    {
        let mut t = Harness::start_in(dir.clone(), None);
        t.dir = temp_dir("whats-new-scratch-2");
    }
    let t = Harness::start_in(dir, None);
    let r = t.req("POST", "/api/v2/auth/login", &[], Body::Form(&format!("username=admin&password={PASS}")));
    let sid = r.header("set-cookie").unwrap().split(';').next().unwrap().to_owned();
    let (_, hello) = Ws::connect(&t, &sid);
    assert_eq!(hello.get("whats_new"), Some(&Json::Bool(true)));
    assert_eq!(
        entries(&t.get(&sid, "/pa/whats-new").json()),
        ["1.3.74", "1.3.62", "1.3.60", "1.3.47", "1.3.28", "1.3.16", "1.3.15"]
    );
    // a box already ticked is not asked about
    assert_eq!(t.pa(&sid, "/pa/prefs", r#"{"disk_in_order":true}"#).status, 204);
    assert_eq!(
        entries(&t.get(&sid, "/pa/whats-new").json()),
        ["1.3.74", "1.3.62", "1.3.60", "1.3.47", "1.3.28", "1.3.15"]
    );
    // answered: seen, stored, asked no more
    assert_eq!(t.req("GET", "/pa/whats-new", &[], Body::None).status, 403);
    assert_eq!(t.pa(&sid, "/pa/whats-new", "{}").status, 204);
    assert!(entries(&t.get(&sid, "/pa/whats-new").json()).is_empty());
    let (_, hello) = Ws::connect(&t, &sid);
    assert_eq!(hello.get("whats_new"), Some(&Json::Bool(false)));
    let file = std::fs::read_to_string(&path).unwrap();
    assert!(file.contains(&format!(r#""{}":"{}""#, whats_new::SEEN_KEY, whats_new::current())), "{file}");
    assert_eq!(
        entries(&t.get(&sid, "/pa/whats-new?all=1").json()).len(),
        whats_new::ENTRIES.iter().filter(|e| e.web).count()
    );
}

#[test]
fn adds_magnets_and_refuses_bad_torrents() {
    let t = Harness::start("magnet");
    let sid = t.login();
    let hash = "0123456789abcdef0123456789abcdef01234567";
    let urls = enc(&format!("magnet:?xt=urn:btih:{hash}&dn=from+a+magnet"));
    let r = t.post(&sid, "/api/v2/torrents/add", &format!("urls={urls}&stopped=true"));
    assert_eq!((r.status, r.text().as_str()), (200, "Ok."));
    let info = t.wait_for(&sid, hash, "the magnet", |x| s(x.get("state")) == "pausedDL");
    assert_eq!(s(info.get("name")), "from a magnet");
    // no metadata yet: no files to prioritize
    assert_eq!(
        t.post(&sid, "/api/v2/torrents/filePrio", &format!("hash={hash}&id=0&priority=0")).status,
        409
    );

    let (body, boundary) = multipart(&[], b"not a torrent");
    let r = t.req("POST", "/api/v2/torrents/add", &[("Cookie", &sid)], Body::Multipart(&body, boundary));
    assert_eq!(r.status, 415);
    assert_eq!(t.post(&sid, "/api/v2/torrents/add", "urls=magnet%3A%3Fxt%3Dbad").text(), "Fails.");
    assert_eq!(t.post(&sid, "/api/v2/torrents/count", "").text(), "1");
}

#[test]
fn connection_handling() {
    let t = Harness::start("conn");
    let sid = t.login();
    let host = t.host();

    // keep-alive and pipelining: three requests in one write, three responses
    let mut s = TcpStream::connect(t.addr).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    let mut batch = Vec::new();
    for path in ["/api/v2/app/version", "/api/v2/app/webapiVersion"] {
        batch.extend(raw_request(&host, "GET", path, &[("Cookie", &sid)], Body::None, false));
    }
    batch.extend(raw_request(
        &host,
        "POST",
        "/api/v2/transfer/info",
        &[("Cookie", &sid)],
        Body::Form(""),
        true,
    ));
    s.write_all(&batch).unwrap();
    let mut out = Vec::new();
    s.read_to_end(&mut out).unwrap();
    let (a, n1) = parse_response(&out);
    let (b, n2) = parse_response(&out[n1..]);
    let (c, _) = parse_response(&out[n1 + n2..]);
    assert_eq!((a.text().as_str(), b.text().as_str()), ("v5.0.0", "2.11.2"));
    assert_eq!(a.header("connection"), Some("keep-alive"));
    assert!(c.json().get("dl_info_speed").is_some());
    assert_eq!(c.header("connection"), Some("close"));

    // Expect: 100-continue gets the interim response before the body is sent
    let mut s = TcpStream::connect(t.addr).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    let body = "limit=1024";
    s.write_all(
        format!(
            "POST /api/v2/transfer/setDownloadLimit HTTP/1.1\r\nHost: {host}\r\nCookie: {sid}\r\n\
Content-Type: application/x-www-form-urlencoded\r\nContent-Length: {}\r\nExpect: 100-continue\r\nConnection: close\r\n\r\n",
            body.len()
        )
        .as_bytes(),
    )
    .unwrap();
    let mut first = [0u8; 25];
    s.read_exact(&mut first).unwrap();
    assert_eq!(&first, b"HTTP/1.1 100 Continue\r\n\r\n");
    s.write_all(body.as_bytes()).unwrap();
    let mut out = Vec::new();
    s.read_to_end(&mut out).unwrap();
    assert_eq!(parse_response(&out).0.status, 200);
    assert_eq!(t.get(&sid, "/api/v2/transfer/downloadLimit").text(), "1024");
    assert_eq!(t.post(&sid, "/api/v2/transfer/toggleSpeedLimitsMode", "").status, 200);
    assert_eq!(t.get(&sid, "/api/v2/transfer/speedLimitsMode").text(), "1");

    // limits: a large body before login, chunked bodies, a huge head, garbage
    let big = "x".repeat(70 * 1024);
    let r = t.req("POST", "/api/v2/auth/login", &[], Body::Form(&big));
    assert_eq!(r.status, 413);
    let mut s = TcpStream::connect(t.addr).unwrap();
    s.write_all(
        format!(
            "POST /api/v2/auth/login HTTP/1.1\r\nHost: {host}\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n"
        )
        .as_bytes(),
    )
    .unwrap();
    let mut out = Vec::new();
    s.read_to_end(&mut out).unwrap();
    assert_eq!(parse_response(&out).0.status, 501);
    let mut s = TcpStream::connect(t.addr).unwrap();
    let _ = s
        .write_all(format!("GET / HTTP/1.1\r\nHost: {host}\r\nX: {}\r\n\r\n", "y".repeat(20_000)).as_bytes());
    let mut out = Vec::new();
    let _ = s.read_to_end(&mut out);
    assert_eq!(parse_response(&out).0.status, 431);
    let mut s = TcpStream::connect(t.addr).unwrap();
    s.write_all(b"\x16\x03\x01 garbage\r\n\r\n").unwrap();
    let mut out = Vec::new();
    s.read_to_end(&mut out).unwrap();
    assert_eq!(parse_response(&out).0.status, 400);
}

#[test]
fn preferences_and_stored_credentials() {
    let dir = temp_dir("prefs");
    {
        let t = Harness::start_in(dir.clone(), Some(PASS));
        let sid = t.login();
        let p = t.get(&sid, "/api/v2/app/preferences").json();
        assert_eq!(p.get("dht"), Some(&Json::Bool(false)));
        assert_eq!(p.get("web_ui_csrf_protection_enabled"), Some(&Json::Bool(true)));
        assert_eq!(p.get("bypass_local_auth"), Some(&Json::Bool(false)));
        assert!(p.get("web_ui_password").is_none());
        let set = format!(
            r#"{{"dl_limit":100,"alt_up_limit":20,"save_path":"/data/new","web_ui_password":"another-one","web_ui_current_password":"{PASS}","no_such_key":1}}"#
        );
        assert_eq!(t.post(&sid, "/api/v2/app/setPreferences", &format!("json={}", enc(&set))).status, 200);
        assert_eq!(t.post(&sid, "/api/v2/app/setPreferences", "json=nope").status, 400);
        let p = t.get(&sid, "/api/v2/app/preferences").json();
        assert_eq!(p.get("dl_limit").and_then(Json::as_i64), Some(100));
        assert_eq!(p.get("alt_up_limit").and_then(Json::as_i64), Some(20));
        assert_eq!(t.get(&sid, "/api/v2/transfer/downloadLimit").text(), "102400");
        assert_eq!(t.get(&sid, "/api/v2/app/defaultSavePath").text(), "/data/new");
        let file = std::fs::read_to_string(t.dir.join("state").join(STATE_FILE)).unwrap();
        assert!(!file.contains(PASS) && !file.contains("another-one"), "{file}");
        assert!(file.contains("pbkdf2-sha256:"));
        // keep the directory for the second run: the harness removes this one instead
        let mut t = t;
        t.dir = temp_dir("prefs-scratch");
    }
    // restarted without a password: the stored hash and preferences are used
    let t = Harness::start_in(dir, None);
    assert!(t.web.temporary_password().is_none());
    let r = t.req("POST", "/api/v2/auth/login", &[], Body::Form("username=admin&password=another-one"));
    assert_eq!(r.text(), "Ok.");
    let sid = r.header("set-cookie").unwrap().split(';').next().unwrap().to_owned();
    assert_eq!(t.get(&sid, "/api/v2/app/defaultSavePath").text(), "/data/new");
    assert_eq!(t.get(&sid, "/api/v2/transfer/downloadLimit").text(), "102400");
}

/// A login with `password`; the session cookie.
fn login_with(t: &Harness, password: &str) -> String {
    let r =
        t.req("POST", "/api/v2/auth/login", &[], Body::Form(&format!("username=admin&password={password}")));
    assert_eq!(r.text(), "Ok.");
    r.header("set-cookie").unwrap().split(';').next().unwrap().to_owned()
}

/// A new password ends every other login and its WebSocket; the session that changed it stays
/// (SEC-24).
#[test]
fn a_new_password_ends_the_other_logins() {
    let t = Harness::start("new-password");
    let (mine, other) = (t.login(), t.login());
    let (mut ws, _) = Ws::connect(&t, &other);
    ws.send_text(r#"{"t":"view","columns":["name"]}"#);
    assert_eq!(s(ws.recv_json().get("t")), "rows");
    // a preference that is not the password leaves the sessions alone
    let set = format!("json={}", enc(r#"{"dl_limit":100}"#));
    assert_eq!(t.post(&mine, "/api/v2/app/setPreferences", &set).status, 200);
    assert_eq!(t.get(&other, "/api/v2/app/version").status, 200);

    let set = format!(
        "json={}",
        enc(&format!(r#"{{"web_ui_password":"another-one","web_ui_current_password":"{PASS}"}}"#))
    );
    assert_eq!(t.post(&mine, "/api/v2/app/setPreferences", &set).status, 200);
    assert_eq!(t.get(&mine, "/api/v2/app/version").status, 200, "the session that changed it stays");
    assert_eq!(t.get(&other, "/api/v2/app/version").status, 403);
    let close = loop {
        match ws.recv_frame() {
            Some((8, p)) => break p,
            Some((1 | 9, _)) => continue,
            other => panic!("expected a close frame, got {other:?}"),
        }
    };
    assert_eq!(u16::from_be_bytes([close[0], close[1]]), 1008);

    // the same through the native preferences
    let (mine, other) = (login_with(&t, "another-one"), login_with(&t, "another-one"));
    let body = r#"{"webui.password":"a-third-one","webui.current_password":"another-one"}"#;
    assert_eq!(t.pa(&mine, "/pa/prefs", body).status, 204);
    assert_eq!(t.get(&mine, "/api/v2/app/version").status, 200);
    assert_eq!(t.get(&other, "/api/v2/app/version").status, 403);
    login_with(&t, "a-third-one");
}

/// The Web UI's login and security settings change only with the current password; a wrong
/// one ends the session that sent it (SEC-03).
#[test]
fn security_settings_need_the_current_password() {
    let t = Harness::start("current-password");
    let sid = t.login();
    let csrf = |t: &Harness, sid: &str| {
        t.get(sid, "/api/v2/app/preferences").json().get("web_ui_csrf_protection_enabled").cloned()
    };
    // other preferences need nothing
    let set = format!("json={}", enc(r#"{"dl_limit":100,"web_ui_csrf_protection_enabled":false}"#));
    assert_eq!(t.post(&sid, "/api/v2/app/setPreferences", &set).status, 200);
    assert_eq!(t.get(&sid, "/api/v2/transfer/downloadLimit").text(), "102400");
    assert_eq!(csrf(&t, &sid), Some(Json::Bool(true)), "not without the current password");
    for body in [
        r#"{"webui.csrf":false}"#,
        r#"{"webui.bypass_local_auth":true}"#,
        r#"{"webui.domain_list":"*"}"#,
        r#"{"webui.host_header_validation":false}"#,
        r#"{"webui.username":"other"}"#,
        r#"{"webui.password":"another-one"}"#,
        r#"{"webui.max_auth_fail_count":0}"#,
        r#"{"webui.ban_duration":1}"#,
        r#"{"webui.session_timeout":999999}"#,
    ] {
        let r = t.pa(&sid, "/pa/prefs", body);
        assert_eq!(r.status, 400, "{body}");
        assert!(r.text().contains("webui.current_password"), "{body}: {}", r.text());
    }
    // the right one
    let r = t.pa(&sid, "/pa/prefs", &format!(r#"{{"webui.csrf":false,"webui.current_password":"{PASS}"}}"#));
    assert_eq!(r.status, 204, "{}", r.text());
    assert_eq!(csrf(&t, &sid), Some(Json::Bool(false)));
    // the shim takes it under its own key
    let set = format!(
        "json={}",
        enc(&format!(r#"{{"web_ui_csrf_protection_enabled":true,"web_ui_current_password":"{PASS}"}}"#))
    );
    assert_eq!(t.post(&sid, "/api/v2/app/setPreferences", &set).status, 200);
    assert_eq!(csrf(&t, &sid), Some(Json::Bool(true)));
    // a wrong one ends the session
    let r = t.pa(&sid, "/pa/prefs", r#"{"webui.csrf":false,"webui.current_password":"guess"}"#);
    assert_eq!(r.status, 400);
    assert_eq!(t.get(&sid, "/api/v2/app/version").status, 403);
    let sid = t.login();
    assert_eq!(csrf(&t, &sid), Some(Json::Bool(true)));
}

/// Bug hunt 2026-11-21, 11: a wrong current password counts towards the client's ban like a
/// failed login, so a bypass session (here the local-auth bypass), which comes back with every
/// request, cannot guess it without limit. Counted once per request (the shim tries its
/// changes one by one), and only when the change needed it: not for a change that needs none,
/// nor for one the Run Program gate refuses first (whose session stays).
#[test]
fn a_wrong_current_password_counts_towards_the_ban() {
    let t = Harness::start("current-password-ban");
    let sid = t.login();
    let r = t.pa(
        &sid,
        "/pa/prefs",
        &format!(
            r#"{{"webui.bypass_local_auth":true,"webui.max_auth_fail_count":3,"webui.current_password":"{PASS}"}}"#
        ),
    );
    assert_eq!(r.status, 204, "{}", r.text());
    let version = |headers: &[(&str, &str)]| t.req("GET", "/api/v2/app/version", headers, Body::None).status;
    assert_eq!(version(&[]), 200, "the bypass is on");

    // a client behind a proxy, logged in: the Run Program gate refuses before the password is
    // looked at, as often as it likes; its session stays and nothing counts
    let xff = ("X-Forwarded-For", "203.0.113.40");
    let r =
        t.req("POST", "/api/v2/auth/login", &[xff], Body::Form(&format!("username=admin&password={PASS}")));
    let remote_sid = r.header("set-cookie").unwrap().split(';').next().unwrap().to_owned();
    let origin = format!("http://{}", t.host());
    let proxied =
        [("Cookie", remote_sid.as_str()), ("Origin", &origin), ("X-Requested-With", "Rookparcel"), xff];
    for _ in 0..5 {
        let body = r#"{"run.finished_enabled":true,"run.finished":"x","webui.current_password":"guess"}"#;
        let r = t.req("POST", "/pa/prefs", &proxied, Body::Json(body));
        assert_eq!(r.status, 400, "{}", r.text());
        assert!(r.text().contains("run."), "{}", r.text());
    }
    assert_eq!(version(&[("Cookie", &remote_sid), xff]), 200, "still logged in, not banned");

    // a change that needs no password does not look at it
    for _ in 0..5 {
        let r = t.pa("", "/pa/prefs", r#"{"ui.add_stopped":true,"webui.current_password":"guess"}"#);
        assert_eq!(r.status, 204, "{}", r.text());
    }
    assert_eq!(version(&[]), 200);
    // the shim: three security keys and a wrong password are one failure
    let set = format!(
        "json={}",
        enc(
            r#"{"web_ui_csrf_protection_enabled":false,"bypass_local_auth":false,"web_ui_domain_list":"*","web_ui_current_password":"guess"}"#
        )
    );
    assert_eq!(t.post("", "/api/v2/app/setPreferences", &set).status, 200);
    assert_eq!(version(&[]), 200, "one failure of three");
    let p = t.get("", "/api/v2/app/preferences").json();
    assert_eq!(p.get("web_ui_csrf_protection_enabled"), Some(&Json::Bool(true)), "nothing changed");
    assert_ne!(s(p.get("web_ui_domain_list")), "*");
    // a search source's password: the second
    let r = t.pa("", "/pa/search/source-add", r#"{"name":"x","url":"http://192.0.2.1/","password":"guess"}"#);
    assert_eq!(r.status, 400, "{}", r.text());
    assert_eq!(version(&[]), 200, "two of three");
    // Preferences: the third bans this computer, and then even the right password is refused
    let r = t.pa("", "/pa/prefs", r#"{"webui.csrf":false,"webui.current_password":"guess"}"#);
    assert_eq!(r.status, 400, "{}", r.text());
    assert_eq!(version(&[]), 403, "banned");
    let r = t.pa("", "/pa/prefs", &format!(r#"{{"webui.csrf":false,"webui.current_password":"{PASS}"}}"#));
    assert_eq!(r.status, 403, "{}", r.text());
    assert!(r.text().contains("banned"), "{}", r.text());
}

/// [`a_wrong_current_password_counts_towards_the_ban`] for another bypass session, the one
/// whose requests carry `who` (from this computer, `webui.max_auth_fail_count` 3): each wrong
/// current password, in Preferences and in the shim's `setPreferences`, ends the session (its
/// next request starts a new one, which a stale `rid` shows with a full update) and counts once
/// towards the client's ban; the third bans it, and then even the right password is refused.
fn bypass_session_guesses_the_current_password(t: &Harness, who: &[(&str, &str)]) {
    let origin = format!("http://{}", t.host());
    let mut native = vec![("Origin", origin.as_str()), ("X-Requested-With", "Rookparcel")];
    native.extend_from_slice(who);
    let prefs = |body: &str| t.req("POST", "/pa/prefs", &native, Body::Json(body));
    let version = || t.req("GET", "/api/v2/app/version", who, Body::None).status;
    let maindata = |rid: i64| {
        let r = t.req("GET", &format!("/api/v2/sync/maindata?rid={rid}"), who, Body::None);
        assert_eq!(r.status, 200, "{}", r.text());
        let d = r.json();
        let rid = d.get("rid").and_then(Json::as_i64).unwrap();
        (d.get("full_update") == Some(&Json::Bool(true)), rid)
    };
    assert_eq!(version(), 200, "the bypass session");
    let (_, rid) = maindata(0);
    let (full, rid) = maindata(rid);
    assert!(!full, "the same session answers with a diff");

    // Preferences: the first failure, and the session ends
    let wrong = r#"{"webui.csrf":false,"webui.current_password":"guess"}"#;
    let r = prefs(wrong);
    assert_eq!(r.status, 400, "{}", r.text());
    assert!(r.text().contains("webui.current_password"), "{}", r.text());
    let (full, rid) = maindata(rid);
    assert!(full, "the session was ended");
    assert_eq!(version(), 200, "one failure of three");
    // the shim: two security keys and a wrong password are the second
    let set = format!(
        "json={}",
        enc(
            r#"{"web_ui_csrf_protection_enabled":false,"web_ui_domain_list":"*","web_ui_current_password":"guess"}"#
        )
    );
    assert_eq!(t.req("POST", "/api/v2/app/setPreferences", who, Body::Form(&set)).status, 200);
    let (full, _) = maindata(rid);
    assert!(full, "the session was ended again");
    assert_eq!(version(), 200, "two failures of three");
    let p = t.req("GET", "/api/v2/app/preferences", who, Body::None).json();
    assert_eq!(p.get("web_ui_csrf_protection_enabled"), Some(&Json::Bool(true)), "nothing changed");
    assert_ne!(s(p.get("web_ui_domain_list")), "*");
    // the third bans the client, and then even the right password is refused
    assert_eq!(prefs(wrong).status, 400);
    assert_eq!(version(), 403, "banned");
    let r = prefs(&format!(r#"{{"webui.csrf":false,"webui.current_password":"{PASS}"}}"#));
    assert_eq!(r.status, 403, "{}", r.text());
    assert!(r.text().contains("banned"), "{}", r.text());
}

/// Bug hunt 2026-11-21, 11, for the subnet whitelist's session (this computer whitelisted, the
/// local-auth bypass off).
#[test]
fn a_wrong_current_password_from_a_whitelisted_subnet_counts_towards_the_ban() {
    let t = Harness::start("current-password-ban-subnet");
    let sid = t.login();
    let r = t.pa(
        &sid,
        "/pa/prefs",
        &format!(
            r#"{{"webui.bypass_auth_subnets":"127.0.0.0/8","webui.max_auth_fail_count":3,"webui.current_password":"{PASS}"}}"#
        ),
    );
    assert_eq!(r.status, 204, "{}", r.text());
    let p = t.get(&sid, "/api/v2/app/preferences").json();
    assert_eq!(p.get("bypass_local_auth"), Some(&Json::Bool(false)), "not the local-auth bypass");
    bypass_session_guesses_the_current_password(&t, &[]);
}

/// Bug hunt 2026-11-21, 11, for the API key's session (the local-auth bypass off).
#[test]
fn a_wrong_current_password_with_the_api_key_counts_towards_the_ban() {
    let t = Harness::start("current-password-ban-apikey");
    let sid = t.login();
    let r = t.pa(
        &sid,
        "/pa/prefs",
        &format!(
            r#"{{"webui.api_key":"{API_KEY}","webui.api_key_enabled":true,"webui.max_auth_fail_count":3,"webui.current_password":"{PASS}"}}"#
        ),
    );
    assert_eq!(r.status, 204, "{}", r.text());
    assert_eq!(t.req("GET", "/api/v2/app/version", &[], Body::None).status, 403, "no bypass without the key");
    let auth = format!("Bearer {API_KEY}");
    bypass_session_guesses_the_current_password(&t, &[("Authorization", &auth)]);
}

/// A reverse proxy on this machine makes every client a loopback one: such requests never get
/// the local-auth bypass, and failed logins count per forwarded client (SEC-03).
#[test]
fn a_reverse_proxy_gets_no_bypass_and_per_client_bans() {
    let t = Harness::start("reverse-proxy");
    let sid = t.login();
    let r = t.pa(
        &sid,
        "/pa/prefs",
        &format!(r#"{{"webui.bypass_local_auth":true,"webui.current_password":"{PASS}"}}"#),
    );
    assert_eq!(r.status, 204, "{}", r.text());
    assert_eq!(t.req("GET", "/api/v2/app/version", &[], Body::None).status, 200, "the bypass is on");
    for forwarded in [
        ("X-Forwarded-For", "203.0.113.9"),
        ("Forwarded", "for=203.0.113.9"),
        ("X-Real-IP", "203.0.113.9"),
        ("X-Forwarded-For", "127.0.0.1"),
    ] {
        assert_eq!(
            t.req("GET", "/api/v2/app/version", &[forwarded], Body::None).status,
            403,
            "{forwarded:?}"
        );
    }
    // the bypass sessions' own names are no cookies: the loopback bypass is in use, so its
    // session exists, but a proxied request naming it is not logged in
    for key in ["local", "subnet", "apikey"] {
        let cookie = format!("SID={key}");
        let headers = [("Cookie", cookie.as_str()), ("X-Forwarded-For", "203.0.113.9")];
        assert_eq!(t.req("GET", "/api/v2/app/version", &headers, Body::None).status, 403, "{key}");
    }
    // five bad logins ban the forwarded client, not everyone behind the proxy
    let login = |xff: &str, pass: &str| {
        t.req(
            "POST",
            "/api/v2/auth/login",
            &[("X-Forwarded-For", xff)],
            Body::Form(&format!("username=admin&password={pass}")),
        )
    };
    for _ in 0..5 {
        assert_eq!(login("10.0.0.1, 203.0.113.9", "wrong").text(), "Fails.");
    }
    assert_eq!(login("10.0.0.1, 203.0.113.9", PASS).status, 403, "banned");
    assert_eq!(login("203.0.113.10", PASS).text(), "Ok.", "another client behind the proxy");
    // the last address counts: the one the proxy added, not one the client sent
    assert_eq!(login("203.0.113.9, 198.51.100.7", PASS).text(), "Ok.");
    assert_eq!(
        t.req("GET", "/api/v2/app/version", &[], Body::None).status,
        200,
        "this machine is not banned"
    );
}

const API_KEY: &str = "an-api-key-0123456789";

fn bearer(t: &Harness, key: &str, path: &str) -> Resp {
    let auth = format!("Bearer {key}");
    t.req("GET", path, &[("Authorization", &auth)], Body::None)
}

/// The API key (`Authorization: Bearer`): off by default, set and switched on only with the
/// current password, at least 16 characters, stored as a hash; a wrong key counts towards the
/// ban like a failed login.
#[test]
fn an_api_key_is_accepted_only_when_switched_on() {
    let t = Harness::start("api-key");
    let sid = t.login();
    let version = "/api/v2/app/version";
    assert_eq!(bearer(&t, API_KEY, version).status, 403, "off by default");
    for body in [
        format!(r#"{{"webui.api_key":"{API_KEY}"}}"#),
        r#"{"webui.api_key_enabled":true}"#.to_owned(),
        r#"{"webui.bypass_auth_subnets":"10.0.0.0/8"}"#.to_owned(),
    ] {
        let r = t.pa(&sid, "/pa/prefs", &body);
        assert_eq!(r.status, 400, "{body}");
        assert!(r.text().contains("webui.current_password"), "{body}: {}", r.text());
    }
    // too short
    let r = t.pa(
        &sid,
        "/pa/prefs",
        &format!(r#"{{"webui.api_key":"short-key","webui.current_password":"{PASS}"}}"#),
    );
    assert_eq!(r.status, 400);
    assert!(r.text().contains("webui.api_key") && r.text().contains("16"), "{}", r.text());
    // set but not switched on: refused
    let r = t.pa(
        &sid,
        "/pa/prefs",
        &format!(r#"{{"webui.api_key":"{API_KEY}","webui.current_password":"{PASS}"}}"#),
    );
    assert_eq!(r.status, 204, "{}", r.text());
    assert_eq!(bearer(&t, API_KEY, version).status, 403, "not switched on");
    let r = t.pa(
        &sid,
        "/pa/prefs",
        &format!(r#"{{"webui.api_key_enabled":true,"webui.current_password":"{PASS}"}}"#),
    );
    assert_eq!(r.status, 204, "{}", r.text());
    // the key works for the shim, the native commands and the large bodies, in any scheme case
    let r = bearer(&t, API_KEY, version);
    assert_eq!((r.status, r.header("set-cookie")), (200, None), "{}", r.text());
    assert_eq!(bearer(&t, API_KEY, "/pa/prefs").status, 200);
    let r = t.req("GET", version, &[("Authorization", &format!("bearer {API_KEY}"))], Body::None);
    assert_eq!(r.status, 200);
    let (data, _) = torrent();
    let (body, boundary) = multipart(&[], &data);
    let auth = format!("Bearer {API_KEY}");
    let r =
        t.req("POST", "/api/v2/torrents/add", &[("Authorization", &auth)], Body::Multipart(&body, boundary));
    assert_eq!(r.status, 200, "{}", r.text());
    // never shown, stored as a hash
    let m = t.get(&sid, "/pa/prefs").json();
    let field = |id: &str| m.get("fields").unwrap().get(id).unwrap().get("value").cloned().unwrap();
    assert_eq!(field("webui.api_key"), Json::Str(String::new()));
    assert_eq!(field("webui.api_key_enabled"), Json::Bool(true));
    let file = std::fs::read_to_string(t.dir.join("state").join(STATE_FILE)).unwrap();
    assert!(file.contains(r#""webui.api_key":"pbkdf2-sha256:"#) && !file.contains(API_KEY), "{file}");
    // the shim does not change the security settings it reports
    let set = format!(
        "json={}",
        enc(&format!(
            r#"{{"bypass_auth_subnet_whitelist_enabled":true,"bypass_auth_subnet_whitelist":"0.0.0.0/0","web_ui_current_password":"{PASS}"}}"#
        ))
    );
    assert_eq!(t.post(&sid, "/api/v2/app/setPreferences", &set).status, 200);
    let p = t.get(&sid, "/api/v2/app/preferences").json();
    assert_eq!(p.get("bypass_auth_subnet_whitelist_enabled"), Some(&Json::Bool(false)));
    assert_eq!(s(p.get("bypass_auth_subnet_whitelist")), "");

    // a wrong key is a failed login: five of them ban the address
    for _ in 0..5 {
        assert_eq!(bearer(&t, "a-wrong-key-0123456789", version).status, 403);
    }
    let r = bearer(&t, API_KEY, version);
    assert_eq!(r.status, 403);
    assert!(r.text().contains("banned"), "{}", r.text());
}

/// Bug hunt 2026-11-21, 20: with the API key on, a front proxy that adds a bearer token of its
/// own to a logged-in browser's requests does not get it banned: a live session is the
/// request's credential and its `Authorization` is not looked at. Without one (no cookie, an
/// unknown SID, or a bypass session's fixed name as the cookie) a wrong key still counts.
#[test]
fn a_foreign_bearer_on_a_live_session_is_not_a_failed_login() {
    let t = Harness::start("foreign-bearer");
    let sid = t.login();
    let r = t.pa(
        &sid,
        "/pa/prefs",
        &format!(
            r#"{{"webui.api_key":"{API_KEY}","webui.api_key_enabled":true,"webui.current_password":"{PASS}"}}"#
        ),
    );
    assert_eq!(r.status, 204, "{}", r.text());
    let version = "/api/v2/app/version";
    let foreign = "Bearer eyJhbGciOiJIUzI1NiJ9.proxy-token.signature";
    let wrong = "Bearer a-wrong-key-0123456789";
    let right = format!("Bearer {API_KEY}");
    let get = |headers: &[(&str, &str)]| t.req("GET", version, headers, Body::None);

    // a browser behind the proxy, logged in: far more requests than the ban limit (5)
    let xff = ("X-Forwarded-For", "203.0.113.50");
    let r =
        t.req("POST", "/api/v2/auth/login", &[xff], Body::Form(&format!("username=admin&password={PASS}")));
    let browser = r.header("set-cookie").unwrap().split(';').next().unwrap().to_owned();
    for i in 0..8 {
        let r = get(&[("Cookie", &browser), ("Authorization", foreign), xff]);
        assert_eq!(r.status, 200, "request {i}: {}", r.text());
    }
    // nothing counted: the key itself still works from that address
    assert_eq!(get(&[("Authorization", &right), xff]).status, 200, "not banned");

    // no live session: a wrong key counts, whatever the cookie names
    for (client, cookie) in [("203.0.113.51", "SID=0123456789abcdef"), ("203.0.113.52", "SID=apikey")] {
        let xff = ("X-Forwarded-For", client);
        for _ in 0..5 {
            assert_eq!(get(&[("Cookie", cookie), ("Authorization", wrong), xff]).status, 403, "{cookie}");
        }
        let r = get(&[("Authorization", &right), xff]);
        assert_eq!(r.status, 403, "{cookie}");
        assert!(r.text().contains("banned"), "{cookie}: {}", r.text());
    }
    // a session that timed out is no session either (the timeout is a minute at least, so
    // logged out here): the browser's cookie after a logout
    let xff = ("X-Forwarded-For", "203.0.113.53");
    let r =
        t.req("POST", "/api/v2/auth/login", &[xff], Body::Form(&format!("username=admin&password={PASS}")));
    let ended = r.header("set-cookie").unwrap().split(';').next().unwrap().to_owned();
    assert_eq!(t.req("POST", "/api/v2/auth/logout", &[("Cookie", &ended), xff], Body::Form("")).status, 200);
    for _ in 0..5 {
        assert_eq!(get(&[("Cookie", &ended), ("Authorization", wrong), xff]).status, 403);
    }
    assert!(get(&[("Authorization", &right), xff]).text().contains("banned"));
}

/// The subnet whitelist skips the login for its clients (here loopback, with the local-auth
/// bypass off), never for a proxied request; an entry that is not a subnet is refused.
#[test]
fn a_subnet_whitelist_skips_the_login_unless_proxied() {
    let t = Harness::start("subnets");
    let sid = t.login();
    let version = "/api/v2/app/version";
    assert_eq!(t.req("GET", version, &[], Body::None).status, 403);
    let r = t.pa(
        &sid,
        "/pa/prefs",
        &format!(
            r#"{{"webui.bypass_auth_subnets":"10.0.0.0/8;10.0.0.0/33","webui.current_password":"{PASS}"}}"#
        ),
    );
    assert_eq!(r.status, 400);
    assert!(
        r.text().contains("webui.bypass_auth_subnets") && r.text().contains("10.0.0.0/33"),
        "{}",
        r.text()
    );
    let r = t.pa(
        &sid,
        "/pa/prefs",
        &format!(
            r#"{{"webui.bypass_auth_subnets":"10.0.0.0/8; 127.0.0.0/8","webui.current_password":"{PASS}"}}"#
        ),
    );
    assert_eq!(r.status, 204, "{}", r.text());
    let p = t.get(&sid, "/api/v2/app/preferences").json();
    assert_eq!(p.get("bypass_local_auth"), Some(&Json::Bool(false)));
    assert_eq!(p.get("bypass_auth_subnet_whitelist_enabled"), Some(&Json::Bool(true)));
    assert_eq!(s(p.get("bypass_auth_subnet_whitelist")), "10.0.0.0/8\n127.0.0.0/8");
    assert_eq!(t.req("GET", version, &[], Body::None).status, 200, "whitelisted");
    for forwarded in
        [("X-Forwarded-For", "127.0.0.1"), ("Forwarded", "for=10.0.0.1"), ("X-Real-IP", "10.0.0.1")]
    {
        assert_eq!(t.req("GET", version, &[forwarded], Body::None).status, 403, "{forwarded:?}");
    }
    // a whitelisted client may still send a wrong API key: refused
    let r = t.pa(&sid, "/pa/prefs", &format!(r#"{{"webui.api_key":"{API_KEY}","webui.api_key_enabled":true,"webui.current_password":"{PASS}"}}"#));
    assert_eq!(r.status, 204, "{}", r.text());
    assert_eq!(bearer(&t, "a-wrong-key-0123456789", version).status, 403);
    // emptied: off again
    let r = t.pa(
        &sid,
        "/pa/prefs",
        &format!(r#"{{"webui.bypass_auth_subnets":"","webui.current_password":"{PASS}"}}"#),
    );
    assert_eq!(r.status, 204, "{}", r.text());
    assert_eq!(t.req("GET", version, &[], Body::None).status, 403);
}

/// Parallel guesses cannot all slip past the ban check while the slow hash runs (SEC-03).
#[test]
fn parallel_guesses_stop_at_the_ban_limit() {
    let t = Arc::new(Harness::start_slow("parallel-guesses", 20_000));
    let guesses: Vec<_> = (0..20)
        .map(|_| {
            let t = t.clone();
            std::thread::spawn(move || {
                t.req("POST", "/api/v2/auth/login", &[], Body::Form("username=admin&password=wrong")).text()
            })
        })
        .collect();
    let answers: Vec<String> = guesses.into_iter().map(|g| g.join().unwrap()).collect();
    let tried = answers.iter().filter(|a| *a == "Fails.").count();
    assert!(tried <= 5, "{tried} guesses were checked: {answers:?}");
}

#[test]
fn a_temporary_password_without_one_given() {
    let t = Harness::start_in(temp_dir("temp"), None);
    let p = t.web.temporary_password().expect("a temporary password").to_owned();
    let r = t.req("POST", "/api/v2/auth/login", &[], Body::Form(&format!("username=admin&password={p}")));
    assert_eq!(r.text(), "Ok.");
}

/// A login as `user` with `password`: the API's answer ("Ok." or "Fails.").
fn login_as(t: &Harness, user: &str, password: &str) -> String {
    let form = format!("username={}&password={}", enc(user), enc(password));
    t.req("POST", "/api/v2/auth/login", &[], Body::Form(&form)).text()
}

/// A folder whose `state/webui.json` holds `doc`, for a start with it.
fn stored_login(name: &str, doc: &Json) -> PathBuf {
    let dir = temp_dir(name);
    std::fs::create_dir_all(dir.join("state")).unwrap();
    std::fs::write(dir.join("state").join(STATE_FILE), doc.to_json()).unwrap();
    dir
}

/// A password typed into `webui.json` by hand is the login, stored as its hash at the start
/// (D101): the plain text is gone from the file, the stored user name, labels and the next
/// start's login stay.
#[test]
fn a_plain_password_in_the_state_file_is_hashed_at_the_start() {
    let typed = "typed by hand: \"quotes\" & spaces";
    let doc = Json::obj()
        .with("username", "me")
        .with("password", typed)
        .with("categories", Json::obj().with("Films", "/data/films"));
    let dir = stored_login("plain-password", &doc);
    let mut t = Harness::start_in(dir.clone(), None);
    assert!(t.web.temporary_password().is_none());
    assert_eq!(t.web.login_note(), Some(LoginNote::Hashed));
    assert_eq!(login_as(&t, "me", typed), "Ok.");
    assert_eq!(login_as(&t, "admin", typed), "Fails.");
    let file = std::fs::read_to_string(dir.join("state").join(STATE_FILE)).unwrap();
    assert!(!file.contains("typed by hand"), "{file}");
    let stored = json::parse(&file).unwrap();
    assert!(stored.get("password").and_then(Json::as_str).unwrap().starts_with("pbkdf2-sha256:"));
    assert_eq!(stored.get("username").and_then(Json::as_str), Some("me"));
    assert!(file.contains("/data/films"), "{file}");
    // the next start reads the hash: nothing to note, the same login
    t.dir = temp_dir("plain-password-scratch");
    drop(t);
    let t = Harness::start_in(dir, None);
    assert_eq!(t.web.login_note(), None);
    assert!(t.web.temporary_password().is_none());
    assert_eq!(login_as(&t, "me", typed), "Ok.");
}

/// A stored value that starts like a hash but is damaged is never taken as the password, though
/// it can be read in the file: a temporary password is in force, and the start says why.
#[test]
fn a_damaged_hash_is_never_the_password() {
    let damaged = "pbkdf2-sha256:100000:not-hex";
    let dir = stored_login("damaged-hash", &Json::obj().with("username", "me").with("password", damaged));
    let t = Harness::start_in(dir, None);
    assert_eq!(t.web.login_note(), Some(LoginNote::Damaged));
    let p = t.web.temporary_password().expect("a temporary password").to_owned();
    assert_eq!(login_as(&t, "me", damaged), "Fails.");
    assert_eq!(login_as(&t, "admin", damaged), "Fails.");
    assert_eq!(login_as(&t, "admin", &p), "Ok.");
}

/// An empty stored password is no password: a temporary one, never an empty login.
#[test]
fn an_empty_stored_password_is_no_password() {
    let dir = stored_login("empty-password", &Json::obj().with("password", ""));
    let t = Harness::start_in(dir, None);
    assert_eq!(t.web.login_note(), None);
    let p = t.web.temporary_password().expect("a temporary password").to_owned();
    assert_eq!(login_as(&t, "admin", ""), "Fails.");
    assert_eq!(login_as(&t, "admin", &p), "Ok.");
}

/// `--webui-pass` wins over a password typed into the file, and the typed one is gone.
#[test]
fn the_command_line_password_wins_over_a_typed_one() {
    let dir = stored_login("typed-and-given", &Json::obj().with("password", "typed in the file"));
    let t = Harness::start_in(dir.clone(), Some(PASS));
    assert_eq!(t.web.login_note(), None);
    assert_eq!(login_as(&t, "admin", PASS), "Ok.");
    assert_eq!(login_as(&t, "admin", "typed in the file"), "Fails.");
    let file = std::fs::read_to_string(dir.join("state").join(STATE_FILE)).unwrap();
    assert!(!file.contains("typed in the file"), "{file}");
}

// ---------------------------------------------------------------------------------------------
// The native API: WebSocket and session protocol

/// The RFC 6455 section 1.3 example key and its accept value.
const WS_KEY: &str = "dGhlIHNhbXBsZSBub25jZQ==";
const WS_ACCEPT: &str = "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=";

/// A raw WebSocket client: masked frames out, server frames in.
struct Ws {
    s: TcpStream,
    buf: Vec<u8>,
}

/// Sends the upgrade request and returns the response head (status, headers) and the socket.
fn ws_upgrade(t: &Harness, headers: &[(&str, &str)]) -> (Resp, TcpStream, Vec<u8>) {
    let mut s = TcpStream::connect(t.addr).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
    let mut r = format!(
        "GET /pa/ws HTTP/1.1\r\nHost: {}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {WS_KEY}\r\n",
        t.host()
    );
    for (n, v) in headers {
        r.push_str(&format!("{n}: {v}\r\n"));
    }
    r.push_str("\r\n");
    s.write_all(r.as_bytes()).unwrap();
    let mut out = Vec::new();
    let mut chunk = [0u8; 4096];
    let end = loop {
        if let Some(p) = out.windows(4).position(|w| w == b"\r\n\r\n") {
            break p + 4;
        }
        let n = s.read(&mut chunk).unwrap();
        assert!(n > 0, "closed before a response head: {}", String::from_utf8_lossy(&out));
        out.extend_from_slice(&chunk[..n]);
    };
    let head = String::from_utf8_lossy(&out[..end]).into_owned();
    let mut lines = head.split("\r\n");
    let status = lines.next().unwrap().split(' ').nth(1).unwrap().parse().unwrap();
    let headers: Vec<(String, String)> = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(n, v)| (n.trim().to_owned(), v.trim().to_owned()))
        .collect();
    let len: usize = headers
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case("content-length"))
        .map_or(0, |(_, v)| v.parse().unwrap());
    let mut body = out[end..].to_vec();
    if status != 101 {
        while body.len() < len {
            let n = s.read(&mut chunk).unwrap();
            assert!(n > 0);
            body.extend_from_slice(&chunk[..n]);
        }
        return (Resp { status, headers, body }, s, Vec::new());
    }
    (Resp { status, headers, body: Vec::new() }, s, body)
}

impl Ws {
    /// Upgrades with the session cookie and a same-origin `Origin`, and reads the `hello`.
    fn connect(t: &Harness, sid: &str) -> (Ws, Json) {
        let origin = format!("http://{}", t.host());
        let (r, s, rest) =
            ws_upgrade(t, &[("Cookie", sid), ("Origin", &origin), ("Sec-WebSocket-Version", "13")]);
        assert_eq!(r.status, 101, "{}", r.text());
        assert_eq!(r.header("sec-websocket-accept"), Some(WS_ACCEPT));
        assert_eq!(r.header("upgrade").map(str::to_ascii_lowercase).as_deref(), Some("websocket"));
        let mut ws = Ws { s, buf: rest };
        let hello = ws.recv_json();
        assert_eq!(hello.get("t").and_then(Json::as_str), Some("hello"));
        (ws, hello)
    }

    fn send_frame(&mut self, fin: bool, opcode: u8, payload: &[u8], masked: bool) {
        let mask = [0x12u8, 0x34, 0x56, 0x78];
        let mut out = vec![(if fin { 0x80 } else { 0 }) | opcode];
        let m = if masked { 0x80 } else { 0 };
        let len = payload.len();
        if len < 126 {
            out.push(m | len as u8);
        } else if len <= u16::MAX as usize {
            out.push(m | 126);
            out.extend_from_slice(&(len as u16).to_be_bytes());
        } else {
            out.push(m | 127);
            out.extend_from_slice(&(len as u64).to_be_bytes());
        }
        if masked {
            out.extend_from_slice(&mask);
            out.extend(payload.iter().enumerate().map(|(i, &b)| b ^ mask[i % 4]));
        } else {
            out.extend_from_slice(payload);
        }
        self.s.write_all(&out).unwrap();
    }

    fn send_text(&mut self, text: &str) {
        self.send_frame(true, 1, text.as_bytes(), true);
    }

    /// The next server frame: (opcode, payload); `None` on a clean EOF.
    fn recv_frame(&mut self) -> Option<(u8, Vec<u8>)> {
        let mut chunk = [0u8; 65536];
        loop {
            if self.buf.len() >= 2 {
                let b0 = self.buf[0];
                assert!(b0 & 0x80 != 0, "fragmented server frames are not expected");
                assert_eq!(self.buf[1] & 0x80, 0, "server frames must not be masked");
                let (len, at) = match self.buf[1] & 0x7f {
                    n @ 0..=125 => (n as usize, 2),
                    126 if self.buf.len() >= 4 => {
                        (u16::from_be_bytes([self.buf[2], self.buf[3]]) as usize, 4)
                    }
                    127 if self.buf.len() >= 10 => {
                        (u64::from_be_bytes(self.buf[2..10].try_into().unwrap()) as usize, 10)
                    }
                    _ => (usize::MAX, 0),
                };
                if at > 0 && self.buf.len() >= at + len {
                    let payload = self.buf[at..at + len].to_vec();
                    self.buf.drain(..at + len);
                    return Some((b0 & 0x0f, payload));
                }
            }
            match self.s.read(&mut chunk) {
                Ok(0) => return None,
                Ok(n) => self.buf.extend_from_slice(&chunk[..n]),
                Err(e) => panic!("read: {e}"),
            }
        }
    }

    /// The next server frame that is not a `tick`. Once a view is subscribed the status ticks
    /// come on their own schedule, so a reply a test waits for may have one in front of it.
    fn recv_frame_skipping_ticks(&mut self) -> Option<(u8, Vec<u8>)> {
        loop {
            let f = self.recv_frame();
            if let Some((1, payload)) = &f {
                if is_tick(payload) {
                    continue;
                }
            }
            return f;
        }
    }

    /// The next text frame as JSON (pings are answered on the way), ticks included.
    fn recv_message(&mut self) -> Json {
        loop {
            match self.recv_frame() {
                Some((1, payload)) => return parse_text(payload),
                Some((9, payload)) => self.send_frame(true, 10, &payload, true),
                Some((op, payload)) => panic!("unexpected frame {op}: {payload:?}"),
                None => panic!("closed while waiting for a message"),
            }
        }
    }

    /// The next text frame as JSON that is not a `tick` (pings are answered on the way): the
    /// reply to what was just sent.
    fn recv_json(&mut self) -> Json {
        loop {
            match self.recv_frame_skipping_ticks() {
                Some((1, payload)) => return parse_text(payload),
                Some((9, payload)) => self.send_frame(true, 10, &payload, true),
                Some((op, payload)) => panic!("unexpected frame {op}: {payload:?}"),
                None => panic!("closed while waiting for a message"),
            }
        }
    }

    /// The next text frame and its size on the wire (the payload length).
    fn recv_sized(&mut self) -> (Json, usize) {
        loop {
            match self.recv_frame() {
                Some((1, payload)) => {
                    let n = payload.len();
                    let text = String::from_utf8(payload).unwrap();
                    return (json::parse(&text).unwrap_or_else(|e| panic!("{e}: {text}")), n);
                }
                Some((9, payload)) => self.send_frame(true, 10, &payload, true),
                Some((op, _)) => panic!("unexpected frame {op}"),
                None => panic!("closed while waiting for a message"),
            }
        }
    }

    /// Ticks until `f` accepts one; panics after 20 s.
    fn tick_until(&mut self, what: &str, mut f: impl FnMut(&Json) -> bool) -> Json {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let m = self.recv_message();
            if m.get("t").and_then(Json::as_str) == Some("tick") && f(&m) {
                return m;
            }
            assert!(Instant::now() < deadline, "timed out waiting for {what}; last: {}", m.to_json());
        }
    }

    /// Asserts that no frame arrives for `d`.
    fn expect_silence(&mut self, d: Duration) {
        self.s.set_read_timeout(Some(d)).unwrap();
        let mut chunk = [0u8; 64];
        let r = self.s.read(&mut chunk);
        self.s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        match r {
            Ok(n) => panic!("{n} bytes arrived while idle: {:?}", &chunk[..n]),
            Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
            Err(e) => panic!("read: {e}"),
        }
        assert!(self.buf.is_empty(), "buffered: {:?}", self.buf);
    }
}

/// Reads ticks (and rows) until the cells for `hash` satisfy `f`; the cells are the view's
/// columns in order. Cells arrive only when a row changed, so the last ones seen are kept.
fn cells_until(
    ws: &mut Ws,
    seen: &mut std::collections::HashMap<String, Vec<String>>,
    hash: &str,
    what: &str,
    f: impl Fn(&[String], &str) -> bool,
) -> Vec<String> {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(c) = seen.get(hash) {
            let state = seen.get(&format!("{hash}:state")).map_or("", |v| v[0].as_str()).to_owned();
            if f(c, &state) {
                return c.clone();
            }
        }
        let m = ws.recv_message();
        assert!(s(m.get("t")) != "error", "{}", m.to_json());
        if let Some(cells) = m.get("cells") {
            for (h, cell) in cells.entries() {
                let Some(Json::Arr(c)) = cell.get("c") else { continue };
                seen.insert(h.clone(), c.iter().map(|x| s(Some(x)).to_owned()).collect());
                seen.insert(format!("{h}:state"), vec![s(cell.get("state")).to_owned()]);
            }
        }
        assert!(Instant::now() < deadline, "timed out waiting for {what}; cells: {:?}", seen.get(hash));
    }
}

fn ids_of(m: &Json) -> Vec<String> {
    match m.get("ids") {
        Some(Json::Arr(v)) => v.iter().map(|x| s(Some(x)).to_owned()).collect(),
        _ => Vec::new(),
    }
}

fn cells_of(m: &Json) -> Vec<String> {
    m.get("cells").map(|c| c.entries().iter().map(|(k, _)| k.clone()).collect()).unwrap_or_default()
}

/// Both files share one piece. Changing priorities leaves the wanted piece count
/// unchanged, but must update the selected bytes on the next Web UI tick.
#[test]
fn selected_size_follows_the_files_on_a_stopped_torrent() {
    let t = Harness::start("selected-size");
    let sid = t.login();
    let (bytes, hash) = torrent_of_files("selection", &[("a.bin", 4096), ("b.bin", 1024)]);
    let r = t.pa_upload(&sid, "/pa/add", r#"{"start":false,"priorities":{"0":4,"1":0}}"#, &bytes);
    assert_eq!(r.status, 204, "{}", r.text());
    let (mut ws, _) = Ws::connect(&t, &sid);
    ws.send_text(r#"{"t":"view","columns":["size","selected_size"],"sort":["selected_size",false]}"#);
    let mut seen = Default::default();
    let mut check = |selected: &str| {
        cells_until(&mut ws, &mut seen, &hash, selected, |c, _| c == ["5.00 kB", selected]);
    };
    check("4.00 kB");
    for (id, priority, expected) in [(1, 7, "5.00 kB"), (0, 0, "1.00 kB"), (1, 0, "0 B")] {
        let params = format!("hash={hash}&id={id}&priority={priority}");
        assert_eq!(t.post(&sid, "/api/v2/torrents/filePrio", &params).status, 200);
        check(expected);
    }
}

#[test]
fn websocket_handshake_and_frames() {
    let t = Harness::start("ws");
    let sid = t.login();
    let (mut ws, hello) = Ws::connect(&t, &sid);
    // hello: the columns with ids, titles and widths, the categories, no labels yet
    let Some(Json::Arr(cols)) = hello.get("columns") else { panic!("{}", hello.to_json()) };
    assert_eq!(cols.len(), 27);
    assert_eq!(s(cols[26].get("id")), "selected_size");
    assert_eq!(s(cols[26].get("title")), "Selected Size");
    assert_eq!(s(cols[26].get("align")), "right");
    assert_eq!(cols[26].get("visible"), Some(&Json::Bool(false)));
    assert_eq!(s(cols[25].get("id")), "seeding_time");
    assert_eq!(s(cols[25].get("title")), "Seeding Time");
    assert_eq!(s(cols[0].get("id")), "name");
    assert_eq!(s(cols[0].get("title")), "Name");
    assert_eq!(cols[0].get("width").and_then(Json::as_i64), Some(220));
    assert_eq!(s(cols[0].get("align")), "left");
    assert_eq!(s(cols[7].get("id")), "down_speed");
    assert_eq!(s(cols[7].get("align")), "right");
    assert!(!s(hello.get("version")).is_empty());
    let Some(Json::Arr(cats)) = hello.get("categories") else { panic!() };
    // the five, then Suspicious (D93), which the page shows while it counts any torrent
    assert_eq!(cats.len(), 6);
    assert_eq!(s(cats[0].get("id")), "all");
    assert_eq!((s(cats[5].get("id")), cats[5].get("auto")), ("suspicious", Some(&Json::Bool(true))));
    assert_eq!(hello.get("labels"), Some(&Json::Arr(vec![])));

    // a masked text frame round trip: a subscription answered with rows
    ws.send_text(r#"{"t":"view","columns":["name"],"window":[0,10]}"#);
    let rows = ws.recv_json();
    assert_eq!(s(rows.get("t")), "rows");
    assert_eq!(rows.get("total"), Some(&Json::Int(0)));
    // a fragmented message is assembled
    let msg = br#"{"t":"nothing"}"#;
    ws.send_frame(false, 1, &msg[..5], true);
    ws.send_frame(true, 0, &msg[5..], true);
    let err = ws.recv_json();
    assert_eq!(s(err.get("t")), "error");
    assert!(s(err.get("msg")).contains("nothing"), "{}", err.to_json());
    ws.send_text("not json");
    assert_eq!(s(ws.recv_json().get("t")), "error");

    // ping answered with pong, payload echoed
    ws.send_frame(true, 9, b"are you there", true);
    assert_eq!(ws.recv_frame_skipping_ticks(), Some((10, b"are you there".to_vec())));

    // a 16-bit length frame
    let long = format!(r#"{{"t":"view","filter":{{"search":"{}"}},"columns":["name"]}}"#, "x".repeat(300));
    ws.send_text(&long);
    assert_eq!(s(ws.recv_json().get("t")), "rows");

    // the close handshake: our 1000 is echoed, then the socket ends
    ws.send_frame(true, 8, &[0x03, 0xe8, b'b', b'y', b'e'], true);
    let close = loop {
        match ws.recv_frame() {
            Some((8, p)) => break p,
            Some((1, _)) => continue, // a tick that was on its way
            other => panic!("expected a close frame, got {other:?}"),
        }
    };
    assert_eq!(&close[..2], &[0x03, 0xe8]);
    assert_eq!(ws.recv_frame(), None);

    // an unmasked client frame is a protocol error: close 1002
    let (mut ws, _) = Ws::connect(&t, &sid);
    ws.send_frame(true, 1, br#"{"t":"idle"}"#, false);
    let close = loop {
        match ws.recv_frame() {
            Some((8, p)) => break p,
            Some((1, _)) => continue,
            other => panic!("expected a close frame, got {other:?}"),
        }
    };
    assert_eq!(u16::from_be_bytes([close[0], close[1]]), 1002);
    // a binary message: close 1003
    let (mut ws, _) = Ws::connect(&t, &sid);
    ws.send_frame(true, 2, b"\x00\x01", true);
    let close = loop {
        match ws.recv_frame() {
            Some((8, p)) => break p,
            Some((1, _)) => continue,
            other => panic!("expected a close frame, got {other:?}"),
        }
    };
    assert_eq!(u16::from_be_bytes([close[0], close[1]]), 1003);
    // a message over the limit: close 1009
    let (mut ws, _) = Ws::connect(&t, &sid);
    ws.send_frame(true, 1, &vec![b' '; 65 * 1024], true);
    let close = loop {
        match ws.recv_frame() {
            Some((8, p)) => break p,
            Some((1, _)) => continue,
            other => panic!("expected a close frame, got {other:?}"),
        }
    };
    assert_eq!(u16::from_be_bytes([close[0], close[1]]), 1009);
}

#[test]
fn websocket_upgrade_is_refused_without_origin_or_session() {
    let t = Harness::start("ws-refuse");
    let sid = t.login();
    let origin = format!("http://{}", t.host());
    // a bad Origin: 403
    let (r, _, _) = ws_upgrade(
        &t,
        &[("Cookie", &sid), ("Origin", "http://evil.example"), ("Sec-WebSocket-Version", "13")],
    );
    assert_eq!(r.status, 403, "{}", r.text());
    let (r, _, _) = ws_upgrade(&t, &[("Cookie", &sid), ("Origin", "null"), ("Sec-WebSocket-Version", "13")]);
    assert_eq!(r.status, 403);
    // no session: 403
    let (r, _, _) = ws_upgrade(&t, &[("Origin", &origin), ("Sec-WebSocket-Version", "13")]);
    assert_eq!(r.status, 403);
    let (r, _, _) =
        ws_upgrade(&t, &[("Cookie", "SID=forged"), ("Origin", &origin), ("Sec-WebSocket-Version", "13")]);
    assert_eq!(r.status, 403);
    // a wrong version: 426 naming ours
    let (r, _, _) = ws_upgrade(&t, &[("Cookie", &sid), ("Origin", &origin), ("Sec-WebSocket-Version", "8")]);
    assert_eq!(r.status, 426);
    assert_eq!(r.header("sec-websocket-version"), Some("13"));
    // a plain GET of the path: 400
    let plain = t.req("GET", "/pa/ws", &[("Cookie", &sid)], Body::None);
    assert_eq!(plain.status, 400);
    // no Origin at all (a script): accepted, like the CSRF rule for requests
    let (r, _, _) = ws_upgrade(&t, &[("Cookie", &sid), ("Sec-WebSocket-Version", "13")]);
    assert_eq!(r.status, 101);
    // a logged-out session ends the socket
    let (mut ws, _) = Ws::connect(&t, &sid);
    ws.send_text(r#"{"t":"view","columns":["name"]}"#);
    assert_eq!(s(ws.recv_json().get("t")), "rows");
    assert_eq!(t.post(&sid, "/api/v2/auth/logout", "").status, 200);
    let close = loop {
        match ws.recv_frame() {
            Some((8, p)) => break p,
            Some((1, _)) => continue,
            other => panic!("expected a close frame, got {other:?}"),
        }
    };
    assert_eq!(u16::from_be_bytes([close[0], close[1]]), 1008);
}

#[test]
fn native_view_rows_and_tick_diffs() {
    let t = Harness::start("native");
    let sid = t.login();
    let (bytes, hash) = torrent();
    let (body, boundary) = multipart(&[("paused", "false")], &bytes);
    let r = t.req("POST", "/api/v2/torrents/add", &[("Cookie", &sid)], Body::Multipart(&body, boundary));
    assert_eq!(r.status, 200);
    let magnet_hash = "0123456789abcdef0123456789abcdef01234567";
    let urls = enc(&format!("magnet:?xt=urn:btih:{magnet_hash}&dn=from+a+magnet"));
    assert_eq!(t.post(&sid, "/api/v2/torrents/add", &format!("urls={urls}&stopped=true")).status, 200);
    // past the initial check, so the Status cell reads Downloading
    t.wait_for(&sid, &hash, "the added torrent", |x| {
        s(x.get("name")) == "webui-test" && matches!(s(x.get("state")), "downloading" | "stalledDL")
    });
    t.wait_for(&sid, magnet_hash, "the magnet", |x| s(x.get("state")) == "pausedDL");

    let (mut ws, _) = Ws::connect(&t, &sid);
    ws.send_text(
        r#"{"t":"view","filter":{"category":"all","label":null,"search":""},"sort":["name",false],
"columns":["name","size","done","status","down_speed","save_as"],"window":[0,60]}"#,
    );
    let rows = ws.recv_json();
    assert_eq!(s(rows.get("t")), "rows");
    assert_eq!(rows.get("total"), Some(&Json::Int(2)));
    assert_eq!(rows.get("first"), Some(&Json::Int(0)));
    assert_eq!(ids_of(&rows), [magnet_hash.to_owned(), hash.clone()], "sorted by name");
    let cell = rows.get("cells").unwrap().get(&hash).expect("the torrent's cells");
    let Some(Json::Arr(c)) = cell.get("c") else { panic!("{}", cell.to_json()) };
    assert_eq!(s(Some(&c[0])), "webui-test");
    assert_eq!(s(Some(&c[1])), "48.8 kB");
    assert_eq!(s(Some(&c[2])), "0.0 %");
    assert!(s(Some(&c[3])).contains("Downloading"), "{}", c[3].to_json());
    assert_eq!(s(Some(&c[4])), "", "idle speed cells are blank");
    assert!(s(Some(&c[5])).ends_with("dl"), "{}", c[5].to_json());
    assert_eq!(cell.get("done"), Some(&Json::Int(0)));
    assert_eq!(s(cell.get("state")), "downloading");
    assert!(cell.get("v").and_then(Json::as_i64).is_some());
    let magnet = rows.get("cells").unwrap().get(magnet_hash).unwrap();
    assert_eq!(s(magnet.get("state")), "stopped");
    let Some(Json::Arr(mc)) = magnet.get("c") else { panic!() };
    assert_eq!(s(Some(&mc[3])), "Stopped");

    // ticks come once per status tick with counts and the status bar
    let tick = ws.tick_until("a tick", |_| true);
    let counts = tick.get("counts").unwrap();
    assert_eq!(counts.get("all"), Some(&Json::Int(2)));
    assert_eq!(counts.get("downloading"), Some(&Json::Int(2)));
    assert_eq!(counts.get("completed"), Some(&Json::Int(0)));
    let status = tick.get("status").unwrap();
    assert_eq!(s(status.get("down")), "0.0 kB/s");
    assert_eq!(s(status.get("down_total")), "0 B");
    assert!(status.get("dht").and_then(Json::as_i64).is_some());
    assert!(tick.get("ids").is_none(), "the order did not move: {}", tick.to_json());

    // a status change: a tick carrying that row, and never the unchanged magnet
    assert_eq!(t.post(&sid, "/api/v2/torrents/stop", &format!("hashes={hash}")).status, 200);
    let tick = ws.tick_until("the stopped row", |m| {
        let cells = cells_of(m);
        assert!(!cells.iter().any(|c| c == magnet_hash), "the unchanged row was sent: {}", m.to_json());
        m.get("cells").and_then(|c| c.get(&hash)).is_some_and(|c| s(c.get("state")) == "stopped")
    });
    let c = tick.get("cells").unwrap().get(&hash).unwrap();
    let Some(Json::Arr(c)) = c.get("c") else { panic!() };
    assert_eq!(s(Some(&c[3])), "Stopped");

    // a column change re-sends the window with the new cells
    ws.send_text(r#"{"t":"view","sort":["name",false],"columns":["status","name"],"window":[1,1]}"#);
    let rows = ws.recv_json();
    assert_eq!(s(rows.get("t")), "rows");
    assert_eq!(rows.get("first"), Some(&Json::Int(1)));
    assert_eq!(ids_of(&rows), std::slice::from_ref(&hash));
    let Some(Json::Arr(c)) = rows.get("cells").unwrap().get(&hash).unwrap().get("c") else { panic!() };
    assert_eq!(c.len(), 2);
    assert_eq!(s(Some(&c[1])), "webui-test");

    // the category filter and a search narrow the view
    ws.send_text(r#"{"t":"view","filter":{"category":"completed"},"columns":["name"]}"#);
    let rows = ws.recv_json();
    assert_eq!(rows.get("total"), Some(&Json::Int(0)));
    ws.send_text(r#"{"t":"view","filter":{"search":"MAGNET"},"columns":["name"]}"#);
    let rows = ws.recv_json();
    assert_eq!(rows.get("total"), Some(&Json::Int(1)));
    assert_eq!(ids_of(&rows), [magnet_hash.to_owned()]);
    ws.send_text(r#"{"t":"view","filter":{"category":"nope"},"columns":["name"]}"#);
    assert_eq!(s(ws.recv_json().get("t")), "error");

    // a label set through the shim's categories shows in the Label column and in hello
    assert_eq!(t.post(&sid, "/api/v2/torrents/createCategory", "category=linux").status, 200);
    assert_eq!(
        t.post(&sid, "/api/v2/torrents/setCategory", &format!("hashes={hash}&category=linux")).status,
        200
    );
    ws.send_text(r#"{"t":"view","filter":{"label":"linux"},"columns":["name","label"]}"#);
    let rows = ws.recv_json();
    assert_eq!(ids_of(&rows), std::slice::from_ref(&hash));
    let Some(Json::Arr(c)) = rows.get("cells").unwrap().get(&hash).unwrap().get("c") else { panic!() };
    assert_eq!(s(Some(&c[1])), "linux");
    let (_, hello) = Ws::connect(&t, &sid);
    assert_eq!(hello.get("labels"), Some(&Json::Arr(vec!["linux".into()])));

    // the detail subscription is accepted (content comes with slice 4), idle stops the ticks
    ws.send_text(&format!(r#"{{"t":"detail","id":"{hash}","tab":"peers"}}"#));
    ws.send_text(r#"{"t":"idle"}"#);
    // ticks already on the wire may still arrive; after a moment there must be none
    std::thread::sleep(Duration::from_millis(200));
    ws.s.set_read_timeout(Some(Duration::from_millis(300))).unwrap();
    let mut chunk = [0u8; 65536];
    loop {
        match ws.s.read(&mut chunk) {
            Ok(0) => panic!("closed"),
            Ok(_) => continue,
            Err(_) => break,
        }
    }
    ws.buf.clear();
    ws.expect_silence(Duration::from_millis(400));
    // a view after idle answers with rows and the ticks resume
    ws.send_text(r#"{"t":"view","columns":["name"]}"#);
    assert_eq!(s(ws.recv_json().get("t")), "rows");
    ws.tick_until("ticks after idle", |_| true);

    // a removal leaves the view
    assert_eq!(
        t.post(&sid, "/api/v2/torrents/delete", &format!("hashes={hash}&deleteFiles=false")).status,
        200
    );
    ws.tick_until("the total after removal", |m| m.get("total") == Some(&Json::Int(1)));
}

#[test]
fn native_sort_by_speed_resends_the_order_when_it_moves() {
    // 40 synthetic torrents, all force-started: their rates random-walk every tick
    let t = Harness::start_mock("native-sort", 40, 1.0, -1);
    let sid = t.login();
    let (mut ws, _) = Ws::connect(&t, &sid);
    ws.send_text(
        r#"{"t":"view","sort":["down_speed",true],"columns":["name","down_speed"],"window":[0,10]}"#,
    );
    let rows = loop {
        let m = ws.recv_json();
        if s(m.get("t")) == "rows" && m.get("total") == Some(&Json::Int(40)) {
            break m;
        }
        if s(m.get("t")) == "rows" {
            // the first update had not landed yet: ask again once it has (ticks pass by)
            std::thread::sleep(Duration::from_millis(50));
            ws.send_text(
                r#"{"t":"view","sort":["down_speed",true],"columns":["name","down_speed"],"window":[0,10]}"#,
            );
        }
    };
    let mut order = ids_of(&rows);
    assert_eq!(order.len(), 10);
    let mut moved = 0;
    let mut stayed = 0;
    let deadline = Instant::now() + Duration::from_secs(20);
    while moved < 3 && Instant::now() < deadline {
        let tick = ws.tick_until("a tick", |_| true);
        let ids = ids_of(&tick);
        if ids.is_empty() {
            stayed += 1;
            continue;
        }
        assert_ne!(ids, order, "ids sent although the order stayed: {}", tick.to_json());
        assert_eq!(ids.len(), 10);
        // rows new to the window come with their cells; the rest only when they changed
        for id in &ids {
            if !order.contains(id) {
                assert!(
                    cells_of(&tick).contains(id),
                    "a row new to the window without cells: {}",
                    tick.to_json()
                );
            }
        }
        order = ids;
        moved += 1;
    }
    assert_eq!(moved, 3, "the order by speed never moved ({stayed} ticks without ids)");
    // sorted by name, the order never moves
    ws.send_text(r#"{"t":"view","sort":["name",false],"columns":["name","down_speed"],"window":[0,10]}"#);
    assert_eq!(s(ws.recv_json().get("t")), "rows");
    for _ in 0..5 {
        let tick = ws.tick_until("a tick", |_| true);
        assert!(tick.get("ids").is_none(), "{}", tick.to_json());
    }
}

#[test]
fn native_idle_client_gets_nothing() {
    let t = Harness::start_mock("native-idle", 10, 1.0, -1);
    let sid = t.login();
    let (mut ws, _) = Ws::connect(&t, &sid);
    // without a view: nothing either
    ws.expect_silence(Duration::from_millis(300));
    ws.send_text(r#"{"t":"view","columns":["name","down_speed"],"window":[0,10]}"#);
    assert_eq!(s(ws.recv_json().get("t")), "rows");
    ws.tick_until("a tick", |_| true);
    ws.send_text(r#"{"t":"idle"}"#);
    // drain what was in flight, then two ticks' worth of silence (the harness ticks every 50 ms)
    ws.s.set_read_timeout(Some(Duration::from_millis(200))).unwrap();
    let mut chunk = [0u8; 65536];
    while ws.s.read(&mut chunk).is_ok_and(|n| n > 0) {}
    ws.buf.clear();
    ws.expect_silence(Duration::from_millis(500));
}

#[test]
fn native_ten_thousand_torrent_profile_fits_the_budgets() {
    // The desktop's scale profile: 10,000 synthetic torrents, nothing running.
    let t = Harness::start_mock("native-10k", 10_000, 0.0, 0);
    let sid = t.login();
    let (mut ws, _) = Ws::connect(&t, &sid);
    let all: Vec<&str> = vec![
        "name",
        "queue_position",
        "size",
        "done",
        "status",
        "seeds",
        "peers",
        "down_speed",
        "up_speed",
        "eta",
        "uploaded",
        "downloaded",
        "ratio",
        "availability",
        "label",
        "added_on",
        "completed_on",
        "tracker",
        "down_limit",
        "up_limit",
        "remaining",
        "seeds_peers",
        "save_as",
        "wasted",
    ];
    let cols: Vec<String> = all.iter().map(|c| format!("\"{c}\"")).collect();
    let view = format!(
        r#"{{"t":"view","filter":{{"category":"all"}},"sort":["name",false],"columns":[{}],"window":[0,60]}}"#,
        cols.join(",")
    );
    let deadline = Instant::now() + Duration::from_secs(60);
    ws.send_text(&view);
    let (rows, size) = loop {
        let (m, n) = ws.recv_sized();
        let total = m.get("total").and_then(Json::as_i64).unwrap_or(0);
        if s(m.get("t")) == "rows" && total == 10_000 {
            break (m, n);
        }
        assert!(Instant::now() < deadline, "the 10,000 torrents never arrived: {total}");
        if s(m.get("t")) == "rows" {
            // the first update had not landed yet: ask again once it has
            std::thread::sleep(Duration::from_millis(100));
            ws.send_text(&view);
        }
    };
    let ids = ids_of(&rows);
    assert_eq!(ids.len(), 60);
    assert_eq!(rows.get("cells").unwrap().entries().len(), 60);
    let Some(Json::Arr(c)) = rows.get("cells").unwrap().get(&ids[0]).unwrap().get("c") else { panic!() };
    assert_eq!(c.len(), 24);
    eprintln!("10,000 torrents: rows message with 60 rows and 24 columns: {size} bytes");
    assert!(size < 30 * 1024, "a 60-row, 24-column rows message is {size} bytes");
    // a tick with nothing changed: no ids, no cells, under 1 KB
    let deadline = Instant::now() + Duration::from_secs(20);
    let (tick, size) = loop {
        let (m, n) = ws.recv_sized();
        assert_eq!(s(m.get("t")), "tick");
        if m.get("cells").is_none() && m.get("ids").is_none() {
            break (m, n);
        }
        assert!(Instant::now() < deadline, "every tick carried changes: {}", m.to_json());
    };
    assert_eq!(tick.get("counts").unwrap().get("all"), Some(&Json::Int(10_000)));
    eprintln!("10,000 torrents: idle tick: {size} bytes");
    assert!(size < 1024, "an idle tick is {size} bytes: {}", tick.to_json());
    // scrolling to the end: the window clamps
    let view = view.replace("\"window\":[0,60]", "\"window\":[9970,60]");
    ws.send_text(&view);
    let (rows, _) = ws.recv_sized();
    assert_eq!(s(rows.get("t")), "rows");
    assert_eq!(rows.get("first"), Some(&Json::Int(9970)));
    assert_eq!(ids_of(&rows).len(), 30);
}

impl Ws {
    /// Messages until a `detail` one for `tab` arrives (ticks pass by); panics after 20 s.
    fn detail_until(&mut self, tab: &str) -> Json {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let m = self.recv_json();
            if s(m.get("t")) == "detail" && s(m.get("tab")) == tab {
                return m;
            }
            assert!(s(m.get("t")) != "error", "{}", m.to_json());
            assert!(Instant::now() < deadline, "timed out waiting for the {tab} tab; last: {}", m.to_json());
        }
    }

    /// After an unsubscribe: messages already in flight may be anything (at most `inflight` of
    /// them), then `quiet` ticks in a row must come with no detail message between them.
    fn expect_only_ticks(&mut self, inflight: usize, quiet: usize) {
        let mut n = 0;
        let mut ticks = 0;
        while ticks < quiet {
            let m = self.recv_message();
            n += 1;
            if s(m.get("t")) == "tick" {
                ticks += 1;
            } else {
                assert!(n <= inflight, "message {n} after the unsubscribe: {}", m.to_json());
                ticks = 0;
            }
        }
    }
}

fn pairs_of(m: &Json, group: &str) -> Vec<(String, String)> {
    let Some(Json::Arr(groups)) = m.get("groups") else { panic!("{}", m.to_json()) };
    let g = groups.iter().find(|g| s(g.get("title")) == group).unwrap_or_else(|| panic!("{}", m.to_json()));
    let Some(Json::Arr(rows)) = g.get("rows") else { panic!() };
    rows.iter()
        .map(|r| match r {
            Json::Arr(v) => (s(v.first()).to_owned(), s(v.get(1)).to_owned()),
            _ => panic!(),
        })
        .collect()
}

fn value_of(pairs: &[(String, String)], label: &str) -> String {
    pairs.iter().find(|(l, _)| l == label).map(|(_, v)| v.clone()).unwrap_or_else(|| panic!("no {label}"))
}

fn detail_rows(m: &Json) -> Vec<Vec<String>> {
    let Some(Json::Arr(rows)) = m.get("rows") else { panic!("no rows: {}", m.to_json()) };
    rows.iter()
        .map(|r| match r.get("c") {
            Some(Json::Arr(c)) => c.iter().map(|x| s(Some(x)).to_owned()).collect(),
            _ => panic!("{}", r.to_json()),
        })
        .collect()
}

#[test]
fn native_detail_tabs_against_the_engine() {
    let t = Harness::start("detail");
    let sid = t.login();
    // a tracker nothing listens on: the Trackers tab gets a row with an error status
    let (bytes, hash) = torrent_with(Some("http://127.0.0.1:9/announce"));
    let (body, boundary) = multipart(&[("paused", "false")], &bytes);
    let r = t.req("POST", "/api/v2/torrents/add", &[("Cookie", &sid)], Body::Multipart(&body, boundary));
    assert_eq!(r.status, 200);
    t.wait_for(&sid, &hash, "the added torrent", |x| {
        s(x.get("name")) == "webui-test" && matches!(s(x.get("state")), "downloading" | "stalledDL")
    });
    let (mut ws, hello) = Ws::connect(&t, &sid);
    let defs = hello.get("detail").expect("the detail column definitions");
    // with the piece bars' column last (D84), which the page drops while they are off
    assert_eq!(defs.get("files").map(|v| matches!(v, Json::Arr(v) if v.len() == 8)), Some(true));
    assert_eq!(defs.get("files_bar"), Some(&Json::Int(7)));
    ws.send_text(r#"{"t":"view","columns":["name"],"window":[0,10]}"#);
    assert_eq!(s(ws.recv_json().get("t")), "rows");

    // General: at once, formatted by the frontend
    ws.send_text(&format!(r#"{{"t":"detail","id":"{hash}","tab":"general"}}"#));
    let m = ws.detail_until("general");
    assert_eq!(s(m.get("id")), hash);
    let g = pairs_of(&m, "General");
    assert_eq!(value_of(&g, "Total Size:"), "48.8 kB");
    assert_eq!(value_of(&g, "Hash:"), hash.to_uppercase());
    assert_eq!(value_of(&g, "Comment:"), "made for a test");
    assert_eq!(value_of(&g, "Created By:"), "the test");
    assert_eq!(value_of(&g, "Created On:"), "2000-02-29 00:00:00");
    assert!(value_of(&g, "Pieces:").starts_with("4 x 16.0 kB"), "{}", value_of(&g, "Pieces:"));
    assert!(value_of(&g, "Save As:").ends_with("dl"));
    let tr = pairs_of(&m, "Transfer");
    assert_eq!(value_of(&tr, "Download Speed:"), "0.0 kB/s");
    assert_eq!(value_of(&tr, "Share Ratio:"), "0.000");
    assert!(value_of(&tr, "Status:").starts_with("Downloading"), "{}", value_of(&tr, "Status:"));
    let Some(Json::Arr(bars)) = m.get("bars") else { panic!() };
    assert_eq!(bars[0], Json::Arr(vec!["Downloaded:".into(), "0.0 %".into(), 0i64.into()]));

    // Trackers: the DHT, LSD and PeX (issue #16), then the tracker's row, status from the
    // engine's attempt
    ws.send_text(&format!(r#"{{"t":"detail","id":"{hash}","tab":"trackers"}}"#));
    let m = ws.detail_until("trackers");
    let rows = detail_rows(&m);
    assert_eq!(rows.len(), 4, "{}", m.to_json());
    let names: Vec<&str> = rows[..3].iter().map(|r| r[0].as_str()).collect();
    assert_eq!(names, ["[DHT]", "[Local Peer Discovery]", "[Peer Exchange]"]);
    assert_eq!(rows[3][0], "http://127.0.0.1:9/announce");
    assert_eq!(rows[3].len(), 6);

    // Files: both files, their sizes, done, percent, pieces, priority, and the engine index
    ws.send_text(&format!(r#"{{"t":"detail","id":"{hash}","tab":"files"}}"#));
    let m = ws.detail_until("files");
    let rows = detail_rows(&m);
    assert_eq!(rows.len(), 2, "{}", m.to_json());
    assert_eq!(rows[0], ["webui-test/a.bin", "39.1 kB", "0 B", "0.0 %", "3", "0", "Normal"]);
    assert_eq!(rows[1][0], "webui-test/b.bin");
    assert_eq!(rows[1][1], "9.77 kB");
    let Some(Json::Arr(raw)) = m.get("rows") else { panic!() };
    assert_eq!(raw[1].get("i"), Some(&Json::Int(1)));
    assert_eq!(raw[1].get("p"), Some(&Json::Int(0)));
    assert_eq!(raw[1].get("prio"), Some(&Json::Int(4)));
    // a priority change through the shim shows in the next update
    assert_eq!(
        t.post(&sid, "/api/v2/torrents/filePrio", &format!("hash={hash}&id=1&priority=0")).status,
        200
    );
    let m = ws.detail_until("files");
    let rows = detail_rows(&m);
    assert_eq!(rows[1][6], "Don't Download", "{}", m.to_json());
    assert!(m.get("rle").is_none(), "no pieces without the bars: {}", m.to_json());
    // Show Piece Bars (D84): the tab again, our pieces with it once the engine's reply is in
    ws.send_text(&format!(r#"{{"t":"detail","id":"{hash}","tab":"files","bars":true}}"#));
    let deadline = Instant::now() + Duration::from_secs(20);
    let m = loop {
        let m = ws.detail_until("files");
        if m.get("rle").is_some() {
            break m;
        }
        assert!(Instant::now() < deadline, "no pieces for the bars: {}", m.to_json());
    };
    assert_eq!((m.get("n"), m.get("rle")), (Some(&Json::Int(4)), Some(&Json::Arr(vec![Json::Int(4)]))));
    assert_eq!(detail_rows(&m).len(), 2);

    // Pieces: four pieces, none had, none downloading (no peers)
    ws.send_text(&format!(r#"{{"t":"detail","id":"{hash}","tab":"pieces"}}"#));
    let m = ws.detail_until("pieces");
    assert_eq!(m.get("n"), Some(&Json::Int(4)));
    assert_eq!(m.get("have"), Some(&Json::Int(0)));
    assert_eq!(m.get("rle"), Some(&Json::Arr(vec![Json::Int(4)])));
    assert_eq!(m.get("downloading"), Some(&Json::Arr(vec![])));

    // Speed: the ring whole (empty, with the axis), then one sample per tick
    ws.send_text(&format!(r#"{{"t":"detail","id":"{hash}","tab":"speed"}}"#));
    let m = ws.detail_until("speed");
    assert_eq!(m.get("all"), Some(&Json::Bool(true)));
    assert_eq!(m.get("keep"), Some(&Json::Int(600)));
    let scale = m.get("scale").expect("the axis");
    assert_eq!(scale.get("top"), Some(&Json::Int(10 * 1024)));
    assert_eq!(
        s(scale.get("labels").and_then(|l| if let Json::Arr(v) = l { v.first() } else { None })),
        "10.0 kB/s"
    );
    let m = ws.detail_until("speed");
    assert_eq!(m.get("all"), None, "{}", m.to_json());
    // one sample per tick, but a slow machine can run two ticks before the update goes out
    let Some(Json::Arr(samples)) = m.get("samples") else { panic!("{}", m.to_json()) };
    assert!(!samples.is_empty(), "{}", m.to_json());
    assert!(samples.iter().all(|x| *x == Json::Arr(vec![Json::Int(0), Json::Int(0)])), "{}", m.to_json());
    assert_eq!(
        m.get("legend"),
        Some(&Json::Arr(vec!["Download: 0.0 kB/s".into(), "Upload: 0.0 kB/s".into()]))
    );

    // Logger: the session's lines (listening ...) and the torrent's (added), as [time, text]
    ws.send_text(&format!(r#"{{"t":"detail","id":"{hash}","tab":"logger"}}"#));
    let m = ws.detail_until("logger");
    assert_eq!(m.get("all"), Some(&Json::Bool(true)));
    let Some(Json::Arr(lines)) = m.get("lines") else { panic!() };
    let texts: Vec<&str> =
        lines.iter().map(|l| if let Json::Arr(v) = l { s(v.get(1)) } else { "" }).collect();
    assert!(texts.iter().any(|l| l.starts_with("listening on")), "{texts:?}");
    assert!(texts.contains(&"webui-test: added"), "{texts:?}");
    assert!(
        lines.iter().all(|l| matches!(l, Json::Arr(v) if v[0].as_i64().is_some_and(|t| t > 1_700_000_000)))
    );

    // a switch back to General sends it once more, at once, and the Logger tab stops
    ws.send_text(&format!(r#"{{"t":"detail","id":"{hash}","tab":"general"}}"#));
    let m = ws.detail_until("general");
    assert!(m.get("groups").is_some());
    // the unsubscribe: ticks keep coming, detail messages do not (the General tab would
    // otherwise send one every second, as Time Elapsed moves)
    ws.send_text(r#"{"t":"detail","id":null}"#);
    ws.expect_only_ticks(3, 12);
    // an unknown torrent: nothing (the pane stays empty), ticks go on
    ws.send_text(r#"{"t":"detail","id":"0000000000000000000000000000000000000000","tab":"peers"}"#);
    ws.expect_only_ticks(0, 6);
    // removed while subscribed: said once
    ws.send_text(&format!(r#"{{"t":"detail","id":"{hash}","tab":"pieces"}}"#));
    ws.detail_until("pieces");
    assert_eq!(
        t.post(&sid, "/api/v2/torrents/delete", &format!("hashes={hash}&deleteFiles=false")).status,
        200
    );
    let m = ws.detail_until("pieces");
    assert_eq!(m.get("gone"), Some(&Json::Bool(true)), "{}", m.to_json());
}

/// The dates the server formats are in the browser's zone, which the page's script names in
/// the `rp_tz` cookie (seconds east of UTC): a request's answer in its own cookie's, a
/// WebSocket's in its upgrade's. Without the cookie, or with one no zone can have, the
/// server's (the process's offset; never set in this test binary, so UTC).
#[test]
fn dates_are_in_the_browsers_zone() {
    let t = Harness::start("time-zone");
    let sid = t.login();
    let (bytes, hash) = torrent();
    // 951_782_400 is 2000-02-29 00:00:00 UTC
    let server = rookparcel_frontend::fmt::date_time(951_782_400);
    let date_text = |cookie: &str| {
        let (body, boundary) = multipart_named(&[("options", "{}")], "torrent", &bytes);
        let origin = format!("http://{}", t.host());
        let r = t.req(
            "POST",
            "/pa/torrent-info",
            &[("Cookie", cookie), ("Origin", &origin), ("X-Requested-With", "Rookparcel")],
            Body::Multipart(&body, boundary),
        );
        assert_eq!(r.status, 200, "{cookie}: {}", r.text());
        s(r.json().get("date_text")).to_owned()
    };
    assert_eq!(date_text(&sid), server);
    assert_eq!(date_text(&format!("{sid}; rp_tz=3600")), "2000-02-29 01:00:00");
    assert_eq!(date_text(&format!("rp_tz=-19800; {sid}")), "2000-02-28 18:30:00");
    for junk in ["abc", "", "3601", "50460", "-43260", "99999999999999999999"] {
        assert_eq!(date_text(&format!("{sid}; rp_tz={junk}")), server, "rp_tz={junk}");
    }

    // the WebSocket: the General tab's Created On, in the zone of each socket's upgrade
    let (body, boundary) = multipart(&[("paused", "true")], &bytes);
    let r = t.req("POST", "/api/v2/torrents/add", &[("Cookie", &sid)], Body::Multipart(&body, boundary));
    assert_eq!(r.status, 200);
    t.wait_for(&sid, &hash, "the added torrent", |x| s(x.get("name")) == "webui-test");
    let created_on = |cookie: &str| {
        let (mut ws, _) = Ws::connect(&t, cookie);
        ws.send_text(&format!(r#"{{"t":"detail","id":"{hash}","tab":"general"}}"#));
        let m = ws.detail_until("general");
        value_of(&pairs_of(&m, "General"), "Created On:")
    };
    assert_eq!(created_on(&format!("{sid}; rp_tz=7200")), "2000-02-29 02:00:00");
    assert_eq!(created_on(&sid), server);
}

#[test]
fn peers_tab_and_sync_torrent_peers_on_the_mock() {
    // the simulated engine answers peer queries for its active torrents
    let t = Harness::start_mock("peers", 20, 1.0, -1);
    let sid = t.login();
    // the torrent with the most connected peers, once the first status update landed
    let deadline = Instant::now() + Duration::from_secs(20);
    let hash = loop {
        let list = t.get(&sid, "/api/v2/torrents/info?sort=num_leechs&reverse=true&limit=1").json();
        let Json::Arr(list) = list else { panic!() };
        let connected = |k: &str| list.first().and_then(|x| x.get(k)).and_then(Json::as_i64).unwrap_or(0);
        if connected("num_leechs") + connected("num_seeds") > 0 {
            break s(list[0].get("hash")).to_owned();
        }
        assert!(Instant::now() < deadline, "no torrent with peers");
        std::thread::sleep(Duration::from_millis(50));
    };

    // the shim: a full update at rid 0, then a diff with only changed fields
    let p = t.get(&sid, &format!("/api/v2/sync/torrentPeers?hash={hash}&rid=0")).json();
    assert_eq!(p.get("full_update"), Some(&Json::Bool(true)));
    assert_eq!(p.get("show_flags"), Some(&Json::Bool(true)));
    let rid = p.get("rid").and_then(Json::as_i64).unwrap();
    let peers = p.get("peers").expect("peers");
    assert!(!peers.entries().is_empty(), "{}", p.to_json());
    let (addr, first) = &peers.entries()[0];
    assert!(addr.contains(':'), "{addr}");
    assert_eq!(
        s(first.get("ip")).to_owned() + ":" + &first.get("port").and_then(Json::as_i64).unwrap().to_string(),
        *addr
    );
    for f in ["client", "connection", "flags", "progress", "dl_speed", "up_speed", "downloaded", "uploaded"] {
        assert!(first.get(f).is_some(), "{f} in {}", first.to_json());
    }
    let p2 = t.get(&sid, &format!("/api/v2/sync/torrentPeers?hash={hash}&rid={rid}")).json();
    assert_eq!(p2.get("full_update"), None, "{}", p2.to_json());
    assert!(p2.get("rid").and_then(Json::as_i64).unwrap() > rid);
    if let Some(diff) = p2.get("peers").and_then(|p| p.get(addr)) {
        assert!(diff.get("client").is_none(), "unchanged fields are not re-sent: {}", diff.to_json());
    }
    assert_eq!(t.get(&sid, "/api/v2/sync/torrentPeers?hash=00&rid=0").status, 404);

    // the Peers tab: the frontend's eleven columns with the µTorrent flag letters, the address
    // and its port in columns of their own (issue #18) and together in `a`, the row's key, and
    // each peer's own download rate (issue #17; the mock's leechers have one)
    let (mut ws, _) = Ws::connect(&t, &sid);
    ws.send_text(&format!(r#"{{"t":"detail","id":"{hash}","tab":"peers"}}"#));
    let m = ws.detail_until("peers");
    let rows = detail_rows(&m);
    assert!(!rows.is_empty(), "{}", m.to_json());
    assert_eq!(rows[0].len(), 11);
    assert!(rows.iter().all(|r| r[9].parse::<u16>().is_ok() && !r[0].contains(':')), "{rows:?}");
    assert!(rows.iter().all(|r| r[10].is_empty() || r[10].ends_with("/s")), "{rows:?}");
    assert!(rows.iter().any(|r| r[1].contains(' ')), "a client name: {rows:?}");
    assert!(rows.iter().all(|r| r[2].chars().all(|c| "DdUuOSIEePHXL".contains(c))), "{rows:?}");
    let Some(Json::Arr(raw)) = m.get("rows") else { panic!() };
    assert!(
        raw[0]
            .get("k")
            .is_some_and(|k| matches!(k, Json::Arr(v) if v.len() == 11 && v[3].as_i64().is_some()))
    );
    for (r, cells) in raw.iter().zip(&rows) {
        let ip = cells[0].trim_end_matches(" [uTP]");
        assert!(s(r.get("a")).starts_with(&format!("{ip}:{}", cells[9])), "{}", r.to_json());
        assert!(
            r.get("k").is_some_and(|k| matches!(k, Json::Arr(v) if v[9].as_i64() == cells[9].parse().ok()))
        );
    }
    // peer countries (D82) are off by default: no country anywhere
    assert_eq!(m.get("countries"), Some(&Json::Bool(false)));
    assert!(raw.iter().all(|r| r.get("co").is_none()), "{}", m.to_json());
    let prefs = t.get(&sid, "/api/v2/app/preferences").json();
    assert_eq!(prefs.get("resolve_peer_countries"), Some(&Json::Bool(false)));
    assert!(peers.entries().iter().all(|(_, p)| s(p.get("country_code")).is_empty()));

    // the shim turns them on (a plain option: no current password): the mock's peers are on
    // the documentation ranges, which the demo table gives Germany, Japan and Brazil
    let on = r#"{"resolve_peer_countries":true}"#;
    assert_eq!(t.post(&sid, "/api/v2/app/setPreferences", &format!("json={}", enc(on))).status, 200);
    let prefs = t.get(&sid, "/api/v2/app/preferences").json();
    assert_eq!(prefs.get("resolve_peer_countries"), Some(&Json::Bool(true)));
    let model = t.get(&sid, "/pa/prefs").json();
    assert_eq!(
        model.get("fields").and_then(|f| f.get("peers.resolve_country")).and_then(|f| f.get("value")),
        Some(&Json::Bool(true))
    );
    let known = [("de", "Germany"), ("jp", "Japan"), ("br", "Brazil")];
    let p = t.get(&sid, &format!("/api/v2/sync/torrentPeers?hash={hash}&rid=0")).json();
    assert_eq!(p.get("show_flags"), Some(&Json::Bool(true)));
    let list = p.get("peers").expect("peers").entries();
    assert!(!list.is_empty());
    for (addr, peer) in list {
        let pair = (s(peer.get("country_code")), s(peer.get("country")));
        assert!(known.contains(&pair), "{addr}: {pair:?}");
    }
    // the Peers tab: each row's country beside its cells, and the option's state
    // (messages sent before the change may still be on the wire)
    let deadline = Instant::now() + Duration::from_secs(20);
    let m = loop {
        let m = ws.detail_until("peers");
        if m.get("countries") == Some(&Json::Bool(true)) {
            break m;
        }
        assert!(Instant::now() < deadline, "no peers message with countries: {}", m.to_json());
    };
    let Some(Json::Arr(raw)) = m.get("rows") else { panic!() };
    for r in raw {
        let Some(Json::Arr(co)) = r.get("co") else { panic!("no country: {}", r.to_json()) };
        let code = s(co.get(1)).to_ascii_lowercase();
        assert!(known.iter().any(|(c, n)| *c == code && s(co.get(2)) == *n), "{}", r.to_json());
        assert!(co[0].as_i64().is_some_and(|i| i >= 0));
    }

    // the page's menu (and Preferences) turn them off through /pa/prefs: countries gone
    assert_eq!(t.pa(&sid, "/pa/prefs", r#"{"peers.resolve_country":false}"#).status, 204);
    let prefs = t.get(&sid, "/api/v2/app/preferences").json();
    assert_eq!(prefs.get("resolve_peer_countries"), Some(&Json::Bool(false)));
    let p = t.get(&sid, &format!("/api/v2/sync/torrentPeers?hash={hash}&rid=0")).json();
    let list = p.get("peers").expect("peers").entries();
    assert!(list.iter().all(|(_, p)| s(p.get("country_code")).is_empty() && s(p.get("country")).is_empty()));
}

/// The Peers tab's flag strips (D82): served before the login like the favicon, as PNG.
#[test]
fn flag_strips_are_static_pngs() {
    let t = Harness::start("flags");
    for path in ["/flags-16x12.png", "/flags-24x18.png", "/flags-32x24.png"] {
        let r = t.req("GET", path, &[], Body::None);
        assert_eq!((r.status, r.header("content-type")), (200, Some("image/png")), "{path}");
        assert!(r.body.starts_with(b"\x89PNG\r\n\x1a\n"), "{path}");
    }
}

#[test]
fn native_commands_against_the_engine() {
    let t = Harness::start("commands");
    let sid = t.login();
    let (a_bytes, a) = torrent_named("alpha", None);
    let (b_bytes, b) = torrent_named("bravo", None);
    let (c_bytes, c) = torrent_named("charlie", None);
    // Verify all of a.bin, including its shared piece. A different last
    // byte in b.bin keeps bravo in the download queue.
    let bravo_dir = t.dir.join("dl").join("bravo");
    std::fs::create_dir_all(&bravo_dir).unwrap();
    let mut data = torrent_data();
    *data.last_mut().unwrap() ^= 1;
    std::fs::write(bravo_dir.join("a.bin"), &data[..40_000]).unwrap();
    std::fs::write(bravo_dir.join("b.bin"), &data[40_000..]).unwrap();
    for bytes in [&a_bytes, &b_bytes, &c_bytes] {
        let r = t.pa_upload(&sid, "/pa/add", r#"{"start":true}"#, bytes);
        assert_eq!((r.status, r.text().as_str()), (204, ""));
    }
    for h in [&a, &b, &c] {
        t.wait_for(&sid, h, "the added torrent", |x| {
            x.get("priority").is_some_and(|q| q.as_i64().unwrap_or(0) >= 1)
        });
    }

    // the cells of a view sorted by name: name, status, #, Down Limit, Up Limit, Label
    let (mut ws, _) = Ws::connect(&t, &sid);
    ws.send_text(r#"{"t":"view","sort":["name",false],"columns":["name","status","queue_position","down_limit","up_limit","label"],"window":[0,10]}"#);
    let rows = ws.recv_json();
    assert_eq!(s(rows.get("t")), "rows");
    assert_eq!(ids_of(&rows), [a.clone(), b.clone(), c.clone()]);
    let mut seen = std::collections::HashMap::new();
    for (h, cell) in rows.get("cells").unwrap().entries() {
        let Some(Json::Arr(cc)) = cell.get("c") else { panic!() };
        seen.insert(h.clone(), cc.iter().map(|x| s(Some(x)).to_owned()).collect::<Vec<_>>());
        seen.insert(format!("{h}:state"), vec![s(cell.get("state")).to_owned()]);
    }
    let a_cells = cells_until(&mut ws, &mut seen, &a, "alpha running", |c, _| {
        c[1] == "Downloading" || c[1] == "Queued"
    });
    assert_eq!(a_cells[2], "1", "queue positions follow the add order: {a_cells:?}");

    // Pause shows as Paused (the user-paused record), Stop as Stopped, Start runs again
    let r = t.pa(&sid, "/pa/torrents/pause", &format!(r#"{{"ids":["{a}"]}}"#));
    assert_eq!((r.status, r.text().as_str()), (204, ""));
    cells_until(&mut ws, &mut seen, &a, "Paused", |c, state| c[1] == "Paused" && state == "paused");
    assert_eq!(
        t.pa(&sid, "/pa/torrents/stop", &format!(r#"{{"ids":["{}"]}}"#, a.to_uppercase())).status,
        204
    );
    cells_until(&mut ws, &mut seen, &a, "Stopped", |c, state| c[1] == "Stopped" && state == "stopped");
    assert_eq!(t.pa(&sid, "/pa/torrents/start", &format!(r#"{{"ids":["{a}"]}}"#)).status, 204);
    cells_until(&mut ws, &mut seen, &a, "running again", |c, state| {
        c[1] != "Stopped" && c[1] != "Paused" && state != "stopped"
    });
    // the shim's stop is µTorrent's Stop too, and clears a Pause
    assert_eq!(t.pa(&sid, "/pa/torrents/pause", &format!(r#"{{"ids":["{a}"]}}"#)).status, 204);
    cells_until(&mut ws, &mut seen, &a, "Paused", |c, _| c[1] == "Paused");
    assert_eq!(t.post(&sid, "/api/v2/torrents/stop", &format!("hashes={a}")).status, 200);
    cells_until(&mut ws, &mut seen, &a, "Stopped by the shim", |c, _| c[1] == "Stopped");
    assert_eq!(t.pa(&sid, "/pa/torrents/force-start", &format!(r#"{{"ids":["{a}"]}}"#)).status, 204);
    cells_until(&mut ws, &mut seen, &a, "[F]", |c, _| c[1].starts_with("[F] "));
    assert_eq!(t.pa(&sid, "/pa/torrents/start", &format!(r#"{{"ids":["{a}"]}}"#)).status, 204);
    cells_until(&mut ws, &mut seen, &a, "back in the queue", |c, _| !c[1].starts_with("[F]"));

    // queue moves on three torrents: charlie to the top, then bravo down below it
    assert_eq!(t.pa(&sid, "/pa/torrents/queue", &format!(r#"{{"ids":["{c}"],"move":"top"}}"#)).status, 204);
    cells_until(&mut ws, &mut seen, &c, "charlie first", |c, _| c[2] == "1");
    cells_until(&mut ws, &mut seen, &a, "alpha second", |c, _| c[2] == "2");
    cells_until(&mut ws, &mut seen, &b, "bravo third", |c, _| c[2] == "3");
    assert_eq!(
        t.pa(&sid, "/pa/torrents/queue", &format!(r#"{{"ids":["{a}","{b}"],"move":"up"}}"#)).status,
        204
    );
    cells_until(&mut ws, &mut seen, &a, "alpha first", |c, _| c[2] == "1");
    cells_until(&mut ws, &mut seen, &b, "bravo second", |c, _| c[2] == "2");
    cells_until(&mut ws, &mut seen, &c, "charlie last", |c, _| c[2] == "3");
    assert_eq!(
        t.pa(&sid, "/pa/torrents/queue", &format!(r#"{{"ids":["{a}"],"move":"bottom"}}"#)).status,
        204
    );
    cells_until(&mut ws, &mut seen, &a, "alpha last", |c, _| c[2] == "3");
    assert_eq!(
        t.pa(&sid, "/pa/torrents/queue", &format!(r#"{{"ids":["{a}"],"move":"sideways"}}"#)).status,
        400
    );

    // limits read back in the cells (and through the shim)
    assert_eq!(
        t.pa(&sid, "/pa/torrents/limits", &format!(r#"{{"ids":["{a}"],"down":2048,"up":1024}}"#)).status,
        204
    );
    cells_until(&mut ws, &mut seen, &a, "limits", |c, _| c[3] == "2.0 kB/s" && c[4] == "1.0 kB/s");
    assert_eq!(
        t.post(&sid, "/api/v2/torrents/uploadLimit", &format!("hashes={a}")).json().get(&a),
        Some(&Json::Int(1024))
    );
    assert_eq!(t.pa(&sid, "/pa/torrents/limits", &format!(r#"{{"ids":["{a}"],"down":0}}"#)).status, 204);
    cells_until(&mut ws, &mut seen, &a, "unlimited down", |c, _| c[3].is_empty() && c[4] == "1.0 kB/s");
    assert_eq!(t.pa(&sid, "/pa/torrents/limits", &format!(r#"{{"ids":["{a}"]}}"#)).status, 400);
    assert_eq!(t.pa(&sid, "/pa/torrents/limits", &format!(r#"{{"ids":["{a}"],"down":-5}}"#)).status, 400);

    // a label (created on the fly) in the cell and the shim's categories
    assert_eq!(t.pa(&sid, "/pa/torrents/label", &format!(r#"{{"ids":["{a}"],"label":"tv"}}"#)).status, 204);
    cells_until(&mut ws, &mut seen, &a, "label", |c, _| c[5] == "tv");
    assert!(t.get(&sid, "/api/v2/torrents/categories").json().get("tv").is_some());
    assert_eq!(t.pa(&sid, "/pa/torrents/label", &format!(r#"{{"ids":["{a}"],"label":"/bad"}}"#)).status, 400);

    // "all" with the view's filter: only the labelled torrent stops
    assert_eq!(
        t.pa(
            &sid,
            "/pa/torrents/stop",
            r#"{"all":true,"filter":{"category":"all","label":"tv","search":""}}"#
        )
        .status,
        204
    );
    cells_until(&mut ws, &mut seen, &a, "alpha stopped by the filter", |c, _| c[1] == "Stopped");
    let b_cells = cells_until(&mut ws, &mut seen, &b, "bravo", |_, _| true);
    assert_ne!(b_cells[1], "Stopped", "bravo has no label: {b_cells:?}");
    // a search that matches nothing is fine; every torrent otherwise
    assert_eq!(t.pa(&sid, "/pa/torrents/stop", r#"{"all":true,"filter":{"search":"zzz"}}"#).status, 204);
    assert_eq!(t.pa(&sid, "/pa/torrents/pause", r#"{"all":true,"filter":{"search":"ARL"}}"#).status, 204);
    cells_until(&mut ws, &mut seen, &c, "charlie paused by the search", |c, _| c[1] == "Paused");
    assert_eq!(t.pa(&sid, "/pa/torrents/start", r#"{"all":true}"#).status, 204);
    cells_until(&mut ws, &mut seen, &c, "charlie running", |c, _| c[1] != "Paused");
    cells_until(&mut ws, &mut seen, &a, "alpha running", |c, _| c[1] != "Stopped");

    // super seeding, recheck, reannounce, location: accepted
    assert_eq!(t.pa(&sid, "/pa/torrents/super-seed", &format!(r#"{{"ids":["{a}"],"on":true}}"#)).status, 204);
    assert_eq!(t.pa(&sid, "/pa/torrents/recheck", &format!(r#"{{"ids":["{a}"]}}"#)).status, 204);
    assert_eq!(t.pa(&sid, "/pa/torrents/reannounce", &format!(r#"{{"ids":["{a}"]}}"#)).status, 204);
    let moved = t.dir.join("moved").to_string_lossy().replace('\\', "\\\\");
    assert_eq!(
        t.pa(&sid, "/pa/torrents/location", &format!(r#"{{"ids":["{c}"],"path":"{moved}"}}"#)).status,
        204
    );
    t.wait_for(&sid, &c, "charlie moved", |x| s(x.get("save_path")).contains("moved"));
    assert_eq!(t.pa(&sid, "/pa/torrents/location", &format!(r#"{{"ids":["{c}"],"path":" "}}"#)).status, 400);

    // errors: an unknown id, a missing command, a body that is not JSON
    let r = t.pa(&sid, "/pa/torrents/start", r#"{"ids":["0000000000000000000000000000000000000000"]}"#);
    assert_eq!(r.status, 404);
    assert_eq!(r.header("content-type"), Some("application/json"));
    assert_eq!(s(r.json().get("error")), "no such torrent");
    assert_eq!(t.pa(&sid, "/pa/torrents/explode", &format!(r#"{{"ids":["{a}"]}}"#)).status, 404);
    assert_eq!(t.pa(&sid, "/pa/torrents/start", "nope").status, 400);
    assert_eq!(t.pa(&sid, "/pa/torrents/start", "{}").status, 400);
    assert_eq!(
        t.req(
            "POST",
            "/pa/torrents/start",
            &[("Cookie", &sid), ("X-Requested-With", "Rookparcel")],
            Body::Form("ids=x")
        )
        .status,
        415
    );
    assert_eq!(t.get(&sid, "/pa/torrents/start").status, 405);

    // Delete Data takes only the file whose pieces passed.
    assert!(bravo_dir.join("a.bin").exists());
    assert_eq!(t.pa(&sid, "/pa/torrents/remove", &format!(r#"{{"ids":["{b}"],"data":true}}"#)).status, 204);
    let deadline = Instant::now() + Duration::from_secs(20);
    while bravo_dir.join("a.bin").exists() {
        assert!(Instant::now() < deadline, "bravo's data was not deleted");
        std::thread::sleep(Duration::from_millis(50));
    }
    t.wait_for_gone(&sid, &b);
    assert_eq!(std::fs::read(bravo_dir.join("b.bin")).unwrap(), &data[40_000..]);
    assert_eq!(
        t.pa(&sid, "/pa/torrents/remove", &format!(r#"{{"ids":["{a}","{c}"],"data":false}}"#)).status,
        204
    );
    t.wait_for_gone(&sid, &a);
    t.wait_for_gone(&sid, &c);
}

#[test]
fn shim_queue_moves_and_set_location() {
    let t = Harness::start("shim-queue");
    let sid = t.login();
    let (a_bytes, a) = torrent_named("alpha", None);
    let (b_bytes, b) = torrent_named("bravo", None);
    let (c_bytes, c) = torrent_named("charlie", None);
    for bytes in [&a_bytes, &b_bytes, &c_bytes] {
        assert_eq!(t.pa_upload(&sid, "/pa/add", r#"{"start":true}"#, bytes).status, 204);
    }
    let prio = |h: &str, want: i64, what: &str| {
        t.wait_for(&sid, h, what, |x| x.get("priority").and_then(Json::as_i64) == Some(want));
    };
    prio(&a, 1, "alpha first");
    prio(&b, 2, "bravo second");
    prio(&c, 3, "charlie third");

    // topPrio / bottomPrio / increasePrio / decreasePrio, several hashes keep their order
    assert_eq!(t.post(&sid, "/api/v2/torrents/topPrio", &format!("hashes={c}")).status, 200);
    prio(&c, 1, "charlie to the top");
    prio(&a, 2, "alpha below it");
    prio(&b, 3, "bravo last");
    assert_eq!(t.post(&sid, "/api/v2/torrents/increasePrio", &format!("hashes={a}|{b}")).status, 200);
    prio(&a, 1, "alpha up");
    prio(&b, 2, "bravo up");
    prio(&c, 3, "charlie down");
    assert_eq!(
        t.post(&sid, "/api/v2/torrents/bottomPrio", &format!("hashes={}", a.to_uppercase())).status,
        200
    );
    prio(&a, 3, "alpha to the bottom");
    assert_eq!(t.post(&sid, "/api/v2/torrents/decreasePrio", &format!("hashes={b}")).status, 200);
    prio(&b, 2, "bravo down");
    prio(&c, 1, "charlie first again");
    // all: the order stays (every torrent moves the same way)
    assert_eq!(t.post(&sid, "/api/v2/torrents/topPrio", "hashes=all").status, 200);
    prio(&c, 1, "charlie still first");
    prio(&b, 2, "bravo still second");
    prio(&a, 3, "alpha still last");
    // POST only; an unknown hash is no error
    assert_eq!(t.get(&sid, "/api/v2/torrents/topPrio?hashes=all").status, 405);
    assert_eq!(
        t.post(&sid, "/api/v2/torrents/topPrio", "hashes=0000000000000000000000000000000000000000").status,
        200
    );

    // setLocation: creates the directory, moves the files
    let moved = t.dir.join("moved").join("deeper");
    let r = t.post(
        &sid,
        "/api/v2/torrents/setLocation",
        &format!("hashes={a}|{b}&location={}", enc(&moved.to_string_lossy())),
    );
    assert_eq!((r.status, r.text().as_str()), (200, ""));
    assert!(moved.is_dir());
    for h in [&a, &b] {
        t.wait_for(&sid, h, "moved", |x| s(x.get("save_path")).contains("deeper"));
    }
    let c_info = t.wait_for(&sid, &c, "charlie", |_| true);
    assert!(!s(c_info.get("save_path")).contains("deeper"), "charlie stays: {}", c_info.to_json());
    // an empty location is 400, a directory that cannot be created 409 (a file is in the way)
    assert_eq!(t.post(&sid, "/api/v2/torrents/setLocation", &format!("hashes={c}&location=")).status, 400);
    assert_eq!(t.post(&sid, "/api/v2/torrents/setLocation", &format!("hashes={c}&location=%20")).status, 400);
    let blocker = t.dir.join("a-file");
    std::fs::write(&blocker, b"x").unwrap();
    let r = t.post(
        &sid,
        "/api/v2/torrents/setLocation",
        &format!("hashes={c}&location={}", enc(&blocker.join("sub").to_string_lossy())),
    );
    assert_eq!(r.status, 409);
    assert_eq!(t.get(&sid, &format!("/api/v2/torrents/setLocation?hashes={c}&location=x")).status, 405);
}

/// The ready magnets in `GET /pa/add`, as (hash, name).
fn ready_adds(t: &Harness, sid: &str) -> Vec<(String, String)> {
    let setup = t.get(sid, "/pa/add").json();
    let Some(Json::Arr(v)) = setup.get("ready") else { panic!("{}", setup.to_json()) };
    v.iter().map(|r| (s(r.get("hash")).to_owned(), s(r.get("name")).to_owned())).collect()
}

fn wait_ready(t: &Harness, sid: &str, hash: &str) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !ready_adds(t, sid).iter().any(|(h, _)| h == hash) {
        assert!(Instant::now() < deadline, "the magnet's metadata never arrived");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn native_magnet_waits_for_the_add_dialog() {
    // the simulated engine fetches a magnet's metadata after a few ticks
    let t = Harness::start_mock("native-magnet-dialog", 0, 0.0, 0);
    let sid = t.login();
    let hash = "1123456789abcdef0123456789abcdef01234567";
    let body = format!(r#"{{"url":"magnet:?xt=urn:btih:{hash}&dn=waiting","dialog":true}}"#);
    let r = t.pa(&sid, "/pa/add", &body);
    assert_eq!(r.status, 200, "{}", r.text());
    assert_eq!(s(r.json().get("hash")), hash);
    t.wait_for(&sid, hash, "the waiting magnet", |_| true);
    assert_eq!(t.pa(&sid, "/pa/add", &body).status, 409, "already in the list");
    // nothing to show before the metadata, and an unknown hash
    assert_eq!(t.get(&sid, "/pa/torrent-info?hash=ffff").status, 404);
    wait_ready(&t, &sid, hash);
    let info = t.get(&sid, &format!("/pa/torrent-info?hash={hash}")).json();
    let Some(Json::Arr(files)) = info.get("files") else { panic!("{}", info.to_json()) };
    assert!(!files.is_empty());
    // in upload mode while it waits: nothing downloaded
    let x = t.wait_for(&sid, hash, "status", |_| true);
    assert_eq!(x.get("downloaded"), Some(&Json::Int(0)), "{}", x.to_json());

    // OK: the choices go to the torrent in the session
    let save = t.dir.join("chosen").to_string_lossy().replace('\\', "\\\\");
    let ok = format!(r#"{{"hash":"{hash}","save":"{save}","label":"tv","start":false}}"#);
    let r = t.pa(&sid, "/pa/add", &ok);
    assert_eq!((r.status, r.text().as_str()), (204, ""));
    assert!(ready_adds(&t, &sid).is_empty());
    assert_eq!(t.pa(&sid, "/pa/add", &ok).status, 404, "answered once");
    let x = t.wait_for(&sid, hash, "the chosen folder and label", |x| {
        s(x.get("save_path")).contains("chosen")
            && s(x.get("category")) == "tv"
            && s(x.get("state")) == "pausedDL"
    });
    assert_eq!(x.get("force_start"), Some(&Json::Bool(false)));

    // Cancel removes a waiting magnet
    let other = "2223456789abcdef0123456789abcdef01234567";
    let r = t.pa(&sid, "/pa/add", &format!(r#"{{"url":"magnet:?xt=urn:btih:{other}","dialog":true}}"#));
    assert_eq!(r.status, 200);
    wait_ready(&t, &sid, other);
    let r = t.pa(&sid, "/pa/add", &format!(r#"{{"hash":"{other}","cancel":true}}"#));
    assert_eq!(r.status, 204);
    t.wait_for_gone(&sid, other);
    assert!(ready_adds(&t, &sid).is_empty());
}

#[test]
fn native_add_dialog_flow_and_magnet() {
    let t = Harness::start("native-add");
    let sid = t.login();
    let (bytes, hash) = torrent();

    // step one: the Add dialog's Torrent Contents, nothing added
    let r = t.pa_upload(&sid, "/pa/torrent-info", "{}", &bytes);
    assert_eq!(r.status, 200, "{}", r.text());
    let info = r.json();
    assert_eq!(s(info.get("name")), "webui-test");
    assert_eq!(s(info.get("comment")), "made for a test");
    assert_eq!(s(info.get("created_by")), "the test");
    assert_eq!(info.get("size"), Some(&Json::Int(50_000)));
    assert_eq!(s(info.get("size_text")), "48.8 kB");
    assert_eq!(info.get("date"), Some(&Json::Int(951_782_400)));
    assert_eq!(s(info.get("date_text")), "2000-02-29 00:00:00");
    assert_eq!(s(info.get("hash")), hash);
    let Some(Json::Arr(files)) = info.get("files") else { panic!("{}", info.to_json()) };
    assert_eq!(files.len(), 2);
    assert_eq!(
        (files[0].get("i"), s(files[0].get("path")), files[0].get("size")),
        (Some(&Json::Int(0)), "a.bin", Some(&Json::Int(40_000)))
    );
    assert_eq!((s(files[1].get("path")), s(files[1].get("text"))), ("b.bin", "9.77 kB"));
    assert_eq!(t.get(&sid, "/api/v2/torrents/info").json(), Json::Arr(vec![]), "torrent-info adds nothing");
    let r = t.pa_upload(&sid, "/pa/torrent-info", "{}", b"not a torrent");
    assert_eq!(r.status, 415);

    // the dialog's defaults: the Save In list and the labels
    let setup = t.get(&sid, "/pa/add").json();
    let Some(Json::Arr(dirs)) = setup.get("save_in") else { panic!("{}", setup.to_json()) };
    assert_eq!(dirs.len(), 1);
    assert!(s(dirs.first()).ends_with("dl"));
    assert_eq!(setup.get("labels"), Some(&Json::Arr(vec![])));
    assert_eq!(setup.get("start"), Some(&Json::Bool(true)));

    // step two: add with a new name, one file off, a label, stopped, into another folder
    let save = t.dir.join("elsewhere").to_string_lossy().replace('\\', "\\\\");
    let options = format!(
        r#"{{"save":"{save}","name":"renamed","label":"iso","start":false,"skip_check":false,"top":true,"priorities":{{"1":0,"0":7}}}}"#
    );
    let r = t.pa_upload(&sid, "/pa/add", &options, &bytes);
    assert_eq!((r.status, r.text().as_str()), (204, ""));
    // stopped: paused outside the queue (a torrent file waits in checkingResumeData until it
    // is started, as in libtorrent; a magnet has nothing to check and is pausedDL)
    let info = t.wait_for(&sid, &hash, "the added torrent", |x| {
        matches!(s(x.get("state")), "pausedDL" | "checkingResumeData") && s(x.get("category")) == "iso"
    });
    assert_eq!(info.get("force_start"), Some(&Json::Bool(false)));
    assert!(s(info.get("save_path")).contains("elsewhere"), "{}", info.to_json());
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let Json::Arr(f) = t.get(&sid, &format!("/api/v2/torrents/files?hash={hash}")).json() else {
            panic!()
        };
        let names: Vec<&str> = f.iter().map(|x| s(x.get("name"))).collect();
        let prios: Vec<i64> =
            f.iter().map(|x| x.get("priority").and_then(Json::as_i64).unwrap_or(-1)).collect();
        if names == ["renamed/a.bin", "renamed/b.bin"] && prios == [7, 0] {
            break;
        }
        assert!(Instant::now() < deadline, "renamed root and priorities not applied: {names:?} {prios:?}");
        std::thread::sleep(Duration::from_millis(50));
    }
    // the folder is remembered first in the Save In list
    let setup = t.get(&sid, "/pa/add").json();
    let Some(Json::Arr(dirs)) = setup.get("save_in") else { panic!() };
    assert_eq!(dirs.len(), 2);
    assert!(s(dirs.get(1)).contains("elsewhere"), "{}", setup.to_json());
    assert_eq!(setup.get("labels"), Some(&Json::Arr(vec!["iso".into()])));
    // the same torrent again is refused by the engine, not the API; a wrong priority index is
    let r = t.pa_upload(&sid, "/pa/add", r#"{"priorities":{"7":1}}"#, &bytes);
    assert_eq!(r.status, 400);
    assert_eq!(t.pa_upload(&sid, "/pa/add", r#"{"start":"maybe"}"#, &bytes).status, 400);
    assert_eq!(t.pa_upload(&sid, "/pa/add", "{}", b"junk").status, 415);

    // a magnet through the JSON body, stopped
    let magnet_hash = "0123456789abcdef0123456789abcdef01234567";
    let body = format!(
        r#"{{"url":"magnet:?xt=urn:btih:{magnet_hash}&dn=from+a+magnet","start":false,"label":"iso"}}"#
    );
    let r = t.pa(&sid, "/pa/add", &body);
    assert_eq!((r.status, r.text().as_str()), (204, ""));
    let info = t.wait_for(&sid, magnet_hash, "the magnet", |x| s(x.get("state")) == "pausedDL");
    assert_eq!(s(info.get("name")), "from a magnet");
    assert_eq!(s(info.get("category")), "iso");
    let r = t.pa(&sid, "/pa/add", r#"{"url":"magnet:?xt=bad"}"#);
    assert_eq!(r.status, 400);
    assert_eq!(s(r.json().get("error")), "invalid magnet link");
    assert_eq!(t.pa(&sid, "/pa/add", r#"{}"#).status, 400);
    assert_eq!(t.post(&sid, "/api/v2/torrents/count", "").text(), "2");

    // the session limits, read back natively and through the shim
    assert_eq!(t.pa(&sid, "/pa/session/limits", r#"{"down":4096,"up":2048}"#).status, 204);
    let l = t.get(&sid, "/pa/session/limits").json();
    assert_eq!(
        (l.get("down"), l.get("up"), l.get("alt")),
        (Some(&Json::Int(4096)), Some(&Json::Int(2048)), Some(&Json::Bool(false)))
    );
    assert_eq!(t.get(&sid, "/api/v2/transfer/downloadLimit").text(), "4096");
    assert_eq!(t.pa(&sid, "/pa/session/limits", r#"{"alt":true,"down":512}"#).status, 204);
    let l = t.get(&sid, "/pa/session/limits").json();
    assert_eq!(
        (l.get("alt"), l.get("alt_down"), l.get("down")),
        (Some(&Json::Bool(true)), Some(&Json::Int(512)), Some(&Json::Int(4096)))
    );
    assert_eq!(t.get(&sid, "/api/v2/transfer/speedLimitsMode").text(), "1");
    assert_eq!(t.get(&sid, "/api/v2/transfer/downloadLimit").text(), "512");
    assert_eq!(t.pa(&sid, "/pa/session/limits", r#"{"down":"lots"}"#).status, 400);

    // shutdown
    assert!(!t.web.shutdown_requested());
    assert_eq!(t.pa(&sid, "/pa/session/shutdown", "").status, 204);
    assert!(t.web.shutdown_requested());
}

#[test]
fn native_commands_are_csrf_checked() {
    let t = Harness::start("native-csrf");
    let sid = t.login();
    let host = t.host();
    let origin = format!("http://{host}");
    // the custom header is required, with a same-origin Origin when one is sent
    let r = t.req(
        "POST",
        "/pa/torrents/start",
        &[("Cookie", &sid), ("Origin", &origin)],
        Body::Json(r#"{"all":true}"#),
    );
    assert_eq!(r.status, 403, "{}", r.text());
    assert!(s(r.json().get("error")).contains("X-Requested-With"), "{}", r.text());
    let r = t.req(
        "POST",
        "/pa/torrents/start",
        &[("Cookie", &sid), ("Origin", "http://evil.example"), ("X-Requested-With", "Rookparcel")],
        Body::Json(r#"{"all":true}"#),
    );
    assert_eq!(r.status, 403);
    assert_eq!(s(r.json().get("error")), "origin not allowed");
    let r = t.req(
        "POST",
        "/pa/torrents/start",
        &[("Cookie", &sid), ("Origin", "null"), ("X-Requested-With", "Rookparcel")],
        Body::Json(r#"{"all":true}"#),
    );
    assert_eq!(r.status, 403);
    // no session: forbidden before anything is parsed
    let r = t.req(
        "POST",
        "/pa/torrents/start",
        &[("X-Requested-With", "Rookparcel")],
        Body::Json(r#"{"all":true}"#),
    );
    assert_eq!(r.status, 403);
    assert_eq!(s(r.json().get("error")), "forbidden");
    assert_eq!(t.req("GET", "/pa/session/limits", &[], Body::None).status, 403);
    // the Statistics dialog's rows: a read, so the session alone does; refused without one
    let r = t.req("GET", "/pa/session/stats", &[], Body::None);
    assert_eq!(r.status, 403);
    assert_eq!(s(r.json().get("error")), "forbidden");
    let r = t.get(&sid, "/pa/session/stats");
    assert_eq!(r.status, 200, "{}", r.text());
    let stats = r.json();
    let Some(Json::Arr(rows)) = stats.get("rows") else { panic!("{stats:?}") };
    // the transfer cap's Today and Transfer Cap groups close the list (D108)
    assert_eq!(rows.len(), 20);
    assert_eq!(s(rows[0].get("h")), "All Time");
    assert_eq!(s(rows[14].get("h")), "Today");
    assert_eq!(s(rows[17].get("h")), "Transfer Cap");
    assert_eq!(s(rows[18].get("v")), "The transfer cap is off.");
    assert_eq!(s(rows[1].get("l")), "Uploaded:");
    assert!(rows[1].get("v").and_then(Json::as_str).is_some_and(|v| !v.is_empty()), "{stats:?}");
    assert_eq!(rows.iter().filter(|r| r.get("h").is_some()).count(), 5);
    assert!(rows.iter().all(|r| r.get("h").is_some() != (r.get("l").is_some() && r.get("v").is_some())));
    // it is a read only
    assert_eq!(t.pa(&sid, "/pa/session/stats", "{}").status, 404);
    // the real thing passes, header case and all
    let r = t.req(
        "POST",
        "/pa/torrents/start",
        &[("Cookie", &sid), ("Origin", &origin), ("x-requested-with", "rookparcel")],
        Body::Json(r#"{"all":true}"#),
    );
    assert_eq!(r.status, 204, "{}", r.text());
    // and without any Origin (curl) the header alone does
    assert_eq!(
        t.req(
            "POST",
            "/pa/torrents/start",
            &[("Cookie", &sid), ("X-Requested-With", "Rookparcel")],
            Body::Json(r#"{"all":true}"#)
        )
        .status,
        204
    );
    // the shim's rule is unchanged: Origin alone, 401 when wrong
    let r = t.req(
        "POST",
        "/api/v2/torrents/stop",
        &[("Cookie", &sid), ("Origin", "http://evil.example")],
        Body::Form("hashes=all"),
    );
    assert_eq!(r.status, 401);
}

// ---------------------------------------------------------------------------------------------
// Preferences (slice 6): GET / POST /pa/prefs

#[test]
fn native_prefs_model_and_partial_post() {
    let t = Harness::start("prefs-native");
    let sid = t.login();
    assert_eq!(t.req("GET", "/pa/prefs", &[], Body::None).status, 403);
    let r = t.get(&sid, "/pa/prefs");
    assert_eq!(r.status, 200);
    let m = r.json();
    let Some(Json::Arr(pages)) = m.get("pages") else { panic!("{}", m.to_json()) };
    let ids: Vec<&str> = pages.iter().map(|p| s(p.get("id"))).collect();
    assert_eq!(
        ids,
        [
            "general",
            "ui",
            "directories",
            "connection",
            "bandwidth",
            "bittorrent",
            // µTorrent's place for it (D108)
            "transfer_cap",
            "queueing",
            "scheduler",
            "webui",
            "gaming",
            "advanced",
            "diskcache",
            "trackers",
            "run_program"
        ]
    );
    let fields = m.get("fields").expect("fields");
    let Some(Json::Arr(advanced)) = m.get("advanced") else { panic!() };
    assert!(advanced.len() > 100);
    for id in advanced {
        assert!(fields.get(id.as_str().unwrap()).is_some(), "{} has no field", id.to_json());
    }
    let field = |id: &str| fields.get(id).unwrap_or_else(|| panic!("no field {id}")).clone();
    // the harness starts with DHT off; the default is on
    assert_eq!(field("enable_dht").get("value"), Some(&Json::Bool(false)));
    assert_eq!(field("enable_dht").get("default"), Some(&Json::Bool(true)));
    assert_eq!(s(field("enable_dht").get("label")), "Enable DHT Network");
    assert_eq!(s(field("enable_dht").get("type")), "bool");
    assert_eq!(s(field("webui.listen").get("value")), t.host());
    assert_eq!(field("webui.listen").get("readonly"), Some(&Json::Bool(true)));
    assert_eq!(s(field("dir.download").get("value")), t.dir.join("dl").to_string_lossy());
    assert_eq!(s(field("webui.password").get("type")), "password");
    assert_eq!(s(field("webui.password").get("value")), "");
    assert_eq!(
        field("proxy_kind").get("options").map(|o| matches!(o, Json::Arr(v) if v.len() == 4)),
        Some(true)
    );
    assert_eq!(field("connections_limit").get("min").and_then(Json::as_i64), Some(i32::MIN as i64));

    // bad fields: the first one is named
    let bad = |body: &str| {
        let r = t.pa(&sid, "/pa/prefs", body);
        assert_eq!(r.status, 400, "{body}: {}", r.text());
        s(r.json().get("error")).to_owned()
    };
    assert_eq!(bad(r#"{"connections_limit":"lots"}"#), "connections_limit: \"lots\" is not a number");
    assert_eq!(bad(r#"{"enable_dht":false,"nope":1}"#), "nope: unknown preference");
    assert_eq!(bad(r#"{"webui.listen":"x"}"#), "webui.listen: read-only");
    assert_eq!(bad(r#"{"listen_port":70000}"#), "listen_port: 70000 is outside 1..65535");
    assert_eq!(bad(r#"{"proxy_kind":2}"#), "proxy_hostname: Please enter the proxy server's address.");
    let ipf = bad(r#"{"ipfilter.enable":true,"ipfilter.path":"/no/such/list.dat"}"#);
    assert!(ipf.starts_with("ipfilter.path: "), "{ipf}");
    // nothing of a refused body is applied
    let m = t.get(&sid, "/pa/prefs").json();
    assert_eq!(m.get("fields").unwrap().get("enable_dht").unwrap().get("value"), Some(&Json::Bool(false)));

    // a valid partial change: applied at once, seen natively and through the shim, persisted
    let elsewhere = t.dir.join("elsewhere");
    let body = format!(
        r#"{{"connections_limit":77,"download_rate_limit":51200,"dir.download":"{}","webui.domain_list":"*.example","webui.password":"new-pass","webui.current_password":"{PASS}","ui.show_add_dialog":false,"bt.max_peers":50,"alt_up_limit":2048}}"#,
        elsewhere.to_string_lossy().replace('\\', "\\\\")
    );
    let r = t.pa(&sid, "/pa/prefs", &body);
    assert_eq!(r.status, 204, "{}", r.text());
    let m = t.get(&sid, "/pa/prefs").json();
    let fields = m.get("fields").unwrap();
    let value = |id: &str| fields.get(id).unwrap().get("value").cloned().unwrap();
    assert_eq!(value("connections_limit"), Json::Int(77));
    assert_eq!(value("download_rate_limit"), Json::Int(51200));
    assert_eq!(value("bt.max_peers"), Json::Int(50));
    assert_eq!(value("alt_up_limit"), Json::Int(2048));
    assert_eq!(value("ui.show_add_dialog"), Json::Bool(false));
    let p = t.get(&sid, "/api/v2/app/preferences").json();
    assert_eq!(p.get("max_connec").and_then(Json::as_i64), Some(77));
    assert_eq!(p.get("dl_limit").and_then(Json::as_i64), Some(50));
    assert_eq!(p.get("alt_up_limit").and_then(Json::as_i64), Some(2));
    assert_eq!(s(p.get("save_path")), elsewhere.to_string_lossy());
    assert_eq!(s(p.get("web_ui_domain_list")), "*.example");
    assert_eq!(t.get(&sid, "/api/v2/transfer/downloadLimit").text(), "51200");
    assert_eq!(t.get(&sid, "/pa/add").json().get("show_dialog"), Some(&Json::Bool(false)));
    let file = std::fs::read_to_string(t.dir.join("state").join(STATE_FILE)).unwrap();
    assert!(file.contains(r#""lt.connections_limit":"77""#), "{file}");
    assert!(file.contains(r#""ui.show_add_dialog":"0""#), "{file}");
    assert!(file.contains(r#""webui.domain_list":"*.example""#), "{file}");
    assert!(!file.contains("new-pass") && !file.contains("ui.close_to_tray"), "{file}");

    // the domain list took effect for the next request
    let mut sock = TcpStream::connect(t.addr).unwrap();
    let req = format!(
        "GET /api/v2/app/version HTTP/1.1\r\nHost: rebind.example:{}\r\nCookie: {sid}\r\nConnection: close\r\n\r\n",
        t.addr.port()
    );
    sock.write_all(req.as_bytes()).unwrap();
    let mut out = Vec::new();
    sock.read_to_end(&mut out).unwrap();
    assert_eq!(parse_response(&out).0.status, 200);

    // the password changed: the old one fails, the new one logs in
    let r = t.req("POST", "/api/v2/auth/login", &[], Body::Form(&format!("username=admin&password={PASS}")));
    assert_eq!(r.text(), "Fails.");
    let r = t.req("POST", "/api/v2/auth/login", &[], Body::Form("username=admin&password=new-pass"));
    assert_eq!(r.text(), "Ok.");

    // the shim's setPreferences lands on the same state (and clamps as before)
    let set =
        r#"{"max_connec":-5,"encryption":1,"web_ui_domain_list":"","web_ui_current_password":"new-pass"}"#;
    assert_eq!(t.post(&sid, "/api/v2/app/setPreferences", &format!("json={}", enc(set))).status, 200);
    let m = t.get(&sid, "/pa/prefs").json();
    let fields = m.get("fields").unwrap();
    let value = |id: &str| fields.get(id).unwrap().get("value").cloned().unwrap();
    assert_eq!(value("connections_limit"), Json::Int(-1));
    assert_eq!(value("enc_out"), Json::Int(2), "Forced");
    assert_eq!(value("enc_legacy"), Json::Bool(false));
    assert_eq!(value("webui.domain_list"), Json::Str(String::new()));
    // an empty body changes nothing and is fine
    assert_eq!(t.pa(&sid, "/pa/prefs", "{}").status, 204);
}

#[test]
fn native_prefs_survive_a_restart() {
    let dir = temp_dir("prefs-restart");
    // a state file from before slice 6: the shim's keys under `preferences`, migrated once
    let state = dir.join("state");
    std::fs::create_dir_all(&state).unwrap();
    std::fs::write(state.join(STATE_FILE), r#"{"preferences":{"dl_limit":100,"no_such":1}}"#).unwrap();
    let port = 47123i64;
    let download = dir.join("restart-dl");
    {
        let t = Harness::start_in(dir.clone(), Some(PASS));
        let sid = t.login();
        assert_eq!(t.get(&sid, "/api/v2/transfer/downloadLimit").text(), "102400");
        let file = std::fs::read_to_string(state.join(STATE_FILE)).unwrap();
        assert!(
            !file.contains("preferences") && file.contains(r#""lt.download_rate_limit":"102400""#),
            "{file}"
        );

        let body = format!(
            r#"{{"listen_port":{port},"dir.download":"{}","enable_lsd":true,"webui.session_timeout":120,"webui.theme":"dark","webui.current_password":"{PASS}"}}"#,
            download.to_string_lossy().replace('\\', "\\\\")
        );
        let r = t.pa(&sid, "/pa/prefs", &body);
        assert_eq!(r.status, 204, "{}", r.text());
        let p = t.get(&sid, "/api/v2/app/preferences").json();
        assert_eq!(p.get("listen_port").and_then(Json::as_i64), Some(port));
        assert_eq!(s(p.get("save_path")), download.to_string_lossy());
        assert_eq!(p.get("lsd"), Some(&Json::Bool(true)));
        let m = t.get(&sid, "/pa/prefs").json();
        let li = m.get("fields").unwrap().get("listen_interfaces").unwrap().get("value").cloned();
        assert_eq!(li, Some(Json::Str(format!("127.0.0.1:{port}"))));
        // keep the directory for the second run: the harness removes this one instead
        let mut t = t;
        t.dir = temp_dir("prefs-restart-scratch");
    }
    let t = Harness::start_in(dir, None);
    let sid = t.login();
    let m = t.get(&sid, "/pa/prefs").json();
    let fields = m.get("fields").unwrap();
    let value = |id: &str| fields.get(id).unwrap().get("value").cloned().unwrap();
    assert_eq!(value("listen_port"), Json::Int(port));
    assert_eq!(value("dir.download"), Json::Str(download.to_string_lossy().into_owned()));
    assert_eq!(value("enable_lsd"), Json::Bool(true));
    assert_eq!(value("webui.session_timeout"), Json::Int(120));
    assert_eq!(value("webui.theme"), Json::Str("dark".into()));
    assert_eq!(value("download_rate_limit"), Json::Int(102400));
    // the harness's own settings that were never stored are kept (DHT off)
    assert_eq!(value("enable_dht"), Json::Bool(false));
    let p = t.get(&sid, "/api/v2/app/preferences").json();
    assert_eq!(p.get("listen_port").and_then(Json::as_i64), Some(port));
    assert_eq!(s(p.get("save_path")), download.to_string_lossy());
    assert_eq!(t.get(&sid, "/api/v2/transfer/downloadLimit").text(), "102400");
}

/// The Connection page's network rule (D54): the drop-down, the range box and "pause while it
/// matches nothing".
fn network_fields(t: &Harness, sid: &str) -> (String, String, bool) {
    let m = t.get(sid, "/pa/prefs").json();
    let fields = m.get("fields").unwrap();
    let value = |id: &str| fields.get(id).unwrap().get("value").cloned().unwrap();
    let text = |id: &str| value(id).as_str().unwrap().to_owned();
    (
        text("net.network_choice"),
        text("net.network_range"),
        value("net.pause_when_missing") == Json::Bool(true),
    )
}

/// The network rule's rows are stored under their own keys (`net.network_rule`,
/// `net.pause_when_missing`, as the desktop client keeps them) and read back at the next start,
/// before the engine starts too: given with `--network` (stored with the preferences) or set on
/// the Connection page. The `lt.net.*` keys of nox up to 1.2.54 are taken, and written beside
/// the new ones so those versions keep the rule after a downgrade.
#[test]
fn a_network_rule_survives_a_restart() {
    let dir = temp_dir("network-rule");
    let state = dir.join("state");
    let file = state.join(STATE_FILE);
    let rule = "range:10.99.0.0/16";
    let ranged = ("range".to_owned(), "10.99.0.0/16".to_owned(), false);
    let before_engine = || {
        let mut s = Harness::settings();
        rookparcel_nox::webui::stored_settings(&state, &mut s).unwrap();
        (s.network_rule, s.network_pause_when_missing)
    };
    // `--network range:10.99.0.0/16 --no-pause-when-missing`, then a change on the pages
    {
        let settings =
            Settings { network_rule: rule.into(), network_pause_when_missing: false, ..Harness::settings() };
        let t = Harness::start_with(dir.clone(), settings);
        let sid = t.login();
        assert_eq!(network_fields(&t, &sid), ranged);
        assert_eq!(t.pa(&sid, "/pa/prefs", r#"{"connections_limit":77}"#).status, 204);
        let saved = std::fs::read_to_string(&file).unwrap();
        assert!(saved.contains(r#""net.network_rule":"range:10.99.0.0/16""#), "{saved}");
        assert!(
            saved.contains(r#""net.pause_when_missing":"false""#)
                && saved.contains(r#""lt.net.network_rule":"range:10.99.0.0/16""#),
            "{saved}"
        );
        let mut t = t;
        t.dir = temp_dir("network-rule-scratch");
    }
    // started again without --network: the stored rule
    assert_eq!(before_engine(), (rule.to_owned(), false));
    {
        let t = Harness::start_in(dir.clone(), None);
        let sid = t.login();
        assert_eq!(network_fields(&t, &sid), ranged);
        // set on the Connection page
        let r = t.pa(&sid, "/pa/prefs", r#"{"net.network_choice":"vpn","net.pause_when_missing":true}"#);
        assert_eq!(r.status, 204, "{}", r.text());
        let saved = std::fs::read_to_string(&file).unwrap();
        assert!(saved.contains(r#""net.network_rule":"vpn""#), "{saved}");
        assert!(
            saved.contains(r#""net.pause_when_missing":"true""#)
                && saved.contains(r#""lt.net.network_rule":"vpn""#),
            "{saved}"
        );
        let mut t = t;
        t.dir = temp_dir("network-rule-scratch");
    }
    assert_eq!(before_engine(), ("vpn".to_owned(), true));
    {
        let t = Harness::start_in(dir.clone(), None);
        let sid = t.login();
        assert_eq!(network_fields(&t, &sid), ("vpn".to_owned(), String::new(), true));
        let mut t = t;
        t.dir = temp_dir("network-rule-scratch");
    }
    // the keys nox up to 1.2.54 wrote: taken at start, and written again beside the new ones
    std::fs::write(
        &file,
        r#"{"options":{"lt.net.network_rule":"range:10.99.0.0/16","lt.net.pause_when_missing":"false"}}"#,
    )
    .unwrap();
    assert_eq!(before_engine(), (rule.to_owned(), false));
    let t = Harness::start_in(dir, Some(PASS));
    let sid = t.login();
    assert_eq!(network_fields(&t, &sid), ranged);
    assert_eq!(t.pa(&sid, "/pa/prefs", r#"{"connections_limit":78}"#).status, 204);
    let saved = std::fs::read_to_string(&file).unwrap();
    assert!(saved.contains(r#""net.network_rule":"range:10.99.0.0/16""#), "{saved}");
    assert!(saved.contains(r#""net.pause_when_missing":"false""#), "{saved}");
    assert!(saved.contains(r#""lt.net.pause_when_missing":"false""#), "{saved}");
}

/// A `webui.json` that is there but cannot be read stops the start, with a password given or
/// not (the Docker entrypoint passes `--webui-pass` at every start), naming the file, and is left
/// as it was; one with a byte order mark is read, and a missing one is a first start.
#[test]
fn a_damaged_state_file_stops_the_start_and_is_kept() {
    let dir = temp_dir("damaged-state");
    let state = dir.join("state");
    std::fs::create_dir_all(&state).unwrap();
    let file = state.join(STATE_FILE);
    let session =
        Session::start_mock(Harness::settings(), MockConfig { initial_torrents: 0, ..MockConfig::default() });
    let start = |password: Option<&str>| {
        let mut c = Config::new(
            "127.0.0.1:0".parse().unwrap(),
            Harness::settings(),
            dir.join("dl").to_string_lossy(),
        );
        c.password = password.map(str::to_owned);
        c.state_dir = Some(state.clone());
        c.pbkdf2_iterations = 2;
        WebUi::start(session.handle(), c)
    };
    let stored = |s: &mut Settings| rookparcel_nox::webui::stored_settings(&state, s);
    let named = format!("cannot read {}: ", file.display());
    // cut short, not an object, empty, not UTF-8
    let cases: [&[u8]; 4] = [
        br#"{"username":"admin","options":{"lt.proxy_hostname":"proxy.example""#,
        b"[1,2]",
        b"",
        b"\xff\xfe{}",
    ];
    for damaged in cases {
        std::fs::write(&file, damaged).unwrap();
        for password in [None, Some(PASS)] {
            let e = start(password).err().expect("a damaged file is refused");
            assert_eq!(e.kind(), std::io::ErrorKind::InvalidData);
            let text = e.to_string();
            assert!(text.starts_with(&named) && text.contains("Fix the file or move it away"), "{text}");
        }
        let e = stored(&mut Settings::default()).unwrap_err();
        assert!(e.starts_with(&named) && e.ends_with("so that it would not overwrite it."), "{e}");
        assert_eq!(std::fs::read(&file).unwrap(), damaged, "the file is left as it was");
    }
    // one that cannot be opened at all: a folder in its place
    std::fs::remove_file(&file).unwrap();
    std::fs::create_dir(&file).unwrap();
    assert!(start(Some(PASS)).err().expect("refused").to_string().starts_with(&named));
    assert!(stored(&mut Settings::default()).is_err());
    std::fs::remove_dir(&file).unwrap();
    // with a byte order mark, as an editor may save it
    std::fs::write(&file, "\u{feff}{\"options\":{\"lt.enable_dht\":\"false\"}}").unwrap();
    let mut s = Settings::default();
    stored(&mut s).unwrap();
    assert!(!s.enable_dht);
    drop(start(Some(PASS)).unwrap());
    // none: a first start, with a temporary password, and the file made
    std::fs::remove_file(&file).unwrap();
    let mut s = Settings::default();
    stored(&mut s).unwrap();
    assert_eq!(s, Settings::default());
    let web = start(None).unwrap();
    assert!(web.temporary_password().is_some());
    drop(web);
    assert!(file.is_file());
    session.shutdown();
    let _ = std::fs::remove_dir_all(&dir);
}

/// `rookparcel-nox run --webui` with a damaged `webui.json` exits with an error naming the file
/// before the engine starts, also with `--webui-pass` (as the Docker image starts it), and leaves
/// the file as it was.
#[test]
fn nox_does_not_start_on_a_damaged_state_file() {
    let dir = temp_dir("nox-damaged-state");
    let state = dir.join("state");
    std::fs::create_dir_all(&state).unwrap();
    let file = state.join(STATE_FILE);
    let damaged = r#"{"username":"admin","options":{"lt.proxy_hostname":"proxy.example""#;
    std::fs::write(&file, damaged).unwrap();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_rookparcel-nox"))
        .arg("run")
        .arg("--state-dir")
        .arg(&state)
        .args(["--webui", "127.0.0.1:0", "--webui-pass", PASS, "--listen", "127.0.0.1:0"])
        .args(["--no-update-check", "--seconds", "5"])
        .current_dir(&dir)
        .stdin(std::process::Stdio::null())
        // the user's own folders out of reach (the former name's are moved from there at start)
        .env("APPDATA", &dir)
        .env("HOME", &dir)
        .env("XDG_DATA_HOME", &dir)
        .env("XDG_CONFIG_HOME", &dir)
        .env_remove("STATE_DIRECTORY")
        .env_remove("CONFIGURATION_DIRECTORY")
        .output()
        .unwrap();
    let (stdout, stderr) = (String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert_eq!(out.status.code(), Some(1), "{stdout}\n{stderr}");
    let named = format!("error: cannot read {}: ", file.display());
    assert!(stderr.contains(&named) && stderr.contains("nox did not start"), "{stderr}");
    assert!(!stdout.contains("* Web UI:"), "{stdout}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), damaged);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Waits until `f` holds (files appearing or going away in the `.torrent` folders).
fn wait_until(what: &str, f: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !f() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn torrent_folders_store_copies_and_auto_load() {
    let t = Harness::start("torrent-folders");
    let sid = t.login();
    let (store, watch) = (t.dir.join("store"), t.dir.join("watch"));
    std::fs::create_dir_all(&watch).unwrap();
    let esc = |p: &PathBuf| p.to_string_lossy().replace('\\', "\\\\");
    // a box without its folder is refused, naming the folder
    let r = t.pa(&sid, "/pa/prefs", r#"{"dir.autoload":true}"#);
    assert_eq!(r.status, 400);
    assert!(r.text().contains("dir.autoload_dir"), "{}", r.text());
    let body = format!(
        r#"{{"dir.store_torrents":true,"dir.torrents":"{}","dir.autoload":true,"dir.autoload_dir":"{}"}}"#,
        esc(&store),
        esc(&watch)
    );
    let r = t.pa(&sid, "/pa/prefs", &body);
    assert_eq!(r.status, 204, "{}", r.text());
    let m = t.get(&sid, "/pa/prefs").json();
    let field = |id: &str| m.get("fields").unwrap().get(id).unwrap().get("value").cloned().unwrap();
    assert_eq!(field("dir.autoload"), Json::Bool(true));
    assert_eq!(field("dir.torrents"), Json::Str(store.to_string_lossy().into_owned()));

    // added through the page: a copy named after the torrent
    let (bytes, hash) = torrent_named("folders-added", None);
    assert_eq!(t.pa_upload(&sid, "/pa/add", r#"{"start":false}"#, &bytes).status, 204);
    t.wait_for(&sid, &hash, "the added torrent", |_| true);
    wait_until("the stored copy", || store.join("folders-added.torrent").exists());
    assert_eq!(std::fs::read(store.join("folders-added.torrent")).unwrap(), bytes);

    // The duplicate is processed first. Its .loaded name already belongs to someone else.
    let duplicate = watch.join("already.torrent");
    let occupied = watch.join("already.torrent.loaded");
    std::fs::write(&occupied, b"keep").unwrap();
    std::fs::write(&duplicate, &bytes).unwrap();

    // dropped into the watched folder: added without a dialog, renamed to .torrent.loaded
    let (bytes, hash) = torrent_named("folders-auto", None);
    std::fs::write(watch.join("dropped.torrent"), &bytes).unwrap();
    t.wait_for(&sid, &hash, "the auto-loaded torrent", |_| true);
    wait_until("the .loaded rename", || watch.join("dropped.torrent.loaded").exists());
    assert!(!watch.join("dropped.torrent").exists());
    assert_eq!(std::fs::read(&occupied).unwrap(), b"keep");
    assert_eq!(
        std::fs::read(&duplicate).unwrap(),
        std::fs::read(store.join("folders-added.torrent")).unwrap()
    );
    wait_until("the auto-loaded copy", || store.join("folders-auto.torrent").exists());

    // with "Delete loaded .torrents" the file goes; one already in the list is finished too
    let r = t.pa(&sid, "/pa/prefs", r#"{"dir.autoload_delete":true}"#);
    assert_eq!(r.status, 204, "{}", r.text());
    std::fs::write(watch.join("again.torrent"), &bytes).unwrap();
    wait_until("the duplicate deleted", || !watch.join("again.torrent").exists());
    let (bytes, hash) = torrent_named("folders-deleted", None);
    std::fs::write(watch.join("gone.torrent"), &bytes).unwrap();
    t.wait_for(&sid, &hash, "the third torrent", |_| true);
    wait_until("the file deleted", || !watch.join("gone.torrent").exists());
    assert!(!watch.join("gone.torrent.loaded").exists());

    // a file that is not a torrent stays where it is
    std::fs::write(watch.join("broken.torrent"), b"not bencode").unwrap();
    std::thread::sleep(Duration::from_secs(5));
    assert!(watch.join("broken.torrent").exists());
}

fn complete_download(t: &Harness, sid: &str, name: &str, hash: &str) {
    let data = t.dir.join("dl").join(name);
    std::fs::create_dir_all(&data).unwrap();
    let all = torrent_data();
    std::fs::write(data.join("a.bin"), &all[..40_000]).unwrap();
    std::fs::write(data.join("b.bin"), &all[40_000..]).unwrap();
    assert_eq!(t.post(sid, "/api/v2/torrents/recheck", &format!("hashes={hash}")).status, 200);
    t.wait_for(sid, hash, "complete", |x| matches!(s(x.get("state")), "uploading" | "stalledUP"));
}

#[test]
fn torrent_folders_move_the_original_and_keep_a_later_edit() {
    let t = Harness::start("torrent-move");
    let sid = t.login();
    let (store, done) = (t.dir.join("store"), t.dir.join("done"));
    std::fs::create_dir(&done).unwrap();
    let prefs = Json::obj()
        .with("dir.store_torrents", true)
        .with("dir.torrents", store.to_string_lossy().as_ref())
        .with("dir.move_torrents", true)
        .with("dir.finished_torrents", done.to_string_lossy().as_ref());
    assert_eq!(t.pa(&sid, "/pa/prefs", &prefs.to_json()).status, 204);
    // Editing the announce URL leaves the info-hash unchanged.
    let edited = torrent_named("edited", Some("https://example.invalid/announce")).0;
    for name in ["edited", "original"] {
        let (bytes, hash) = torrent_named(name, None);
        assert_eq!(t.pa_upload(&sid, "/pa/add", r#"{"start":true}"#, &bytes).status, 204);
        t.wait_for(&sid, &hash, "downloading", |x| matches!(s(x.get("state")), "stalledDL" | "downloading"));
        let src = store.join(format!("{name}.torrent"));
        assert_eq!(std::fs::read(&src).unwrap(), bytes);
        if name == "edited" {
            std::fs::write(&src, &edited).unwrap();
        } else {
            std::fs::write(done.join("original.torrent"), b"keep").unwrap();
        }
        complete_download(&t, &sid, name, &hash);
    }
    wait_until("the second completion", || done.join("original.1.torrent").is_file());
    assert!(!store.join("original.torrent").exists());
    assert_eq!(std::fs::read(done.join("original.torrent")).unwrap(), b"keep");
    assert_eq!(std::fs::read(done.join("original.1.torrent")).unwrap(), torrent_named("original", None).0);
    assert_eq!(std::fs::read(store.join("edited.torrent")).unwrap(), edited);
    assert!(!done.join("edited.torrent").exists());
}

#[test]
fn torrent_folders_honor_new_save_roots_for_both_locations() {
    for outside_source in [false, true] {
        let dir = temp_dir("torrent-roots");
        let (root, outside) = (dir.join("dl"), dir.join("outside"));
        let inside = root.join("copies");
        let (store, done) = if outside_source { (&outside, &inside) } else { (&inside, &outside) };
        let state = dir.join("state");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir(&state).unwrap();
        let options = Json::obj()
            .with("dir.store_torrents", "1")
            .with("dir.torrents", store.to_string_lossy().as_ref())
            .with("dir.move_torrents", "1")
            .with("dir.finished_torrents", done.to_string_lossy().as_ref());
        std::fs::write(state.join(STATE_FILE), Json::obj().with("options", options).to_json()).unwrap();
        let t = Harness::start_rooted(dir, Some(PASS), vec![root]);
        let sid = t.login();
        let (bytes, hash) = torrent_named("roots", None);
        assert_eq!(t.pa_upload(&sid, "/pa/add", r#"{"start":true}"#, &bytes).status, 204);
        t.wait_for(&sid, &hash, "downloading", |x| matches!(s(x.get("state")), "stalledDL" | "downloading"));
        complete_download(&t, &sid, "roots", &hash);
        assert!(!outside.exists());
        assert_eq!(inside.join("roots.torrent").is_file(), !outside_source);
    }
}

/// SEC-05: an auto-load folder stored before `--webui-save-root` was given, outside the roots,
/// is not watched, so "Delete loaded .torrents" deletes nothing there.
#[test]
fn an_autoload_folder_outside_the_save_roots_is_not_watched() {
    let dir = temp_dir("autoload-outside");
    let (root, outside) = (dir.join("media"), dir.join("outside"));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    let state = dir.join("state");
    std::fs::create_dir_all(&state).unwrap();
    let options = Json::obj()
        .with("dir.autoload", "1")
        .with("dir.autoload_dir", outside.to_string_lossy().as_ref())
        .with("dir.autoload_delete", "1");
    std::fs::write(state.join(STATE_FILE), Json::obj().with("options", options).to_json()).unwrap();
    let t = Harness::start_rooted(dir.clone(), Some(PASS), vec![root.clone()]);
    let sid = t.login();
    let (bytes, hash) = torrent_named("autoload-outside", None);
    let file = outside.join("dropped.torrent");
    std::fs::write(&file, &bytes).unwrap();
    std::thread::sleep(Duration::from_secs(6));
    assert!(file.exists(), "a file outside the roots was deleted");
    let list = t.get(&sid, "/api/v2/torrents/info").text();
    assert!(!list.contains(&hash), "{list}");
    // the stored folder is still the preference: it is the watching that stopped
    let m = t.get(&sid, "/pa/prefs").json();
    let field = |id: &str| m.get("fields").unwrap().get(id).unwrap().get("value").cloned().unwrap();
    assert_eq!(field("dir.autoload"), Json::Bool(true));
    assert_eq!(field("dir.autoload_dir"), Json::Str(outside.to_string_lossy().into_owned()));
}

/// Properties on a selection larger than the reply cache: every torrent's tracker list is
/// asked for and read back (a missing one would load the box blank).
#[test]
fn torrent_properties_on_a_whole_library() {
    let t = Harness::start_mock("properties-all", 300, 0.0, 0);
    let sid = t.login();
    let deadline = Instant::now() + Duration::from_secs(10);
    let all = || t.get(&sid, "/pa/torrents/properties?all=1").json();
    while all().get("count").and_then(Json::as_i64) != Some(300) {
        assert!(Instant::now() < deadline, "the library never loaded");
        std::thread::sleep(Duration::from_millis(50));
    }
    let tracker = |p: &Json| s(p.get("fields").and_then(|f| f.get("trackers"))).to_owned();
    assert_eq!(tracker(&all()), "", "the generated lists differ");
    let body = r#"{"all":true,"fields":{"trackers":"udp://one.example:1/announce"}}"#;
    let r = t.pa(&sid, "/pa/torrents/properties", body);
    assert_eq!(r.status, 204, "{}", r.text());
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let p = all();
        if tracker(&p) == "udp://one.example:1/announce" {
            break;
        }
        assert!(Instant::now() < deadline, "{}", p.to_json());
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn torrent_properties_and_the_shims_tracker_and_share_limit_edits() {
    let t = Harness::start("properties");
    let sid = t.login();
    let (bytes, hash) = torrent_with(Some("udp://127.0.0.1:9/announce"));
    let (body, boundary) = multipart(&[("paused", "true")], &bytes);
    let r = t.req("POST", "/api/v2/torrents/add", &[("Cookie", &sid)], Body::Multipart(&body, boundary));
    assert_eq!(r.status, 200);
    t.wait_for(&sid, &hash, "the added torrent", |x| s(x.get("name")) == "webui-test");
    let props = || t.get(&sid, &format!("/pa/torrents/properties?ids={hash}")).json();
    let field = |p: &Json, k: &str| s(p.get("fields").and_then(|f| f.get(k))).to_owned();
    let p = props();
    assert_eq!(p.get("count").and_then(Json::as_i64), Some(1));
    assert_eq!(field(&p, "trackers"), "udp://127.0.0.1:9/announce");
    assert_eq!(field(&p, "upload_kib"), "0");
    assert_eq!((field(&p, "override_goal"), field(&p, "dht")), ("off".to_owned(), "on".to_owned()));
    assert_eq!(t.get(&sid, "/pa/torrents/properties?ids=00").status, 404);
    // the page's dialog title and double-click
    assert_eq!(s(p.get("name")), "webui-test");
    assert_eq!(p.get("finished").and_then(Json::as_bool), Some(false));

    // several torrents, and the page's Ctrl+A: `all=1` with the view's filter
    let (other_bytes, other) = torrent_named("other-props", Some("udp://127.0.0.1:9/other"));
    let (body, boundary) = multipart(&[("paused", "true")], &other_bytes);
    let r = t.req("POST", "/api/v2/torrents/add", &[("Cookie", &sid)], Body::Multipart(&body, boundary));
    assert_eq!(r.status, 200);
    t.wait_for(&sid, &other, "the second torrent", |x| s(x.get("name")) == "other-props");
    let both = t.get(&sid, &format!("/pa/torrents/properties?ids={hash},{other}")).json();
    assert_eq!(both.get("count").and_then(Json::as_i64), Some(2));
    assert_eq!(field(&both, "trackers"), "", "differing trackers load blank");
    assert_eq!(field(&both, "dht"), "on");
    assert!(both.get("name").is_none(), "no name for several");
    let all = t.get(&sid, "/pa/torrents/properties?all=1").json();
    assert_eq!(all.get("count").and_then(Json::as_i64), Some(2));
    let one = t.get(&sid, "/pa/torrents/properties?all=1&category=all&search=OTHER").json();
    assert_eq!((one.get("count").and_then(Json::as_i64), s(one.get("name"))), (Some(1), "other-props"));
    assert_eq!(field(&one, "trackers"), "udp://127.0.0.1:9/other");
    assert_eq!(t.get(&sid, "/pa/torrents/properties?all=1&label=").status, 200, "No Label");
    assert_eq!(t.get(&sid, "/pa/torrents/properties?all=1&search=zzz").status, 404);
    assert_eq!(t.get(&sid, "/pa/torrents/properties?all=1&category=bogus").status, 400);
    let r = t.pa(
        &sid,
        "/pa/torrents/properties",
        r#"{"all":true,"filter":{"search":"other"},"fields":{"pex":"off"}}"#,
    );
    assert_eq!(r.status, 204, "{}", r.text());
    let deadline = Instant::now() + Duration::from_secs(10);
    while field(&t.get(&sid, &format!("/pa/torrents/properties?ids={other}")).json(), "pex") != "off" {
        assert!(Instant::now() < deadline, "pex never went off");
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(field(&props(), "pex"), "on", "outside the filter");
    let mixed = t.get(&sid, &format!("/pa/torrents/properties?ids={hash},{other}")).json();
    assert_eq!(field(&mixed, "pex"), "mixed");
    let r = t.pa(&sid, "/pa/torrents/remove", &format!(r#"{{"ids":["{other}"]}}"#));
    assert_eq!(r.status, 204, "{}", r.text());

    // the dialog's OK: only the fields sent change
    let body = format!(
        r#"{{"ids":["{hash}"],"fields":{{"trackers":"udp://127.0.0.1:9/announce\n\nhttp://127.0.0.1:9/b","upload_kib":"7","override_goal":"on","goal_ratio":"250","dht":"off"}}}}"#
    );
    let r = t.pa(&sid, "/pa/torrents/properties", &body);
    assert_eq!(r.status, 204, "{}", r.text());
    let deadline = Instant::now() + Duration::from_secs(10);
    let p = loop {
        let p = props();
        if field(&p, "upload_kib") == "7" && field(&p, "dht") == "off" {
            break p;
        }
        assert!(Instant::now() < deadline, "{}", p.to_json());
        std::thread::sleep(Duration::from_millis(50));
    };
    assert_eq!(field(&p, "trackers"), "udp://127.0.0.1:9/announce\n\nhttp://127.0.0.1:9/b");
    assert_eq!(field(&p, "override_goal"), "on");
    assert_eq!((field(&p, "goal_ratio"), field(&p, "goal_minutes")), ("250".to_owned(), "0".to_owned()));
    let bad = format!(r#"{{"ids":["{hash}"],"fields":{{"trackers":"nope"}}}}"#);
    let r = t.pa(&sid, "/pa/torrents/properties", &bad);
    assert_eq!(r.status, 400);
    assert!(s(r.json().get("error")).starts_with("trackers:"), "{}", r.text());
    let bogus = format!(r#"{{"ids":["{hash}"],"fields":{{"bogus":"1"}}}}"#);
    assert_eq!(t.pa(&sid, "/pa/torrents/properties", &bogus).status, 400);

    // the shim's tracker edits
    let urls = || -> Vec<String> {
        let Json::Arr(v) = t.get(&sid, &format!("/api/v2/torrents/trackers?hash={hash}")).json() else {
            panic!("a list")
        };
        v.iter().map(|x| s(x.get("url")).to_owned()).filter(|u| !u.starts_with("** [")).collect()
    };
    let edit = |orig: &str, new: &str| {
        let q = format!("hash={hash}&origUrl={}&newUrl={}", enc(orig), enc(new));
        t.post(&sid, "/api/v2/torrents/editTracker", &q).status
    };
    assert_eq!(edit("http://127.0.0.1:9/b", "http://127.0.0.1:9/c"), 200);
    assert_eq!(urls(), ["udp://127.0.0.1:9/announce", "http://127.0.0.1:9/c"]);
    assert_eq!(edit("http://127.0.0.1:9/b", "http://127.0.0.1:9/d"), 409, "the old URL is gone");
    assert_eq!(edit("http://127.0.0.1:9/c", "udp://127.0.0.1:9/announce"), 409, "the new one is there");
    assert_eq!(edit("http://127.0.0.1:9/c", "not a url"), 400);
    let add = format!("hash={hash}&urls={}", enc("udp://x.example:1\nudp://y.example:2\nnot-a-url"));
    assert_eq!(t.post(&sid, "/api/v2/torrents/addTrackers", &add).status, 200);
    assert_eq!(urls().len(), 4);
    let remove = format!("hash={hash}&urls={}", enc("udp://x.example:1|udp://y.example:2"));
    assert_eq!(t.post(&sid, "/api/v2/torrents/removeTrackers", &remove).status, 200);
    assert_eq!(urls(), ["udp://127.0.0.1:9/announce", "http://127.0.0.1:9/c"]);
    assert_eq!(t.post(&sid, "/api/v2/torrents/removeTrackers", &remove).status, 409);
    assert_eq!(t.post(&sid, "/api/v2/torrents/editTracker", "hash=00&origUrl=a&newUrl=b").status, 404);

    // setShareLimits: the torrent's own seeding goal (-1 = no target, -2 = the default)
    let limits =
        |q: &str| t.post(&sid, "/api/v2/torrents/setShareLimits", &format!("hashes={hash}&{q}")).status;
    assert_eq!(limits("ratioLimit=-1&seedingTimeLimit=30"), 200);
    let p = props();
    assert_eq!(field(&p, "override_goal"), "on");
    assert_eq!((field(&p, "goal_ratio"), field(&p, "goal_minutes")), ("0".to_owned(), "30".to_owned()));
    assert_eq!(limits("ratioLimit=1.5&seedingTimeLimit=-2"), 200);
    let p = props();
    assert_eq!((field(&p, "goal_ratio"), field(&p, "goal_minutes")), ("150".to_owned(), "0".to_owned()));
    assert_eq!(limits("ratioLimit=-2&seedingTimeLimit=-2"), 200);
    assert_eq!(field(&props(), "override_goal"), "off");
    assert_eq!(limits("ratioLimit=1"), 400);

    // the seeding goal is on the Queueing page
    let r =
        t.pa(&sid, "/pa/prefs", r#"{"queue.seed_ratio":0,"queue.seed_limit":true,"queue.seed_limit_kib":5}"#);
    assert_eq!(r.status, 204, "{}", r.text());
    let m = t.get(&sid, "/pa/prefs").json();
    let pref = |id: &str| m.get("fields").unwrap().get(id).unwrap().get("value").cloned().unwrap();
    assert_eq!((pref("queue.seed_ratio"), pref("queue.seed_limit")), (Json::Int(0), Json::Bool(true)));
}

/// What Sonarr, Radarr and Prowlarr need for Remove Completed (docs/INTEGRATIONS.md gaps 1-2):
/// the share limits they send with `torrents/add` become the torrent's own seeding goal, and
/// `torrents/info`, `sync/maindata` and `app/preferences` report the limits back.
#[test]
fn the_arr_apps_share_limits_round_trip() {
    let t = Harness::start("arr-limits");
    let sid = t.login();
    let num = |v: Option<&Json>| v.and_then(Json::as_f64).unwrap_or(f64::NAN);
    let limits = |x: &Json| (num(x.get("ratio_limit")), num(x.get("seeding_time_limit")));

    // the global seeding goal (150 %) is not in force until its box is ticked: no limit yet
    let p = t.get(&sid, "/api/v2/app/preferences").json();
    assert_eq!(p.get("max_ratio_enabled").and_then(Json::as_bool), Some(false));
    assert_eq!(num(p.get("max_ratio")), 1.5);
    // ticked with a rate of 0 it stops, which is qBittorrent's share limit
    let r = t.pa(&sid, "/pa/prefs", r#"{"queue.seed_limit":true,"queue.seed_limit_kib":0}"#);
    assert_eq!(r.status, 204, "{}", r.text());
    let p = t.get(&sid, "/api/v2/app/preferences").json();
    assert_eq!(p.get("max_ratio_enabled").and_then(Json::as_bool), Some(true));
    assert_eq!(num(p.get("max_ratio")), 1.5);
    assert_eq!(p.get("max_seeding_time_enabled").and_then(Json::as_bool), Some(false));
    assert_eq!(num(p.get("max_seeding_time")), -1.0);
    assert_eq!(num(p.get("max_ratio_act")), 0.0, "stop, never remove");

    // as an *arr adds: capitalised booleans, limits beside the file
    let (bytes, hash) = torrent_with(None);
    let fields =
        [("stopped", "True"), ("category", "tv-sonarr"), ("ratioLimit", "2.5"), ("seedingTimeLimit", "60")];
    let (body, boundary) = multipart(&fields, &bytes);
    let r = t.req("POST", "/api/v2/torrents/add", &[("Cookie", &sid)], Body::Multipart(&body, boundary));
    assert_eq!((r.status, r.text()), (200, "Ok.".to_owned()));
    let x = t.wait_for(&sid, &hash, "the added torrent", |x| s(x.get("name")) == "webui-test");
    assert_eq!(limits(&x), (2.5, 60.0));
    assert_eq!(s(x.get("category")), "tv-sonarr");

    // `setShareLimits`: -1 is no target, -2 the default's (150 %, no time: -1 again)
    let rid = t.get(&sid, "/api/v2/sync/maindata?rid=0").json().get("rid").and_then(Json::as_i64).unwrap();
    let set = |q: &str| t.post(&sid, "/api/v2/torrents/setShareLimits", &format!("hashes={hash}&{q}")).status;
    assert_eq!(set("ratioLimit=-1&seedingTimeLimit=90"), 200);
    let info = || t.get(&sid, &format!("/api/v2/torrents/info?hashes={hash}")).json();
    let first = |j: Json| match j {
        Json::Arr(v) => v.into_iter().next().expect("the torrent"),
        other => panic!("a list: {}", other.to_json()),
    };
    assert_eq!(limits(&first(info())), (-1.0, 90.0));
    let md = t.get(&sid, &format!("/api/v2/sync/maindata?rid={rid}")).json();
    let diff = md.get("torrents").and_then(|ts| ts.get(&hash)).cloned().expect("the change is sent");
    assert_eq!(limits(&diff), (-1.0, 90.0));
    assert_eq!(set("ratioLimit=3&seedingTimeLimit=-2"), 200);
    assert_eq!(limits(&first(info())), (3.0, -1.0));
    assert_eq!(set("ratioLimit=-2&seedingTimeLimit=-2"), 200);
    assert_eq!(limits(&first(info())), (-2.0, -2.0), "the global limits apply");

    // tags (Sonarr's series tags): accepted and dropped
    for e in ["addTags", "removeTags", "createTags", "deleteTags"] {
        let r = t.post(&sid, &format!("/api/v2/torrents/{e}"), &format!("hashes={hash}&tags=tv"));
        assert_eq!(r.status, 200, "{e}");
    }
    assert_eq!(t.get(&sid, "/api/v2/torrents/tags").text(), "[]");

    // a goal that caps the upload keeps seeding: no limit the *arr could wait for
    let r = t.pa(&sid, "/pa/prefs", r#"{"queue.seed_limit":true,"queue.seed_limit_kib":5}"#);
    assert_eq!(r.status, 204, "{}", r.text());
    let p = t.get(&sid, "/api/v2/app/preferences").json();
    assert_eq!(p.get("max_ratio_enabled").and_then(Json::as_bool), Some(false));
}

/// An add without a folder goes to its category's (`createCategory`'s `savePath`), unless it
/// turns automatic management off; its own `savepath` always wins.
#[test]
fn an_add_without_a_folder_takes_its_categorys() {
    let t = Harness::start("category-path");
    let sid = t.login();
    let films = t.dir.join("films").to_string_lossy().into_owned();
    let form = format!("category=films&savePath={}", enc(&films));
    assert_eq!(t.post(&sid, "/api/v2/torrents/createCategory", &form).status, 200);
    let add = |name: &str, extra: &[(&str, &str)]| {
        let (bytes, hash) = torrent_named(name, None);
        let mut fields = vec![("stopped", "true"), ("category", "films")];
        fields.extend_from_slice(extra);
        let (body, boundary) = multipart(&fields, &bytes);
        let r = t.req("POST", "/api/v2/torrents/add", &[("Cookie", &sid)], Body::Multipart(&body, boundary));
        assert_eq!((r.status, r.text()), (200, "Ok.".to_owned()));
        let x = t.wait_for(&sid, &hash, name, |x| s(x.get("name")) == name);
        s(x.get("save_path")).to_owned()
    };
    assert!(add("cat-auto", &[]).contains("films"));
    assert!(!add("cat-manual", &[("autoTMM", "false")]).contains("films"));
    let own = t.dir.join("own").to_string_lossy().into_owned();
    assert!(add("cat-own", &[("savepath", &own)]).ends_with("own"));
}

/// A BEP 15 tracker that answers connects, and scrapes with 17 seeds and 23 peers for every
/// info-hash. Returns its announce URL and the number of info-hashes it was asked about.
fn scrape_tracker() -> (String, Arc<std::sync::atomic::AtomicUsize>) {
    let s = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    s.set_read_timeout(Some(Duration::from_millis(200))).unwrap();
    let url = format!("udp://{}/announce", s.local_addr().unwrap());
    let asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counter = asked.clone();
    std::thread::spawn(move || {
        let mut buf = [0u8; 2048];
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(60) {
            let Ok((n, from)) = s.recv_from(&mut buf) else { continue };
            if n < 16 {
                continue;
            }
            let action = u32::from_be_bytes(buf[8..12].try_into().unwrap());
            let mut out = Vec::new();
            out.extend_from_slice(&action.to_be_bytes());
            out.extend_from_slice(&buf[12..16]);
            match action {
                0 => out.extend_from_slice(&0x0bad_cafeu64.to_be_bytes()),
                2 => {
                    let hashes = (n - 16) / 20;
                    counter.fetch_add(hashes, Ordering::SeqCst);
                    for _ in 0..hashes {
                        for v in [17u32, 5, 23] {
                            out.extend_from_slice(&v.to_be_bytes());
                        }
                    }
                }
                _ => continue,
            }
            let _ = s.send_to(&out, from);
        }
    });
    (url, asked)
}

#[test]
fn stopped_torrents_get_swarm_counts_from_the_periodic_scrape() {
    let (url, asked) = scrape_tracker();
    let t = Harness::start("scrape");
    let sid = t.login();
    let add = |bytes: &[u8]| {
        let (body, boundary) = multipart(&[("paused", "true")], bytes);
        let r = t.req("POST", "/api/v2/torrents/add", &[("Cookie", &sid)], Body::Multipart(&body, boundary));
        assert_eq!(r.status, 200);
    };
    let (bytes, hash) = torrent_named("scraped", Some(&url));
    add(&bytes);
    // no trackers: never scraped, the counts stay unknown
    let (bare_bytes, bare) = torrent_named("no-trackers", None);
    add(&bare_bytes);
    // the first round after the add (5 s at most) asks the tracker; nothing announces
    let x = t.wait_for(&sid, &hash, "the scrape counts", |x| {
        x.get("num_complete") == Some(&Json::Int(17)) && x.get("num_incomplete") == Some(&Json::Int(23))
    });
    // nothing connected: the cells read "0 (17)" and "0 (23)"
    assert_eq!((x.get("num_seeds"), x.get("num_leechs")), (Some(&Json::Int(0)), Some(&Json::Int(0))));
    let y = t.wait_for(&sid, &bare, "the bare torrent", |_| true);
    assert_eq!(
        (y.get("num_complete"), y.get("num_incomplete")),
        (Some(&Json::Int(-1)), Some(&Json::Int(-1)))
    );
    // one scrape, not one per tick
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(asked.load(Ordering::SeqCst), 1);
}

/// `torrents/properties` of a torrent the engine restored from its state directory (added in
/// an earlier run, so the shim never saw its `.torrent`): the private flag from the info
/// dictionary, the comment, creator and date from the resume data, asked of the engine
/// (`TorrentHandle::metadata`) when the torrent first shows up, so the list's `isPrivate` is
/// right before any Properties visit; the tracker list's DHT / PeX / LSD rows say it is private.
#[test]
fn properties_of_a_restored_torrent_come_from_the_engine() {
    let dir = temp_dir("restored-meta");
    let (bytes, hash) = torrent_built("restored-private", None, true);
    let check = |t: &Harness, sid: &str| {
        let p = t.get(sid, &format!("/api/v2/torrents/properties?hash={hash}")).json();
        assert_eq!(p.get("isPrivate"), Some(&Json::Bool(true)), "{}", p.to_json());
        assert_eq!(s(p.get("comment")), "made for a test");
        assert_eq!(s(p.get("created_by")), "the test");
        assert_eq!(p.get("creation_date").and_then(Json::as_i64), Some(951_782_400));
    };
    {
        let mut t = Harness::start_with(dir.clone(), Harness::settings());
        let sid = t.login();
        let (body, boundary) = multipart(&[("paused", "true")], &bytes);
        let r = t.req("POST", "/api/v2/torrents/add", &[("Cookie", &sid)], Body::Multipart(&body, boundary));
        assert_eq!((r.status, r.text().as_str()), (200, "Ok."));
        t.wait_for(&sid, &hash, "the added torrent", |x| s(x.get("name")) == "restored-private");
        check(&t, &sid);
        // keep the directory for the second run: the harness removes this one instead
        t.dir = temp_dir("restored-meta-scratch");
    }
    let t = Harness::start_with(dir, Harness::settings());
    let sid = t.login();
    let x = t.wait_for(&sid, &hash, "the restored torrent", |x| s(x.get("name")) == "restored-private");
    assert!(s(x.get("state")).starts_with("paused") || s(x.get("state")).starts_with("stopped"));
    // the list's `isPrivate` field knows it without a Properties visit: the shim asks the
    // engine itself once the restored torrent shows up with metadata
    let x = t.wait_for(&sid, &hash, "the private field", |x| x.get("isPrivate") == Some(&Json::Bool(true)));
    assert_eq!(s(x.get("name")), "restored-private");
    check(&t, &sid);
    let Json::Arr(tr) = t.get(&sid, &format!("/api/v2/torrents/trackers?hash={hash}")).json() else {
        panic!()
    };
    assert_eq!(s(tr[0].get("msg")), "This torrent is private");
}

/// `torrents/pieceStates` sends 1 for the pieces with blocks in flight: a seed on loopback, a
/// leech limited to 4 kB/s told about it through `torrents/addPeers`, so each 16 KiB piece
/// stays requested for seconds. The seed's port is the one its engine reports: a port picked
/// in advance can be taken by the other tests' sockets by the time the seed binds it, and the
/// engine then listens one port up while the leech knocks on the wrong door (CI
/// 39923065588, Windows).
#[test]
fn piece_states_report_the_pieces_being_downloaded() {
    let (bytes, hash) = torrent();
    let seed = Harness::start_with(temp_dir("piece-seed"), Harness::settings());
    let port = seed.listen_port();
    let data = seed.dir.join("data").join("webui-test");
    std::fs::create_dir_all(&data).unwrap();
    let all = torrent_data();
    std::fs::write(data.join("a.bin"), &all[..40_000]).unwrap();
    std::fs::write(data.join("b.bin"), &all[40_000..]).unwrap();
    let seed_sid = seed.login();
    let save = seed.dir.join("data").to_string_lossy().into_owned();
    let (body, boundary) = multipart(&[("savepath", &save), ("paused", "false")], &bytes);
    let r =
        seed.req("POST", "/api/v2/torrents/add", &[("Cookie", &seed_sid)], Body::Multipart(&body, boundary));
    assert_eq!((r.status, r.text().as_str()), (200, "Ok."));
    seed.wait_for(&seed_sid, &hash, "the seed", |x| matches!(s(x.get("state")), "uploading" | "stalledUP"));

    let t = Harness::start("piece-leech");
    let sid = t.login();
    let (body, boundary) = multipart(&[("paused", "false"), ("dlLimit", "4000")], &bytes);
    let r = t.req("POST", "/api/v2/torrents/add", &[("Cookie", &sid)], Body::Multipart(&body, boundary));
    assert_eq!((r.status, r.text().as_str()), (200, "Ok."));
    t.wait_for(&sid, &hash, "the leech", |x| x.get("dl_limit") == Some(&Json::Int(4000)));
    // a bad peer list is refused; the seed is connected to
    let bad = t.post(&sid, "/api/v2/torrents/addPeers", &format!("hashes={hash}&peers=nowhere"));
    assert_eq!(bad.status, 400);
    let peers = enc(&format!("127.0.0.1:{port}|[::1]:0"));
    let r = t.post(&sid, "/api/v2/torrents/addPeers", &format!("hashes={hash}&peers={peers}"));
    assert_eq!(r.status, 200);
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let Json::Arr(v) = t.get(&sid, &format!("/api/v2/torrents/pieceStates?hash={hash}")).json() else {
            panic!()
        };
        assert_eq!(v.len(), 4);
        if v.contains(&Json::Int(1)) {
            break;
        }
        assert!(Instant::now() < deadline, "no piece reported downloading: {v:?}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// "Pre-allocate all files" (D92) through the shim: `preallocate_all` reads the engine setting
/// and sets it where the engine can pre-allocate; on Windows it stays off (the page greys it).
#[test]
fn the_shims_preallocate_all_follows_the_setting() {
    let t = Harness::start("prealloc-shim");
    let sid = t.login();
    let pref = |key: &str| t.get(&sid, "/api/v2/app/preferences").json().get(key).cloned();
    assert_eq!(pref("preallocate_all"), Some(Json::Bool(false)));
    let body = enc(r#"{"preallocate_all":true}"#);
    assert_eq!(t.post(&sid, "/api/v2/app/setPreferences", &format!("json={body}")).status, 200);
    let on = rookparcel_core::PREALLOCATE_SUPPORTED;
    assert_eq!(pref("preallocate_all"), Some(Json::Bool(on)));
    let m = t.get(&sid, "/pa/prefs").json();
    let field = m.get("fields").and_then(|f| f.get("preallocate_files")).cloned().unwrap();
    assert_eq!(field.get("value"), Some(&Json::Bool(on)));
    assert_eq!(field.get("readonly").is_some(), !on, "{}", field.to_json());
}

/// "Append .!ut to incomplete files" (D77) through both APIs: the shim's `incomplete_files_ext`
/// reads and sets the engine setting, as does the native page's `append_incomplete_ext` on the
/// General page; then a real transfer from a seed on loopback, the leech limited so the files
/// are seen under `.!ut` while they download and under their own names once complete.
#[test]
fn incomplete_files_get_the_ut_suffix_until_complete() {
    let t = Harness::start("ut-leech");
    let sid = t.login();
    let pref = |key: &str| t.get(&sid, "/api/v2/app/preferences").json().get(key).cloned();
    let model_value = || {
        let m = t.get(&sid, "/pa/prefs").json();
        m.get("fields").and_then(|f| f.get("append_incomplete_ext")).and_then(|f| f.get("value")).cloned()
    };
    // off by default; the shim switches it on and off, the page's model follows
    assert_eq!(pref("incomplete_files_ext"), Some(Json::Bool(false)));
    let set = |on: bool| {
        let body = enc(&format!(r#"{{"incomplete_files_ext":{on}}}"#));
        assert_eq!(t.post(&sid, "/api/v2/app/setPreferences", &format!("json={body}")).status, 200);
    };
    set(true);
    assert_eq!(pref("incomplete_files_ext"), Some(Json::Bool(true)));
    assert_eq!(model_value(), Some(Json::Bool(true)));
    set(false);
    assert_eq!(pref("incomplete_files_ext"), Some(Json::Bool(false)));
    // the native page: on the General page under When Downloading, saved by a partial POST
    let m = t.get(&sid, "/pa/prefs").json();
    let field = m.get("fields").and_then(|f| f.get("append_incomplete_ext")).cloned().unwrap();
    assert_eq!(s(field.get("label")), "Append .!ut to incomplete files");
    assert_eq!(s(field.get("type")), "bool");
    let Some(Json::Arr(pages)) = m.get("pages") else { panic!() };
    assert!(pages[0].to_json().contains(r#"{"f":"append_incomplete_ext"}"#), "{}", pages[0].to_json());
    assert_eq!(t.pa(&sid, "/pa/prefs", r#"{"append_incomplete_ext":true}"#).status, 204);
    assert_eq!(model_value(), Some(Json::Bool(true)));
    assert_eq!(pref("incomplete_files_ext"), Some(Json::Bool(true)));

    // the transfer
    let (bytes, hash) = torrent_named("webui-ut", None);
    let seed = Harness::start_with(temp_dir("ut-seed"), Harness::settings());
    let port = seed.listen_port();
    let data = seed.dir.join("data").join("webui-ut");
    std::fs::create_dir_all(&data).unwrap();
    let all = torrent_data();
    std::fs::write(data.join("a.bin"), &all[..40_000]).unwrap();
    std::fs::write(data.join("b.bin"), &all[40_000..]).unwrap();
    let seed_sid = seed.login();
    let save = seed.dir.join("data").to_string_lossy().into_owned();
    let (body, boundary) = multipart(&[("savepath", &save), ("paused", "false")], &bytes);
    let r =
        seed.req("POST", "/api/v2/torrents/add", &[("Cookie", &seed_sid)], Body::Multipart(&body, boundary));
    assert_eq!((r.status, r.text().as_str()), (200, "Ok."));
    seed.wait_for(&seed_sid, &hash, "the seed", |x| matches!(s(x.get("state")), "uploading" | "stalledUP"));

    let (body, boundary) = multipart(&[("paused", "false"), ("dlLimit", "8000")], &bytes);
    let r = t.req("POST", "/api/v2/torrents/add", &[("Cookie", &sid)], Body::Multipart(&body, boundary));
    assert_eq!((r.status, r.text().as_str()), (200, "Ok."));
    t.wait_for(&sid, &hash, "the leech", |x| x.get("dl_limit") == Some(&Json::Int(8000)));
    let peers = enc(&format!("127.0.0.1:{port}"));
    assert_eq!(
        t.post(&sid, "/api/v2/torrents/addPeers", &format!("hashes={hash}&peers={peers}")).status,
        200
    );
    let folder = t.dir.join("dl").join("webui-ut");
    // while it downloads: the files under `.!ut`, never under their own names
    let deadline = Instant::now() + Duration::from_secs(30);
    while !folder.join("a.bin.!ut").is_file() {
        assert!(Instant::now() < deadline, "no a.bin.!ut in {}", folder.display());
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(!folder.join("a.bin").exists());
    // Piece 2 can start a and finish b. Unix rename_no_replace links the new name
    // before unlinking the old one. Both may be visible, but only for the same file.
    // The completion check below still requires the old name to disappear.
    let plain = folder.join("b.bin");
    let partial = folder.join("b.bin.!ut");
    #[cfg(unix)]
    if let (Ok(b), Ok(ut)) = (plain.symlink_metadata(), partial.symlink_metadata()) {
        use std::os::unix::fs::MetadataExt;
        assert_eq!((b.dev(), b.ino()), (ut.dev(), ut.ino()), "two distinct files for b.bin");
    }
    #[cfg(not(unix))]
    assert!(!(plain.exists() && partial.exists()));
    let x = t.wait_for(&sid, &hash, "the content path", |_| true);
    let content = PathBuf::from(s(x.get("content_path")));
    assert_eq!(content, folder, "the folder, never a suffixed name");
    // complete: their own names, the data the seed has
    t.wait_for(&sid, &hash, "the download", |x| x.get("progress").and_then(Json::as_f64) == Some(1.0));
    let deadline = Instant::now() + Duration::from_secs(30);
    while folder.join("a.bin.!ut").exists() || folder.join("b.bin.!ut").exists() {
        assert!(Instant::now() < deadline, "still suffixed in {}", folder.display());
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(std::fs::read(folder.join("a.bin")).unwrap(), &all[..40_000]);
    assert_eq!(std::fs::read(folder.join("b.bin")).unwrap(), &all[40_000..]);
}

/// An HTTP proxy on loopback that answers every absolute-form `GET` itself with `body` (the
/// URLs name a host that does not resolve, so only the proxy can answer them). Its log holds
/// the request lines.
fn torrent_proxy(body: Vec<u8>) -> (u16, Arc<std::sync::Mutex<Vec<String>>>) {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let log = Arc::new(std::sync::Mutex::new(Vec::new()));
    let log2 = log.clone();
    std::thread::spawn(move || {
        for c in l.incoming() {
            let Ok(mut c) = c else { continue };
            let mut head = Vec::new();
            let mut b = [0u8; 1];
            while !head.ends_with(b"\r\n\r\n") {
                match c.read(&mut b) {
                    Ok(1) => head.push(b[0]),
                    _ => break,
                }
            }
            let line = String::from_utf8_lossy(&head).lines().next().unwrap_or_default().to_owned();
            log2.lock().unwrap().push(line);
            let mut out =
                format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len())
                    .into_bytes();
            out.extend_from_slice(&body);
            let _ = c.write_all(&out);
        }
    });
    (port, log)
}

/// `torrents/add` and the native add with an `http://` link fetch it through the session's
/// proxy, also with `proxy_tracker_connections` off (web fetches follow the proxy whenever one
/// is set, as libtorrent's `.torrent` URL download did).
#[test]
fn url_adds_go_through_the_sessions_proxy() {
    let (bytes, hash) = torrent_named("webui-proxied", None);
    let (port, log) = torrent_proxy(bytes);
    let settings = Settings {
        proxy_type: rookparcel_core::ProxyType::Http,
        proxy_hostname: "127.0.0.1".into(),
        proxy_port: port,
        proxy_tracker_connections: false,
        proxy_peer_connections: false,
        ..Harness::settings()
    };
    let t = Harness::start_with(temp_dir("url-proxy"), settings);
    let sid = t.login();
    let url = "http://indexer.invalid/get/1.torrent";
    let r = t.post(&sid, "/api/v2/torrents/add", &format!("urls={}&paused=true", enc(url)));
    assert_eq!((r.status, r.text().as_str()), (200, "Ok."));
    t.wait_for(&sid, &hash, "the fetched torrent", |x| s(x.get("name")) == "webui-proxied");
    assert_eq!(log.lock().unwrap().as_slice(), [format!("GET {url} HTTP/1.1")]);
    // the native add's URL takes the same way (the same torrent again: the engine keeps one)
    let r = t.pa(&sid, "/pa/add", r#"{"url":"http://indexer.invalid/get/2.torrent"}"#);
    assert_eq!(r.status, 204, "{}", r.text());
    assert_eq!(log.lock().unwrap().len(), 2);
    assert_eq!(log.lock().unwrap()[1], "GET http://indexer.invalid/get/2.torrent HTTP/1.1");
}

/// SEC-05: a URL that gives no torrent gets one answer whatever happened (nothing listening, an
/// HTTP error, a page that is not a torrent, a redirect elsewhere), so the Web UI does not tell
/// which addresses and ports answer. A URL that is not one says so (nothing was sent).
#[test]
fn a_url_that_gives_no_torrent_gets_one_answer() {
    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let server = l.local_addr().unwrap();
    std::thread::spawn(move || {
        for c in l.incoming() {
            let Ok(mut c) = c else { continue };
            let mut head = Vec::new();
            let mut b = [0u8; 1];
            while !head.ends_with(b"\r\n\r\n") {
                match c.read(&mut b) {
                    Ok(1) => head.push(b[0]),
                    _ => break,
                }
            }
            let line = String::from_utf8_lossy(&head).lines().next().unwrap_or_default().to_owned();
            let out = if line.contains("/page") {
                "HTTP/1.1 200 OK\r\nContent-Length: 6\r\nConnection: close\r\n\r\n<html>".to_owned()
            } else if line.contains("/moved") {
                format!("HTTP/1.1 302 Found\r\nLocation: ftp://{closed}/x\r\nContent-Length: 0\r\n\r\n")
            } else {
                "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_owned()
            };
            let _ = c.write_all(out.as_bytes());
        }
    });
    let t = Harness::start("url-errors");
    let sid = t.login();
    for url in [
        format!("http://{closed}/a.torrent"),
        format!("http://{server}/missing.torrent"),
        format!("http://{server}/page"),
        format!("http://{server}/moved"),
    ] {
        let r = t.pa(&sid, "/pa/add", &format!(r#"{{"url":"{url}"}}"#));
        assert_eq!(r.status, 400, "{url}");
        assert_eq!(s(r.json().get("error")), format!("could not fetch {url}"));
    }
    let r = t.pa(&sid, "/pa/add", r#"{"url":"ftp://example.com/a.torrent"}"#);
    assert_eq!(r.status, 400);
    assert!(s(r.json().get("error")).contains("only http:// and https://"), "{}", r.text());
}

/// SEC-05: a Web UI login does not reach every path. Network, relative and `..` paths are
/// refused everywhere; with `--webui-save-root` only those folders are used, for adding,
/// moving and the Directories preferences alike.
#[test]
fn request_paths_follow_the_save_roots() {
    let dir = temp_dir("save-roots");
    let root = dir.join("media");
    let t = Harness::start_rooted(dir.clone(), Some(PASS), vec![root.clone()]);
    let sid = t.login();
    let (bytes, hash) = torrent();
    let outside = dir.join("outside");
    let unc = if cfg!(windows) { r"\attacker\share\x" } else { "relative/dir" };
    let traversal = root.join("..").join("outside");
    for save in [outside.to_string_lossy(), unc.into(), traversal.to_string_lossy()] {
        let (body, boundary) = multipart(&[("savepath", save.as_ref())], &bytes);
        let r = t.req("POST", "/api/v2/torrents/add", &[("Cookie", &sid)], Body::Multipart(&body, boundary));
        assert_eq!(r.status, 400, "add to {save}: {}", r.text());
        let r =
            t.post(&sid, "/api/v2/torrents/setLocation", &format!("hashes={hash}&location={}", enc(&save)));
        assert_eq!(r.status, 400, "move to {save}");
    }
    assert!(!outside.exists(), "nothing is created outside the roots");

    // inside the root works
    let inside = root.join("films").to_string_lossy().into_owned();
    let (body, boundary) = multipart(&[("savepath", &inside)], &bytes);
    let r = t.req("POST", "/api/v2/torrents/add", &[("Cookie", &sid)], Body::Multipart(&body, boundary));
    assert_eq!((r.status, r.text().as_str()), (200, "Ok."));
    t.wait_for(&sid, &hash, "the added torrent", |x| s(x.get("save_path")).contains("films"));

    // preferences: a folder outside the roots is refused, one inside is taken
    let before = t.get(&sid, "/api/v2/app/defaultSavePath").text();
    let set = |path: &str| {
        let json = format!("{{\"save_path\":{}}}", Json::Str(path.into()).to_json());
        assert_eq!(t.post(&sid, "/api/v2/app/setPreferences", &format!("json={}", enc(&json))).status, 200);
        t.get(&sid, "/api/v2/app/defaultSavePath").text()
    };
    assert_eq!(set(&outside.to_string_lossy()), before);
    assert_eq!(set(&inside), inside);
}

/// The page's themes (D63): the built-in files are served like the other statics before the
/// login, `system` has no file, nothing outside `/themes/<id>.css` is reachable, third-party
/// files in the settings directory are listed by name and served within the size cap, and
/// `webui.theme` is an ordinary preference (no current password) that takes only theme ids.
#[test]
fn themes_are_served_listed_and_chosen() {
    let t = Harness::start("themes");
    let built_in = [
        "light",
        "dark",
        "midnight",
        "slate",
        "solarized-dark",
        "solarized-light",
        "high-contrast",
        "postal-rook",
    ];
    for id in built_in {
        let path = format!("/themes/{id}.css");
        let r = t.req("GET", &path, &[], Body::None);
        assert_eq!(r.status, 200, "{path}");
        assert_eq!(r.header("content-type"), Some("text/css; charset=UTF-8"), "{path}");
        assert_eq!(r.header("cache-control"), Some("no-cache"), "{path}");
        assert!(r.header("content-security-policy").is_none(), "{path}");
        assert!(r.body.len() < 4 * 1024, "{path}: {} bytes", r.body.len());
        assert!(r.text().contains("color-scheme:"), "{path}");
        let etag = r.header("etag").unwrap_or_else(|| panic!("{path}: no ETag")).to_owned();
        let again = t.req("GET", &path, &[("If-None-Match", &etag)], Body::None);
        assert_eq!((again.status, again.body.len()), (304, 0), "{path}");
        assert_eq!(t.req("POST", &path, &[], Body::Form("")).status, 405, "{path}");
    }
    for bad in [
        "/themes/system.css",
        "/themes/light.CSS",
        "/themes/light.css/",
        "/themes/../style.css",
        "/themes/..%2Fstyle.css",
        "/themes/a%2Fb.css",
        "/themes/light",
        "/themes/",
        "/themes/nope.css",
    ] {
        assert_eq!(t.req("GET", bad, &[], Body::None).status, 404, "{bad}");
    }
    // third-party files beside the state: listed by the name in their first comment
    let themes = t.dir.join("state").join("webui").join("themes");
    std::fs::create_dir_all(&themes).unwrap();
    let mine = "/* name: Mine */
:root { color-scheme: dark; --bg: #000000; }
";
    std::fs::write(themes.join("mine.css"), mine).unwrap();
    std::fs::write(
        themes.join("plain.css"),
        ":root { --bg: #111111; }
",
    )
    .unwrap();
    std::fs::write(themes.join("big.css"), vec![b' '; 64 * 1024 + 1]).unwrap();
    std::fs::write(themes.join("Bad Name.css"), ":root {}").unwrap();
    std::fs::write(themes.join("notes.txt"), ":root {}").unwrap();
    let r = t.req("GET", "/themes/mine.css", &[], Body::None);
    assert_eq!((r.status, r.text().as_str()), (200, mine));
    assert_eq!(r.header("content-type"), Some("text/css; charset=UTF-8"));
    let etag = r.header("etag").expect("an ETag").to_owned();
    assert_eq!(t.req("GET", "/themes/mine.css", &[("If-None-Match", &etag)], Body::None).status, 304);
    assert_eq!(t.req("GET", "/themes/big.css", &[], Body::None).status, 404);
    assert_eq!(t.req("GET", "/themes/notes.css", &[], Body::None).status, 404);
    let sid = t.login();
    let options = |t: &Harness| -> Vec<(String, String)> {
        let m = t.get(&sid, "/pa/prefs").json();
        let f = m.get("fields").unwrap().get("webui.theme").unwrap();
        assert_eq!(f.get("type"), Some(&Json::from("choice")));
        let Some(Json::Arr(o)) = f.get("options") else { panic!("{f:?}") };
        o.iter()
            .map(|p| match p {
                Json::Arr(v) => (s(v.first()).to_owned(), s(v.get(1)).to_owned()),
                other => panic!("{other:?}"),
            })
            .collect()
    };
    let o = options(&t);
    assert_eq!(o[0].0, "system");
    assert_eq!(o.len(), built_in.len() + 1 + 2, "{o:?}");
    assert!(o.contains(&("mine".to_owned(), "Mine".to_owned())), "{o:?}");
    assert!(o.contains(&("plain".to_owned(), "plain".to_owned())), "{o:?}");
    assert!(!o.iter().any(|(id, _)| id == "big" || id.contains(' ')), "{o:?}");
    // the preference: no current password needed, ids only
    let m = t.get(&sid, "/pa/prefs").json();
    assert_eq!(
        m.get("fields").unwrap().get("webui.theme").unwrap().get("value"),
        Some(&Json::from("system"))
    );
    let r = t.pa(&sid, "/pa/prefs", r#"{"webui.theme":"mine"}"#);
    assert_eq!(r.status, 204, "{}", r.text());
    let m = t.get(&sid, "/pa/prefs").json();
    assert_eq!(m.get("fields").unwrap().get("webui.theme").unwrap().get("value"), Some(&Json::from("mine")));
    for bad in [r#"{"webui.theme":"../x"}"#, r#"{"webui.theme":"Light"}"#, r#"{"webui.theme":""}"#] {
        let r = t.pa(&sid, "/pa/prefs", bad);
        assert_eq!(r.status, 400, "{bad}");
        assert!(r.text().contains("webui.theme"), "{bad}: {}", r.text());
    }
    // a file since removed stays in the list, as the value set, until another is chosen
    std::fs::remove_file(themes.join("mine.css")).unwrap();
    assert_eq!(t.req("GET", "/themes/mine.css", &[], Body::None).status, 404);
    let o = options(&t);
    assert_eq!(o.last(), Some(&("mine".to_owned(), "mine".to_owned())), "{o:?}");
    // the Display group shows the field and the browser's own picker
    let m = t.get(&sid, "/pa/prefs").json();
    let pages = m.get("pages").unwrap().to_json();
    assert!(pages.contains(r#""f":"webui.theme""#) && pages.contains(r#""local":"theme""#), "{pages}");
}

// ---------------------------------------------------------------------------------------------
// The trackers added to every new download (D66): Preferences > Advanced > Trackers

const EXTRA_A: &str = "udp://127.0.0.1:9/extra-a";
const EXTRA_B: &str = "http://127.0.0.1:9/extra-b";
const EXTRA_C: &str = "udp://127.0.0.1:9/extra-c";
/// A list address nothing answers at: loopback, so no test leaves this machine.
const LIST_URL: &str = "https://127.0.0.1:9/trackers.txt";

/// The four tracker fields' values, in the page's order.
fn tracker_prefs(t: &Harness, sid: &str) -> (Json, String, Json, String) {
    let m = t.get(sid, "/pa/prefs").json();
    let value = |id: &str| m.get("fields").unwrap().get(id).unwrap().get("value").cloned().unwrap();
    (
        value("trackers.append"),
        s(Some(&value("trackers.list"))).to_owned(),
        value("trackers.from_url"),
        s(Some(&value("trackers.url"))).to_owned(),
    )
}

/// The trackers a torrent has, as Torrent Properties shows them.
fn trackers_of(t: &Harness, sid: &str, hash: &str) -> String {
    let p = t.get(sid, &format!("/pa/torrents/properties?ids={hash}")).json();
    s(p.get("fields").and_then(|f| f.get("trackers"))).to_owned()
}

fn add_stopped(t: &Harness, sid: &str, name: &str, private: bool) -> String {
    let (bytes, hash) = torrent_built(name, Some("udp://127.0.0.1:9/own"), private);
    let (body, boundary) = multipart(&[("paused", "true")], &bytes);
    let r = t.req("POST", "/api/v2/torrents/add", &[("Cookie", sid)], Body::Multipart(&body, boundary));
    assert_eq!(r.status, 200, "{}", r.text());
    t.wait_for(sid, &hash, "the added torrent", |x| s(x.get("name")) == name);
    hash
}

/// The Trackers page sits under Advanced with its four fields, the Update Now button and the
/// status line; the four settings change only with the current password, the list's address
/// must be https and every typed line a tracker address.
#[test]
fn the_tracker_list_changes_only_with_the_current_password() {
    let t = Harness::start("trackers-password");
    let sid = t.login();
    let m = t.get(&sid, "/pa/prefs").json();
    let Some(Json::Arr(pages)) = m.get("pages") else { panic!("{}", m.to_json()) };
    let page = pages.iter().find(|p| s(p.get("id")) == "trackers").expect("the Trackers page");
    assert_eq!((s(page.get("title")), s(page.get("under"))), ("Trackers", "advanced"));
    let text = page.to_json();
    for part in [
        r#""f":"trackers.append""#,
        r#""f":"trackers.list""#,
        r#""f":"trackers.from_url""#,
        r#""f":"trackers.url""#,
        r#""action":"update_trackers""#,
        r#""status":"trackers""#,
        "One tracker per line",
    ] {
        assert!(text.contains(part), "{part}: {text}");
    }
    let field =
        |id: &str| m.get("fields").unwrap().get(id).unwrap_or_else(|| panic!("no field {id}")).clone();
    assert_eq!(s(field("trackers.append").get("type")), "bool");
    assert_eq!(s(field("trackers.list").get("type")), "lines");
    assert_eq!(s(field("trackers.from_url").get("type")), "bool");
    assert_eq!(s(field("trackers.url").get("type")), "text");
    for id in ["trackers.append", "trackers.list", "trackers.from_url", "trackers.url"] {
        assert!(!s(field(id).get("help")).is_empty(), "{id} has no help text");
    }
    assert_eq!(s(m.get("trackers_status")), "");
    let off = (Json::Bool(false), String::new(), Json::Bool(false), String::new());
    assert_eq!(tracker_prefs(&t, &sid), off, "off by default");

    // none of the four without the current password
    for body in [
        r#"{"trackers.append":true}"#.to_owned(),
        format!(r#"{{"trackers.list":"{EXTRA_A}"}}"#),
        format!(r#"{{"trackers.from_url":true,"trackers.url":"{LIST_URL}"}}"#),
        format!(r#"{{"trackers.url":"{LIST_URL}"}}"#),
    ] {
        let r = t.pa(&sid, "/pa/prefs", &body);
        assert_eq!(r.status, 400, "{body}");
        assert!(r.text().contains("webui.current_password"), "{body}: {}", r.text());
    }
    assert_eq!(tracker_prefs(&t, &sid), off);

    // with it: the checks first
    let bad = |body: String| {
        let r = t.pa(&sid, "/pa/prefs", &body);
        assert_eq!(r.status, 400, "{body}: {}", r.text());
        s(r.json().get("error")).to_owned()
    };
    for url in ["http://127.0.0.1:9/trackers.txt", "", "ftp://127.0.0.1/x", "file:///etc/passwd"] {
        assert_eq!(
            bad(format!(
                r#"{{"trackers.from_url":true,"trackers.url":"{url}","webui.current_password":"{PASS}"}}"#
            )),
            "trackers.url: The list's address must start with https://",
            "{url}"
        );
    }
    let why = bad(format!(
        r#"{{"trackers.append":true,"trackers.list":"{EXTRA_A}\nnot a tracker","webui.current_password":"{PASS}"}}"#
    ));
    assert!(why.starts_with("trackers.list: Every line of the tracker list"), "{why}");
    assert_eq!(tracker_prefs(&t, &sid), off, "nothing of a refused body is kept");

    // a two-tier list, typed with a comment, blank lines and Windows line ends
    let body = format!(
        r##"{{"trackers.append":true,"trackers.list":"# mine\r\n{EXTRA_A}\r\n{EXTRA_B}\r\n\r\n\r\n{EXTRA_C}\r\n","webui.current_password":"{PASS}"}}"##
    );
    let r = t.pa(&sid, "/pa/prefs", &body);
    assert_eq!(r.status, 204, "{}", r.text());
    let list = format!("{EXTRA_A}\n{EXTRA_B}\n\n{EXTRA_C}");
    assert_eq!(tracker_prefs(&t, &sid), (Json::Bool(true), list.clone(), Json::Bool(false), String::new()));
    // the same list again is no change: it needs no password
    let r = t.pa(&sid, "/pa/prefs", &format!(r#"{{"trackers.list":"{EXTRA_A}\n{EXTRA_B}\n\n{EXTRA_C}\n"}}"#));
    assert_eq!(r.status, 204, "{}", r.text());
    // the address, stored but not switched on: nothing is fetched
    let r = t.pa(
        &sid,
        "/pa/prefs",
        &format!(r#"{{"trackers.url":" {LIST_URL} ","webui.current_password":"{PASS}"}}"#),
    );
    assert_eq!(r.status, 204, "{}", r.text());
    let saved = (Json::Bool(true), list.clone(), Json::Bool(false), LIST_URL.to_owned());
    assert_eq!(tracker_prefs(&t, &sid), saved);
    assert_eq!(s(t.get(&sid, "/pa/prefs/trackers").json().get("status")), "", "switched off");
    let file = std::fs::read_to_string(t.dir.join("state").join(STATE_FILE)).unwrap();
    assert!(file.contains(&format!(r#""trackers.list":"{EXTRA_A} {EXTRA_B} - {EXTRA_C}""#)), "{file}");
    assert!(
        file.contains(r#""trackers.append":"1""#) && file.contains(r#""trackers.from_url":"0""#),
        "{file}"
    );
    assert!(file.contains(&format!(r#""trackers.url":"{LIST_URL}""#)), "{file}");

    // the shim shows the list and cannot change it, with the password or without
    let p = t.get(&sid, "/api/v2/app/preferences").json();
    assert_eq!(p.get("add_trackers_enabled"), Some(&Json::Bool(true)));
    assert_eq!(s(p.get("add_trackers")), list);
    for with_password in [false, true] {
        let mut set = r#"{"add_trackers_enabled":false,"add_trackers":"udp://evil.example:1/announce","add_trackers_from_url_enabled":true,"add_trackers_url":"https://evil.example/list","trackers.append":false,"trackers.list":"","trackers.url":"https://evil.example/list","dl_limit":7"#.to_owned();
        if with_password {
            set.push_str(&format!(r#","web_ui_current_password":"{PASS}""#));
        }
        set.push('}');
        assert_eq!(t.post(&sid, "/api/v2/app/setPreferences", &format!("json={}", enc(&set))).status, 200);
        assert_eq!(t.get(&sid, "/api/v2/transfer/downloadLimit").text(), "7168", "the rest is taken");
        assert_eq!(tracker_prefs(&t, &sid), saved, "password sent: {with_password}");
    }
    let p = t.get(&sid, "/api/v2/app/preferences").json();
    assert_eq!((p.get("add_trackers_enabled"), s(p.get("add_trackers"))), (Some(&Json::Bool(true)), &*list));

    // Update Now: CSRF-checked, and it never takes an address from the request
    let r = t.req("POST", "/pa/prefs/trackers/update", &[("Cookie", &sid)], Body::Json("{}"));
    assert_eq!(r.status, 403, "{}", r.text());
    let r = t.pa(
        &sid,
        "/pa/prefs/trackers/update",
        r#"{"url":"https://evil.example/list","trackers.url":"https://evil.example/list","trackers.from_url":true}"#,
    );
    assert_eq!(r.status, 200, "{}", r.text());
    assert_eq!(s(r.json().get("status")), "", "the list from the web is off: nothing to fetch");
    assert_eq!(tracker_prefs(&t, &sid), saved);
    assert_eq!(t.req("GET", "/pa/prefs/trackers", &[], Body::None).status, 403, "not without a login");

    // a wrong password ends the session, as for the other security settings
    let r = t.pa(&sid, "/pa/prefs", r#"{"trackers.append":false,"webui.current_password":"guess"}"#);
    assert_eq!(r.status, 400);
    assert_eq!(t.get(&sid, "/api/v2/app/version").status, 403);
    let sid = t.login();
    assert_eq!(tracker_prefs(&t, &sid), saved);

    // switched on: the address is tried (nothing answers there), the status line says so and
    // the Logger has the line; the typed list stays in use
    let r = t.pa(
        &sid,
        "/pa/prefs",
        &format!(r#"{{"trackers.from_url":true,"webui.current_password":"{PASS}"}}"#),
    );
    assert_eq!(r.status, 204, "{}", r.text());
    let status = || s(t.get(&sid, "/pa/prefs/trackers").json().get("status")).to_owned();
    wait_until("the failed fetch in the status line", || status().starts_with("The last download failed"));
    assert_eq!(s(t.get(&sid, "/pa/prefs").json().get("trackers_status")), status());
    assert!(!t.dir.join("state").join("trackers-url.txt").exists(), "nothing was fetched, nothing is cached");
    let r = t.pa(&sid, "/pa/prefs/trackers/update", "{}");
    assert_eq!(r.status, 200, "{}", r.text());
    let hash = add_stopped(&t, &sid, "trackers-after-a-failed-fetch", false);
    assert_eq!(trackers_of(&t, &sid, &hash), format!("udp://127.0.0.1:9/own\n\n{list}"));
}

/// Sessions that gave no password (the loopback bypass, the subnet whitelist, the API key)
/// cannot change the tracker list, natively or through the shim.
#[test]
fn passwordless_sessions_cannot_change_the_tracker_list() {
    let t = Harness::start("trackers-bypass");
    let sid = t.login();
    let r = t.pa(
        &sid,
        "/pa/prefs",
        &format!(
            r#"{{"trackers.append":true,"trackers.list":"{EXTRA_A}","webui.bypass_local_auth":true,"webui.api_key":"{API_KEY}","webui.api_key_enabled":true,"webui.current_password":"{PASS}"}}"#
        ),
    );
    assert_eq!(r.status, 204, "{}", r.text());
    let saved = (Json::Bool(true), EXTRA_A.to_owned(), Json::Bool(false), String::new());
    let origin = format!("http://{}", t.host());
    let auth = format!("Bearer {API_KEY}");
    let attempts = [
        r#"{"trackers.append":false}"#.to_owned(),
        r#"{"trackers.list":"udp://evil.example:1/announce"}"#.to_owned(),
        format!(r#"{{"trackers.from_url":true,"trackers.url":"{LIST_URL}"}}"#),
        format!(r#"{{"trackers.url":"{LIST_URL}"}}"#),
    ];
    let set = format!(
        "json={}",
        enc(
            r#"{"add_trackers_enabled":false,"add_trackers":"udp://evil.example:1/announce","add_trackers_url":"https://evil.example/list"}"#
        )
    );
    // the loopback bypass (no cookie at all), then the API key
    for who in [None, Some(("Authorization", auth.as_str()))] {
        let mut headers = vec![("Origin", origin.as_str()), ("X-Requested-With", "Rookparcel")];
        headers.extend(who);
        assert_eq!(t.req("GET", "/pa/prefs", &headers, Body::None).status, 200, "{who:?} is let in");
        for body in &attempts {
            let r = t.req("POST", "/pa/prefs", &headers, Body::Json(body));
            assert_eq!(r.status, 400, "{who:?} {body}");
            assert!(r.text().contains("webui.current_password"), "{who:?} {body}: {}", r.text());
        }
        // another preference is theirs to change
        let r = t.req("POST", "/pa/prefs", &headers, Body::Json(r#"{"ui.add_stopped":true}"#));
        assert_eq!(r.status, 204, "{who:?}: {}", r.text());
        let mut headers: Vec<(&str, &str)> = Vec::new();
        headers.extend(who);
        let r = t.req("POST", "/api/v2/app/setPreferences", &headers, Body::Form(&set));
        assert_eq!(r.status, 200, "{who:?}: {}", r.text());
        assert_eq!(tracker_prefs(&t, &sid), saved, "{who:?}");
    }
    // the subnet whitelist in place of the loopback bypass
    let r = t.pa(
        &sid,
        "/pa/prefs",
        &format!(
            r#"{{"webui.bypass_local_auth":false,"webui.bypass_auth_subnets":"127.0.0.0/8","webui.current_password":"{PASS}"}}"#
        ),
    );
    assert_eq!(r.status, 204, "{}", r.text());
    let headers = [("Origin", origin.as_str()), ("X-Requested-With", "Rookparcel")];
    for body in &attempts {
        let r = t.req("POST", "/pa/prefs", &headers, Body::Json(body));
        assert_eq!(r.status, 400, "subnet {body}");
        assert!(r.text().contains("webui.current_password"), "subnet {body}: {}", r.text());
    }
    assert_eq!(tracker_prefs(&t, &sid), saved);
}

/// With a typed list saved, a public torrent added through the API gets the trackers after its
/// own, in their tiers; a private one, and one that was in the list before, do not. The list is
/// in force again right after a restart.
#[test]
fn new_public_downloads_get_the_typed_trackers() {
    let dir = temp_dir("trackers-added");
    let own = "udp://127.0.0.1:9/own";
    let list = format!("{EXTRA_A}\n{EXTRA_B}\n\n{EXTRA_C}");
    let with_list = format!("{own}\n\n{list}");
    {
        let mut t = Harness::start_in(dir.clone(), Some(PASS));
        let sid = t.login();
        let before = add_stopped(&t, &sid, "trackers-before", false);
        let r = t.pa(
            &sid,
            "/pa/prefs",
            &format!(
                r#"{{"trackers.append":true,"trackers.list":"{EXTRA_A}\n{EXTRA_B}\n\n{EXTRA_C}","webui.current_password":"{PASS}"}}"#
            ),
        );
        assert_eq!(r.status, 204, "{}", r.text());
        let public = add_stopped(&t, &sid, "trackers-public", false);
        let private = add_stopped(&t, &sid, "trackers-private", true);
        assert_eq!(trackers_of(&t, &sid, &public), with_list);
        assert_eq!(trackers_of(&t, &sid, &private), own, "never a private torrent");
        assert_eq!(trackers_of(&t, &sid, &before), own, "not a torrent already in the list");
        // the shim's tracker list has them too, the private one's not
        let urls = |hash: &str| {
            let Json::Arr(v) = t.get(&sid, &format!("/api/v2/torrents/trackers?hash={hash}")).json() else {
                panic!()
            };
            v.iter().map(|x| s(x.get("url")).to_owned()).collect::<Vec<_>>()
        };
        for extra in [EXTRA_A, EXTRA_B, EXTRA_C] {
            assert!(urls(&public).iter().any(|u| u == extra), "{extra}: {:?}", urls(&public));
            assert!(!urls(&private).iter().any(|u| u == extra), "{extra}: {:?}", urls(&private));
        }
        // through the native add as well
        let (bytes, hash) = torrent_built("trackers-native", Some(own), false);
        let r = t.pa_upload(&sid, "/pa/add", r#"{"start":false}"#, &bytes);
        assert_eq!(r.status, 204, "{}", r.text());
        t.wait_for(&sid, &hash, "the natively added torrent", |x| s(x.get("name")) == "trackers-native");
        assert_eq!(trackers_of(&t, &sid, &hash), with_list);
        // switched off: the next one gets none
        let r = t.pa(
            &sid,
            "/pa/prefs",
            &format!(r#"{{"trackers.append":false,"webui.current_password":"{PASS}"}}"#),
        );
        assert_eq!(r.status, 204, "{}", r.text());
        let off = add_stopped(&t, &sid, "trackers-off", false);
        assert_eq!(trackers_of(&t, &sid, &off), own);
        let r = t.pa(
            &sid,
            "/pa/prefs",
            &format!(r#"{{"trackers.append":true,"webui.current_password":"{PASS}"}}"#),
        );
        assert_eq!(r.status, 204, "{}", r.text());
        // keep the directory for the second run: the harness removes this one instead
        t.dir = temp_dir("trackers-added-scratch");
    }
    let t = Harness::start_in(dir, None);
    let sid = t.login();
    assert_eq!(tracker_prefs(&t, &sid), (Json::Bool(true), list, Json::Bool(false), String::new()));
    let again = add_stopped(&t, &sid, "trackers-after-restart", false);
    assert_eq!(trackers_of(&t, &sid, &again), with_list);
}

// ---- Run Program (D67) ------------------------------------------------------------------------

/// A command line whose program does not exist: nothing can start, whatever a test does.
const RUN_NOWHERE: &str = r#""/nonexistent/rookparcel-test/none" "%N" %I"#;
/// What a request from another computer is told.
const RUN_REMOTE: &str = "Run Program can be changed only on the computer that runs Rookparcel.";
/// A client behind a reverse proxy on this machine: not this computer (`api::is_local`).
const ELSEWHERE: (&str, &str) = ("X-Forwarded-For", "203.0.113.9");

/// The four Run Program values: (added on, added, finished on, finished).
fn run_prefs(t: &Harness, sid: &str) -> (Json, String, Json, String) {
    let m = t.get(sid, "/pa/prefs").json();
    let value = |id: &str| m.get("fields").unwrap().get(id).unwrap().get("value").cloned().unwrap();
    (
        value("run.added_enabled"),
        s(Some(&value("run.added"))).to_owned(),
        value("run.finished_enabled"),
        s(Some(&value("run.finished"))).to_owned(),
    )
}

/// A body that switches "when a torrent finishes" on with `line`, with `password` if any.
fn run_body(line: &str, password: Option<&str>) -> String {
    let mut j = Json::obj().with("run.finished_enabled", true).with("run.finished", line);
    if let Some(p) = password {
        j.set("webui.current_password", p);
    }
    j.to_json()
}

/// `POST /pa/prefs` as the page sends it, with more headers (a proxy's, an API key).
fn pa_from(t: &Harness, sid: Option<&str>, extra: &[(&str, &str)], body: &str) -> Resp {
    let origin = format!("http://{}", t.host());
    let mut headers = vec![("Origin", origin.as_str()), ("X-Requested-With", "Rookparcel")];
    if let Some(sid) = sid {
        headers.push(("Cookie", sid));
    }
    headers.extend_from_slice(extra);
    t.req("POST", "/pa/prefs", &headers, Body::Json(body))
}

/// The Logger's lines, as the Logger tab of `hash` shows them (all of the session's).
fn logger_lines(t: &Harness, sid: &str, hash: &str) -> Vec<String> {
    let (mut ws, _) = Ws::connect(t, sid);
    ws.send_text(&format!(r#"{{"t":"detail","id":"{hash}","tab":"logger"}}"#));
    let m = ws.detail_until("logger");
    let Some(Json::Arr(lines)) = m.get("lines") else { panic!("{}", m.to_json()) };
    lines.iter().map(|l| if let Json::Arr(v) = l { s(v.get(1)).to_owned() } else { String::new() }).collect()
}

/// Rules A, B, C, H and I: the Run Program page sits under Advanced after Trackers; its four
/// settings change only from this computer and only with the current password; a request from
/// elsewhere is refused before its password is looked at, keeps its session and leaves a
/// Logger line; a line that is switched on must be one that can be started; what was saved is
/// there again after a restart.
#[test]
fn run_program_changes_only_on_this_computer_with_the_password() {
    let dir = temp_dir("run-program");
    let t = Harness::start_in(dir.clone(), Some(PASS));
    let sid = t.login();
    let m = t.get(&sid, "/pa/prefs").json();
    let Some(Json::Arr(pages)) = m.get("pages") else { panic!("{}", m.to_json()) };
    let ids: Vec<&str> = pages.iter().map(|p| s(p.get("id"))).collect();
    assert_eq!(ids[ids.len() - 2..], ["trackers", "run_program"], "{ids:?}");
    let page = pages.last().unwrap();
    assert_eq!((s(page.get("title")), s(page.get("under"))), ("Run Program", "advanced"));
    let text = page.to_json();
    for part in [
        r#""f":"run.added_enabled""#,
        r#""f":"run.added","enabled_by":"run.added_enabled""#,
        r#""f":"run.finished_enabled""#,
        r#""f":"run.finished","enabled_by":"run.finished_enabled""#,
        "without a command shell",
        "Whoever can change these lines can run programs under your account",
    ] {
        assert!(text.contains(part), "{part}: {text}");
    }
    assert!(!text.contains(RUN_REMOTE), "this computer may change them: {text}");
    let field =
        |m: &Json, id: &str| m.get("fields").unwrap().get(id).unwrap_or_else(|| panic!("{id}")).clone();
    assert_eq!(s(field(&m, "run.added_enabled").get("type")), "bool");
    assert_eq!(s(field(&m, "run.added").get("type")), "text");
    assert_eq!(s(field(&m, "run.finished_enabled").get("type")), "bool");
    assert_eq!(s(field(&m, "run.finished").get("type")), "text");
    assert_eq!(s(field(&m, "run.added_enabled").get("label")), "Run this program when a torrent is added:");
    const RUN_IDS: [&str; 4] = ["run.added_enabled", "run.added", "run.finished_enabled", "run.finished"];
    for id in RUN_IDS {
        assert!(!s(field(&m, id).get("help")).is_empty(), "{id} has no help text");
        assert!(field(&m, id).get("readonly").is_none(), "{id}");
    }
    let off = (Json::Bool(false), String::new(), Json::Bool(false), String::new());
    assert_eq!(run_prefs(&t, &sid), off, "off by default");
    assert!(!t.web.run_program_enabled());

    // A: from this computer, none of the four without the current password
    for body in [
        Json::obj().with("run.added_enabled", true).with("run.added", RUN_NOWHERE).to_json(),
        Json::obj().with("run.added", RUN_NOWHERE).to_json(),
        Json::obj().with("run.finished", RUN_NOWHERE).to_json(),
        run_body(RUN_NOWHERE, None),
    ] {
        let r = t.pa(&sid, "/pa/prefs", &body);
        assert_eq!(r.status, 400, "{body}");
        assert!(r.text().contains("webui.current_password"), "{body}: {}", r.text());
    }
    assert_eq!(run_prefs(&t, &sid), off);
    assert_eq!(t.get(&sid, "/api/v2/app/version").status, 200, "no password given: the session stays");

    // I: with it, the line is checked while its box is on
    let bad = |body: String| {
        let r = t.pa(&sid, "/pa/prefs", &body);
        assert_eq!(r.status, 400, "{body}: {}", r.text());
        s(r.json().get("error")).to_owned()
    };
    assert_eq!(
        bad(run_body(r#""C:\Program Files\x.exe %N"#, Some(PASS))),
        "run.finished: The command line has a double quote that is never closed."
    );
    assert_eq!(
        bad(run_body("", Some(PASS))),
        "run.finished: Enter the program to run, or clear the check box."
    );
    assert_eq!(
        bad(run_body("%N.exe --go", Some(PASS))),
        "run.finished: The program's path must not contain a code such as %N: only the arguments may."
    );
    assert_eq!(
        bad(run_body(&format!("prog {}", "x".repeat(5000)), Some(PASS))),
        "run.finished: The command line is too long or has a line break in it."
    );
    assert_eq!(
        bad(format!(
            r#"{{"run.added_enabled":true,"run.added":"\"open","webui.current_password":"{PASS}"}}"#
        )),
        "run.added: The command line has a double quote that is never closed."
    );
    assert_eq!(run_prefs(&t, &sid), off);

    // B: from elsewhere, refused with the reason whatever the password (the right one, a wrong
    // one, none): the password is not looked at, so the session stays
    let hash = add_stopped(&t, &sid, "run-program-logger", false);
    for password in [Some(PASS), Some("a-guess"), None] {
        let r = pa_from(&t, Some(&sid), &[ELSEWHERE], &run_body(RUN_NOWHERE, password));
        assert_eq!(r.status, 400, "{password:?}");
        assert_eq!(s(r.json().get("error")), format!("run.finished_enabled: {RUN_REMOTE}"), "{password:?}");
        assert_eq!(t.get(&sid, "/api/v2/app/version").status, 200, "{password:?}: the session stays");
    }
    assert_eq!(run_prefs(&t, &sid), off);
    // every other proxy header, and a forwarded address that claims to be this computer
    for forwarded in
        [("Forwarded", "for=203.0.113.9"), ("X-Real-IP", "203.0.113.9"), ("X-Forwarded-For", "127.0.0.1")]
    {
        let r = pa_from(&t, Some(&sid), &[forwarded], &run_body(RUN_NOWHERE, Some(PASS)));
        assert_eq!((r.status, r.text().contains(RUN_REMOTE)), (400, true), "{forwarded:?}: {}", r.text());
    }
    assert_eq!(run_prefs(&t, &sid), off);
    // each refusal is in the Logger with the client's address, the one the ban list counts
    let lines = logger_lines(&t, &sid, &hash);
    let refused = "Run Program: a change from 203.0.113.9 was refused (not this computer)";
    assert_eq!(lines.iter().filter(|l| *l == refused).count(), 3, "{lines:?}");
    // (the other headers name no address the ban list would count: the proxy's own stands,
    // logged as a proxy)
    let proxy = "Run Program: a change from 127.0.0.1 was refused (passed on by a proxy)";
    assert_eq!(lines.iter().filter(|l| *l == proxy).count(), 3, "{lines:?}");
    // C: such a session sees the four read-only, with the reason on the page
    let theirs = t.req("GET", "/pa/prefs", &[("Cookie", &sid), ELSEWHERE], Body::None).json();
    for id in RUN_IDS {
        assert_eq!(field(&theirs, id).get("readonly"), Some(&Json::Bool(true)), "{id}");
    }
    assert!(field(&theirs, "trackers.url").get("readonly").is_none());
    let Some(Json::Arr(their_pages)) = theirs.get("pages") else { panic!() };
    assert!(their_pages.last().unwrap().to_json().contains(RUN_REMOTE));

    // A: this computer and the current password
    let r = t.pa(&sid, "/pa/prefs", &run_body(&format!("  {RUN_NOWHERE} "), Some(PASS)));
    assert_eq!(r.status, 204, "{}", r.text());
    let saved = (Json::Bool(false), String::new(), Json::Bool(true), RUN_NOWHERE.to_owned());
    assert_eq!(run_prefs(&t, &sid), saved, "read back, trimmed");
    assert!(t.web.run_program_enabled());
    // a session from elsewhere sees that the line is on, not the line (as the shim's autorun_*)
    let theirs = t.req("GET", "/pa/prefs", &[("Cookie", &sid), ELSEWHERE], Body::None).json();
    assert_eq!(field(&theirs, "run.finished").get("value"), Some(&Json::Str(String::new())));
    assert_eq!(field(&theirs, "run.finished_enabled").get("value"), Some(&Json::Bool(true)));
    // H: the daemon's starter has the line by the next batch of alerts
    wait_until("the starter armed", || t.web.run_program_armed());
    // the same values again are no change and need no password
    assert_eq!(t.pa(&sid, "/pa/prefs", &run_body(RUN_NOWHERE, None)).status, 204);
    // stored as the frontend's keys; the remote option is not a stored thing
    let stored = std::fs::read_to_string(dir.join("state").join(STATE_FILE)).unwrap();
    assert!(stored.contains(r#""run.finished_enabled":"1""#), "{stored}");
    assert!(stored.contains("rookparcel-test/none"), "{stored}");
    assert!(!stored.contains("remote_run") && !stored.contains("remote-run"), "{stored}");

    // B: switching it off, or changing the line, is no different: not from elsewhere
    for body in [
        format!(r#"{{"run.finished_enabled":false,"webui.current_password":"{PASS}"}}"#),
        format!(r#"{{"run.finished":"/bin/evil","webui.current_password":"{PASS}"}}"#),
        format!(r#"{{"run.added_enabled":true,"run.added":"/bin/evil","webui.current_password":"{PASS}"}}"#),
    ] {
        let r = pa_from(&t, Some(&sid), &[ELSEWHERE], &body);
        assert_eq!((r.status, r.text().contains(RUN_REMOTE)), (400, true), "{body}: {}", r.text());
    }
    // nothing else in a refused request is taken either
    let r = pa_from(
        &t,
        Some(&sid),
        &[ELSEWHERE],
        &format!(
            r#"{{"ui.add_stopped":true,"run.finished_enabled":false,"webui.current_password":"{PASS}"}}"#
        ),
    );
    assert_eq!(r.status, 400);
    let m = t.get(&sid, "/pa/prefs").json();
    assert_eq!(field(&m, "ui.add_stopped").get("value"), Some(&Json::Bool(false)));
    assert_eq!(run_prefs(&t, &sid), saved);
    // a request from elsewhere that changes none of the four is an ordinary one
    let r = pa_from(&t, Some(&sid), &[ELSEWHERE], &run_body(RUN_NOWHERE, None));
    assert_eq!(r.status, 204, "{}", r.text());

    // A: a wrong password from this computer ends the session, as for every security field
    let r = t.pa(&sid, "/pa/prefs", r#"{"run.finished_enabled":false,"webui.current_password":"a-guess"}"#);
    assert_eq!(r.status, 400);
    assert!(r.text().contains("webui.current_password"), "{}", r.text());
    assert_eq!(t.get(&sid, "/api/v2/app/version").status, 403, "the session is over");
    let sid = t.login();
    assert_eq!(run_prefs(&t, &sid), saved);

    // H: there again after a restart, and the starter with it (the harness removes another
    // directory, so this one stays for the second run)
    let mut t = t;
    t.dir = temp_dir("run-program-scratch");
    drop(t);
    let t = Harness::start_in(dir, None);
    let sid = t.login();
    assert_eq!(run_prefs(&t, &sid), saved);
    assert!(t.web.run_program_enabled());
    wait_until("the starter armed after the restart", || t.web.run_program_armed());
    // ... and the gate is as closed as before
    let off_body = format!(r#"{{"run.finished_enabled":false,"webui.current_password":"{PASS}"}}"#);
    let r = pa_from(&t, Some(&sid), &[ELSEWHERE], &off_body);
    assert_eq!((r.status, r.text().contains(RUN_REMOTE)), (400, true), "{}", r.text());
    assert_eq!(t.pa(&sid, "/pa/prefs", &off_body).status, 204);
    assert!(!t.web.run_program_enabled());
    wait_until("the starter disarmed", || !t.web.run_program_armed());
}

/// Rule C: `--webui-remote-run-program` opens the gate for other computers, and nothing else:
/// the current password is needed all the same, the shim stays shut, and the option is the
/// command line's alone (a daemon started without it on the same files has the gate closed).
#[test]
fn the_remote_run_program_option_opens_the_gate_but_not_the_password() {
    let dir = temp_dir("run-program-remote");
    let start = |remote: bool| {
        let settings = Harness::settings();
        let session = Session::start(SessionParams {
            settings: settings.clone(),
            state_dir: None,
            ..Default::default()
        })
        .unwrap();
        Harness::with_config(dir.clone(), Some(PASS), settings, session, Vec::new(), 2, remote)
    };
    let t = start(true);
    let sid = t.login();
    let off = (Json::Bool(false), String::new(), Json::Bool(false), String::new());
    // the page of a session from elsewhere is an ordinary one
    let theirs = t.req("GET", "/pa/prefs", &[("Cookie", &sid), ELSEWHERE], Body::None).json();
    for id in ["run.added_enabled", "run.added", "run.finished_enabled", "run.finished"] {
        assert!(theirs.get("fields").unwrap().get(id).unwrap().get("readonly").is_none(), "{id}");
    }
    assert!(!theirs.to_json().contains(RUN_REMOTE));
    // without the password: refused as every security field is
    let r = pa_from(&t, Some(&sid), &[ELSEWHERE], &run_body(RUN_NOWHERE, None));
    assert_eq!(r.status, 400);
    assert!(r.text().contains("webui.current_password"), "{}", r.text());
    assert_eq!(run_prefs(&t, &sid), off);
    // the checks hold
    let r = pa_from(&t, Some(&sid), &[ELSEWHERE], &run_body("\"open", Some(PASS)));
    assert_eq!(r.status, 400);
    assert!(r.text().contains("double quote"), "{}", r.text());
    // with it: accepted from elsewhere
    let r = pa_from(&t, Some(&sid), &[ELSEWHERE], &run_body(RUN_NOWHERE, Some(PASS)));
    assert_eq!(r.status, 204, "{}", r.text());
    let saved = (Json::Bool(false), String::new(), Json::Bool(true), RUN_NOWHERE.to_owned());
    assert_eq!(run_prefs(&t, &sid), saved);
    // D: the shim takes none of it, option or not
    let set = format!(
        "json={}",
        enc(&format!(
            r#"{{"autorun_enabled":false,"autorun_program":"/bin/evil","autorun_on_torrent_added_enabled":true,"autorun_on_torrent_added_program":"/bin/evil","web_ui_current_password":"{PASS}"}}"#
        ))
    );
    for extra in [&[][..], &[ELSEWHERE][..]] {
        let mut headers = vec![("Cookie", sid.as_str())];
        headers.extend_from_slice(extra);
        let r = t.req("POST", "/api/v2/app/setPreferences", &headers, Body::Form(&set));
        assert_eq!(r.status, 200, "{}", r.text());
        assert_eq!(run_prefs(&t, &sid), saved);
    }
    // a wrong password from elsewhere ends the session here: it was looked at
    let r = pa_from(&t, Some(&sid), &[ELSEWHERE], &run_body("/bin/evil", Some("a-guess")));
    assert_eq!(r.status, 400);
    assert_eq!(t.get(&sid, "/api/v2/app/version").status, 403);
    let stored = std::fs::read_to_string(dir.join("state").join(STATE_FILE)).unwrap();
    assert!(!stored.contains("remote_run") && !stored.contains("remote-run"), "{stored}");

    // the same files without the option: the saved line is there, the gate is closed
    let mut t = t;
    t.dir = temp_dir("run-program-remote-scratch");
    drop(t);
    let t = start(false);
    let sid = t.login();
    assert_eq!(run_prefs(&t, &sid), saved);
    let r = pa_from(
        &t,
        Some(&sid),
        &[ELSEWHERE],
        &format!(r#"{{"run.finished_enabled":false,"webui.current_password":"{PASS}"}}"#),
    );
    assert_eq!((r.status, r.text().contains(RUN_REMOTE)), (400, true), "{}", r.text());
    assert_eq!(run_prefs(&t, &sid), saved);
    // no request switches the option on: not as a preference, natively or through the shim
    for id in ["webui.remote_run_program", "webui-remote-run-program", "run.remote", "remote_run_program"] {
        let body = format!(r#"{{"{id}":true,"webui.current_password":"{PASS}"}}"#);
        let r = t.pa(&sid, "/pa/prefs", &body);
        assert_eq!(r.status, 400, "{id}");
        assert!(r.text().contains("unknown preference"), "{id}: {}", r.text());
    }
    let r = pa_from(
        &t,
        Some(&sid),
        &[ELSEWHERE],
        &format!(r#"{{"run.finished_enabled":false,"webui.current_password":"{PASS}"}}"#),
    );
    assert_eq!(r.status, 400);
    assert_eq!(run_prefs(&t, &sid), saved);
}

/// Rules A (2) and D: sessions that gave no password (the loopback bypass, the API key, the
/// subnet whitelist) cannot change the Run Program lines, though they are on this computer;
/// qBittorrent's `autorun_*` keys are ignored by `app/setPreferences` from everyone, and
/// `app/preferences` shows the command lines only to a client on this computer.
#[test]
fn passwordless_sessions_and_the_shim_cannot_change_run_program() {
    let t = Harness::start("run-program-bypass");
    let sid = t.login();
    let mut setup = json::parse(&run_body(RUN_NOWHERE, Some(PASS))).unwrap();
    setup.set("webui.bypass_local_auth", true);
    setup.set("webui.api_key", API_KEY);
    setup.set("webui.api_key_enabled", true);
    let r = t.pa(&sid, "/pa/prefs", &setup.to_json());
    assert_eq!(r.status, 204, "{}", r.text());
    let saved = (Json::Bool(false), String::new(), Json::Bool(true), RUN_NOWHERE.to_owned());
    assert_eq!(run_prefs(&t, &sid), saved);
    let origin = format!("http://{}", t.host());
    let auth = format!("Bearer {API_KEY}");
    let attempts = [
        r#"{"run.finished_enabled":false}"#,
        r#"{"run.finished":"/bin/evil --now"}"#,
        r#"{"run.added_enabled":true,"run.added":"/bin/evil"}"#,
        r#"{"run.added":"/bin/evil"}"#,
    ];
    let keys = |password: bool| {
        let mut j = Json::obj()
            .with("autorun_enabled", false)
            .with("autorun_program", "/bin/evil \"%F\"")
            .with("autorun_on_torrent_added_enabled", true)
            .with("autorun_on_torrent_added_program", "/bin/evil \"%F\"");
        if password {
            j.set("web_ui_current_password", PASS);
        }
        j
    };
    let set = |password: bool| format!("json={}", enc(&keys(password).to_json()));
    // the loopback bypass (no cookie at all), then the API key
    for who in [None, Some(("Authorization", auth.as_str()))] {
        let mut headers = vec![("Origin", origin.as_str()), ("X-Requested-With", "Rookparcel")];
        headers.extend(who);
        assert_eq!(t.req("GET", "/pa/prefs", &headers, Body::None).status, 200, "{who:?} is let in");
        for body in attempts {
            let r = t.req("POST", "/pa/prefs", &headers, Body::Json(body));
            assert_eq!(r.status, 400, "{who:?} {body}");
            assert!(r.text().contains("webui.current_password"), "{who:?} {body}: {}", r.text());
        }
        // another preference is theirs to change
        let r = t.req("POST", "/pa/prefs", &headers, Body::Json(r#"{"ui.add_stopped":true}"#));
        assert_eq!(r.status, 204, "{who:?}: {}", r.text());
        // D: the shim, with and without the current password
        let mut headers: Vec<(&str, &str)> = Vec::new();
        headers.extend(who);
        for password in [false, true] {
            let r = t.req("POST", "/api/v2/app/setPreferences", &headers, Body::Form(&set(password)));
            assert_eq!(r.status, 200, "{who:?}: {}", r.text());
            assert_eq!(run_prefs(&t, &sid), saved, "{who:?} {password}");
        }
    }
    // D: a logged-in session's setPreferences changes none of it either, though the same call
    // does change what the shim supports
    for password in [false, true] {
        let mut j = keys(password);
        j.set("max_active_downloads", 9i64);
        let form = format!("json={}", enc(&j.to_json()));
        let r = t.post(&sid, "/api/v2/app/setPreferences", &form);
        assert_eq!(r.status, 200, "{}", r.text());
        assert_eq!(run_prefs(&t, &sid), saved, "{password}");
    }
    let p = t.get(&sid, "/api/v2/app/preferences").json();
    assert_eq!(p.get("max_active_downloads").and_then(Json::as_i64), Some(9));
    // D: reads. Whether they are on, to everyone; the command lines, to this computer only
    assert_eq!(p.get("autorun_enabled"), Some(&Json::Bool(true)));
    assert_eq!(s(p.get("autorun_program")), RUN_NOWHERE);
    assert_eq!(p.get("autorun_on_torrent_added_enabled"), Some(&Json::Bool(false)));
    assert_eq!(s(p.get("autorun_on_torrent_added_program")), "");
    for forwarded in [ELSEWHERE, ("Forwarded", "for=203.0.113.9"), ("X-Real-IP", "203.0.113.9")] {
        let p = t.req("GET", "/api/v2/app/preferences", &[("Cookie", &sid), forwarded], Body::None).json();
        assert_eq!(p.get("autorun_enabled"), Some(&Json::Bool(true)), "{forwarded:?}");
        assert_eq!(p.get("autorun_program"), Some(&Json::from("")), "{forwarded:?}");
        assert_eq!(p.get("autorun_on_torrent_added_program"), Some(&Json::from("")), "{forwarded:?}");
        assert!(!p.to_json().contains("rookparcel-test"), "{forwarded:?}");
    }
    // the subnet whitelist in place of the loopback bypass
    let r = t.pa(
        &sid,
        "/pa/prefs",
        &format!(
            r#"{{"webui.bypass_local_auth":false,"webui.bypass_auth_subnets":"127.0.0.0/8","webui.current_password":"{PASS}"}}"#
        ),
    );
    assert_eq!(r.status, 204, "{}", r.text());
    let headers = [("Origin", origin.as_str()), ("X-Requested-With", "Rookparcel")];
    for body in attempts {
        let r = t.req("POST", "/pa/prefs", &headers, Body::Json(body));
        assert_eq!(r.status, 400, "subnet {body}");
        assert!(r.text().contains("webui.current_password"), "subnet {body}: {}", r.text());
    }
    assert_eq!(run_prefs(&t, &sid), saved);
    // no other native command takes a preference: the four ids are unknown to them
    for path in ["/pa/session/limits", "/pa/torrents/label", "/pa/prefs/trackers/update"] {
        let _ = t.pa(&sid, path, r#"{"run.finished_enabled":false,"run.finished":"/bin/evil","ids":[]}"#);
        assert_eq!(run_prefs(&t, &sid), saved, "{path}");
    }
}

/// Rules G and H, end to end, and the one test in which a program really starts: the daemon's
/// own binary asked for its version, which prints a line and ends. Set from this computer with
/// the password, it runs once for a torrent that is added, its start and its end are in the
/// Logger, and after the line is switched off nothing runs for the next torrent.
#[test]
fn a_program_runs_when_a_torrent_is_added_and_the_logger_says_so() {
    let t = Harness::start("run-program-e2e");
    let sid = t.login();
    let nox = env!("CARGO_BIN_EXE_rookparcel-nox");
    let line = format!(r#""{nox}" --version"#);
    let body = Json::obj()
        .with("run.added_enabled", true)
        .with("run.added", line.as_str())
        .with("webui.current_password", PASS)
        .to_json();
    let before = add_stopped(&t, &sid, "run-before-it-was-set", false);
    assert!(!logger_lines(&t, &sid, &before).iter().any(|l| l.starts_with("Run Program")));
    assert_eq!(t.pa(&sid, "/pa/prefs", &body).status, 204);
    wait_until("the starter armed", || t.web.run_program_armed());
    let hash = add_stopped(&t, &sid, "run-when-added", false);
    let started = format!("Run Program: started {nox} (1 arguments)");
    let ended = format!("Run Program: {nox} ended");
    let of = |lines: &[String], what: &str| lines.iter().filter(|l| *l == what).count();
    wait_until("the program's start and end in the Logger", || {
        let lines = logger_lines(&t, &sid, &hash);
        of(&lines, &started) == 1 && of(&lines, &ended) == 1
    });
    // switched off: the next torrent starts nothing
    let r = t.pa(
        &sid,
        "/pa/prefs",
        &format!(r#"{{"run.added_enabled":false,"webui.current_password":"{PASS}"}}"#),
    );
    assert_eq!(r.status, 204, "{}", r.text());
    wait_until("the starter disarmed", || !t.web.run_program_armed());
    let after = add_stopped(&t, &sid, "run-after-it-was-switched-off", false);
    std::thread::sleep(Duration::from_millis(600));
    let lines = logger_lines(&t, &sid, &after);
    assert_eq!((of(&lines, &started), of(&lines, &ended)), (1, 1), "{lines:?}");
}

// ---- download order, Copy Magnet Link, Export .torrent (D72, D73) ------------------------------

/// Polls `sync/maindata` diffs from `rid` until one carries `field` = `want` for `hash`: a
/// change of the flag bumps the torrent's row. The rid to go on from.
fn diff_until(t: &Harness, sid: &str, mut rid: i64, hash: &str, field: &str, want: bool) -> i64 {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let m = t.maindata(sid, rid);
        let row = m.get("torrents").and_then(|ts| ts.get(hash));
        rid = m.get("rid").and_then(Json::as_i64).unwrap();
        if row.and_then(|r| r.get(field)) == Some(&Json::Bool(want)) {
            return rid;
        }
        assert!(Instant::now() < deadline, "no diff with {field}={want}: {}", m.to_json());
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn flag_of(x: &Json, field: &str) -> bool {
    x.get(field).and_then(Json::as_bool).unwrap_or_else(|| panic!("{field}: {}", x.to_json()))
}

/// The two download order flags through the shim's toggles and the native commands: in
/// `torrents/info`, in `sync/maindata` diffs, in the Properties dialog's tri-states, and after a
/// restart (the engine's resume data).
#[test]
fn download_order_flags_through_the_shim_the_native_api_and_a_restart() {
    let dir = temp_dir("download-order");
    let (a, b);
    {
        let mut t = Harness::start_with(dir.clone(), Harness::settings());
        let sid = t.login();
        a = add_stopped(&t, &sid, "order-alpha", false);
        b = add_stopped(&t, &sid, "order-bravo", false);
        let x = t.wait_for(&sid, &a, "alpha", |_| true);
        assert!(!flag_of(&x, "seq_dl") && !flag_of(&x, "f_l_piece_prio"));
        let rid = t.maindata(&sid, 0).get("rid").and_then(Json::as_i64).unwrap();

        // the shim: POST only, each torrent flips on its own
        assert_eq!(t.get(&sid, &format!("/api/v2/torrents/toggleSequentialDownload?hashes={a}")).status, 405);
        assert_eq!(t.get(&sid, &format!("/api/v2/torrents/toggleFirstLastPiecePrio?hashes={a}")).status, 405);
        let r = t.post(&sid, "/api/v2/torrents/toggleSequentialDownload", &format!("hashes={a}"));
        assert_eq!(r.status, 200, "{}", r.text());
        let rid = diff_until(&t, &sid, rid, &a, "seq_dl", true);
        t.wait_for(&sid, &a, "seq_dl on", |x| flag_of(x, "seq_dl"));
        let r = t.post(&sid, "/api/v2/torrents/toggleFirstLastPiecePrio", &format!("hashes={a}"));
        assert_eq!(r.status, 200, "{}", r.text());
        let rid = diff_until(&t, &sid, rid, &a, "f_l_piece_prio", true);
        let x = t.wait_for(&sid, &a, "f_l_piece_prio on", |x| flag_of(x, "f_l_piece_prio"));
        assert!(flag_of(&x, "seq_dl"));
        // `all`: alpha's goes off, bravo's on
        let r = t.post(&sid, "/api/v2/torrents/toggleSequentialDownload", "hashes=all");
        assert_eq!(r.status, 200);
        let rid = diff_until(&t, &sid, rid, &a, "seq_dl", false);
        t.wait_for(&sid, &b, "bravo's seq_dl on", |x| flag_of(x, "seq_dl"));

        // the native commands set, they do not toggle
        let r = t.pa(&sid, "/pa/torrents/sequential", &format!(r#"{{"ids":["{a}","{b}"],"on":true}}"#));
        assert_eq!(r.status, 204, "{}", r.text());
        diff_until(&t, &sid, rid, &a, "seq_dl", true);
        let r = t.pa(&sid, "/pa/torrents/first-last", &format!(r#"{{"ids":["{a}"],"on":false}}"#));
        assert_eq!(r.status, 204, "{}", r.text());
        t.wait_for(&sid, &a, "f_l off", |x| !flag_of(x, "f_l_piece_prio") && flag_of(x, "seq_dl"));
        t.wait_for(&sid, &b, "bravo still sequential", |x| flag_of(x, "seq_dl"));
        let r = t.pa(&sid, "/pa/torrents/first-last", r#"{"all":true,"filter":{"search":"BRAVO"}}"#);
        assert_eq!(r.status, 204, "{}", r.text());
        t.wait_for(&sid, &b, "bravo's f_l on", |x| flag_of(x, "f_l_piece_prio"));
        let x = t.wait_for(&sid, &a, "alpha", |_| true);
        assert!(!flag_of(&x, "f_l_piece_prio"), "outside the filter");
        let none = r#"{"ids":["0000000000000000000000000000000000000000"],"on":true}"#;
        assert_eq!(t.pa(&sid, "/pa/torrents/sequential", none).status, 404);

        // Properties: the two tri-states and can_sequential, like Initial Seeding
        let props = |ids: &str| t.get(&sid, &format!("/pa/torrents/properties?ids={ids}")).json();
        let field = |p: &Json, k: &str| s(p.get("fields").and_then(|f| f.get(k))).to_owned();
        let p = props(&a);
        assert_eq!((field(&p, "sequential"), field(&p, "first_last")), ("on".into(), "off".into()));
        assert_eq!(p.get("can_sequential").and_then(Json::as_bool), Some(true));
        let both = props(&format!("{a},{b}"));
        assert_eq!((field(&both, "sequential"), field(&both, "first_last")), ("on".into(), "mixed".into()));
        let r = t.pa(
            &sid,
            "/pa/torrents/properties",
            &format!(r#"{{"ids":["{a}"],"fields":{{"sequential":"off","first_last":"on"}}}}"#),
        );
        assert_eq!(r.status, 204, "{}", r.text());
        let deadline = Instant::now() + Duration::from_secs(10);
        while (field(&props(&a), "sequential"), field(&props(&a), "first_last"))
            != ("off".into(), "on".into())
        {
            assert!(Instant::now() < deadline, "{}", props(&a).to_json());
            std::thread::sleep(Duration::from_millis(50));
        }
        let x = t.wait_for(&sid, &a, "the dialog's flags", |x| flag_of(x, "f_l_piece_prio"));
        assert!(!flag_of(&x, "seq_dl"));
        let bad = format!(r#"{{"ids":["{a}"],"fields":{{"first_last":"sideways"}}}}"#);
        assert_eq!(t.pa(&sid, "/pa/torrents/properties", &bad).status, 400);
        // keep the directory for the second run: the harness removes this one instead
        t.dir = temp_dir("download-order-scratch");
    }
    // the engine's resume data keeps them: alpha first and last, bravo both
    let t = Harness::start_with(dir, Harness::settings());
    let sid = t.login();
    let x = t.wait_for(&sid, &a, "alpha restored", |x| s(x.get("name")) == "order-alpha");
    assert_eq!((flag_of(&x, "seq_dl"), flag_of(&x, "f_l_piece_prio")), (false, true), "{}", x.to_json());
    let x = t.wait_for(&sid, &b, "bravo restored", |x| s(x.get("name")) == "order-bravo");
    assert_eq!((flag_of(&x, "seq_dl"), flag_of(&x, "f_l_piece_prio")), (true, true), "{}", x.to_json());
}

/// `torrents/add`'s `sequentialDownload` and `firstLastPiecePrio`, and the native add's
/// `sequential` and `first_last` (an upload and a magnet).
#[test]
fn adds_take_the_download_order() {
    let t = Harness::start("add-order");
    let sid = t.login();
    let (bytes, hash) = torrent_named("add-order-shim", None);
    let fields = [("paused", "true"), ("sequentialDownload", "true"), ("firstLastPiecePrio", "true")];
    let (body, boundary) = multipart(&fields, &bytes);
    let r = t.req("POST", "/api/v2/torrents/add", &[("Cookie", &sid)], Body::Multipart(&body, boundary));
    assert_eq!((r.status, r.text().as_str()), (200, "Ok."));
    t.wait_for(&sid, &hash, "both flags from the shim's add", |x| {
        flag_of(x, "seq_dl") && flag_of(x, "f_l_piece_prio")
    });
    // only one of them
    let (bytes, hash) = torrent_named("add-order-shim-fl", None);
    let (body, boundary) = multipart(&[("paused", "true"), ("firstLastPiecePrio", "true")], &bytes);
    let r = t.req("POST", "/api/v2/torrents/add", &[("Cookie", &sid)], Body::Multipart(&body, boundary));
    assert_eq!(r.status, 200);
    let x = t.wait_for(&sid, &hash, "first and last only", |x| flag_of(x, "f_l_piece_prio"));
    assert!(!flag_of(&x, "seq_dl"));

    // the page's Add dialog
    let (bytes, hash) = torrent_named("add-order-native", None);
    let r = t.pa_upload(&sid, "/pa/add", r#"{"start":false,"sequential":true,"first_last":true}"#, &bytes);
    assert_eq!(r.status, 204, "{}", r.text());
    t.wait_for(&sid, &hash, "both flags from the native add", |x| {
        flag_of(x, "seq_dl") && flag_of(x, "f_l_piece_prio")
    });
    let magnet = "3323456789abcdef0123456789abcdef01234567";
    let r = t.pa(&sid, "/pa/add", &format!(r#"{{"url":"magnet:?xt=urn:btih:{magnet}","first_last":true}}"#));
    assert_eq!(r.status, 204, "{}", r.text());
    let x = t.wait_for(&sid, magnet, "a magnet's flag", |x| flag_of(x, "f_l_piece_prio"));
    assert!(!flag_of(&x, "seq_dl"));
    let r = t.pa(&sid, "/pa/add", &format!(r#"{{"url":"magnet:?xt=urn:btih:{magnet}","first_last":"yes"}}"#));
    assert_eq!(r.status, 400, "not a boolean");
}

/// Export .torrent through both front doors: the bytes parse back to the same torrent, they
/// come as an attachment named after it; an unknown hash is 404, a magnet without its metadata
/// 409. Copy Magnet Link's endpoint gives `xt`, `dn` and `tr`. None of them answers without a
/// login.
#[test]
fn export_and_magnet_links() {
    use rookparcel_core::metainfo::{TorrentInfo, parse_magnet_uri};
    let t = Harness::start("export");
    let sid = t.login();
    let (bytes, hash) = torrent_with(Some("udp://127.0.0.1:9/announce"));
    let (body, boundary) = multipart(&[("paused", "true")], &bytes);
    let r = t.req("POST", "/api/v2/torrents/add", &[("Cookie", &sid)], Body::Multipart(&body, boundary));
    assert_eq!(r.status, 200);
    t.wait_for(&sid, &hash, "the added torrent", |x| s(x.get("name")) == "webui-test");

    for path in [
        format!("/pa/torrents/export?id={}", hash.to_uppercase()),
        format!("/api/v2/torrents/export?hash={hash}"),
    ] {
        let r = t.get(&sid, &path);
        assert_eq!(r.status, 200, "{path}: {}", r.text());
        assert_eq!(r.header("content-type"), Some("application/x-bittorrent"), "{path}");
        assert_eq!(
            r.header("content-disposition"),
            Some("attachment; filename=\"webui-test.torrent\"; filename*=UTF-8''webui-test.torrent"),
            "{path}"
        );
        assert_eq!(r.header("cache-control"), Some("no-store"), "{path}");
        let ti = TorrentInfo::from_bytes(&r.body).unwrap_or_else(|e| panic!("{path}: {e:?}"));
        assert_eq!(ti.info_hashes().v1.map(|h| h.to_hex()), Some(hash.clone()), "{path}");
        assert_eq!(ti.name(), "webui-test");
    }
    // the shim's export takes either method; the native one is a GET (a download by
    // navigation), not a command
    let r = t.post(&sid, "/api/v2/torrents/export", &format!("hash={hash}"));
    assert_eq!(r.status, 200);
    let r = t.pa(&sid, "/pa/torrents/export", &format!(r#"{{"id":"{hash}"}}"#));
    assert!(r.status >= 400 && r.header("content-disposition").is_none(), "{}", r.status);
    // unknown, missing
    let zero = "0000000000000000000000000000000000000000";
    assert_eq!(t.get(&sid, &format!("/pa/torrents/export?id={zero}")).status, 404);
    assert_eq!(t.get(&sid, &format!("/api/v2/torrents/export?hash={zero}")).status, 404);
    assert_eq!(t.get(&sid, "/pa/torrents/export").status, 400);
    assert_eq!(t.get(&sid, "/api/v2/torrents/export").status, 404);

    // a magnet without metadata (no DHT, no trackers: it never gets any)
    let magnet = "4423456789abcdef0123456789abcdef01234567";
    let r = t.post(&sid, "/api/v2/torrents/add", &format!("urls=magnet:?xt=urn:btih:{magnet}%26dn=no-meta"));
    assert_eq!(r.status, 200, "{}", r.text());
    t.wait_for(&sid, magnet, "the magnet", |_| true);
    let r = t.get(&sid, &format!("/pa/torrents/export?id={magnet}"));
    assert_eq!(r.status, 409, "{}", r.text());
    assert_eq!(r.header("content-type"), Some("application/json"));
    assert!(!s(r.json().get("error")).is_empty());
    let r = t.get(&sid, &format!("/api/v2/torrents/export?hash={magnet}"));
    assert_eq!(r.status, 409, "{}", r.text());

    // Copy Magnet Link: the hash, the name, the trackers
    let r = t.get(&sid, &format!("/pa/torrents/magnet?ids={hash},{magnet}"));
    assert_eq!(r.status, 200, "{}", r.text());
    let Json::Arr(links) = r.json() else { panic!("{}", r.text()) };
    assert_eq!(links.len(), 2, "in the order asked");
    assert_eq!(s(links[0].get("hash")), hash);
    assert_eq!(s(links[0].get("name")), "webui-test");
    let link = s(links[0].get("magnet")).to_owned();
    assert!(link.starts_with(&format!("magnet:?xt=urn:btih:{hash}&dn=webui-test&tr=")), "{link}");
    let m = parse_magnet_uri(&link).unwrap();
    assert_eq!(
        (m.name.as_str(), m.trackers.as_slice()),
        ("webui-test", &["udp://127.0.0.1:9/announce".to_owned()][..])
    );
    assert_eq!(s(links[1].get("hash")), magnet);
    assert!(s(links[1].get("magnet")).starts_with(&format!("magnet:?xt=urn:btih:{magnet}")));
    // without the tracker lists (the page's Export resolving a Ctrl+A selection)
    let Json::Arr(bare) = t.get(&sid, &format!("/pa/torrents/magnet?ids={hash}&trackers=0")).json() else {
        panic!()
    };
    assert!(!s(bare[0].get("magnet")).contains("&tr="), "{}", bare[0].to_json());
    // `all` with the view's filter, by name
    let Json::Arr(all) = t.get(&sid, "/pa/torrents/magnet?all=1&category=all&search=").json() else {
        panic!()
    };
    assert_eq!(all.len(), 2);
    let Json::Arr(one) = t.get(&sid, "/pa/torrents/magnet?all=1&search=WEBUI").json() else { panic!() };
    assert_eq!((one.len(), s(one[0].get("hash"))), (1, hash.as_str()));
    assert_eq!(t.get(&sid, &format!("/pa/torrents/magnet?ids={zero}")).status, 404);
    assert_eq!(t.get(&sid, "/pa/torrents/magnet?all=1&search=zzz").status, 404);

    // no login, no answer: the native ones are /pa/'s 403, the shim's its own
    for path in [
        format!("/pa/torrents/export?id={hash}"),
        format!("/pa/torrents/magnet?ids={hash}"),
        format!("/api/v2/torrents/export?hash={hash}"),
    ] {
        let r = t.req("GET", &path, &[], Body::None);
        assert_eq!(r.status, 403, "{path}");
        assert!(r.header("content-disposition").is_none(), "{path}");
    }
    for (path, body) in [
        ("/api/v2/torrents/toggleSequentialDownload", format!("hashes={hash}")),
        ("/api/v2/torrents/toggleFirstLastPiecePrio", format!("hashes={hash}")),
    ] {
        assert_eq!(t.req("POST", path, &[], Body::Form(&body)).status, 403, "{path}");
    }
    let origin = format!("http://{}", t.host());
    for path in ["/pa/torrents/sequential", "/pa/torrents/first-last"] {
        let r = t.req(
            "POST",
            path,
            &[("Origin", &origin), ("X-Requested-With", "Rookparcel")],
            Body::Json(&format!(r#"{{"ids":["{hash}"],"on":true}}"#)),
        );
        assert_eq!(r.status, 403, "{path}");
        // with a login but without the CSRF header
        let r = t.req(
            "POST",
            path,
            &[("Cookie", &sid)],
            Body::Json(&format!(r#"{{"ids":["{hash}"],"on":true}}"#)),
        );
        assert_eq!(r.status, 403, "{path}");
    }
    // a cross-site page cannot read the export or the magnet links (private trackers'
    // passkeys) either: its Origin is refused before the login
    for path in [format!("/pa/torrents/export?id={hash}"), format!("/pa/torrents/magnet?ids={hash}")] {
        let r = t.req("GET", &path, &[("Cookie", &sid), ("Origin", "http://evil.example")], Body::None);
        assert_eq!(r.status, 403, "{path}");
        assert!(!r.text().contains("magnet:"), "{path}: {}", r.text());
    }
    let x = t.wait_for(&sid, &hash, "untouched", |_| true);
    assert!(!flag_of(&x, "seq_dl") && !flag_of(&x, "f_l_piece_prio"));
}

// ---------------------------------------------------------------------------------------------
// "Do not download files named" (D74): UI Settings > When Adding Torrents

/// A torrent's file priorities as the shim gives them (qBittorrent's 0, 1, 6, 7), once its file
/// list is known and `f` holds for it.
fn prios_until(t: &Harness, sid: &str, hash: &str, what: &str, f: impl Fn(&[i64]) -> bool) -> Vec<i64> {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let r = t.get(sid, &format!("/api/v2/torrents/files?hash={hash}"));
        let prios: Vec<i64> = match (r.status, json::parse(&r.text())) {
            (200, Ok(Json::Arr(v))) => {
                v.iter().map(|x| x.get("priority").and_then(Json::as_i64).unwrap_or(-1)).collect()
            }
            _ => Vec::new(),
        };
        if !prios.is_empty() && f(&prios) {
            return prios;
        }
        assert!(Instant::now() < deadline, "timed out waiting for {what}: {prios:?}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The two exclusion fields' values (the box, the list).
fn exclude_prefs(t: &Harness, sid: &str) -> (Json, String) {
    let m = t.get(sid, "/pa/prefs").json();
    let value = |id: &str| m.get("fields").unwrap().get(id).unwrap().get("value").cloned().unwrap();
    (value("files.exclude"), s(Some(&value("files.exclude_names"))).to_owned())
}

/// The option on the page and in the shim (one pattern per line there); with it on, an add
/// that names no priorities (the shim, the page with its dialog off) leaves the matching file
/// out, an add that names its own is untouched, a torrent whose every file matches is left
/// alone, and the page's dialog is told which files start unchecked.
#[test]
fn excluded_file_names_on_adds_without_the_dialog() {
    let t = Harness::start("exclude-names");
    let sid = t.login();
    let m = t.get(&sid, "/pa/prefs").json();
    let Some(Json::Arr(pages)) = m.get("pages") else { panic!("{}", m.to_json()) };
    let ui = pages.iter().find(|p| s(p.get("id")) == "ui").expect("UI Settings").to_json();
    let at = |part: &str| ui.find(part).unwrap_or_else(|| panic!("{part}: {ui}"));
    assert!(at(r#""f":"ui.show_add_dialog""#) < at(r#""f":"files.exclude""#));
    assert!(at(r#""f":"files.exclude""#) < at(r#""f":"files.exclude_names","enabled_by":"files.exclude""#));
    let field = |id: &str| m.get("fields").unwrap().get(id).unwrap().clone();
    assert_eq!(s(field("files.exclude").get("label")), "Do not download files named:");
    assert_eq!(
        (s(field("files.exclude").get("type")), s(field("files.exclude_names").get("type"))),
        ("bool", "text")
    );
    assert_eq!(field("files.exclude_names").get("help"), field("files.exclude").get("help"));
    assert!(s(field("files.exclude_names").get("help")).contains("Thumbs.db"));
    assert_eq!(exclude_prefs(&t, &sid), (Json::Bool(false), String::new()), "off by default");
    let p = t.get(&sid, "/api/v2/app/preferences").json();
    assert_eq!(
        (p.get("excluded_file_names_enabled"), s(p.get("excluded_file_names"))),
        (Some(&Json::Bool(false)), "")
    );

    // the page's list, kept tidy; the shim gives it one pattern per line
    let r = t.pa(&sid, "/pa/prefs", r#"{"files.exclude":true,"files.exclude_names":" B.BIN |*.nfo\n"}"#);
    assert_eq!(r.status, 204, "{}", r.text());
    assert_eq!(exclude_prefs(&t, &sid), (Json::Bool(true), "B.BIN; *.nfo".to_owned()));
    let p = t.get(&sid, "/api/v2/app/preferences").json();
    assert_eq!(
        (p.get("excluded_file_names_enabled"), s(p.get("excluded_file_names"))),
        (Some(&Json::Bool(true)), "B.BIN\n*.nfo")
    );
    // the shim's: lines in, the page's form stored
    let set = format!(
        "json={}",
        enc(r#"{"excluded_file_names":"b.bin\nThumbs.db\n","excluded_file_names_enabled":false}"#)
    );
    assert_eq!(t.post(&sid, "/api/v2/app/setPreferences", &set).status, 200);
    assert_eq!(exclude_prefs(&t, &sid), (Json::Bool(false), "b.bin; Thumbs.db".to_owned()));
    let set = format!("json={}", enc(r#"{"excluded_file_names_enabled":true}"#));
    assert_eq!(t.post(&sid, "/api/v2/app/setPreferences", &set).status, 200);
    assert_eq!(exclude_prefs(&t, &sid), (Json::Bool(true), "b.bin; Thumbs.db".to_owned()));
    let file = std::fs::read_to_string(t.dir.join("state").join(STATE_FILE)).unwrap();
    assert!(
        file.contains(r#""files.exclude":"1""#)
            && file.contains(r#""files.exclude_names":"b.bin; Thumbs.db""#),
        "{file}"
    );

    // the page's dialog: b.bin starts unchecked, a.bin does not
    let (bytes, _) = torrent_named("exclude-info", None);
    let info = t.pa_upload(&sid, "/pa/torrent-info", "{}", &bytes).json();
    let Some(Json::Arr(files)) = info.get("files") else { panic!("{}", info.to_json()) };
    assert_eq!((s(files[1].get("path")), files[1].get("excluded")), ("b.bin", Some(&Json::Bool(true))));
    assert_eq!((s(files[0].get("path")), files[0].get("excluded")), ("a.bin", None));

    // the shim's add (Sonarr, Radarr): b.bin is not downloaded
    let (bytes, hash) = torrent_named("exclude-shim", None);
    let (body, boundary) = multipart(&[("paused", "true")], &bytes);
    let r = t.req("POST", "/api/v2/torrents/add", &[("Cookie", &sid)], Body::Multipart(&body, boundary));
    assert_eq!(r.status, 200, "{}", r.text());
    assert_eq!(prios_until(&t, &sid, &hash, "the shim's add", |_| true), [1, 0]);
    // the page with its dialog off (no priorities named)
    let (bytes, hash) = torrent_named("exclude-native", None);
    assert_eq!(t.pa_upload(&sid, "/pa/add", r#"{"start":false}"#, &bytes).status, 204);
    assert_eq!(prios_until(&t, &sid, &hash, "the native add", |_| true), [1, 0]);
    // the dialog's own choice stands, b.bin ticked back included
    let (bytes, hash) = torrent_named("exclude-dialog", None);
    let r = t.pa_upload(&sid, "/pa/add", r#"{"start":false,"priorities":{"0":4,"1":4}}"#, &bytes);
    assert_eq!(r.status, 204);
    assert_eq!(prios_until(&t, &sid, &hash, "the dialog's add", |_| true), [1, 1]);

    // every file matches: the torrent is left alone, and the dialog marks nothing
    let r = t.pa(&sid, "/pa/prefs", r#"{"files.exclude_names":"*.BIN"}"#);
    assert_eq!(r.status, 204, "{}", r.text());
    let (bytes, hash) = torrent_named("exclude-all", None);
    assert!(!t.pa_upload(&sid, "/pa/torrent-info", "{}", &bytes).text().contains("excluded"));
    let (body, boundary) = multipart(&[("paused", "true")], &bytes);
    let r = t.req("POST", "/api/v2/torrents/add", &[("Cookie", &sid)], Body::Multipart(&body, boundary));
    assert_eq!(r.status, 200, "{}", r.text());
    assert_eq!(prios_until(&t, &sid, &hash, "the all-matching add", |_| true), [1, 1]);

    // off: nothing is left out
    assert_eq!(
        t.pa(&sid, "/pa/prefs", r#"{"files.exclude":false,"files.exclude_names":"b.bin"}"#).status,
        204
    );
    let (bytes, hash) = torrent_named("exclude-off", None);
    assert_eq!(t.pa_upload(&sid, "/pa/add", r#"{"start":false}"#, &bytes).status, 204);
    assert_eq!(prios_until(&t, &sid, &hash, "the add with the option off", |_| true), [1, 1]);
}

/// A magnet added without the dialog (the shim, a URL) gets its files left out once the
/// simulated engine has fetched its metadata.
#[test]
fn a_magnet_added_without_the_dialog_is_excluded_with_its_metadata() {
    let t = Harness::start_mock("exclude-magnet", 0, 0.0, 20);
    let sid = t.login();
    let r = t.pa(&sid, "/pa/prefs", r#"{"files.exclude":true,"files.exclude_names":"Part 01.*"}"#);
    assert_eq!(r.status, 204, "{}", r.text());
    // through the shim, and the page's URL add with the dialog off; the mock makes a torrent of
    // one file (its name: never left out) or of several (`<name>/Part 01.<ext>` ...) from its
    // hash, so a few of each
    let hashes =
        |first: char| (1..=4).map(move |i| format!("{first}{i}23456789abcdef0123456789abcdef01234567"));
    for hash in hashes('a') {
        let set = format!("urls={}", enc(&format!("magnet:?xt=urn:btih:{hash}&dn=shim")));
        assert_eq!(t.post(&sid, "/api/v2/torrents/add", &set).status, 200);
    }
    for hash in hashes('b') {
        let body = format!(r#"{{"url":"magnet:?xt=urn:btih:{hash}&dn=native"}}"#);
        assert_eq!(t.pa(&sid, "/pa/add", &body).status, 204);
    }
    for first in ['a', 'b'] {
        let mut several = 0;
        for hash in hashes(first) {
            let n = prios_until(&t, &sid, &hash, "the magnet's files", |_| true).len();
            if n == 1 {
                std::thread::sleep(Duration::from_millis(300));
                assert_eq!(prios_until(&t, &sid, &hash, "the files", |_| true), [1], "{hash}");
                continue;
            }
            several += 1;
            let p = prios_until(&t, &sid, &hash, "the magnet's first part left out", |p| p[0] == 0);
            assert!(p[1..].iter().all(|&x| x == 1), "{hash}: {p:?}");
        }
        assert!(several > 0, "no magnet of several files among {first}: pick other hashes");
    }
    // a magnet whose metadata comes while the option is off keeps every file
    assert_eq!(t.pa(&sid, "/pa/prefs", r#"{"files.exclude":false}"#).status, 204);
    let off = "5523456789abcdef0123456789abcdef01234567";
    let set = format!("urls={}", enc(&format!("magnet:?xt=urn:btih:{off}&dn=off")));
    assert_eq!(t.post(&sid, "/api/v2/torrents/add", &set).status, 200);
    t.wait_for(&sid, off, "the metadata", |x| x.get("size").and_then(Json::as_i64).unwrap_or(0) > 0);
    std::thread::sleep(Duration::from_millis(500));
    let p = prios_until(&t, &sid, off, "the files", |_| true);
    assert!(p.iter().all(|&x| x == 1), "{p:?}");
}

// ---------------------------------------------------------------------------------------------
// The fake download check (D93)

/// A torrent of these files (name, size), filled with the two-file torrent's bytes.
fn torrent_of_files(name: &str, files: &[(&str, usize)]) -> (Vec<u8>, String) {
    let piece = 16 * 1024;
    let total: usize = files.iter().map(|f| f.1).sum();
    let data: Vec<u8> = (0..total).map(|i| (i * 7 % 251) as u8).collect();
    let pieces: Vec<u8> = data.chunks(piece).flat_map(|c| Sha1::digest(c).0).collect();
    let mut info = Entry::new_dict();
    let mut list = Entry::new_list();
    for (path, len) in files {
        let mut f = Entry::new_dict();
        *f.key("length") = Entry::Int(*len as i64);
        *f.key("path") = Entry::List(vec![Entry::Bytes(path.as_bytes().to_vec())]);
        list.list_mut().push(f);
    }
    *info.key("files") = list;
    *info.key("name") = Entry::Bytes(name.as_bytes().to_vec());
    *info.key("piece length") = Entry::Int(piece as i64);
    *info.key("pieces") = Entry::Bytes(pieces);
    let hash = Sha1::digest(&info.bencode()).to_hex();
    let mut t = Entry::new_dict();
    *t.key("info") = info;
    (t.bencode(), hash)
}

/// A film that is a program: held by the fake download check.
fn fake_film(name: &str) -> (Vec<u8>, String) {
    torrent_of_files(name, &[("Film.2024.1080p.WEB-DL.mp4.exe", 40_000), ("Sample.mkv", 10_000)])
}

/// Why Suspicious?'s choices for a torrent, as `GET /pa/suspicious` gives them.
fn suspicious_choices(t: &Harness, sid: &str, hash: &str) -> Vec<String> {
    let r = t.get(sid, &format!("/pa/suspicious?hash={hash}"));
    assert_eq!(r.status, 200, "{}", r.text());
    let Some(Json::Arr(choices)) = r.json().get("choices").cloned() else { panic!("{}", r.text()) };
    choices
        .iter()
        .map(|c| match c {
            Json::Arr(v) => s(v.first()).to_owned(),
            _ => String::new(),
        })
        .collect()
}

/// An add without the dialog (the shim's, as Sonarr's) holds a fake torrent stopped: Start
/// elsewhere does not get past the hold, Why Suspicious? lets it go and then clears its mark;
/// the marks are kept in the state file. The page's dialog is told what it found, and an add
/// from the dialog is only marked.
#[test]
fn the_fake_download_check_holds_adds_without_the_dialog() {
    let t = Harness::start("fake-check");
    let sid = t.login();
    let stopped = |x: &Json| matches!(s(x.get("state")), "pausedDL" | "stoppedDL");

    // the shim's add, started: held
    let (bytes, hash) = fake_film("Film 2024 1080p WEB-DL");
    let (body, boundary) = multipart(&[("paused", "false")], &bytes);
    let r = t.req("POST", "/api/v2/torrents/add", &[("Cookie", &sid)], Body::Multipart(&body, boundary));
    assert_eq!(r.status, 200, "{}", r.text());
    t.wait_for(&sid, &hash, "the held torrent", stopped);
    let deadline = Instant::now() + Duration::from_secs(20);
    while t.get(&sid, &format!("/pa/suspicious?hash={hash}")).status != 200 {
        assert!(Instant::now() < deadline, "no mark");
        std::thread::sleep(Duration::from_millis(50));
    }
    let r = t.get(&sid, &format!("/pa/suspicious?hash={hash}")).json();
    assert_eq!(r.get("held"), Some(&Json::Bool(true)), "{}", r.to_json());
    assert!(s(r.get("heading")).contains("Film 2024 1080p WEB-DL"), "{}", r.to_json());
    let Some(Json::Arr(reasons)) = r.get("reasons") else { panic!("{}", r.to_json()) };
    assert!(!reasons.is_empty());
    assert_eq!(suspicious_choices(&t, &sid, &hash).last().map(String::as_str), Some("close"));
    assert!(suspicious_choices(&t, &sid, &hash).contains(&"anyway".to_owned()));
    let file = std::fs::read_to_string(t.dir.join("state").join(STATE_FILE)).unwrap();
    assert!(file.contains(".fake\":\"hold:"), "{file}");

    // Start through the shim: stopped again
    assert_eq!(t.post(&sid, "/api/v2/torrents/start", &format!("hashes={hash}")).status, 200);
    std::thread::sleep(Duration::from_millis(600));
    t.wait_for(&sid, &hash, "held after Start", stopped);

    // Download Anyway: it starts, marked
    assert_eq!(
        t.pa(&sid, "/pa/suspicious", &format!(r#"{{"hash":"{hash}","choice":"anyway"}}"#)).status,
        204
    );
    t.wait_for(&sid, &hash, "let go", |x| !stopped(x));
    assert_eq!(suspicious_choices(&t, &sid, &hash), ["clear", "remove", "close"]);
    // a choice it no longer offers
    assert_eq!(
        t.pa(&sid, "/pa/suspicious", &format!(r#"{{"hash":"{hash}","choice":"anyway"}}"#)).status,
        409
    );
    // Clear the Warning: no mark left
    assert_eq!(t.pa(&sid, "/pa/suspicious", &format!(r#"{{"hash":"{hash}","choice":"clear"}}"#)).status, 204);
    assert_eq!(t.get(&sid, &format!("/pa/suspicious?hash={hash}")).status, 404);
    let file = std::fs::read_to_string(t.dir.join("state").join(STATE_FILE)).unwrap();
    assert!(!file.contains(".fake\""), "{file}");

    // the page's dialog: the warning, the program flagged and started unchecked
    let (bytes, hash) = fake_film("Another Film 2024");
    let info = t.pa_upload(&sid, "/pa/torrent-info", "{}", &bytes).json();
    let fake = info.get("fake").expect("the warning");
    assert!(!s(fake.get("intro")).is_empty(), "{}", info.to_json());
    let Some(Json::Arr(files)) = info.get("files") else { panic!("{}", info.to_json()) };
    assert_eq!(files[0].get("flagged"), Some(&Json::Bool(true)), "{}", info.to_json());
    // OK with the program ticked (Download Anyway): added as chosen, only marked
    let r =
        t.pa_upload(&sid, "/pa/add", r#"{"dialog":true,"start":true,"priorities":{"0":4,"1":4}}"#, &bytes);
    assert_eq!(r.status, 204, "{}", r.text());
    t.wait_for(&sid, &hash, "the dialog's add", |x| !stopped(x));
    let deadline = Instant::now() + Duration::from_secs(20);
    while t.get(&sid, &format!("/pa/suspicious?hash={hash}")).status != 200 {
        assert!(Instant::now() < deadline, "no mark");
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(suspicious_choices(&t, &sid, &hash), ["clear", "remove", "close"]);

    // off: nothing is held
    assert_eq!(t.pa(&sid, "/pa/prefs", r#"{"files.fake_check":false}"#).status, 204);
    let (bytes, hash) = fake_film("Third Film 2024");
    assert!(t.pa_upload(&sid, "/pa/torrent-info", "{}", &bytes).json().get("fake") == Some(&Json::Null));
    let (body, boundary) = multipart(&[("paused", "false")], &bytes);
    let r = t.req("POST", "/api/v2/torrents/add", &[("Cookie", &sid)], Body::Multipart(&body, boundary));
    assert_eq!(r.status, 200, "{}", r.text());
    t.wait_for(&sid, &hash, "started", |x| !stopped(x));
    assert_eq!(t.get(&sid, &format!("/pa/suspicious?hash={hash}")).status, 404);
}

// ---------------------------------------------------------------------------------------------
// The IP filter's block list from an https address (D75): BitTorrent > IP Filter

/// An address nothing answers at: loopback, so no test leaves this machine.
const BLOCK_LIST_URL: &str = "https://127.0.0.1:9/level1.dat";

/// The IP filter's fields' values: on, from an address, the address.
fn ipfilter_prefs(t: &Harness, sid: &str) -> (Json, Json, String) {
    let m = t.get(sid, "/pa/prefs").json();
    let value = |id: &str| m.get("fields").unwrap().get(id).unwrap().get("value").cloned().unwrap();
    (value("ipfilter.enable"), value("ipfilter.from_url"), s(Some(&value("ipfilter.url"))).to_owned())
}

/// The fields sit in the IP Filter group with Update Now and the status line, the file greyed
/// while the list comes from an address; the address and its box change only with the current
/// password, must be https while the filter takes them, and a list not fetched yet is no
/// error. Update Now and the status line need a login; the shim shows the filter, changes none
/// of it and has no key for the address.
#[test]
fn the_ip_filter_address_changes_only_with_the_current_password() {
    let t = Harness::start("ipfilter-url");
    let sid = t.login();
    let m = t.get(&sid, "/pa/prefs").json();
    let Some(Json::Arr(pages)) = m.get("pages") else { panic!("{}", m.to_json()) };
    let bt = pages.iter().find(|p| s(p.get("id")) == "bittorrent").expect("BitTorrent").to_json();
    let at = |part: &str| bt.find(part).unwrap_or_else(|| panic!("{part}: {bt}"));
    let order = [
        r#""f":"ipfilter.enable""#,
        r#""f":"ipfilter.path","enabled_by":"ipfilter.enable","disabled_by":"ipfilter.from_url""#,
        r#""f":"ipfilter.from_url","enabled_by":"ipfilter.enable""#,
        r#""f":"ipfilter.url","enabled_by":"ipfilter.enable ipfilter.from_url""#,
        r#""action":"update_ipfilter""#,
        r#""status":"ipfilter""#,
    ];
    for w in order.windows(2) {
        assert!(at(w[0]) < at(w[1]), "{w:?}: {bt}");
    }
    let field =
        |id: &str| m.get("fields").unwrap().get(id).unwrap_or_else(|| panic!("no field {id}")).clone();
    assert_eq!(
        (s(field("ipfilter.from_url").get("type")), s(field("ipfilter.url").get("type"))),
        ("bool", "text")
    );
    assert_eq!(field("ipfilter.url").get("help"), field("ipfilter.from_url").get("help"));
    assert!(!s(field("ipfilter.url").get("help")).is_empty());
    assert_eq!(s(m.get("ipfilter_status")), "");
    let off = (Json::Bool(false), Json::Bool(false), String::new());
    assert_eq!(ipfilter_prefs(&t, &sid), off, "off by default");

    // neither the box nor the address without the current password
    for body in
        [r#"{"ipfilter.from_url":true}"#.to_owned(), format!(r#"{{"ipfilter.url":"{BLOCK_LIST_URL}"}}"#)]
    {
        let r = t.pa(&sid, "/pa/prefs", &body);
        assert_eq!(r.status, 400, "{body}");
        assert!(r.text().contains("webui.current_password"), "{body}: {}", r.text());
    }
    // https only while the filter takes the list
    for url in ["http://127.0.0.1:9/level1.dat", "", "file:///etc/hosts"] {
        let body = format!(
            r#"{{"ipfilter.enable":true,"ipfilter.from_url":true,"ipfilter.url":"{url}","webui.current_password":"{PASS}"}}"#
        );
        let r = t.pa(&sid, "/pa/prefs", &body);
        assert_eq!(r.status, 400, "{url}");
        assert_eq!(
            s(r.json().get("error")),
            "ipfilter.url: The list's address must start with https://",
            "{url}"
        );
    }
    assert_eq!(ipfilter_prefs(&t, &sid), off, "nothing of a refused body is kept");

    // saved with the filter off: nothing is fetched, the line says nothing was yet
    let body = format!(
        r#"{{"ipfilter.from_url":true,"ipfilter.url":" {BLOCK_LIST_URL} ","webui.current_password":"{PASS}"}}"#
    );
    let r = t.pa(&sid, "/pa/prefs", &body);
    assert_eq!(r.status, 204, "{}", r.text());
    let saved = (Json::Bool(false), Json::Bool(true), BLOCK_LIST_URL.to_owned());
    assert_eq!(ipfilter_prefs(&t, &sid), saved);
    let status = || s(t.get(&sid, "/pa/prefs/ipfilter").json().get("status")).to_owned();
    assert_eq!(status(), "The list has not been downloaded yet.");
    assert_eq!(s(t.get(&sid, "/pa/prefs").json().get("ipfilter_status")), status());
    let file = std::fs::read_to_string(t.dir.join("state").join(STATE_FILE)).unwrap();
    assert!(file.contains(r#""ipfilter.from_url":"1""#), "{file}");
    assert!(file.contains(&format!(r#""ipfilter.url":"{BLOCK_LIST_URL}""#)), "{file}");

    // the shim: the filter shown, none of it changed (no key for the address in qBittorrent)
    let p = t.get(&sid, "/api/v2/app/preferences").json();
    assert_eq!((p.get("ip_filter_enabled"), s(p.get("ip_filter_path"))), (Some(&Json::Bool(false)), ""));
    let set = format!(
        "json={}",
        enc(&format!(
            r#"{{"ip_filter_enabled":true,"ip_filter_path":"/etc/passwd","ipfilter.url":"https://evil.example/x","web_ui_current_password":"{PASS}"}}"#
        ))
    );
    assert_eq!(t.post(&sid, "/api/v2/app/setPreferences", &set).status, 200);
    assert_eq!(ipfilter_prefs(&t, &sid), saved);
    let p = t.get(&sid, "/api/v2/app/preferences").json();
    assert_eq!((p.get("ip_filter_enabled"), s(p.get("ip_filter_path"))), (Some(&Json::Bool(false)), ""));

    // Update Now and the status line: a login and the CSRF header; the request names nothing
    assert_eq!(t.req("GET", "/pa/prefs/ipfilter", &[], Body::None).status, 403, "not without a login");
    let origin = format!("http://{}", t.host());
    let r = t.req(
        "POST",
        "/pa/prefs/ipfilter/update",
        &[("Origin", &origin), ("X-Requested-With", "Rookparcel")],
        Body::Json("{}"),
    );
    assert_eq!(r.status, 403, "not without a login: {}", r.text());
    let r = t.req("POST", "/pa/prefs/ipfilter/update", &[("Cookie", &sid)], Body::Json("{}"));
    assert_eq!(r.status, 403, "not without the CSRF header: {}", r.text());
    let r = t.pa(
        &sid,
        "/pa/prefs/ipfilter/update",
        r#"{"url":"https://evil.example/x","ipfilter.url":"https://evil.example/x"}"#,
    );
    assert_eq!(r.status, 200, "{}", r.text());
    assert_eq!(s(r.json().get("status")), "The list has not been downloaded yet.", "the filter is off");
    assert_eq!(ipfilter_prefs(&t, &sid), saved);

    // the filter on: a list not fetched yet is no error; the address is tried (nothing
    // answers there), the line and the Logger say so, and nothing is kept
    let r = t.pa(&sid, "/pa/prefs", r#"{"ipfilter.enable":true}"#);
    assert_eq!(r.status, 204, "{}", r.text());
    wait_until("the failed fetch in the status line", || status().starts_with("The last download failed"));
    assert!(!t.dir.join("state").join("ipfilter-url.dat").exists(), "nothing was fetched, nothing is kept");
    assert_eq!(t.pa(&sid, "/pa/prefs/ipfilter/update", "{}").status, 200);
    // the file path greys meanwhile, but a file that does not load still refuses it once
    // the list comes from the file again
    let missing = t.dir.join("missing.dat").to_string_lossy().replace('\\', "\\\\");
    let body = format!(
        r#"{{"ipfilter.from_url":false,"ipfilter.path":"{missing}","webui.current_password":"{PASS}"}}"#
    );
    let r = t.pa(&sid, "/pa/prefs", &body);
    assert_eq!(r.status, 400, "{}", r.text());
    assert!(s(r.json().get("error")).starts_with("ipfilter.path: "), "{}", r.text());

    // a wrong password ends the session, as for the other security settings
    let r = t.pa(&sid, "/pa/prefs", r#"{"ipfilter.from_url":false,"webui.current_password":"guess"}"#);
    assert_eq!(r.status, 400);
    assert_eq!(t.get(&sid, "/api/v2/app/version").status, 403);
    let sid = t.login();
    assert_eq!(ipfilter_prefs(&t, &sid), (Json::Bool(true), Json::Bool(true), BLOCK_LIST_URL.to_owned()));
}

/// At start the copy kept of the list from an address is in force before any fetch (a copy of
/// today is not fetched again), and the status line names it; another address whose fetch fails
/// does not delete it (F2), and going back uses it again.
#[test]
fn the_kept_block_list_is_in_force_at_start() {
    let dir = temp_dir("ipfilter-kept");
    let state = dir.join("state");
    std::fs::create_dir_all(&state).unwrap();
    std::fs::write(state.join("ipfilter-url.dat"), "1.2.3.0 - 1.2.3.255 , 000 , Bad Corp\n10.0.0.0/8\n")
        .unwrap();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let info = format!("url={BLOCK_LIST_URL}\nfetched={now}\nrules=2\n");
    std::fs::write(state.join("ipfilter-url.txt"), info).unwrap();
    let options = format!(
        r#"{{"options":{{"ipfilter.enable":"1","ipfilter.from_url":"1","ipfilter.url":"{BLOCK_LIST_URL}"}}}}"#
    );
    std::fs::write(state.join(STATE_FILE), options).unwrap();
    let t = Harness::start_in(dir, Some(PASS));
    let sid = t.login();
    let status = s(t.get(&sid, "/pa/prefs/ipfilter").json().get("status")).to_owned();
    assert!(status.starts_with("Rules: 2. Downloaded "), "{status}");
    let (bytes, hash) = torrent_named("ipfilter-kept", None);
    assert_eq!(t.pa_upload(&sid, "/pa/add", r#"{"start":false}"#, &bytes).status, 204);
    t.wait_for(&sid, &hash, "the added torrent", |_| true);
    let lines = logger_lines(&t, &sid, &hash);
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("IP filter: ") && l.ends_with("ipfilter-url.dat (rules loaded: 2)")),
        "{lines:?}"
    );
    // the block list's port and a path, not a listen port that starts with 9 (127.0.0.1:9862)
    assert!(!lines.iter().any(|l| l.contains("127.0.0.1:9/")), "nothing fetched: {lines:?}");
    // another address (nothing answers there): the copy of the old one stays, naming its own
    // address, until a list of the new one is saved; it is not the new address's list
    let body =
        format!(r#"{{"ipfilter.url":"https://127.0.0.1:9/other.p2p","webui.current_password":"{PASS}"}}"#);
    assert_eq!(t.pa(&sid, "/pa/prefs", &body).status, 204);
    wait_until("the failed fetch of the new address", || {
        s(t.get(&sid, "/pa/prefs/ipfilter").json().get("status")).starts_with("The last download failed")
    });
    assert!(t.dir.join("state").join("ipfilter-url.dat").exists());
    let info = std::fs::read_to_string(t.dir.join("state").join("ipfilter-url.txt")).unwrap();
    assert!(info.contains(&format!("url={BLOCK_LIST_URL}")), "{info}");
    let status = s(t.get(&sid, "/pa/prefs/ipfilter").json().get("status")).to_owned();
    assert!(!status.contains("2 rules"), "{status}");
    // back to the old address: its copy is in force again, not fetched (it is fresh)
    let body = format!(r#"{{"ipfilter.url":"{BLOCK_LIST_URL}","webui.current_password":"{PASS}"}}"#);
    assert_eq!(t.pa(&sid, "/pa/prefs", &body).status, 204);
    let status = s(t.get(&sid, "/pa/prefs/ipfilter").json().get("status")).to_owned();
    assert!(status.starts_with("Rules: 2. Downloaded "), "{status}");
}

/// N2: the block list's address may carry a subscription's credentials, so the page gets it
/// without them; the field left as it is (or sent back as shown) keeps the stored address and
/// asks no password, a new address (with the password) replaces it, an empty one clears it.
/// The trackers' address (D66) is sent the same way.
#[test]
fn the_list_addresses_are_sent_without_their_credentials() {
    let t = Harness::start("ipfilter-redacted");
    let sid = t.login();
    let secret = "https://me:s3cr3t@127.0.0.1:9/level1.dat?pin=4711";
    let shown = "https://127.0.0.1:9/level1.dat";
    let body = format!(
        r#"{{"ipfilter.from_url":true,"ipfilter.url":"{secret}","trackers.url":"{secret}","webui.current_password":"{PASS}"}}"#
    );
    assert_eq!(t.pa(&sid, "/pa/prefs", &body).status, 204);
    let stored = || {
        let file = std::fs::read_to_string(t.dir.join("state").join(STATE_FILE)).unwrap();
        (
            file.contains(&format!(r#""ipfilter.url":"{secret}""#)),
            file.contains(&format!(r#""trackers.url":"{secret}""#)),
        )
    };
    assert_eq!(stored(), (true, true));
    // the copies kept beside the state file (a version change's `.bak`, a damaged file's) keep
    // the addresses as shown
    let file = std::fs::read(t.dir.join("state").join(STATE_FILE)).unwrap();
    let copy = String::from_utf8(rookparcel_frontend::guard::without_secrets(&file)).unwrap();
    assert!(!copy.contains("s3cr3t") && !copy.contains("4711"), "{copy}");
    for key in ["ipfilter.url", "trackers.url"] {
        assert!(copy.contains(&format!(r#""{key}":"{shown}""#)), "{key}: {copy}");
    }
    let m = t.get(&sid, "/pa/prefs").json();
    let value = |id: &str| s(m.get("fields").unwrap().get(id).unwrap().get("value")).to_owned();
    assert_eq!((value("ipfilter.url"), value("trackers.url")), (shown.to_owned(), shown.to_owned()));
    let all = m.to_json();
    assert!(!all.contains("s3cr3t") && !all.contains("4711") && !all.contains("me:s3"), "{all}");
    assert!(!t.get(&sid, "/api/v2/app/preferences").text().contains("s3cr3t"));

    // left as it is: another field saved, the address kept
    assert_eq!(t.pa(&sid, "/pa/prefs", r#"{"files.exclude":true}"#).status, 204);
    assert_eq!(stored(), (true, true));
    // sent back as shown (a client sending every field): no change, so no password either
    let body = format!(r#"{{"ipfilter.url":"{shown}","trackers.url":"{shown}","files.exclude":false}}"#);
    let r = t.pa(&sid, "/pa/prefs", &body);
    assert_eq!(r.status, 204, "{}", r.text());
    assert_eq!(stored(), (true, true));
    // a new address: the password, then it replaces the stored one
    let other = "https://you:pw2@127.0.0.1:9/other.p2p";
    let r = t.pa(&sid, "/pa/prefs", &format!(r#"{{"ipfilter.url":"{other}"}}"#));
    assert_eq!(r.status, 400);
    assert!(r.text().contains("webui.current_password"), "{}", r.text());
    let body = format!(r#"{{"ipfilter.url":"{other}","webui.current_password":"{PASS}"}}"#);
    assert_eq!(t.pa(&sid, "/pa/prefs", &body).status, 204);
    let file = std::fs::read_to_string(t.dir.join("state").join(STATE_FILE)).unwrap();
    assert!(file.contains(&format!(r#""ipfilter.url":"{other}""#)), "{file}");
    let m = t.get(&sid, "/pa/prefs").json();
    assert_eq!(
        s(m.get("fields").unwrap().get("ipfilter.url").unwrap().get("value")),
        "https://127.0.0.1:9/other.p2p"
    );
    // cleared: cleared
    let body = format!(r#"{{"ipfilter.url":"","webui.current_password":"{PASS}"}}"#);
    assert_eq!(t.pa(&sid, "/pa/prefs", &body).status, 204);
    let file = std::fs::read_to_string(t.dir.join("state").join(STATE_FILE)).unwrap();
    assert!(!file.contains("other.p2p"), "{file}");
    assert!(stored().1, "the trackers' address is its own");
}

// ---- tags (D76) --------------------------------------------------------------------------------

fn strings(j: &Json) -> Vec<String> {
    match j {
        Json::Arr(v) => v.iter().map(|x| s(Some(x)).to_owned()).collect(),
        _ => panic!("not a list: {}", j.to_json()),
    }
}

/// `torrents/tags`: the known tags, in order.
fn known_tags(t: &Harness, sid: &str) -> Vec<String> {
    let r = t.get(sid, "/api/v2/torrents/tags");
    assert_eq!(r.status, 200);
    strings(&r.json())
}

/// A torrent's `tags` field in `torrents/info` (`"a, b"`).
fn tags_field(t: &Harness, sid: &str, hash: &str) -> String {
    s(t.wait_for(sid, hash, "the torrent", |_| true).get("tags")).to_owned()
}

/// The hashes `torrents/info?tag=` lists (`tag` already encoded), sorted.
fn tagged(t: &Harness, sid: &str, tag: &str) -> Vec<String> {
    let list = t.get(sid, &format!("/api/v2/torrents/info?tag={tag}")).json();
    let mut v: Vec<String> = match &list {
        Json::Arr(v) => v.iter().map(|x| s(x.get("hash")).to_owned()).collect(),
        _ => panic!("{}", list.to_json()),
    };
    v.sort();
    v
}

/// Polls `sync/maindata` from `rid` until a diff satisfies `f`; that diff.
fn maindata_until(t: &Harness, sid: &str, rid: &mut i64, what: &str, f: impl Fn(&Json) -> bool) -> Json {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let m = t.maindata(sid, *rid);
        *rid = m.get("rid").and_then(Json::as_i64).unwrap();
        if f(&m) {
            return m;
        }
        assert!(Instant::now() < deadline, "no diff with {what}: {}", m.to_json());
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// N5 (the 1.2.62 review's gaps): the tags and the IP filter's list need a login, their
/// commands are POST only, and a cross-site page reads no status line.
#[test]
fn tags_and_the_ip_filter_list_need_a_login_and_their_method() {
    let t = Harness::start("n5-gaps");
    let sid = t.login();
    let a = add_stopped(&t, &sid, "n5-alpha", false);
    // no login: refused, and nothing changes
    for e in ["createTags", "addTags", "setTags", "removeTags", "deleteTags"] {
        let r =
            t.req("POST", &format!("/api/v2/torrents/{e}"), &[], Body::Form(&format!("hashes={a}&tags=x")));
        assert_eq!(r.status, 403, "{e}");
    }
    assert_eq!(t.req("GET", "/api/v2/torrents/tags", &[], Body::None).status, 403);
    assert_eq!(t.req("GET", "/pa/tags", &[], Body::None).status, 403);
    assert!(known_tags(&t, &sid).is_empty());
    assert_eq!(tags_field(&t, &sid, &a), "");
    // the commands are POST only
    for path in ["/pa/prefs/ipfilter/update", "/pa/tags/delete"] {
        assert_eq!(t.get(&sid, path).status, 405, "{path}");
    }
    // a cross-site page reads no status line
    let r = t.req(
        "GET",
        "/pa/prefs/ipfilter",
        &[("Cookie", &sid), ("Origin", "http://evil.example")],
        Body::None,
    );
    assert_eq!(r.status, 403);
    assert!(!r.text().contains("status"), "{}", r.text());
    assert_eq!(t.get(&sid, "/pa/prefs/ipfilter").status, 200);
}

/// The qBittorrent shim's tags as Sonarr, Radarr and qBittorrent's own Web UI use them: POST
/// only, `createTags` / `deleteTags` / `addTags` / `removeTags` (no names: all) / `setTags`, the
/// `tags` of `torrents/add`, the `tags` field (`"a, b"`), the `tag` filter of `torrents/info`
/// (empty: untagged), `sync/maindata`'s `tags` and `tags_removed` across rids, names the tags
/// refuse skipped, at most 1024 tags; then all of it after a restart (`webui.json`).
#[test]
fn shim_tags_and_their_restart() {
    let dir = temp_dir("shim-tags");
    let (a, b, c);
    let long = "l".repeat(200);
    {
        let mut t = Harness::start_with(dir.clone(), Harness::settings());
        let sid = t.login();
        a = add_stopped(&t, &sid, "tags-alpha", false);
        b = add_stopped(&t, &sid, "tags-bravo", false);
        let (ha, hb) = (a.clone(), b.clone());
        let mut both = vec![ha.clone(), hb.clone()];
        both.sort();
        assert!(known_tags(&t, &sid).is_empty());
        assert_eq!(tags_field(&t, &sid, &a), "");
        let full = t.maindata(&sid, 0);
        assert_eq!(full.get("tags"), Some(&Json::Arr(Vec::new())), "a full update lists the tags");
        let mut rid = full.get("rid").and_then(Json::as_i64).unwrap();

        // POST only, the parameters required
        for e in ["createTags", "deleteTags", "addTags", "removeTags", "setTags"] {
            assert_eq!(t.get(&sid, &format!("/api/v2/torrents/{e}?hashes={a}&tags=x")).status, 405, "{e}");
        }
        assert_eq!(t.post(&sid, "/api/v2/torrents/createTags", "").status, 400);
        assert_eq!(t.post(&sid, "/api/v2/torrents/deleteTags", "").status, 400);
        assert_eq!(t.post(&sid, "/api/v2/torrents/addTags", "tags=x").status, 400, "no hashes");
        assert_eq!(t.post(&sid, "/api/v2/torrents/addTags", &format!("hashes={a}")).status, 400, "no tags");
        assert_eq!(t.post(&sid, "/api/v2/torrents/setTags", &format!("hashes={a}")).status, 400);
        assert!(known_tags(&t, &sid).is_empty(), "nothing made by a refused call");

        // createTags: trimmed, empty, a comma (the list's separator), control characters skipped,
        // an over-long name cut to 128 bytes; still 200, as qBittorrent answers
        let form = format!("tags={}", enc(&format!(" tv ,Movies,,a\tb,c\nd,\u{7f},{long}")));
        let r = t.post(&sid, "/api/v2/torrents/createTags", &form);
        assert_eq!((r.status, r.text().as_str()), (200, ""));
        assert_eq!(known_tags(&t, &sid), ["l".repeat(128), "Movies".to_owned(), "tv".to_owned()]);
        let m = maindata_until(&t, &sid, &mut rid, "the new tags", |m| m.get("tags").is_some());
        assert_eq!(strings(m.get("tags").unwrap()).len(), 3);
        assert!(m.get("tags_removed").is_none());
        // nothing changed: no tags in the next diff
        let m = t.maindata(&sid, rid);
        rid = m.get("rid").and_then(Json::as_i64).unwrap();
        assert!(m.get("tags").is_none() && m.get("tags_removed").is_none(), "{}", m.to_json());

        // addTags: a new name is made known; the row's `tags` moves in the diff
        let r =
            t.post(&sid, "/api/v2/torrents/addTags", &format!("hashes={a}&tags=tv,new,{}", enc("x,y\u{1}")));
        assert_eq!(r.status, 200);
        assert_eq!(tags_field(&t, &sid, &a), "new, tv, x");
        let m = maindata_until(&t, &sid, &mut rid, "a's tags", |m| {
            m.get("torrents").and_then(|ts| ts.get(&ha)).and_then(|r| r.get("tags")).is_some()
        });
        assert_eq!(s(m.get("torrents").and_then(|ts| ts.get(&ha)).and_then(|r| r.get("tags"))), "new, tv, x");
        let added = strings(m.get("tags").expect("the new tags with it"));
        assert_eq!(added, ["new", "x"]);
        // `hashes=all`, and `|`-separated
        assert_eq!(t.post(&sid, "/api/v2/torrents/addTags", "hashes=all&tags=Movies").status, 200);
        assert_eq!(tags_field(&t, &sid, &b), "Movies");
        assert_eq!(
            t.post(&sid, "/api/v2/torrents/addTags", &format!("hashes={a}|{b}&tags=both")).status,
            200
        );
        assert_eq!(tags_field(&t, &sid, &b), "both, Movies");

        // the `tag` filter: one tag, an empty one is untagged, a refused name matches nothing
        assert_eq!(tagged(&t, &sid, "tv"), [ha.as_str()]);
        assert_eq!(tagged(&t, &sid, "Movies"), both);
        assert_eq!(tagged(&t, &sid, "movies"), Vec::<String>::new(), "case-sensitive");
        assert!(tagged(&t, &sid, "").is_empty());
        assert!(tagged(&t, &sid, "nope").is_empty() && tagged(&t, &sid, "a%2Cb").is_empty());
        let cat = t.get(&sid, &format!("/api/v2/torrents/info?tag=tv&hashes={b}")).json();
        assert_eq!(cat, Json::Arr(Vec::new()), "with the other filters");

        // removeTags: the names given; none at all removes every tag (qBittorrent's way)
        assert_eq!(
            t.post(&sid, "/api/v2/torrents/removeTags", &format!("hashes={a}&tags=tv,nope")).status,
            200
        );
        assert_eq!(tags_field(&t, &sid, &a), "both, Movies, new, x");
        assert_eq!(t.post(&sid, "/api/v2/torrents/removeTags", &format!("hashes={b}")).status, 200);
        assert_eq!(tags_field(&t, &sid, &b), "");
        assert_eq!(tagged(&t, &sid, ""), [hb.as_str()]);
        assert!(known_tags(&t, &sid).contains(&"tv".to_owned()), "a tag stays known without torrents");

        // deleteTags: gone from the list and from every torrent; `tags_removed` in the diff
        let r = t.post(&sid, "/api/v2/torrents/deleteTags", "tags=new,x,unknown");
        assert_eq!(r.status, 200);
        assert_eq!(tags_field(&t, &sid, &a), "both, Movies");
        assert!(!known_tags(&t, &sid).iter().any(|t| t == "new" || t == "x"));
        let m = maindata_until(&t, &sid, &mut rid, "removed tags", |m| m.get("tags_removed").is_some());
        let mut removed = strings(m.get("tags_removed").unwrap());
        removed.sort();
        assert_eq!(removed, ["new", "x"]);
        // `both` came since the last diff
        assert_eq!(m.get("tags").map(strings), Some(vec!["both".to_owned()]), "{}", m.to_json());
        // a full update (rid 0) lists the tags as they are
        let full = strings(t.maindata(&sid, 0).get("tags").unwrap());
        assert_eq!(full, known_tags(&t, &sid));

        // setTags (qBittorrent 5.1): exactly these
        assert_eq!(
            t.post(&sid, "/api/v2/torrents/setTags", &format!("hashes={a}|{b}&tags=tv,fresh")).status,
            200
        );
        assert_eq!(
            (tags_field(&t, &sid, &a), tags_field(&t, &sid, &b)),
            ("fresh, tv".into(), "fresh, tv".into())
        );
        assert_eq!(t.post(&sid, "/api/v2/torrents/setTags", &format!("hashes={b}&tags=")).status, 200);
        assert_eq!(tags_field(&t, &sid, &b), "");

        // torrents/add's `tags`: made known, given to the new torrent
        let (bytes, hash) = torrent_built("tags-charlie", Some("udp://127.0.0.1:9/own"), false);
        let (body, boundary) = multipart(&[("paused", "true"), ("tags", "added, tv,a\u{1}")], &bytes);
        let r = t.req("POST", "/api/v2/torrents/add", &[("Cookie", &sid)], Body::Multipart(&body, boundary));
        assert_eq!((r.status, r.text().as_str()), (200, "Ok."));
        c = hash;
        t.wait_for(&sid, &c, "charlie's tags", |x| s(x.get("tags")) == "added, tv");
        assert!(known_tags(&t, &sid).contains(&"added".to_owned()));
        assert_eq!(tagged(&t, &sid, "tv").len(), 2);

        // removing a torrent takes its tags with it; the tags stay
        let (bytes, gone) = torrent_built("tags-gone", None, false);
        let (body, boundary) = multipart(&[("paused", "true"), ("tags", "only-gone")], &bytes);
        let r = t.req("POST", "/api/v2/torrents/add", &[("Cookie", &sid)], Body::Multipart(&body, boundary));
        assert_eq!(r.status, 200);
        t.wait_for(&sid, &gone, "the doomed torrent", |x| s(x.get("tags")) == "only-gone");
        assert_eq!(
            t.post(&sid, "/api/v2/torrents/delete", &format!("hashes={gone}&deleteFiles=false")).status,
            200
        );
        t.wait_for_gone(&sid, &gone);
        assert!(known_tags(&t, &sid).contains(&"only-gone".to_owned()));
        let stored = std::fs::read_to_string(t.dir.join("state").join(STATE_FILE)).unwrap();
        assert!(!stored.contains(&format!("torrent.{gone}.tags")), "{stored}");
        assert!(stored.contains(&format!("torrent.{a}.tags")), "{stored}");
        // keep the directory for the second run: the harness removes this one instead
        t.dir = temp_dir("shim-tags-scratch");
    }
    // the restart: the known tags (one with no torrent too) and each torrent's
    let t = Harness::start_with(dir, Harness::settings());
    let sid = t.login();
    t.wait_for(&sid, &a, "alpha's tags", |x| s(x.get("tags")) == "fresh, tv");
    t.wait_for(&sid, &c, "charlie's tags", |x| s(x.get("tags")) == "added, tv");
    t.wait_for(&sid, &b, "bravo restored", |x| s(x.get("name")) == "tags-bravo");
    assert_eq!(tags_field(&t, &sid, &b), "");
    let known = known_tags(&t, &sid);
    for name in ["added", "both", "fresh", "Movies", "only-gone", "tv"] {
        assert!(known.iter().any(|k| k == name), "{name} in {known:?}");
    }
    assert!(known.contains(&"l".repeat(128)));

    // at most 1024: the rest of a long list is skipped, a known tag still goes on
    let names: Vec<String> = (0..1100).map(|i| format!("n{i}")).collect();
    let r = t.post(&sid, "/api/v2/torrents/createTags", &format!("tags={}", names.join(",")));
    assert_eq!(r.status, 200);
    assert_eq!(known_tags(&t, &sid).len(), 1024);
    assert_eq!(t.post(&sid, "/api/v2/torrents/addTags", &format!("hashes={b}&tags=one-more,tv")).status, 200);
    assert_eq!(tags_field(&t, &sid, &b), "tv");
    assert!(!known_tags(&t, &sid).contains(&"one-more".to_owned()));
}

/// The native tag endpoints (D76): `GET /pa/tags`, `tags/create` and `tags/delete`, and
/// `torrents/add-tag` / `remove-tag` / `clear-tags` with ids or "all" under a tag filter; the
/// GUIs' messages for a refused name, CSRF-checked; `/pa/add`'s `tags`; the WebSocket's
/// `hello`, the tick's `tags` / `no_tag`, the view filtered by a tag and the Tags column.
#[test]
fn native_tags_and_the_tags_group() {
    let t = Harness::start("native-tags");
    let sid = t.login();
    let a = add_stopped(&t, &sid, "native-tag-a", false);
    let b = add_stopped(&t, &sid, "native-tag-b", false);
    let get_tags = || {
        let r = t.get(&sid, "/pa/tags");
        assert_eq!(r.status, 200, "{}", r.text());
        let j = r.json();
        assert_eq!(j.get("max").and_then(Json::as_i64), Some(1024));
        strings(j.get("tags").unwrap())
    };
    assert!(get_tags().is_empty());

    // New Tag: the name as kept; the GUIs' message for one refused
    let r = t.pa(&sid, "/pa/tags/create", r#"{"name":"  film "}"#);
    assert_eq!((r.status, s(r.json().get("name"))), (200, "film"));
    for bad in [r#"{"name":""}"#, r#"{"name":"a,b"}"#, r#"{"name":"a\tb"}"#, r#"{"name":"x\u0000"}"#, r#"{}"#]
    {
        let r = t.pa(&sid, "/pa/tags/create", bad);
        assert_eq!(r.status, 400, "{bad}: {}", r.text());
    }
    let r = t.pa(&sid, "/pa/tags/create", r#"{"name":"a,b"}"#);
    assert!(s(r.json().get("error")).contains("comma"), "{}", r.text());
    // the CSRF header, as for every native command
    let origin = format!("http://{}", t.host());
    let r = t.req(
        "POST",
        "/pa/tags/create",
        &[("Cookie", &sid), ("Origin", &origin)],
        Body::Json(r#"{"name":"csrf"}"#),
    );
    assert_eq!(r.status, 403);
    assert_eq!(t.get(&sid, "/pa/tags/create").status, 405);
    assert_eq!(get_tags(), ["film"]);

    // Tags ▸: on (a new one made known), off, all off
    let r = t.pa(&sid, "/pa/torrents/add-tag", &format!(r#"{{"ids":["{a}","{b}"],"tag":"film"}}"#));
    assert_eq!(r.status, 204, "{}", r.text());
    let r = t.pa(&sid, "/pa/torrents/add-tag", &format!(r#"{{"ids":["{a}"],"tag":" tv "}}"#));
    assert_eq!(r.status, 204);
    assert_eq!(tags_field(&t, &sid, &a), "film, tv");
    assert_eq!(get_tags(), ["film", "tv"]);
    let r = t.pa(&sid, "/pa/torrents/add-tag", &format!(r#"{{"ids":["{a}"],"tag":"x,y"}}"#));
    assert_eq!(r.status, 400);
    assert_eq!(t.pa(&sid, "/pa/torrents/add-tag", &format!(r#"{{"ids":["{a}"]}}"#)).status, 400);
    let none = r#"{"ids":["0000000000000000000000000000000000000000"],"tag":"film"}"#;
    assert_eq!(t.pa(&sid, "/pa/torrents/add-tag", none).status, 404);
    // "all" under the view's tag filter: only a has tv
    let r = t.pa(&sid, "/pa/torrents/remove-tag", r#"{"all":true,"filter":{"tag":"tv"},"tag":"film"}"#);
    assert_eq!(r.status, 204);
    assert_eq!((tags_field(&t, &sid, &a), tags_field(&t, &sid, &b)), ("tv".into(), "film".into()));
    // "No Tag" ("" under the filter): none now; Properties' GET takes the tag too
    let p = t.get(&sid, "/pa/torrents/properties?all=1&category=all&search=&tag=film").json();
    assert_eq!(p.get("count").and_then(Json::as_i64), Some(1), "{}", p.to_json());
    let r = t.pa(&sid, "/pa/torrents/clear-tags", &format!(r#"{{"ids":["{a}"]}}"#));
    assert_eq!(r.status, 204);
    assert_eq!(tags_field(&t, &sid, &a), "");
    let p = t.get(&sid, "/pa/torrents/properties?all=1&tag=").json();
    assert_eq!(p.get("count").and_then(Json::as_i64), Some(1), "No Tag: {}", p.to_json());
    assert_eq!(get_tags(), ["film", "tv"], "the tags stay known");

    // the Add dialog's `tags`
    let (bytes, c) = torrent_named("native-tag-c", None);
    let r = t.pa_upload(&sid, "/pa/add", r#"{"start":false,"tags":["tv","new one"]}"#, &bytes);
    assert_eq!(r.status, 204, "{}", r.text());
    t.wait_for(&sid, &c, "c's tags", |x| s(x.get("tags")) == "new one, tv");
    let (bytes, _) = torrent_named("native-tag-d", None);
    assert_eq!(t.pa_upload(&sid, "/pa/add", r#"{"start":false,"tags":["a,b"]}"#, &bytes).status, 400);
    assert_eq!(t.pa_upload(&sid, "/pa/add", r#"{"start":false,"tags":[1]}"#, &bytes).status, 400);

    // the WebSocket: the known tags in the hello, the group's counts in a tick, the view
    // filtered by a tag (sorted by the Tags column), the cells
    let (mut ws, hello) = Ws::connect(&t, &sid);
    assert_eq!(strings(hello.get("tags").unwrap()), ["film", "new one", "tv"]);
    let cols = match hello.get("columns") {
        Some(Json::Arr(v)) => v.clone(),
        _ => panic!(),
    };
    let tags_col = cols.iter().find(|c| s(c.get("id")) == "tags").expect("the Tags column");
    assert_eq!(tags_col.get("visible"), Some(&Json::Bool(false)), "off by default");
    ws.send_text(r#"{"t":"view","filter":{"tag":"tv"},"sort":["tags",false],"columns":["name","tags"],"window":[0,10]}"#);
    let rows = ws.recv_json();
    assert_eq!(s(rows.get("t")), "rows", "{}", rows.to_json());
    assert_eq!(ids_of(&rows), [c.as_str()]);
    let cell = rows.get("cells").and_then(|x| x.get(&c)).and_then(|x| x.get("c")).unwrap();
    assert_eq!(strings(cell), ["native-tag-c", "new one, tv"]);
    let pair = |n: &str, k: usize| Json::Arr(vec![Json::from(n), Json::from(k)]);
    let tick = ws.tick_until("the Tags group", |m| m.get("tags").is_some());
    assert_eq!(tick.get("tags"), Some(&Json::Arr(vec![pair("film", 1), pair("new one", 1), pair("tv", 1)])));
    assert_eq!(tick.get("no_tag").and_then(Json::as_i64), Some(1));
    // a tag goes on: the counts move, the view takes the row
    let r = t.pa(&sid, "/pa/torrents/add-tag", &format!(r#"{{"ids":["{a}"],"tag":"tv"}}"#));
    assert_eq!(r.status, 204);
    let tick =
        ws.tick_until("tv on two", |m| m.get("tags").is_some_and(|g| g.to_json().contains(r#"["tv",2]"#)));
    assert_eq!(tick.get("no_tag").and_then(Json::as_i64), Some(0));
    ws.tick_until("a in the view", |m| m.get("total").and_then(Json::as_i64) == Some(2));
    // "No Tag" as the filter, and a name the tags refuse (an empty view)
    ws.send_text(r#"{"t":"view","filter":{"tag":""},"columns":["name"],"window":[0,10]}"#);
    let rows = ws.recv_json();
    assert_eq!(rows.get("total").and_then(Json::as_i64), Some(0), "{}", rows.to_json());
    ws.send_text(r#"{"t":"view","filter":{"tag":"a,b"},"columns":["name"],"window":[0,10]}"#);
    assert_eq!(ws.recv_json().get("total").and_then(Json::as_i64), Some(0));

    // Delete Tag: off every torrent, gone from the group; a second time is 404
    assert_eq!(t.pa(&sid, "/pa/tags/delete", r#"{"name":"tv"}"#).status, 204);
    assert_eq!(t.pa(&sid, "/pa/tags/delete", r#"{"name":"tv"}"#).status, 404);
    assert_eq!(t.pa(&sid, "/pa/tags/delete", r#"{}"#).status, 400);
    assert_eq!(get_tags(), ["film", "new one"]);
    assert_eq!(tags_field(&t, &sid, &c), "new one");
    ws.tick_until("tv gone", |m| m.get("tags").is_some_and(|g| !g.to_json().contains(r#""tv""#)));

    // at most 1024: New Tag and a new tag on a torrent are 409 with the GUIs' message
    let names: Vec<String> = (0..1030).map(|i| format!("m{i}")).collect();
    assert_eq!(t.post(&sid, "/api/v2/torrents/createTags", &format!("tags={}", names.join(","))).status, 200);
    assert_eq!(get_tags().len(), 1024);
    let r = t.pa(&sid, "/pa/tags/create", r#"{"name":"over"}"#);
    assert_eq!(r.status, 409, "{}", r.text());
    assert!(s(r.json().get("error")).contains("1024"), "{}", r.text());
    let r = t.pa(&sid, "/pa/torrents/add-tag", &format!(r#"{{"ids":["{a}"],"tag":"over"}}"#));
    assert_eq!(r.status, 409);
    assert_eq!(t.pa(&sid, "/pa/tags/create", r#"{"name":"film"}"#).status, 200, "a known one is fine");
}

/// Polls `GET /pa/session/usage` until `f` holds, failing after a while.
fn usage_until(t: &Harness, sid: &str, what: &str, f: impl Fn(&Json) -> bool) -> Json {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let r = t.get(sid, "/pa/session/usage");
        assert_eq!(r.status, 200, "{}", r.text());
        let u = r.json();
        if f(&u) {
            return u;
        }
        assert!(Instant::now() < deadline, "{what}: {u:?}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn chart_bytes(u: &Json, past_only: bool) -> i64 {
    let Some(Json::Arr(days)) = u.get("chart").and_then(|c| c.get("days")) else { panic!("{u:?}") };
    let n = if past_only { days.len() - 1 } else { days.len() };
    days[..n]
        .iter()
        .map(|d| d.get("up").and_then(Json::as_i64).unwrap() + d.get("down").and_then(Json::as_i64).unwrap())
        .sum()
}

/// The transfer cap (D108): `GET /pa/session/usage` (a read: the session alone), Reset History
/// and Resume Anyway (commands: the CSRF header and a same-origin `Origin`) reaching the engine.
#[test]
fn transfer_cap_usage_and_its_commands() {
    // the mock engine has four months of made-up history
    let t = Harness::start_mock("transfer-cap", 3, 0.0, 0);
    let sid = t.login();
    // no session: forbidden
    let r = t.req("GET", "/pa/session/usage", &[], Body::None);
    assert_eq!(r.status, 403);
    assert_eq!(s(r.json().get("error")), "forbidden");
    for path in ["/pa/session/usage/reset", "/pa/session/cap/resume"] {
        assert_eq!(t.req("POST", path, &[("X-Requested-With", "Rookparcel")], Body::Json("{}")).status, 403);
        // the header is required, and the Origin must be this server's
        let r = t.req("POST", path, &[("Cookie", &sid)], Body::Json("{}"));
        assert_eq!(r.status, 403, "{path}");
        assert!(s(r.json().get("error")).contains("X-Requested-With"), "{}", r.text());
        let r = t.req(
            "POST",
            path,
            &[("Cookie", &sid), ("Origin", "http://evil.example"), ("X-Requested-With", "Rookparcel")],
            Body::Json("{}"),
        );
        assert_eq!(r.status, 403, "{path}");
        // a command, not a read
        assert_eq!(t.get(&sid, path).status, 405, "{path}");
    }
    // off: one line, a month of bars, no cap line; the history arrives after the first ask
    let u = usage_until(&t, &sid, "the history", |u| chart_bytes(u, true) > 0);
    assert_eq!(u.get("enabled"), Some(&Json::Bool(false)));
    assert_eq!(u.get("stopped"), Some(&Json::Bool(false)));
    let Some(Json::Arr(lines)) = u.get("lines") else { panic!("{u:?}") };
    assert_eq!(lines[0], Json::from("The transfer cap is off."));
    let chart = u.get("chart").unwrap();
    let Some(Json::Arr(days)) = chart.get("days") else { panic!() };
    assert_eq!(days.len(), 31);
    assert_eq!(chart.get("limit").and_then(Json::as_i64), Some(0));
    assert!(chart.get("top").and_then(Json::as_i64).unwrap() > 0);
    assert!(days.iter().all(|d| d.get("in") == Some(&Json::Bool(false))));
    assert!(s(days[30].get("tip")).contains("Uploaded: "), "{:?}", days[30]);
    // Resume Anyway while nothing is stopped: refused
    let r = t.pa(&sid, "/pa/session/cap/resume", "{}");
    assert_eq!(r.status, 409, "{}", r.text());

    // a cap of 1 MB, far below the month's history: the engine stops
    let r = t.pa(&sid, "/pa/prefs", r#"{"transfer_cap_enabled":true,"transfer_cap_mib":1}"#);
    assert_eq!(r.status, 204, "{}", r.text());
    let u = usage_until(&t, &sid, "the stop", |u| u.get("stopped") == Some(&Json::Bool(true)));
    let Some(Json::Arr(lines)) = u.get("lines") else { panic!("{u:?}") };
    assert!(s(lines.first()).contains(" of 1.00 MB used"), "{lines:?}");
    let chart = u.get("chart").unwrap();
    assert_eq!(chart.get("limit").and_then(Json::as_i64), Some(1 << 20));
    assert_eq!(s(chart.get("limit_text")), "1.00 MB");
    let Some(Json::Arr(days)) = chart.get("days") else { panic!() };
    assert_eq!(days[30].get("in"), Some(&Json::Bool(true)), "today is in the period");
    assert!(days[30].get("run").and_then(Json::as_i64).unwrap() > 1 << 20);
    // the preferences read back the cap
    let prefs = t.get(&sid, "/pa/prefs").json();
    let field = |id: &str| prefs.get("fields").and_then(|f| f.get(id)).and_then(|f| f.get("value")).cloned();
    assert_eq!(field("transfer_cap_enabled"), Some(Json::Bool(true)));
    assert_eq!(field("transfer_cap.scope"), Some(Json::from("0")));

    // Resume Anyway: the engine lets transfers run over the cap
    let r = t.pa(&sid, "/pa/session/cap/resume", "{}");
    assert_eq!(r.status, 204, "{}", r.text());
    usage_until(&t, &sid, "the override", |u| {
        u.get("stopped") == Some(&Json::Bool(false)) && u.get("overridden") == Some(&Json::Bool(true))
    });

    // Reset History: the past days are gone
    let r = t.pa(&sid, "/pa/session/usage/reset", "{}");
    assert_eq!(r.status, 204, "{}", r.text());
    usage_until(&t, &sid, "the reset", |u| chart_bytes(u, true) == 0);

    // a refused cap names its field
    let r = t.pa(&sid, "/pa/prefs", r#"{"transfer_cap.scope":"2"}"#);
    assert_eq!(r.status, 400, "{}", r.text());
    assert!(s(r.json().get("error")).starts_with("transfer_cap.scope: "), "{}", r.text());
}

/// `GET /pa/session/usage?graph=` (the Speed tab's drop-down): Transfer History is 60 days with no
/// period and no cap line; Transfer Cap is `null` with the "cap is off" text while the cap is off,
/// then the period's chart against the cap; anything else is 400.
#[test]
fn speed_tab_graphs_from_the_usage_endpoint() {
    let t = Harness::start_mock("speed-graph", 3, 0.0, 0);
    let sid = t.login();
    assert_eq!(t.req("GET", "/pa/session/usage?graph=history", &[], Body::None).status, 403);
    assert_eq!(t.get(&sid, "/pa/session/usage?graph=rates").status, 400);
    assert_eq!(t.get(&sid, "/pa/session/usage?graph=").status, 400);
    let graph = |g: &str, f: &dyn Fn(&Json) -> bool| {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let r = t.get(&sid, &format!("/pa/session/usage?graph={g}"));
            assert_eq!(r.status, 200, "{}", r.text());
            let u = r.json();
            if f(&u) {
                return u;
            }
            assert!(Instant::now() < deadline, "{g}: {u:?}");
            std::thread::sleep(Duration::from_millis(100));
        }
    };
    let bytes = |u: &Json| {
        let Some(Json::Arr(days)) = u.get("chart").and_then(|c| c.get("days")) else { panic!("{u:?}") };
        days.iter()
            .map(|d| {
                d.get("up").and_then(Json::as_i64).unwrap() + d.get("down").and_then(Json::as_i64).unwrap()
            })
            .sum::<i64>()
    };
    let u = graph("history", &|u| u.get("chart").is_some_and(|c| *c != Json::Null) && bytes(u) > 0);
    assert_eq!(s(u.get("text")), "The transfer cap is off.");
    let chart = u.get("chart").unwrap();
    let Some(Json::Arr(days)) = chart.get("days") else { panic!() };
    assert_eq!(days.len(), 60);
    assert_eq!(chart.get("limit").and_then(Json::as_i64), Some(0));
    assert!(days.iter().all(|d| d.get("in") == Some(&Json::Bool(false))));
    // the cap is off: nothing to draw, the text instead
    let u = graph("cap", &|_| true);
    assert_eq!(u.get("chart"), Some(&Json::Null), "{u:?}");
    assert_eq!(s(u.get("text")), "The transfer cap is off.");
    // on: the period's chart with the cap line
    assert_eq!(t.pa(&sid, "/pa/prefs", r#"{"transfer_cap_enabled":true,"transfer_cap_mib":1}"#).status, 204);
    let u = graph("cap", &|u| u.get("chart").is_some_and(|c| *c != Json::Null));
    let chart = u.get("chart").unwrap();
    assert_eq!(chart.get("limit").and_then(Json::as_i64), Some(1 << 20));
    let Some(Json::Arr(days)) = chart.get("days") else { panic!() };
    assert!((7..=62).contains(&days.len()), "{}", days.len());
    assert_eq!(days.last().unwrap().get("in"), Some(&Json::Bool(true)));
}

#[test]
fn batch_preview_and_add_recheck_selection_and_duplicates() {
    let t = Harness::start("batch");
    let sid = t.login();
    let (bytes, hash) = fake_film("Film 2024 1080p WEB-DL");
    let preview = |options: &str| t.pa_upload(&sid, "/pa/batch-preview", options, &bytes).json();
    let info = preview("{}");
    assert_eq!(info.get("held"), Some(&Json::Bool(true)));
    assert_eq!(info.get("duplicate"), Some(&Json::Bool(false)));
    for options in [r#"{"hash":"changed"}"#, r#"{"name":"../outside"}"#, r#"{"priorities":{"999":4}}"#] {
        assert_eq!(t.pa_upload(&sid, "/pa/batch-add", options, &bytes).status, 400);
    }
    let edited = preview(r#"{"priorities":{"0":0}}"#);
    assert_eq!(edited.get("held"), Some(&Json::Bool(false)));
    assert_eq!(t.get(&sid, "/api/v2/torrents/info").json(), Json::Arr(vec![]));
    assert_eq!(
        t.pa_upload(&sid, "/pa/batch-add", r#"{"dialog":true,"start":true,"label":"original"}"#, &bytes)
            .status,
        204
    );
    assert_eq!(t.pa_upload(&sid, "/pa/batch-add", r#"{"label":"wrong"}"#, &bytes).status, 409);
    t.wait_for(&sid, &hash, "held on confirmation", |x| {
        s(x.get("category")) == "original" && matches!(s(x.get("state")), "pausedDL" | "stoppedDL")
    });
    assert_eq!(preview("{}").get("duplicate"), Some(&Json::Bool(true)));
    assert_eq!(t.pa_upload(&sid, "/pa/batch-preview", "{}", b"broken").status, 415);
    assert_eq!(
        t.pa(&sid, "/pa/prefs", r#"{"ui.show_add_dialog":false,"ui.show_batch_dialog":true}"#).status,
        204
    );
    let setup = t.get(&sid, "/pa/add").json();
    assert_eq!(setup.get("show_dialog"), Some(&Json::Bool(false)));
    assert_eq!(setup.get("show_batch"), Some(&Json::Bool(true)));
}
