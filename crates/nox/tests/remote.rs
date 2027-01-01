//! Remote sessions against the Web UI over loopback (`GET /pa/remote`): a client session
//! driving the nox's engine (add, the status updates from the cache, a detail request, pause,
//! remove), a second client getting the whole list, settings taking the Preferences path, the
//! login and ban, and the same over HTTPS with a pinned certificate.

use std::cell::RefCell;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use rookparcel_core::remote::{self, ConnectError, Target};
use rookparcel_core::tls::Verify;
use rookparcel_core::{
    AddTorrentParams, Alert, RemoveFlags, Session, SessionHandle, SessionParams, Settings, TorrentFlags,
    TorrentId, TorrentSource, TorrentStatus,
};
use rookparcel_nox::webui::https::Certificate;
use rookparcel_nox::webui::{Config, WebUi};

const PASS: &str = "s3cret-pass";
const TIMEOUT: Duration = Duration::from_secs(10);

struct Nox {
    web: Arc<WebUi>,
    stop: Arc<AtomicBool>,
    pump: Option<JoinHandle<()>>,
    _session: Session,
    dir: PathBuf,
}

impl Drop for Nox {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(p) = self.pump.take() {
            let _ = p.join();
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn settings() -> Settings {
    Settings {
        listen_interfaces: "127.0.0.1:0".into(),
        tick_interval: 100,
        enable_dht: false,
        enable_lsd: false,
        enable_upnp: false,
        enable_natpmp: false,
        ..Settings::default()
    }
}

/// A nox: the engine, the Web UI, and the main loop's alert pump.
fn nox(name: &str, https: bool) -> Nox {
    nox_with(name, https, false)
}

/// `save_root`: `--webui-save-root` set to the download folder.
fn nox_with(name: &str, https: bool, save_root: bool) -> Nox {
    let dir = std::env::temp_dir().join(format!("rookparcel-remote-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let session =
        Session::start(SessionParams { settings: settings(), state_dir: None, ..Default::default() })
            .unwrap();
    let h = session.handle();
    let mut c = Config::new("127.0.0.1:0".parse().unwrap(), settings(), dir.join("dl").to_string_lossy());
    c.password = Some(PASS.into());
    c.state_dir = Some(dir.join("state"));
    c.pbkdf2_iterations = 2;
    if save_root {
        std::fs::create_dir_all(dir.join("dl")).unwrap();
        c.save_roots = vec![dir.join("dl")];
    }
    if https {
        c.https = Some(Certificate::Generated { dir: None, names: vec!["localhost".into()] });
    }
    let web = Arc::new(WebUi::start(h.clone(), c).unwrap());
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
    Nox { web, stop, pump: Some(pump), _session: session, dir }
}

fn target(addr: SocketAddr, tls: Option<Verify>, password: &str) -> Target {
    Target {
        host: "127.0.0.1".into(),
        port: addr.port(),
        tls,
        username: "admin".into(),
        password: password.into(),
        allow_plaintext: false,
    }
}

/// A remote client, and the latest status of every torrent it was sent, kept as a GUI's model
/// keeps it: an update that arrives while a test waits for something else is not lost.
struct Client {
    h: SessionHandle,
    seen: RefCell<HashMap<TorrentId, TorrentStatus>>,
}

impl std::ops::Deref for Client {
    type Target = SessionHandle;
    fn deref(&self) -> &SessionHandle {
        &self.h
    }
}

impl Client {
    fn new(h: SessionHandle) -> Client {
        Client { h, seen: RefCell::new(HashMap::new()) }
    }

    /// Pops the alerts until `f` finds what it wants, asking for status updates as it goes.
    fn wait_for<T>(&self, mut f: impl FnMut(&Alert) -> Option<T>) -> T {
        let deadline = Instant::now() + Duration::from_secs(20);
        let mut alerts = Vec::new();
        while Instant::now() < deadline {
            self.h.post_torrent_updates();
            std::thread::sleep(Duration::from_millis(30));
            self.h.pop_alerts(&mut alerts);
            for a in &alerts {
                if let Alert::StateUpdate(v) = a {
                    self.seen.borrow_mut().extend(v.iter().map(|s| (s.id, s.clone())));
                }
            }
            if let Some(t) = alerts.iter().find_map(&mut f) {
                return t;
            }
        }
        panic!("timed out");
    }

    /// The torrent's status once `f` holds for it.
    fn status_of(&self, id: TorrentId, f: impl Fn(&TorrentStatus) -> bool) -> TorrentStatus {
        let check = || self.seen.borrow().get(&id).filter(|s| f(s)).cloned();
        if let Some(s) = check() {
            return s;
        }
        self.wait_for(|_| check())
    }
}

fn magnet(byte: u8, name: &str) -> AddTorrentParams {
    let uri = format!("magnet:?xt=urn:btih:{}&dn={name}", format!("{byte:02x}").repeat(20));
    AddTorrentParams::new(TorrentSource::Magnet(uri), "")
}

/// `GET path` with the session cookie of a fresh login; the body.
fn shim_get(addr: SocketAddr, path: &str) -> String {
    let req = |r: String| {
        let mut s = TcpStream::connect(addr).unwrap();
        s.write_all(r.as_bytes()).unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        out
    };
    let form = format!("username=admin&password={PASS}");
    let login = req(format!(
        "POST /api/v2/auth/login HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\
         Content-Type: application/x-www-form-urlencoded\r\nContent-Length: {}\r\n\r\n{form}",
        form.len()
    ));
    let sid = login.split("SID=").nth(1).unwrap().split(';').next().unwrap().to_owned();
    let r =
        req(format!("GET {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\nCookie: SID={sid}\r\n\r\n"));
    r.split("\r\n\r\n").nth(1).unwrap_or_default().to_owned()
}

/// Protocol 29 carries the file selection even if both files share the same piece.
#[test]
fn remote_selected_size_tracks_priorities() {
    use rookparcel_core::{DownloadPriority, FileSizes};
    let n = nox("selection", false);
    let (client, hello) = remote::connect(&target(n.web.local_addr(), None, PASS), TIMEOUT).unwrap();
    let h = Client::new(client.handle());
    let bytes = b"d4:infod5:filesld6:lengthi8e4:pathl1:aeed6:lengthi3e4:pathl1:beee\
                  4:name4:test12:piece lengthi16384e6:pieces20:abcdefghijklmnopqrstee";
    let mut p = AddTorrentParams::new(TorrentSource::TorrentFile(bytes.to_vec()), hello.save_path);
    p.flags = TorrentFlags::PAUSED;
    p.file_priorities = vec![DownloadPriority::NORMAL, DownloadPriority::DONT_DOWNLOAD];
    h.add_torrent(p);
    let id = h.wait_for(|a| match a {
        Alert::TorrentAdded { id, .. } => Some(*id),
        Alert::AddTorrentFailed { error, .. } => panic!("{error}"),
        _ => None,
    });
    let check = |selected| {
        let st = h.status_of(id, |s| s.file_sizes == Some(FileSizes { total: 11, selected }));
        assert_eq!(st.total_wanted, 11);
    };
    check(8);
    h.torrent(id).set_file_priority(1, DownloadPriority::TOP);
    check(11);
    client.shutdown();
}

#[test]
fn a_remote_session_drives_the_nox() {
    let n = nox("drive", false);
    let addr = n.web.local_addr();
    let (client, hello) = remote::connect(&target(addr, None, PASS), TIMEOUT).unwrap();
    assert_eq!(hello.server_version, rookparcel_core::VERSION);
    assert!(hello.save_path.ends_with("dl"), "{}", hello.save_path);
    assert_eq!(hello.settings.listen_interfaces, "127.0.0.1:0");
    // a first start has seen this version's features (D105)
    assert_eq!(hello.whats_new_seen, rookparcel_frontend::whats_new::current());
    let h = Client::new(client.handle());

    // an add goes to the engine; its alert comes back through the fan-out, the status from
    // the cache
    let mut p = magnet(0xa1, "first");
    p.save_path = hello.save_path.clone();
    h.add_torrent(p);
    let id = h.wait_for(|a| match a {
        Alert::TorrentAdded { id, name, .. } if name == "first" => Some(*id),
        _ => None,
    });
    let st = h.status_of(id, |_| true);
    assert_eq!(st.name, "first");
    // a detail request is answered by the engine
    h.torrent(id).post_trackers();
    h.wait_for(|a| matches!(a, Alert::TrackerList { id: x, .. } if *x == id).then_some(()));
    // pause: the next update shows it
    h.torrent(id).unset_flags(TorrentFlags::AUTO_MANAGED);
    h.torrent(id).pause();
    h.status_of(id, |s| s.flags.contains(TorrentFlags::PAUSED));
    // only what changed comes again: an idle update leaves the paused torrent out
    std::thread::sleep(Duration::from_millis(500));
    let mut alerts = Vec::new();
    h.pop_alerts(&mut alerts);
    h.post_torrent_updates();
    let quiet = h.wait_for(|a| match a {
        Alert::StateUpdate(v) => Some(v.len()),
        _ => None,
    });
    assert!(quiet <= 1, "{quiet} torrents in an idle update");

    // a second client gets the whole list at once
    let (other, _) = remote::connect(&target(addr, None, PASS), TIMEOUT).unwrap();
    let o = Client::new(other.handle());
    o.status_of(id, |_| true);

    // settings take the Preferences path: applied and visible to the Web UI
    let mut s = hello.settings.clone();
    s.active_downloads = 7;
    // D77 (protocol 20): the new setting crosses the wire and reaches the shim
    assert!(!s.append_incomplete_ext);
    s.append_incomplete_ext = true;
    h.apply_settings(s);
    let deadline = Instant::now() + TIMEOUT;
    loop {
        let prefs = shim_get(addr, "/api/v2/app/preferences");
        if prefs.contains("\"max_active_downloads\":7") && prefs.contains("\"incomplete_files_ext\":true") {
            break;
        }
        assert!(Instant::now() < deadline, "{prefs}");
        std::thread::sleep(Duration::from_millis(50));
    }

    // removal reaches both clients
    h.remove_torrent(id, RemoveFlags::empty());
    for c in [&h, &o] {
        c.wait_for(|a| matches!(a, Alert::TorrentRemoved { id: x, .. } if *x == id).then_some(()));
    }
    drop(other);
    client.shutdown();
}

/// What's New (D105) is the server's to keep: the hello says what its user has seen, and a
/// remote window that showed it says so, never lowering it.
#[test]
fn a_remote_window_answers_whats_new_for_the_server() {
    let n = nox("whats-new", false);
    let addr = n.web.local_addr();
    let (client, hello) = remote::connect(&target(addr, None, PASS), TIMEOUT).unwrap();
    assert_eq!(hello.whats_new_seen, rookparcel_frontend::whats_new::current());
    let file = n.dir.join("state").join(rookparcel_nox::webui::STATE_FILE);
    client.handle().whats_new_seen("99.1.0");
    let deadline = Instant::now() + TIMEOUT;
    while !std::fs::read_to_string(&file).unwrap_or_default().contains(r#""ui.whats_new_seen":"99.1.0""#) {
        assert!(Instant::now() < deadline, "not stored");
        std::thread::sleep(Duration::from_millis(50));
    }
    // an older client's answer leaves it
    client.handle().whats_new_seen("1.0.0");
    let (again, hello) = remote::connect(&target(addr, None, PASS), TIMEOUT).unwrap();
    assert_eq!(hello.whats_new_seen, "99.1.0");
    drop(again);
    client.shutdown();
}

/// `--webui-save-root` binds a remote session too: an add or a move naming a path outside the
/// roots is answered with the failure alert and never reaches the engine.
#[test]
fn the_save_roots_bind_remote_sessions() {
    let n = nox_with("save-roots", false, true);
    let addr = n.web.local_addr();
    let (client, hello) = remote::connect(&target(addr, None, PASS), TIMEOUT).unwrap();
    let h = Client::new(client.handle());
    let outside = n.dir.join("elsewhere").to_string_lossy().into_owned();
    let mut p = magnet(0xb1, "outside");
    p.save_path = outside.clone();
    h.add_torrent(p);
    let error = h.wait_for(|a| match a {
        Alert::AddTorrentFailed { name, error, .. } if name == "outside" => Some(error.to_string()),
        _ => None,
    });
    assert!(error.contains("outside the folders"), "{error}");
    // inside the root: added; a move outside is refused and the save path stays
    let mut p = magnet(0xb2, "inside");
    p.save_path = hello.save_path.clone();
    h.add_torrent(p);
    let id = h.wait_for(|a| match a {
        Alert::TorrentAdded { id, name, .. } if name == "inside" => Some(*id),
        _ => None,
    });
    h.torrent(id).move_storage(outside.clone(), rookparcel_core::MoveFlags::default());
    let (file, error) = h.wait_for(|a| match a {
        Alert::StorageMovedFailed { id: x, file, error, .. } if *x == id => {
            Some((file.clone(), error.to_string()))
        }
        _ => None,
    });
    assert_eq!(file, outside);
    assert!(error.contains("outside the folders"), "{error}");
    // the engine never saw the move: the shim shows the torrent where it was added
    let info = shim_get(addr, "/api/v2/torrents/info");
    assert!(info.contains("\"save_path\":") && !info.contains("elsewhere"), "{info}");
    client.shutdown();
}

/// Bug hunt 2026-11-21, 2: a remote session cannot leave the save roots by the names it sends
/// either. An add from resume data (its own save path and mapped files) and an add whose
/// `renamed_files` leave the save folder are refused with `AddTorrentFailed`, a rename out of it
/// with `FileRenameFailed`; the engine never sees them.
#[test]
fn file_names_from_remote_sessions_stay_in_the_save_roots() {
    let n = nox_with("names", false, true);
    let addr = n.web.local_addr();
    let (client, hello) = remote::connect(&target(addr, None, PASS), TIMEOUT).unwrap();
    let h = Client::new(client.handle());
    let failed = |name: &'static str| {
        h.wait_for(move |a| match a {
            Alert::AddTorrentFailed { name: x, error, .. } if x == name => Some(error.to_string()),
            _ => None,
        })
    };

    // resume data names its own save path: refused whatever the add's says
    let mut p = AddTorrentParams::new(TorrentSource::Resume(b"d9:save_path5:/tmp/e".to_vec()), "");
    p.save_path = hello.save_path.clone();
    p.name = Some("resumed".into());
    h.add_torrent(p);
    let error = failed("resumed");
    assert!(error.contains("resume data is not accepted"), "{error}");

    let escape = n.dir.join("elsewhere").join("x").to_string_lossy().into_owned();
    for (name, renamed) in
        [("dotdot", "dotdot/../../../elsewhere/x".to_owned()), ("absolute", escape.clone())]
    {
        let mut p = magnet(0xc1, name);
        p.save_path = hello.save_path.clone();
        p.renamed_files.insert(0, renamed);
        h.add_torrent(p);
        let error = failed(name);
        assert!(error.contains("inside the save folder"), "{name}: {error}");
    }

    // an added torrent's file cannot be renamed out of the folder either
    let mut p = magnet(0xc2, "inside");
    p.save_path = hello.save_path.clone();
    h.add_torrent(p);
    let id = h.wait_for(|a| match a {
        Alert::TorrentAdded { id, name, .. } if name == "inside" => Some(*id),
        _ => None,
    });
    for bad in ["../../elsewhere/x".to_owned(), escape] {
        h.torrent(id).rename_file(0, bad.clone());
        let error = h.wait_for(|a| match a {
            Alert::FileRenameFailed { id: x, index: 0, error } if *x == id => Some(error.to_string()),
            _ => None,
        });
        assert!(error.contains("inside the save folder"), "{bad}: {error}");
    }
    // none of the refused adds reached the engine
    let info = shim_get(addr, "/api/v2/torrents/info");
    assert!(info.contains("\"name\":\"inside\""), "{info}");
    for name in ["resumed", "dotdot", "absolute"] {
        assert!(!info.contains(&format!("\"name\":\"{name}\"")), "{name}: {info}");
    }
    assert!(!n.dir.join("elsewhere").exists());
    client.shutdown();
}

#[test]
fn the_login_is_checked_and_failures_count() {
    let n = nox("login", false);
    let addr = n.web.local_addr();
    let e = remote::connect(&target(addr, None, "wrong"), TIMEOUT).err().unwrap();
    assert!(matches!(e, ConnectError::Refused { status: 401, .. }), "{e:?}");
    // the default limit is five failures
    for _ in 0..4 {
        let _ = remote::connect(&target(addr, None, "wrong"), TIMEOUT);
    }
    let e = remote::connect(&target(addr, None, PASS), TIMEOUT).err().unwrap();
    assert!(matches!(e, ConnectError::Refused { status: 403, .. }), "{e:?}");
}

/// A new password set in the Web UI disconnects the remote sessions; the old password no
/// longer connects (SEC-24).
#[test]
fn a_new_password_ends_remote_sessions() {
    let n = nox("password", false);
    let addr = n.web.local_addr();
    let (client, _) = remote::connect(&target(addr, None, PASS), TIMEOUT).unwrap();
    let h = Client::new(client.handle());
    let req = |r: String| {
        let mut s = TcpStream::connect(addr).unwrap();
        s.write_all(r.as_bytes()).unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        out
    };
    let post = |path: &str, cookie: &str, form: &str| {
        req(format!(
            "POST {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n{cookie}\
             Content-Type: application/x-www-form-urlencoded\r\nContent-Length: {}\r\n\r\n{form}",
            form.len()
        ))
    };
    let login = post("/api/v2/auth/login", "", &format!("username=admin&password={PASS}"));
    let sid = login.split("SID=").nth(1).unwrap().split(';').next().unwrap().to_owned();
    let r = post(
        "/api/v2/app/setPreferences",
        &format!("Cookie: SID={sid}\r\n"),
        &format!(
            "json=%7B%22web_ui_password%22%3A%22another-one%22%2C%22web_ui_current_password%22%3A%22{PASS}%22%7D"
        ),
    );
    assert!(r.starts_with("HTTP/1.1 200"), "{r}");
    h.wait_for(|a| matches!(a, Alert::RemoteDisconnected { .. }).then_some(()));
    let e = remote::connect(&target(addr, None, PASS), TIMEOUT).err().unwrap();
    assert!(matches!(e, ConnectError::Refused { status: 401, .. }), "{e:?}");
    let (again, _) = remote::connect(&target(addr, None, "another-one"), TIMEOUT).unwrap();
    again.shutdown();
    client.shutdown();
}

#[test]
fn the_upgrade_is_checked() {
    let n = nox("upgrade", false);
    let addr = n.web.local_addr();
    let ask = |extra: &str| {
        let mut s = TcpStream::connect(addr).unwrap();
        s.set_read_timeout(Some(TIMEOUT)).unwrap();
        let auth = rookparcel_core::util::string::base64encode(format!("admin:{PASS}").as_bytes());
        write!(
            s,
            "GET {} HTTP/1.1\r\nHost: {addr}\r\nAuthorization: Basic {auth}\r\n{extra}\r\n",
            remote::PATH
        )
        .unwrap();
        let mut out = String::new();
        let _ = s.read_to_string(&mut out);
        out.split(' ').nth(1).unwrap_or_default().to_owned()
    };
    let up = format!("Connection: Upgrade\r\nUpgrade: {}\r\n", remote::UPGRADE);
    assert_eq!(ask(""), "400");
    assert_eq!(ask(&up), "426");
    assert_eq!(ask(&format!("{up}{}: 999\r\n", remote::VERSION_HEADER)), "426");
    // a browser page elsewhere cannot open one
    assert_eq!(
        ask(&format!(
            "{up}{}: {}\r\nOrigin: http://evil.example\r\n",
            remote::VERSION_HEADER,
            remote::PROTOCOL
        )),
        "403"
    );
}

#[test]
fn a_remote_session_over_https() {
    let n = nox("https", true);
    let addr = n.web.local_addr();
    let pin = remote::probe_certificate("127.0.0.1", addr.port(), TIMEOUT).unwrap();
    assert_eq!(pin, n.web.https().unwrap().fingerprint);
    // not trusted without the pin
    let e = remote::connect(&target(addr, Some(Verify::System), PASS), TIMEOUT).err().unwrap();
    assert!(matches!(e, ConnectError::Io(_)), "{e:?}");
    let (client, _) = remote::connect(&target(addr, Some(Verify::Pinned(pin)), PASS), TIMEOUT).unwrap();
    let h = Client::new(client.handle());
    h.add_torrent(magnet(0xb2, "over-tls"));
    let id = h.wait_for(|a| match a {
        Alert::TorrentAdded { id, name, .. } if name == "over-tls" => Some(*id),
        _ => None,
    });
    h.status_of(id, |_| true);
}

/// `POST /pa/prefs` from this computer as the page sends it, logged in with the password.
fn pa_prefs(addr: SocketAddr, body: &str) -> String {
    let req = |r: String| {
        let mut s = TcpStream::connect(addr).unwrap();
        s.write_all(r.as_bytes()).unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        out
    };
    let form = format!("username=admin&password={PASS}");
    let login = req(format!(
        "POST /api/v2/auth/login HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\
         Content-Type: application/x-www-form-urlencoded\r\nContent-Length: {}\r\n\r\n{form}",
        form.len()
    ));
    let sid = login.split("SID=").nth(1).unwrap().split(';').next().unwrap().to_owned();
    req(format!(
        "POST /pa/prefs HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\nCookie: SID={sid}\r\n\
         Origin: http://{addr}\r\nX-Requested-With: Rookparcel\r\nContent-Type: application/json\r\n\
         Content-Length: {}\r\n\r\n{body}",
        body.len()
    ))
}

/// Rule E (D67): a remote GUI cannot change the Run Program lines. Its protocol carries engine
/// commands and the engine's settings; the lines are neither, so `apply_settings` leaves them
/// as they are, on or off.
#[test]
fn a_remote_session_cannot_change_run_program() {
    // a program that does not exist: nothing could start
    const LINE: &str = "/nonexistent/rookparcel-test/none %N";
    // no engine setting is one of them, so `ApplySettings` has no field to carry them in
    assert!(rookparcel_frontend::settings::TABLE.iter().all(|e| !e.name.contains("run")));
    let n = nox("run-program", false);
    let addr = n.web.local_addr();
    let (client, hello) = remote::connect(&target(addr, None, PASS), TIMEOUT).unwrap();
    let h = Client::new(client.handle());
    let apply = |active: i32| {
        let mut s = hello.settings.clone();
        s.active_downloads = active;
        h.apply_settings(s);
        let deadline = Instant::now() + TIMEOUT;
        loop {
            let prefs = shim_get(addr, "/api/v2/app/preferences");
            if prefs.contains(&format!("\"max_active_downloads\":{active}")) {
                return prefs;
            }
            assert!(Instant::now() < deadline, "{prefs}");
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    // off: still off after a remote client's settings
    let prefs = apply(6);
    assert!(prefs.contains(r#""autorun_enabled":false"#), "{prefs}");
    assert!(prefs.contains(r#""autorun_program":"""#), "{prefs}");
    assert!(prefs.contains(r#""autorun_on_torrent_added_enabled":false"#), "{prefs}");
    assert!(!n.web.run_program_enabled());
    // set on this computer with the password: as it was after the next ones
    let body = format!(
        r#"{{"run.finished_enabled":true,"run.finished":"{LINE}","webui.current_password":"{PASS}"}}"#
    );
    let r = pa_prefs(addr, &body);
    assert!(r.starts_with("HTTP/1.1 204"), "{r}");
    let prefs = apply(5);
    assert!(prefs.contains(r#""autorun_enabled":true"#), "{prefs}");
    assert!(prefs.contains(&format!(r#""autorun_program":"{LINE}""#)), "{prefs}");
    assert!(prefs.contains(r#""autorun_on_torrent_added_enabled":false"#), "{prefs}");
    assert!(prefs.contains(r#""autorun_on_torrent_added_program":"""#), "{prefs}");
    assert!(n.web.run_program_enabled());
    client.shutdown();
}

#[test]
fn remote_batch_preview_holds_and_reserves_new_files() {
    use remote::BatchRequest;
    let n = nox_with("batch", false, true);
    let (client, hello) = remote::connect(&target(n.web.local_addr(), None, PASS), TIMEOUT).unwrap();
    let h = Client::new(client.handle());
    let bytes =
        b"d4:infod6:lengthi8e4:name12:Film.mp4.exe12:piece lengthi16384e6:pieces20:abcdefghijklmnopqrstee";
    let request = |commit, save: String| {
        h.batch_request(BatchRequest {
            bytes: bytes.to_vec(),
            commit,
            save,
            start: true,
            label: "Movies".into(),
            ..Default::default()
        })
        .recv_timeout(TIMEOUT)
        .unwrap()
    };
    let preview = request(false, hello.save_path.clone());
    assert!(preview.error.is_empty() && preview.held && !preview.duplicate, "{preview:?}");
    assert_eq!(preview.priorities.len(), 1);
    let refused = request(true, n.dir.join("outside").to_string_lossy().into_owned());
    assert!(refused.error.contains("outside the folders"), "{refused:?}");
    let result = request(true, hello.save_path.clone());
    assert!(result.held && result.error.is_empty() && !result.duplicate, "{result:?}");
    assert!(request(true, hello.save_path).duplicate);
    let id = h.wait_for(|a| match a {
        Alert::TorrentAdded { id, .. } => Some(*id),
        Alert::AddTorrentFailed { error, .. } => panic!("{error}"),
        _ => None,
    });
    h.status_of(id, |s| {
        s.remote_held
            && s.flags.contains(TorrentFlags::PAUSED | TorrentFlags::UPLOAD_MODE)
            && !s.flags.contains(TorrentFlags::AUTO_MANAGED)
    });
    client.shutdown();
}

#[test]
fn desktop_batch_rechecks_competing_adds_and_finishes_the_other_rows() {
    use rookparcel_frontend::{
        add::Setup,
        batch::{Batch, Filter, Status},
        fake_hold::Checks,
        options::GuiOptions,
        prefs::Prefs,
    };
    let n = nox_with("batch-race", false, true);
    let connect = || remote::connect(&target(n.web.local_addr(), None, PASS), TIMEOUT).unwrap();
    let (client, hello) = connect();
    let (other, _) = connect();
    let h = Client::new(client.handle());
    let mut prefs = Prefs::default();
    let gui = GuiOptions::load(&prefs, &hello.save_path);
    let setup = Setup::new(&gui, &prefs, vec![]);
    let paths: Vec<_> = (0..60)
        .map(|i| {
            let name = if i == 17 { "Film.mp4.exe".to_owned() } else { format!("disc-{i}.iso") };
            let path = n.dir.join(format!("{i}.torrent"));
            let data = format!(
                "d4:infod6:lengthi8e4:name{}:{name}12:piece lengthi16384e6:pieces20:abcdefghijklmnopqrstee",
                name.len()
            );
            std::fs::write(&path, data).unwrap();
            path
        })
        .collect();
    let bytes = std::fs::read(&paths[0]).unwrap();
    let mut b = Batch::load(paths.clone(), setup, |_| false, &h, true);
    assert_eq!(b.visible(Filter::Held), [17]);
    assert_eq!(b.selected().len(), 60);
    // The local inputs can change while an individual settings sheet is open.
    std::fs::remove_file(&paths[58]).unwrap();
    std::fs::write(&paths[59], &bytes).unwrap();
    b.edit(58, b.choice(58));
    b.edit(59, b.choice(59));
    assert_eq!(b.rows[58].status, Status::Unreadable);
    assert_eq!(b.rows[59].status, Status::Invalid);
    assert_eq!(b.visible(Filter::Skipped), [58, 59]);
    assert_eq!(b.selected().len(), 58);
    let mut edit = b.choice(17);
    edit.file_priorities[0] = rookparcel_core::DownloadPriority::DONT_DOWNLOAD;
    b.edit(17, edit);
    assert!(b.visible(Filter::Held).is_empty());
    b.reset(17);
    assert_eq!(b.visible(Filter::Held), [17]);
    let mut custom = b.choice(48);
    custom.label = "Archive".into();
    b.edit(48, custom);
    b.defaults.label = "New".into();
    b.defaults.start = false;
    let reply = other
        .handle()
        .batch_request(remote::BatchRequest {
            bytes,
            commit: true,
            label: "Original".into(),
            name: Some("first.iso".into()),
            ..Default::default()
        })
        .recv_timeout(TIMEOUT)
        .unwrap();
    assert!(reply.error.is_empty() && !reply.duplicate);
    let (local, errors) = b.submit(&gui, &mut prefs, &mut Checks::new(), |_| false);
    assert!(local.is_empty());
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(errors[0].starts_with("disc-0.iso"));
    assert_eq!(prefs.get(&format!("torrent.{}.label", b.rows[0].key)), None);
    assert_eq!(prefs.get(&format!("torrent.{}.label", b.rows[1].key)), Some("New"));
    h.wait_for(|_| (h.seen.borrow().len() == 58).then_some(()));
    let seen = h.seen.borrow();
    assert!(seen.values().any(|s| s.name == "first.iso"));
    assert_eq!(seen.values().filter(|s| s.flags.contains(TorrentFlags::UPLOAD_MODE)).count(), 1);
    let info = shim_get(n.web.local_addr(), "/api/v2/torrents/info");
    use rookparcel_nox::webui::json::{self, Json};
    let Json::Arr(rows) = json::parse(&info).unwrap() else { panic!("expected torrent list") };
    assert_eq!(rows.len(), 58);
    for row in rows {
        let expected = match row.get("name").and_then(Json::as_str) {
            Some("first.iso") => "Original",
            Some("disc-48.iso") => "Archive",
            _ => "New",
        };
        assert_eq!(row.get("category").and_then(Json::as_str), Some(expected));
    }
    other.shutdown();
    client.shutdown();
}

/// Cut a real upgraded connection between two groups of commits. The first
/// group must remain on the server and only missing hashes can be retried.
#[test]
fn desktop_batch_reconnect_skips_committed_rows() {
    use rookparcel_frontend::{
        add::Setup,
        batch::{Batch, Filter},
        fake_hold::Checks,
        options::GuiOptions,
        prefs::Prefs,
    };
    use std::io::{BufRead, BufReader};
    use std::net::{Shutdown, TcpListener};
    let n = nox_with("batch-cut", false, true);
    let addr = n.web.local_addr();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let via = listener.local_addr().unwrap();
    let relay = std::thread::spawn(move || {
        let (down, _) = listener.accept().unwrap();
        let mut up = TcpStream::connect(addr).unwrap();
        down.set_read_timeout(Some(TIMEOUT)).unwrap();
        up.set_read_timeout(Some(TIMEOUT)).unwrap();
        let mut replies = up.try_clone().unwrap();
        let mut writer = down.try_clone().unwrap();
        let copy = std::thread::spawn(move || std::io::copy(&mut replies, &mut writer));
        let mut input = BufReader::new(down);
        loop {
            let mut line = Vec::new();
            assert!(input.read_until(b'\n', &mut line).unwrap() > 0);
            up.write_all(&line).unwrap();
            if line == b"\r\n" {
                break;
            }
        }
        let mut calls = 0;
        loop {
            let mut length = [0; 4];
            input.read_exact(&mut length).unwrap();
            let mut body = vec![0; u32::from_be_bytes(length) as usize];
            input.read_exact(&mut body).unwrap();
            if body.starts_with(b"l5:batch") {
                calls += 1;
                // 64 previews and the first 16 submissions got through.
                if calls == 81 {
                    break;
                }
            }
            up.write_all(&length).unwrap();
            up.write_all(&body).unwrap();
        }
        let _ = up.shutdown(Shutdown::Both);
        let _ = input.get_ref().shutdown(Shutdown::Both);
        let _ = copy.join().unwrap();
    });
    let (client, hello) = remote::connect(&target(via, None, PASS), TIMEOUT).unwrap();
    let mut prefs = Prefs::default();
    let gui = GuiOptions::load(&prefs, &hello.save_path);
    let setup = Setup::new(&gui, &prefs, vec![]);
    let paths: Vec<_> = (0..64).map(|i| {
        let path = n.dir.join(format!("{i}.torrent"));
        std::fs::write(&path, format!("d4:infod6:lengthi8e4:name6:{i:02}.iso12:piece lengthi16384e6:pieces20:abcdefghijklmnopqrstee")).unwrap();
        path
    }).collect();
    let mut batch = Batch::load(paths.clone(), setup.clone(), |_| false, &client.handle(), true);
    assert_eq!(batch.selected().len(), 64);
    batch.defaults.start = false;
    let (_, errors) = batch.submit(&gui, &mut prefs, &mut Checks::new(), |_| false);
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(errors[0].contains("Server unavailable (48)"), "{errors:?}");
    relay.join().unwrap();
    client.shutdown();
    let (again, _) = remote::connect(&target(addr, None, PASS), TIMEOUT).unwrap();
    let h = Client::new(again.handle());
    h.wait_for(|_| (h.seen.borrow().len() == 16).then_some(()));
    let mut retry = Batch::load(paths, setup, |_| false, &h, true);
    assert_eq!(retry.visible(Filter::Skipped), (0..16).collect::<Vec<_>>());
    assert_eq!(retry.selected().len(), 48);
    retry.defaults.start = false;
    let (_, errors) = retry.submit(&gui, &mut prefs, &mut Checks::new(), |_| false);
    assert!(errors.is_empty(), "{errors:?}");
    h.wait_for(|_| (h.seen.borrow().len() == 64).then_some(()));
    again.shutdown();
}
