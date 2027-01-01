//! Loopback swarm tests for the real engine: a seeding session and a downloading session on
//! 127.0.0.1, connected directly, through an HTTP tracker and through a UDP tracker; tracker
//! answers that come after a stop, which are not applied to the next run; plus a
//! restart that resumes without rechecking, and one that keeps partly downloaded pieces; magnet
//! links that fetch their metadata from the seed (BEP 9), also when stopped and started later; a
//! trackerless magnet that finds its seed through a third session's DHT, the DHT switched on and
//! off in a running session, a leech that learns
//! about another through the seed's peer exchange (BEP 11), and two sessions that find each
//! other through local service discovery (BEP 14); the MSE/PE policy matrix: forced, enabled
//! and disabled encryption on either side; uTP (BEP 29): the default preference for it,
//! uTP-only sessions, the fall back to TCP when the other end has no uTP, and encryption over
//! uTP; a peer taking back a piece with `lt_donthave` (BEP 54); a torrent made by
//! `create_torrent` (with pad files); a peer banned by smart-ban for a bad block while the seed
//! that sent the rest of the piece is kept; and the IP and port filters: blocked peers are never
//! connected, refused when they connect, and dropped when a new filter blocks them, and blocked
//! trackers are not announced to; a skipped file kept in the part file across a restart and
//! a recheck, then unskipped; a file turned on in a finished download, which connects to the
//! seed it closed again at once and announces again; a sequential download that asks for each file's first and
//! last pieces first; and "Append .!ut to incomplete files" (D77): a download under `.!ut` names
//! that ends with the plain ones, a stop and restart from resume data, µTorrent's `.!ut` and
//! qBittorrent's `.!qB` partial files picked up with the option off and on, the option turned
//! on and off mid-download, names that disagree with the resume data after a crash, a skipped
//! file beside shared pieces, and a move and a removal with suffixed files.

use std::collections::VecDeque;
use std::net::{SocketAddr, TcpListener, UdpSocket};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use rookparcel_core::bencode::Entry;
use rookparcel_core::crypto::Sha1;
use rookparcel_core::{
    AddTorrentParams, Alert, BlockReason, EncLevel, EncPolicy, IpFilter, PeerFlags, PeerSource, PortFilter,
    Session, SessionHandle, SessionParams, Settings, TorrentFlags, TorrentId, TorrentSource, TorrentState,
    TorrentStatus,
};

const PIECE: usize = 32 * 1024;

struct Fixture {
    torrent: Vec<u8>,
    files: Vec<(String, Vec<u8>)>,
    info_hash: [u8; 20],
    piece_len: usize,
}

fn temp_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("lt-swarm-{name}-{}-{}", std::process::id(), rand_u32()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn rand_u32() -> u32 {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u8(1);
    h.finish() as u32
}

fn fixture(announce: Option<&str>) -> Fixture {
    fixture_padded(announce, 0)
}

/// `padding` bytes of an unknown key make the info dictionary that much bigger (unknown keys
/// are kept and hashed), so the metadata spans several 16 KiB ut_metadata blocks.
fn fixture_padded(announce: Option<&str>, padding: usize) -> Fixture {
    fixture_with(announce, padding, PIECE)
}

fn fixture_with(announce: Option<&str>, padding: usize, piece_len: usize) -> Fixture {
    let sizes =
        [("alpha.bin", 300_000usize), ("sub/beta.bin", 1_000_000), ("sub/gamma.txt", 12_345), ("empty", 0)];
    fixture_of(&sizes, announce, padding, piece_len)
}

/// A torrent `swarm-test` of files of these names and sizes, with deterministic contents.
fn fixture_of<S: AsRef<str>>(
    sizes: &[(S, usize)],
    announce: Option<&str>,
    padding: usize,
    piece_len: usize,
) -> Fixture {
    let sizes: Vec<(&str, usize)> = sizes.iter().map(|(n, s)| (n.as_ref(), *s)).collect();
    let mut all = Vec::new();
    let mut files = Vec::new();
    for (i, (name, size)) in sizes.iter().enumerate() {
        let mut x = 0x9e3779b9u32.wrapping_mul(i as u32 + 1);
        let data: Vec<u8> = (0..*size)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                x as u8
            })
            .collect();
        all.extend_from_slice(&data);
        files.push((name.to_string(), data));
    }
    let mut pieces = Vec::new();
    for c in all.chunks(piece_len) {
        pieces.extend_from_slice(&Sha1::digest(c).0);
    }
    let mut info = Entry::new_dict();
    let mut list = Entry::new_list();
    for (name, data) in &files {
        let mut f = Entry::new_dict();
        *f.key("length") = Entry::Int(data.len() as i64);
        *f.key("path") = Entry::List(name.split('/').map(|p| Entry::Bytes(p.as_bytes().to_vec())).collect());
        list.list_mut().push(f);
    }
    *info.key("files") = list;
    *info.key("name") = Entry::Bytes(b"swarm-test".to_vec());
    *info.key("piece length") = Entry::Int(piece_len as i64);
    *info.key("pieces") = Entry::Bytes(pieces);
    if padding > 0 {
        *info.key("x-padding") = Entry::Bytes((0..padding).map(|i| (i % 251) as u8).collect());
    }
    let info_hash = Sha1::digest(&info.bencode()).0;
    let mut t = Entry::new_dict();
    if let Some(a) = announce {
        *t.key("announce") = Entry::Bytes(a.as_bytes().to_vec());
    }
    *t.key("info") = info;
    Fixture { torrent: t.bencode(), files, info_hash, piece_len }
}

fn write_files(f: &Fixture, dir: &Path) {
    for (name, data) in &f.files {
        let p = dir.join("swarm-test").join(name);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, data).unwrap();
    }
}

fn assert_files(f: &Fixture, dir: &Path) {
    for (name, data) in &f.files {
        let got = std::fs::read(dir.join("swarm-test").join(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(got == *data, "{name} differs");
    }
}

fn settings() -> Settings {
    Settings {
        listen_interfaces: "127.0.0.1:0".into(),
        tick_interval: 100,
        aio_threads: 2,
        // loopback tests stay off the internet, and off the LAN: with LSD, sessions of tests
        // running in parallel on one fixture would find each other
        enable_dht: false,
        enable_lsd: false,
        // and off the router: loopback sessions have no ports to forward
        enable_upnp: false,
        enable_natpmp: false,
        ..Settings::default()
    }
}

fn start(state_dir: Option<PathBuf>) -> Session {
    Session::start(SessionParams { settings: settings(), state_dir, ..Default::default() })
        .expect("session starts")
}

/// A session handle plus the alerts popped but not looked at yet. `pop_alerts` hands over
/// everything queued, so a wait that stops at one alert must keep the rest for the next wait:
/// on a slow test thread (a loaded CI runner) `TorrentFinished` can arrive in the same batch as
/// `TrackerReply`, and dropping it made the HTTP tracker test time out after a finished download.
struct Watch {
    h: SessionHandle,
    backlog: VecDeque<Alert>,
}

impl Watch {
    fn new(h: SessionHandle) -> Watch {
        Watch { h, backlog: VecDeque::new() }
    }
}

/// Takes alerts in order until `f` returns `Some`, failing after `secs`. The alerts behind the
/// matching one stay queued.
fn wait<T>(w: &mut Watch, secs: u64, what: &str, mut f: impl FnMut(&Alert) -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(secs);
    let mut alerts = Vec::new();
    let mut seen = Vec::new();
    loop {
        while let Some(a) = w.backlog.pop_front() {
            if !matches!(a, Alert::StateUpdate(_)) {
                seen.push(a.message());
            }
            if let Some(v) = f(&a) {
                return v;
            }
        }
        if Instant::now() >= deadline {
            break;
        }
        w.h.post_torrent_updates();
        std::thread::sleep(Duration::from_millis(30));
        w.h.pop_alerts(&mut alerts);
        w.backlog.extend(alerts.drain(..));
    }
    panic!("timed out waiting for {what}; alerts: {seen:#?}");
}

/// The status of the torrent a restarted session restored (these tests restore one). Restored
/// torrents post no `TorrentAdded`; the first status update names them, and it is put back for
/// the waits that follow (a torrent whose state does not change is in no later update).
fn first_restored(w: &mut Watch) -> TorrentStatus {
    let (st, update) = wait(w, 5, "restore", |a| match a {
        Alert::StateUpdate(v) => v.first().map(|s| (s.clone(), a.clone())),
        _ => None,
    });
    w.backlog.push_front(update);
    st
}

fn listen_port(h: &mut Watch) -> u16 {
    wait(h, 5, "listen", |a| match a {
        Alert::ListenSucceeded { address, .. } => Some(address.port()),
        _ => None,
    })
}

fn add(h: &mut Watch, f: &Fixture, dir: &Path) -> TorrentId {
    let mut p = AddTorrentParams::new(TorrentSource::TorrentFile(f.torrent.clone()), dir.to_string_lossy());
    p.flags = TorrentFlags::empty();
    h.h.add_torrent(p);
    wait(h, 5, "add", |a| match a {
        Alert::TorrentAdded { id, .. } => Some(*id),
        Alert::AddTorrentFailed { error, .. } => panic!("add failed: {error}"),
        _ => None,
    })
}

fn status_of(a: &Alert, id: TorrentId) -> Option<TorrentStatus> {
    match a {
        Alert::StateUpdate(v) => v.iter().find(|s| s.id == id).cloned(),
        _ => None,
    }
}

fn wait_state(h: &mut Watch, id: TorrentId, state: TorrentState, secs: u64) -> TorrentStatus {
    wait(h, secs, &format!("{state:?}"), |a| {
        status_of(a, id).filter(|s| s.state == state && s.error.is_empty())
    })
}

fn seeder(f: &Fixture) -> (Session, PathBuf, u16, TorrentId) {
    let dir = temp_dir("seed");
    write_files(f, &dir);
    let s = start(None);
    let mut w = Watch::new(s.handle());
    let port = listen_port(&mut w);
    let id = add(&mut w, f, &dir);
    let st = wait_state(&mut w, id, TorrentState::Seeding, 20);
    assert_eq!(st.total_done, st.total);
    (s, dir, port, id)
}

#[test]
fn download_from_a_directly_connected_seed() {
    let f = fixture(None);
    let (seed, seed_dir, port, _) = seeder(&f);
    let dir = temp_dir("leech");
    let leech = start(None);
    let mut w = Watch::new(leech.handle());
    let id = add(&mut w, &f, &dir);
    wait_state(&mut w, id, TorrentState::Downloading, 10);
    leech.handle().torrent(id).connect_peer(SocketAddr::from(([127, 0, 0, 1], port)));
    wait(&mut w, 60, "finished", |a| matches!(a, Alert::TorrentFinished { id: i } if *i == id).then_some(()));
    let st = wait_state(&mut w, id, TorrentState::Seeding, 10);
    assert_eq!(st.total_wanted_done, st.total_wanted);
    assert_eq!(st.total_failed_bytes, 0);
    leech.shutdown();
    seed.shutdown();
    assert_files(&f, &dir);
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(seed_dir);
}

#[test]
fn upload_mode_downloads_nothing_until_it_is_switched_off() {
    // The scheduler's "Seeding only": a connected leech in upload mode stays not interested.
    let f = fixture(None);
    let (seed, seed_dir, port, _) = seeder(&f);
    let dir = temp_dir("leech");
    let leech = start(None);
    let mut w = Watch::new(leech.handle());
    let id = add_with_flags(&mut w, &f, &dir, TorrentFlags::UPLOAD_MODE);
    wait_state(&mut w, id, TorrentState::Downloading, 10);
    leech.handle().torrent(id).connect_peer(SocketAddr::from(([127, 0, 0, 1], port)));
    wait(&mut w, 20, "a connected seed", |a| status_of(a, id).filter(|s| s.num_seeds > 0));
    std::thread::sleep(Duration::from_secs(2));
    w.backlog.clear();
    let st = wait(&mut w, 5, "status", |a| status_of(a, id));
    assert_eq!(st.total_done, 0);
    assert!(st.flags.contains(TorrentFlags::UPLOAD_MODE));
    leech.handle().torrent(id).unset_flags(TorrentFlags::UPLOAD_MODE);
    wait(&mut w, 60, "finished", |a| matches!(a, Alert::TorrentFinished { id: i } if *i == id).then_some(()));
    leech.shutdown();
    seed.shutdown();
    assert_files(&f, &dir);
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(seed_dir);
}

fn percent_decode(s: &str) -> Vec<u8> {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            out.push(u8::from_str_radix(&s[i + 1..i + 3], 16).unwrap());
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    out
}

/// A tiny HTTP tracker that hands every announcer the seed's address.
fn http_tracker(info_hash: [u8; 20], seed: SocketAddr) -> (String, std::thread::JoinHandle<u32>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/announce", l.local_addr().unwrap());
    let h = std::thread::spawn(move || {
        use std::io::{Read, Write};
        let mut announces = 0;
        l.set_nonblocking(false).unwrap();
        for conn in l.incoming().take(3) {
            let Ok(mut c) = conn else { continue };
            let mut buf = vec![0u8; 4096];
            let mut n = 0;
            while !buf[..n].windows(4).any(|w| w == b"\r\n\r\n") {
                match c.read(&mut buf[n..]) {
                    Ok(0) | Err(_) => break,
                    Ok(k) => n += k,
                }
            }
            let req = String::from_utf8_lossy(&buf[..n]).into_owned();
            let q = req.split("info_hash=").nth(1).and_then(|r| r.split('&').next()).unwrap_or_default();
            assert_eq!(percent_decode(q), info_hash, "announce carries the info-hash: {req}");
            announces += 1;
            let SocketAddr::V4(a) = seed else { unreachable!() };
            let mut peers = a.ip().octets().to_vec();
            peers.extend_from_slice(&a.port().to_be_bytes());
            let mut body = b"d8:completei1e10:incompletei1e8:intervali1800e5:peers6:".to_vec();
            body.extend_from_slice(&peers);
            body.push(b'e');
            let head =
                format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
            let _ = c.write_all(head.as_bytes());
            let _ = c.write_all(&body);
            if announces >= 1 {
                break;
            }
        }
        announces
    });
    (url, h)
}

#[test]
fn download_through_an_http_tracker() {
    let plain = fixture(None);
    let (seed, seed_dir, port, _) = seeder(&plain);
    let (url, tracker) = http_tracker(plain.info_hash, SocketAddr::from(([127, 0, 0, 1], port)));
    let dir = temp_dir("leech-http");
    let leech = start(None);
    let mut w = Watch::new(leech.handle());
    let mut p =
        AddTorrentParams::new(TorrentSource::TorrentFile(plain.torrent.clone()), dir.to_string_lossy());
    p.flags = TorrentFlags::empty();
    p.trackers = vec![url];
    leech.handle().add_torrent(p);
    let id = wait(&mut w, 5, "add", |a| match a {
        Alert::TorrentAdded { id, .. } => Some(*id),
        _ => None,
    });
    wait(&mut w, 10, "tracker reply", |a| match a {
        Alert::TrackerReply { num_peers, .. } => Some(*num_peers),
        Alert::TrackerError { message, .. } => panic!("tracker error: {message}"),
        _ => None,
    });
    wait(&mut w, 60, "finished", |a| matches!(a, Alert::TorrentFinished { id: i } if *i == id).then_some(()));
    assert_eq!(tracker.join().unwrap(), 1);
    leech.shutdown();
    seed.shutdown();
    assert_files(&plain, &dir);
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(seed_dir);
}

/// An HTTP tracker that reports each announce's `event` ("none" without one, "other" for
/// another request) and answers with no peers and a 30-minute interval; the first request's
/// answer waits for `release`.
fn held_tracker() -> (String, std::sync::mpsc::Receiver<String>, std::sync::mpsc::Sender<()>) {
    use std::sync::mpsc;
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/announce", l.local_addr().unwrap());
    let (events, events_rx) = mpsc::channel();
    let (release, release_rx) = mpsc::channel::<()>();
    std::thread::spawn(move || {
        let mut held = Some(release_rx);
        for conn in l.incoming() {
            let Ok(mut c) = conn else { continue };
            let (events, held) = (events.clone(), held.take());
            std::thread::spawn(move || {
                use std::io::{Read, Write};
                let mut buf = vec![0u8; 4096];
                let mut n = 0;
                while !buf[..n].windows(4).any(|w| w == b"\r\n\r\n") {
                    match c.read(&mut buf[n..]) {
                        Ok(0) | Err(_) => return,
                        Ok(k) => n += k,
                    }
                }
                let req = String::from_utf8_lossy(&buf[..n]).into_owned();
                let line = req.lines().next().unwrap_or_default();
                let event = line.split("event=").nth(1).and_then(|r| r.split(['&', ' ']).next());
                let event = if line.contains("/announce") { event.unwrap_or("none") } else { "other" };
                let _ = events.send(event.to_owned());
                if let Some(release) = held {
                    let _ = release.recv_timeout(Duration::from_secs(20));
                }
                // with the counts, so no scrape follows
                let body = b"d8:completei0e10:incompletei1e8:intervali1800e5:peers0:e";
                let head =
                    format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = c.write_all(head.as_bytes());
                let _ = c.write_all(body);
            });
        }
    });
    (url, events_rx, release)
}

/// Adds a torrent (with no files on disk) that announces to `url`; waits for its `started`.
fn add_announcing(
    w: &mut Watch,
    url: &str,
    dir: &Path,
    events: &std::sync::mpsc::Receiver<String>,
) -> TorrentId {
    let f = fixture(None);
    let mut p = AddTorrentParams::new(TorrentSource::TorrentFile(f.torrent), dir.to_string_lossy());
    p.flags = TorrentFlags::empty();
    p.trackers = vec![url.to_owned()];
    w.h.add_torrent(p);
    let id = wait(w, 5, "add", |a| match a {
        Alert::TorrentAdded { id, .. } => Some(*id),
        _ => None,
    });
    assert_eq!(events.recv_timeout(Duration::from_secs(20)).as_deref(), Ok("started"));
    id
}

/// The engine took every command sent so far (they run in order); whether a `TrackerReply`
/// came meanwhile.
fn synced_replies(w: &mut Watch) -> u32 {
    w.h.post_session_stats();
    let mut replies = 0;
    wait(w, 5, "stats", |a| match a {
        Alert::TrackerReply { .. } => {
            replies += 1;
            None
        }
        Alert::SessionStats(_) => Some(()),
        _ => None,
    });
    replies
}

/// Bug hunt 2026-11-21 #4: the answer to a `started` announce that comes after the torrent
/// stopped is not applied: the tracker gets a `stopped` (the stop had nothing to send it, the
/// `started` not answered yet), and the next start announces `started` at once, not 30 minutes
/// later.
#[test]
fn a_started_answered_after_the_stop_does_not_hold_up_the_next_start() {
    let (url, events, release) = held_tracker();
    let dir = temp_dir("late-started");
    let s = start(None);
    let mut w = Watch::new(s.handle());
    let id = add_announcing(&mut w, &url, &dir, &events);
    s.handle().torrent(id).pause();
    assert_eq!(synced_replies(&mut w), 0);
    release.send(()).unwrap();
    assert_eq!(
        events.recv_timeout(Duration::from_secs(10)).as_deref(),
        Ok("stopped"),
        "the tracker counted us: it is told we left"
    );
    assert_eq!(synced_replies(&mut w), 0, "the late answer is not applied");
    s.handle().torrent(id).resume();
    assert_eq!(events.recv_timeout(Duration::from_secs(10)).as_deref(), Ok("started"));
    wait(&mut w, 10, "the new run's reply", |a| matches!(a, Alert::TrackerReply { .. }).then_some(()));
    s.shutdown();
    let _ = std::fs::remove_dir_all(dir);
}

/// Bug hunt 2026-11-21 #4: a torrent paused and resumed while its `started` is out announces
/// again; the old announce's answer, coming later, belongs to no run: not applied to the new
/// one (one reply), and no `stopped` follows it, the torrent running.
#[test]
fn an_answer_from_before_a_pause_and_resume_is_not_applied_to_the_new_run() {
    let (url, events, release) = held_tracker();
    let dir = temp_dir("late-resumed");
    let s = start(None);
    let mut w = Watch::new(s.handle());
    let id = add_announcing(&mut w, &url, &dir, &events);
    s.handle().torrent(id).pause();
    s.handle().torrent(id).resume();
    assert_eq!(events.recv_timeout(Duration::from_secs(10)).as_deref(), Ok("started"), "the new run");
    wait(&mut w, 10, "the new run's reply", |a| matches!(a, Alert::TrackerReply { .. }).then_some(()));
    release.send(()).unwrap();
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(synced_replies(&mut w), 0, "the old answer is not applied");
    assert!(events.recv_timeout(Duration::from_millis(500)).is_err(), "no announce follows it");
    s.shutdown();
    let _ = std::fs::remove_dir_all(dir);
}

/// A BEP 15 tracker answering connect and announce with the seed's address.
fn udp_tracker(seed: SocketAddr) -> (String, std::thread::JoinHandle<u32>) {
    let s = UdpSocket::bind("127.0.0.1:0").unwrap();
    s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
    let url = format!("udp://{}/announce", s.local_addr().unwrap());
    let h = std::thread::spawn(move || {
        let mut buf = [0u8; 2048];
        let mut announces = 0;
        while announces == 0 {
            let Ok((n, from)) = s.recv_from(&mut buf) else { break };
            let action = u32::from_be_bytes(buf[8..12].try_into().unwrap());
            let txn = &buf[12..16];
            let mut out = Vec::new();
            if n >= 16 && action == 0 {
                assert_eq!(&buf[..8], &0x41727101980u64.to_be_bytes());
                out.extend_from_slice(&0u32.to_be_bytes());
                out.extend_from_slice(txn);
                out.extend_from_slice(&0x1234_5678_9abc_def0u64.to_be_bytes());
            } else if n >= 98 && action == 1 {
                assert_eq!(&buf[..8], &0x1234_5678_9abc_def0u64.to_be_bytes(), "uses the connection id");
                announces += 1;
                out.extend_from_slice(&1u32.to_be_bytes());
                out.extend_from_slice(txn);
                out.extend_from_slice(&1800u32.to_be_bytes());
                out.extend_from_slice(&1u32.to_be_bytes());
                out.extend_from_slice(&1u32.to_be_bytes());
                let SocketAddr::V4(a) = seed else { unreachable!() };
                out.extend_from_slice(&a.ip().octets());
                out.extend_from_slice(&a.port().to_be_bytes());
            } else {
                continue;
            }
            s.send_to(&out, from).unwrap();
        }
        announces
    });
    (url, h)
}

#[test]
fn download_through_a_udp_tracker_then_resume_without_recheck() {
    let plain = fixture(None);
    let (seed, seed_dir, port, _) = seeder(&plain);
    let (url, tracker) = udp_tracker(SocketAddr::from(([127, 0, 0, 1], port)));
    let dir = temp_dir("leech-udp");
    let state = temp_dir("state");
    {
        let leech = start(Some(state.clone()));
        let mut w = Watch::new(leech.handle());
        let mut p =
            AddTorrentParams::new(TorrentSource::TorrentFile(plain.torrent.clone()), dir.to_string_lossy());
        p.flags = TorrentFlags::AUTO_MANAGED;
        p.trackers = vec![url];
        leech.handle().add_torrent(p);
        let id = wait(&mut w, 5, "add", |a| match a {
            Alert::TorrentAdded { id, .. } => Some(*id),
            _ => None,
        });
        wait(&mut w, 60, "finished", |a| {
            matches!(a, Alert::TorrentFinished { id: i } if *i == id).then_some(())
        });
        assert_eq!(tracker.join().unwrap(), 1);
        leech.shutdown();
    }
    seed.shutdown();
    assert_files(&plain, &dir);

    // Restart from the store: the torrent comes back as a seed after resume verification,
    // without a full recheck. The session says how many came back, once.
    let leech = start(Some(state.clone()));
    let mut w = Watch::new(leech.handle());
    let count = wait(&mut w, 5, "the restore's count", |a| match a {
        Alert::TorrentsRestored { count, .. } => Some(*count),
        Alert::TorrentAdded { .. } => panic!("a restored torrent posted TorrentAdded"),
        _ => None,
    });
    assert_eq!(count, 1);
    let id = first_restored(&mut w).id;
    let mut rechecked = false;
    let st = wait(&mut w, 10, "seeding after restart", |a| {
        if let Alert::Log { message, .. } = a {
            rechecked |= message.contains("rechecked");
        }
        if let Alert::StateChanged { state: TorrentState::CheckingFiles, .. } = a {
            rechecked = true;
        }
        status_of(a, id).filter(|s| s.state == TorrentState::Seeding)
    });
    assert!(!rechecked, "resumed without a full recheck");
    assert_eq!(st.total_done, st.total);
    assert!(st.all_time_download >= st.total, "all-time totals persist");
    // The session's own all-time totals (D65) came back from `stats.dat`, with nothing moved
    // in this session, and removing the torrent takes nothing away.
    assert!(state.join("stats.dat").exists());
    let session_totals = |w: &mut Watch| {
        leech.handle().post_session_stats();
        wait(w, 5, "session stats", |a| match a {
            Alert::SessionStats(s) => Some(*s),
            _ => None,
        })
    };
    let s = session_totals(&mut w);
    assert!(s.alltime_download >= st.total, "{s:?}");
    assert_eq!(s.recv_payload_bytes, 0);
    assert!(s.alltime_since > 0);
    leech.handle().remove_torrent(id, rookparcel_core::RemoveFlags::empty());
    wait(&mut w, 5, "removed", |a| matches!(a, Alert::TorrentRemoved { .. }).then_some(()));
    assert_eq!(session_totals(&mut w).alltime_download, s.alltime_download);
    leech.shutdown();
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(state);
    let _ = std::fs::remove_dir_all(seed_dir);
}

/// A check waiting for its drive (one check per drive at a time, D48) is reported as queued
/// until the drive takes it up: the owner saw such torrents at "Checking 0.0 %".
#[test]
fn a_check_waiting_for_its_drive_is_reported_as_queued() {
    let (a, b) = (fixture(None), fixture_padded(None, 10));
    let (dir_a, dir_b) = (temp_dir("queued-check-a"), temp_dir("queued-check-b"));
    write_files(&a, &dir_a);
    write_files(&b, &dir_b);
    // checks capped at 1 MB/s: B's full check (1.3 MB) holds the drive for about a second
    let settings = Settings { check_rate_limit: true, check_rate_mb: 1, ..settings() };
    let s = Session::start(SessionParams { settings, ..Default::default() }).expect("session starts");
    let mut w = Watch::new(s.handle());
    let id_a = add(&mut w, &a, &dir_a);
    let id_b = add(&mut w, &b, &dir_b);
    wait_state(&mut w, id_a, TorrentState::Seeding, 20);
    wait_state(&mut w, id_b, TorrentState::Seeding, 20);
    s.handle().torrent(id_b).force_recheck();
    let st = wait(&mut w, 10, "B hashing", |x| {
        status_of(x, id_b).filter(|s| s.state == TorrentState::CheckingFiles && !s.check_queued)
    });
    assert!(st.progress_ppm < 1_000_000);
    s.handle().torrent(id_a).force_recheck();
    let st = wait_state(&mut w, id_a, TorrentState::CheckingFiles, 10);
    assert!(st.check_queued, "A waits for B's check: {st:?}");
    // then the drive takes A's up, and both end as they were (an update names only the
    // torrents that changed: one wait for both)
    let mut seeding = std::collections::HashMap::new();
    wait(&mut w, 20, "both seeding", |x| {
        for id in [id_a, id_b] {
            if let Some(st) = status_of(x, id).filter(|s| s.state == TorrentState::Seeding) {
                seeding.insert(id, st);
            }
        }
        (seeding.len() == 2).then_some(())
    });
    for st in seeding.values() {
        assert!(!st.check_queued && st.total_done == st.total, "{st:?}");
    }
    s.shutdown();
    for d in [dir_a, dir_b] {
        let _ = std::fs::remove_dir_all(d);
    }
}

/// Bug hunt 17: a recheck (a stop and start) of a running check queues the new check behind
/// the one waiting for the drive, and the stopped check's last progress report, if one comes
/// after the restart, does not overwrite "queued" (the row showed "Checking N %", and the
/// percentage jumped back when the new check began). That report comes only when the stop
/// lands while the check reads a piece it reports on, which a paced check rarely does: this
/// guards the queueing around a restart more than it catches the race.
#[test]
fn a_restarted_check_stays_queued_behind_the_drive() {
    let (a, b) = (fixture(None), fixture_padded(None, 10));
    let (dir_a, dir_b) = (temp_dir("requeued-check-a"), temp_dir("requeued-check-b"));
    write_files(&a, &dir_a);
    write_files(&b, &dir_b);
    let settings = Settings { check_rate_limit: true, check_rate_mb: 1, ..settings() };
    let s = Session::start(SessionParams { settings, ..Default::default() }).expect("session starts");
    let mut w = Watch::new(s.handle());
    let id_a = add(&mut w, &a, &dir_a);
    let id_b = add(&mut w, &b, &dir_b);
    wait_state(&mut w, id_a, TorrentState::Seeding, 20);
    wait_state(&mut w, id_b, TorrentState::Seeding, 20);
    // B hashing, A queued behind it
    s.handle().torrent(id_b).force_recheck();
    wait(&mut w, 10, "B hashing", |x| {
        status_of(x, id_b).filter(|s| s.state == TorrentState::CheckingFiles && !s.check_queued)
    });
    s.handle().torrent(id_a).force_recheck();
    let st = wait_state(&mut w, id_a, TorrentState::CheckingFiles, 10);
    assert!(st.check_queued, "A waits for B's check: {st:?}");
    // B's check restarted: A's goes first, B's new one waits for it
    s.handle().torrent(id_b).force_recheck();
    let mut a_done = false;
    wait(&mut w, 10, "B queued", |x| {
        a_done |= status_of(x, id_a).is_some_and(|s| s.state == TorrentState::Seeding);
        status_of(x, id_b).filter(|s| s.check_queued)
    });
    assert!(!a_done, "A was done before B's check was queued");
    let (mut b_hashing, mut b_progress) = (false, 0);
    wait(&mut w, 30, "B seeding", |x| {
        if status_of(x, id_a).is_some_and(|s| s.state == TorrentState::Seeding) {
            a_done = true;
        }
        let st = status_of(x, id_b)?;
        if st.state == TorrentState::Seeding {
            return Some(());
        }
        if !a_done {
            assert!(st.check_queued && st.progress_ppm == 0, "B is queued until A is done: {st:?}");
        } else if !st.check_queued {
            // B's own check: from the start, onwards only
            b_hashing = true;
            assert!(st.progress_ppm >= b_progress, "B's progress went back: {st:?}");
            b_progress = st.progress_ppm;
        } else {
            assert!(!b_hashing, "B queued again: {st:?}");
        }
        None
    });
    assert!(a_done, "A seeding before B");
    s.shutdown();
    for d in [dir_a, dir_b] {
        let _ = std::fs::remove_dir_all(d);
    }
}

/// A seed whose file cannot be read (here a directory in its place; a scanner's lock or a
/// permission alike) stops with an error and keeps its pieces: before, the check took every
/// failed read as a missing piece, so such a seed came out with nothing and downloaded it all
/// again. Once the file is back, Start finds it seeding, without hashing anything.
#[test]
fn a_seed_whose_file_cannot_be_read_stops_with_an_error_and_keeps_its_pieces() {
    let f = fixture(None);
    let dir = temp_dir("unreadable-seed");
    let state = temp_dir("state-unreadable-seed");
    write_files(&f, &dir);
    let hash = {
        let s = start(Some(state.clone()));
        let mut w = Watch::new(s.handle());
        let id = add(&mut w, &f, &dir);
        let st = wait_state(&mut w, id, TorrentState::Seeding, 20);
        s.shutdown();
        st.info_hashes
    };
    let beta = dir.join("swarm-test/sub/beta.bin");
    std::fs::remove_file(&beta).unwrap();
    std::fs::create_dir(&beta).unwrap();
    let s = start(Some(state.clone()));
    let mut w = Watch::new(s.handle());
    let mut hashed = false;
    let st = wait(&mut w, 20, "the error", |a| {
        hashed |= matches!(a, Alert::StateChanged { state: TorrentState::CheckingFiles, .. });
        match a {
            Alert::StateUpdate(v) => v.iter().find(|s| s.info_hashes == hash && !s.error.is_empty()).cloned(),
            _ => None,
        }
    });
    assert!(st.error.contains("beta.bin"), "{}", st.error);
    assert!(st.state != TorrentState::Downloading, "{st:?}");
    // the file back: a Start (pause and resume, as the GUIs' Start of an errored torrent) takes
    // the stored pieces, which the error did not touch
    std::fs::remove_dir(&beta).unwrap();
    std::fs::write(&beta, &f.files[1].1).unwrap();
    let t = s.handle().torrent(st.id);
    t.pause();
    wait(&mut w, 10, "paused", |a| status_of(a, st.id).filter(|s| s.flags.contains(TorrentFlags::PAUSED)));
    t.resume();
    let st = wait(&mut w, 20, "seeding again", |a| {
        hashed |= matches!(a, Alert::StateChanged { state: TorrentState::CheckingFiles, .. });
        status_of(a, st.id).filter(|s| s.state == TorrentState::Seeding && s.error.is_empty())
    });
    assert_eq!(st.total_done, st.total);
    assert!(!hashed, "nothing was hashed as a new download");
    s.shutdown();
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(state);
}

/// D79: a seed whose files are all gone when it starts (its drive pulled, here its folder moved
/// away) is held with a "files missing" error and keeps its pieces, across another restart
/// too; before, every piece counted as lost and it downloaded everything again. With the
/// folder back, a Start finds it seeding without hashing. A Recheck takes what is there.
#[test]
fn a_seed_whose_storage_is_gone_is_held_and_keeps_its_pieces() {
    let f = fixture(None);
    let dir = temp_dir("storage-gone-seed");
    let state = temp_dir("state-storage-gone-seed");
    write_files(&f, &dir);
    let hash = {
        let s = start(Some(state.clone()));
        let mut w = Watch::new(s.handle());
        let id = add(&mut w, &f, &dir);
        let st = wait_state(&mut w, id, TorrentState::Seeding, 20);
        s.shutdown();
        st.info_hashes
    };
    let (folder, away) = (dir.join("swarm-test"), dir.join("swarm-test.away"));
    std::fs::rename(&folder, &away).unwrap();
    let held = |s: &Session, hashed: &mut bool| {
        let mut w = Watch::new(s.handle());
        wait(&mut w, 20, "the hold", |a| {
            *hashed |= matches!(a, Alert::StateChanged { state: TorrentState::CheckingFiles, .. });
            match a {
                Alert::StateUpdate(v) => {
                    v.iter().find(|s| s.info_hashes == hash && s.error.contains("files missing")).cloned()
                }
                _ => None,
            }
        })
    };
    let mut hashed = false;
    {
        let s = start(Some(state.clone()));
        let st = held(&s, &mut hashed);
        assert!(st.error.contains("swarm-test"), "{}", st.error);
        assert!(st.state != TorrentState::Downloading, "{st:?}");
        s.shutdown();
    }
    assert!(!folder.exists(), "nothing was made in its place");
    let s = start(Some(state.clone()));
    let st = held(&s, &mut hashed);
    let mut w = Watch::new(s.handle());
    std::fs::rename(&away, &folder).unwrap();
    let t = s.handle().torrent(st.id);
    t.pause();
    wait(&mut w, 10, "paused", |a| status_of(a, st.id).filter(|s| s.flags.contains(TorrentFlags::PAUSED)));
    t.resume();
    let st = wait(&mut w, 20, "seeding again", |a| {
        hashed |= matches!(a, Alert::StateChanged { state: TorrentState::CheckingFiles, .. });
        status_of(a, st.id).filter(|s| s.state == TorrentState::Seeding && s.error.is_empty())
    });
    assert_eq!(st.total_done, st.total);
    assert!(!hashed, "nothing was hashed, held or back");
    s.shutdown();
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(state);
}

/// D79: Recheck of a torrent held for its missing storage clears the error and checks what is
/// there, so the user can accept the loss and download again.
#[test]
fn a_recheck_of_a_held_torrent_takes_what_is_there() {
    let f = fixture(None);
    let dir = temp_dir("storage-gone-recheck");
    let state = temp_dir("state-storage-gone-recheck");
    write_files(&f, &dir);
    let hash = {
        let s = start(Some(state.clone()));
        let mut w = Watch::new(s.handle());
        let id = add(&mut w, &f, &dir);
        let st = wait_state(&mut w, id, TorrentState::Seeding, 20);
        s.shutdown();
        st.info_hashes
    };
    std::fs::remove_dir_all(dir.join("swarm-test")).unwrap();
    let s = start(Some(state.clone()));
    let mut w = Watch::new(s.handle());
    let st = wait(&mut w, 20, "the hold", |a| match a {
        Alert::StateUpdate(v) => {
            v.iter().find(|s| s.info_hashes == hash && s.error.contains("files missing")).cloned()
        }
        _ => None,
    });
    s.handle().torrent(st.id).force_recheck();
    let st = wait(&mut w, 20, "downloading", |a| {
        status_of(a, st.id).filter(|s| s.state == TorrentState::Downloading && s.error.is_empty())
    });
    assert_eq!(st.total_done, 0);
    s.shutdown();
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(state);
}

/// A session closed while a torrent's resume check is still queued or running saves what the
/// resume data said, not "pieces unknown": the next start does not hash the files. (The owner's
/// client rechecked every torrent after a restart, 2026-11-10: checks run one at a time per
/// drive, so closing behind one long check caught all the torrents waiting for theirs.)
#[test]
fn closing_during_the_resume_check_keeps_the_pieces() {
    // Two torrents on one drive; checks capped at 1 MB/s, so a full check of one (1.3 MB)
    // holds the other's resume check back for a second.
    let (a, b) = (fixture(None), fixture_padded(None, 10));
    let (dir_a, dir_b) = (temp_dir("close-in-check-a"), temp_dir("close-in-check-b"));
    let state = temp_dir("state-close-in-check");
    write_files(&a, &dir_a);
    write_files(&b, &dir_b);
    let slow = || {
        let settings = Settings { check_rate_limit: true, check_rate_mb: 1, ..settings() };
        Session::start(SessionParams { settings, state_dir: Some(state.clone()), ..Default::default() })
            .expect("session starts")
    };
    let hash_a = {
        let s = slow();
        let mut w = Watch::new(s.handle());
        let id_a = add(&mut w, &a, &dir_a);
        let id_b = add(&mut w, &b, &dir_b);
        let hash_a = wait_state(&mut w, id_a, TorrentState::Seeding, 20).info_hashes;
        wait_state(&mut w, id_b, TorrentState::Seeding, 20);
        // B is hashed again; A, stopped and started, waits behind it with its resume data.
        let (ta, tb) = (s.handle().torrent(id_a), s.handle().torrent(id_b));
        tb.force_recheck();
        wait_state(&mut w, id_b, TorrentState::CheckingFiles, 10);
        ta.pause();
        wait(&mut w, 10, "A paused", |x| {
            status_of(x, id_a).filter(|s| s.flags.contains(TorrentFlags::PAUSED)).map(|_| ())
        });
        ta.resume();
        wait_state(&mut w, id_a, TorrentState::CheckingResumeData, 10);
        s.shutdown();
        hash_a
    };
    // B's record says nothing now, so it is hashed at each start; closed at once, A's check
    // may not have begun (whichever of the two comes first).
    slow().shutdown();

    let s = start(Some(state.clone()));
    let mut w = Watch::new(s.handle());
    let mut id_a = None;
    // (the state changes come before the first status update names the torrents)
    let mut hashed = Vec::new();
    let st = wait(&mut w, 30, "A seeding after the restarts", |x| {
        if let Alert::StateUpdate(v) = x {
            id_a = id_a.or(v.iter().find(|s| s.info_hashes == hash_a).map(|s| s.id));
        }
        if let Alert::StateChanged { id, state: TorrentState::CheckingFiles, .. } = x {
            hashed.push(*id);
        }
        status_of(x, id_a?).filter(|s| s.state == TorrentState::Seeding)
    });
    assert!(!hashed.contains(&st.id), "A resumed without a full recheck");
    assert_eq!(st.total_done, st.total);
    s.shutdown();
    for d in [dir_a, dir_b, state] {
        let _ = std::fs::remove_dir_all(d);
    }
}

/// A scripted peer that has everything but answers only some requests: every block of the first
/// piece asked for, then block 0 of the next `partial` pieces. Returns the bytes it sent once the
/// connection closes; `quota` turns true when it has sent all it will send. `requests` logs every
/// (piece, offset) asked for, for the failure message.
fn stingy_peer(
    f: &Fixture,
    partial: usize,
    quota: std::sync::Arc<std::sync::atomic::AtomicBool>,
    requests: std::sync::Arc<std::sync::Mutex<Vec<(u32, u32)>>>,
) -> (u16, std::thread::JoinHandle<u64>) {
    use std::io::{Read, Write};
    use std::sync::atomic::Ordering;
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let all: Vec<u8> = f.files.iter().flat_map(|(_, d)| d.iter().copied()).collect();
    let info_hash = f.info_hash;
    let h = std::thread::spawn(move || {
        let (mut c, _) = l.accept().unwrap();
        c.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
        let mut hs = [0u8; 68];
        c.read_exact(&mut hs).unwrap();
        assert_eq!(&hs[28..48], &info_hash);
        let mut out = vec![19u8];
        out.extend_from_slice(b"BitTorrent protocol");
        out.extend_from_slice(&[0; 8]);
        out.extend_from_slice(&info_hash);
        out.extend_from_slice(b"-XX0001-stingypeer00");
        let num_pieces = all.len().div_ceil(PIECE);
        let mut bits = vec![0u8; num_pieces.div_ceil(8)];
        for i in 0..num_pieces {
            bits[i / 8] |= 0x80 >> (i % 8);
        }
        out.extend_from_slice(&(bits.len() as u32 + 1).to_be_bytes());
        out.push(5);
        out.extend_from_slice(&bits);
        out.extend_from_slice(&[0, 0, 0, 1, 1]); // unchoke
        c.write_all(&out).unwrap();

        let num_pieces = all.len().div_ceil(PIECE);
        let (mut full, mut partial_sent, mut partial_bytes, mut sent) = (None, 0, 0u64, 0u64);
        loop {
            let mut len = [0u8; 4];
            if c.read_exact(&mut len).is_err() {
                return sent;
            }
            let mut msg = vec![0u8; u32::from_be_bytes(len) as usize];
            if c.read_exact(&mut msg).is_err() {
                return sent;
            }
            if msg.first() != Some(&6) {
                continue;
            }
            let field = |i: usize| u32::from_be_bytes(msg[1 + 4 * i..5 + 4 * i].try_into().unwrap());
            let (piece, begin, length) = (field(0), field(1), field(2));
            requests.lock().unwrap().push((piece, begin));
            let full_piece = *full.get_or_insert(piece);
            // A partial piece gets its first block only. The last piece of the fixture is a
            // single short block, so serving it would complete it: it is never a partial (CI
            // run 38784078071 served it, and the 16 KiB-per-partial arithmetic never added up).
            let is_full = piece == full_piece;
            let is_partial = !is_full
                && begin == 0
                && partial_sent < partial
                && piece as usize + 1 < num_pieces
                && length as usize == 16384;
            if is_full || is_partial {
                let start = piece as usize * PIECE + begin as usize;
                let mut out = (9 + length).to_be_bytes().to_vec();
                out.push(7);
                out.extend_from_slice(&piece.to_be_bytes());
                out.extend_from_slice(&begin.to_be_bytes());
                out.extend_from_slice(&all[start..start + length as usize]);
                c.write_all(&out).unwrap();
                sent += length as u64;
                if is_partial {
                    partial_sent += 1;
                    partial_bytes += length as u64;
                }
            }
            let full_done = sent - partial_bytes >= PIECE.min(all.len() - full_piece as usize * PIECE) as u64;
            if partial_sent == partial && full_done {
                quota.store(true, Ordering::SeqCst);
            }
        }
    });
    (port, h)
}

#[test]
fn partial_pieces_survive_a_restart() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    let f = fixture(None);
    let dir = temp_dir("leech-partial");
    let state = temp_dir("state-partial");
    let quota = Arc::new(AtomicBool::new(false));
    let requests = Arc::new(std::sync::Mutex::new(Vec::new()));
    // Two partial pieces, not more: requests the peer never answers fill the leech's pipeline
    // (4 deep at first, 1 once snubbed), and with four partials a slow CI runner sat on them
    // past the deadline (CI run 38761101805).
    let (peer_port, peer) = stingy_peer(&f, 2, quota.clone(), requests.clone());
    let done_before = {
        let leech = start(Some(state.clone()));
        let mut w = Watch::new(leech.handle());
        let id = add(&mut w, &f, &dir);
        wait_state(&mut w, id, TorrentState::Downloading, 10);
        leech.handle().torrent(id).connect_peer(SocketAddr::from(([127, 0, 0, 1], peer_port)));
        let deadline = Instant::now() + Duration::from_secs(30);
        while !quota.load(Ordering::SeqCst) {
            assert!(
                Instant::now() < deadline,
                "the leech did not ask for enough blocks; it asked for (piece, offset): {:?}",
                requests.lock().unwrap()
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        // Wait until every block sent is on disk (counted in total_done), then stop.
        let st = wait(&mut w, 10, "blocks on disk", |a| {
            status_of(a, id).filter(|s| s.total_done > 0 && s.total_done == s.total_payload_download)
        });
        assert_eq!(st.num_pieces, 1, "one whole piece, the rest partial");
        leech.shutdown();
        st.total_done
    };
    let sent = peer.join().unwrap();
    assert_eq!(done_before, sent);

    // Restart: the partial blocks come back without a recheck and are not downloaded again.
    let (seed, seed_dir, seed_port, _) = seeder(&f);
    let leech = start(Some(state.clone()));
    let mut w = Watch::new(leech.handle());
    let id = first_restored(&mut w).id;
    let st = wait_state(&mut w, id, TorrentState::Downloading, 10);
    assert_eq!(st.total_done, done_before, "restored blocks count as done");
    assert_eq!(st.num_pieces, 1);
    leech.handle().torrent(id).connect_peer(SocketAddr::from(([127, 0, 0, 1], seed_port)));
    wait(&mut w, 60, "finished", |a| matches!(a, Alert::TorrentFinished { id: i } if *i == id).then_some(()));
    let st = wait_state(&mut w, id, TorrentState::Seeding, 10);
    assert_eq!(st.total_failed_bytes, 0, "restored blocks hashed correctly");
    assert_eq!(st.total_payload_download + st.total_redundant_bytes, st.total - done_before);
    leech.shutdown();
    seed.shutdown();
    assert_files(&f, &dir);
    for d in [dir, state, seed_dir] {
        let _ = std::fs::remove_dir_all(d);
    }
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn add_magnet(w: &mut Watch, uri: String, dir: &Path) -> TorrentId {
    let mut p = AddTorrentParams::new(TorrentSource::Magnet(uri), dir.to_string_lossy());
    p.flags = TorrentFlags::empty();
    w.h.add_torrent(p);
    wait(w, 5, "add magnet", |a| match a {
        Alert::TorrentAdded { id, .. } => Some(*id),
        Alert::AddTorrentFailed { error, .. } => panic!("add failed: {error}"),
        _ => None,
    })
}

#[test]
fn magnet_fetches_metadata_from_the_seed_then_downloads() {
    // About 40 KB of metadata: three ut_metadata blocks.
    let f = fixture_padded(None, 40_000);
    let (seed, seed_dir, port, _) = seeder(&f);
    let dir = temp_dir("leech-magnet");
    let state = temp_dir("state-magnet");
    {
        let leech = start(Some(state.clone()));
        let mut w = Watch::new(leech.handle());
        let uri = format!("magnet:?xt=urn:btih:{}&dn=from+the+link&x.pe=127.0.0.1:{port}", hex(&f.info_hash));
        let id = add_magnet(&mut w, uri, &dir);
        let st = wait(&mut w, 10, "metadata state", |a| status_of(a, id));
        assert_eq!(st.state, TorrentState::DownloadingMetadata);
        assert_eq!(st.name, "from the link");
        assert!(!st.has_metadata);
        wait(&mut w, 30, "metadata", |a| {
            matches!(a, Alert::MetadataReceived { id: i } if *i == id).then_some(())
        });
        wait(&mut w, 60, "finished", |a| {
            matches!(a, Alert::TorrentFinished { id: i } if *i == id).then_some(())
        });
        let st = wait_state(&mut w, id, TorrentState::Seeding, 10);
        assert_eq!(st.name, "swarm-test", "the real name replaces the link's display name");
        assert_eq!(st.total_done, st.total);
        assert_eq!(st.total_failed_bytes, 0);
        leech.shutdown();
    }
    assert_files(&f, &dir);

    // The fetched metadata was stored: after a restart the torrent is a seed at once, with the
    // seed gone.
    seed.shutdown();
    let leech = start(Some(state.clone()));
    let mut w = Watch::new(leech.handle());
    let id = first_restored(&mut w).id;
    let st = wait_state(&mut w, id, TorrentState::Seeding, 10);
    assert!(st.has_metadata);
    assert_eq!(st.name, "swarm-test");
    leech.shutdown();
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(state);
    let _ = std::fs::remove_dir_all(seed_dir);
}

/// libtorrent `try_connect_more_peers`: the connection attempts go round robin. A torrent with
/// a long list of peers that never answer, ahead of another in the list, does not take every
/// attempt: at one attempt a second, the second torrent once waited out the first's 60 peers.
#[test]
fn connection_attempts_go_round_robin_over_the_torrents() {
    let f = fixture(None);
    // the seed's port, free until the seed starts below: below every system's ephemeral range,
    // so no other test's socket is given it meanwhile
    let start = (std::process::id() % 10_000) as u16;
    let port = (0..10_000u16)
        .map(|i| 20_000 + (start + i) % 10_000)
        .find(|&p| std::net::TcpListener::bind(("127.0.0.1", p)).is_ok())
        .expect("a free port");
    let dir = temp_dir("leech-round-robin");
    // (failures do not use the peer up: it is refused until the seed starts)
    let slow = Settings { connection_speed: 1, min_reconnect_time: 1, max_failcount: 100, ..settings() };
    let leech =
        Session::start(SessionParams { settings: slow, ..Default::default() }).expect("session starts");
    let mut w = Watch::new(leech.handle());
    // first in the list: 60 peers that take the connection and never say a word (a refused
    // one costs no attempt). Its start tries 10 at once (the start's boost, outside the
    // per-second attempts); the other 50 wait for the tick's.
    let mute: Vec<std::net::TcpListener> =
        (0..60).map(|_| std::net::TcpListener::bind("127.0.0.1:0").unwrap()).collect();
    let dead: String = mute.iter().map(|l| format!("&x.pe={}", l.local_addr().unwrap())).collect();
    let other = format!("magnet:?xt=urn:btih:{}{dead}", hex(&[0x5a; 20]));
    add_magnet(&mut w, other, &dir.join("other"));
    // the second's one peer is refused at its start (the boost; Windows takes a few seconds to
    // say so on loopback), so it is the tick's to retry. (A listener closed under the attempt
    // would not do: the reset is retried at once, outside the tick.)
    let uri = format!("magnet:?xt=urn:btih:{}&x.pe=127.0.0.1:{port}", hex(&f.info_hash));
    let id = add_magnet(&mut w, uri, &dir);
    std::thread::sleep(Duration::from_secs(6));
    let seed_dir = temp_dir("seed-round-robin");
    write_files(&f, &seed_dir);
    let seed_settings = Settings { listen_interfaces: format!("127.0.0.1:{port}"), ..settings() };
    let seed = Session::start(SessionParams { settings: seed_settings, ..Default::default() }).unwrap();
    let mut sw = Watch::new(seed.handle());
    assert_eq!(listen_port(&mut sw), port);
    let seed_id = add(&mut sw, &f, &seed_dir);
    wait_state(&mut sw, seed_id, TorrentState::Seeding, 20);
    // one attempt a second, every other one the second torrent's: before, the first took all
    // 50 (and then its retries) while the second waited
    wait(&mut w, 15, "metadata from the seed within a few attempts", |a| {
        matches!(a, Alert::MetadataReceived { id: i } if *i == id).then_some(())
    });
    leech.shutdown();
    seed.shutdown();
    drop(mute);
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(seed_dir);
}

/// The files under `dir`, at any depth.
fn files_under(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            out.extend(files_under(&p));
        } else {
            out.push(p);
        }
    }
    out
}

#[test]
fn a_held_magnet_writes_no_data_until_it_is_let_go() {
    // The fake download check (D93): a magnet added without the Add dialog waits in upload mode
    // for its file list, and one the check holds is stopped there, outside the queue. No data
    // may reach the save folder (no part file, no preallocation, no byte of a file) until
    // Download Anyway takes it out of upload mode and starts it. The check creates the
    // torrent's empty files, as libtorrent's does, upload mode or not: they hold nothing.
    let f = fixture(None);
    let (seed, seed_dir, port, _) = seeder(&f);
    let dir = temp_dir("leech-magnet-held");
    let leech = start(None);
    let mut w = Watch::new(leech.handle());
    let uri = format!("magnet:?xt=urn:btih:{}", hex(&f.info_hash));
    let mut p = AddTorrentParams::new(TorrentSource::Magnet(uri), dir.to_string_lossy());
    p.flags = TorrentFlags::UPLOAD_MODE | TorrentFlags::AUTO_MANAGED;
    leech.handle().add_torrent(p);
    let id = wait(&mut w, 5, "add magnet", |a| match a {
        Alert::TorrentAdded { id, .. } => Some(*id),
        _ => None,
    });
    let h = leech.handle().torrent(id);
    h.connect_peer(SocketAddr::from(([127, 0, 0, 1], port)));
    wait(&mut w, 30, "metadata", |a| {
        matches!(a, Alert::MetadataReceived { id: i } if *i == id).then_some(())
    });
    // held, as `fake_hold::Checks` holds it
    h.unset_flags(TorrentFlags::AUTO_MANAGED);
    h.pause();
    std::thread::sleep(Duration::from_secs(2));
    let written = |dir: &Path| -> Vec<PathBuf> {
        files_under(dir).into_iter().filter(|p| std::fs::metadata(p).map_or(true, |m| m.len() > 0)).collect()
    };
    assert_eq!(written(&dir), Vec::<PathBuf>::new(), "a held magnet wrote nothing");
    // Start elsewhere while it is held: still in upload mode, nothing written
    h.resume();
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(written(&dir), Vec::<PathBuf>::new(), "upload mode wrote nothing");
    // Download Anyway (`Checks::allow`)
    h.unset_flags(TorrentFlags::UPLOAD_MODE);
    h.set_flags(TorrentFlags::AUTO_MANAGED);
    h.resume();
    wait(&mut w, 60, "finished", |a| matches!(a, Alert::TorrentFinished { id: i } if *i == id).then_some(()));
    leech.shutdown();
    seed.shutdown();
    assert_files(&f, &dir);
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(seed_dir);
}

#[test]
fn a_magnet_in_upload_mode_hands_out_its_torrent_file_and_waits() {
    // The Add New Torrent dialog for a magnet: metadata fetched without writing anything, the
    // `.torrent` handed to the GUI, the download started once the user has chosen.
    let f = fixture(None);
    let (seed, seed_dir, port, _) = seeder(&f);
    let dir = temp_dir("leech-magnet-wait");
    let leech = start(None);
    let mut w = Watch::new(leech.handle());
    let uri = format!("magnet:?xt=urn:btih:{}&tr=http%3A%2F%2F127.0.0.1%3A9%2Fannounce", hex(&f.info_hash));
    let mut p = AddTorrentParams::new(TorrentSource::Magnet(uri), dir.to_string_lossy());
    p.flags = TorrentFlags::UPLOAD_MODE;
    leech.handle().add_torrent(p);
    let id = wait(&mut w, 5, "add magnet", |a| match a {
        Alert::TorrentAdded { id, .. } => Some(*id),
        _ => None,
    });
    let h = leech.handle().torrent(id);
    h.post_torrent_file();
    let none = wait(&mut w, 5, "no file yet", |a| match a {
        Alert::TorrentFile { id: i, data } if *i == id => Some(data.clone()),
        _ => None,
    });
    assert!(none.is_none(), "no metadata, no .torrent");
    h.connect_peer(SocketAddr::from(([127, 0, 0, 1], port)));
    wait(&mut w, 30, "metadata", |a| {
        matches!(a, Alert::MetadataReceived { id: i } if *i == id).then_some(())
    });
    h.post_torrent_file();
    let data = wait(&mut w, 5, "torrent file", |a| match a {
        Alert::TorrentFile { id: i, data } if *i == id => data.clone(),
        _ => None,
    });
    let ti = rookparcel_core::metainfo::TorrentInfo::from_bytes(&data).unwrap();
    assert_eq!(ti.info_hash().as_bytes(), &f.info_hash);
    assert_eq!(ti.trackers().len(), 1, "the magnet's tracker is in the file");
    assert_eq!(ti.trackers()[0].url, "http://127.0.0.1:9/announce");
    std::thread::sleep(Duration::from_secs(1));
    w.backlog.clear();
    let st = wait(&mut w, 5, "status", |a| status_of(a, id));
    assert_eq!(st.total_done, 0, "upload mode wrote nothing");
    h.unset_flags(TorrentFlags::UPLOAD_MODE);
    wait(&mut w, 60, "finished", |a| matches!(a, Alert::TorrentFinished { id: i } if *i == id).then_some(()));
    leech.shutdown();
    seed.shutdown();
    assert_files(&f, &dir);
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(seed_dir);
}

#[test]
fn stop_when_ready_stops_a_torrent_once_it_is_checked() {
    let f = fixture(None);
    let (seed, seed_dir, port, _) = seeder(&f);
    let dir = temp_dir("leech-swr");
    let leech = start(None);
    let mut w = Watch::new(leech.handle());
    // a .torrent: queued, checked, then stopped and out of the queue
    let id = add_with_flags(&mut w, &f, &dir, TorrentFlags::AUTO_MANAGED | TorrentFlags::STOP_WHEN_READY);
    wait(&mut w, 10, "paused", |a| matches!(a, Alert::TorrentPaused { id: i } if *i == id).then_some(()));
    let st = wait(&mut w, 5, "status", |a| status_of(a, id));
    assert!(st.flags.contains(TorrentFlags::PAUSED));
    assert!(
        !st.flags.intersects(TorrentFlags::AUTO_MANAGED | TorrentFlags::STOP_WHEN_READY),
        "{:?}",
        st.flags
    );
    assert_eq!(st.state, TorrentState::Downloading);
    leech.handle().remove_torrent(id, rookparcel_core::RemoveFlags::empty());
    wait(&mut w, 5, "removed", |a| {
        matches!(a, Alert::TorrentRemoved { id: i, .. } if *i == id).then_some(())
    });

    // a magnet: its metadata first, then the check, then the stop; nothing downloaded
    let uri = format!("magnet:?xt=urn:btih:{}&x.pe=127.0.0.1:{port}", hex(&f.info_hash));
    let mut p = AddTorrentParams::new(TorrentSource::Magnet(uri), dir.to_string_lossy());
    p.flags = TorrentFlags::STOP_WHEN_READY;
    leech.handle().add_torrent(p);
    let id = wait(&mut w, 5, "add magnet", |a| match a {
        Alert::TorrentAdded { id, .. } => Some(*id),
        _ => None,
    });
    wait(&mut w, 30, "metadata", |a| {
        matches!(a, Alert::MetadataReceived { id: i } if *i == id).then_some(())
    });
    wait(&mut w, 10, "paused", |a| matches!(a, Alert::TorrentPaused { id: i } if *i == id).then_some(()));
    let st = wait(&mut w, 5, "status", |a| status_of(a, id));
    assert!(st.flags.contains(TorrentFlags::PAUSED) && st.has_metadata);
    assert!(st.total_done < f.piece_len as u64 * 2, "stopped before downloading much: {}", st.total_done);
    // setting the flag on a torrent that is ready stops it at once
    let h = leech.handle().torrent(id);
    h.resume();
    wait(&mut w, 10, "resumed", |a| matches!(a, Alert::TorrentResumed { id: i } if *i == id).then_some(()));
    h.set_flags(TorrentFlags::STOP_WHEN_READY);
    wait(&mut w, 10, "paused again", |a| {
        matches!(a, Alert::TorrentPaused { id: i } if *i == id).then_some(())
    });
    leech.shutdown();
    seed.shutdown();
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(seed_dir);
}

/// A session whose DHT bootstraps from `router` (no router: a DHT of its own).
fn start_dht(router: Option<u16>) -> (Session, Watch, u16) {
    let settings = Settings {
        enable_dht: true,
        dht_bootstrap_nodes: router.map_or(String::new(), |p| format!("127.0.0.1:{p}")),
        // re-announce every 2 s, so a lookup that ran before the seed announced comes back soon
        dht_announce_interval: 2,
        ..settings()
    };
    let s = Session::start(SessionParams { settings, state_dir: None, ..Default::default() })
        .expect("session starts");
    let mut w = Watch::new(s.handle());
    let port = listen_port(&mut w);
    // the DHT's UDP socket shares the TCP listen port
    wait(&mut w, 5, "DHT socket", |a| match a {
        Alert::ListenSucceeded { address, protocol } if format!("{protocol:?}") == "Udp" => {
            assert_eq!(address.port(), port);
            Some(())
        }
        _ => None,
    });
    (s, w, port)
}

#[test]
fn trackerless_magnet_finds_its_seed_through_the_dht() {
    // a bootstrap node, a seed announcing to it, and a magnet with nothing but the info-hash
    let f = fixture(None);
    let (router, _rw, router_port) = start_dht(None);
    let seed_dir = temp_dir("dht-seed");
    write_files(&f, &seed_dir);
    let (seed, mut sw, _) = start_dht(Some(router_port));
    let sid = add(&mut sw, &f, &seed_dir);
    wait_state(&mut sw, sid, TorrentState::Seeding, 20);

    let dir = temp_dir("dht-leech");
    let (leech, mut w, _) = start_dht(Some(router_port));
    let id = add_magnet(&mut w, format!("magnet:?xt=urn:btih:{}", hex(&f.info_hash)), &dir);
    let n = wait(&mut w, 30, "DHT peers", |a| match a {
        Alert::DhtReply { id: i, num_peers } if *i == id => Some(*num_peers),
        _ => None,
    });
    assert!(n >= 1);
    wait(&mut w, 30, "metadata", |a| {
        matches!(a, Alert::MetadataReceived { id: i } if *i == id).then_some(())
    });
    wait(&mut w, 60, "finished", |a| matches!(a, Alert::TorrentFinished { id: i } if *i == id).then_some(()));
    leech.handle().post_session_stats();
    let st = wait(&mut w, 5, "stats", |a| match a {
        Alert::SessionStats(s) => Some(*s),
        _ => None,
    });
    assert!(st.dht_nodes >= 1, "the router answered, so it is in the routing table");
    leech.shutdown();
    assert_files(&f, &dir);
    seed.shutdown();
    router.shutdown();
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(seed_dir);
}

#[test]
fn a_torrent_files_dht_nodes_join_the_routing_table() {
    // libtorrent `add_torrent_impl`: a `.torrent`'s `nodes` go to the DHT, host names resolved
    let f = fixture(None);
    let (router, _rw, router_port) = start_dht(None);
    let (leech, mut w, _) = start_dht(None);
    let d = rookparcel_core::bencode::bdecode(&f.torrent[..]).unwrap();
    let mut e = Entry::from_node(d.root().unwrap());
    *e.key("nodes") =
        Entry::List(vec![Entry::List(vec!["localhost".into(), Entry::Int(router_port as i64)])]);
    let dir = temp_dir("dht-nodes");
    let mut p = AddTorrentParams::new(TorrentSource::TorrentFile(e.bencode()), dir.to_string_lossy());
    p.flags = TorrentFlags::PAUSED;
    leech.handle().add_torrent(p);
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        leech.handle().post_session_stats();
        let n = wait(&mut w, 5, "stats", |a| match a {
            Alert::SessionStats(s) => Some(s.dht_nodes),
            _ => None,
        });
        if n >= 1 {
            break;
        }
        assert!(Instant::now() < deadline, "the torrent's node never joined the routing table");
        std::thread::sleep(Duration::from_millis(200));
    }
    leech.shutdown();
    router.shutdown();
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_ip_filter_applies_to_the_dht() {
    // libtorrent 2.1.1 `apply_filter_to_dht`: a ping from a blocked address gets no answer
    let (s, mut w, port) = start_dht(None);
    s.handle().set_ip_filter(loopback_blocked());
    // the stats come back after the filter is set (commands run in order)
    s.handle().post_session_stats();
    wait(&mut w, 5, "stats", |a| matches!(a, Alert::SessionStats(_)).then_some(()));
    let u = UdpSocket::bind("127.0.0.1:0").unwrap();
    u.set_read_timeout(Some(Duration::from_millis(300))).unwrap();
    let ping = b"d1:ad2:id20:aaaaaaaaaaaaaaaaaaaae1:q4:ping1:t2:aa1:y1:qe";
    let to = SocketAddr::from(([127, 0, 0, 1], port));
    let mut buf = [0u8; 1500];
    for _ in 0..5 {
        u.send_to(ping, to).unwrap();
        assert!(u.recv_from(&mut buf).is_err(), "a blocked address was answered");
    }
    // with the setting off the same ping is answered
    s.handle().apply_settings(Settings {
        enable_dht: true,
        dht_bootstrap_nodes: String::new(),
        dht_announce_interval: 2,
        apply_filter_to_dht: false,
        ..settings()
    });
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        assert!(Instant::now() < deadline, "no answer with apply_filter_to_dht off");
        u.send_to(ping, to).unwrap();
        if let Ok((n, _)) = u.recv_from(&mut buf) {
            assert!(buf[..n].starts_with(b"d"));
            break;
        }
    }
    s.shutdown();
}

/// Whether a DHT node answers a ping at `port` within `secs`.
fn dht_answers(port: u16, secs: u64) -> bool {
    let u = UdpSocket::bind("127.0.0.1:0").unwrap();
    u.set_read_timeout(Some(Duration::from_millis(200))).unwrap();
    let ping = b"d1:ad2:id20:aaaaaaaaaaaaaaaaaaaae1:q4:ping1:t2:aa1:y1:qe";
    let to = SocketAddr::from(([127, 0, 0, 1], port));
    let mut buf = [0u8; 1500];
    let deadline = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < deadline {
        let _ = u.send_to(ping, to);
        match u.recv_from(&mut buf) {
            Ok((n, _)) if buf[..n].starts_with(b"d") => return true,
            // Windows reports a closed port at once
            _ => std::thread::sleep(Duration::from_millis(50)),
        }
    }
    false
}

/// The port of the next UDP listen socket opened.
fn udp_listen_port(w: &mut Watch) -> u16 {
    wait(w, 10, "UDP socket", |a| match a {
        Alert::ListenSucceeded { address, protocol } if format!("{protocol:?}") == "Udp" => {
            Some(address.port())
        }
        _ => None,
    })
}

/// Bug hunt 2026-11-21 #3: `enable_dht` switched in a running session starts and stops the
/// node (libtorrent `update_dht`). With uTP on, the UDP socket stays open throughout; without
/// it, the socket opens and closes with the DHT. A stop saves the node's state.
#[test]
fn the_dht_is_switched_on_and_off_in_a_running_session() {
    for utp in [true, false] {
        let state = temp_dir("dht-switch");
        let off = Settings {
            enable_dht: false,
            dht_bootstrap_nodes: String::new(),
            enable_incoming_utp: utp,
            enable_outgoing_utp: utp,
            ..settings()
        };
        let on = Settings { enable_dht: true, ..off.clone() };
        let s = Session::start(SessionParams {
            settings: off.clone(),
            state_dir: Some(state.clone()),
            ..Default::default()
        })
        .expect("session starts");
        let mut w = Watch::new(s.handle());
        let mut port = listen_port(&mut w);
        // commands run in order: the stats come back once the settings are applied
        let applied = |w: &mut Watch| {
            w.h.post_session_stats();
            wait(w, 5, "stats", |a| matches!(a, Alert::SessionStats(_)).then_some(()));
        };
        if utp {
            assert!(!dht_answers(port, 1), "uTP: the DHT is off at the start");
        }
        for round in 0..2 {
            s.handle().apply_settings(on.clone());
            if !utp {
                port = udp_listen_port(&mut w);
            }
            assert!(dht_answers(port, 10), "uTP {utp}, round {round}: switched on, the DHT answers");
            let _ = std::fs::remove_file(state.join("dht_state.dat"));
            s.handle().apply_settings(off.clone());
            applied(&mut w);
            assert!(
                state.join("dht_state.dat").exists(),
                "uTP {utp}, round {round}: the stop saved the state"
            );
            assert!(!dht_answers(port, 1), "uTP {utp}, round {round}: switched off, the DHT is quiet");
        }
        s.shutdown();
        let _ = std::fs::remove_dir_all(state);
    }
}

/// Bug hunt 2026-11-21 #3: switched on, a DHT whose bootstrap router is a host name starts
/// once the name resolves, and bootstraps from the router; switched off it is quiet, and on
/// again it starts with the routers resolved again (not twice over).
#[test]
fn a_dht_switched_on_bootstraps_from_a_named_router() {
    let (router, _rw, router_port) = start_dht(None);
    let off = Settings {
        enable_dht: false,
        dht_bootstrap_nodes: format!("localhost:{router_port}"),
        dht_announce_interval: 2,
        ..settings()
    };
    let s = Session::start(SessionParams { settings: off.clone(), state_dir: None, ..Default::default() })
        .expect("session starts");
    let mut w = Watch::new(s.handle());
    // uTP keeps the UDP socket on the listen port
    let port = listen_port(&mut w);
    let mut routers = Vec::new();
    for round in 0..2 {
        s.handle().apply_settings(Settings { enable_dht: true, ..off.clone() });
        let mut started = None;
        wait(&mut w, 20, "the DHT's bootstrap", |a| match a {
            Alert::Log { id: None, message } if message.starts_with("DHT started") => {
                started = Some(message.clone());
                None
            }
            Alert::DhtBootstrap => Some(()),
            _ => None,
        });
        let started = started.expect("the start is logged before the bootstrap");
        assert!(!started.contains("(0 bootstrap routers)"), "round {round}: {started}");
        routers.push(started);
        assert!(dht_answers(port, 5), "round {round}: switched on, the DHT answers");
        s.handle().apply_settings(off.clone());
        s.handle().post_session_stats();
        let n = wait(&mut w, 5, "stats", |a| match a {
            Alert::SessionStats(s) => Some(s.dht_nodes),
            _ => None,
        });
        assert_eq!(n, 0, "round {round}: switched off");
        assert!(!dht_answers(port, 1), "round {round}: switched off, the DHT is quiet");
    }
    assert_eq!(routers[0], routers[1], "the second start has the same routers");
    s.shutdown();
    router.shutdown();
}

/// SEC-18: before the metadata arrives, `dn=` is the torrent's name, and Open Folder joins it to
/// the save path; a UNC, absolute or `..` name must not point outside it.
#[test]
fn magnet_display_name_stays_inside_the_save_path() {
    let dir = temp_dir("magnet-dn");
    let leech = start(None);
    let mut w = Watch::new(leech.handle());
    let cases = [
        ("%5C%5Cattacker%5Cshare%5Cx", None),
        ("C%3A%5CWindows", None),
        ("%2Fetc%2Fpasswd", Some("etcpasswd")),
        ("..", Some("")),
        ("a%22b%2F..%2F..", None),
    ];
    for (i, (dn, expected)) in cases.iter().enumerate() {
        let uri = format!("magnet:?xt=urn:btih:{:040x}&dn={dn}", 0xa0 + i);
        let id = add_magnet(&mut w, uri, &dir);
        let st = wait_state(&mut w, id, TorrentState::DownloadingMetadata, 10);
        assert!(!st.name.contains(['/', '\\']), "{dn}: {}", st.name);
        assert!(!cfg!(windows) || !st.name.contains([':', '"']), "{dn}: {}", st.name);
        assert_ne!(st.name, "..", "{dn}");
        assert_eq!(dir.join(&st.name).parent(), Some(dir.as_path()), "{dn}: {}", st.name);
        if let Some(expected) = expected {
            let expected =
                if expected.is_empty() { format!("{:040x}", 0xa0 + i) } else { expected.to_string() };
            assert_eq!(st.name, expected, "{dn}");
        }
    }
    leech.shutdown();
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn magnet_without_peers_survives_a_restart_then_downloads() {
    let f = fixture(None);
    let dir = temp_dir("leech-magnet2");
    let state = temp_dir("state-magnet2");
    let uri = format!("magnet:?xt=urn:btih:{}", hex(&f.info_hash));
    {
        let leech = start(Some(state.clone()));
        let mut w = Watch::new(leech.handle());
        let id = add_magnet(&mut w, uri, &dir);
        let st = wait_state(&mut w, id, TorrentState::DownloadingMetadata, 10);
        assert_eq!(st.name, hex(&f.info_hash), "without dn= the info-hash is the name");
        leech.shutdown();
    }
    let (seed, seed_dir, port, _) = seeder(&f);
    let leech = start(Some(state.clone()));
    let mut w = Watch::new(leech.handle());
    let id = first_restored(&mut w).id;
    wait_state(&mut w, id, TorrentState::DownloadingMetadata, 10);
    leech.handle().torrent(id).connect_peer(SocketAddr::from(([127, 0, 0, 1], port)));
    wait(&mut w, 60, "finished", |a| matches!(a, Alert::TorrentFinished { id: i } if *i == id).then_some(()));
    let st = wait_state(&mut w, id, TorrentState::Seeding, 10);
    assert_eq!(st.name, "swarm-test");
    leech.shutdown();
    seed.shutdown();
    assert_files(&f, &dir);
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(state);
    let _ = std::fs::remove_dir_all(seed_dir);
}

/// The peers saved in resume data stay in their compact form while the torrent is stopped (the
/// status still counts them) and are connected to when it starts: a stopped leech that knew
/// the seed is restarted, resumed, and downloads without being told where the seed is.
#[test]
fn saved_peers_are_connected_after_a_restart() {
    let f = fixture(None);
    let (seed, seed_dir, port, _) = seeder(&f);
    let dir = temp_dir("leech-saved-peers");
    let state = temp_dir("state-saved-peers");
    {
        let leech = start(Some(state.clone()));
        let mut w = Watch::new(leech.handle());
        let mut p =
            AddTorrentParams::new(TorrentSource::TorrentFile(f.torrent.clone()), dir.to_string_lossy());
        p.flags = TorrentFlags::PAUSED;
        leech.handle().add_torrent(p);
        let id = wait(&mut w, 5, "add", |a| match a {
            Alert::TorrentAdded { id, .. } => Some(*id),
            _ => None,
        });
        // a stopped torrent only learns the peer
        leech.handle().torrent(id).connect_peer(SocketAddr::from(([127, 0, 0, 1], port)));
        leech.shutdown();
    }
    let leech = start(Some(state.clone()));
    let mut w = Watch::new(leech.handle());
    let st = first_restored(&mut w);
    assert!(st.flags.contains(TorrentFlags::PAUSED), "{st:?}");
    assert_eq!((st.list_peers, st.num_peers), (1, 0), "{st:?}");
    leech.handle().torrent(st.id).resume();
    wait(&mut w, 60, "finished", |a| {
        matches!(a, Alert::TorrentFinished { id: i } if *i == st.id).then_some(())
    });
    leech.shutdown();
    seed.shutdown();
    assert_files(&f, &dir);
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(state);
    let _ = std::fs::remove_dir_all(seed_dir);
}

/// The Add dialog for a magnet with "Start torrent" unchecked: the magnet joins in upload mode
/// and fetches its metadata from its `x.pe` peer, then OK stops it (pause, then leave upload
/// mode: `AddChoice::apply_to_torrent`). Started later, it connects to that peer again at once,
/// as with libtorrent, where the pause has closed the connection before leaving upload mode
/// resets every peer's reconnect delay. The close used to be recorded after the reset, so the
/// peer waited out `min_reconnect_time` (an hour here: for good).
#[test]
fn a_magnet_stopped_once_its_metadata_is_in_reconnects_to_its_peer_when_started() {
    let f = fixture(None);
    let (seed, seed_dir, port, _) = seeder(&f);
    let dir = temp_dir("leech-magnet-stopped");
    let state = temp_dir("state-magnet-stopped");
    let leech = Session::start(SessionParams {
        settings: Settings { min_reconnect_time: 3600, ..settings() },
        state_dir: Some(state.clone()),
        ..Default::default()
    })
    .expect("session starts");
    let mut w = Watch::new(leech.handle());
    let uri = format!("magnet:?xt=urn:btih:{}&x.pe=127.0.0.1:{port}", hex(&f.info_hash));
    let mut p = AddTorrentParams::new(TorrentSource::Magnet(uri), dir.to_string_lossy());
    // `AwaitingMetadata::prepare`: running, outside the queue, writing nothing
    p.flags = (p.flags | TorrentFlags::UPLOAD_MODE) & !(TorrentFlags::AUTO_MANAGED | TorrentFlags::PAUSED);
    leech.handle().add_torrent(p);
    let id = wait(&mut w, 5, "add magnet", |a| match a {
        Alert::TorrentAdded { id, .. } => Some(*id),
        _ => None,
    });
    wait(&mut w, 30, "metadata", |a| {
        matches!(a, Alert::MetadataReceived { id: i } if *i == id).then_some(())
    });
    let h = leech.handle().torrent(id);
    h.pause();
    h.unset_flags(TorrentFlags::UPLOAD_MODE);
    let st = wait(&mut w, 10, "stopped", |a| {
        status_of(a, id).filter(|s| s.flags.contains(TorrentFlags::PAUSED) && s.num_peers == 0)
    });
    assert!(!st.flags.contains(TorrentFlags::UPLOAD_MODE));
    assert_eq!((st.list_peers, st.total_done), (1, 0), "{st:?}");
    // Start (`actions::start`)
    h.set_flags(TorrentFlags::AUTO_MANAGED);
    h.resume();
    wait(&mut w, 30, "finished", |a| matches!(a, Alert::TorrentFinished { id: i } if *i == id).then_some(()));
    leech.shutdown();
    seed.shutdown();
    assert_files(&f, &dir);
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(state);
    let _ = std::fs::remove_dir_all(seed_dir);
}

/// A magnet added stopped keeps its `x.pe` peer, in the session and in the store: restarted,
/// then started, it fetches its metadata from that peer and downloads.
#[test]
fn a_magnet_added_stopped_keeps_its_peer_across_a_restart() {
    let f = fixture(None);
    let (seed, seed_dir, port, _) = seeder(&f);
    let dir = temp_dir("leech-magnet-added-stopped");
    let state = temp_dir("state-magnet-added-stopped");
    {
        let leech = start(Some(state.clone()));
        let mut w = Watch::new(leech.handle());
        let uri = format!("magnet:?xt=urn:btih:{}&x.pe=127.0.0.1:{port}", hex(&f.info_hash));
        let mut p = AddTorrentParams::new(TorrentSource::Magnet(uri), dir.to_string_lossy());
        // Preferences' "add stopped" (`GuiOptions::apply_to_new`)
        p.flags = p.flags & !TorrentFlags::AUTO_MANAGED | TorrentFlags::PAUSED;
        leech.handle().add_torrent(p);
        let id = wait(&mut w, 5, "add magnet", |a| match a {
            Alert::TorrentAdded { id, .. } => Some(*id),
            _ => None,
        });
        let st = wait(&mut w, 5, "status", |a| status_of(a, id));
        assert_eq!((st.state, st.list_peers, st.num_peers), (TorrentState::DownloadingMetadata, 1, 0));
        leech.shutdown();
    }
    let leech = start(Some(state.clone()));
    let mut w = Watch::new(leech.handle());
    let st = first_restored(&mut w);
    assert!(st.flags.contains(TorrentFlags::PAUSED), "{st:?}");
    assert_eq!((st.list_peers, st.num_peers), (1, 0), "{st:?}");
    let h = leech.handle().torrent(st.id);
    h.set_flags(TorrentFlags::AUTO_MANAGED);
    h.resume();
    wait(&mut w, 30, "metadata", |a| {
        matches!(a, Alert::MetadataReceived { id: i } if *i == st.id).then_some(())
    });
    wait(&mut w, 60, "finished", |a| {
        matches!(a, Alert::TorrentFinished { id: i } if *i == st.id).then_some(())
    });
    leech.shutdown();
    seed.shutdown();
    assert_files(&f, &dir);
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(state);
    let _ = std::fs::remove_dir_all(seed_dir);
}

#[test]
fn bad_magnets_and_garbage_are_rejected_cleanly() {
    let s = start(None);
    let mut w = Watch::new(s.handle());
    let h = s.handle();
    h.add_torrent(AddTorrentParams::new(TorrentSource::TorrentFile(b"garbage".to_vec()), "."));
    h.add_torrent(AddTorrentParams::new(
        TorrentSource::Magnet("magnet:?xt=urn:btih:not-a-hash&dn=x".into()),
        ".",
    ));
    let mut failures = 0;
    wait(&mut w, 5, "two failures", |a| {
        if matches!(a, Alert::AddTorrentFailed { .. }) {
            failures += 1;
        }
        (failures == 2).then_some(())
    });
    s.shutdown();
}

/// A full alert queue drops the `StateUpdate`; its torrents must show up in a later update
/// (they only appear in updates while marked changed). Seen first in the GUI with 10,000 saved
/// torrents: the restore alerts filled the queue and the list stayed empty.
#[test]
fn dropped_state_updates_are_reported_again() {
    const N: usize = 20;
    let settings = Settings { alert_queue_size: 2, ..settings() };
    let s = Session::start(SessionParams { settings, state_dir: None, ..Default::default() })
        .expect("session starts");
    let h = s.handle();
    let dir = temp_dir("dropped-updates");
    for i in 0..N {
        let mut info = Entry::new_dict();
        *info.key("length") = Entry::Int(1000);
        *info.key("name") = Entry::Bytes(format!("t{i}").into_bytes());
        *info.key("piece length") = Entry::Int(PIECE as i64);
        *info.key("pieces") = Entry::Bytes(Sha1::digest(&[0u8; 1000]).0.to_vec());
        let mut t = Entry::new_dict();
        *t.key("info") = info;
        let mut p = AddTorrentParams::new(TorrentSource::TorrentFile(t.bencode()), dir.to_string_lossy());
        p.flags = TorrentFlags::PAUSED;
        h.add_torrent(p);
    }
    // Nobody pops alerts: the add alerts fill the queue, so this update is dropped.
    std::thread::sleep(Duration::from_millis(500));
    h.post_torrent_updates();
    std::thread::sleep(Duration::from_millis(500));
    let mut alerts = Vec::new();
    h.pop_alerts(&mut alerts);
    assert!(matches!(alerts.first(), Some(Alert::AlertsDropped { .. })), "the queue should have overflowed");

    let mut seen = std::collections::HashSet::new();
    let deadline = Instant::now() + Duration::from_secs(10);
    while seen.len() < N && Instant::now() < deadline {
        h.post_torrent_updates();
        std::thread::sleep(Duration::from_millis(100));
        h.pop_alerts(&mut alerts);
        for a in &alerts {
            if let Alert::StateUpdate(v) = a {
                seen.extend(v.iter().map(|st| st.id));
            }
        }
    }
    s.shutdown();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(seen.len(), N, "torrents from the dropped update never came back");
}

#[test]
fn a_leech_finds_another_through_the_seeds_peer_exchange() {
    // A and B want nothing, so neither finishes a download and drops its peers mid-test. A
    // connects to the seed; B connects only to the seed and must learn A's listen address from
    // the seed's ut_pex message. A has PEX off: were it to learn B's address too, the two would
    // race to connect each other and the duplicate-connection rule could keep A's connection,
    // which B sees as incoming (a coin flip on the peer ids).
    let f = fixture(None);
    let (seed, seed_dir, seed_port, _) = seeder(&f);
    let seed_addr = SocketAddr::from(([127, 0, 0, 1], seed_port));

    let a_dir = temp_dir("pex-a");
    let a = start(None);
    let mut aw = Watch::new(a.handle());
    let a_port = listen_port(&mut aw);
    let a_id =
        add_with_flags(&mut aw, &f, &a_dir, TorrentFlags::DEFAULT_DONT_DOWNLOAD | TorrentFlags::DISABLE_PEX);
    a.handle().torrent(a_id).connect_peer(seed_addr);

    let b_dir = temp_dir("pex-b");
    let b = start(None);
    let mut bw = Watch::new(b.handle());
    let b_id = add_wanting_nothing(&mut bw, &f, &b_dir);
    // Give the seed a moment to finish A's handshake, so B's first PEX list includes it.
    std::thread::sleep(Duration::from_millis(500));
    b.handle().torrent(b_id).connect_peer(seed_addr);

    let a_addr = SocketAddr::from(([127, 0, 0, 1], a_port));
    let deadline = Instant::now() + Duration::from_secs(30);
    let found = loop {
        b.handle().torrent(b_id).post_peer_info();
        let peers = wait(&mut bw, 5, "peer info", |al| match al {
            Alert::PeerInfo { id, peers } if *id == b_id => Some(peers.clone()),
            _ => None,
        });
        if let Some(p) = peers.iter().find(|p| p.ip == a_addr) {
            break p.clone();
        }
        assert!(Instant::now() < deadline, "B never connected to A; peers: {peers:#?}");
        std::thread::sleep(Duration::from_millis(200));
    };
    assert!(found.source.contains(PeerSource::PEX), "learned through PEX: {:?}", found.source);
    b.shutdown();
    a.shutdown();
    seed.shutdown();
    for d in [a_dir, b_dir, seed_dir] {
        let _ = std::fs::remove_dir_all(d);
    }
}

#[test]
fn a_new_peer_gets_download_quota_while_another_saturates_the_limit() {
    // The leech downloads from seed A at a 20 kB/s limit, so A's socket always has more data
    // than a tick's quota. Seed B, connected later, must still get quota to read its handshake
    // (it used to sit in the handshake until it timed out, as the real-swarm DHT and PEX peers
    // did, because A was served first and took everything).
    let f = fixture(None);
    let (seed_a, a_dir, a_port, _) = seeder(&f);
    let (seed_b, b_dir, b_port, _) = seeder(&f);
    let dir = temp_dir("limited");
    let leech = Session::start(SessionParams {
        settings: Settings { download_rate_limit: 20_000, ..settings() },
        state_dir: None,
        ..Default::default()
    })
    .expect("session starts");
    let mut w = Watch::new(leech.handle());
    let id = add(&mut w, &f, &dir);
    wait_state(&mut w, id, TorrentState::Downloading, 10);
    leech.handle().torrent(id).connect_peer(SocketAddr::from(([127, 0, 0, 1], a_port)));
    wait(&mut w, 10, "payload from A", |a| {
        status_of(a, id).filter(|s| s.total_payload_download > 64 * 1024).map(|_| ())
    });

    let b_addr = SocketAddr::from(([127, 0, 0, 1], b_port));
    leech.handle().torrent(id).connect_peer(b_addr);
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        leech.handle().torrent(id).post_peer_info();
        let peers = wait(&mut w, 5, "peer info", |al| match al {
            Alert::PeerInfo { id: i, peers } if *i == id => Some(peers.clone()),
            _ => None,
        });
        let b = peers.iter().find(|p| p.ip == b_addr);
        if b.is_some_and(|p| {
            !p.flags.contains(PeerFlags::CONNECTING) && !p.flags.contains(PeerFlags::HANDSHAKE)
        }) {
            break;
        }
        assert!(Instant::now() < deadline, "B never got past the handshake; peers: {peers:#?}");
        std::thread::sleep(Duration::from_millis(200));
    }
    leech.shutdown();
    seed_a.shutdown();
    seed_b.shutdown();
    for d in [dir, a_dir, b_dir] {
        let _ = std::fs::remove_dir_all(d);
    }
}

fn add_wanting_nothing(w: &mut Watch, f: &Fixture, dir: &Path) -> TorrentId {
    add_with_flags(w, f, dir, TorrentFlags::DEFAULT_DONT_DOWNLOAD)
}

fn add_with_flags(w: &mut Watch, f: &Fixture, dir: &Path, flags: TorrentFlags) -> TorrentId {
    let mut p = AddTorrentParams::new(TorrentSource::TorrentFile(f.torrent.clone()), dir.to_string_lossy());
    p.flags = flags;
    w.h.add_torrent(p);
    wait(w, 5, "add", |a| match a {
        Alert::TorrentAdded { id, .. } => Some(*id),
        Alert::AddTorrentFailed { error, .. } => panic!("add failed: {error}"),
        _ => None,
    })
}

#[test]
fn a_leech_finds_the_seed_through_local_service_discovery() {
    // No tracker, no DHT and no connect_peer: the two sessions must find each other through
    // their BEP 14 multicast announces on the loopback interface.
    let lsd = || {
        Session::start(SessionParams {
            settings: Settings { enable_lsd: true, ..settings() },
            state_dir: None,
            ..Default::default()
        })
        .expect("session starts")
    };
    // an info-hash of its own, so no other test's session takes part
    let f = fixture_padded(None, 77);
    let seed_dir = temp_dir("lsd-seed");
    write_files(&f, &seed_dir);
    let seed = lsd();
    let mut sw = Watch::new(seed.handle());
    let seed_id = add(&mut sw, &f, &seed_dir);
    wait_state(&mut sw, seed_id, TorrentState::Seeding, 20);

    let dir = temp_dir("lsd-leech");
    let leech = lsd();
    let mut w = Watch::new(leech.handle());
    let id = add(&mut w, &f, &dir);
    let mut leech_heard_seed = false;
    wait(&mut w, 60, "finished", |a| match a {
        Alert::LsdPeer { id: i, .. } if *i == id => {
            leech_heard_seed = true;
            None
        }
        Alert::TorrentFinished { id: i } if *i == id => Some(()),
        _ => None,
    });
    if !leech_heard_seed {
        // the seed heard the leech's announce and connected to it
        wait(&mut sw, 5, "LSD peer on the seed", |a| {
            matches!(a, Alert::LsdPeer { id, .. } if *id == seed_id).then_some(())
        });
    }
    leech.shutdown();
    seed.shutdown();
    assert_files(&f, &dir);
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(seed_dir);
}

#[test]
fn a_second_connection_to_the_same_peer_is_closed() {
    // The seed listens on every IPv4 address; the leech reaches it at two loopback addresses.
    // Both handshakes carry the seed's peer-id, so one connection must go (libtorrent
    // `duplicate_peer_id`), and both ends must agree on which.
    let f = fixture(None);
    let seed_dir = temp_dir("dup-seed");
    write_files(&f, &seed_dir);
    let seed = Session::start(SessionParams {
        settings: Settings { listen_interfaces: "0.0.0.0:0".into(), ..settings() },
        state_dir: None,
        ..Default::default()
    })
    .expect("session starts");
    let mut sw = Watch::new(seed.handle());
    let port = listen_port(&mut sw);
    let seed_id = add_wanting_nothing(&mut sw, &f, &seed_dir);
    wait_state(&mut sw, seed_id, TorrentState::Seeding, 20);
    let dir = temp_dir("dup-leech");
    let leech = start(None);
    let mut w = Watch::new(leech.handle());
    let id = add_wanting_nothing(&mut w, &f, &dir);
    wait_state(&mut w, id, TorrentState::Finished, 10);
    // (FreeBSD answers only on 127.0.0.1; the test then sees a single connection anyway)
    leech.handle().torrent(id).connect_peer(SocketAddr::from(([127, 0, 0, 1], port)));
    leech.handle().torrent(id).connect_peer(SocketAddr::from(([127, 0, 0, 2], port)));
    std::thread::sleep(Duration::from_secs(2));
    let connected = |w: &mut Watch, s: &Session, id: TorrentId| {
        s.handle().torrent(id).post_peer_info();
        let peers = wait(w, 5, "peer info", |a| match a {
            Alert::PeerInfo { id: i, peers } if *i == id => Some(peers.clone()),
            _ => None,
        });
        peers
            .into_iter()
            .filter(|p| !p.flags.intersects(PeerFlags::CONNECTING | PeerFlags::HANDSHAKE))
            .count()
    };
    assert_eq!(connected(&mut w, &leech, id), 1, "leech side");
    assert_eq!(connected(&mut sw, &seed, seed_id), 1, "seed side");
    leech.shutdown();
    seed.shutdown();
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(seed_dir);
}

#[test]
fn disconnects_are_posted_with_their_reason_when_the_mask_asks() {
    // libtorrent `peer_disconnected_alert`, in the connect category: off by default, so the seed
    // posts none; the other seed asks for it and sees the two seeds part, then a refused connect
    let f = fixture(None);
    let (seed, seed_dir, port, _) = seeder(&f);
    let sw = Watch::new(seed.handle());
    let dir = temp_dir("disconnect-seed");
    write_files(&f, &dir);
    let (other, mut w, _) = start_with(|s| {
        s.alert_mask |= rookparcel_core::AlertCategory::CONNECT.bits();
        // a refused TCP connect is reported at once; a uTP one would wait for its timeout
        s.enable_outgoing_utp = false;
    });
    let id = add(&mut w, &f, &dir);
    wait_state(&mut w, id, TorrentState::Seeding, 20);
    let seed_addr = SocketAddr::from(([127, 0, 0, 1], port));
    other.handle().torrent(id).connect_peer(seed_addr);
    let (reason, error, utp) = wait(&mut w, 15, "the seeds parting", |a| match a {
        Alert::PeerDisconnected { id: Some(i), addr, reason, error, utp, .. }
            if *i == id && *addr == seed_addr =>
        {
            Some((reason.clone(), *error, *utp))
        }
        _ => None,
    });
    // whichever side reads the other's bitfield first closes; the other may see it close
    assert!(reason == "both sides are seeds" || reason == "connection closed by peer", "{reason}");
    assert!(!error && !utp, "{reason}");

    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    other.handle().torrent(id).connect_peer(closed);
    let (reason, error) = wait(&mut w, 15, "a refused connect", |a| match a {
        Alert::PeerDisconnected { addr, reason, error, .. } if *addr == closed => {
            Some((reason.clone(), *error))
        }
        _ => None,
    });
    assert!(error && reason.starts_with("connect failed"), "{reason}");

    let mut alerts = Vec::new();
    sw.h.pop_alerts(&mut alerts);
    assert!(
        !alerts.iter().any(|a| matches!(a, Alert::PeerDisconnected { .. })),
        "the default mask posts none"
    );
    other.shutdown();
    seed.shutdown();
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(seed_dir);
}

#[test]
fn the_announce_limits_leave_the_last_running_torrents_out() {
    // libtorrent `auto_manage_torrents`: of the running auto-managed torrents the first
    // `active_tracker_limit` announce to their trackers, the first `active_lsd_limit` on LSD,
    // the first `active_dht_limit` on the DHT; a forced torrent announces everywhere
    let dir = temp_dir("announce-limits");
    // three torrents of the same files (the padding gives each its own info-hash)
    let fixtures: Vec<Fixture> = (1..=3).map(|n| fixture_padded(None, n)).collect();
    write_files(&fixtures[0], &dir);
    let limits = Settings {
        // a DHT without routers: loopback only
        enable_dht: true,
        dht_bootstrap_nodes: String::new(),
        active_tracker_limit: 1,
        active_lsd_limit: 2,
        active_dht_limit: -1,
        auto_manage_interval: 1,
        ..settings()
    };
    let (s, mut w, _) = start_with(|s| *s = limits.clone());
    let ids: Vec<TorrentId> =
        fixtures.iter().map(|f| add_with_flags(&mut w, f, &dir, TorrentFlags::AUTO_MANAGED)).collect();
    // the latest status of each, until the counts are as expected
    let mut latest: std::collections::HashMap<TorrentId, TorrentStatus> = std::collections::HashMap::new();
    let mut counts = |w: &mut Watch, want: (usize, usize, usize), what: &str| {
        wait(w, 20, what, |a| {
            for id in &ids {
                if let Some(st) = status_of(a, *id) {
                    latest.insert(*id, st);
                }
            }
            let seeding =
                latest.len() == ids.len() && latest.values().all(|st| st.state == TorrentState::Seeding);
            let count = |f: fn(&TorrentStatus) -> bool| latest.values().filter(|st| f(st)).count();
            let got = (
                count(|st| st.announcing_to_trackers),
                count(|st| st.announcing_to_lsd),
                count(|st| st.announcing_to_dht),
            );
            (seeding && got == want).then_some(())
        });
        latest.clone()
    };
    let st = counts(&mut w, (1, 2, 3), "one tracker, two LSD and three DHT announcers");
    // forcing one that was left out of the trackers makes it announce there too, and frees the
    // auto-managed slot it held for the first of the others
    let left_out = *st.iter().find(|(_, st)| !st.announcing_to_trackers).expect("one is left out").0;
    s.handle().torrent(left_out).unset_flags(TorrentFlags::AUTO_MANAGED);
    let st = counts(&mut w, (2, 3, 3), "the forced torrent announcing too");
    assert!(st[&left_out].announcing_to_trackers && st[&left_out].announcing_to_lsd);
    // follow-up of bug hunt 2026-11-21 #3: none announces on a DHT switched off (libtorrent
    // `should_announce_dht`), and all do again once it is back on
    s.handle().apply_settings(Settings { enable_dht: false, ..limits.clone() });
    counts(&mut w, (2, 3, 0), "no DHT announcer with the DHT off");
    s.handle().apply_settings(limits);
    counts(&mut w, (2, 3, 3), "three DHT announcers again");
    s.shutdown();
    let _ = std::fs::remove_dir_all(dir);
}

// --- MSE/PE protocol encryption ------------------------------------------------------------------

fn start_with(f: impl FnOnce(&mut Settings)) -> (Session, Watch, u16) {
    let mut settings = settings();
    f(&mut settings);
    let s = Session::start(SessionParams { settings, state_dir: None, ..Default::default() })
        .expect("session starts");
    let mut w = Watch::new(s.handle());
    let port = listen_port(&mut w);
    (s, w, port)
}

fn forced_rc4(s: &mut Settings) {
    s.out_enc_policy = EncPolicy::Forced;
    s.in_enc_policy = EncPolicy::Forced;
    s.allowed_enc_level = EncLevel::Rc4;
}

fn forced_any(s: &mut Settings) {
    s.out_enc_policy = EncPolicy::Forced;
    s.in_enc_policy = EncPolicy::Forced;
}

fn disabled(s: &mut Settings) {
    s.out_enc_policy = EncPolicy::Disabled;
    s.in_enc_policy = EncPolicy::Disabled;
}

/// The flags of the torrent's connected (past the handshake) peers.
fn connected_peer_flags(w: &mut Watch, id: TorrentId) -> Vec<PeerFlags> {
    w.h.torrent(id).post_peer_info();
    let peers = wait(w, 5, "peer info", |a| match a {
        Alert::PeerInfo { id: i, peers } if *i == id => Some(peers.clone()),
        _ => None,
    });
    peers
        .into_iter()
        .filter(|p| !p.flags.intersects(PeerFlags::CONNECTING | PeerFlags::HANDSHAKE))
        .map(|p| p.flags)
        .collect()
}

/// A seed and a leech with the given settings; the leech connects to the seed and must finish.
/// Returns the leech's view of the seed connection and the seed's view of the leech.
fn encrypted_download(
    seed_settings: fn(&mut Settings),
    leech_settings: fn(&mut Settings),
) -> (PeerFlags, PeerFlags) {
    let f = fixture(None);
    let seed_dir = temp_dir("enc-seed");
    write_files(&f, &seed_dir);
    let (seed, mut sw, port) = start_with(seed_settings);
    let seed_id = add(&mut sw, &f, &seed_dir);
    wait_state(&mut sw, seed_id, TorrentState::Seeding, 20);
    let dir = temp_dir("enc-leech");
    // Slow enough that the connection can be looked at while it lasts.
    let (leech, mut w, _) = start_with(|s| {
        leech_settings(s);
        s.download_rate_limit = 300_000;
    });
    let id = add(&mut w, &f, &dir);
    wait_state(&mut w, id, TorrentState::Downloading, 10);
    leech.handle().torrent(id).connect_peer(SocketAddr::from(([127, 0, 0, 1], port)));
    // Both views of the connection while it lasts: once the leech is a seed too, the
    // connection is redundant and closed.
    let deadline = Instant::now() + Duration::from_secs(30);
    let (mut leech_view, mut seed_view) = (Vec::new(), Vec::new());
    while Instant::now() < deadline && (leech_view.is_empty() || seed_view.is_empty()) {
        if leech_view.is_empty() {
            leech_view = connected_peer_flags(&mut w, id);
        }
        if seed_view.is_empty() {
            seed_view = connected_peer_flags(&mut sw, seed_id);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(leech_view.len(), 1, "leech side: {leech_view:?}");
    assert_eq!(seed_view.len(), 1, "seed side: {seed_view:?}");
    wait(&mut w, 60, "finished", |a| matches!(a, Alert::TorrentFinished { id: i } if *i == id).then_some(()));
    let st = wait_state(&mut w, id, TorrentState::Seeding, 10);
    assert_eq!(st.total_failed_bytes, 0);
    leech.shutdown();
    seed.shutdown();
    assert_files(&f, &dir);
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(seed_dir);
    (leech_view[0], seed_view[0])
}

#[test]
fn forced_encryption_on_both_sides_downloads_over_rc4() {
    let (leech_view, seed_view) = encrypted_download(forced_rc4, forced_rc4);
    assert!(leech_view.contains(PeerFlags::RC4_ENCRYPTED), "{leech_view:?}");
    assert!(seed_view.contains(PeerFlags::RC4_ENCRYPTED), "{seed_view:?}");
}

#[test]
fn forced_encryption_with_both_levels_allowed_agrees_on_a_plaintext_stream() {
    // Both offer plaintext and RC4; without `prefer_rc4` the responder keeps the lower bit, so
    // the handshake is encrypted and the payload is not (libtorrent `plaintext_encrypted`).
    let (leech_view, seed_view) = encrypted_download(forced_any, forced_any);
    assert!(leech_view.contains(PeerFlags::PLAINTEXT_ENCRYPTED), "{leech_view:?}");
    assert!(!leech_view.contains(PeerFlags::RC4_ENCRYPTED), "{leech_view:?}");
    assert!(seed_view.contains(PeerFlags::PLAINTEXT_ENCRYPTED), "{seed_view:?}");
}

#[test]
fn an_enabled_leech_retries_with_encryption_when_a_forced_seed_refuses_plaintext() {
    // `Enabled` (the default) tries plaintext first with a peer it knows nothing about; the
    // seed closes that connection ("no incoming plaintext connections allowed"), and the leech
    // reconnects at once with the encrypted handshake (libtorrent's `pe_support` toggle and
    // `fast_reconnect`).
    let (leech_view, seed_view) = encrypted_download(forced_rc4, |_| {});
    assert!(leech_view.contains(PeerFlags::RC4_ENCRYPTED), "{leech_view:?}");
    assert!(seed_view.contains(PeerFlags::RC4_ENCRYPTED), "{seed_view:?}");
}

#[test]
fn enabled_peers_talk_plaintext_with_a_disabled_peer_in_either_direction() {
    let plain =
        |flags: PeerFlags| !flags.intersects(PeerFlags::RC4_ENCRYPTED | PeerFlags::PLAINTEXT_ENCRYPTED);
    let (leech_view, seed_view) = encrypted_download(disabled, |_| {});
    assert!(plain(leech_view) && plain(seed_view), "{leech_view:?} {seed_view:?}");
    let (leech_view, seed_view) = encrypted_download(|_| {}, disabled);
    assert!(plain(leech_view) && plain(seed_view), "{leech_view:?} {seed_view:?}");
}

#[test]
fn forced_and_disabled_peers_never_connect() {
    for (seed_settings, leech_settings, what) in [
        (disabled as fn(&mut Settings), forced_rc4 as fn(&mut Settings), "forced leech, disabled seed"),
        (forced_rc4, disabled, "disabled leech, forced seed"),
    ] {
        let f = fixture(None);
        let seed_dir = temp_dir("noenc-seed");
        write_files(&f, &seed_dir);
        let (seed, mut sw, port) = start_with(seed_settings);
        let seed_id = add(&mut sw, &f, &seed_dir);
        wait_state(&mut sw, seed_id, TorrentState::Seeding, 20);
        let dir = temp_dir("noenc-leech");
        let (leech, mut w, _) = start_with(leech_settings);
        let id = add(&mut w, &f, &dir);
        wait_state(&mut w, id, TorrentState::Downloading, 10);
        leech.handle().torrent(id).connect_peer(SocketAddr::from(([127, 0, 0, 1], port)));
        std::thread::sleep(Duration::from_secs(3));
        assert!(connected_peer_flags(&mut w, id).is_empty(), "{what}: leech connected");
        assert!(connected_peer_flags(&mut sw, seed_id).is_empty(), "{what}: seed connected");
        let st = wait_state(&mut w, id, TorrentState::Downloading, 5);
        assert_eq!(st.total_done, 0, "{what}");
        leech.shutdown();
        seed.shutdown();
        let _ = std::fs::remove_dir_all(dir);
        let _ = std::fs::remove_dir_all(seed_dir);
    }
}

// --- uTP (BEP 29) ----------------------------------------------------------------------------

fn tcp_only(s: &mut Settings) {
    s.enable_incoming_utp = false;
    s.enable_outgoing_utp = false;
}

fn utp_only(s: &mut Settings) {
    s.enable_incoming_tcp = false;
    s.enable_outgoing_tcp = false;
}

fn forced_rc4_over_utp(s: &mut Settings) {
    forced_rc4(s);
    utp_only(s);
}

/// A leech that gives up on a uTP connect after a second instead of three.
fn quick_utp_connect(s: &mut Settings) {
    s.utp_connect_timeout = 1000;
}

#[test]
fn the_default_settings_connect_over_utp() {
    // libtorrent assumes every peer supports uTP until a uTP connect to it fails, so with both
    // transports on the first attempt is uTP (`torrent_peer::supports_utp` starts true).
    let (leech_view, seed_view) = encrypted_download(|_| {}, |_| {});
    assert!(leech_view.contains(PeerFlags::UTP_SOCKET), "{leech_view:?}");
    assert!(seed_view.contains(PeerFlags::UTP_SOCKET), "{seed_view:?}");
}

#[test]
fn utp_only_sessions_download_over_utp() {
    // libtorrent test_utp.cpp: TCP off on both sides, in and out
    let (leech_view, seed_view) = encrypted_download(utp_only, utp_only);
    assert!(leech_view.contains(PeerFlags::UTP_SOCKET), "{leech_view:?}");
    assert!(seed_view.contains(PeerFlags::UTP_SOCKET), "{seed_view:?}");
}

#[test]
fn a_leech_falls_back_to_tcp_when_the_seed_has_no_utp() {
    // The seed has no UDP socket at all (no DHT, no uTP): the leech's SYN gets no answer, the
    // uTP connect times out after `utp_connect_timeout`, the peer is marked as not supporting
    // uTP and reconnected over TCP at once (libtorrent `on_connection_failed`).
    let (leech_view, seed_view) = encrypted_download(tcp_only, quick_utp_connect);
    assert!(!leech_view.contains(PeerFlags::UTP_SOCKET), "{leech_view:?}");
    assert!(!seed_view.contains(PeerFlags::UTP_SOCKET), "{seed_view:?}");
}

#[test]
fn a_tcp_only_leech_reaches_a_utp_seed_over_tcp() {
    let (leech_view, seed_view) = encrypted_download(|_| {}, tcp_only);
    assert!(!leech_view.contains(PeerFlags::UTP_SOCKET), "{leech_view:?}");
    assert!(!seed_view.contains(PeerFlags::UTP_SOCKET), "{seed_view:?}");
}

#[test]
fn encryption_works_over_utp() {
    let (leech_view, seed_view) = encrypted_download(forced_rc4_over_utp, forced_rc4_over_utp);
    assert!(leech_view.contains(PeerFlags::UTP_SOCKET | PeerFlags::RC4_ENCRYPTED), "{leech_view:?}");
    assert!(seed_view.contains(PeerFlags::UTP_SOCKET | PeerFlags::RC4_ENCRYPTED), "{seed_view:?}");
}

#[test]
fn utp_only_and_tcp_only_sessions_never_connect() {
    let f = fixture(None);
    let seed_dir = temp_dir("noutp-seed");
    write_files(&f, &seed_dir);
    let (seed, mut sw, port) = start_with(tcp_only);
    let seed_id = add(&mut sw, &f, &seed_dir);
    wait_state(&mut sw, seed_id, TorrentState::Seeding, 20);
    let dir = temp_dir("noutp-leech");
    let (leech, mut w, _) = start_with(|s| {
        utp_only(s);
        quick_utp_connect(s);
    });
    let id = add(&mut w, &f, &dir);
    wait_state(&mut w, id, TorrentState::Downloading, 10);
    leech.handle().torrent(id).connect_peer(SocketAddr::from(([127, 0, 0, 1], port)));
    std::thread::sleep(Duration::from_secs(3));
    assert!(connected_peer_flags(&mut w, id).is_empty(), "leech connected");
    assert!(connected_peer_flags(&mut sw, seed_id).is_empty(), "seed connected");
    let st = wait_state(&mut w, id, TorrentState::Downloading, 5);
    assert_eq!(st.total_done, 0);
    leech.shutdown();
    seed.shutdown();
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(seed_dir);
}

/// The reply to a BitTorrent handshake from a scripted peer: `reserved` bits, our info-hash
/// and a made-up peer id.
fn scripted_handshake(info_hash: &[u8; 20], reserved: [u8; 8], peer_id: &[u8; 20]) -> Vec<u8> {
    let mut out = vec![19u8];
    out.extend_from_slice(b"BitTorrent protocol");
    out.extend_from_slice(&reserved);
    out.extend_from_slice(info_hash);
    out.extend_from_slice(peer_id);
    out
}

/// One length-prefixed message, or `None` once the connection is gone.
fn read_message(c: &mut std::net::TcpStream) -> Option<Vec<u8>> {
    use std::io::Read;
    let mut len = [0u8; 4];
    c.read_exact(&mut len).ok()?;
    let mut msg = vec![0u8; u32::from_be_bytes(len) as usize];
    c.read_exact(&mut msg).ok()?;
    Some(msg)
}

/// libtorrent test_fast_extension.cpp `dont_have`: a scripted peer claims everything with
/// HAVE_ALL, reads our extension handshake for the `lt_donthave` id, and takes piece 3 back
/// once `go` fires. It stays connected until the leech closes.
fn dont_have_peer(f: &Fixture, go: std::sync::mpsc::Receiver<()>) -> (u16, std::thread::JoinHandle<()>) {
    use std::io::{Read, Write};
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let info_hash = f.info_hash;
    let h = std::thread::spawn(move || {
        let (mut c, _) = l.accept().unwrap();
        c.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
        let mut hs = [0u8; 68];
        c.read_exact(&mut hs).unwrap();
        assert_eq!(&hs[28..48], &info_hash);
        assert!(hs[25] & 0x10 != 0, "the leech offers extensions");
        let mut reserved = [0u8; 8];
        reserved[5] |= 0x10; // BEP 10
        reserved[7] |= 0x04; // BEP 6
        let mut out = scripted_handshake(&info_hash, reserved, b"-XX0001-donthavepeer");
        out.extend_from_slice(&[0, 0, 0, 1, 0x0e]); // have_all
        c.write_all(&out).unwrap();
        // Our extension handshake names lt_donthave.
        let id = loop {
            let msg = read_message(&mut c).expect("extension handshake before the close");
            if msg.len() > 2 && msg[0] == 20 && msg[1] == 0 {
                let doc = rookparcel_core::bencode::bdecode(&msg[2..]).unwrap();
                let m = doc.root().unwrap().dict_find_dict("m").expect("m");
                break m.dict_find_int_value("lt_donthave").expect("lt_donthave") as u8;
            }
        };
        assert_ne!(id, 0);
        go.recv().unwrap();
        c.write_all(&[0, 0, 0, 6, 20, id, 0, 0, 0, 3]).unwrap();
        while read_message(&mut c).is_some() {}
    });
    (port, h)
}

fn peer_info(w: &mut Watch, id: TorrentId) -> Vec<rookparcel_core::PeerInfo> {
    w.h.torrent(id).post_peer_info();
    wait(w, 5, "peer info", |a| match a {
        Alert::PeerInfo { id: i, peers } if *i == id => Some(peers.clone()),
        _ => None,
    })
}

#[test]
fn a_peer_takes_a_piece_back_with_dont_have() {
    let f = fixture(None);
    let num_pieces = f.files.iter().map(|(_, d)| d.len()).sum::<usize>().div_ceil(PIECE) as u32;
    let dir = temp_dir("donthave");
    let (go_tx, go_rx) = std::sync::mpsc::channel();
    let (port, peer) = dont_have_peer(&f, go_rx);
    let leech = start(None);
    let mut w = Watch::new(leech.handle());
    let id = add(&mut w, &f, &dir);
    wait_state(&mut w, id, TorrentState::Downloading, 10);
    leech.handle().torrent(id).connect_peer(SocketAddr::from(([127, 0, 0, 1], port)));
    // at this point, the peer should be considered a seed
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let peers = peer_info(&mut w, id);
        if peers.iter().any(|p| p.flags.contains(PeerFlags::SEED)) {
            break;
        }
        assert!(Instant::now() < deadline, "the peer never became a seed: {peers:?}");
        std::thread::sleep(Duration::from_millis(50));
    }
    go_tx.send(()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    let expected = (num_pieces as u64 - 1) * 1_000_000 / num_pieces as u64;
    let p = loop {
        let peers = peer_info(&mut w, id);
        assert_eq!(peers.len(), 1, "{peers:?}");
        if !peers[0].flags.contains(PeerFlags::SEED) {
            break peers.into_iter().next().unwrap();
        }
        assert!(Instant::now() < deadline, "the peer is still a seed: {peers:?}");
        std::thread::sleep(Duration::from_millis(50));
    };
    assert_eq!(p.progress_ppm as u64, expected, "all pieces but one");
    assert!(p.flags.contains(PeerFlags::INTERESTING), "still worth talking to");
    // The picker's availability follows: piece 3 is gone, the rest is still there.
    w.h.torrent(id).post_piece_info();
    let availability = wait(&mut w, 5, "piece info", |a| match a {
        Alert::PieceInfo { id: i, availability, .. } if *i == id => Some(availability.clone()),
        _ => None,
    });
    assert_eq!(availability.len(), num_pieces as usize);
    assert_eq!(availability[3], 0);
    assert!(availability.iter().enumerate().all(|(i, &a)| i == 3 || a == 1), "{availability:?}");
    leech.shutdown();
    peer.join().unwrap();
    let _ = std::fs::remove_dir_all(dir);
}

/// A scripted peer that has every piece but the last and answers its first `bad_blocks`
/// requests with corrupted data, then chokes and answers nothing more; `served` turns true once
/// the bad blocks are out. Returns the number of blocks it sent once the connection closes.
/// The last piece of the fixture is a single short block: claiming it would make this peer the
/// only sender of a whole piece one time in six (the picker's random tie-break), which is the
/// sole-sender ban of `penalize_peers`, not smart_ban's.
fn corrupting_peer(
    f: &Fixture,
    bad_blocks: usize,
    served: std::sync::Arc<std::sync::atomic::AtomicBool>,
) -> (u16, std::thread::JoinHandle<usize>) {
    use std::io::{Read, Write};
    use std::sync::atomic::Ordering;
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let all: Vec<u8> = f.files.iter().flat_map(|(_, d)| d.iter().copied()).collect();
    let (info_hash, piece_len) = (f.info_hash, f.piece_len);
    let h = std::thread::spawn(move || {
        let (mut c, _) = l.accept().unwrap();
        c.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
        let mut hs = [0u8; 68];
        c.read_exact(&mut hs).unwrap();
        assert_eq!(&hs[28..48], &info_hash);
        let mut out = scripted_handshake(&info_hash, [0; 8], b"-XX0001-corruptpeer0");
        let num_pieces = all.len().div_ceil(piece_len);
        let mut bits = vec![0u8; num_pieces.div_ceil(8)];
        for i in 0..num_pieces - 1 {
            bits[i / 8] |= 0x80 >> (i % 8);
        }
        out.extend_from_slice(&(bits.len() as u32 + 1).to_be_bytes());
        out.push(5);
        out.extend_from_slice(&bits);
        out.extend_from_slice(&[0, 0, 0, 1, 1]); // unchoke
        c.write_all(&out).unwrap();
        let mut sent = 0;
        while let Some(msg) = read_message(&mut c) {
            if msg.first() != Some(&6) || sent >= bad_blocks {
                continue;
            }
            let field = |i: usize| u32::from_be_bytes(msg[1 + 4 * i..5 + 4 * i].try_into().unwrap());
            let (piece, begin, length) = (field(0), field(1), field(2));
            let start = piece as usize * piece_len + begin as usize;
            let mut out = (9 + length).to_be_bytes().to_vec();
            out.push(7);
            out.extend_from_slice(&piece.to_be_bytes());
            out.extend_from_slice(&begin.to_be_bytes());
            out.extend(all[start..start + length as usize].iter().map(|b| !b));
            sent += 1;
            if sent == bad_blocks {
                out.extend_from_slice(&[0, 0, 0, 1, 0]); // choke: nothing more from here
            }
            c.write_all(&out).unwrap();
            if sent == bad_blocks {
                served.store(true, Ordering::SeqCst);
            }
        }
        sent
    });
    (port, h)
}

/// libtorrent's smart_ban has no unit test; this is its scenario on loopback. A bad peer sends
/// two corrupted blocks of a 16-block piece and chokes; the seed sends the other fourteen, the
/// piece fails, and both are only suspects (trust points, parole). The seed then downloads the
/// piece again by itself, it passes, and the blocks recorded at the failure are compared: the
/// bad peer's differ, so it is banned; the seed's match, so it is kept and finishes the job.
#[test]
fn smart_ban_bans_the_sender_of_a_bad_block_and_keeps_the_seed() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    let f = fixture_with(None, 0, 256 * 1024);
    let dir = temp_dir("smartban-leech");
    let served = Arc::new(AtomicBool::new(false));
    let (bad_port, bad) = corrupting_peer(&f, 2, served.clone());
    let leech = start(None);
    let mut w = Watch::new(leech.handle());
    let id = add(&mut w, &f, &dir);
    wait_state(&mut w, id, TorrentState::Downloading, 10);
    leech.handle().torrent(id).connect_peer(SocketAddr::from(([127, 0, 0, 1], bad_port)));
    let deadline = Instant::now() + Duration::from_secs(20);
    while !served.load(Ordering::SeqCst) {
        assert!(Instant::now() < deadline, "the bad peer was never asked for two blocks");
        std::thread::sleep(Duration::from_millis(20));
    }
    let (seed, seed_dir, seed_port, _) = seeder(&f);
    leech.handle().torrent(id).connect_peer(SocketAddr::from(([127, 0, 0, 1], seed_port)));
    let bad_addr = SocketAddr::from(([127, 0, 0, 1], bad_port));
    let mut banned = Vec::new();
    let mut finished = false;
    wait(&mut w, 60, "finished with the bad peer banned", |a| {
        match a {
            Alert::PeerBanned { id: i, addr, peer_id } if *i == id => banned.push((*addr, *peer_id)),
            Alert::TorrentFinished { id: i } if *i == id => finished = true,
            _ => {}
        }
        (finished && !banned.is_empty()).then_some(())
    });
    assert_eq!(banned.len(), 1, "{banned:?}");
    assert_eq!(banned[0].0, bad_addr);
    assert_eq!(&banned[0].1[..8], b"-XX0001-", "banned while connected");
    let st = wait_state(&mut w, id, TorrentState::Seeding, 10);
    assert_eq!(st.total_failed_bytes, f.piece_len as u64, "the one piece with the bad blocks");
    assert_eq!(bad.join().unwrap(), 2);
    leech.shutdown();
    seed.shutdown();
    assert_files(&f, &dir);
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(seed_dir);
}

// --- IP filter -------------------------------------------------------------------------------

fn loopback_blocked() -> IpFilter {
    let mut f = IpFilter::new();
    f.add_rule([127, 0, 0, 0].into(), [127, 255, 255, 255].into(), IpFilter::BLOCKED);
    f
}

fn blocked_alert(w: &mut Watch, what: &str, want: Option<TorrentId>, reason: BlockReason) -> SocketAddr {
    wait(w, 10, what, |a| match a {
        Alert::PeerBlocked { id, addr, reason: r } if *id == want && *r == reason => Some(*addr),
        _ => None,
    })
}

/// Every peer the session lists for the torrent, connecting or connected.
fn all_peers(w: &mut Watch, id: TorrentId) -> usize {
    w.h.torrent(id).post_peer_info();
    wait(w, 5, "peer info", |a| match a {
        Alert::PeerInfo { id: i, peers } if *i == id => Some(peers.len()),
        _ => None,
    })
}

fn add_with_tracker(w: &mut Watch, f: &Fixture, dir: &Path, url: String) -> TorrentId {
    let mut p = AddTorrentParams::new(TorrentSource::TorrentFile(f.torrent.clone()), dir.to_string_lossy());
    p.flags = TorrentFlags::APPLY_IP_FILTER;
    p.trackers = vec![url];
    w.h.add_torrent(p);
    wait(w, 5, "add", |a| match a {
        Alert::TorrentAdded { id, .. } => Some(*id),
        _ => None,
    })
}

#[test]
fn a_seed_in_a_blocked_range_is_never_connected() {
    let f = fixture(None);
    let (seed, seed_dir, port, seed_id) = seeder(&f);
    let mut sw = Watch::new(seed.handle());
    let dir = temp_dir("ipf-leech");
    let leech = start(None);
    let mut w = Watch::new(leech.handle());
    leech.handle().set_ip_filter(loopback_blocked());
    let id = add_with_flags(&mut w, &f, &dir, TorrentFlags::APPLY_IP_FILTER);
    wait_state(&mut w, id, TorrentState::Downloading, 10);
    let seed_addr = SocketAddr::from(([127, 0, 0, 1], port));
    leech.handle().torrent(id).connect_peer(seed_addr);
    assert_eq!(blocked_alert(&mut w, "blocked seed", Some(id), BlockReason::IpFilter), seed_addr);
    // a second attempt is refused the same way
    leech.handle().torrent(id).connect_peer(seed_addr);
    blocked_alert(&mut w, "blocked again", Some(id), BlockReason::IpFilter);
    std::thread::sleep(Duration::from_secs(2));
    assert_eq!(all_peers(&mut w, id), 0, "no connection was even attempted");
    assert_eq!(all_peers(&mut sw, seed_id), 0, "the seed never saw a connection");
    leech.shutdown();
    seed.shutdown();
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(seed_dir);
}

#[test]
fn a_peer_on_a_blocked_port_is_never_connected() {
    let f = fixture(None);
    let (seed, seed_dir, port, seed_id) = seeder(&f);
    let mut sw = Watch::new(seed.handle());
    let dir = temp_dir("pf-leech");
    let leech = start(None);
    let mut w = Watch::new(leech.handle());
    let mut pf = PortFilter::new();
    pf.add_rule(port, port, PortFilter::BLOCKED);
    leech.handle().set_port_filter(pf);
    // the port filter applies whether or not the torrent applies the IP filter
    let id = add(&mut w, &f, &dir);
    wait_state(&mut w, id, TorrentState::Downloading, 10);
    leech.handle().torrent(id).connect_peer(SocketAddr::from(([127, 0, 0, 1], port)));
    blocked_alert(&mut w, "blocked port", Some(id), BlockReason::PortFilter);
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(all_peers(&mut w, id), 0);
    assert_eq!(all_peers(&mut sw, seed_id), 0);
    leech.shutdown();
    seed.shutdown();
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(seed_dir);
}

/// SEC-12: with `no_connect_privileged_ports` a peer below port 1024 is refused like one the
/// port filter blocks.
#[test]
fn a_peer_on_a_privileged_port_is_refused_when_asked() {
    let f = fixture(None);
    let dir = temp_dir("priv-leech");
    let leech = start(None);
    let mut w = Watch::new(leech.handle());
    leech.handle().apply_settings(Settings { no_connect_privileged_ports: true, ..settings() });
    let id = add(&mut w, &f, &dir);
    wait_state(&mut w, id, TorrentState::Downloading, 10);
    let service = SocketAddr::from(([127, 0, 0, 1], 1023));
    leech.handle().torrent(id).connect_peer(service);
    assert_eq!(blocked_alert(&mut w, "privileged port", Some(id), BlockReason::PortFilter), service);
    assert_eq!(all_peers(&mut w, id), 0);
    leech.shutdown();
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn an_incoming_connection_from_a_blocked_address_is_refused() {
    let f = fixture(None);
    let seed_dir = temp_dir("ipf-in-seed");
    write_files(&f, &seed_dir);
    let (seed, mut sw, port) = start_with(|_| {});
    seed.handle().set_ip_filter(loopback_blocked());
    let seed_id = add_with_flags(&mut sw, &f, &seed_dir, TorrentFlags::APPLY_IP_FILTER);
    wait_state(&mut sw, seed_id, TorrentState::Seeding, 20);

    let dir = temp_dir("ipf-in-leech");
    let leech = start(None);
    let mut w = Watch::new(leech.handle());
    let id = add(&mut w, &f, &dir);
    wait_state(&mut w, id, TorrentState::Downloading, 10);
    leech.handle().torrent(id).connect_peer(SocketAddr::from(([127, 0, 0, 1], port)));
    // every torrent applies the filter, so the seed refuses before the handshake
    let from = blocked_alert(&mut sw, "refused incoming", None, BlockReason::IpFilter);
    assert!(from.ip().is_loopback());
    std::thread::sleep(Duration::from_secs(2));
    assert_eq!(all_peers(&mut sw, seed_id), 0);
    leech.handle().post_torrent_updates();
    let st = wait(&mut w, 5, "status", |a| status_of(a, id));
    assert_eq!(st.total_done, 0, "nothing was downloaded");
    leech.shutdown();
    seed.shutdown();
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(seed_dir);
}

#[test]
fn an_incoming_peer_is_refused_once_it_names_a_filtered_torrent() {
    // The seed has a second torrent that ignores the filter, so a blocked address is let in
    // until its handshake names the torrent that applies it (libtorrent `attach_peer`).
    let f = fixture(None);
    let other = fixture_padded(None, 3);
    let seed_dir = temp_dir("ipf-attach-seed");
    write_files(&f, &seed_dir);
    let (seed, mut sw, port) = start_with(|_| {});
    seed.handle().set_ip_filter(loopback_blocked());
    let seed_id = add_with_flags(&mut sw, &f, &seed_dir, TorrentFlags::APPLY_IP_FILTER);
    add_with_flags(&mut sw, &other, &seed_dir, TorrentFlags::empty());
    wait_state(&mut sw, seed_id, TorrentState::Seeding, 20);

    let dir = temp_dir("ipf-attach-leech");
    let leech = start(None);
    let mut w = Watch::new(leech.handle());
    let id = add(&mut w, &f, &dir);
    wait_state(&mut w, id, TorrentState::Downloading, 10);
    leech.handle().torrent(id).connect_peer(SocketAddr::from(([127, 0, 0, 1], port)));
    blocked_alert(&mut sw, "refused on attach", Some(seed_id), BlockReason::IpFilter);
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(all_peers(&mut sw, seed_id), 0);
    leech.handle().post_torrent_updates();
    let st = wait(&mut w, 5, "status", |a| status_of(a, id));
    assert_eq!(st.total_done, 0, "nothing was downloaded");
    leech.shutdown();
    seed.shutdown();
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(seed_dir);
}

#[test]
fn a_new_ip_filter_closes_existing_connections() {
    // Two finished sessions that want nothing from each other stay connected (see
    // `a_second_connection_to_the_same_peer_is_closed`) until the leech blocks the seed.
    let f = fixture(None);
    let seed_dir = temp_dir("ipf-close-seed");
    write_files(&f, &seed_dir);
    let (seed, mut sw, port) = start_with(|_| {});
    let seed_id = add_wanting_nothing(&mut sw, &f, &seed_dir);
    wait_state(&mut sw, seed_id, TorrentState::Seeding, 20);
    let dir = temp_dir("ipf-close-leech");
    let (leech, mut w, _) = start_with(|_| {});
    let flags = TorrentFlags::DEFAULT_DONT_DOWNLOAD | TorrentFlags::APPLY_IP_FILTER;
    let id = add_with_flags(&mut w, &f, &dir, flags);
    wait_state(&mut w, id, TorrentState::Finished, 10);
    let seed_addr = SocketAddr::from(([127, 0, 0, 1], port));
    leech.handle().torrent(id).connect_peer(seed_addr);
    let deadline = Instant::now() + Duration::from_secs(10);
    while connected_peer_flags(&mut w, id).is_empty() {
        assert!(Instant::now() < deadline, "the leech never connected");
        std::thread::sleep(Duration::from_millis(100));
    }
    leech.handle().set_ip_filter(loopback_blocked());
    assert_eq!(blocked_alert(&mut w, "closed connection", Some(id), BlockReason::IpFilter), seed_addr);
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(all_peers(&mut w, id), 0);
    // and it is not connected again
    leech.handle().torrent(id).connect_peer(seed_addr);
    blocked_alert(&mut w, "reconnect refused", Some(id), BlockReason::IpFilter);
    leech.shutdown();
    seed.shutdown();
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(seed_dir);
}

#[test]
fn trackers_in_a_blocked_range_are_skipped_unless_exempt() {
    let f = fixture(None);
    // a tracker that must never be contacted: nothing accepts on it
    let silent = TcpListener::bind("127.0.0.1:0").unwrap();
    silent.set_nonblocking(true).unwrap();
    let dir = temp_dir("ipf-tracker");
    let leech = start(None);
    let mut w = Watch::new(leech.handle());
    leech.handle().set_ip_filter(loopback_blocked());
    add_with_tracker(&mut w, &f, &dir, format!("http://{}/announce", silent.local_addr().unwrap()));
    let message = wait(&mut w, 10, "tracker error", |a| match a {
        Alert::TrackerError { message, .. } => Some(message.clone()),
        Alert::TrackerReply { .. } => panic!("a blocked tracker was announced to"),
        _ => None,
    });
    assert!(message.contains("IP filter"), "{message}");
    assert!(silent.accept().is_err(), "the tracker was contacted");
    leech.shutdown();
    let _ = std::fs::remove_dir_all(dir);

    // With `apply_ip_filter_to_trackers` off the tracker is asked, but the peer it hands out
    // is still blocked.
    let peer = SocketAddr::from(([127, 0, 0, 1], 7));
    let (url, tracker) = http_tracker(f.info_hash, peer);
    let dir = temp_dir("ipf-tracker-exempt");
    let (leech, mut w, _) = start_with(|s| s.apply_ip_filter_to_trackers = false);
    leech.handle().set_ip_filter(loopback_blocked());
    let id = add_with_tracker(&mut w, &f, &dir, url);
    assert_eq!(blocked_alert(&mut w, "tracker peer blocked", Some(id), BlockReason::IpFilter), peer);
    assert_eq!(tracker.join().unwrap(), 1);
    leech.shutdown();
    let _ = std::fs::remove_dir_all(dir);
}

/// A torrent made by `create_torrent` from files on disk (pad files included) is seeded from
/// those files and downloads byte for byte.
#[test]
fn a_created_torrent_seeds_and_downloads() {
    use rookparcel_core::metainfo::{
        CreateFlags, CreateTorrent, FileStorage, TorrentInfo, add_files, set_piece_hashes,
    };

    let mut f = fixture(None);
    let seed_dir = temp_dir("create-seed");
    write_files(&f, &seed_dir);
    let mut fs = FileStorage::new();
    add_files(&mut fs, &seed_dir.join("swarm-test"), &mut |_| true, CreateFlags::empty()).unwrap();
    let mut t = CreateTorrent::new(fs, 0, CreateFlags::V1_ONLY | CreateFlags::CANONICAL_FILES).unwrap();
    t.set_creator("swarm test");
    set_piece_hashes(&mut t, &seed_dir, &mut |_| true).unwrap();
    f.torrent = t.generate_buf().unwrap();
    let ti = TorrentInfo::from_bytes(&f.torrent).unwrap();
    assert!((0..ti.num_files()).any(|i| ti.files().pad_file_at(i)));
    assert_eq!(
        ti.num_files() - (0..ti.num_files()).filter(|&i| ti.files().pad_file_at(i)).count(),
        f.files.len()
    );
    f.info_hash = ti.info_hash().0;
    f.piece_len = ti.piece_length() as usize;

    let seed = start(None);
    let mut sw = Watch::new(seed.handle());
    let port = listen_port(&mut sw);
    let sid = add(&mut sw, &f, &seed_dir);
    let st = wait_state(&mut sw, sid, TorrentState::Seeding, 20);
    assert_eq!(st.total_done, st.total);

    let actual = f.files.iter().map(|(_, data)| data.len() as u64).sum::<u64>();
    assert!(st.total > actual, "fixture includes padding");
    assert_eq!(st.file_sizes, Some(rookparcel_core::FileSizes { total: actual, selected: actual }));

    let dir = temp_dir("create-leech");
    let leech = start(None);
    let mut w = Watch::new(leech.handle());
    let id = add(&mut w, &f, &dir);
    wait_state(&mut w, id, TorrentState::Downloading, 10);
    leech.handle().torrent(id).connect_peer(SocketAddr::from(([127, 0, 0, 1], port)));
    wait(&mut w, 60, "finished", |a| matches!(a, Alert::TorrentFinished { id: i } if *i == id).then_some(()));
    let st = wait_state(&mut w, id, TorrentState::Seeding, 10);
    assert_eq!(st.total_wanted_done, st.total_wanted);
    assert_eq!(st.total_failed_bytes, 0);
    leech.shutdown();
    seed.shutdown();
    assert_files(&f, &dir);
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(seed_dir);
}

/// A stopped torrent with a skipped file counts only the selected files, as a running one does:
/// stopping drops its metadata, and a restart restores it without loading the metadata. It
/// showed the whole torrent's size and its share done (5 % for 5 GB of 100 GB) until 1.1.41.
#[test]
fn a_stopped_partial_download_counts_only_the_selected_files() {
    use rookparcel_core::DownloadPriority;
    let f = fixture(None);
    let (seed, seed_dir, port, _) = seeder(&f);
    let dir = temp_dir("leech-stopped-partial");
    let state = temp_dir("state-stopped-partial");
    let check = |st: &TorrentStatus, wanted: u64, what: &str| {
        assert_eq!((st.total_wanted, st.total_wanted_done), (wanted, wanted), "{what}");
        assert!(wanted < st.total, "{what}: the skipped file is left out");
        let sizes = st.file_sizes.unwrap();
        assert_eq!((sizes.selected, sizes.total), (312_345, 1_312_345), "{what}");
        assert!(sizes.selected < wanted, "shared pieces also contain skipped bytes");
        assert_eq!(st.progress_ppm, 1_000_000, "{what}");
        assert!(st.is_finished, "{what}");
        assert_eq!(st.state, TorrentState::Finished, "{what}");
    };
    let wanted = {
        let leech = start(Some(state.clone()));
        let mut w = Watch::new(leech.handle());
        let mut p =
            AddTorrentParams::new(TorrentSource::TorrentFile(f.torrent.clone()), dir.to_string_lossy());
        p.flags = TorrentFlags::empty();
        p.file_priorities = vec![DownloadPriority::NORMAL, DownloadPriority::DONT_DOWNLOAD];
        leech.handle().add_torrent(p);
        let id = wait(&mut w, 5, "add", |a| match a {
            Alert::TorrentAdded { id, .. } => Some(*id),
            _ => None,
        });
        wait_state(&mut w, id, TorrentState::Downloading, 10);
        leech.handle().torrent(id).connect_peer(SocketAddr::from(([127, 0, 0, 1], port)));
        let st = wait_state(&mut w, id, TorrentState::Finished, 60);
        let wanted = st.total_wanted;
        check(&st, wanted, "running");
        leech.handle().torrent(id).pause();
        let st = wait(&mut w, 10, "stopped", |a| {
            status_of(a, id).filter(|s| s.flags.contains(TorrentFlags::PAUSED))
        });
        check(&st, wanted, "stopped");
        leech.shutdown();
        wanted
    };
    seed.shutdown();

    let leech = start(Some(state.clone()));
    let mut w = Watch::new(leech.handle());
    let st = first_restored(&mut w);
    assert!(st.flags.contains(TorrentFlags::PAUSED));
    check(&st, wanted, "restored stopped");
    leech.shutdown();
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(state);
    let _ = std::fs::remove_dir_all(seed_dir);
}

#[test]
fn a_skipped_file_stays_in_the_part_file_until_it_is_unskipped() {
    use rookparcel_core::{DownloadPriority, RemoveFlags};
    let f = fixture(None);
    let (seed, seed_dir, port, _) = seeder(&f);
    let dir = temp_dir("leech-skip");
    let state = temp_dir("state-skip");
    let beta = dir.join("swarm-test/sub/beta.bin");
    let part = dir.join(format!(".{}.parts", hex(&f.info_hash)));
    let seed_addr = SocketAddr::from(([127, 0, 0, 1], port));
    {
        let leech = start(Some(state.clone()));
        let mut w = Watch::new(leech.handle());
        let mut p =
            AddTorrentParams::new(TorrentSource::TorrentFile(f.torrent.clone()), dir.to_string_lossy());
        p.flags = TorrentFlags::empty();
        // Skip the middle file: its first and last pieces are shared with alpha and gamma.
        p.file_priorities = vec![DownloadPriority::NORMAL, DownloadPriority::DONT_DOWNLOAD];
        leech.handle().add_torrent(p);
        let id = wait(&mut w, 5, "add", |a| match a {
            Alert::TorrentAdded { id, .. } => Some(*id),
            _ => None,
        });
        wait_state(&mut w, id, TorrentState::Downloading, 10);
        leech.handle().torrent(id).connect_peer(seed_addr);
        let st = wait_state(&mut w, id, TorrentState::Finished, 60);
        assert_eq!(st.total_wanted_done, st.total_wanted);
        assert_eq!(st.total_failed_bytes, 0, "the boundary pieces pass their hash checks");
        assert!(!beta.exists(), "the skipped file is not created");
        assert!(part.exists(), "the boundary pieces' beta blocks are in the part file");
        for (i, (name, data)) in f.files.iter().enumerate() {
            if i != 1 {
                assert!(std::fs::read(dir.join("swarm-test").join(name)).unwrap() == *data, "{name}");
            }
        }
        leech.shutdown();
    }

    // Restart: still finished, nothing created; a recheck finds the boundary pieces again.
    let leech = start(Some(state.clone()));
    let mut w = Watch::new(leech.handle());
    let id = first_restored(&mut w).id;
    let st = wait_state(&mut w, id, TorrentState::Finished, 10);
    let wanted = st.total_wanted;
    assert_eq!(st.total_wanted_done, wanted);
    leech.handle().torrent(id).force_recheck();
    wait(&mut w, 20, "checked", |a| matches!(a, Alert::TorrentChecked { id: i } if *i == id).then_some(()));
    let st = wait_state(&mut w, id, TorrentState::Finished, 20);
    assert_eq!(st.total_wanted_done, wanted, "the recheck reads the part file");
    assert!(!beta.exists());

    // Unskip: the boundary blocks move into beta and the rest is downloaded from the seed,
    // which the recheck disconnected and the unskip lets the leech connect to again at once
    // (a_file_turned_on_after_the_download_finished_reconnects_to_the_seed).
    leech.handle().torrent(id).set_file_priority(1, DownloadPriority::NORMAL);
    let st = wait_state(&mut w, id, TorrentState::Seeding, 60);
    assert_eq!(st.total_failed_bytes, 0);
    assert_files(&f, &dir);
    assert!(!part.exists(), "the part file is deleted once nothing is in it");

    // Skip gamma again, which exists: it keeps its data, and removing with DELETE_PARTFILE
    // leaves the downloaded files alone.
    leech.handle().torrent(id).set_file_priority(2, DownloadPriority::DONT_DOWNLOAD);
    wait_state(&mut w, id, TorrentState::Seeding, 10);
    leech.handle().remove_torrent(id, RemoveFlags::DELETE_PARTFILE);
    wait(&mut w, 10, "deleted", |a| {
        matches!(a, Alert::TorrentDeleted { id: i, .. } if *i == id).then_some(())
    });
    leech.shutdown();
    seed.shutdown();
    assert_files(&f, &dir);
    for d in [dir, state, seed_dir] {
        let _ = std::fs::remove_dir_all(d);
    }
}

/// A finished download closes its connection to the seed as redundant; a file turned on then
/// makes it a download again, which must connect to that seed again by itself and finish. The
/// close started the seed's reconnect delay (an hour here), so up to 1.2.63 the torrent sat in
/// Downloading with no peers until it was over.
#[test]
fn a_file_turned_on_after_the_download_finished_reconnects_to_the_seed() {
    use rookparcel_core::DownloadPriority;
    let f = fixture(None);
    let (seed, seed_dir, port, _) = seeder(&f);
    let dir = temp_dir("leech-unskip-reconnect");
    let (leech, mut w, _) = start_with(|s| s.min_reconnect_time = 3600);
    let mut p = AddTorrentParams::new(TorrentSource::TorrentFile(f.torrent.clone()), dir.to_string_lossy());
    p.flags = TorrentFlags::empty();
    p.file_priorities = vec![DownloadPriority::NORMAL, DownloadPriority::DONT_DOWNLOAD];
    leech.handle().add_torrent(p);
    let id = wait(&mut w, 5, "add", |a| match a {
        Alert::TorrentAdded { id, .. } => Some(*id),
        _ => None,
    });
    leech.handle().torrent(id).connect_peer(SocketAddr::from(([127, 0, 0, 1], port)));
    wait(&mut w, 60, "finished without the seed", |a| {
        status_of(a, id).filter(|s| s.state == TorrentState::Finished && s.num_peers == 0)
    });
    leech.handle().torrent(id).set_file_priority(1, DownloadPriority::NORMAL);
    let st = wait_state(&mut w, id, TorrentState::Seeding, 30);
    assert_eq!(st.total_failed_bytes, 0);
    leech.shutdown();
    seed.shutdown();
    assert_files(&f, &dir);
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(seed_dir);
}

/// An HTTP tracker that hands every announcer the peers in `peers` at the time, with a
/// half-hour interval, and sends each announce's `event` and `left` down `log`.
fn recording_http_tracker(
    peers: std::sync::Arc<std::sync::Mutex<Vec<SocketAddr>>>,
    log: std::sync::mpsc::Sender<(String, u64)>,
) -> String {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/announce", l.local_addr().unwrap());
    std::thread::spawn(move || {
        use std::io::{Read, Write};
        for conn in l.incoming() {
            let Ok(mut c) = conn else { continue };
            let mut buf = vec![0u8; 4096];
            let mut n = 0;
            while !buf[..n].windows(4).any(|w| w == b"\r\n\r\n") {
                match c.read(&mut buf[n..]) {
                    Ok(0) | Err(_) => break,
                    Ok(k) => n += k,
                }
            }
            let req = String::from_utf8_lossy(&buf[..n]).into_owned();
            let target = req.split_whitespace().nth(1).unwrap_or_default();
            let Some(query) = target.strip_prefix("/announce?") else { continue };
            let param = |k: &str| {
                query.split('&').find_map(|kv| kv.strip_prefix(k).and_then(|v| v.strip_prefix('=')))
            };
            let event = param("event").unwrap_or_default().to_owned();
            let left = param("left").and_then(|v| v.parse().ok()).unwrap_or(u64::MAX);
            let mut compact = Vec::new();
            for a in peers.lock().unwrap().iter() {
                let SocketAddr::V4(a) = a else { unreachable!() };
                compact.extend_from_slice(&a.ip().octets());
                compact.extend_from_slice(&a.port().to_be_bytes());
            }
            // the counts spare a scrape
            let mut body = format!(
                "d8:completei1e10:incompletei1e8:intervali1800e12:min intervali1e5:peers{}:",
                compact.len()
            )
            .into_bytes();
            body.extend_from_slice(&compact);
            body.push(b'e');
            let head =
                format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
            let _ = c.write_all(head.as_bytes());
            let _ = c.write_all(&body);
            if log.send((event, left)).is_err() {
                return;
            }
        }
    });
    url
}

/// A file turned on in a finished download announces again at once, as a download (`left`
/// above zero, no event), rather than half an hour later: the seed it finished from is gone,
/// and only the tracker knows the one that is left.
#[test]
fn a_file_turned_on_after_the_download_finished_announces_again() {
    use rookparcel_core::DownloadPriority;
    use std::sync::{Arc, Mutex, mpsc};
    let f = fixture(None);
    let (seed, seed_dir, port, _) = seeder(&f);
    let peers = Arc::new(Mutex::new(vec![SocketAddr::from(([127, 0, 0, 1], port))]));
    let (tx, announces) = mpsc::channel();
    let url = recording_http_tracker(peers.clone(), tx);
    let dir = temp_dir("leech-unskip-announce");
    let (leech, mut w, _) = start_with(|s| s.min_reconnect_time = 3600);
    let mut p = AddTorrentParams::new(TorrentSource::TorrentFile(f.torrent.clone()), dir.to_string_lossy());
    p.flags = TorrentFlags::empty();
    p.trackers = vec![url];
    p.file_priorities = vec![DownloadPriority::NORMAL, DownloadPriority::DONT_DOWNLOAD];
    leech.handle().add_torrent(p);
    let id = wait(&mut w, 5, "add", |a| match a {
        Alert::TorrentAdded { id, .. } => Some(*id),
        _ => None,
    });
    wait(&mut w, 60, "finished without the seed", |a| {
        status_of(a, id).filter(|s| s.state == TorrentState::Finished && s.num_peers == 0)
    });
    let next = |what: &str| {
        announces.recv_timeout(Duration::from_secs(10)).unwrap_or_else(|_| panic!("no {what} announce"))
    };
    assert_eq!(next("first").0, "started");
    assert_eq!(next("completed").0, "completed");
    // the first seed leaves; a second one comes, which only the tracker knows about
    seed.shutdown();
    let (seed2, seed2_dir, port2, _) = seeder(&f);
    *peers.lock().unwrap() = vec![SocketAddr::from(([127, 0, 0, 1], port2))];
    leech.handle().torrent(id).set_file_priority(1, DownloadPriority::NORMAL);
    let (event, left) = next("download");
    assert_eq!(event, "", "a regular announce");
    assert!(left > 0 && left < u64::MAX, "announced as a download: left={left}");
    let st = wait_state(&mut w, id, TorrentState::Seeding, 30);
    assert_eq!(st.total_failed_bytes, 0);
    leech.shutdown();
    seed2.shutdown();
    assert_files(&f, &dir);
    for d in [dir, seed_dir, seed2_dir] {
        let _ = std::fs::remove_dir_all(d);
    }
}

/// A scripted seed: every piece, unchoked at once, each request answered in the order it came.
/// Returns the pieces in the order they were first asked for, once the leech closes.
fn recording_seed(f: &Fixture) -> (u16, std::thread::JoinHandle<Vec<u32>>) {
    use std::io::{Read, Write};
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let all: Vec<u8> = f.files.iter().flat_map(|(_, d)| d.iter().copied()).collect();
    let (info_hash, piece_len) = (f.info_hash, f.piece_len);
    let h = std::thread::spawn(move || {
        let (mut c, _) = l.accept().unwrap();
        c.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
        let mut hs = [0u8; 68];
        c.read_exact(&mut hs).unwrap();
        assert_eq!(&hs[28..48], &info_hash);
        let mut out = scripted_handshake(&info_hash, [0; 8], b"-XX0001-recordseed00");
        let num_pieces = all.len().div_ceil(piece_len);
        let mut bits = vec![0u8; num_pieces.div_ceil(8)];
        for i in 0..num_pieces {
            bits[i / 8] |= 0x80 >> (i % 8);
        }
        out.extend_from_slice(&(bits.len() as u32 + 1).to_be_bytes());
        out.push(5);
        out.extend_from_slice(&bits);
        out.extend_from_slice(&[0, 0, 0, 1, 1]); // unchoke
        c.write_all(&out).unwrap();
        let mut order = Vec::new();
        while let Some(msg) = read_message(&mut c) {
            if msg.first() != Some(&6) {
                continue;
            }
            let field = |i: usize| u32::from_be_bytes(msg[1 + 4 * i..5 + 4 * i].try_into().unwrap());
            let (piece, begin, length) = (field(0), field(1), field(2));
            if !order.contains(&piece) {
                order.push(piece);
            }
            let start = piece as usize * piece_len + begin as usize;
            let mut out = (9 + length).to_be_bytes().to_vec();
            out.push(7);
            out.extend_from_slice(&piece.to_be_bytes());
            out.extend_from_slice(&begin.to_be_bytes());
            out.extend_from_slice(&all[start..start + length as usize]);
            if c.write_all(&out).is_err() {
                break;
            }
        }
        order
    });
    (port, h)
}

/// Sequential download with `FIRST_LAST_PIECES` set after the add: the leech asks for the
/// first and last piece of every file before anything else, then for the rest in order. The
/// fixture's 32 KiB pieces: alpha is 0-9, beta 9-39, gamma 39-40 (1 % of a file is less than a
/// piece here). The order of the requests is the picker's, so it does not depend on timing.
#[test]
fn first_and_last_pieces_are_asked_for_first() {
    let f = fixture(None);
    let dir = temp_dir("leech-first-last");
    let (port, peer) = recording_seed(&f);
    let leech = start(None);
    let mut w = Watch::new(leech.handle());
    let id = add_with_flags(&mut w, &f, &dir, TorrentFlags::SEQUENTIAL_DOWNLOAD);
    wait_state(&mut w, id, TorrentState::Downloading, 10);
    leech.handle().torrent(id).set_flags(TorrentFlags::FIRST_LAST_PIECES);
    let st = wait(&mut w, 5, "the flag", |a| {
        status_of(a, id).filter(|s| s.flags.contains(TorrentFlags::FIRST_LAST_PIECES))
    });
    assert!(st.flags.contains(TorrentFlags::SEQUENTIAL_DOWNLOAD));
    leech.handle().torrent(id).connect_peer(SocketAddr::from(([127, 0, 0, 1], port)));
    wait(&mut w, 60, "finished", |a| matches!(a, Alert::TorrentFinished { id: i } if *i == id).then_some(()));
    leech.shutdown();
    let order = peer.join().unwrap();
    let mut want = vec![0, 9, 39, 40];
    want.extend((1..9).chain(10..39));
    assert_eq!(order, want);
    assert_files(&f, &dir);
    let _ = std::fs::remove_dir_all(dir);
}

// ---- D77: "Append .!ut to incomplete files" ---------------------------------------------------

/// The fixture's files by index (alpha is pieces 0-9, beta 9-39, gamma 39-40, empty none).
const NAMES: [&str; 4] = ["alpha.bin", "sub/beta.bin", "sub/gamma.txt", "empty"];

/// A leech's settings: the option, a download limit (0: none) so a download can be looked at
/// midway, and the per-file alerts.
fn names_settings(on: bool, rate: u32) -> Settings {
    Settings {
        append_incomplete_ext: on,
        download_rate_limit: rate,
        alert_mask: (rookparcel_core::AlertCategory::DEFAULT
            | rookparcel_core::AlertCategory::FILE_PROGRESS
            | rookparcel_core::AlertCategory::TORRENT_LOG)
            .bits(),
        ..settings()
    }
}

fn start_names(on: bool, rate: u32, state_dir: Option<PathBuf>) -> Session {
    Session::start(SessionParams { settings: names_settings(on, rate), state_dir, ..Default::default() })
        .expect("session starts")
}

/// The files under `<dir>/swarm-test`, `/`-separated and sorted.
fn listing(dir: &Path) -> Vec<String> {
    fn walk(root: &Path, d: &Path, out: &mut Vec<String>) {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(root, &p, out);
            } else {
                out.push(p.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/"));
            }
        }
    }
    let root = dir.join("swarm-test");
    let mut out = Vec::new();
    walk(&root, &root, &mut out);
    out.sort();
    out
}

/// Waits until the files in `dir` satisfy `ok` (the disk threads rename behind the engine).
fn wait_listing(dir: &Path, secs: u64, what: &str, ok: impl Fn(&[String]) -> bool) -> Vec<String> {
    let deadline = Instant::now() + Duration::from_secs(secs);
    loop {
        let l = listing(dir);
        if ok(&l) {
            return l;
        }
        assert!(Instant::now() < deadline, "timed out waiting for {what}; files: {l:?}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn plain_names() -> Vec<String> {
    let mut v: Vec<String> = NAMES.iter().map(|s| s.to_string()).collect();
    v.sort();
    v
}

fn suffixed(l: &[String]) -> bool {
    l.iter().any(|n| n.ends_with(".!ut"))
}

/// Resumes a torrent a restart restored paused: (its bytes done before the resume, whether it
/// was rechecked). The bytes done are read while it is paused, so nothing has come in yet; read
/// after the resume, a block from the seed the restart reconnects to could count in both the
/// bytes done and the payload (one block over, once on macOS CI).
///
/// That once came back (2026-11-17, macOS CI): one block of a half-done piece fetched again
/// after the restart. Either the restored block was lost at the check (a resume check that
/// failed hashes the files and keeps no partial blocks; it stays in CheckingResumeData, so
/// only its Logger line tells) or a block was fetched twice live. The checks below tell which.
fn resume_after_restart(w: &mut Watch, leech: &Session, id: TorrentId) -> (u64, bool) {
    let mut rechecked = false;
    let mut logs = Vec::new();
    let mut checking = |a: &Alert| match a {
        Alert::StateChanged { id: i, state: TorrentState::CheckingFiles, .. } => rechecked |= *i == id,
        Alert::Log { id: Some(i), message } if *i == id => {
            rechecked |= message.contains("did not match");
            logs.push(message.clone());
        }
        _ => {}
    };
    let paused = wait(w, 20, "restored and paused", |a| {
        checking(a);
        status_of(a, id)
            .filter(|s| s.state == TorrentState::Downloading && s.flags.contains(TorrentFlags::PAUSED))
    });
    let done = paused.total_done;
    assert!(done > 0 && done < paused.total, "{done} of {}", paused.total);
    assert_eq!(paused.total_payload_download, 0);
    leech.handle().torrent(id).resume();
    wait(w, 20, "checked after the restart", |a| {
        checking(a);
        matches!(a, Alert::TorrentChecked { id: i } if *i == id).then_some(())
    });
    let resumed = wait(w, 20, "downloading after the restart", |a| {
        checking(a);
        status_of(a, id)
            .filter(|s| s.state == TorrentState::Downloading && !s.flags.contains(TorrentFlags::PAUSED))
    });
    assert!(
        resumed.total_done >= done,
        "the check kept the restored blocks: {} done after it, {done} before; Logger: {logs:?}",
        resumed.total_done
    );
    (done, rechecked)
}

/// Waits for the torrent's `TorrentFinished`, collecting the `FileCompleted` alerts before it.
fn finished_with_files(w: &mut Watch, id: TorrentId, secs: u64) -> Vec<u32> {
    let mut files = Vec::new();
    wait(w, secs, "finished", |a| match a {
        Alert::FileCompleted { id: i, index } if *i == id => {
            files.push(*index);
            None
        }
        Alert::TorrentFinished { id: i } if *i == id => Some(()),
        _ => None,
    });
    files.sort();
    files
}

#[test]
fn a_download_with_ut_names_ends_under_the_plain_names() {
    let f = fixture(None);
    let (seed, seed_dir, port, _) = seeder(&f);
    let dir = temp_dir("names-leech");
    let leech = start_names(true, 250_000, None);
    let mut w = Watch::new(leech.handle());
    let id = add(&mut w, &f, &dir);
    wait_state(&mut w, id, TorrentState::Downloading, 10);
    assert_eq!(listing(&dir), ["empty"], "the check creates the empty file, under its plain name");
    leech.handle().torrent(id).connect_peer(SocketAddr::from(([127, 0, 0, 1], port)));
    // midway the data is under .!ut names only
    let l = wait_listing(&dir, 30, "a .!ut file", suffixed);
    assert!(l.iter().all(|n| n.ends_with(".!ut") || NAMES.contains(&n.as_str())), "{l:?}");
    // `TorrentFinished` waits for the renames: the plain names are there when it comes
    let completed = finished_with_files(&mut w, id, 60);
    assert_eq!(listing(&dir), plain_names());
    assert_eq!(completed, [0, 1, 2], "one FileCompleted per file, none for the empty one");
    let st = wait_state(&mut w, id, TorrentState::Seeding, 10);
    assert_eq!(st.total_failed_bytes, 0);
    // a forced recheck finds the files under their names and renames nothing
    leech.handle().torrent(id).force_recheck();
    wait(&mut w, 20, "checked", |a| matches!(a, Alert::TorrentChecked { id: i } if *i == id).then_some(()));
    let st = wait_state(&mut w, id, TorrentState::Seeding, 20);
    assert_eq!(st.total_done, st.total);
    assert_eq!(listing(&dir), plain_names());
    leech.shutdown();
    seed.shutdown();
    assert_files(&f, &dir);
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(seed_dir);
}

#[test]
fn a_download_stopped_midway_resumes_with_its_names_and_pieces() {
    let f = fixture(None);
    let (seed, seed_dir, port, _) = seeder(&f);
    let seed_addr = SocketAddr::from(([127, 0, 0, 1], port));
    let dir = temp_dir("names-restart");
    let state = temp_dir("names-restart-state");
    let (first, before) = {
        let leech = start_names(true, 200_000, Some(state.clone()));
        let mut w = Watch::new(leech.handle());
        let id = add(&mut w, &f, &dir);
        wait_state(&mut w, id, TorrentState::Downloading, 10);
        leech.handle().torrent(id).connect_peer(seed_addr);
        let first = wait(&mut w, 60, "a file completed", |a| match a {
            Alert::FileCompleted { id: i, index } if *i == id => Some(*index as usize),
            _ => None,
        });
        leech.handle().torrent(id).pause();
        wait(&mut w, 10, "paused", |a| status_of(a, id).filter(|s| s.flags.contains(TorrentFlags::PAUSED)));
        std::thread::sleep(Duration::from_millis(300));
        leech.shutdown();
        (first, listing(&dir))
    };
    assert!(before.contains(&NAMES[first].to_owned()), "the completed file is plain: {before:?}");
    assert!(suffixed(&before), "the others carry .!ut: {before:?}");

    let leech = start_names(true, 10_000, Some(state.clone()));
    let mut w = Watch::new(leech.handle());
    let id = first_restored(&mut w).id;
    let (done, rechecked) = resume_after_restart(&mut w, &leech, id);
    assert!(!rechecked, "resumed without a recheck");
    // (a piece hashed after the stop may have completed another file, renamed now)
    wait_listing(&dir, 10, "the names as they were", |l| l.contains(&NAMES[first].to_owned()) && suffixed(l));
    // (the restart reconnects to the seed at 10 kB/s: now at full speed)
    leech.handle().apply_settings(names_settings(true, 0));
    leech.handle().torrent(id).connect_peer(seed_addr);
    let completed = finished_with_files(&mut w, id, 60);
    assert!(!completed.contains(&(first as u32)), "{first} was complete already: {completed:?}");
    assert_eq!(listing(&dir), plain_names());
    let st = wait_state(&mut w, id, TorrentState::Seeding, 10);
    assert_eq!(st.total_failed_bytes, 0);
    let (payload, redundant) = (st.total_payload_download, st.total_redundant_bytes);
    assert_eq!(
        payload + redundant,
        st.total - done,
        "nothing again: payload {payload}, redundant {redundant}, done {done}"
    );
    leech.shutdown();
    seed.shutdown();
    assert_files(&f, &dir);
    for d in [dir, state, seed_dir] {
        let _ = std::fs::remove_dir_all(d);
    }
}

/// µTorrent's whole alpha as `alpha.bin.!ut`, qBittorrent's partial beta as `beta.bin.!qB`: both
/// are found by the check and only the missing pieces are downloaded.
fn other_clients_partials_are_adopted(on: bool) {
    let f = fixture(None);
    let (seed, seed_dir, port, _) = seeder(&f);
    let dir = temp_dir(if on { "names-adopt-on" } else { "names-adopt-off" });
    let root = dir.join("swarm-test");
    std::fs::create_dir_all(root.join("sub")).unwrap();
    std::fs::write(root.join("alpha.bin.!ut"), &f.files[0].1).unwrap();
    std::fs::write(root.join("sub/beta.bin.!qB"), &f.files[1].1[..500_000]).unwrap();
    let leech = start_names(on, 0, None);
    let mut w = Watch::new(leech.handle());
    let id = add(&mut w, &f, &dir);
    let st = wait_state(&mut w, id, TorrentState::Downloading, 20);
    // pieces 0-23: alpha, and beta up to 500,000 (piece 24 needs more of it)
    assert_eq!(st.total_done, 24 * PIECE as u64);
    let want: &[&str] = if on {
        &["alpha.bin", "empty", "sub/beta.bin.!ut"]
    } else {
        &["alpha.bin", "empty", "sub/beta.bin"]
    };
    wait_listing(&dir, 10, "the names the pieces call for", |l| l == want);
    leech.handle().torrent(id).connect_peer(SocketAddr::from(([127, 0, 0, 1], port)));
    finished_with_files(&mut w, id, 60);
    assert_eq!(listing(&dir), plain_names());
    let st = wait_state(&mut w, id, TorrentState::Seeding, 10);
    assert_eq!(st.total_failed_bytes, 0);
    assert_eq!(st.total_payload_download + st.total_redundant_bytes, st.total - 24 * PIECE as u64);
    leech.shutdown();
    seed.shutdown();
    assert_files(&f, &dir);
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(seed_dir);
}

#[test]
fn partial_files_of_other_clients_are_adopted_with_the_option_off() {
    other_clients_partials_are_adopted(false);
}

#[test]
fn partial_files_of_other_clients_are_adopted_with_the_option_on() {
    other_clients_partials_are_adopted(true);
}

#[test]
fn turning_the_option_on_and_off_mid_download_renames_the_files() {
    let f = fixture(None);
    let (seed, seed_dir, port, _) = seeder(&f);
    let dir = temp_dir("names-toggle");
    let rate = 100_000;
    let leech = start_names(false, rate, None);
    let mut w = Watch::new(leech.handle());
    let id = add(&mut w, &f, &dir);
    wait_state(&mut w, id, TorrentState::Downloading, 10);
    leech.handle().torrent(id).connect_peer(SocketAddr::from(([127, 0, 0, 1], port)));
    let beta = |l: &[String]| l.iter().any(|n| n.starts_with("sub/beta.bin"));
    wait_listing(&dir, 30, "beta under its plain name", |l| beta(l) && !suffixed(l));
    // on: the incomplete files get .!ut (beta, a megabyte, is far from done)
    leech.handle().apply_settings(names_settings(true, rate));
    let l = wait_listing(&dir, 10, "on", |l| l.contains(&"sub/beta.bin.!ut".to_owned()));
    assert!(!l.contains(&"sub/beta.bin".to_owned()), "{l:?}");
    // off: plain again
    leech.handle().apply_settings(names_settings(false, rate));
    wait_listing(&dir, 10, "off", |l| beta(l) && !suffixed(l));
    // on again, and the rest at full speed: the end has the plain names
    leech.handle().apply_settings(names_settings(true, rate));
    wait_listing(&dir, 10, "on again", |l| l.contains(&"sub/beta.bin.!ut".to_owned()));
    leech.handle().apply_settings(names_settings(true, 0));
    finished_with_files(&mut w, id, 60);
    assert_eq!(listing(&dir), plain_names());
    let st = wait_state(&mut w, id, TorrentState::Seeding, 10);
    assert_eq!(st.total_failed_bytes, 0);
    leech.shutdown();
    seed.shutdown();
    assert_files(&f, &dir);
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(seed_dir);
}

/// A crash between a rename and the next save of the resume data, simulated: the names on disk
/// disagree with the pieces the resume data has. The next start finds the files under the
/// names they have and renames them to the ones the pieces call for.
#[test]
fn a_restart_heals_names_a_crash_left_wrong() {
    let f = fixture(None);
    let (seed, seed_dir, port, _) = seeder(&f);
    let seed_addr = SocketAddr::from(([127, 0, 0, 1], port));
    let dir = temp_dir("names-crash");
    let state = temp_dir("names-crash-state");
    let root = dir.join("swarm-test");
    let (first, before) = {
        let leech = start_names(true, 200_000, Some(state.clone()));
        let mut w = Watch::new(leech.handle());
        let id = add(&mut w, &f, &dir);
        wait_state(&mut w, id, TorrentState::Downloading, 10);
        leech.handle().torrent(id).connect_peer(seed_addr);
        let first = wait(&mut w, 60, "a file completed", |a| match a {
            Alert::FileCompleted { id: i, index } if *i == id => Some(*index as usize),
            _ => None,
        });
        wait_listing(&dir, 10, "the completed file renamed", |l| {
            l.contains(&NAMES[first].to_owned()) && suffixed(l)
        });
        leech.handle().torrent(id).pause();
        wait(&mut w, 10, "paused", |a| status_of(a, id).filter(|s| s.flags.contains(TorrentFlags::PAUSED)));
        std::thread::sleep(Duration::from_millis(300));
        leech.shutdown();
        (first, listing(&dir))
    };
    // the complete file back under .!ut, an incomplete one under its plain name
    // beta, the largest, is the least likely to be completed by a piece hashed after the stop
    let ut = |n: &&String| n.ends_with(".!ut");
    let incomplete = before.iter().filter(ut).find(|n| n.starts_with("sub/beta")).or(before.iter().find(ut));
    let incomplete = incomplete.unwrap().clone();
    let complete = root.join(NAMES[first]);
    std::fs::rename(&complete, root.join(format!("{}.!ut", NAMES[first]))).unwrap();
    std::fs::rename(root.join(&incomplete), root.join(incomplete.trim_end_matches(".!ut"))).unwrap();
    assert_ne!(listing(&dir), before);

    let leech = start_names(true, 10_000, Some(state.clone()));
    let mut w = Watch::new(leech.handle());
    let id = first_restored(&mut w).id;
    let (done, rechecked) = resume_after_restart(&mut w, &leech, id);
    assert!(!rechecked, "the files were found where they are: no recheck");
    // (a piece hashed after the stop may have completed another file, renamed now too)
    wait_listing(&dir, 10, "the names healed", |l| {
        l.contains(&NAMES[first].to_owned()) && l.contains(&incomplete) && suffixed(l)
    });
    // (the restart reconnects to the seed at 10 kB/s: now at full speed)
    leech.handle().apply_settings(names_settings(true, 0));
    leech.handle().torrent(id).connect_peer(seed_addr);
    finished_with_files(&mut w, id, 60);
    assert_eq!(listing(&dir), plain_names());
    let st = wait_state(&mut w, id, TorrentState::Seeding, 10);
    assert_eq!(st.total_failed_bytes, 0);
    let (payload, redundant) = (st.total_payload_download, st.total_redundant_bytes);
    assert_eq!(payload + redundant, st.total - done, "payload {payload}, redundant {redundant}, done {done}");
    leech.shutdown();
    seed.shutdown();
    assert_files(&f, &dir);
    for d in [dir, state, seed_dir] {
        let _ = std::fs::remove_dir_all(d);
    }
}

/// beta skipped: pieces 9 and 39, which it shares with alpha and gamma, keep its part in the
/// part file, and it gets no file of any name; unskipped, it is downloaded under `.!ut` and ends
/// plain.
#[test]
fn a_skipped_file_beside_shared_pieces_gets_no_file_until_it_is_wanted() {
    use rookparcel_core::DownloadPriority;
    let f = fixture(None);
    let (seed, seed_dir, port, _) = seeder(&f);
    let dir = temp_dir("names-skip");
    let part = dir.join(format!(".{}.parts", hex(&f.info_hash)));
    let leech = start_names(true, 0, None);
    let mut w = Watch::new(leech.handle());
    let mut p = AddTorrentParams::new(TorrentSource::TorrentFile(f.torrent.clone()), dir.to_string_lossy());
    p.flags = TorrentFlags::empty();
    p.file_priorities = vec![DownloadPriority::NORMAL, DownloadPriority::DONT_DOWNLOAD];
    leech.handle().add_torrent(p);
    let id = wait(&mut w, 5, "add", |a| match a {
        Alert::TorrentAdded { id, .. } => Some(*id),
        _ => None,
    });
    wait_state(&mut w, id, TorrentState::Downloading, 10);
    leech.handle().torrent(id).connect_peer(SocketAddr::from(([127, 0, 0, 1], port)));
    let completed = finished_with_files(&mut w, id, 60);
    assert_eq!(completed, [0, 2]);
    let st = wait_state(&mut w, id, TorrentState::Finished, 10);
    assert_eq!(st.total_failed_bytes, 0, "the shared pieces pass");
    assert_eq!(listing(&dir), ["alpha.bin", "empty", "sub/gamma.txt"]);
    assert!(part.exists(), "beta's part of the shared pieces");
    for i in [0, 2] {
        let (name, data) = &f.files[i];
        assert!(std::fs::read(dir.join("swarm-test").join(name)).unwrap() == *data, "{name}");
    }
    // wanted now: from a second seed (the first one was closed as redundant)
    let (seed2, seed2_dir, port2, _) = seeder(&f);
    leech.handle().torrent(id).set_file_priority(1, DownloadPriority::NORMAL);
    leech.handle().torrent(id).connect_peer(SocketAddr::from(([127, 0, 0, 1], port2)));
    let st = wait_state(&mut w, id, TorrentState::Seeding, 60);
    assert_eq!(st.total_failed_bytes, 0);
    wait_listing(&dir, 10, "beta plain", |l| l == plain_names());
    assert!(!part.exists());
    leech.shutdown();
    seed.shutdown();
    seed2.shutdown();
    assert_files(&f, &dir);
    for d in [dir, seed_dir, seed2_dir] {
        let _ = std::fs::remove_dir_all(d);
    }
}

/// A download moved midway takes its `.!ut` files along and finishes under the plain names at
/// the new place; one removed with its data midway leaves no `.!ut` file behind.
#[test]
fn suffixed_files_move_and_are_removed_with_the_data() {
    use rookparcel_core::{MoveFlags, RemoveFlags};
    let f = fixture(None);
    let (seed, seed_dir, port, _) = seeder(&f);
    let seed_addr = SocketAddr::from(([127, 0, 0, 1], port));
    let dir = temp_dir("names-move");
    let (from, to) = (dir.join("from"), dir.join("to"));
    let rate = 150_000;
    let leech = start_names(true, rate, None);
    let mut w = Watch::new(leech.handle());
    let id = add(&mut w, &f, &from);
    wait_state(&mut w, id, TorrentState::Downloading, 10);
    leech.handle().torrent(id).connect_peer(seed_addr);
    wait_listing(&from, 30, "a .!ut file", suffixed);
    leech.handle().torrent(id).move_storage(to.to_string_lossy(), MoveFlags::AlwaysReplaceFiles);
    wait(&mut w, 20, "moved", |a| match a {
        Alert::StorageMoved { id: i, .. } if *i == id => Some(()),
        Alert::StorageMovedFailed { error, .. } => panic!("move failed: {error}"),
        _ => None,
    });
    assert!(listing(&from).is_empty(), "nothing left behind: {:?}", listing(&from));
    leech.handle().apply_settings(names_settings(true, 0));
    finished_with_files(&mut w, id, 60);
    assert_eq!(listing(&to), plain_names());
    assert_files(&f, &to);
    leech.handle().remove_torrent(id, RemoveFlags::DELETE_FILES);
    wait(&mut w, 20, "deleted", |a| {
        matches!(a, Alert::TorrentDeleted { id: i, .. } if *i == id).then_some(())
    });

    // again, removed with its data midway
    leech.handle().apply_settings(names_settings(true, rate));
    let id = add(&mut w, &f, &from);
    wait_state(&mut w, id, TorrentState::Downloading, 10);
    leech.handle().torrent(id).connect_peer(seed_addr);
    wait_listing(&from, 30, "a .!ut file", suffixed);
    leech.handle().remove_torrent(id, RemoveFlags::DELETE_FILES);
    wait(&mut w, 20, "deleted", |a| match a {
        Alert::TorrentDeleted { id: i, .. } if *i == id => Some(()),
        Alert::TorrentDeleteFailed { error, .. } => panic!("delete failed: {error}"),
        _ => None,
    });
    assert!(!from.join("swarm-test").exists(), "left: {:?}", listing(&from));
    leech.shutdown();
    seed.shutdown();
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(seed_dir);
}

/// The review's F1: a stop and a start right after a file completes (Force Re-Check is both in
/// one go; Pause then Resume) while the old storage's rename may still wait behind its writes.
/// The new storage starts only once that rename is done, so it never finds a name the file is
/// about to lose: no file ends up twice (`x` beside a fresh `x.!ut`) and the names end plain.
fn restarts_right_after_files_complete(recheck: bool) {
    let f = fixture(None);
    let (seed, seed_dir, port, _) = seeder(&f);
    let seed_addr = SocketAddr::from(([127, 0, 0, 1], port));
    let dir = temp_dir(if recheck { "names-recheck-race" } else { "names-pause-race" });
    // (a pause keeps the seed's close time: without this the seed is tried again only after a
    // minute)
    let leech = Session::start(SessionParams {
        settings: Settings { min_reconnect_time: 1, ..names_settings(true, 400_000) },
        ..Default::default()
    })
    .expect("session starts");
    let mut w = Watch::new(leech.handle());
    let id = add(&mut w, &f, &dir);
    wait_state(&mut w, id, TorrentState::Downloading, 10);
    leech.handle().torrent(id).connect_peer(seed_addr);
    let (mut restarts, mut finished) = (0, false);
    while !finished {
        let completed = wait(&mut w, 60, "a file completed", |a| match a {
            Alert::FileCompleted { id: i, .. } if *i == id => Some(true),
            Alert::TorrentFinished { id: i } if *i == id => Some(false),
            _ => None,
        });
        if !completed {
            break;
        }
        let t = leech.handle().torrent(id);
        if recheck {
            t.force_recheck();
        } else {
            t.pause();
            t.resume();
        }
        restarts += 1;
        // checked again, then to the seed again (a stop closes the connections); the download
        // may have finished meanwhile (posted once, before or after the check)
        wait(&mut w, 30, "checked", |a| match a {
            Alert::TorrentFinished { id: i } if *i == id => {
                finished = true;
                None
            }
            Alert::TorrentChecked { id: i } if *i == id => Some(()),
            _ => None,
        });
        leech.handle().torrent(id).connect_peer(seed_addr);
    }
    assert!(restarts > 0);
    // a file found under a name it was losing would be downloaded again into a new `.!ut`
    // beside the complete one, which could then never get its name: the end shows it
    let st = wait_state(&mut w, id, TorrentState::Seeding, 30);
    assert_eq!(st.total_done, st.total);
    assert_eq!(st.total_failed_bytes, 0);
    wait_listing(&dir, 10, "the plain names", |l| l == plain_names());
    leech.shutdown();
    seed.shutdown();
    assert_eq!(listing(&dir), plain_names());
    assert_files(&f, &dir);
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(seed_dir);
}

#[test]
fn a_recheck_right_after_a_file_completes_finds_the_names_it_will_have() {
    restarts_right_after_files_complete(true);
}

#[test]
fn a_pause_and_resume_right_after_a_file_completes_finds_the_names_it_will_have() {
    restarts_right_after_files_complete(false);
}

/// The review's F3: thousands of tiny files, dozens completed by each piece. Names jobs are
/// coalesced (one in flight per storage, one more when it answers), and `TorrentFinished`
/// still waits for the last renames.
#[test]
fn thousands_of_tiny_files_end_under_their_plain_names() {
    let sizes: Vec<(String, usize)> =
        (0..3000).map(|i| (format!("d{}/f{i:04}.bin", i / 500), 600 + i % 211)).collect();
    let f = fixture_of(&sizes, None, 0, PIECE);
    let (seed, seed_dir, port, _) = seeder(&f);
    let dir = temp_dir("names-many");
    // (3,000 alerts at once would pass the queue's 2,000: the rest would be dropped)
    let leech = Session::start(SessionParams {
        settings: Settings { alert_queue_size: 20_000, ..names_settings(true, 0) },
        ..Default::default()
    })
    .expect("session starts");
    let mut w = Watch::new(leech.handle());
    let id = add(&mut w, &f, &dir);
    wait_state(&mut w, id, TorrentState::Downloading, 30);
    leech.handle().torrent(id).connect_peer(SocketAddr::from(([127, 0, 0, 1], port)));
    let completed = finished_with_files(&mut w, id, 120);
    assert_eq!(completed, (0..3000).collect::<Vec<u32>>(), "one FileCompleted per file");
    // the plain names are there when `TorrentFinished` comes
    let l = listing(&dir);
    assert_eq!(l.len(), 3000);
    assert!(!suffixed(&l), "{:?}", l.iter().filter(|n| n.ends_with(".!ut")).collect::<Vec<_>>());
    let st = wait_state(&mut w, id, TorrentState::Seeding, 10);
    assert_eq!(st.total_failed_bytes, 0);
    leech.shutdown();
    seed.shutdown();
    assert_files(&f, &dir);
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(seed_dir);
}

/// Whether files in `dir` can be pre-allocated here (this platform and its file system, D92).
fn can_preallocate(dir: &Path) -> bool {
    let p = dir.join("probe");
    let f = std::fs::File::create(&p).unwrap();
    let r = rookparcel_core::preallocate(&f, 4096).ok() == Some(rookparcel_core::Allocation::Reserved);
    drop(f);
    std::fs::remove_file(p).unwrap();
    rookparcel_core::PREALLOCATE_SUPPORTED && r
}

/// A leech with Pre-allocate all files on, `.!ut` names on and a download limit (0: none).
fn start_preallocating(rate: u32, state_dir: Option<PathBuf>) -> Session {
    let settings = Settings { preallocate_files: true, ..names_settings(true, rate) };
    Session::start(SessionParams { settings, state_dir, ..Default::default() }).expect("session starts")
}

/// D92 end to end: the check makes the wanted files at full length (`.!ut` names, space
/// reserved) before any data comes, the download fills them, and they end plain and whole.
#[test]
fn a_preallocated_download_fills_its_reserved_files() {
    let f = fixture(None);
    let (seed, seed_dir, port, _) = seeder(&f);
    let dir = temp_dir("prealloc-download");
    let can = can_preallocate(&dir);
    let leech = start_preallocating(0, None);
    let mut w = Watch::new(leech.handle());
    let id = add(&mut w, &f, &dir);
    wait_state(&mut w, id, TorrentState::Downloading, 10);
    if can {
        let l = listing(&dir);
        assert_eq!(
            l,
            ["alpha.bin.!ut", "empty", "sub/beta.bin.!ut", "sub/gamma.txt.!ut"],
            "made by the check"
        );
        for (name, data) in f.files.iter().filter(|(_, d)| !d.is_empty()) {
            let p = dir.join("swarm-test").join(format!("{name}.!ut"));
            let m = std::fs::metadata(&p).unwrap();
            assert_eq!(m.len(), data.len() as u64, "{name} at full length");
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                assert!(
                    m.blocks() * 512 >= data.len() as u64,
                    "{name}: space reserved, {} blocks",
                    m.blocks()
                );
            }
        }
    } else {
        // (an empty file is made by any check)
        assert_eq!(listing(&dir), ["empty"], "nothing else made where it cannot reserve");
    }
    leech.handle().torrent(id).connect_peer(SocketAddr::from(([127, 0, 0, 1], port)));
    finished_with_files(&mut w, id, 60);
    assert_eq!(listing(&dir), plain_names());
    let st = wait_state(&mut w, id, TorrentState::Seeding, 10);
    assert_eq!(st.total_failed_bytes, 0);
    leech.shutdown();
    seed.shutdown();
    assert_files(&f, &dir);
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(seed_dir);
}

/// A same-size replacement with the same write time survives both immediate
/// deletion of a restored, stopped torrent and a fast resume before deletion.
#[test]
fn deleting_after_a_restart_preserves_a_replacement_with_the_same_length_and_time() {
    use rookparcel_core::RemoveFlags;
    for paused in [true, false] {
        let f = fixture(None);
        let dir = temp_dir("delete-replaced");
        let state = temp_dir("delete-replaced-state");
        write_files(&f, &dir);
        {
            let session = start(Some(state.clone()));
            let mut w = Watch::new(session.handle());
            let id = add(&mut w, &f, &dir);
            wait_state(&mut w, id, TorrentState::Seeding, 10);
            if paused {
                session.handle().torrent(id).pause();
                wait(&mut w, 10, "paused", |a| {
                    status_of(a, id).filter(|s| s.flags.contains(TorrentFlags::PAUSED))
                });
            }
            session.shutdown();
        }

        let sub = dir.join("swarm-test/sub");
        let path = sub.join("gamma.txt");
        let modified = path.metadata().unwrap().modified().unwrap();
        std::fs::rename(&path, dir.join("original")).unwrap();
        let data = vec![37; f.files[2].1.len()];
        std::fs::write(&path, &data).unwrap();
        std::fs::File::options().write(true).open(&path).unwrap().set_modified(modified).unwrap();
        assert_eq!(path.metadata().unwrap().modified().unwrap(), modified);
        std::fs::write(sub.join("Thumbs.db"), b"keep").unwrap();

        let session = start(Some(state.clone()));
        let mut w = Watch::new(session.handle());
        let id = first_restored(&mut w).id;
        if !paused {
            wait_state(&mut w, id, TorrentState::Seeding, 10);
        }
        session.handle().remove_torrent(id, RemoveFlags::DELETE_FILES);
        let mut logged = false;
        wait(&mut w, 10, "deleted", |a| match a {
            Alert::Log { id: Some(i), message } if *i == id => {
                logged |= message.contains("gamma.txt") && message.contains("kept");
                None
            }
            Alert::TorrentDeleted { id: i, .. } if *i == id => Some(()),
            Alert::TorrentDeleteFailed { error, .. } => panic!("delete failed: {error}"),
            _ => None,
        });
        session.shutdown();
        assert!(logged);
        // The pre-existing empty file has no pieces a check could verify.
        assert_eq!(listing(&dir), ["empty", "sub/Thumbs.db", "sub/gamma.txt"]);
        assert_eq!(std::fs::read(path).unwrap(), data);
        for d in [dir, state] {
            let _ = std::fs::remove_dir_all(d);
        }
    }
}

#[test]
fn deleting_after_a_restart_only_cleans_the_original_folders() {
    use rookparcel_core::RemoveFlags;
    let f = fixture(None);
    for replaced in [false, true] {
        let dir = temp_dir("delete-directory");
        let state = temp_dir("delete-directory-state");
        write_files(&f, &dir);
        // Let Rookparcel create the empty file so the folder can become empty.
        std::fs::remove_file(dir.join("swarm-test/empty")).unwrap();
        {
            let session = start(Some(state.clone()));
            let mut w = Watch::new(session.handle());
            let id = add(&mut w, &f, &dir);
            wait_state(&mut w, id, TorrentState::Seeding, 10);
            session.handle().torrent(id).pause();
            wait(&mut w, 10, "paused", |a| {
                status_of(a, id).filter(|s| s.flags.contains(TorrentFlags::PAUSED))
            });
            session.shutdown();
        }
        let root = dir.join("swarm-test");
        let sub = root.join("sub");
        if replaced {
            std::fs::rename(&sub, dir.join("saved")).unwrap();
            std::fs::create_dir(&sub).unwrap();
        } else {
            for name in ["beta.bin", "gamma.txt"] {
                std::fs::rename(sub.join(name), dir.join(name)).unwrap();
            }
        }
        std::fs::write(sub.join("Thumbs.db"), b"cache").unwrap();
        let session = start(Some(state.clone()));
        let mut w = Watch::new(session.handle());
        let id = first_restored(&mut w).id;
        session.handle().remove_torrent(id, RemoveFlags::DELETE_FILES);
        wait(&mut w, 10, "deleted", |a| match a {
            Alert::TorrentDeleted { id: i, .. } if *i == id => Some(()),
            Alert::TorrentDeleteFailed { error, .. } => panic!("delete failed: {error}"),
            _ => None,
        });
        session.shutdown();
        if replaced {
            assert_eq!(listing(&dir), ["sub/Thumbs.db"]);
            assert_eq!(std::fs::read(sub.join("Thumbs.db")).unwrap(), b"cache");
        } else {
            assert!(!root.exists(), "only original folders and metadata remained");
        }
        let saved = if replaced { dir.join("saved") } else { dir.clone() };
        assert_eq!(std::fs::read(saved.join("gamma.txt")).unwrap(), f.files[2].1);
        for d in [dir, state] {
            let _ = std::fs::remove_dir_all(d);
        }
    }
}

/// A pre-allocated partial can be deleted after a restart, even before
/// the first downloaded block. Its file record was made at creation.
#[test]
fn preallocated_files_are_deleted_with_the_data_after_a_restart() {
    use rookparcel_core::RemoveFlags;
    let f = fixture(None);
    let dir = temp_dir("prealloc-delete");
    let state = temp_dir("prealloc-delete-state");
    let can = can_preallocate(&dir);
    {
        let leech = start_preallocating(0, Some(state.clone()));
        let mut w = Watch::new(leech.handle());
        let id = add(&mut w, &f, &dir);
        wait_state(&mut w, id, TorrentState::Downloading, 10);
        assert_eq!(listing(&dir).len(), if can { 4 } else { 1 }, "{:?}", listing(&dir));
        leech.handle().torrent(id).pause();
        wait(&mut w, 10, "paused", |a| status_of(a, id).filter(|s| s.flags.contains(TorrentFlags::PAUSED)));
        leech.shutdown();
    }
    let leech = start_preallocating(0, Some(state.clone()));
    let mut w = Watch::new(leech.handle());
    let id = first_restored(&mut w).id;
    leech.handle().remove_torrent(id, RemoveFlags::DELETE_FILES);
    wait(&mut w, 20, "deleted", |a| match a {
        Alert::TorrentDeleted { id: i, .. } if *i == id => Some(()),
        Alert::TorrentDeleteFailed { error, .. } => panic!("delete failed: {error}"),
        _ => None,
    });
    assert!(!dir.join("swarm-test").exists(), "left: {:?}", listing(&dir));
    leech.shutdown();
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(state);
}

/// The 1.2.139 review's finding: a move that keeps a file it finds at the new path (another
/// client's `alpha.bin.!ut` there) must take that file out of the record of pre-allocated
/// files, or Delete Data after a restart deletes it as the torrent's own; the files the move
/// brought go with the data as before.
#[test]
fn a_file_kept_by_a_move_is_not_deleted_as_preallocated() {
    use rookparcel_core::{MoveFlags, RemoveFlags};
    let f = fixture(None);
    let dir = temp_dir("prealloc-move");
    let dest = temp_dir("prealloc-move-dest");
    let state = temp_dir("prealloc-move-state");
    std::fs::create_dir_all(dest.join("swarm-test")).unwrap();
    std::fs::write(dest.join("swarm-test/alpha.bin.!ut"), b"another client's partial").unwrap();
    {
        let leech = start_preallocating(0, Some(state.clone()));
        let mut w = Watch::new(leech.handle());
        let id = add(&mut w, &f, &dir);
        wait_state(&mut w, id, TorrentState::Downloading, 10);
        leech.handle().torrent(id).pause();
        wait(&mut w, 10, "paused", |a| status_of(a, id).filter(|s| s.flags.contains(TorrentFlags::PAUSED)));
        leech.handle().torrent(id).move_storage(dest.to_string_lossy().into_owned(), MoveFlags::DontReplace);
        wait(&mut w, 20, "moved", |a| match a {
            Alert::StorageMoved { id: i, .. } if *i == id => Some(()),
            Alert::StorageMovedFailed { error, .. } => panic!("move failed: {error}"),
            _ => None,
        });
        leech.shutdown();
    }
    let leech = start_preallocating(0, Some(state.clone()));
    let mut w = Watch::new(leech.handle());
    let id = first_restored(&mut w).id;
    leech.handle().remove_torrent(id, RemoveFlags::DELETE_FILES);
    wait(&mut w, 20, "deleted", |a| match a {
        Alert::TorrentDeleted { id: i, .. } if *i == id => Some(()),
        Alert::TorrentDeleteFailed { error, .. } => panic!("delete failed: {error}"),
        _ => None,
    });
    assert_eq!(listing(&dest), ["alpha.bin.!ut"], "only theirs is left");
    assert_eq!(std::fs::read(dest.join("swarm-test/alpha.bin.!ut")).unwrap(), b"another client's partial");
    leech.shutdown();
    for d in [dir, dest, state] {
        let _ = std::fs::remove_dir_all(d);
    }
}
