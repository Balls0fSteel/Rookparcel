// Ported from libtorrent-rasterbar 2.0.11: src/tracker_manager.cpp,
// src/http_tracker_connection.cpp, src/udp_tracker_connection.cpp, src/announce_entry.cpp
// Copyright (c) 2003-2020, Arvid Norberg and contributors. BSD-3-Clause, see THIRD-PARTY-NOTICES.md.
// Changes: request state machines driven by mio events and the session tick instead of asio
// callbacks. UDP trackers are reached from one ephemeral socket per address family (libtorrent
// shares the listen socket); connection ids are cached per endpoint for 60 s, as BEP 15 allows.
// HTTPS trackers go through the OS TLS layer (net::tls) between the socket and the HTTP bytes.
// Through a proxy (libtorrent `http_connection` with `proxy_settings`, `udp_tracker_connection`
// on a proxied `udp_socket`): HTTP requests wait while the proxy's name resolves; UDP tracker
// datagrams are queued for the engine to send through the SOCKS5 associate on its listen socket.
// UDP scrapes are batched: the scrapes asked for in one round of the engine loop go to each
// tracker in as few requests as BEP 15 allows (74 info-hashes each); libtorrent sends one
// info-hash per scrape request. A tracker entry boxes its announce state (libtorrent's
// `announce_endpoint`) and makes it with the first announce. Fixes from 2.0.16 (668e2e04f, the
// redirect URL length limit) and 2.1.3 (6b5dca687, dot segments in the SSRF announce path
// check; 519f9999d, intervals limited to a week, applied when an announce reply is taken).

//! Tracker requests and per-torrent tracker state.

use std::collections::HashMap;
use std::collections::hash_map::Entry as MapEntry;
use std::io::{self, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::num::NonZeroU32;
use std::sync::Arc;
use std::time::{Duration, Instant};

use mio::net::{TcpStream, UdpSocket};
use mio::{Interest, Registry, Token};

use super::Slab;
use super::interest::WriteInterest;
use super::proxy::{ProxyConfig, Tunnel};
use crate::net::bind::{Binding, connect_tcp, outgoing_from};
use crate::net::ip_filter::IpFilter;
use crate::net::resolver::{Resolved, Resolver};
use crate::net::tls::{self, TlsStream};
use crate::net::udp_recv::{RecvErr, RecvErrors};
use crate::proto::http::{self, ParseError, Url};
use crate::proto::proxy::Target;
use crate::proto::tracker::{
    self, AnnounceRequest, AnnounceResponse, Event, MAX_SCRAPE_BATCH, ScrapeEntry, UdpResponse, announce_url,
    scrape_url,
};
use crate::status::{AnnounceEntry, TrackerStatus};
use crate::types::{Sha1Hash, TorrentId};
use crate::util::string::string_begins_no_case;

pub(crate) const HTTP_TOKEN_BASE: usize = 0x2000_0000;
pub(crate) const UDP4_TOKEN: Token = Token(9);
pub(crate) const UDP6_TOKEN: Token = Token(10);

const UDP_CONNECTION_ID_LIFETIME: Duration = Duration::from_secs(60);
const UDP_ATTEMPTS: u32 = 3;
const UDP_FIRST_TIMEOUT: Duration = Duration::from_secs(5);

/// libtorrent 2.0.16 `http_connection` (668e2e04f): redirects to URLs longer than this are
/// rejected.
const MAX_REDIRECT_URL_SIZE: usize = 4096;

/// libtorrent 2.1.3 (519f9999d): the announce intervals are 32 bit second counts added to the
/// current time; they are limited to a week, to not overflow.
const MAX_INTERVAL: u32 = 7 * 24 * 60 * 60;

// --- Per-torrent tracker state (libtorrent announce_entry / announce_endpoint) ----------------

/// One tracker of a torrent. Every torrent keeps its list while stopped, so the entry is
/// compact (PLAN.md D21): the URL is shared with the other torrents announcing there
/// (`StrPool`), and the announce state (fail count, timers, the `started` / `completed` flags,
/// the last message, the tracker id) is boxed and made with the first announce, as a stopped
/// torrent that never ran has none. A scrape reply and the announce interval stay inline: the
/// frontends scrape stopped torrents, and read the interval to scrape no more often.
#[derive(Clone, Debug)]
pub(crate) struct TrackerEntry {
    pub url: Arc<str>,
    pub tier: u32,
    /// The `interval` of the tracker's last announce reply, in seconds (kept while the torrent
    /// is stopped, so frontends scrape it no more often); `None` until one came (or for 0).
    interval: Option<NonZeroU32>,
    pub scrape: Option<ScrapeEntry>,
    run: Option<Box<TrackerRun>>,
}

/// The announce state of a tracker (libtorrent `announce_endpoint`), made with the first
/// announce and kept while it says something (a message, `started` sent, working).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct TrackerRun {
    pub fails: u32,
    pub updating: bool,
    pub next_announce: Option<Instant>,
    /// Announces before this are refused by the tracker (`min interval`).
    pub min_announce: Option<Instant>,
    pub start_sent: bool,
    pub complete_sent: bool,
    pub working: bool,
    pub message: String,
    pub tracker_id: String,
}

impl TrackerEntry {
    pub fn new(url: Arc<str>, tier: u32) -> TrackerEntry {
        TrackerEntry { url, tier, interval: None, scrape: None, run: None }
    }

    fn run(&self) -> Option<&TrackerRun> {
        self.run.as_deref()
    }

    /// The announce state, made on first use.
    pub fn run_mut(&mut self) -> &mut TrackerRun {
        self.run.get_or_insert_with(Box::default)
    }

    pub fn fails(&self) -> u32 {
        self.run().map_or(0, |r| r.fails)
    }

    pub fn updating(&self) -> bool {
        self.run().is_some_and(|r| r.updating)
    }

    pub fn working(&self) -> bool {
        self.run().is_some_and(|r| r.working)
    }

    pub fn start_sent(&self) -> bool {
        self.run().is_some_and(|r| r.start_sent)
    }

    pub fn complete_sent(&self) -> bool {
        self.run().is_some_and(|r| r.complete_sent)
    }

    pub fn next_announce(&self) -> Option<Instant> {
        self.run().and_then(|r| r.next_announce)
    }

    pub fn message(&self) -> &str {
        self.run().map_or("", |r| r.message.as_str())
    }

    pub fn tracker_id(&self) -> &str {
        self.run().map_or("", |r| r.tracker_id.as_str())
    }

    pub fn interval(&self) -> Option<u32> {
        self.interval.map(NonZeroU32::get)
    }

    /// Announce at the next tick, forgetting the failures (a forced reannounce).
    pub fn announce_now(&mut self) {
        if let Some(r) = self.run.as_deref_mut() {
            r.next_announce = None;
            r.fails = 0;
        }
    }

    /// Announce as soon as the tracker allows (its `min interval`), for a change in what the
    /// torrent needs rather than a user's request: a tracker not announced to yet, busy or
    /// waiting out a failure is left to its own schedule.
    pub fn announce_soon(&mut self, now: Instant) {
        let Some(r) = self.run.as_deref_mut() else { return };
        if !r.start_sent || r.updating || r.fails > 0 {
            return;
        }
        // `None` is due at the next tick
        let soonest = r.min_announce.filter(|&m| m > now);
        if r.next_announce.is_some_and(|n| soonest.is_none_or(|s| s < n)) {
            r.next_announce = soonest;
        }
    }

    /// An announce reply (libtorrent `tracker_response` for the endpoint): `event` was sent,
    /// the tracker asked for `interval` (at least `min_announce_interval`, unless it asked for
    /// less than a minute itself) and `min_interval`. Without one, libtorrent's: 30 s for an
    /// HTTP reply (`http_tracker_connection`), 60 s for every UDP reply.
    pub fn announced(
        &mut self,
        event: Option<Event>,
        tracker_id: Option<&str>,
        interval: u32,
        min_interval: Option<u32>,
        min_announce_interval: u32,
        now: Instant,
    ) {
        // libtorrent 2.1.3 (519f9999d) limits both intervals to [0, 1 week] when it parses a
        // reply, the UDP one before `min_announce_interval` raises it
        let interval = interval.min(MAX_INTERVAL);
        self.interval = NonZeroU32::new(interval);
        let min_interval = min_interval
            .unwrap_or(if string_begins_no_case(b"udp://", self.url.as_bytes()) { 60 } else { 30 })
            .min(MAX_INTERVAL);
        let r = self.run_mut();
        r.updating = false;
        r.fails = 0;
        r.working = true;
        match event {
            Some(Event::Started) => r.start_sent = true,
            Some(Event::Completed) => r.complete_sent = true,
            _ => {}
        }
        if let Some(tid) = tracker_id {
            r.tracker_id = tid.to_owned();
        }
        let wait = interval.max(min_announce_interval.min(interval.max(60)));
        r.next_announce = Some(now + Duration::from_secs(wait as u64));
        r.min_announce = Some(now + Duration::from_secs(min_interval as u64));
    }

    /// libtorrent `announce_endpoint::failed` with the default `tracker_backoff` (250 %):
    /// 5 s, 17 s, 36 s, ... capped at an hour.
    pub fn failed(&mut self, message: String, now: Instant) {
        let r = self.run_mut();
        r.fails += 1;
        r.working = false;
        r.updating = false;
        r.message = message;
        let delay = (5.0 + 5.0 * (r.fails as f64).powi(2) * 2.5 / 1.0).min(3600.0);
        r.next_announce = Some(now + Duration::from_secs_f64(delay));
    }

    /// The torrent stopped: the next start announces `started` again. The announce state is
    /// freed if nothing of it is left to show.
    pub fn reset(&mut self) {
        let Some(r) = self.run.as_deref_mut() else { return };
        r.next_announce = None;
        r.min_announce = None;
        r.updating = false;
        r.start_sent = false;
        r.fails = 0;
        if *r == TrackerRun::default() {
            self.run = None;
        }
    }

    pub fn to_status(&self, now: Instant) -> AnnounceEntry {
        AnnounceEntry {
            url: self.url.to_string(),
            tier: self.tier,
            status: if self.updating() {
                TrackerStatus::Updating
            } else if self.fails() > 0 {
                TrackerStatus::Error
            } else if self.working() {
                TrackerStatus::Working
            } else {
                TrackerStatus::NotContacted
            },
            message: self.message().to_owned(),
            scrape_complete: self.scrape.map(|s| s.complete),
            scrape_incomplete: self.scrape.map(|s| s.incomplete),
            scrape_downloaded: self.scrape.map(|s| s.downloaded),
            next_announce: self.next_announce().map(|t| t.saturating_duration_since(now).as_secs() as u32),
            fails: self.fails(),
        }
    }
}

/// libtorrent's announce policy: which trackers to announce to now. Trackers are sorted by
/// tier. In each tier the first tracker that is not failing is used (all of them with
/// `all_trackers`); with `all_tiers` every tier gets one, otherwise only the first tier that has
/// a usable tracker.
pub(crate) fn trackers_to_announce(
    trackers: &[TrackerEntry],
    now: Instant,
    all_tiers: bool,
    all_trackers: bool,
) -> Vec<usize> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < trackers.len() {
        let tier = trackers[i].tier;
        let end = trackers[i..].iter().position(|t| t.tier != tier).map_or(trackers.len(), |n| i + n);
        let in_tier = i..end;
        i = end;
        let mut chosen = Vec::new();
        if all_trackers {
            chosen.extend(in_tier.clone());
        } else {
            // First non-failing tracker; if every one fails, the one that may retry soonest.
            let pick = in_tier
                .clone()
                .find(|&t| trackers[t].fails() == 0)
                .or_else(|| in_tier.clone().min_by_key(|&t| trackers[t].next_announce().unwrap_or(now)));
            chosen.extend(pick);
        }
        let usable = chosen.iter().any(|&t| trackers[t].fails() == 0);
        for t in chosen {
            let e = &trackers[t];
            if !e.updating() && e.next_announce().is_none_or(|n| n <= now) {
                out.push(t);
            }
        }
        if !all_tiers && usable {
            break;
        }
    }
    out
}

// --- Requests ---------------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub(crate) enum JobKind {
    Announce(AnnounceRequest),
    Scrape(Sha1Hash),
}

#[derive(Clone, Debug)]
pub(crate) struct TrackerJob {
    pub torrent: TorrentId,
    /// Index in the torrent's tracker list; `None` for fire-and-forget (stopped) announces.
    pub tracker: Option<usize>,
    pub url: String,
    pub kind: JobKind,
    /// Tracker addresses this filter blocks are not contacted (libtorrent
    /// `tracker_request::filter`).
    pub filter: Option<Arc<IpFilter>>,
    /// An announce that was out when its torrent stopped ([`TrackerManager::torrent_stopped`]):
    /// its answer belongs to no run, and is not applied to the next one.
    pub stale: bool,
}

impl TrackerJob {
    /// Drops the addresses the job's filter blocks (libtorrent `on_filter` /
    /// `udp_tracker_connection::start_announce`).
    fn filter_ips(&self, ips: &mut Vec<IpAddr>) {
        if let Some(f) = &self.filter {
            ips.retain(|ip| !f.is_blocked(*ip));
        }
    }
}

/// libtorrent `errors::banned_by_ip_filter`.
const BANNED_BY_IP_FILTER: &str = "banned by IP filter";

/// Addresses that reach this machine's own services, for the SSRF rule: loopback and the
/// unspecified address (`0.0.0.0` and `::` connect locally on Linux and macOS), also written as
/// IPv4-mapped IPv6 (`::ffff:127.0.0.1`), which `is_loopback` alone misses (SEC-12).
fn is_this_host(ip: IpAddr) -> bool {
    let ip = ip.to_canonical();
    ip.is_loopback() || ip.is_unspecified()
}

/// Peers that the tracker at `url` (reached at `ip`) may list (SEC-12, not in libtorrent):
/// none on this machine (loopback or unspecified, IPv4-mapped forms too) unless the tracker
/// runs here as well, so a tracker cannot make us connect to local services. Without an
/// address (through a proxy) the URL's host decides: an address or `localhost`.
fn drop_this_host_peers(peers: &mut Vec<SocketAddr>, url: &str, ip: Option<IpAddr>) {
    let here = match ip {
        Some(ip) => is_this_host(ip),
        None => crate::util::string::parse_url_components(url).is_ok_and(|p| {
            let host = p.host.trim_start_matches('[').trim_end_matches(']');
            is_localhost_name(host) || host.parse().is_ok_and(is_this_host)
        }),
    };
    if !here {
        peers.retain(|p| !is_this_host(p.ip()));
    }
}

/// libtorrent `http_tracker_connection::on_filter`'s SSRF rule: an announce to this machine
/// must look like a standard BitTorrent announce, a path starting with `/announce` (ASCII case
/// ignored here). Since 2.1.3 (6b5dca687) anything after `/announce`, before the query string
/// or fragment, that could introduce a path separator (`/../`, a backslash or a percent-encoding,
/// which covers an encoded `.`) makes it some other path, as the server may resolve it to one.
fn is_announce_path(path: &str) -> bool {
    const PREFIX: &[u8] = b"/announce";
    let path = path.as_bytes();
    if !string_begins_no_case(PREFIX, path) {
        return false;
    }
    let rest = &path[PREFIX.len()..];
    let end = rest.iter().position(|b| matches!(b, b'?' | b'#')).unwrap_or(rest.len());
    !rest[..end].iter().any(|b| matches!(b, b'/' | b'\\' | b'%'))
}

/// `localhost` and its subdomains (RFC 6761), for a name a proxy would resolve.
fn is_localhost_name(host: &str) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    host == "localhost" || host.ends_with(".localhost")
}

#[derive(Debug)]
pub(crate) enum TrackerOutcome {
    /// The reply and the tracker address it came from (libtorrent `tracker_response`'s
    /// `tracker_ip`), to whom the reply's `external ip` vote is attributed.
    Announce(AnnounceResponse, Option<IpAddr>),
    Scrape(ScrapeEntry),
    Failed(String),
}

/// A tracker connection: plain TCP, or TLS over TCP for `https://`.
enum Stream {
    Plain(TcpStream),
    Tls(Box<TlsStream<TcpStream>>),
}

impl Stream {
    fn tcp(&mut self) -> &mut TcpStream {
        match self {
            Stream::Plain(s) => s,
            Stream::Tls(s) => s.get_mut(),
        }
    }

    /// Whether the stream needs the socket's writability, with `unsent` request bytes
    /// ([`TlsStream::wants_write`]).
    fn wants_write(&mut self, unsent: bool) -> bool {
        match self {
            Stream::Plain(_) => unsent,
            Stream::Tls(s) => s.wants_write(unsent),
        }
    }
}

impl Read for Stream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            Stream::Plain(s) => s.read(buf),
            Stream::Tls(s) => s.read(buf),
        }
    }
}

impl Write for Stream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match self {
            Stream::Plain(s) => s.write(buf),
            Stream::Tls(s) => s.write(buf),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self {
            Stream::Plain(s) => s.flush(),
            Stream::Tls(s) => s.flush(),
        }
    }
}

struct HttpConn {
    job: TrackerJob,
    url: Url,
    /// A target the proxy resolves (or, for a plain HTTP proxy request, names in the URL).
    name: Option<Target>,
    addrs: Vec<SocketAddr>,
    /// The proxy handshake, once connected to the proxy.
    tunnel: Option<Tunnel>,
    /// The address being connected to.
    ip: Option<IpAddr>,
    stream: Option<Stream>,
    connected: bool,
    /// The stream's registration: `WRITABLE` only while connecting or writing (issue #9).
    interest: WriteInterest,
    request: Vec<u8>,
    written: usize,
    buf: Vec<u8>,
    /// Keeps its place in `buf` across reads.
    parser: http::ResponseParser,
    deadline: Instant,
    redirects: u32,
    /// The resolver cookie of the host lookup this connection waits for: an answer is taken
    /// only by the connection that asked for it, not by a later one in the same slab slot.
    lookup: Option<u64>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum UdpStage {
    Resolving,
    Connecting,
    Requesting,
}

struct UdpTxn {
    job: TrackerJob,
    /// Scrapes of other torrents sent in the same request, their info-hashes after `job`'s
    /// (and their counts in the reply in the same order).
    batch: Vec<TrackerJob>,
    port: u16,
    /// The tracker's address, sent to directly.
    ep: Option<SocketAddr>,
    /// Where datagrams go: the address, or through a proxy, maybe a host name.
    target: Option<Target>,
    stage: UdpStage,
    attempts: u32,
    deadline: Instant,
    connection_id: u64,
}

enum Waiting {
    Http(usize),
    Udp(u32),
}

/// The proxy trackers go through.
struct TrackerProxy {
    cfg: ProxyConfig,
    /// Unknown while its name resolves.
    addr: Option<SocketAddr>,
    /// Its name failed to resolve.
    error: Option<String>,
}

pub(crate) struct TrackerManager {
    /// The transfer cap's meter (D108): the engine puts its own here.
    pub meter: std::sync::Arc<super::usage::Meter>,
    http: Slab<HttpConn>,
    udp4: Option<UdpSocket>,
    udp6: Option<UdpSocket>,
    txns: HashMap<u32, UdpTxn>,
    connection_ids: HashMap<Target, (u64, Instant)>,
    proxy: Option<TrackerProxy>,
    /// HTTP requests waiting for the proxy's address.
    parked: Vec<TrackerJob>,
    /// UDP scrapes waiting to be sent together (`start_scrapes`).
    scrapes: Vec<TrackerJob>,
    /// UDP trackers go through the proxy: datagrams wait in `proxied_out` for the engine.
    udp_proxied: bool,
    /// ... but the proxy carries no UDP.
    udp_refused: bool,
    proxied_out: Vec<(Target, Vec<u8>)>,
    waiting: HashMap<u64, Waiting>,
    next_cookie: u64,
    results: Vec<(TrackerJob, TrackerOutcome)>,
    user_agent: String,
    completion_timeout: Duration,
    /// libtorrent `ssrf_mitigation`: an HTTP tracker on loopback is only asked for paths that
    /// start with `/announce`.
    ssrf_mitigation: bool,
    udp_buf: Vec<u8>,
    /// The UDP sockets (v4, v6) whose read stopped at the error cap (issue #19).
    udp_retry: [bool; 2],
    /// "Use only this network" (D54): the addresses requests leave from (`None`: any).
    bind: Option<Binding>,
    /// The UDP sockets' buffer sizes, for sockets opened again.
    buffers: (i32, i32),
}

/// A UDP tracker socket of a family, from `local` (port 0), registered under `token`.
fn udp_tracker_socket(local: IpAddr, token: Token, registry: &Registry) -> Option<UdpSocket> {
    let mut s = UdpSocket::bind(SocketAddr::new(local, 0)).ok()?;
    registry.register(&mut s, token, Interest::READABLE).ok()?;
    Some(s)
}

impl TrackerManager {
    pub fn new(registry: &Registry, user_agent: String) -> TrackerManager {
        TrackerManager {
            meter: std::sync::Arc::default(),
            http: Slab::default(),
            udp4: udp_tracker_socket(Ipv4Addr::UNSPECIFIED.into(), UDP4_TOKEN, registry),
            udp6: udp_tracker_socket(Ipv6Addr::UNSPECIFIED.into(), UDP6_TOKEN, registry),
            txns: HashMap::new(),
            connection_ids: HashMap::new(),
            proxy: None,
            parked: Vec::new(),
            scrapes: Vec::new(),
            udp_proxied: false,
            udp_refused: false,
            proxied_out: Vec::new(),
            waiting: HashMap::new(),
            next_cookie: 1,
            results: Vec::new(),
            user_agent,
            completion_timeout: Duration::from_secs(30),
            ssrf_mitigation: true,
            udp_buf: vec![0; 64 * 1024],
            udp_retry: [false; 2],
            bind: None,
            buffers: (0, 0),
        }
    }

    /// "Use only this network" (D54) bound torrent traffic to `bind` (`None`: unbound): HTTP
    /// requests connect from its addresses, and the UDP sockets are opened again on them. A
    /// family it has no address of gets no UDP socket.
    pub fn set_bind(&mut self, bind: Option<Binding>, registry: &Registry) {
        if self.bind == bind {
            return;
        }
        let (v4, v6) = match &bind {
            None => (Some(Ipv4Addr::UNSPECIFIED.into()), Some(Ipv6Addr::UNSPECIFIED.into())),
            Some(b) => (b.v4, b.v6),
        };
        for (sock, local, token) in [(&mut self.udp4, v4, UDP4_TOKEN), (&mut self.udp6, v6, UDP6_TOKEN)] {
            if let Some(mut old) = sock.take() {
                let _ = registry.deregister(&mut old);
            }
            *sock = local.and_then(|l| udp_tracker_socket(l, token, registry));
        }
        self.bind = bind;
        let (send, recv) = self.buffers;
        self.set_socket_buffer_size(send, recv);
    }

    /// The UDP tracker sockets' buffer sizes (libtorrent's tracker traffic shares the listen
    /// socket, which `update_socket_buffer_size` covers).
    pub fn set_socket_buffer_size(&mut self, send: i32, recv: i32) {
        self.buffers = (send, recv);
        for s in [self.udp4.as_ref(), self.udp6.as_ref()].into_iter().flatten() {
            let _ = crate::net::sys::set_socket_buffer_size(s, send, recv);
        }
    }

    pub fn set_options(&mut self, user_agent: &str, completion_timeout: u32, ssrf_mitigation: bool) {
        self.user_agent = user_agent.to_owned();
        self.completion_timeout = Duration::from_secs(completion_timeout.max(1) as u64);
        self.ssrf_mitigation = ssrf_mitigation;
    }

    /// Requests in flight.
    pub fn pending(&self) -> usize {
        self.http.len() + self.txns.len() + self.parked.len() + self.scrapes.len()
    }

    /// The proxy for tracker connections changed or its name resolved. Requests that waited for
    /// it go on (or fail, if its name did not resolve).
    pub fn set_proxy(
        &mut self,
        cfg: Option<ProxyConfig>,
        addr: Option<SocketAddr>,
        error: Option<String>,
        resolver: &Resolver,
        registry: &Registry,
        now: Instant,
    ) {
        self.proxy = cfg.map(|cfg| TrackerProxy { cfg, addr, error });
        for job in std::mem::take(&mut self.parked) {
            self.start(job, resolver, registry, now);
        }
    }

    /// UDP trackers go through the proxy (`refused`: which carries no UDP).
    pub fn set_udp_proxied(&mut self, proxied: bool, refused: bool) {
        self.udp_proxied = proxied;
        self.udp_refused = refused;
        if !proxied {
            self.proxied_out.clear();
        }
    }

    /// Datagrams to send through the proxy.
    pub fn take_proxied_out(&mut self) -> Vec<(Target, Vec<u8>)> {
        std::mem::take(&mut self.proxied_out)
    }

    /// Torrent `id` stopped: the announces it has out, and their answers not taken yet, are
    /// marked [`TrackerJob::stale`] (libtorrent resets the trackers when the torrent next
    /// starts announcing; bug hunt 2026-11-21 #4). Its scrapes stay as they are.
    pub fn torrent_stopped(&mut self, id: TorrentId) {
        let mark = |j: &mut TrackerJob| {
            if j.torrent == id && matches!(j.kind, JobKind::Announce(_)) {
                j.stale = true;
            }
        };
        self.http.iter_mut().for_each(|(_, c)| mark(&mut c.job));
        // a UDP batch holds scrapes only
        self.txns.values_mut().for_each(|t| mark(&mut t.job));
        self.parked.iter_mut().for_each(mark);
        self.results.iter_mut().for_each(|(j, _)| mark(j));
    }

    pub fn take_results(&mut self) -> Vec<(TrackerJob, TrackerOutcome)> {
        let mut results = std::mem::take(&mut self.results);
        if self.ssrf_mitigation {
            for (job, outcome) in &mut results {
                if let TrackerOutcome::Announce(r, ip) = outcome {
                    drop_this_host_peers(&mut r.peers, &job.url, *ip);
                }
            }
        }
        results
    }

    fn fail(&mut self, job: TrackerJob, msg: impl Into<String>) {
        self.results.push((job, TrackerOutcome::Failed(msg.into())));
    }

    /// Fails a UDP transaction's request and every scrape batched with it.
    fn fail_txn(&mut self, t: UdpTxn, msg: impl Into<String>) {
        let msg = msg.into();
        for job in std::iter::once(t.job).chain(t.batch) {
            self.fail(job, msg.clone());
        }
    }

    pub fn start(&mut self, job: TrackerJob, resolver: &Resolver, registry: &Registry, now: Instant) {
        let lower = job.url.to_ascii_lowercase();
        if lower.starts_with("udp://") && matches!(job.kind, JobKind::Scrape(_)) {
            // sent with the other scrapes of this round (`start_scrapes`)
            self.scrapes.push(job);
        } else if lower.starts_with("udp://") {
            self.start_udp(job, Vec::new(), resolver, now);
        } else if lower.starts_with("http://") || lower.starts_with("https://") {
            if let Some(p) = &self.proxy {
                if let Some(e) = &p.error {
                    let e = format!("proxy: {e}");
                    return self.fail(job, e);
                }
                if p.addr.is_none() {
                    self.parked.push(job);
                    return;
                }
            }
            let url = match &job.kind {
                JobKind::Announce(r) => Some(announce_url(&job.url, r)),
                JobKind::Scrape(ih) => scrape_url(&job.url, &[*ih]),
            };
            match url.as_deref().and_then(Url::parse) {
                Some(url) => self.start_http(job, url, 0, resolver, registry, now),
                None => self.fail(job, "invalid tracker URL"),
            }
        } else {
            self.fail(job, "unsupported tracker protocol")
        }
    }

    /// Sends the UDP scrapes queued since the last call: one request per tracker (host and
    /// port, and IP filter) for up to `MAX_SCRAPE_BATCH` torrents, in the order they were asked
    /// for.
    pub fn start_scrapes(&mut self, resolver: &Resolver, now: Instant) {
        if self.scrapes.is_empty() {
            return;
        }
        let mut groups: Vec<Vec<TrackerJob>> = Vec::new();
        // the group still taking scrapes for each tracker
        let mut open: HashMap<(String, u16, usize), usize> = HashMap::new();
        for job in std::mem::take(&mut self.scrapes) {
            let key = crate::util::string::parse_url_components(&job.url).ok().and_then(|p| {
                let filter = job.filter.as_ref().map_or(0, |f| Arc::as_ptr(f) as usize);
                Some((p.host.to_ascii_lowercase(), p.port?, filter))
            });
            // a URL that does not parse fails on its own in `start_udp`
            let Some(key) = key else {
                groups.push(vec![job]);
                continue;
            };
            match open.entry(key) {
                MapEntry::Occupied(e) if groups[*e.get()].len() < MAX_SCRAPE_BATCH => {
                    groups[*e.get()].push(job);
                }
                MapEntry::Occupied(mut e) => {
                    *e.get_mut() = groups.len();
                    groups.push(vec![job]);
                }
                MapEntry::Vacant(e) => {
                    e.insert(groups.len());
                    groups.push(vec![job]);
                }
            }
        }
        for mut jobs in groups {
            let first = jobs.remove(0);
            self.start_udp(first, jobs, resolver, now);
        }
    }

    fn cookie(&mut self, w: Waiting) -> u64 {
        let c = self.next_cookie;
        self.next_cookie += 1;
        self.waiting.insert(c, w);
        c
    }

    // --- HTTP -------------------------------------------------------------------------------

    fn start_http(
        &mut self,
        job: TrackerJob,
        url: Url,
        redirects: u32,
        resolver: &Resolver,
        registry: &Registry,
        now: Instant,
    ) {
        // through a proxy: an HTTP proxy is asked for plain http:// URLs directly; otherwise a
        // tunnel to the target, named or resolved here first
        let mut request = http::get_request(&url, &self.user_agent);
        let mut name = None;
        if let Some(p) = &self.proxy {
            let t = Target::new(&url.host, url.port);
            if p.cfg.plain_http(url.scheme == "https") {
                request = http::proxy_get_request(&url, &self.user_agent, p.cfg.creds());
                name = Some(t);
            } else if matches!(t, Target::Addr(_)) || p.cfg.resolves_names() {
                name = Some(t);
            }
        }
        if let Some(Target::Addr(a)) = &name {
            if job.filter.as_ref().is_some_and(|f| f.is_blocked(a.ip())) {
                return self.fail(job, BANNED_BY_IP_FILTER);
            }
        }
        // the SSRF rule of `http_resolved` for targets the proxy is asked for, which skip it
        // (and then reach the proxy host's own services)
        if self.ssrf_mitigation && !is_announce_path(&url.path) {
            let local = match &name {
                Some(Target::Addr(a)) => is_this_host(a.ip()),
                Some(Target::Host(h, _)) => is_localhost_name(h),
                None => false,
            };
            if local {
                return self.fail(job, BANNED_BY_IP_FILTER);
            }
        }
        let host = url.host.clone();
        let named = name.is_some();
        let slot = self.http.insert(HttpConn {
            job,
            url,
            name,
            tunnel: None,
            addrs: Vec::new(),
            ip: None,
            stream: None,
            connected: false,
            interest: WriteInterest::connecting(),
            request,
            written: 0,
            buf: Vec::new(),
            parser: http::ResponseParser::default(),
            deadline: now + self.completion_timeout,
            redirects,
            lookup: None,
        });
        if named {
            return self.http_connect_next(slot, registry);
        }
        let cookie = self.cookie(Waiting::Http(slot));
        if let Some(ips) = resolver.resolve(&host, cookie) {
            self.waiting.remove(&cookie);
            self.http_resolved(slot, ips, registry);
        } else if let Some(c) = self.http.get_mut(slot) {
            c.lookup = Some(cookie);
        }
    }

    fn http_resolved(&mut self, slot: usize, mut ips: Vec<IpAddr>, registry: &Registry) {
        let Some(c) = self.http.get_mut(slot) else { return };
        let any = !ips.is_empty();
        c.job.filter_ips(&mut ips);
        // libtorrent `http_tracker_connection::on_filter` (SSRF mitigation): a tracker URL, or a
        // redirect, that resolves to loopback must use the conventional `/announce` path, so a
        // torrent or a tracker cannot make us send requests to other local services.
        if self.ssrf_mitigation && !is_announce_path(&c.url.path) {
            ips.retain(|ip| !is_this_host(*ip));
        }
        if any && ips.is_empty() {
            let c = self.http.remove(slot).expect("present");
            return self.fail(c.job, BANNED_BY_IP_FILTER);
        }
        let port = c.url.port;
        c.addrs = ips.into_iter().rev().map(|ip| SocketAddr::new(ip, port)).collect();
        self.http_connect_next(slot, registry);
    }

    fn http_connect_next(&mut self, slot: usize, registry: &Registry) {
        let Some(c) = self.http.get_mut(slot) else { return };
        if let Some(mut s) = c.stream.take() {
            let _ = registry.deregister(s.tcp());
        }
        let proxy = self.proxy.as_ref().map(|p| (&p.cfg, p.addr));
        loop {
            // the address to connect to, and what to ask a proxy for
            let (addr, target) = match (c.name.take(), proxy) {
                (Some(t), Some((_, Some(proxy)))) => (proxy, t),
                (None, Some((_, Some(proxy)))) => match c.addrs.pop() {
                    Some(a) => (proxy, Target::Addr(a)),
                    None => break,
                },
                (None, None) => match c.addrs.pop() {
                    Some(a) => (a, Target::Addr(a)),
                    None => break,
                },
                _ => break,
            };
            c.tunnel = None;
            if let Some((cfg, _)) = proxy {
                if !cfg.plain_http(c.url.scheme == "https") {
                    match cfg.tunnel(&target) {
                        Ok(hs) => c.tunnel = Some(Tunnel::new(hs)),
                        Err(e) => {
                            let c = self.http.remove(slot).expect("present");
                            return self.fail(c.job, format!("proxy: {e}"));
                        }
                    }
                }
            }
            // a proxy is reached as configured; a direct request leaves from the bound network
            let from = if proxy.is_some() { Ok(None) } else { outgoing_from(self.bind.as_ref(), addr) };
            if let Ok(mut s) = from.and_then(|from| connect_tcp(from, addr)) {
                if registry
                    .register(&mut s, Token(HTTP_TOKEN_BASE + slot), Interest::READABLE | Interest::WRITABLE)
                    .is_ok()
                {
                    // A fresh TLS session per address: the ClientHello waits in it until the
                    // TCP connection is up.
                    c.stream = Some(if c.url.scheme == "https" {
                        match tls::client(&c.url.host) {
                            Ok(t) => Stream::Tls(Box::new(TlsStream::new(s, t))),
                            Err(e) => {
                                let _ = registry.deregister(&mut s);
                                let c = self.http.remove(slot).expect("present");
                                return self.fail(c.job, e.to_string());
                            }
                        }
                    } else {
                        Stream::Plain(s)
                    });
                    // a tracker reached through a proxy sees the proxy's address, not ours:
                    // its `external ip` is no vote
                    c.ip = if proxy.is_some() { None } else { Some(addr.ip()) };
                    c.connected = false;
                    c.interest = WriteInterest::connecting();
                    c.written = 0;
                    c.buf.clear();
                    c.parser = http::ResponseParser::default();
                    return;
                }
            }
        }
        let c = self.http.remove(slot).expect("present");
        self.fail(c.job, "failed to connect to tracker");
    }

    pub fn on_http_event(&mut self, token: Token, resolver: &Resolver, registry: &Registry, now: Instant) {
        let slot = token.0 - HTTP_TOKEN_BASE;
        self.http_step(slot, resolver, registry, now);
        // the connection in the slot now, which may be a redirect's new one
        let Some(c) = self.http.get_mut(slot) else { return };
        let Some(s) = c.stream.as_mut() else { return };
        let want = !c.connected
            || c.tunnel.as_ref().is_some_and(Tunnel::wants_write)
            || s.wants_write(c.tunnel.is_none() && c.written < c.request.len());
        if let Err(e) = c.interest.set(registry, s.tcp(), token, want) {
            self.http_done(slot, Err(e.to_string()), resolver, registry, now);
        }
    }

    /// Connects, writes the request and reads the response as far as the socket allows.
    fn http_step(&mut self, slot: usize, resolver: &Resolver, registry: &Registry, now: Instant) {
        let Some(c) = self.http.get_mut(slot) else { return };
        let Some(s) = c.stream.as_mut() else { return };
        if !c.connected {
            let tcp = s.tcp();
            match (tcp.take_error(), tcp.peer_addr()) {
                (Ok(None), Ok(_)) => c.connected = true,
                (Ok(None), Err(e)) if e.kind() == io::ErrorKind::NotConnected => return,
                _ => return self.http_connect_next(slot, registry),
            }
        }
        // through a proxy: its handshake on the bare socket, before TLS or the request
        if let Some(t) = c.tunnel.as_mut() {
            match t.drive(s.tcp()) {
                Ok(None) => return,
                Ok(Some(_)) => c.tunnel = None,
                Err(e) => return self.http_done(slot, Err(e.to_string()), resolver, registry, now),
            }
        }
        while c.written < c.request.len() {
            match s.write(&c.request[c.written..]) {
                Ok(n) => {
                    c.written += n;
                    self.meter.tcp(true, n, false);
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => return,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return self.http_done(slot, Err(e.to_string()), resolver, registry, now),
            }
        }
        let mut eof = false;
        let mut chunk = [0u8; 16 * 1024];
        loop {
            match s.read(&mut chunk) {
                Ok(0) => {
                    eof = true;
                    break;
                }
                Ok(n) => {
                    self.meter.tcp(false, n, false);
                    c.buf.extend_from_slice(&chunk[..n]);
                    if c.buf.len() > http::MAX_RESPONSE {
                        return self.http_done(
                            slot,
                            Err("tracker response too large".into()),
                            resolver,
                            registry,
                            now,
                        );
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return self.http_done(slot, Err(e.to_string()), resolver, registry, now),
            }
        }
        match c.parser.parse(&c.buf, eof) {
            Ok(resp) => self.http_done(slot, Ok(resp), resolver, registry, now),
            Err(ParseError::Incomplete) => {}
            Err(ParseError::Invalid(m)) => self.http_done(slot, Err(m.into()), resolver, registry, now),
        }
    }

    fn http_done(
        &mut self,
        slot: usize,
        result: Result<http::Response, String>,
        resolver: &Resolver,
        registry: &Registry,
        now: Instant,
    ) {
        let Some(mut c) = self.http.remove(slot) else { return };
        if let Some(mut s) = c.stream.take() {
            let _ = registry.deregister(s.tcp());
        }
        let resp = match result {
            Ok(r) => r,
            Err(e) => return self.fail(c.job, e),
        };
        if resp.is_redirect() {
            if c.redirects >= http::MAX_REDIRECTS {
                return self.fail(c.job, "too many redirects");
            }
            let next = resp.header("location").and_then(|l| http::resolve_redirect(&c.url, l));
            // libtorrent 2.0.16 (668e2e04f): a redirect to a URL longer than this is refused
            if next.as_ref().is_some_and(|u| u.len() > MAX_REDIRECT_URL_SIZE) {
                return self.fail(c.job, "invalid redirection");
            }
            return match next.and_then(|u| Url::parse(&u)) {
                Some(u) => self.start_http(c.job, u, c.redirects + 1, resolver, registry, now),
                None => self.fail(c.job, "invalid redirect"),
            };
        }
        if resp.status != 200 {
            return self.fail(c.job, format!("{} {}", resp.status, resp.message));
        }
        let outcome = match &c.job.kind {
            JobKind::Announce(_) => {
                tracker::parse_announce_response(&resp.body).map(|r| TrackerOutcome::Announce(r, c.ip))
            }
            JobKind::Scrape(ih) => tracker::parse_scrape_response(&resp.body, ih).map(TrackerOutcome::Scrape),
        };
        self.results.push((c.job, outcome.unwrap_or_else(TrackerOutcome::Failed)));
    }

    // --- UDP --------------------------------------------------------------------------------

    fn new_txn_id(&self) -> u32 {
        loop {
            let id = crate::util::random::random_u64() as u32;
            if !self.txns.contains_key(&id) {
                return id;
            }
        }
    }

    /// Starts a UDP request: `job`, and for a scrape, `batch`: scrapes of other torrents from
    /// the same tracker.
    fn start_udp(&mut self, job: TrackerJob, batch: Vec<TrackerJob>, resolver: &Resolver, now: Instant) {
        let parts = crate::util::string::parse_url_components(&job.url);
        let (host, port) = match parts {
            Ok(p) if p.port.is_some_and(|p| p != 0) && !p.host.is_empty() => {
                (p.host, p.port.expect("checked"))
            }
            _ => {
                for job in batch {
                    self.start_udp(job, Vec::new(), resolver, now);
                }
                return self.fail(job, "invalid UDP tracker URL");
            }
        };
        let t = UdpTxn {
            job,
            batch,
            port,
            ep: None,
            target: None,
            stage: UdpStage::Resolving,
            attempts: 0,
            deadline: now + self.completion_timeout,
            connection_id: 0,
        };
        if self.udp_proxied && self.udp_refused {
            // libtorrent `udp_socket::send`: `permission_denied` without a SOCKS5 associate
            return self.fail_txn(t, "Permission denied (UDP trackers need a SOCKS5 proxy)");
        }
        // a SOCKS5 proxy with `proxy_hostnames` resolves the name (libtorrent
        // `udp_tracker_connection::start`)
        let by_proxy = self.udp_proxied
            && self.proxy.as_ref().is_some_and(|p| p.cfg.kind.is_socks5() && p.cfg.hostnames)
            && matches!(Target::new(&host, port), Target::Host(..));
        let id = self.new_txn_id();
        self.txns.insert(id, UdpTxn { target: by_proxy.then(|| Target::Host(host.clone(), port)), ..t });
        if by_proxy {
            return self.udp_send(id, now);
        }
        let cookie = self.cookie(Waiting::Udp(id));
        if let Some(ips) = resolver.resolve(&host, cookie) {
            self.waiting.remove(&cookie);
            self.udp_resolved(id, ips, now);
        }
    }

    fn udp_resolved(&mut self, id: u32, mut ips: Vec<IpAddr>, now: Instant) {
        let have6 = self.udp6.is_some();
        let Some(t) = self.txns.get_mut(&id) else { return };
        let any = !ips.is_empty();
        t.job.filter_ips(&mut ips);
        if any && ips.is_empty() {
            let t = self.txns.remove(&id).expect("present");
            return self.fail_txn(t, BANNED_BY_IP_FILTER);
        }
        let ip = ips.iter().find(|ip| ip.is_ipv4()).or_else(|| ips.iter().find(|_| have6)).copied();
        let ip = if self.udp_proxied { ips.first().copied() } else { ip };
        let Some(ip) = ip else {
            let t = self.txns.remove(&id).expect("present");
            return self.fail_txn(t, "no usable tracker address");
        };
        let ep = SocketAddr::new(ip, t.port);
        t.target = Some(Target::Addr(ep));
        // replies through the proxy are matched by transaction id and source address alone
        t.ep = (!self.udp_proxied).then_some(ep);
        self.udp_send(id, now);
    }

    /// Sends the next packet of transaction `id`: a connect, or the request if we hold a fresh
    /// connection id for the endpoint.
    fn udp_send(&mut self, id: u32, now: Instant) {
        let Some(mut t) = self.txns.remove(&id) else { return };
        let target = t.target.clone().expect("resolved");
        if t.attempts >= UDP_ATTEMPTS {
            return self.fail_txn(t, "timed out");
        }
        let new_id = self.new_txn_id();
        let cached = self
            .connection_ids
            .get(&target)
            .filter(|(_, at)| now.duration_since(*at) < UDP_CONNECTION_ID_LIFETIME);
        let packet = match cached {
            Some(&(cid, _)) => {
                t.stage = UdpStage::Requesting;
                t.connection_id = cid;
                match &t.job.kind {
                    JobKind::Announce(r) => tracker::udp_announce(cid, new_id, r),
                    JobKind::Scrape(_) => {
                        let hashes: Vec<Sha1Hash> = std::iter::once(&t.job)
                            .chain(&t.batch)
                            .filter_map(|j| match j.kind {
                                JobKind::Scrape(ih) => Some(ih),
                                JobKind::Announce(_) => None,
                            })
                            .collect();
                        tracker::udp_scrape(cid, new_id, &hashes)
                    }
                }
            }
            None => {
                t.stage = UdpStage::Connecting;
                tracker::udp_connect(new_id)
            }
        };
        if self.udp_proxied {
            // the engine sends it through the proxy; until the associate is up it is lost
            self.proxied_out.push((target, packet));
        } else {
            // a transaction started through a proxy that has been turned off since goes direct
            // if it knows the tracker's address
            let ep = match (t.ep, &target) {
                (Some(ep), _) => ep,
                (None, Target::Addr(a)) => *t.ep.insert(*a),
                (None, Target::Host(..)) => return self.fail_txn(t, "the proxy was turned off"),
            };
            let sock = if ep.is_ipv4() { self.udp4.as_ref() } else { self.udp6.as_ref() };
            let Some(sock) = sock else {
                return self.fail_txn(t, "no UDP socket for the tracker's address family");
            };
            // Send errors (unreachable networks) are treated like a lost packet.
            if let Ok(n) = sock.send_to(&packet, ep) {
                self.meter.datagram(true, n, ep.is_ipv6());
            }
        }
        t.deadline = now + UDP_FIRST_TIMEOUT * 2u32.pow(t.attempts);
        t.attempts += 1;
        self.txns.insert(new_id, t);
    }

    pub fn on_udp_readable(&mut self, v6: bool, now: Instant) {
        let mut buf = std::mem::take(&mut self.udp_buf);
        let mut errors = RecvErrors::new();
        loop {
            let sock = if v6 { self.udp6.as_ref() } else { self.udp4.as_ref() };
            let Some(sock) = sock else { break };
            let (n, from) = match sock.recv_from(&mut buf) {
                Ok(r) => r,
                // Windows reports ICMP errors as receive errors: read past them, but not
                // forever
                Err(e) => match errors.on_error(&e) {
                    RecvErr::Skip => continue,
                    RecvErr::Drained => break,
                    RecvErr::Retry => {
                        self.udp_retry[v6 as usize] = true;
                        break;
                    }
                },
            };
            self.meter.datagram(false, n, v6);
            if !self.udp_proxied {
                self.on_udp_packet(Some(from), &buf[..n], now);
            }
        }
        self.udp_buf = buf;
    }

    /// Reads the UDP sockets again whose last read stopped at the error cap.
    pub fn retry_reads(&mut self, now: Instant) {
        for v6 in [false, true] {
            if std::mem::take(&mut self.udp_retry[v6 as usize]) {
                self.on_udp_readable(v6, now);
            }
        }
    }

    /// A datagram the proxy relayed from `from` (`None`: from a host name). Whether it was a
    /// UDP tracker's reply.
    pub fn on_proxied_packet(&mut self, from: Option<SocketAddr>, data: &[u8], now: Instant) -> bool {
        self.udp_proxied && self.on_udp_packet(from, data, now)
    }

    fn on_udp_packet(&mut self, from: Option<SocketAddr>, data: &[u8], now: Instant) -> bool {
        {
            let v6 = from.is_some_and(|f| f.is_ipv6());
            let Some(resp) = tracker::udp_decode(data, v6) else { return false };
            let txn = match &resp {
                UdpResponse::Connect { txn, .. }
                | UdpResponse::Announce { txn, .. }
                | UdpResponse::Scrape { txn, .. }
                | UdpResponse::Error { txn, .. } => *txn,
            };
            let Some(t) = self.txns.get(&txn) else { return false };
            let Some(ep) = t.target.clone() else { return false };
            match (&ep, from) {
                (Target::Addr(a), Some(f)) if *a != f => return false,
                (Target::Addr(_), None) => return false,
                _ => {}
            }
            match resp {
                UdpResponse::Connect { connection_id, .. } if t.stage == UdpStage::Connecting => {
                    self.connection_ids.insert(ep, (connection_id, now));
                    let mut t = self.txns.remove(&txn).expect("present");
                    t.attempts = 0;
                    self.txns.insert(txn, t);
                    self.udp_send(txn, now);
                }
                UdpResponse::Announce { interval, leechers, seeders, peers, .. }
                    if t.stage == UdpStage::Requesting =>
                {
                    let t = self.txns.remove(&txn).expect("present");
                    let r = AnnounceResponse {
                        peers,
                        interval: if interval == 0 { tracker::DEFAULT_INTERVAL } else { interval },
                        complete: Some(seeders),
                        incomplete: Some(leechers),
                        ..Default::default()
                    };
                    let ip = t.ep.map(|e| e.ip());
                    self.results.push((t.job, TrackerOutcome::Announce(r, ip)));
                }
                UdpResponse::Scrape { entries, .. } if t.stage == UdpStage::Requesting => {
                    let t = self.txns.remove(&txn).expect("present");
                    // the counts come in the order the info-hashes were sent
                    let mut entries = entries.into_iter();
                    for job in std::iter::once(t.job).chain(t.batch) {
                        match entries.next() {
                            Some(e) => self.results.push((job, TrackerOutcome::Scrape(e))),
                            None => self.fail(job, "empty scrape response"),
                        }
                    }
                }
                UdpResponse::Error { message, .. } => {
                    let t = self.txns.remove(&txn).expect("present");
                    self.connection_ids.remove(&ep);
                    self.fail_txn(t, message);
                }
                _ => {}
            }
        }
        true
    }

    pub fn on_resolved(&mut self, r: Resolved, registry: &Registry, now: Instant) {
        let Some(w) = self.waiting.remove(&r.cookie) else { return };
        // the answer of a lookup whose connection is gone (it timed out) must not steer the
        // request that took its slab slot since
        if let Waiting::Http(slot) = w {
            match self.http.get_mut(slot) {
                Some(c) if c.lookup == Some(r.cookie) => c.lookup = None,
                _ => return,
            }
        }
        match (w, r.result) {
            (Waiting::Http(slot), Ok(ips)) => self.http_resolved(slot, ips, registry),
            (Waiting::Http(slot), Err(e)) => {
                if let Some(c) = self.http.remove(slot) {
                    self.fail(c.job, format!("{}: {e}", r.host));
                }
            }
            (Waiting::Udp(id), Ok(ips)) => self.udp_resolved(id, ips, now),
            (Waiting::Udp(id), Err(e)) => {
                if let Some(t) = self.txns.remove(&id) {
                    self.fail_txn(t, format!("{}: {e}", r.host));
                }
            }
        }
    }

    /// Timeouts and UDP retransmissions.
    pub fn tick(&mut self, registry: &Registry, now: Instant) {
        let expired: Vec<usize> =
            self.http.iter().filter(|(_, c)| c.deadline <= now).map(|(i, _)| i).collect();
        for slot in expired {
            if let Some(mut c) = self.http.remove(slot) {
                if let Some(mut s) = c.stream.take() {
                    let _ = registry.deregister(s.tcp());
                }
                if let Some(cookie) = c.lookup {
                    self.waiting.remove(&cookie);
                }
                self.fail(c.job, "timed out");
            }
        }
        let due: Vec<u32> = self.txns.iter().filter(|(_, t)| t.deadline <= now).map(|(&id, _)| id).collect();
        for id in due {
            if self.txns.get(&id).is_some_and(|t| t.stage == UdpStage::Resolving) {
                let t = self.txns.remove(&id).expect("present");
                self.waiting.retain(|_, w| !matches!(w, Waiting::Udp(i) if *i == id));
                self.fail_txn(t, "timed out resolving the tracker");
            } else {
                self.udp_send(id, now);
            }
        }
        self.connection_ids.retain(|_, (_, at)| now.duration_since(*at) < UDP_CONNECTION_ID_LIFETIME);
    }
}

/// Builds the announce request for a torrent.
#[allow(clippy::too_many_arguments)]
pub(crate) fn make_announce(
    info_hash: Sha1Hash,
    peer_id: [u8; 20],
    port: u16,
    uploaded: u64,
    downloaded: u64,
    left: u64,
    corrupt: u64,
    event: Event,
    key: u32,
    num_want: u32,
    tracker_id: String,
) -> AnnounceRequest {
    AnnounceRequest {
        info_hash,
        peer_id,
        port,
        uploaded,
        downloaded,
        left,
        corrupt,
        event,
        key,
        num_want,
        tracker_id,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries(tiers: &[u32]) -> Vec<TrackerEntry> {
        tiers.iter().enumerate().map(|(i, &t)| TrackerEntry::new(format!("udp://t{i}:1").into(), t)).collect()
    }

    #[test]
    fn announce_policy() {
        let now = Instant::now();
        let mut t = entries(&[0, 0, 1, 2]);
        assert_eq!(trackers_to_announce(&t, now, false, false), [0]);
        assert_eq!(trackers_to_announce(&t, now, true, false), [0, 2, 3]);
        assert_eq!(trackers_to_announce(&t, now, true, true), [0, 1, 2, 3]);

        // Tracker 0 fails: the next one in its tier takes over.
        t[0].failed("down".into(), now);
        assert_eq!(trackers_to_announce(&t, now, false, false), [1]);
        // Every tracker of tier 0 fails: fall through to tier 1, and retry tier 0 when due.
        t[1].failed("down".into(), now);
        assert_eq!(trackers_to_announce(&t, now, false, false), [2]);
        let later = now + Duration::from_secs(60);
        assert_eq!(trackers_to_announce(&t, later, false, false), [0, 2]);

        t[2].run_mut().updating = true;
        assert!(!trackers_to_announce(&t, now, true, false).contains(&2));
        t[3].run_mut().next_announce = Some(now + Duration::from_secs(1));
        assert!(!trackers_to_announce(&t, now, true, false).contains(&3));
    }

    /// A BEP 15 tracker on loopback that answers connects, and scrapes with counts made from
    /// each info-hash (complete: its first byte, incomplete: one more), or with an error. Returns
    /// how many info-hashes each of the `scrapes` scrape requests it waits for carried.
    fn fake_udp_tracker(scrapes: usize, error: bool) -> (u16, std::thread::JoinHandle<Vec<usize>>) {
        let s = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        let port = s.local_addr().unwrap().port();
        let h = std::thread::spawn(move || {
            let mut sizes = Vec::new();
            let mut buf = [0u8; 2048];
            while sizes.len() < scrapes {
                let Ok((n, from)) = s.recv_from(&mut buf) else { break };
                if n < 16 {
                    continue;
                }
                let action = u32::from_be_bytes(buf[8..12].try_into().unwrap());
                let txn = &buf[12..16];
                let mut out = Vec::new();
                if action == tracker::ACTION_CONNECT {
                    out.extend_from_slice(&tracker::ACTION_CONNECT.to_be_bytes());
                    out.extend_from_slice(txn);
                    out.extend_from_slice(&7u64.to_be_bytes());
                } else if action == tracker::ACTION_SCRAPE {
                    assert_eq!(&buf[..8], &7u64.to_be_bytes(), "uses the connection id");
                    let hashes = &buf[16..n];
                    assert_eq!(hashes.len() % 20, 0);
                    sizes.push(hashes.len() / 20);
                    if error {
                        out.extend_from_slice(&tracker::ACTION_ERROR.to_be_bytes());
                        out.extend_from_slice(txn);
                        out.extend_from_slice(b"go away");
                    } else {
                        out.extend_from_slice(&tracker::ACTION_SCRAPE.to_be_bytes());
                        out.extend_from_slice(txn);
                        for h in hashes.chunks(20) {
                            out.extend_from_slice(&(h[0] as u32).to_be_bytes());
                            out.extend_from_slice(&0u32.to_be_bytes());
                            out.extend_from_slice(&(h[0] as u32 + 1).to_be_bytes());
                        }
                    }
                } else {
                    continue;
                }
                s.send_to(&out, from).unwrap();
            }
            sizes
        });
        (port, h)
    }

    #[test]
    fn udp_scrapes_to_one_tracker_share_requests_of_up_to_74() {
        let poll = mio::Poll::new().unwrap();
        let (tx, _rx) = std::sync::mpsc::channel();
        let resolver = Resolver::new(tx, Arc::new(|| {}));
        let mut m = TrackerManager::new(poll.registry(), "test".into());
        let (a, tracker_a) = fake_udp_tracker(2, false);
        let (b, tracker_b) = fake_udp_tracker(1, true);
        let now = Instant::now();
        // 80 torrents scrape tracker A (its host spelled two ways), two of them tracker B
        let mut on_b = Vec::new();
        for i in 0..82u32 {
            let url = if i == 3 || i == 50 {
                on_b.push(i);
                format!("udp://127.0.0.1:{b}/announce")
            } else if i % 2 == 0 {
                format!("udp://127.0.0.1:{a}/announce")
            } else {
                format!("UDP://127.0.0.1:{a}/x/announce")
            };
            let job = TrackerJob {
                torrent: TorrentId::new(i, 0),
                tracker: Some(0),
                url,
                kind: JobKind::Scrape(Sha1Hash([i as u8; 20])),
                filter: None,
                stale: false,
            };
            m.start(job, &resolver, poll.registry(), now);
        }
        assert_eq!(m.pending(), 82);
        m.start_scrapes(&resolver, now);
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut results = Vec::new();
        while results.len() < 82 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
            m.on_udp_readable(false, Instant::now());
            m.tick(poll.registry(), Instant::now());
            results.extend(m.take_results());
        }
        assert_eq!(tracker_a.join().unwrap(), [74, 6], "tracker A: two requests");
        assert_eq!(tracker_b.join().unwrap(), [2], "tracker B: one request");
        assert_eq!(results.len(), 82);
        for (job, outcome) in results {
            let i = job.torrent.index();
            match outcome {
                // each torrent gets the counts for its own info-hash
                TrackerOutcome::Scrape(e) if !on_b.contains(&i) => {
                    assert_eq!((e.complete, e.incomplete), (i, i + 1), "torrent {i}");
                }
                // the error answers every scrape of the request
                TrackerOutcome::Failed(m) if on_b.contains(&i) => assert_eq!(m, "go away"),
                o => panic!("torrent {i}: {o:?}"),
            }
        }
        assert_eq!(m.pending(), 0);
    }

    /// Security review 2026-10-22: libtorrent's `ssrf_mitigation` for HTTP trackers. A tracker
    /// on loopback is contacted only for a path starting with `/announce`; any other path (a
    /// torrent pointing its tracker at a local web service) fails without a connection.
    #[test]
    fn ssrf_mitigation_keeps_http_trackers_off_other_loopback_paths() {
        let poll = mio::Poll::new().unwrap();
        let (tx, _rx) = std::sync::mpsc::channel();
        let resolver = Resolver::new(tx, Arc::new(|| {}));
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let job = |path: &str| TrackerJob {
            torrent: TorrentId::new(0, 0),
            tracker: Some(0),
            url: format!("http://127.0.0.1:{port}{path}"),
            kind: JobKind::Announce(AnnounceRequest {
                info_hash: Sha1Hash([1; 20]),
                peer_id: [b'x'; 20],
                port: 6881,
                uploaded: 0,
                downloaded: 0,
                left: 0,
                corrupt: 0,
                event: Event::Started,
                key: 0,
                num_want: 50,
                tracker_id: String::new(),
            }),
            filter: None,
            stale: false,
        };
        let now = Instant::now();
        for (path, ssrf, allowed) in [
            ("/admin/delete?all=1", true, false),
            ("/", true, false),
            ("/x/announce", true, false),
            ("/announce", true, true),
            ("/ANNOUNCE.php?passkey=1", true, true),
            ("/admin/delete?all=1", false, true),
            // libtorrent 2.1.3 test_tracker.cpp ssrf_dot_segments (6b5dca687)
            ("/announce/../api/x", true, false),
            ("/announce/./../api/x", true, false),
            ("/announce/.", true, false),
            ("/announce%2f..%2fapi", true, false),
            ("/announce/../api/x", false, true),
            ("/announce?path=a/b/c", true, true),
        ] {
            let mut m = TrackerManager::new(poll.registry(), "test".into());
            m.set_options("test", 30, ssrf);
            m.start(job(path), &resolver, poll.registry(), now);
            let results = m.take_results();
            if allowed {
                assert!(results.is_empty(), "{path}: {results:?}");
                assert_eq!(m.pending(), 1, "{path}: connecting");
            } else {
                assert_eq!(results.len(), 1, "{path}");
                assert!(
                    matches!(&results[0].1, TrackerOutcome::Failed(e) if e == BANNED_BY_IP_FILTER),
                    "{path}"
                );
                assert_eq!(m.pending(), 0, "{path}");
            }
        }
    }

    fn announce_job(url: &str) -> TrackerJob {
        TrackerJob {
            torrent: TorrentId::new(0, 0),
            tracker: Some(0),
            url: url.to_owned(),
            kind: JobKind::Announce(AnnounceRequest {
                info_hash: Sha1Hash([1; 20]),
                peer_id: [b'x'; 20],
                port: 6881,
                uploaded: 0,
                downloaded: 0,
                left: 0,
                corrupt: 0,
                event: Event::Started,
                key: 0,
                num_want: 50,
                tracker_id: String::new(),
            }),
            filter: None,
            stale: false,
        }
    }

    /// SEC-12: the loopback rule also covers `0.0.0.0`, `::` and IPv4-mapped loopback, and
    /// targets a proxy is asked for (an address or `localhost`), which never pass through local
    /// resolution.
    #[test]
    fn ssrf_mitigation_covers_mapped_unspecified_and_proxied_targets() {
        let poll = mio::Poll::new().unwrap();
        let (tx, _rx) = std::sync::mpsc::channel();
        let resolver = Resolver::new(tx, Arc::new(|| {}));
        let now = Instant::now();
        let refused = |m: &mut TrackerManager, url: &str| {
            let results = m.take_results();
            assert_eq!(results.len(), 1, "{url}: {results:?}");
            assert!(matches!(&results[0].1, TrackerOutcome::Failed(e) if e == BANNED_BY_IP_FILTER), "{url}");
            assert_eq!(m.pending(), 0, "{url}");
        };

        for url in ["http://[::ffff:127.0.0.1]:6379/admin", "http://0.0.0.0:6379/admin", "http://[::]:6379/x"]
        {
            let mut m = TrackerManager::new(poll.registry(), "test".into());
            m.start(announce_job(url), &resolver, poll.registry(), now);
            refused(&mut m, url);
        }

        let proxy = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let settings = crate::settings::Settings {
            proxy_type: crate::settings::ProxyType::Socks5,
            proxy_hostname: "127.0.0.1".into(),
            proxy_port: proxy.local_addr().unwrap().port(),
            proxy_hostnames: true,
            proxy_tracker_connections: true,
            ..Default::default()
        };
        let cfg = ProxyConfig::from_settings(&settings);
        for (url, allowed) in [
            ("http://127.0.0.1:6379/admin", false),
            ("http://[::ffff:127.0.0.1]:6379/admin", false),
            ("http://localhost:6379/admin", false),
            ("http://LOCALHOST.:6379/admin", false),
            ("http://redis.localhost:6379/admin", false),
            ("http://localhost:6379/announce", true),
            ("http://localhost:6379/announce/../admin", false),
            ("http://127.0.0.1:6379/announce%2F..%2Fadmin", false),
            ("http://tracker.example:6969/admin", true),
        ] {
            let mut m = TrackerManager::new(poll.registry(), "test".into());
            m.set_proxy(
                cfg.clone(),
                Some(proxy.local_addr().unwrap()),
                None,
                &resolver,
                poll.registry(),
                now,
            );
            m.start(announce_job(url), &resolver, poll.registry(), now);
            if allowed {
                assert!(m.take_results().is_empty(), "{url}");
                assert_eq!(m.pending(), 1, "{url}: connecting to the proxy");
            } else {
                refused(&mut m, url);
            }
        }
    }

    /// Bug hunt 2026-11-21 #9: an HTTP request that timed out while its tracker's name was
    /// being looked up leaves its slab slot to the next request; the late answer must not
    /// connect that request (another tracker, perhaps with a passkey) to the old host's
    /// addresses.
    #[test]
    fn a_late_lookup_of_a_timed_out_request_does_not_steer_the_next() {
        let poll = mio::Poll::new().unwrap();
        let (tx, _rx) = std::sync::mpsc::channel();
        let resolver = Resolver::new(tx, Arc::new(|| {}));
        let b = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        b.set_nonblocking(true).unwrap();
        let port = b.local_addr().unwrap().port();
        let mut m = TrackerManager::new(poll.registry(), "test".into());
        let now = Instant::now();
        // names that never resolve: both lookups stay with the resolver
        m.start(announce_job("http://a.invalid:1/announce"), &resolver, poll.registry(), now);
        assert_eq!((m.pending(), m.waiting.len()), (1, 1));
        let first = *m.waiting.keys().next().unwrap();
        let later = now + Duration::from_secs(31);
        m.tick(poll.registry(), later);
        let results = m.take_results();
        assert!(matches!(&results[..], [(_, TrackerOutcome::Failed(e))] if e == "timed out"), "{results:?}");
        assert!(m.waiting.is_empty(), "the timed-out lookup is forgotten");
        let url = format!("http://b.invalid:{port}/announce");
        m.start(announce_job(&url), &resolver, poll.registry(), later);
        let second = *m.waiting.keys().next().unwrap();
        assert_ne!(first, second);
        let slots: Vec<usize> = m.http.iter().map(|(i, _)| i).collect();
        assert_eq!(slots.len(), 1);
        // the first lookup answers late, with an address that would reach `b`'s port
        let loopback = vec![IpAddr::from(Ipv4Addr::LOCALHOST)];
        let answer =
            |cookie, host: &str| Resolved { cookie, host: host.into(), result: Ok(loopback.clone()) };
        m.on_resolved(answer(first, "a.invalid"), poll.registry(), later);
        let c = m.http.get(slots[0]).unwrap();
        assert!(c.stream.is_none() && c.ip.is_none(), "the second request still waits for its own lookup");
        std::thread::sleep(Duration::from_millis(200));
        assert!(b.accept().is_err(), "connected on the first lookup's answer");
        // a failed late lookup does not fail it either
        m.on_resolved(
            Resolved { cookie: first, host: "a.invalid".into(), result: Err("host not found".into()) },
            poll.registry(),
            later,
        );
        assert!(m.take_results().is_empty());
        assert_eq!(m.pending(), 1);
        // its own answer connects it
        m.on_resolved(answer(second, "b.invalid"), poll.registry(), later);
        assert!(m.http.get(slots[0]).unwrap().stream.is_some());
        let deadline = Instant::now() + Duration::from_secs(5);
        while b.accept().is_err() {
            assert!(Instant::now() < deadline, "no connection on its own lookup's answer");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn backoff_grows_and_caps() {
        let now = Instant::now();
        let mut e = TrackerEntry::new("x".into(), 0);
        assert_eq!(e.to_status(now).status, TrackerStatus::NotContacted);
        let mut prev = Duration::ZERO;
        for _ in 0..30 {
            e.failed("x".into(), now);
            let d = e.next_announce().unwrap() - now;
            assert!(d >= prev && d <= Duration::from_secs(3600));
            prev = d;
        }
        assert_eq!(prev, Duration::from_secs(3600));
        assert_eq!(e.to_status(now).status, TrackerStatus::Error);
        // stopping keeps the message to show, and frees the state once nothing is left
        e.reset();
        assert_eq!((e.fails(), e.message()), (0, "x"));
        assert!(e.run.is_some());
        let mut e = TrackerEntry::new("y".into(), 0);
        e.announced(Some(Event::Started), Some("id"), 1800, None, 0, now);
        assert!(e.start_sent() && e.working() && e.tracker_id() == "id" && e.interval() == Some(1800));
        e.reset();
        assert!(!e.start_sent() && e.working() && e.tracker_id() == "id");
        let mut e = TrackerEntry::new("z".into(), 0);
        e.run_mut().updating = true;
        e.reset();
        assert!(e.run.is_none(), "an announce that never came back leaves nothing");
    }

    #[test]
    fn announce_soon_keeps_the_min_interval_and_the_backoff() {
        let now = Instant::now();
        let mut e = TrackerEntry::new("x".into(), 0);
        e.announce_soon(now);
        assert!(e.run.is_none(), "not announced to yet: the `started` announce is due anyway");
        e.announced(Some(Event::Started), None, 1800, Some(0), 0, now);
        e.announce_soon(now);
        assert_eq!(e.next_announce(), None, "due at the next tick");
        e.announced(None, None, 1800, None, 0, now);
        e.announce_soon(now);
        assert_eq!(
            e.next_announce(),
            Some(now + Duration::from_secs(30)),
            "an HTTP tracker's default min interval"
        );
        let mut u = TrackerEntry::new("udp://t:1/announce".into(), 0);
        u.announced(Some(Event::Started), None, 1800, None, 0, now);
        u.announce_soon(now);
        assert_eq!(u.next_announce(), Some(now + Duration::from_secs(60)), "a UDP tracker's");
        u.announce_soon(now + Duration::from_secs(61));
        assert_eq!(u.next_announce(), None);
        e.announced(None, None, 1800, Some(300), 0, now);
        e.announce_soon(now);
        assert_eq!(e.next_announce(), Some(now + Duration::from_secs(300)), "once the min interval is over");
        e.announce_soon(now + Duration::from_secs(100));
        assert_eq!(e.next_announce(), Some(now + Duration::from_secs(300)), "not put off again");
        e.announce_soon(now + Duration::from_secs(301));
        assert_eq!(e.next_announce(), None);
        e.failed("x".into(), now);
        let retry = e.next_announce();
        e.announce_soon(now);
        assert_eq!(e.next_announce(), retry, "a failing tracker keeps its backoff");
        e.run_mut().fails = 0;
        e.run_mut().updating = true;
        e.run_mut().next_announce = Some(now + Duration::from_secs(60));
        e.announce_soon(now);
        assert_eq!(e.next_announce(), Some(now + Duration::from_secs(60)), "nor while one is in flight");
    }

    /// libtorrent 2.1.3 (6b5dca687): after `/announce`, nothing that a server could resolve to
    /// another path, up to the query string or the fragment.
    #[test]
    fn announce_paths_without_dot_segments() {
        for (path, ok) in [
            ("/announce", true),
            ("/announce.php", true),
            ("/ANNOUNCE.php?passkey=1", true),
            ("/announce?path=a/b/c", true),
            ("/announce?x=/..%2f\\", true),
            ("/announce#a/b/c", true),
            ("/announce.php?info_hash=%12%34", true),
            ("/announc", false),
            ("/x/announce", false),
            ("/announce/../api/x", false),
            ("/announce/./../api/x", false),
            ("/announce/.", false),
            ("/announce/", false),
            ("/announce%2e%2e", false),
            ("/announce%2f..%2fapi", false),
            ("/announce\\..\\api", false),
            ("/announce.php/..?x", false),
            ("/announce;/../x#y", false),
        ] {
            assert_eq!(is_announce_path(path), ok, "{path}");
        }
    }

    /// libtorrent 2.1.3 (519f9999d): a tracker's intervals are limited to a week.
    #[test]
    fn intervals_are_limited_to_a_week() {
        let now = Instant::now();
        let week = Duration::from_secs(7 * 24 * 60 * 60);
        let mut e = TrackerEntry::new("http://t/announce".into(), 0);
        e.announced(None, None, u32::MAX, Some(u32::MAX), 0, now);
        assert_eq!(e.interval(), Some(MAX_INTERVAL));
        assert_eq!(e.next_announce(), Some(now + week));
        assert_eq!(e.run().and_then(|r| r.min_announce), Some(now + week));
        let mut u = TrackerEntry::new("udp://t:1/announce".into(), 0);
        u.announced(None, None, u32::MAX, None, 1800, now);
        assert_eq!(u.next_announce(), Some(now + week));
        assert_eq!(u.run().and_then(|r| r.min_announce), Some(now + Duration::from_secs(60)));
    }

    /// An HTTP tracker on loopback that answers its first request with a redirect to
    /// `location` and any later one with a 404. Returns the outcome of an announce to it.
    fn redirected_announce(location: impl Fn(u16) -> String) -> TrackerOutcome {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let location = location(port);
        listener.set_nonblocking(true).unwrap();
        let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let server = {
            let done = done.clone();
            std::thread::spawn(move || {
                let mut served = 0;
                while !done.load(std::sync::atomic::Ordering::Relaxed) {
                    let Ok((mut s, _)) = listener.accept() else {
                        std::thread::sleep(Duration::from_millis(5));
                        continue;
                    };
                    s.set_nonblocking(false).unwrap();
                    s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
                    let mut req = Vec::new();
                    let mut buf = [0u8; 4096];
                    while !req.windows(4).any(|w| w == b"\r\n\r\n") {
                        match s.read(&mut buf) {
                            Ok(0) | Err(_) => break,
                            Ok(n) => req.extend_from_slice(&buf[..n]),
                        }
                    }
                    let reply = if served == 0 {
                        format!("HTTP/1.1 301 Moved\r\nLocation: {location}\r\nContent-Length: 0\r\n\r\n")
                    } else {
                        "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n".to_owned()
                    };
                    served += 1;
                    let _ = s.write_all(reply.as_bytes());
                }
            })
        };
        let mut poll = mio::Poll::new().unwrap();
        let (tx, _rx) = std::sync::mpsc::channel();
        let resolver = Resolver::new(tx, Arc::new(|| {}));
        let mut m = TrackerManager::new(poll.registry(), "test".into());
        let url = format!("http://127.0.0.1:{port}/announce");
        m.start(announce_job(&url), &resolver, poll.registry(), Instant::now());
        let mut events = mio::Events::with_capacity(16);
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut results = Vec::new();
        while results.is_empty() && Instant::now() < deadline {
            poll.poll(&mut events, Some(Duration::from_millis(50))).unwrap();
            for ev in events.iter() {
                m.on_http_event(ev.token(), &resolver, poll.registry(), Instant::now());
            }
            results.extend(m.take_results());
        }
        done.store(true, std::sync::atomic::Ordering::Relaxed);
        server.join().unwrap();
        assert_eq!(results.len(), 1, "{results:?}");
        results.pop().unwrap().1
    }

    /// libtorrent 2.0.16 (668e2e04f) test_http_connection.cpp's long redirect: a redirect to a
    /// URL of up to 4096 bytes is followed, a longer one refused.
    #[test]
    fn redirects_to_long_urls_are_refused() {
        let url = |len: usize| {
            move |port: u16| {
                let base = format!("http://127.0.0.1:{port}/announce?x=");
                format!("{base}{}", "a".repeat(len - base.len()))
            }
        };
        let followed = redirected_announce(url(MAX_REDIRECT_URL_SIZE));
        assert!(matches!(&followed, TrackerOutcome::Failed(e) if e == "404 Not Found"), "{followed:?}");
        let refused = redirected_announce(url(MAX_REDIRECT_URL_SIZE + 1));
        assert!(matches!(&refused, TrackerOutcome::Failed(e) if e == "invalid redirection"), "{refused:?}");
    }

    #[test]
    fn entry_is_compact() {
        assert_eq!(std::mem::size_of::<TrackerEntry>(), 48);
    }

    /// SEC-12: a tracker elsewhere cannot point our connections at this machine's services.
    #[test]
    fn trackers_elsewhere_cannot_list_peers_on_this_machine() {
        let poll = mio::Poll::new().unwrap();
        let mut m = TrackerManager::new(poll.registry(), "test".into());
        let ep = |s: &str| s.parse::<SocketAddr>().unwrap();
        let local =
            ["127.0.0.1:6379", "[::ffff:127.0.0.1]:6379", "0.0.0.0:22", "[::1]:80", "[::]:445"].map(ep);
        let others = ["192.168.1.5:6881", "1.2.3.4:6881", "[2001:db8::1]:6881"].map(ep);
        let all = local.len() + others.len();
        let peers = |m: &mut TrackerManager, url: &str, ip: Option<&str>| {
            let r = AnnounceResponse {
                peers: local.iter().chain(&others).copied().collect(),
                ..Default::default()
            };
            let ip = ip.map(|t| t.parse().unwrap());
            m.results.push((announce_job(url), TrackerOutcome::Announce(r, ip)));
            match m.take_results().pop() {
                Some((_, TrackerOutcome::Announce(r, _))) => r.peers,
                o => panic!("{o:?}"),
            }
        };
        let elsewhere = "http://t.example/announce";
        assert_eq!(peers(&mut m, elsewhere, Some("1.2.3.4")), others);
        assert_eq!(peers(&mut m, elsewhere, Some("192.168.1.1")), others, "the LAN is not this machine");
        assert_eq!(peers(&mut m, elsewhere, None), others, "through a proxy the URL decides");
        // the address it was reached at counts, not the name
        assert_eq!(peers(&mut m, "http://localhost/announce", Some("1.2.3.4")), others);
        // a tracker on this machine may list peers on it, as may any with ssrf_mitigation off
        assert_eq!(peers(&mut m, elsewhere, Some("127.0.0.1")).len(), all);
        assert_eq!(peers(&mut m, elsewhere, Some("::ffff:127.0.0.1")).len(), all);
        assert_eq!(peers(&mut m, "http://localhost:8080/announce", None).len(), all);
        assert_eq!(peers(&mut m, "udp://127.0.0.1:6969/announce", None).len(), all);
        assert_eq!(peers(&mut m, "udp://[::1]:6969", None).len(), all);
        m.set_options("test", 30, false);
        assert_eq!(peers(&mut m, elsewhere, Some("1.2.3.4")).len(), all);
    }
}
