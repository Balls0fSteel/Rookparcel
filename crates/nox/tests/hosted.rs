//! The Web UI hosted by a desktop client (D40, `Config::hosted`) over the mock engine, driven
//! by a raw HTTP client and a fake host that collects the preferences journal: labels and
//! pause marks reach the host as its `torrent.<key>.*` keys and come back from it, a
//! Preferences change reaches it as `lt.*` without touching the engine, the login comes from
//! its options, no state file is written, the RSS endpoints edit the host's own RSS
//! Downloader (its downloads handed to the host, its changes moving the tick's version), the
//! alternative speed limits are off, and `app/shutdown` tells the host.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use rookparcel_core::fetch::FetchProxy;
use rookparcel_core::{MockConfig, Session, Settings};
use rookparcel_frontend::prefs::{Change, Prefs};
use rookparcel_frontend::rss::worker::Fetcher;
use rookparcel_frontend::rss::{
    AddRequest, Download, Feed, FeedItem, Fetched, RssDownloader, Validators, Worker,
};
use rookparcel_frontend::search::{Source, load_sources, store_sources};
use rookparcel_nox::webui::auth::PasswordHash;
use rookparcel_nox::webui::json::{self, Json};
use rookparcel_nox::webui::{Config, Host, Hosted, Rss, STATE_FILE, WebUi};

#[path = "support/torznab.rs"]
mod torznab;

const PASS: &str = "s3cret-pass";
const MAGNET: &str = "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&dn=Show";

/// The desktop client: every journal batch, whether it was told to exit, and its own RSS
/// Downloader with what the Web UI told it about it.
struct FakeHost {
    batches: Mutex<Vec<Vec<Change>>>,
    shutdown: AtomicBool,
    rss: Arc<Mutex<Rss>>,
    rss_changes: AtomicUsize,
    downloads: Mutex<Vec<AddRequest>>,
}

/// The host's fetches: every feed has one episode, as a magnet link.
struct FakeFeeds;

impl Fetcher for FakeFeeds {
    fn feed(&self, _: &str, _: &Validators, _: Option<FetchProxy>) -> Result<Fetched, String> {
        let item = FeedItem {
            title: "Show S01E01".into(),
            guid: "ep1".into(),
            magnet: MAGNET.into(),
            ..FeedItem::default()
        };
        Ok(Feed { title: "Fetched".into(), items: vec![item], ..Feed::default() }.into())
    }

    fn download(&self, req: &AddRequest, _: Option<FetchProxy>) -> Result<Download, String> {
        Ok(Download::Magnet(req.url.clone()))
    }
}

impl FakeHost {
    fn new() -> FakeHost {
        let worker = Worker::with_fetcher(Arc::new(FakeFeeds), || {});
        FakeHost {
            batches: Mutex::default(),
            shutdown: AtomicBool::new(false),
            rss: Arc::new(Mutex::new(Rss::new(RssDownloader::default(), worker))),
            rss_changes: AtomicUsize::new(0),
            downloads: Mutex::default(),
        }
    }

    /// Takes the finished fetches into the model, as the window does on `WM_APP_RSS`, until
    /// `f` holds.
    fn collect_until(&self, what: &str, f: impl Fn(&RssDownloader) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            {
                let mut g = self.rss.lock().unwrap();
                let r = &mut *g;
                let c = r.worker.collect(&mut r.d, 1_700_000_000, None);
                r.dirty |= c.changed;
                if f(&r.d) {
                    return;
                }
            }
            assert!(Instant::now() < deadline, "timed out waiting for {what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    /// Every change handed over so far, flattened.
    fn changes(&self) -> Vec<Change> {
        self.batches.lock().unwrap().iter().flatten().cloned().collect()
    }

    fn value_of(&self, key: &str) -> Option<Option<String>> {
        self.changes().into_iter().rev().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    fn clear(&self) {
        self.batches.lock().unwrap().clear();
    }
}

impl Host for FakeHost {
    fn options_changed(&self, changes: Vec<Change>) {
        self.batches.lock().unwrap().push(changes);
    }

    fn shutdown(&self) {
        self.shutdown.store(true, Ordering::SeqCst);
    }

    fn rss_changed(&self) {
        self.rss_changes.fetch_add(1, Ordering::SeqCst);
    }

    fn rss_download(&self, reqs: Vec<AddRequest>) {
        self.downloads.lock().unwrap().extend(reqs);
    }
}

fn temp_dir(name: &str) -> PathBuf {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u8(1);
    let d =
        std::env::temp_dir().join(format!("nox-hosted-{name}-{}-{}", std::process::id(), h.finish() as u32));
    std::fs::create_dir_all(&d).unwrap();
    d
}

struct Harness {
    web: Arc<WebUi>,
    host: Arc<FakeHost>,
    addr: SocketAddr,
    stop: Arc<AtomicBool>,
    pump: Option<JoinHandle<()>>,
    session: Option<Session>,
    dir: PathBuf,
}

impl Harness {
    /// The mock engine with three active torrents, hosted with `options` and the plain
    /// `password` (none: the login must come from the options).
    fn start(name: &str, options: Prefs, password: Option<&str>) -> Harness {
        Harness::start_in(temp_dir(name), options, password)
    }

    /// [`Harness::start`] in `dir` (the Web UI's `state_dir` is `dir/state`).
    fn start_in(dir: PathBuf, options: Prefs, password: Option<&str>) -> Harness {
        let settings = Settings {
            listen_interfaces: "127.0.0.1:0".into(),
            tick_interval: 100,
            aio_threads: 2,
            enable_dht: false,
            enable_lsd: false,
            enable_upnp: false,
            enable_natpmp: false,
            ..Settings::default()
        };
        let mock = MockConfig { initial_torrents: 3, active_fraction: 1.0, ..MockConfig::default() };
        let session = Session::start_mock(settings.clone(), mock);
        let h = session.handle();
        let host = Arc::new(FakeHost::new());
        let mut c = Config::new("127.0.0.1:0".parse().unwrap(), settings, dir.join("dl").to_string_lossy());
        c.password = password.map(str::to_owned);
        c.state_dir = Some(dir.join("state"));
        c.pbkdf2_iterations = 2;
        c.hosted = Some(Hosted { host: host.clone(), options, rss: host.rss.clone() });
        let web = Arc::new(WebUi::start(h.clone(), c).unwrap());
        let addr = web.local_addr();
        let stop = Arc::new(AtomicBool::new(false));
        let pump = {
            let (web, stop) = (web.clone(), stop.clone());
            std::thread::spawn(move || {
                let mut alerts = Vec::new();
                while !stop.load(Ordering::SeqCst) {
                    h.post_torrent_updates();
                    h.post_session_stats();
                    std::thread::sleep(Duration::from_millis(50));
                    h.pop_alerts(&mut alerts);
                    web.on_alerts(&alerts);
                    alerts.clear();
                }
            })
        };
        Harness { web, host, addr, stop, pump: Some(pump), session: Some(session), dir }
    }

    fn host_name(&self) -> String {
        self.addr.to_string()
    }

    fn login_as(&self, user: &str, pass: &str) -> Resp {
        self.req("POST", "/api/v2/auth/login", &[], Body::Form(&format!("username={user}&password={pass}")))
    }

    fn login(&self) -> String {
        let r = self.login_as("admin", PASS);
        assert_eq!((r.status, r.text().as_str()), (200, "Ok."));
        r.header("set-cookie").expect("a session cookie").split(';').next().unwrap().to_owned()
    }

    fn req(&self, method: &str, path: &str, headers: &[(&str, &str)], body: Body<'_>) -> Resp {
        let mut s = TcpStream::connect(self.addr).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        s.write_all(&raw_request(&self.host_name(), method, path, headers, body)).unwrap();
        let mut out = Vec::new();
        s.read_to_end(&mut out).unwrap();
        parse_response(&out)
    }

    fn get(&self, sid: &str, path: &str) -> Resp {
        self.req("GET", path, &[("Cookie", sid)], Body::None)
    }

    fn post(&self, sid: &str, path: &str, form: &str) -> Resp {
        self.req("POST", path, &[("Cookie", sid)], Body::Form(form))
    }

    /// A native command: a JSON body with the CSRF header and a same-origin `Origin`.
    fn pa(&self, sid: &str, path: &str, body: &str) -> Resp {
        let origin = format!("http://{}", self.host_name());
        self.req(
            "POST",
            path,
            &[("Cookie", sid), ("Origin", &origin), ("X-Requested-With", "Rookparcel")],
            Body::Json(body),
        )
    }

    /// The mock's torrents' hashes (the host's keys too: they are v1 torrents), once listed.
    fn hashes(&self, sid: &str) -> Vec<String> {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let list = self.get(sid, "/api/v2/torrents/info").json();
            if let Json::Arr(v) = &list {
                if v.len() == 3 {
                    return v
                        .iter()
                        .map(|t| t.get("hash").and_then(Json::as_str).unwrap().to_owned())
                        .collect();
                }
            }
            assert!(Instant::now() < deadline, "the torrents never showed up: {}", list.to_json());
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// Polls `torrents/info` until `f` holds for the torrent.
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

/// A raw WebSocket client: masked text frames out, the server's frames in.
struct Ws {
    s: TcpStream,
    buf: Vec<u8>,
}

impl Ws {
    /// Upgrades with the session cookie and a same-origin `Origin`; the `hello` comes with it.
    fn connect(t: &Harness, sid: &str) -> (Ws, Json) {
        let mut sock = TcpStream::connect(t.addr).unwrap();
        sock.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        let r = format!(
            "GET /pa/ws HTTP/1.1\r\nHost: {0}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\nCookie: {sid}\r\nOrigin: http://{0}\r\n\r\n",
            t.host_name()
        );
        sock.write_all(r.as_bytes()).unwrap();
        let mut buf = Vec::new();
        let mut chunk = [0u8; 4096];
        let end = loop {
            if let Some(p) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                break p + 4;
            }
            let n = sock.read(&mut chunk).unwrap();
            assert!(n > 0, "closed before a response head: {}", String::from_utf8_lossy(&buf));
            buf.extend_from_slice(&chunk[..n]);
        };
        assert!(buf.starts_with(b"HTTP/1.1 101"), "{}", String::from_utf8_lossy(&buf[..end]));
        buf.drain(..end);
        let mut ws = Ws { s: sock, buf };
        let hello = ws.recv();
        assert_eq!(s(hello.get("t")), "hello", "{}", hello.to_json());
        (ws, hello)
    }

    fn send_text(&mut self, text: &str) {
        let mask = [0x12u8, 0x34, 0x56, 0x78];
        let payload = text.as_bytes();
        let mut out = vec![0x81];
        if payload.len() < 126 {
            out.push(0x80 | payload.len() as u8);
        } else {
            out.push(0x80 | 126);
            out.extend_from_slice(&(payload.len() as u16).to_be_bytes());
        }
        out.extend_from_slice(&mask);
        out.extend(payload.iter().enumerate().map(|(i, &b)| b ^ mask[i % 4]));
        self.s.write_all(&out).unwrap();
    }

    /// The next text message (fin, unmasked, a 7- or 16-bit length; pings are answered).
    fn recv(&mut self) -> Json {
        let mut chunk = [0u8; 65536];
        loop {
            if self.buf.len() >= 2 {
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
                    let op = self.buf[0] & 0x0f;
                    let payload = self.buf[at..at + len].to_vec();
                    self.buf.drain(..at + len);
                    match op {
                        1 => {
                            let text = String::from_utf8(payload).unwrap();
                            return json::parse(&text).unwrap_or_else(|e| panic!("{e}: {text}"));
                        }
                        9 => {
                            // a ping: pong it back, masked
                            let mut out = vec![0x8a, 0x80 | payload.len() as u8, 0, 0, 0, 0];
                            out.extend_from_slice(&payload);
                            self.s.write_all(&out).unwrap();
                        }
                        op => panic!("unexpected frame {op}"),
                    }
                    continue;
                }
            }
            let n = self.s.read(&mut chunk).unwrap();
            assert!(n > 0, "closed while waiting for a message");
            self.buf.extend_from_slice(&chunk[..n]);
        }
    }

    /// Reads `rows` and `tick` messages until the torrent's cell has `state`.
    fn state_until(&mut self, hash: &str, state: &str) {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let m = self.recv();
            let seen = m.get("cells").and_then(|c| c.get(hash)).map(|c| s(c.get("state")).to_owned());
            if seen.as_deref() == Some(state) {
                return;
            }
            assert!(Instant::now() < deadline, "no {state} for {hash}: {}", m.to_json());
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
}

fn raw_request(host: &str, method: &str, path: &str, headers: &[(&str, &str)], body: Body<'_>) -> Vec<u8> {
    let mut r = format!("{method} {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n");
    for (n, v) in headers {
        r.push_str(&format!("{n}: {v}\r\n"));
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

fn parse_response(buf: &[u8]) -> Resp {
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
    Resp { status, headers, body: buf[end..end + len].to_vec() }
}

fn s(j: Option<&Json>) -> &str {
    j.and_then(Json::as_str).unwrap_or("")
}

/// The first element of a JSON array.
fn first(j: &Json) -> Json {
    match j {
        Json::Arr(v) if !v.is_empty() => v[0].clone(),
        _ => panic!("not a list with an element: {}", j.to_json()),
    }
}

/// The shim's category of a torrent.
fn category(t: &Harness, sid: &str, hash: &str) -> String {
    s(first(&t.get(sid, &format!("/api/v2/torrents/info?hashes={hash}")).json()).get("category")).to_owned()
}

/// The host's options with the login stored as the host keeps it.
fn options_with_login(user: &str, pass: &str) -> Prefs {
    let mut o = Prefs::default();
    o.set("webui.username", user);
    o.set("webui.password", PasswordHash::new(pass, 2).to_string());
    o
}

// ---- labels and pause marks, both ways ------------------------------------------------------

#[test]
fn labels_and_pause_marks_go_to_the_host_as_its_keys() {
    let t = Harness::start("labels-out", Prefs::default(), Some(PASS));
    let sid = t.login();
    let hashes = t.hashes(&sid);
    let a = &hashes[0];
    assert!(t.host.changes().is_empty(), "nothing is journaled at start: {:?}", t.host.changes());

    // (a) a label: the host's `torrent.<key>.label`; a v1 torrent's key is its hash
    assert_eq!(t.pa(&sid, "/pa/torrents/label", &format!(r#"{{"ids":["{a}"],"label":"tv"}}"#)).status, 204);
    assert_eq!(t.host.value_of(&format!("torrent.{a}.label")), Some(Some("tv".to_owned())));
    assert_eq!(category(&t, &sid, a), "tv");
    // removed: the key is dropped
    assert_eq!(t.pa(&sid, "/pa/torrents/label", &format!(r#"{{"ids":["{a}"],"label":""}}"#)).status, 204);
    assert_eq!(t.host.value_of(&format!("torrent.{a}.label")), Some(None));
    // the shim's category takes the same path
    assert_eq!(t.post(&sid, "/api/v2/torrents/setCategory", &format!("hashes={a}&category=tv")).status, 200);
    assert_eq!(t.host.value_of(&format!("torrent.{a}.label")), Some(Some("tv".to_owned())));

    // a pause mark: `torrent.<key>.paused` = 1, gone again at Start
    t.host.clear();
    assert_eq!(t.pa(&sid, "/pa/torrents/pause", &format!(r#"{{"ids":["{a}"]}}"#)).status, 204);
    assert_eq!(t.host.value_of(&format!("torrent.{a}.paused")), Some(Some("1".to_owned())));
    assert_eq!(t.pa(&sid, "/pa/torrents/start", &format!(r#"{{"ids":["{a}"]}}"#)).status, 204);
    assert_eq!(t.host.value_of(&format!("torrent.{a}.paused")), Some(None));
    // the same mark again is not a change
    t.host.clear();
    assert_eq!(t.pa(&sid, "/pa/torrents/start", &format!(r#"{{"ids":["{a}"]}}"#)).status, 204);
    assert!(t.host.changes().is_empty(), "{:?}", t.host.changes());
}

/// The fake download check (D93) is the host's: its marks (`torrent.<key>.fake`) show in Why
/// Suspicious?, whose reasons come from the file list, and a choice goes back to the host as
/// the key's `choose:` value for it to carry out.
#[test]
fn the_hosts_fake_check_marks_show_and_choices_go_back_to_it() {
    let t = Harness::start("fake-marks", Prefs::default(), Some(PASS));
    let sid = t.login();
    let hashes = t.hashes(&sid);
    let a = &hashes[0];
    let key = format!("torrent.{a}.fake");
    assert_eq!(t.get(&sid, &format!("/pa/suspicious?hash={a}")).status, 404, "no mark");
    t.web.options_changed(&[(key.clone(), Some("hold:1".to_owned()))]);
    // the reasons need the file list: asked for, then there
    let deadline = Instant::now() + Duration::from_secs(20);
    let review = loop {
        let r = t.get(&sid, &format!("/pa/suspicious?hash={a}"));
        if r.status == 200 {
            break r.json();
        }
        assert_eq!(r.status, 503, "{}", r.text());
        assert!(Instant::now() < deadline, "no file list");
        std::thread::sleep(Duration::from_millis(50));
    };
    assert_eq!(review.get("held"), Some(&Json::Bool(true)), "{}", review.to_json());
    assert!(review.to_json().contains(r#"["anyway","#), "{}", review.to_json());

    // Download Anyway: the host's key says so
    t.host.clear();
    let r = t.pa(&sid, "/pa/suspicious", &format!(r#"{{"hash":"{a}","choice":"anyway"}}"#));
    assert_eq!(r.status, 204, "{}", r.text());
    assert_eq!(t.host.value_of(&key), Some(Some("choose:anyway".to_owned())));
    // the host lets it go and writes the mark back: a warning now
    t.web.options_changed(&[(key.clone(), Some("warn:1".to_owned()))]);
    let review = t.get(&sid, &format!("/pa/suspicious?hash={a}")).json();
    assert_eq!(review.get("held"), Some(&Json::Bool(false)), "{}", review.to_json());
    // Clear: gone
    t.web.options_changed(&[(key, None)]);
    assert_eq!(t.get(&sid, &format!("/pa/suspicious?hash={a}")).status, 404);
}

/// D93: an add through the hosted Web UI without its dialog (an *arr's) is checked there: a
/// magnet waits in upload mode, and its mark goes to the host, which takes it over
/// (`Checks::adopt`). With the check off, nothing is written.
#[test]
fn the_hosted_web_uis_adds_are_checked_and_handed_to_the_host() {
    for on in [true, false] {
        let mut options = Prefs::default();
        options.set_bool("files.fake_check", on);
        let t = Harness::start(if on { "fake-adds" } else { "fake-adds-off" }, options, Some(PASS));
        let sid = t.login();
        let hash = if on {
            "1123456789abcdef0123456789abcdef01234567"
        } else {
            "2123456789abcdef0123456789abcdef01234567"
        };
        let form = format!("urls=magnet%3A%3Fxt%3Durn%3Abtih%3A{hash}%26dn%3Darr&category=tv-sonarr");
        let r = t.post(&sid, "/api/v2/torrents/add", &form);
        assert_eq!((r.status, r.text().as_str()), (200, "Ok."));
        let fake = t.host.value_of(&format!("torrent.{hash}.fake"));
        assert_eq!(fake, on.then(|| Some("wait".to_owned())), "{on}");
    }
}

#[test]
fn the_hosts_changes_show_in_the_lists_and_a_new_hash_ends_the_sessions() {
    let t = Harness::start("labels-in", Prefs::default(), Some(PASS));
    let sid = t.login();
    let hashes = t.hashes(&sid);
    let (a, b) = (&hashes[0], &hashes[1]);

    // (b) a label from the host: the label list and the torrent's category, and nothing goes
    // back to the host
    t.web.options_changed(&[(format!("torrent.{a}.label"), Some("film".to_owned()))]);
    let labels = t.get(&sid, "/pa/add").json();
    assert!(labels.to_json().contains(r#""film""#), "{}", labels.to_json());
    assert_eq!(category(&t, &sid, a), "film");
    assert!(t.host.changes().is_empty(), "{:?}", t.host.changes());
    // a pause mark from the host turns a stopped torrent's cell into Paused (the next tick
    // carries it), and back
    let (mut ws, _) = Ws::connect(&t, &sid);
    ws.send_text(r#"{"t":"view","sort":["name",false],"columns":["name","status"],"window":[0,10]}"#);
    assert_eq!(t.pa(&sid, "/pa/torrents/stop", &format!(r#"{{"ids":["{b}"]}}"#)).status, 204);
    ws.state_until(b, "stopped");
    t.web.options_changed(&[(format!("torrent.{b}.paused"), Some("1".to_owned()))]);
    ws.state_until(b, "paused");
    t.web.options_changed(&[(format!("torrent.{b}.paused"), None)]);
    ws.state_until(b, "stopped");
    assert!(t.host.changes().is_empty(), "{:?}", t.host.changes());
    // a torrent the host removed a label from
    t.web.options_changed(&[(format!("torrent.{a}.label"), None)]);
    assert_eq!(category(&t, &sid, a), "");
    // an unknown torrent's label is kept for its first sight
    t.web.options_changed(&[("torrent.ffff.label".to_owned(), Some("later".to_owned()))]);
    assert!(t.get(&sid, "/pa/add").json().to_json().contains(r#""later""#));

    // a new password hash from the host: the session is over, the new login works
    let hash = PasswordHash::new("other-pass", 2).to_string();
    t.web.options_changed(&[("webui.password".to_owned(), Some(hash))]);
    assert_eq!(t.get(&sid, "/api/v2/app/version").status, 403);
    assert_eq!(t.login_as("admin", PASS).text(), "Fails.");
    let r = t.login_as("admin", "other-pass");
    assert_eq!((r.status, r.text().as_str()), (200, "Ok."));
    // a new user name too
    t.web.options_changed(&[("webui.username".to_owned(), Some("bob".to_owned()))]);
    assert_eq!(t.login_as("admin", "other-pass").text(), "Fails.");
    assert_eq!(t.login_as("bob", "other-pass").status, 200);
}

/// The API key is one of the host's keys (hashed): the host's key works from the start, a key
/// the host changes takes effect at once, and a browser's new key reaches the host as a hash.
#[test]
fn the_api_key_is_the_hosts_and_follows_its_changes() {
    const KEY1: &str = "first-key-0123456789";
    const KEY2: &str = "second-key-0123456789";
    let mut o = options_with_login("admin", PASS);
    o.set("webui.api_key_enabled", "1");
    o.set("webui.api_key", PasswordHash::new(KEY1, 2).to_string());
    let t = Harness::start("api-key", o, None);
    let bearer = |key: &str| {
        let auth = format!("Bearer {key}");
        t.req("GET", "/api/v2/app/version", &[("Authorization", &auth)], Body::None).status
    };
    assert_eq!(bearer(KEY1), 200);
    // a new key from the host: the old one stops working
    t.web.options_changed(&[("webui.api_key".to_owned(), Some(PasswordHash::new(KEY2, 2).to_string()))]);
    assert_eq!(bearer(KEY1), 403);
    assert_eq!(bearer(KEY2), 200);
    // switched off by the host
    t.web.options_changed(&[("webui.api_key_enabled".to_owned(), Some("0".to_owned()))]);
    assert_eq!(bearer(KEY2), 403);
    t.web.options_changed(&[("webui.api_key_enabled".to_owned(), Some("1".to_owned()))]);
    assert_eq!(bearer(KEY2), 200);

    // a browser's new key: the host stores the hash, not the key
    let sid = t.login();
    t.host.clear();
    let body = format!(r#"{{"webui.api_key":"{KEY1}","webui.current_password":"{PASS}"}}"#);
    let r = t.pa(&sid, "/pa/prefs", &body);
    assert_eq!(r.status, 204, "{}", r.text());
    let stored = t.host.value_of("webui.api_key").flatten().expect("the hash");
    assert!(
        !stored.contains(KEY1) && PasswordHash::parse(&stored).is_some_and(|h| h.verify(KEY1)),
        "{stored}"
    );
    assert_eq!(bearer(KEY1), 200);
    assert_eq!(bearer(KEY2), 403);
}

// ---- preferences ------------------------------------------------------------------------------

#[test]
fn a_preferences_change_reaches_the_host_and_not_the_engine() {
    let t = Harness::start("prefs", Prefs::default(), Some(PASS));
    let sid = t.login();
    let hashes = t.hashes(&sid);
    // the mock moves data: well above one byte a second
    t.wait_for(&sid, &hashes[0], "a speed", |x| x.get("dlspeed").and_then(Json::as_i64).unwrap_or(0) > 1);

    // (c) a global limit of one byte a second: the host gets `lt.download_rate_limit`
    let r = t.pa(&sid, "/pa/prefs", r#"{"download_rate_limit":1,"connections_limit":77}"#);
    assert_eq!(r.status, 204, "{}", r.text());
    assert_eq!(t.host.value_of("lt.download_rate_limit"), Some(Some("1".to_owned())));
    assert_eq!(t.host.value_of("lt.connections_limit"), Some(Some("77".to_owned())));
    // the pages show the new values
    let m = t.get(&sid, "/pa/prefs").json();
    let fields = m.get("fields").unwrap();
    assert_eq!(fields.get("download_rate_limit").unwrap().get("value"), Some(&Json::Int(1)));
    assert_eq!(t.get(&sid, "/api/v2/transfer/downloadLimit").text(), "1");
    // the engine was not told: the mock keeps moving data past the limit for a while
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut fast = 0;
    while Instant::now() < deadline {
        let info = t.get(&sid, "/api/v2/transfer/info").json();
        if info.get("dl_info_speed").and_then(Json::as_i64).unwrap_or(0) > 1 {
            fast += 1;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(fast > 5, "the mock engine was throttled: {fast} fast samples");

    // the host's journal back: the pages follow (a key removed is back at its default)
    t.web.options_changed(&[
        ("lt.download_rate_limit".to_owned(), None),
        ("lt.connections_limit".to_owned(), Some("123".to_owned())),
        ("ui.add_stopped".to_owned(), Some("1".to_owned())),
    ]);
    let m = t.get(&sid, "/pa/prefs").json();
    let fields = m.get("fields").unwrap();
    assert_eq!(fields.get("download_rate_limit").unwrap().get("value"), Some(&Json::Int(0)));
    assert_eq!(fields.get("connections_limit").unwrap().get("value"), Some(&Json::Int(123)));
    assert_eq!(fields.get("ui.add_stopped").unwrap().get("value"), Some(&Json::Bool(true)));
    assert_eq!(t.get(&sid, "/pa/add").json().get("start"), Some(&Json::Bool(false)));

    // the shim's setPreferences and the session limits take the same path; the host's own
    // options stay (the tray) while the Web UI's are written
    t.host.clear();
    assert_eq!(t.post(&sid, "/api/v2/app/setPreferences", r#"json={"max_connec":55}"#).status, 200);
    assert_eq!(t.host.value_of("lt.connections_limit"), Some(Some("55".to_owned())));
    assert!(t.host.value_of("ui.close_to_tray").is_none(), "{:?}", t.host.changes());
    assert_eq!(t.pa(&sid, "/pa/session/limits", r#"{"down":4096,"up":2048}"#).status, 204);
    assert_eq!(t.host.value_of("lt.download_rate_limit"), Some(Some("4096".to_owned())));
    assert_eq!(t.host.value_of("lt.upload_rate_limit"), Some(Some("2048".to_owned())));
    assert_eq!(t.post(&sid, "/api/v2/transfer/setUploadLimit", "limit=512").status, 200);
    assert_eq!(t.host.value_of("lt.upload_rate_limit"), Some(Some("512".to_owned())));
    let l = t.get(&sid, "/pa/session/limits").json();
    assert_eq!((l.get("down"), l.get("up")), (Some(&Json::Int(4096)), Some(&Json::Int(512))));

    // a new login from a browser: the host stores the hash, not the password
    t.host.clear();
    let body =
        format!(r#"{{"webui.username":"carol","webui.password":"n3w","webui.current_password":"{PASS}"}}"#);
    assert_eq!(t.pa(&sid, "/pa/prefs", &body).status, 204);
    assert_eq!(t.host.value_of("webui.username"), Some(Some("carol".to_owned())));
    let stored = t.host.value_of("webui.password").flatten().expect("the hash");
    assert!(
        !stored.contains("n3w") && PasswordHash::parse(&stored).is_some_and(|h| h.verify("n3w")),
        "{stored}"
    );
}

// ---- what is off --------------------------------------------------------------------------------

/// The `rss` version of the next tick that carries one above `above`.
fn rss_version_above(ws: &mut Ws, above: i64) -> i64 {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let m = ws.recv();
        if let Some(v) = m.get("rss").and_then(Json::as_i64).filter(|&v| v > above) {
            return v;
        }
        assert!(Instant::now() < deadline, "no rss version above {above}: {}", m.to_json());
    }
}

#[test]
fn the_rss_endpoints_edit_the_hosts_own_downloader() {
    let t = Harness::start("rss", Prefs::default(), Some(PASS));
    let sid = t.login();
    // the host's own feed, with a failed fetch's detail the window may show
    let mine = {
        let mut r = t.host.rss.lock().unwrap();
        let id = r.d.add_feed("http://10.0.0.5:22/rss", "Mine");
        r.d.feed_mut(id).unwrap().last_error = "connection refused".into();
        r.d.feed_mut(id).unwrap().last_refresh = Some(1);
        id
    };

    // (a) the browser sees the host's feeds; a fetch's detail stays the host's (SEC-05)
    let m = t.get(&sid, "/pa/rss").json();
    let Some(Json::Arr(feeds)) = m.get("feeds") else { panic!("{}", m.to_json()) };
    assert_eq!(feeds.len(), 1, "{}", m.to_json());
    assert_eq!(s(feeds[0].get("name")), "Mine");
    let status = s(feeds[0].get("status"));
    assert!(
        status.contains("could not fetch http://10.0.0.5:22/rss") && !status.contains("refused"),
        "{status}"
    );

    // (b) a feed added from the browser goes into the host's model, which the host is told
    // to save and redraw; the host's worker fetches it
    let (mut ws, _) = Ws::connect(&t, &sid);
    ws.send_text(r#"{"t":"view","sort":["name",false],"columns":["name"],"window":[0,10]}"#);
    let before = rss_version_above(&mut ws, 0);
    let r = t.pa(&sid, "/pa/rss/feed-add", r#"{"url":"http://feeds.example/rss","alias":"Browser"}"#);
    assert_eq!(r.status, 200, "{}", r.text());
    let added = r.json().get("id").and_then(Json::as_i64).unwrap() as u32;
    assert!(t.host.rss_changes.load(Ordering::SeqCst) > 0);
    {
        let r = t.host.rss.lock().unwrap();
        assert!(r.dirty);
        assert_eq!(r.d.feed(added).map(|f| f.alias.as_str()), Some("Browser"));
    }
    t.host
        .collect_until("the browser's feed fetched", |d| d.feed(added).is_some_and(|f| !f.items.is_empty()));
    let m = t.get(&sid, "/pa/rss").json();
    let Some(Json::Arr(feeds)) = m.get("feeds") else { panic!() };
    assert_eq!(feeds.len(), 2, "{}", m.to_json());
    assert_eq!(feeds[1].get("items"), Some(&Json::Int(1)), "{}", m.to_json());
    let before = rss_version_above(&mut ws, before);

    // (c) a download from the browser goes to the host's add path, marked added in its model
    let body = format!(r#"{{"feed":{added},"item":"ep1"}}"#);
    assert_eq!(t.pa(&sid, "/pa/rss/download", &body).status, 204);
    let downloads = t.host.downloads.lock().unwrap().clone();
    assert_eq!(downloads.len(), 1, "{downloads:?}");
    assert_eq!((downloads[0].url.as_str(), downloads[0].label.as_str()), (MAGNET, "Browser"));
    {
        let r = t.host.rss.lock().unwrap();
        assert!(r.d.feed(added).unwrap().downloaded.contains("ep1"));
        assert_eq!(r.d.history.len(), 1);
    }
    let r = t.pa(&sid, "/pa/rss/download", r#"{"feed":12345,"item":"x"}"#);
    assert_eq!(r.status, 404, "{}", r.text());

    // (d) the shim reads and edits the same model
    let items = t.get(&sid, "/api/v2/rss/items").json();
    assert!(items.get("Mine").is_some() && items.get("Browser").is_some(), "{}", items.to_json());
    assert_eq!(t.post(&sid, "/api/v2/rss/removeItem", "path=Mine").status, 200);
    assert!(t.host.rss.lock().unwrap().d.feed(mine).is_none());

    // (e) the host's own change moves the tick's version: the page reloads
    let v = rss_version_above(&mut ws, before);
    t.host.rss.lock().unwrap().d.add_feed("http://host.example/rss", "Host's");
    t.web.rss_changed();
    rss_version_above(&mut ws, v);
    let m = t.get(&sid, "/pa/rss").json();
    assert!(m.to_json().contains("Host's"), "{}", m.to_json());
}

#[test]
fn alternative_limits_are_off_and_shutdown_tells_the_host() {
    let t = Harness::start("off", Prefs::default(), Some(PASS));
    let sid = t.login();

    // (d) the page learns it from the hello
    let (_ws, hello) = Ws::connect(&t, &sid);
    assert_eq!(hello.get("hosted"), Some(&Json::Bool(true)), "{}", hello.to_json());
    // no alternative speed limits: the Bandwidth page has no such row, and switching them on
    // is refused (400 names the field; 409 from the limits and the shim)
    let m = t.get(&sid, "/pa/prefs").json();
    let Some(Json::Arr(pages)) = m.get("pages") else { panic!() };
    let bandwidth = pages.iter().find(|p| s(p.get("id")) == "bandwidth").unwrap().to_json();
    assert!(!bandwidth.contains("alt_enabled") && bandwidth.contains("download_rate_limit"), "{bandwidth}");
    let r = t.pa(&sid, "/pa/prefs", r#"{"alt_enabled":true}"#);
    assert_eq!(r.status, 400, "{}", r.text());
    assert!(s(r.json().get("error")).starts_with("alt_enabled: "), "{}", r.text());
    assert_eq!(t.pa(&sid, "/pa/prefs", r#"{"alt_enabled":false}"#).status, 204);
    let r = t.pa(&sid, "/pa/session/limits", r#"{"alt":true}"#);
    assert_eq!(r.status, 409, "{}", r.text());
    assert_eq!(t.pa(&sid, "/pa/session/limits", r#"{"alt_down":512}"#).status, 409);
    assert_eq!(t.post(&sid, "/api/v2/transfer/toggleSpeedLimitsMode", "").status, 409);
    assert_eq!(t.post(&sid, "/api/v2/transfer/setSpeedLimitsMode", "mode=1").status, 409);
    assert_eq!(t.get(&sid, "/api/v2/transfer/speedLimitsMode").text(), "0");
    assert_eq!(t.get(&sid, "/pa/session/limits").json().get("alt"), Some(&Json::Bool(false)));
    // no update check of nox's (D43): the host checks; the General page leaves it out and a
    // version handed in is not shown
    let general = pages.iter().find(|p| s(p.get("id")) == "general").unwrap().to_json();
    assert!(!general.contains("update.check") && general.contains("ui.language"), "{general}");
    assert!(!t.web.update_options().0);
    // the trackers added to new downloads (D66) are the host's own list: no page, no change
    // even with the password, and no second list to update
    assert!(!pages.iter().any(|p| s(p.get("id")) == "trackers"));
    let r = t.pa(
        &sid,
        "/pa/prefs",
        &format!(
            r#"{{"trackers.append":true,"trackers.list":"udp://127.0.0.1:9/a","webui.current_password":"{PASS}"}}"#
        ),
    );
    assert_eq!(r.status, 400, "{}", r.text());
    assert!(s(r.json().get("error")).starts_with("trackers.append: "), "{}", r.text());
    assert_eq!(t.pa(&sid, "/pa/prefs/trackers/update", "{}").status, 409);
    assert_eq!(s(t.get(&sid, "/pa/prefs/trackers").json().get("status")), "");
    assert_eq!(s(m.get("trackers_status")), "");
    t.web.set_update(rookparcel_frontend::update::Version::parse("99.0.0").as_ref());
    let (_ws, hello) = Ws::connect(&t, &sid);
    assert!(hello.get("update").is_none(), "{}", hello.to_json());

    // (e) shutdown: the host is told
    assert!(!t.host.shutdown.load(Ordering::SeqCst));
    assert_eq!(t.post(&sid, "/api/v2/app/shutdown", "").status, 200);
    assert!(t.host.shutdown.load(Ordering::SeqCst));
    assert!(t.web.shutdown_requested());
}

// ---- tags (D76), both ways ----------------------------------------------------------------------

/// The shim's tag list.
fn known_tags(t: &Harness, sid: &str) -> String {
    t.get(sid, "/api/v2/torrents/tags").json().to_json()
}

/// A torrent's `tags` field (`"a, b"`).
fn tags_field(t: &Harness, sid: &str, hash: &str) -> String {
    s(first(&t.get(sid, &format!("/api/v2/torrents/info?hashes={hash}")).json()).get("tags")).to_owned()
}

impl Ws {
    /// Reads messages until a `tick` whose Tags group (`tags`, `no_tag`) satisfies `f`.
    fn tags_until(&mut self, what: &str, f: impl Fn(&str, i64) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let m = self.recv();
            if let (Some(g), Some(n)) = (m.get("tags"), m.get("no_tag").and_then(Json::as_i64)) {
                if s(m.get("t")) == "tick" && f(&g.to_json(), n) {
                    return;
                }
            }
            assert!(Instant::now() < deadline, "no tick with {what}: {}", m.to_json());
        }
    }
}

/// A browser's tag changes (the native commands and the shim's) reach the host as its
/// `torrent.<key>.tags` and `tags.list`; the host's changes show in the shim and in the page's
/// Tags group, and nothing goes back to it.
#[test]
fn tags_go_to_the_host_as_its_keys_and_come_back() {
    let t = Harness::start("tags", Prefs::default(), Some(PASS));
    let sid = t.login();
    let hashes = t.hashes(&sid);
    let (a, b) = (&hashes[0], &hashes[1]);
    assert_eq!(known_tags(&t, &sid), "[]");

    // the page's Tags ▸: the torrent's key and the known list
    assert_eq!(t.pa(&sid, "/pa/torrents/add-tag", &format!(r#"{{"ids":["{a}"],"tag":"tv"}}"#)).status, 204);
    assert_eq!(t.host.value_of(&format!("torrent.{a}.tags")), Some(Some("tv".to_owned())));
    assert_eq!(t.host.value_of("tags.list"), Some(Some("tv".to_owned())));
    // the shim's addTags takes the same path
    assert_eq!(t.post(&sid, "/api/v2/torrents/addTags", &format!("hashes={a}&tags=Movies")).status, 200);
    assert_eq!(t.host.value_of(&format!("torrent.{a}.tags")), Some(Some("Movies,tv".to_owned())));
    assert_eq!(t.host.value_of("tags.list"), Some(Some("Movies,tv".to_owned())));
    assert_eq!(tags_field(&t, &sid, a), "Movies, tv");
    // New Tag: the list only
    t.host.clear();
    assert_eq!(t.pa(&sid, "/pa/tags/create", r#"{"name":"spare"}"#).status, 200);
    assert_eq!(t.host.changes(), [("tags.list".to_owned(), Some("Movies,spare,tv".to_owned()))]);
    // Remove All Tags: the key goes; Delete Tag: the list and every torrent that had it
    assert_eq!(t.pa(&sid, "/pa/torrents/add-tag", &format!(r#"{{"ids":["{b}"],"tag":"tv"}}"#)).status, 204);
    assert_eq!(t.post(&sid, "/api/v2/torrents/removeTags", &format!("hashes={a}")).status, 200);
    assert_eq!(t.host.value_of(&format!("torrent.{a}.tags")), Some(None));
    t.host.clear();
    assert_eq!(t.pa(&sid, "/pa/tags/delete", r#"{"name":"tv"}"#).status, 204);
    assert_eq!(t.host.value_of(&format!("torrent.{b}.tags")), Some(None));
    assert_eq!(t.host.value_of("tags.list"), Some(Some("Movies,spare".to_owned())));

    // the host's changes: the shim and the page's group follow, nothing is journaled back
    let (mut ws, hello) = Ws::connect(&t, &sid);
    assert_eq!(hello.get("tags").map(Json::to_json).as_deref(), Some(r#"["Movies","spare"]"#));
    ws.send_text(r#"{"t":"view","filter":{"tag":"film"},"columns":["name","tags"],"window":[0,10]}"#);
    t.host.clear();
    t.web.options_changed(&[
        ("tags.list".to_owned(), Some("film,Movies,spare,x".to_owned())),
        (format!("torrent.{b}.tags"), Some("film,x".to_owned())),
    ]);
    assert_eq!(known_tags(&t, &sid), r#"["film","Movies","spare","x"]"#);
    assert_eq!(tags_field(&t, &sid, b), "film, x");
    ws.tags_until("film and x on b", |g, no_tag| {
        g.contains(r#"["film",1]"#) && g.contains(r#"["x",1]"#) && no_tag == 2
    });
    // the host deletes x (its list, then the torrent's key): gone from both
    t.web.options_changed(&[
        ("tags.list".to_owned(), Some("film,Movies,spare".to_owned())),
        (format!("torrent.{b}.tags"), Some("film".to_owned())),
    ]);
    assert_eq!(known_tags(&t, &sid), r#"["film","Movies","spare"]"#);
    ws.tags_until("x gone", |g, _| !g.contains(r#""x""#) && g.contains(r#"["film",1]"#));
    // a torrent the host has not shown yet: its names are known at once
    t.web.options_changed(&[("torrent.ffff.tags".to_owned(), Some("later".to_owned()))]);
    assert!(known_tags(&t, &sid).contains(r#""later""#));
    assert!(t.host.changes().is_empty(), "{:?}", t.host.changes());
}

/// The host's tags at start: `tags.list` (an unused tag too), and a torrent's
/// `torrent.<key>.tags`, taken at its first sight (a name not in the list becomes known then)
/// without writing anything back. The key of a torrent that is gone brings nothing back (a tag
/// deleted since stays deleted).
#[test]
fn the_hosts_tags_are_there_from_the_start() {
    let first = {
        let t = Harness::start("start-tag-hashes", Prefs::default(), Some(PASS));
        let sid = t.login();
        t.hashes(&sid)[0].clone()
    };
    let mut options = Prefs::default();
    options.set("tags.list", "unused,tv");
    options.set(format!("torrent.{first}.tags").as_str(), "tv,new");
    options.set(format!("torrent.{}.tags", "f".repeat(40)).as_str(), "gone");
    let t = Harness::start("start-tags", options, Some(PASS));
    let sid = t.login();
    t.wait_for(&sid, &first, "the host's tags", |x| s(x.get("tags")) == "new, tv");
    assert_eq!(known_tags(&t, &sid), r#"["new","tv","unused"]"#);
    assert!(t.host.changes().is_empty(), "{:?}", t.host.changes());
}

// ---- the start ------------------------------------------------------------------------------------

#[test]
fn the_login_and_labels_come_from_the_hosts_options_and_nothing_is_written() {
    // the mock's library is the seed's: the same hashes at every start
    let first = {
        let t = Harness::start("start-hashes", Prefs::default(), Some(PASS));
        let sid = t.login();
        t.hashes(&sid)[0].clone()
    };
    // (f) the host's login, a label of a torrent not seen yet and one of a known torrent
    let mut options = options_with_login("bob", PASS);
    options.set("torrent.ffff.label", "archive");
    options.set(format!("torrent.{first}.label").as_str(), "iso");
    options.set(format!("torrent.{first}.paused").as_str(), "1");
    options.set("lt.connections_limit", "99");
    options.set("ui.close_to_tray", "0");
    let t = Harness::start("start", options, None);
    assert!(t.web.temporary_password().is_none(), "the stored hash is the login");
    assert_eq!(t.login_as("admin", PASS).text(), "Fails.");
    let r = t.login_as("bob", PASS);
    assert_eq!((r.status, r.text().as_str()), (200, "Ok."));
    let sid = r.header("set-cookie").unwrap().split(';').next().unwrap().to_owned();
    // the label list is complete before the torrents show up
    let labels = t.get(&sid, "/pa/add").json().get("labels").unwrap().to_json();
    assert!(labels.contains(r#""archive""#) && labels.contains(r#""iso""#), "{labels}");
    // first sight: the host's label, and its pause mark (Stop clears it, so the host hears)
    t.wait_for(&sid, &first, "the label", |x| s(x.get("category")) == "iso");
    assert!(t.host.changes().is_empty(), "{:?}", t.host.changes());
    assert_eq!(t.pa(&sid, "/pa/torrents/stop", &format!(r#"{{"ids":["{first}"]}}"#)).status, 204);
    assert_eq!(t.host.value_of(&format!("torrent.{first}.paused")), Some(None));
    // the host's settings on the pages, and its own options untouched by a commit
    let m = t.get(&sid, "/pa/prefs").json();
    assert_eq!(m.get("fields").unwrap().get("connections_limit").unwrap().get("value"), Some(&Json::Int(99)));
    assert_eq!(t.pa(&sid, "/pa/prefs", r#"{"ui.confirm_delete":false}"#).status, 204);
    assert_eq!(t.host.value_of("ui.confirm_delete"), Some(Some("0".to_owned())));
    // peer countries (D82): the page's Resolve Countries reaches the host, which owns the
    // database (the Web UI downloads none of its own)
    assert_eq!(t.pa(&sid, "/pa/prefs", r#"{"peers.resolve_country":true}"#).status, 204);
    assert_eq!(t.host.value_of("peers.resolve_country"), Some(Some("1".to_owned())));
    assert!(!t.dir.join("state").join(rookparcel_frontend::geoip::CACHE_FILE).exists());
    assert!(t.host.value_of("ui.close_to_tray").is_none(), "{:?}", t.host.changes());
    assert!(t.host.value_of("webui.alt_enabled").is_none(), "{:?}", t.host.changes());
    // no state file, nothing else on disk
    assert!(!t.dir.join("state").join(STATE_FILE).exists());
    assert!(!t.dir.join("state").exists());
}

/// Hosted, the Web UI reads no state file: a damaged `webui.json` in its folder (a nox's, run
/// there before) does not stop the start and is left alone.
#[test]
fn a_damaged_state_file_does_not_stop_a_hosted_start() {
    let dir = temp_dir("damaged-state");
    std::fs::create_dir_all(dir.join("state")).unwrap();
    let file = dir.join("state").join(STATE_FILE);
    std::fs::write(&file, "{ not json").unwrap();
    let t = Harness::start_in(dir, Prefs::default(), Some(PASS));
    t.login();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "{ not json");
}

/// A category no torrent uses yet (an *arr's Test creates one) is the host's
/// `webui.category.<name>` key, so the next start lists it again; removing it drops the key.
#[test]
fn an_unused_category_survives_a_restart() {
    let t = Harness::start("unused-category", Prefs::default(), Some(PASS));
    let sid = t.login();
    let form = "category=tv%3Dsonarr&savePath=%2Fsrv%2Ftv";
    assert_eq!(t.post(&sid, "/api/v2/torrents/createCategory", form).status, 200);
    let key = "webui.category.tv%3Dsonarr";
    assert_eq!(t.host.value_of(key), Some(Some("/srv/tv".to_owned())));

    let mut options = options_with_login("admin", PASS);
    options.set(key, "/srv/tv");
    let t2 = Harness::start("unused-category-again", options, None);
    let sid2 = t2.login();
    let cats = t2.get(&sid2, "/api/v2/torrents/categories").json();
    let tv = cats.get("tv=sonarr").unwrap_or_else(|| panic!("{}", cats.to_json()));
    assert_eq!(s(tv.get("savePath")), "/srv/tv");

    assert_eq!(t.post(&sid, "/api/v2/torrents/removeCategories", "categories=tv%3Dsonarr").status, 200);
    assert_eq!(t.host.value_of(key), Some(None));
}

// ---- Sonarr, Radarr and Prowlarr ------------------------------------------------------------

/// What the *arr apps do (docs/INTEGRATIONS.md part 1) against the GUI's hosted Web UI: the
/// window's seeding goal is the global share limit, an add's limits and category become the
/// host's own `torrent.<key>.*` keys (the window stops the torrent), and removing a category or
/// the torrent drops them again.
#[test]
fn the_arr_apps_limits_and_categories_are_the_hosts_keys() {
    // the window's goal: no ratio, 30 minutes, then stop (its box ticked, a rate of 0)
    let mut options = Prefs::default();
    options.set("queue.seed_ratio", 0);
    options.set("queue.seed_time", 30);
    options.set("queue.seed_limit", 1);
    options.set("queue.seed_limit_kib", 0);
    let t = Harness::start("arr", options, Some(PASS));
    let sid = t.login();
    let num = |v: Option<&Json>| v.and_then(Json::as_f64).unwrap_or(f64::NAN);
    let limits = |x: &Json| (num(x.get("ratio_limit")), num(x.get("seeding_time_limit")));
    let key = |h: &str, k: &str| t.host.value_of(&format!("torrent.{h}.{k}"));

    let p = t.get(&sid, "/api/v2/app/preferences").json();
    assert_eq!(p.get("max_ratio_enabled").and_then(Json::as_bool), Some(false));
    assert_eq!(p.get("max_seeding_time_enabled").and_then(Json::as_bool), Some(true));
    assert_eq!(num(p.get("max_seeding_time")), 30.0);
    assert_eq!(num(p.get("max_ratio_act")), 0.0, "stop, never remove");

    // an *arr's add: capitalised booleans, the limits and the category beside the magnet
    let hash = "0123456789abcdef0123456789abcdef01234567";
    let form = format!(
        "urls=magnet%3A%3Fxt%3Durn%3Abtih%3A{hash}%26dn%3Darr&stopped=True&category=tv-sonarr\
         &ratioLimit=2.5&seedingTimeLimit=60"
    );
    let r = t.post(&sid, "/api/v2/torrents/add", &form);
    assert_eq!((r.status, r.text().as_str()), (200, "Ok."));
    assert_eq!(key(hash, "label"), Some(Some("tv-sonarr".to_owned())));
    assert_eq!(key(hash, "seed_ratio"), Some(Some("250".to_owned())));
    assert_eq!(key(hash, "seed_time"), Some(Some("60".to_owned())));
    let x = t.wait_for(&sid, hash, "the added torrent", |x| s(x.get("category")) == "tv-sonarr");
    assert_eq!(limits(&x), (2.5, 60.0));

    // `setShareLimits` takes the same path
    t.host.clear();
    let r = t.post(
        &sid,
        "/api/v2/torrents/setShareLimits",
        &format!("hashes={hash}&ratioLimit=-1&seedingTimeLimit=90"),
    );
    assert_eq!(r.status, 200);
    assert_eq!(key(hash, "seed_time"), Some(Some("90".to_owned())));
    assert_eq!(
        limits(&first(&t.get(&sid, &format!("/api/v2/torrents/info?hashes={hash}")).json())),
        (-1.0, 90.0)
    );

    // the window changes the goal (Properties): `sync/maindata` resends the torrent's limits
    let maindata = |rid: i64| t.get(&sid, &format!("/api/v2/sync/maindata?rid={rid}")).json();
    let rid = maindata(0).get("rid").and_then(Json::as_i64).unwrap();
    t.web.options_changed(&[(format!("torrent.{hash}.seed_time"), Some("15".to_owned()))]);
    let d = maindata(rid);
    let x = d.get("torrents").and_then(|m| m.get(hash)).unwrap_or_else(|| panic!("{}", d.to_json()));
    assert_eq!(num(x.get("seeding_time_limit")), 15.0, "{}", d.to_json());

    // removing the category drops the window's label too, so it does not come back
    t.host.clear();
    assert_eq!(t.post(&sid, "/api/v2/torrents/removeCategories", "categories=tv-sonarr").status, 200);
    assert_eq!(key(hash, "label"), Some(None));
    assert_eq!(category(&t, &sid, hash), "");
    let cats = t.get(&sid, "/api/v2/torrents/categories").json().to_json();
    assert!(!cats.contains("tv-sonarr"), "{cats}");

    // Remove Completed: the torrent and its keys go
    t.host.clear();
    let r = t.post(&sid, "/api/v2/torrents/delete", &format!("hashes={hash}&deleteFiles=true"));
    assert_eq!(r.status, 200);
    let deadline = Instant::now() + Duration::from_secs(20);
    while key(hash, "seed_ratio") != Some(None) {
        assert!(Instant::now() < deadline, "the goal stayed: {:?}", t.host.changes());
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(t.get(&sid, &format!("/api/v2/torrents/info?hashes={hash}")).json().to_json(), "[]");
}

// ---- the torrent search ---------------------------------------------------------------------

/// The `search` version of the next tick that carries one above `above`.
fn search_version_above(ws: &mut Ws, above: i64) -> i64 {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let m = ws.recv();
        if let Some(v) = m.get("search").and_then(Json::as_i64).filter(|&v| v > above) {
            return v;
        }
        assert!(Instant::now() < deadline, "no search version above {above}: {}", m.to_json());
    }
}

/// Hosted, the search sources are the window's (`search.source.N.*` in its options, the key
/// sealed in its file): the page lists them without the key, a browser's new source reaches
/// the host through the journal, the host's own changes move the tick's `search` version, and
/// a result is added into the host's engine. The answers come in through the alert batches
/// the host feeds.
#[test]
fn search_sources_are_the_hosts_and_results_go_to_its_engine() {
    let fake = torznab::start();
    let mut options = Prefs::default();
    let mine = Source {
        name: "Window's".into(),
        url: fake.url("/1/api"),
        api_key: torznab::KEY.into(),
        enabled: true,
    };
    store_sources(&mut options, &[mine]);
    let host_file = options.clone();
    let t = Harness::start("search", options, Some(PASS));
    let sid = t.login();
    let r = t.get(&sid, "/pa/search");
    assert_eq!(r.status, 200);
    let m = r.json();
    let Some(Json::Arr(srcs)) = m.get("sources") else { panic!("{}", m.to_json()) };
    assert_eq!((s(srcs[0].get("name")), srcs[0].get("has_key")), ("Window's", Some(&Json::Bool(true))));
    assert!(!r.text().contains(torznab::KEY));

    let (mut ws, _) = Ws::connect(&t, &sid);
    ws.send_text(r#"{"t":"view","sort":["name",false],"columns":["name"],"window":[0,10]}"#);
    let v = search_version_above(&mut ws, 0);

    // a browser's source: the host gets the keys (the plain key: the same process), and its
    // file seals it
    let body = format!(
        r#"{{"name":"Browser","url":"{}","key":"K-browser-123","password":"{PASS}"}}"#,
        fake.url("/9/api")
    );
    let r = t.pa(&sid, "/pa/search/source-add", &body);
    assert_eq!(r.status, 200, "{}", r.text());
    assert_eq!(t.host.value_of("search.source.1.key"), Some(Some("K-browser-123".to_owned())));
    let mut file = host_file;
    file.apply_changes(&t.host.changes());
    let names: Vec<String> = load_sources(&file).into_iter().map(|s| s.name).collect();
    assert_eq!(names, ["Window's", "Browser"]);
    if cfg!(windows) {
        let text = file.to_text();
        assert!(!text.contains("K-browser-123") && !text.contains(torznab::KEY), "{text}");
    }
    let v = search_version_above(&mut ws, v);

    // the window renames a source: the page is told to reload
    t.web.options_changed(&[("search.source.0.name".to_owned(), Some("Renamed".to_owned()))]);
    let v = search_version_above(&mut ws, v);
    let m = t.get(&sid, "/pa/search").json();
    assert!(m.to_json().contains(r#""name":"Renamed""#), "{}", m.to_json());

    // a search: the answer is collected with the host's alert batches and moves the tick's
    // version (no GET in between)
    assert_eq!(t.pa(&sid, "/pa/search/start", r#"{"q":"night","sources":[0]}"#).status, 204);
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut seen = v;
    let collected = loop {
        seen = search_version_above(&mut ws, seen);
        // the start bumps once, the collected answer once more
        if seen >= v + 2 {
            break seen;
        }
        assert!(Instant::now() < deadline);
    };
    assert!(collected >= v + 2);
    let m = t.get(&sid, "/pa/search").json();
    assert_eq!(m.get("running"), Some(&Json::Bool(false)), "{}", m.to_json());
    let Some(Json::Arr(results)) = m.get("results") else { panic!() };
    let night = results.iter().find(|r| s(r.get("name")) == torznab::NIGHT).expect("found");
    // added into the host's engine like any of the page's adds
    let r = t.pa(&sid, "/pa/search/add", &format!(r#"{{"id":"{}"}}"#, s(night.get("id"))));
    assert_eq!(r.status, 200, "{}", r.text());
    let hash = torznab::night_magnet().1;
    t.wait_for(&sid, &hash, "the added result", |_| true);

    // the shim's search/* over the same sources: the window's source is a plugin, its result's
    // fileUrl (the opaque one: the link carries the key) goes into the host's engine
    let r = t.get(&sid, "/api/v2/search/plugins");
    assert_eq!(r.status, 200);
    assert!(!r.text().contains(torznab::KEY));
    let Json::Arr(plugins) = r.json() else { panic!() };
    assert_eq!(s(plugins[0].get("fullName")), "Renamed");
    let form = format!("pattern=fawlty&category=all&plugins={}", s(plugins[0].get("name")));
    let r = t.post(&sid, "/api/v2/search/start", &form);
    assert_eq!(r.status, 200, "{}", r.text());
    let id = r.json().get("id").and_then(Json::as_i64).unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    let results = loop {
        // collected by the host's alert batches as well as by this request
        let r = t.get(&sid, &format!("/api/v2/search/results?id={id}"));
        assert!(!r.text().contains(torznab::KEY));
        let m = r.json();
        if s(m.get("status")) == "Stopped" {
            break m;
        }
        assert!(Instant::now() < deadline, "{}", m.to_json());
        std::thread::sleep(Duration::from_millis(50));
    };
    let Some(Json::Arr(results)) = results.get("results") else { panic!() };
    let fawlty = results.iter().find(|r| s(r.get("fileName")) == torznab::FAWLTY).expect("found");
    let url = s(fawlty.get("fileUrl"));
    assert!(url.starts_with("rookparcel-search:"), "{url}");
    let r = t.post(
        &sid,
        "/api/v2/torrents/add",
        &format!("urls={}", url.replace(':', "%3A").replace('/', "%2F")),
    );
    assert_eq!((r.status, r.text().as_str()), (200, "Ok."));
    t.wait_for(&sid, &torznab::torrent("fawlty").1, "the shim's added result", |_| true);
}

/// Rule F (D67): hosted, Run Program is the host's own. The host starts the programs, so the
/// Web UI has no starter of its own; the page is left out; a POST of any of the four is
/// refused even from this computer with the password; the shim's keys are ignored; and what a
/// browser does change never touches the host's lines.
#[test]
fn lock_keys_are_the_hosts_own() {
    // the desktop window's lock (D69): the Web UI it hosts never shows the PIN's hash or the
    // locked mark, and nothing a browser sends changes them
    const SALT: &str = "00112233445566778899aabbccddeeff";
    let hash = format!("pbkdf2-sha256:10:{SALT}:{}", "ab".repeat(32));
    let mut options = Prefs::default();
    options.set("ui.lock_pin", &hash);
    options.set_bool("ui.locked", true);
    // the lock's switch (D71) too
    options.set_bool("ui.lock_enabled", true);
    let t = Harness::start("lock-keys", options, Some(PASS));
    let sid = t.login();
    for path in ["/pa/prefs", "/api/v2/app/preferences"] {
        let text = t.get(&sid, path).text();
        assert!(
            !text.contains(SALT)
                && !text.contains("lock_pin")
                && !text.contains("ui.locked")
                && !text.contains("lock_enabled"),
            "{path}: {text}"
        );
    }
    for body in [
        format!(r#"{{"ui.lock_pin":"","webui.current_password":"{PASS}"}}"#),
        format!(r#"{{"ui.locked":false,"webui.current_password":"{PASS}"}}"#),
        format!(r#"{{"ui.lock_enabled":false,"webui.current_password":"{PASS}"}}"#),
        r#"{"ui.lock_pin":"x","ui.locked":"0","ui.lock_enabled":"0"}"#.to_owned(),
    ] {
        let r = t.pa(&sid, "/pa/prefs", &body);
        assert_ne!(r.status, 204, "{body}: {}", r.text());
    }
    let set =
        "json=%7B%22ui.lock_pin%22%3A%22%22%2C%22ui.locked%22%3A%220%22%2C%22ui.lock_enabled%22%3A%220%22%7D";
    t.post(&sid, "/api/v2/app/setPreferences", set);
    // another preference goes to the host; the journal never carries the lock's keys
    assert_eq!(t.pa(&sid, "/pa/prefs", r#"{"ui.add_stopped":true}"#).status, 204);
    assert_eq!(t.host.value_of("ui.add_stopped"), Some(Some("1".to_owned())));
    let journal = t.host.changes();
    assert!(!journal.iter().any(|(k, _)| k.starts_with("ui.lock")), "{journal:?}");
    assert_eq!(t.host.value_of("ui.lock_enabled"), None);
}

#[test]
fn run_program_is_the_hosts_own() {
    // a program that does not exist: nothing could start even if this server tried
    const LINE: &str = "/nonexistent/rookparcel-test/none %N";
    let mut options = Prefs::default();
    options.set_bool("run.added_enabled", true);
    options.set("run.added", LINE);
    let t = Harness::start("run-program", options, Some(PASS));
    let sid = t.login();
    let m = t.get(&sid, "/pa/prefs").json();
    let Some(Json::Arr(pages)) = m.get("pages") else { panic!("{}", m.to_json()) };
    assert!(!pages.iter().any(|p| s(p.get("id")) == "run_program"));
    assert!(!m.get("pages").unwrap().to_json().contains("run."), "no page places the fields");
    for body in [
        format!(r#"{{"run.added_enabled":false,"webui.current_password":"{PASS}"}}"#),
        format!(r#"{{"run.added":"/bin/evil","webui.current_password":"{PASS}"}}"#),
        format!(
            r#"{{"run.finished_enabled":true,"run.finished":"/bin/evil","webui.current_password":"{PASS}"}}"#
        ),
        format!(r#"{{"run.finished":"/bin/evil","webui.current_password":"{PASS}"}}"#),
        r#"{"run.added_enabled":false}"#.to_owned(),
    ] {
        let r = t.pa(&sid, "/pa/prefs", &body);
        assert_eq!(r.status, 400, "{body}: {}", r.text());
        assert!(
            s(r.json().get("error")).contains(": the programs to run are set in the desktop client"),
            "{body}: {}",
            r.text()
        );
    }
    let set = "json=%7B%22autorun_enabled%22%3Atrue%2C%22autorun_program%22%3A%22%2Fbin%2Fevil%22%2C%22autorun_on_torrent_added_enabled%22%3Afalse%7D";
    assert_eq!(t.post(&sid, "/api/v2/app/setPreferences", set).status, 200);
    // another preference goes to the host. The journal is the host's options written again
    // with that change on them: of Run Program it holds nothing but the host's own values (the
    // box the host never stored, as off), and the command lines not at all
    assert_eq!(t.pa(&sid, "/pa/prefs", r#"{"ui.add_stopped":true}"#).status, 204);
    assert_eq!(t.host.value_of("ui.add_stopped"), Some(Some("1".to_owned())));
    let journal = t.host.changes();
    let run: Vec<_> = journal.iter().filter(|(k, _)| k.starts_with("run.")).cloned().collect();
    assert_eq!(run, [("run.finished_enabled".to_owned(), Some("0".to_owned()))], "{journal:?}");
    // no starter here: the mock's torrents come and go without this server running anything
    std::thread::sleep(Duration::from_millis(400));
    assert!(!t.web.run_program_enabled() && !t.web.run_program_armed());
}

/// The download order flags, Copy Magnet Link and Export .torrent (D72, D73) work on the
/// host's engine: the flags are the engine's own (nothing for the host to store), the
/// `.torrent` comes through the host's alert batches.
#[test]
fn download_order_magnets_and_export_on_the_hosts_engine() {
    let t = Harness::start("order-export", Prefs::default(), Some(PASS));
    let sid = t.login();
    let hashes = t.hashes(&sid);
    let a = &hashes[0];
    let flag = |x: &Json, k: &str| x.get(k).and_then(Json::as_bool).unwrap_or(false);
    let r = t.pa(&sid, "/pa/torrents/sequential", &format!(r#"{{"ids":["{a}"],"on":true}}"#));
    assert_eq!(r.status, 204, "{}", r.text());
    t.wait_for(&sid, a, "seq_dl", |x| flag(x, "seq_dl"));
    let r = t.post(&sid, "/api/v2/torrents/toggleFirstLastPiecePrio", &format!("hashes={a}"));
    assert_eq!(r.status, 200, "{}", r.text());
    t.wait_for(&sid, a, "f_l_piece_prio", |x| flag(x, "f_l_piece_prio") && flag(x, "seq_dl"));
    let p = t.get(&sid, &format!("/pa/torrents/properties?ids={a}")).json();
    let field = |k: &str| s(p.get("fields").and_then(|f| f.get(k))).to_owned();
    assert_eq!((field("sequential"), field("first_last")), ("on".to_owned(), "on".to_owned()));
    assert!(!t.host.changes().iter().any(|(k, _)| k.starts_with("torrent.")), "{:?}", t.host.changes());

    let name =
        s(first(&t.get(&sid, &format!("/api/v2/torrents/info?hashes={a}")).json()).get("name")).to_owned();
    let r = t.get(&sid, &format!("/pa/torrents/export?id={a}"));
    assert_eq!(r.status, 200, "{}", r.text());
    assert_eq!(r.header("content-type"), Some("application/x-bittorrent"));
    assert!(r.header("content-disposition").is_some_and(|v| v.starts_with("attachment; filename=\"")));
    let ti = rookparcel_core::metainfo::TorrentInfo::from_bytes(&r.body).unwrap();
    assert_eq!(ti.name(), name);
    let r = t.get(&sid, &format!("/api/v2/torrents/export?hash={a}"));
    assert_eq!(r.status, 200, "{}", r.text());

    let Json::Arr(links) = t.get(&sid, &format!("/pa/torrents/magnet?ids={a}")).json() else { panic!() };
    assert!(
        s(links[0].get("magnet")).starts_with(&format!("magnet:?xt=urn:btih:{a}")),
        "{}",
        links[0].to_json()
    );
}

/// The IP filter's list from an address (D75) is the host's own, as its tracker list is: the
/// page shows neither the box nor the address nor Update Now (the file greys all the same
/// while the host takes the list from an address), the address is never sent, a browser changes
/// neither, even with the password, and there is no second list here to update. "Do not download files named"
/// (D74) is the host's too, and a browser changes it as the host's other options.
#[test]
fn the_ip_filter_address_and_the_excluded_names_are_the_hosts() {
    const URL: &str = "https://lists.example/level1.gz";
    let mut options = Prefs::default();
    options.set_bool("ipfilter.enable", true);
    options.set_bool("ipfilter.from_url", true);
    options.set("ipfilter.url", URL);
    options.set_bool("files.exclude", true);
    options.set("files.exclude_names", "*.lnk; Thumbs.db");
    let t = Harness::start("ipfilter-exclude", options, Some(PASS));
    let sid = t.login();
    let m = t.get(&sid, "/pa/prefs").json();
    let Some(Json::Arr(pages)) = m.get("pages") else { panic!("{}", m.to_json()) };
    let bt = pages.iter().find(|p| s(p.get("id")) == "bittorrent").unwrap().to_json();
    assert!(
        bt.contains(
            r#""f":"ipfilter.path","enabled_by":"ipfilter.enable","disabled_by":"ipfilter.from_url""#
        ),
        "{bt}"
    );
    for part in
        [r#""f":"ipfilter.from_url""#, r#""f":"ipfilter.url""#, "update_ipfilter", r#""status":"ipfilter""#]
    {
        assert!(!bt.contains(part), "{part}: {bt}");
    }
    let value = |m: &Json, id: &str| m.get("fields").unwrap().get(id).unwrap().get("value").cloned().unwrap();
    // the host's address never reaches a browser (it may carry a subscription's credentials)
    assert_eq!(
        (value(&m, "ipfilter.from_url"), value(&m, "ipfilter.url")),
        (Json::Bool(true), Json::from(""))
    );
    assert!(!m.to_json().contains("lists.example"), "{}", m.to_json());
    assert_eq!(
        (value(&m, "files.exclude"), value(&m, "files.exclude_names")),
        (Json::Bool(true), Json::from("*.lnk; Thumbs.db"))
    );
    let ui = pages.iter().find(|p| s(p.get("id")) == "ui").unwrap().to_json();
    assert!(ui.contains(r#""f":"files.exclude_names","enabled_by":"files.exclude""#), "{ui}");
    assert_eq!(s(m.get("ipfilter_status")), "");

    // the address and its box: refused, with the password too
    for body in [
        format!(r#"{{"ipfilter.url":"https://evil.example/x","webui.current_password":"{PASS}"}}"#),
        format!(r#"{{"ipfilter.from_url":false,"webui.current_password":"{PASS}"}}"#),
        r#"{"ipfilter.from_url":false}"#.to_owned(),
    ] {
        let r = t.pa(&sid, "/pa/prefs", &body);
        assert_eq!(r.status, 400, "{body}: {}", r.text());
        assert!(
            s(r.json().get("error")).contains(": the IP filter's list address is set in the desktop client"),
            "{body}: {}",
            r.text()
        );
    }
    assert_eq!(t.pa(&sid, "/pa/prefs/ipfilter/update", "{}").status, 409);
    assert_eq!(s(t.get(&sid, "/pa/prefs/ipfilter").json().get("status")), "");

    // the excluded names go to the host as its keys, kept tidy; the host's address stays
    t.host.clear();
    let r = t.pa(&sid, "/pa/prefs", r#"{"files.exclude_names":"*.nfo|Thumbs.db\n","ipfilter.enable":false}"#);
    assert_eq!(r.status, 204, "{}", r.text());
    assert_eq!(t.host.value_of("files.exclude_names"), Some(Some("*.nfo; Thumbs.db".to_owned())));
    assert_eq!(t.host.value_of("ipfilter.enable"), Some(Some("0".to_owned())));
    for key in ["ipfilter.url", "ipfilter.from_url", "files.exclude"] {
        assert_eq!(t.host.value_of(key), None, "{key}: {:?}", t.host.changes());
    }
    let set = format!("json={}", "%7B%22excluded_file_names_enabled%22%3Afalse%7D");
    assert_eq!(t.post(&sid, "/api/v2/app/setPreferences", &set).status, 200);
    assert_eq!(t.host.value_of("files.exclude"), Some(Some("0".to_owned())));
    // the host's own change comes back to the pages
    t.web.options_changed(&[
        ("files.exclude_names".to_owned(), Some("*.iso".to_owned())),
        ("ipfilter.url".to_owned(), Some("https://lists.example/other.gz".to_owned())),
    ]);
    let m = t.get(&sid, "/pa/prefs").json();
    assert_eq!(value(&m, "files.exclude_names"), Json::from("*.iso"));
    assert_eq!(value(&m, "ipfilter.url"), Json::from(""));
    assert!(!m.to_json().contains("lists.example"), "{}", m.to_json());
    let p = t.get(&sid, "/api/v2/app/preferences").json();
    assert_eq!(
        (p.get("excluded_file_names_enabled"), s(p.get("excluded_file_names"))),
        (Some(&Json::Bool(false)), "*.iso")
    );
}

/// The trackers added to new downloads (D66) are the host's own list, read by no session: the
/// native Preferences and the qBittorrent API send neither the list nor its address (whether
/// they are on is no secret), at the start or after the host changes them. nox's own Web UI
/// shows its list (`tests/webui.rs`, `the_tracker_list_changes_only_with_the_current_password`).
#[test]
fn the_hosts_tracker_list_is_read_by_no_session() {
    const TRACKER: &str = "udp://host-only.example:1/announce";
    const URL: &str = "https://host-list.example/trackers.txt";
    let mut options = Prefs::default();
    options.set_bool("trackers.append", true);
    options.set("trackers.list", TRACKER);
    options.set_bool("trackers.from_url", true);
    options.set("trackers.url", URL);
    let t = Harness::start("tracker-list", options, Some(PASS));
    let sid = t.login();
    let check = |when: &str| {
        let m = t.get(&sid, "/pa/prefs").json();
        let value = |id: &str| m.get("fields").unwrap().get(id).unwrap().get("value").cloned().unwrap();
        assert_eq!(
            (
                value("trackers.append"),
                value("trackers.list"),
                value("trackers.from_url"),
                value("trackers.url")
            ),
            (Json::Bool(true), Json::from(""), Json::Bool(true), Json::from("")),
            "{when}"
        );
        let p = t.get(&sid, "/api/v2/app/preferences").json();
        assert_eq!(
            (p.get("add_trackers_enabled"), s(p.get("add_trackers"))),
            (Some(&Json::Bool(true)), ""),
            "{when}"
        );
        for text in [m.to_json(), p.to_json()] {
            assert!(
                !text.contains("host-only.example") && !text.contains("host-list.example"),
                "{when}: {text}"
            );
        }
    };
    check("at the start");
    t.web.options_changed(&[
        ("trackers.list".to_owned(), Some("udp://host-only.example:2/announce".to_owned())),
        ("trackers.url".to_owned(), Some("https://host-list.example/other.txt".to_owned())),
    ]);
    check("after the host's change");
}

/// When This Download Completes (D117): the page's choice and the countdown's Cancel wait for
/// the window, which is told nothing it does not allow, and its answer reaches the page.
#[test]
fn auto_shutdown_is_the_windows_own() {
    use rookparcel_frontend::auto_shutdown::Action;
    use rookparcel_nox::webui::{AutoShutdownRequest, AutoShutdownState};
    let t = Harness::start("when-done", Prefs::default(), Some(PASS));
    let sid = t.login();
    let hashes = t.hashes(&sid);
    let choose = |ids: &str, action: &str| {
        t.pa(&sid, "/pa/torrents/when-done", &format!(r#"{{"ids":[{ids}],"action":"{action}"}}"#)).status
    };
    let one = format!("\"{}\"", hashes[0]);
    // nothing is allowed until the window says so
    assert_eq!(choose(&one, "quit"), 409);
    t.web.set_auto_shutdown(AutoShutdownState { can: vec![Action::Quit], ..Default::default() });
    assert_eq!(choose(&one, "shutdown"), 409);
    assert_eq!(choose(&one, "explode"), 400);
    assert_eq!(choose(&format!("{one},\"{}\"", hashes[1]), "quit"), 400);
    assert_eq!(t.web.take_auto_shutdown(), []);
    assert_eq!(choose(&one, "quit"), 204);
    let asked = t.web.take_auto_shutdown();
    let [AutoShutdownRequest::Choose(id, Some(Action::Quit))] = asked[..] else { panic!("{asked:?}") };
    assert_eq!(choose(&one, ""), 204);
    assert_eq!(t.pa(&sid, "/pa/session/auto-shutdown/cancel", "{}").status, 204);
    assert_eq!(
        t.web.take_auto_shutdown(),
        [AutoShutdownRequest::Choose(id, None), AutoShutdownRequest::Cancel]
    );
    assert!(!t.host.shutdown.load(Ordering::SeqCst));
}
