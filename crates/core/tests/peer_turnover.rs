//! Loopback tests for peer turnover (libtorrent `peer_turnover`, `peer_turnover_cutoff`,
//! `peer_turnover_interval`): a downloading session at its connection limit, with another
//! known peer waiting, drops the least useful peer every interval (never the one it is
//! interested in) and connects to the waiting one; with no peer waiting it keeps them all.
//! The peers are scripted: they answer the handshake, one of them with a full bitfield, and
//! then stay quiet.

use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use rookparcel_core::bencode::Entry;
use rookparcel_core::crypto::Sha1;
use rookparcel_core::{
    AddTorrentParams, Alert, EncPolicy, Session, SessionHandle, SessionParams, Settings, TorrentFlags,
    TorrentId, TorrentSource,
};

const PIECE: usize = 32 * 1024;
const PIECES: usize = 7;

fn temp_dir(name: &str) -> PathBuf {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u8(1);
    let d =
        std::env::temp_dir().join(format!("lt-turnover-{name}-{}-{}", std::process::id(), h.finish() as u32));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn fixture_data() -> Vec<u8> {
    (0..PIECE * PIECES).map(|i| (i * 7 % 251) as u8).collect()
}

/// A one-file torrent of `PIECES` pieces (`tag` makes the info-hash differ between tests).
/// Returns the `.torrent` and its info-hash.
fn fixture(tag: &str) -> (Vec<u8>, [u8; 20]) {
    let data = fixture_data();
    let pieces: Vec<u8> = data.chunks(PIECE).flat_map(|c| Sha1::digest(c).0).collect();
    let mut info = Entry::new_dict();
    *info.key("length") = Entry::Int(data.len() as i64);
    *info.key("name") = Entry::Bytes(b"turnover-test.bin".to_vec());
    *info.key("piece length") = Entry::Int(PIECE as i64);
    *info.key("pieces") = Entry::Bytes(pieces);
    *info.key("x-tag") = Entry::Bytes(tag.as_bytes().to_vec());
    let info_hash = Sha1::digest(&info.bencode()).0;
    let mut t = Entry::new_dict();
    *t.key("info") = info;
    (t.bencode(), info_hash)
}

#[derive(Debug, PartialEq, Eq)]
enum Event {
    Connected(usize),
    Closed(usize),
}

/// Peer `index`: accepts one connection, answers the handshake (plain, no extensions), sends a
/// full bitfield if `has_all`, then reads until the connection closes.
fn quiet_peer(index: usize, info_hash: [u8; 20], has_all: bool, events: mpsc::Sender<Event>) -> SocketAddr {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = l.local_addr().unwrap();
    std::thread::spawn(move || {
        let Ok((mut s, _)) = l.accept() else { return };
        let mut hs = [0u8; 68];
        if s.read_exact(&mut hs).is_err() || hs[28..48] != info_hash {
            return;
        }
        let mut out = Vec::new();
        out.push(19);
        out.extend_from_slice(b"BitTorrent protocol");
        out.extend_from_slice(&[0; 8]);
        out.extend_from_slice(&info_hash);
        out.extend_from_slice(format!("-XX0000-{index:012}").as_bytes());
        if has_all {
            // bitfield: the seven pieces, the spare bit clear
            out.extend_from_slice(&2u32.to_be_bytes());
            out.extend_from_slice(&[5, 0xfe]);
        }
        if s.write_all(&out).is_err() {
            return;
        }
        let _ = events.send(Event::Connected(index));
        let mut buf = [0u8; 4096];
        while matches!(s.read(&mut buf), Ok(n) if n > 0) {}
        let _ = events.send(Event::Closed(index));
    });
    addr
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
        // the scripted peers speak plain TCP
        enable_outgoing_utp: false,
        enable_incoming_utp: false,
        out_enc_policy: EncPolicy::Disabled,
        in_enc_policy: EncPolicy::Disabled,
        connections_limit: 6,
        // the first turnover comes after an interval this short (libtorrent: after 90 s)
        peer_turnover_interval: 2,
        ..Settings::default()
    }
}

/// Takes alerts until `f` returns `Some` (as in `tests/swarm.rs`).
fn wait<T>(
    h: &SessionHandle,
    backlog: &mut VecDeque<Alert>,
    secs: u64,
    mut f: impl FnMut(&Alert) -> Option<T>,
) -> T {
    let deadline = Instant::now() + Duration::from_secs(secs);
    let mut alerts = Vec::new();
    loop {
        while let Some(a) = backlog.pop_front() {
            if let Some(v) = f(&a) {
                return v;
            }
        }
        assert!(Instant::now() < deadline, "timed out");
        std::thread::sleep(Duration::from_millis(30));
        h.pop_alerts(&mut alerts);
        backlog.extend(alerts.drain(..));
    }
}

/// A downloading session with the torrent added; the peers are not connected yet.
fn leech(tag: &str) -> (Session, TorrentId, [u8; 20], PathBuf) {
    let (torrent, info_hash) = fixture(tag);
    let dir = temp_dir(tag);
    let s = Session::start(SessionParams { settings: settings(), state_dir: None, ..Default::default() })
        .expect("session starts");
    let h = s.handle();
    let mut p = AddTorrentParams::new(TorrentSource::TorrentFile(torrent), dir.to_string_lossy());
    p.flags = TorrentFlags::empty();
    h.add_torrent(p);
    let mut backlog = VecDeque::new();
    let id = wait(&h, &mut backlog, 10, |a| match a {
        Alert::TorrentAdded { id, .. } => Some(*id),
        Alert::AddTorrentFailed { error, .. } => panic!("add failed: {error}"),
        _ => None,
    });
    // checked (nothing on disk) and downloading before the peers come
    wait(&h, &mut backlog, 10, |a| matches!(a, Alert::TorrentChecked { id: i } if *i == id).then_some(()));
    (s, id, info_hash, dir)
}

/// Connects the first `n` peers one by one, so they are connected in order.
fn connect(h: &SessionHandle, id: TorrentId, peers: &[SocketAddr], events: &mpsc::Receiver<Event>, n: usize) {
    for (i, &a) in peers.iter().enumerate().take(n) {
        h.torrent(id).connect_peer(a);
        assert_eq!(events.recv_timeout(Duration::from_secs(10)), Ok(Event::Connected(i)));
    }
}

#[test]
fn at_the_connection_limit_the_least_useful_peer_makes_room_for_a_waiting_one() {
    let (s, id, info_hash, dir) = leech("turnover");
    let h = s.handle();
    let (tx, events) = mpsc::channel();
    // peer 0 has every piece: we are interested in it, so it is the last to go
    let peers: Vec<SocketAddr> = (0..7).map(|i| quiet_peer(i, info_hash, i == 0, tx.clone())).collect();
    connect(&h, id, &peers, &events, 6);
    // at the limit: the seventh is known, but not connected
    h.torrent(id).connect_peer(peers[6]);
    assert!(events.recv_timeout(Duration::from_millis(500)).is_err(), "no room for the seventh peer yet");

    // within a turnover interval or two one of the quiet peers goes, and the seventh comes in
    let deadline = Instant::now() + Duration::from_secs(10);
    let (mut closed, mut seventh) = (Vec::new(), false);
    while closed.is_empty() || !seventh {
        let left = deadline.saturating_duration_since(Instant::now());
        match events.recv_timeout(left) {
            Ok(Event::Closed(i)) => closed.push(i),
            Ok(Event::Connected(6)) => seventh = true,
            Ok(e) => panic!("unexpected {e:?}"),
            Err(_) => panic!("timed out: closed {closed:?}, seventh connected: {seventh}"),
        }
    }
    assert!(!closed.contains(&0), "the peer we want pieces from stays: closed {closed:?}");
    s.shutdown();
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn without_a_peer_to_connect_instead_nobody_is_dropped() {
    let (s, id, info_hash, dir) = leech("no-turnover");
    let h = s.handle();
    let (tx, events) = mpsc::channel();
    let peers: Vec<SocketAddr> = (0..6).map(|i| quiet_peer(i, info_hash, false, tx.clone())).collect();
    connect(&h, id, &peers, &events, 6);
    // two turnover intervals pass
    match events.recv_timeout(Duration::from_secs(5)) {
        Err(mpsc::RecvTimeoutError::Timeout) => {}
        other => panic!("a peer was dropped: {other:?}"),
    }
    s.shutdown();
    let _ = std::fs::remove_dir_all(dir);
}

// #30: keep existing peers interested while other seeds wait for a connection.
// Exercise both directions of the handshake and verify a block on each new connection.
fn handshake(mut s: TcpStream, hash: [u8; 20], index: usize) -> TcpStream {
    s.set_nonblocking(false).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut hs = handshake_bytes(hash, index);
    s.write_all(&hs).unwrap();
    s.read_exact(&mut hs).unwrap();
    assert_eq!(hs[28..48], hash);
    s
}

fn handshake_bytes(hash: [u8; 20], index: usize) -> [u8; 68] {
    let mut hs = [0; 68];
    hs[0] = 19;
    hs[1..20].copy_from_slice(b"BitTorrent protocol");
    hs[28..48].copy_from_slice(&hash);
    hs[48..].copy_from_slice(format!("-XX0000-{index:012}").as_bytes());
    hs
}

fn verify_upload(s: &mut TcpStream, data: &[u8], already_unchoked: bool) {
    const REQUEST: &[u8] = &[0, 0, 0, 13, 6, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 64, 0];
    s.write_all(if already_unchoked { REQUEST } else { &[0, 0, 0, 1, 2] }).unwrap();
    loop {
        let mut len = [0; 4];
        s.read_exact(&mut len).unwrap();
        let n = u32::from_be_bytes(len) as usize;
        assert!(n <= 65536);
        let mut msg = vec![0; n];
        s.read_exact(&mut msg).unwrap();
        match msg.first() {
            Some(1) => s.write_all(REQUEST).unwrap(),
            Some(7) => {
                assert_eq!(&msg[1..9], &[0; 8]);
                assert_eq!(&msg[9..], &data[..16384]);
                return;
            }
            _ => {}
        }
    }
}

fn start_seeds(
    dir: &std::path::Path,
    settings: Settings,
    total: usize,
) -> (Session, u16, Vec<(TorrentId, [u8; 20])>) {
    use rookparcel_core::{IpFilter, PeerClassId};
    let session = Session::start(SessionParams { settings, ..Default::default() }).unwrap();
    let h = session.handle();
    // Use the ordinary global limit, without the local peer class's 150% weighting.
    let mut f = IpFilter::new();
    let ip = "127.0.0.1".parse().unwrap();
    f.add_rule(ip, ip, PeerClassId::GLOBAL.mask());
    h.set_peer_class_filter(f);
    let mut backlog = VecDeque::new();
    let port = wait(&h, &mut backlog, 10, |a| match a {
        Alert::ListenSucceeded { address, .. } => Some(address.port()),
        _ => None,
    });
    let mut seeds = Vec::new();
    let data = fixture_data();
    for i in 0..total {
        let (torrent, hash) = fixture(&i.to_string());
        let path = dir.join(i.to_string());
        std::fs::create_dir(&path).unwrap();
        std::fs::write(path.join("turnover-test.bin"), &data).unwrap();
        let mut p = AddTorrentParams::new(TorrentSource::TorrentFile(torrent), path.to_string_lossy());
        p.flags = TorrentFlags::empty();
        h.add_torrent(p);
        let id = wait(&h, &mut backlog, 10, |a| match a {
            Alert::TorrentChecked { id } => Some(*id),
            Alert::AddTorrentFailed { error, .. } => panic!("{error}"),
            _ => None,
        });
        seeds.push((id, hash));
    }
    (session, port, seeds)
}

fn saturated_seeds(total: usize, limit: usize, active: usize) {
    let dir = temp_dir("saturation");
    let settings = Settings {
        connections_limit: limit as i32,
        unchoke_slots_limit: -1,
        peer_turnover_interval: 1,
        ..settings()
    };
    let (session, port, seeds) = start_seeds(&dir, settings, total);
    let h = session.handle();
    let mut backlog = VecDeque::new();
    let data = fixture_data();
    let mut peers = Vec::new();
    for i in 0..limit {
        let stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let mut p = handshake(stream, seeds[i % active].1, i);
        if i < active {
            verify_upload(&mut p, &data, false);
        }
        peers.push(p);
    }
    let mut waiting = Vec::new();
    for (i, &(id, hash)) in seeds[active..2 * active].iter().enumerate() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        l.set_nonblocking(true).unwrap();
        h.torrent(id).connect_peer(l.local_addr().unwrap());
        waiting.push((l, hash, limit + i));
    }
    let start = Instant::now();
    while !waiting.is_empty() {
        waiting.retain(|(l, hash, i)| match l.accept() {
            Ok((s, _)) => {
                let mut p = handshake(s, *hash, *i);
                verify_upload(&mut p, &data, false);
                peers.push(p);
                false
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => true,
            Err(e) => panic!("{e}"),
        });
        assert!(
            start.elapsed() < Duration::from_secs(8),
            "{} of {active} seeds still waiting",
            waiting.len()
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    // At the cap, new peers may also find us first. Keep each one interested
    // and connected so the next arrival must replace another idle peer.
    for (i, &(_, hash)) in seeds[active..2 * active].iter().enumerate() {
        let stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let mut p = handshake(stream, hash, limit + active + i);
        verify_upload(&mut p, &data, false);
        peers.push(p);
    }
    h.post_session_stats();
    let connected = wait(&h, &mut backlog, 5, |a| match a {
        Alert::SessionStats(stats) => Some(stats.num_peers_connected),
        _ => None,
    });
    assert_eq!(connected as usize, limit);
    for p in &mut peers[..active] {
        verify_upload(p, &data, true);
    }
    session.shutdown();
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn full_session_makes_room_for_another_seed() {
    saturated_seeds(2, 6, 1);
}

#[test]
#[ignore = "opens over 400 sockets, requires a high file descriptor limit"]
fn turnover_233_seeds_at_200_connections() {
    saturated_seeds(233, 200, 11);
}

fn expect_closed(mut stream: TcpStream) {
    stream.set_read_timeout(Some(Duration::from_secs(4))).unwrap();
    match stream.read(&mut [0; 1]) {
        Ok(0) => {}
        Err(e)
            if matches!(
                e.kind(),
                std::io::ErrorKind::ConnectionReset | std::io::ErrorKind::ConnectionAborted
            ) => {}
        result => panic!("expected a closed connection, got {result:?}"),
    }
}

#[test]
fn incomplete_or_invalid_incoming_handshakes_cannot_evict_peers() {
    let dir = temp_dir("incoming");
    let (s, port, seeds) = start_seeds(&dir, Settings { handshake_timeout: 1, ..settings() }, 1);
    let hash = seeds[0].1;
    let connect = || TcpStream::connect(("127.0.0.1", port)).unwrap();
    let mut peers: Vec<_> = (0..6).map(|i| handshake(connect(), hash, i)).collect();
    // An unknown torrent must leave all six connections intact.
    let mut unknown = connect();
    unknown.write_all(&handshake_bytes([42; 20], 6)).unwrap();
    expect_closed(unknown);
    // Stop before the info-hash. Only one trial can wait, and it must time out.
    let mut partial = connect();
    partial.write_all(&[19]).unwrap();
    expect_closed(connect());
    expect_closed(partial);
    let data = fixture_data();
    for p in &mut peers {
        verify_upload(p, &data, false);
    }
    // No idle slot remains even for a complete, otherwise valid handshake.
    let mut extra = connect();
    extra.write_all(&handshake_bytes(hash, 7)).unwrap();
    expect_closed(extra);
    for p in &mut peers {
        verify_upload(p, &data, true);
    }
    s.shutdown();
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn incoming_utp_can_replace_an_idle_tcp_peer() {
    let dir = temp_dir("utp-turnover");
    let (seed, port, seeds) = start_seeds(&dir, Settings { enable_incoming_utp: true, ..settings() }, 1);
    let mut peers: Vec<_> =
        (0..6).map(|i| handshake(TcpStream::connect(("127.0.0.1", port)).unwrap(), seeds[0].1, i)).collect();
    verify_upload(&mut peers[0], &fixture_data(), false);
    let settings = Settings { enable_outgoing_tcp: false, enable_outgoing_utp: true, ..settings() };
    let client = Session::start(SessionParams { settings, ..Default::default() }).unwrap();
    let h = client.handle();
    let mut p = AddTorrentParams::new(
        TorrentSource::TorrentFile(fixture("0").0),
        dir.join("client").to_string_lossy(),
    );
    p.flags = TorrentFlags::empty();
    h.add_torrent(p);
    let mut backlog = VecDeque::new();
    let id = wait(&h, &mut backlog, 5, |a| match a {
        Alert::TorrentChecked { id } => Some(*id),
        _ => None,
    });
    h.torrent(id).connect_peer(([127, 0, 0, 1], port).into());
    wait(&h, &mut backlog, 10, |a| matches!(a, Alert::TorrentFinished { .. }).then_some(()));
    verify_upload(&mut peers[0], &fixture_data(), true);
    client.shutdown();
    seed.shutdown();
    std::fs::remove_dir_all(dir).unwrap();
}
