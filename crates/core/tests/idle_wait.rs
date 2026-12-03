//! Connections that wait for the other side do not keep the engine busy (issue #9).
//!
//! mio on Windows re-arms a socket's whole registered interest after every call that returns
//! `WouldBlock`, and a connected TCP socket is nearly always writable: a web seed or tracker
//! connection registered `WRITABLE` while it waited for the server's reply woke the engine at
//! once, round after round, until the reply came or the request timed out (one core at 100 %,
//! several hundred thousand "I/O other" operations a second in Task Manager). A web seed and an
//! HTTP tracker on a loopback server that reads the requests and never answers must leave the
//! process's I/O operation count nearly still. Alone in its own test binary, so no other test's
//! sockets count.

#![cfg(windows)]

use std::io::Read;
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use rookparcel_core::bencode::Entry;
use rookparcel_core::crypto::Sha1;
use rookparcel_core::{AddTorrentParams, Session, SessionParams, Settings, TorrentSource};

const PIECE: usize = 32 * 1024;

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

#[test]
fn waiting_web_seed_and_tracker_leave_the_engine_idle() {
    let (port, asked) = silent_server();
    let dir = std::env::temp_dir().join(format!("rookparcel-idle-wait-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let settings = Settings {
        listen_interfaces: "127.0.0.1:0".into(),
        enable_dht: false,
        enable_lsd: false,
        enable_upnp: false,
        enable_natpmp: false,
        enable_outgoing_utp: false,
        enable_incoming_utp: false,
        ..Settings::default()
    };
    let s = Session::start(SessionParams { settings, ..Default::default() }).expect("session starts");
    let h = s.handle();
    let t = torrent(
        &format!("http://127.0.0.1:{port}/announce"),
        &format!("http://127.0.0.1:{port}/waiting.bin"),
    );
    h.add_torrent(AddTorrentParams::new(TorrentSource::TorrentFile(t), dir.to_string_lossy()));

    // the announce and the web seed's request are out; both wait for an answer
    let deadline = Instant::now() + Duration::from_secs(20);
    while asked.load(Ordering::SeqCst) < 2 {
        assert!(Instant::now() < deadline, "the tracker and the web seed did not both send a request");
        std::thread::sleep(Duration::from_millis(20));
    }
    std::thread::sleep(Duration::from_millis(300));

    let before = other_operations();
    std::thread::sleep(Duration::from_secs(1));
    let ops = other_operations() - before;
    s.shutdown();
    let _ = std::fs::remove_dir_all(&dir);
    // spinning, this was several hundred thousand; waiting, the session ticks make a few dozen
    assert!(ops < 5_000, "{ops} I/O operations in a second while two connections waited");
}
