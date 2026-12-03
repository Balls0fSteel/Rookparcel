//! Connections that wait for the other side do not keep the engine busy (issue #9).
//!
//! mio on Windows re-arms a socket's whole registered interest after every call that returns
//! `WouldBlock`, and a connected TCP socket is nearly always writable: a web seed or tracker
//! connection registered `WRITABLE` while it waited for the server's reply woke the engine at
//! once, round after round, until the reply came or the request timed out (one core at 100 %,
//! several hundred thousand "I/O other" operations a second in Task Manager). A web seed and an
//! HTTP tracker on a loopback server that reads the requests and never answers, and the SOCKS5
//! UDP associate's control connection (which stays open as long as the associate, so it spun
//! without end), must leave the process's I/O operation count nearly still. In a test binary of
//! their own and one at a time, so no other test's sockets count.

#![cfg(windows)]

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rookparcel_core::bencode::Entry;
use rookparcel_core::crypto::Sha1;
use rookparcel_core::{AddTorrentParams, ProxyType, Session, SessionParams, Settings, TorrentSource};

const PIECE: usize = 32 * 1024;

/// The tests run one at a time: each counts the whole process's operations.
static ALONE: Mutex<()> = Mutex::new(());

/// Settings with nothing else making traffic.
fn quiet() -> Settings {
    Settings {
        listen_interfaces: "127.0.0.1:0".into(),
        enable_dht: false,
        enable_lsd: false,
        enable_upnp: false,
        enable_natpmp: false,
        enable_outgoing_utp: false,
        enable_incoming_utp: false,
        ..Settings::default()
    }
}

/// Waits until `count` reaches `n`, then a little more for the session to settle.
fn wait_for(count: &AtomicUsize, n: usize, what: &str) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while count.load(Ordering::SeqCst) < n {
        assert!(Instant::now() < deadline, "{what}");
        std::thread::sleep(Duration::from_millis(20));
    }
    std::thread::sleep(Duration::from_millis(300));
}

/// The process's "I/O other" operations over one second.
fn operations_in_a_second() -> u64 {
    let before = other_operations();
    std::thread::sleep(Duration::from_secs(1));
    other_operations() - before
}

/// The process's I/O operations other than reads and writes (Task Manager's "I/O other").
fn other_operations() -> u64 {
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessIoCounters, IO_COUNTERS};
    // SAFETY: a valid out pointer; the pseudo handle needs no closing
    unsafe {
        let mut c: IO_COUNTERS = std::mem::zeroed();
        assert!(GetProcessIoCounters(GetCurrentProcess(), &mut c) != 0);
        c.OtherOperationCount
    }
}

/// Accepts connections and reads what they send, never answering. Counts the connections
/// that sent something.
fn silent_server() -> (u16, Arc<AtomicUsize>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let asked = Arc::new(AtomicUsize::new(0));
    let counter = asked.clone();
    std::thread::spawn(move || {
        for c in l.incoming() {
            let Ok(mut c) = c else { return };
            let counter = counter.clone();
            std::thread::spawn(move || {
                let mut buf = [0u8; 4096];
                let mut counted = false;
                while let Ok(n) = c.read(&mut buf) {
                    if n == 0 {
                        break;
                    }
                    if !counted {
                        counted = true;
                        counter.fetch_add(1, Ordering::SeqCst);
                    }
                }
            });
        }
    });
    (port, asked)
}

fn torrent(announce: &str, web_seed: &str) -> Vec<u8> {
    let data = vec![7u8; 4 * PIECE];
    let mut pieces = Vec::new();
    for c in data.chunks(PIECE) {
        pieces.extend_from_slice(&Sha1::digest(c).0);
    }
    let mut info = Entry::new_dict();
    *info.key("length") = Entry::Int(data.len() as i64);
    *info.key("name") = Entry::Bytes(b"waiting.bin".to_vec());
    *info.key("piece length") = Entry::Int(PIECE as i64);
    *info.key("pieces") = Entry::Bytes(pieces);
    let mut t = Entry::new_dict();
    *t.key("info") = info;
    *t.key("announce") = Entry::Bytes(announce.as_bytes().to_vec());
    *t.key("url-list") = Entry::List(vec![Entry::Bytes(web_seed.as_bytes().to_vec())]);
    t.bencode()
}

/// A SOCKS5 proxy without a password that grants UDP ASSOCIATE (with a relay that never
/// relays) and then keeps the control connection open. Counts the associates made.
fn socks5_proxy() -> (u16, Arc<AtomicUsize>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let made = Arc::new(AtomicUsize::new(0));
    let counter = made.clone();
    std::thread::spawn(move || {
        for c in l.incoming() {
            let Ok(c) = c else { return };
            let counter = counter.clone();
            std::thread::spawn(move || {
                let _ = associate(c, &counter);
            });
        }
    });
    (port, made)
}

fn associate(mut c: TcpStream, made: &AtomicUsize) -> std::io::Result<()> {
    let mut head = [0u8; 2];
    c.read_exact(&mut head)?;
    let mut methods = vec![0u8; head[1] as usize];
    c.read_exact(&mut methods)?;
    c.write_all(&[5, 0])?;
    let mut req = [0u8; 4];
    c.read_exact(&mut req)?;
    let rest = match req[3] {
        1 => 6,
        4 => 18,
        _ => return Ok(()),
    };
    c.read_exact(&mut vec![0u8; rest])?;
    if req[1] != 3 {
        return c.write_all(&[5, 7, 0, 1, 0, 0, 0, 0, 0, 0]);
    }
    let relay = UdpSocket::bind("127.0.0.1:0")?;
    let mut reply = vec![5, 0, 0, 1, 127, 0, 0, 1];
    reply.extend_from_slice(&relay.local_addr()?.port().to_be_bytes());
    c.write_all(&reply)?;
    made.fetch_add(1, Ordering::SeqCst);
    let mut buf = [0u8; 512];
    while c.read(&mut buf)? > 0 {}
    drop(relay);
    Ok(())
}

#[test]
fn waiting_web_seed_and_tracker_leave_the_engine_idle() {
    let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
    let (port, asked) = silent_server();
    let dir = std::env::temp_dir().join(format!("rookparcel-idle-wait-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let s =
        Session::start(SessionParams { settings: quiet(), ..Default::default() }).expect("session starts");
    let h = s.handle();
    let t = torrent(
        &format!("http://127.0.0.1:{port}/announce"),
        &format!("http://127.0.0.1:{port}/waiting.bin"),
    );
    h.add_torrent(AddTorrentParams::new(TorrentSource::TorrentFile(t), dir.to_string_lossy()));

    // the announce and the web seed's request are out; both wait for an answer
    wait_for(&asked, 2, "the tracker and the web seed did not both send a request");
    let ops = operations_in_a_second();
    s.shutdown();
    let _ = std::fs::remove_dir_all(&dir);
    // spinning, this was several hundred thousand; waiting, the session ticks make a few dozen
    assert!(ops < 5_000, "{ops} I/O operations in a second while two connections waited");
}

#[test]
fn the_socks5_udp_associate_leaves_the_engine_idle() {
    let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
    let (port, made) = socks5_proxy();
    // uTP on: the associate is made for it (and the DHT) as soon as the session starts
    let settings = Settings {
        proxy_type: ProxyType::Socks5,
        proxy_hostname: "127.0.0.1".into(),
        proxy_port: port,
        enable_outgoing_utp: true,
        enable_incoming_utp: true,
        ..quiet()
    };
    let s = Session::start(SessionParams { settings, ..Default::default() }).expect("session starts");
    wait_for(&made, 1, "no UDP associate was made");
    let ops = operations_in_a_second();
    s.shutdown();
    // spinning, this never stopped while the associate was up
    assert!(ops < 5_000, "{ops} I/O operations in a second with the UDP associate up");
}
