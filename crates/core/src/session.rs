//! Session and handles (libtorrent `session`, `session_handle`, `torrent_handle`).
//!
//! Handles never touch engine state. They send [`Command`]s over a channel and wake the engine
//! thread; results come back as alerts. This is libtorrent's model (`async_call` + alerts) and is
//! what lets the engine own all torrent state on one thread without locks.

use std::sync::{Arc, mpsc};
use std::thread::JoinHandle;

use crate::alert::{Alert, AlertQueue};
use crate::engine::peer_class::{PeerClassId, PeerClassInfo, PeerClassTypeFilter};
use crate::exit::{Exit, ExitState};
use crate::net::ip_filter::{IpFilter, IpFilterCounts, PortFilter};
use crate::params::{AddTorrentParams, DownloadPriority, MoveFlags, QueueMove, RemoveFlags, TorrentFlags};
use crate::settings::Settings;
use crate::types::TorrentId;

/// Requests from handles to the engine thread.
#[derive(Debug)]
pub(crate) enum Command {
    AddTorrent(Box<AddTorrentParams>),
    RemoveTorrent(TorrentId, RemoveFlags),
    Pause(TorrentId),
    Resume(TorrentId),
    /// libtorrent `set_flags(flags, mask)`: bits in `mask` are set to their value in `flags`.
    SetFlags {
        id: TorrentId,
        flags: TorrentFlags,
        mask: TorrentFlags,
    },
    Queue(TorrentId, QueueMove),
    ForceRecheck(TorrentId),
    ForceReannounce(TorrentId),
    ScrapeTracker(TorrentId, Option<usize>),
    ScrapeTrackers(Vec<TorrentId>),
    SetFilePriority {
        id: TorrentId,
        file: u32,
        priority: DownloadPriority,
    },
    PrioritizeFiles(TorrentId, Vec<DownloadPriority>),
    SetDownloadLimit(TorrentId, u32),
    SetUploadLimit(TorrentId, u32),
    /// 0 = no limit (libtorrent `set_max_connections` / `set_max_uploads` with -1).
    SetMaxConnections(TorrentId, u32),
    SetMaxUploads(TorrentId, u32),
    ReplaceTrackers(TorrentId, Vec<crate::status::AnnounceEntry>),
    AddTracker(TorrentId, crate::status::AnnounceEntry),
    MoveStorage(TorrentId, String, MoveFlags),
    RenameFile(TorrentId, u32, String),
    ConnectPeer(TorrentId, std::net::SocketAddr),
    AddWebSeed(TorrentId, String, crate::metainfo::WebSeedKind),
    RemoveWebSeed(TorrentId, String, crate::metainfo::WebSeedKind),
    PostWebSeeds(TorrentId),
    PostTorrentUpdates,
    PostSessionStats,
    PostNetworkAdapters,
    SaveResumeData,
    PostPeerInfo(TorrentId),
    PostFileList(TorrentId),
    PostFileProgress(TorrentId),
    PostTrackers(TorrentId),
    PostPieceInfo(TorrentId),
    PostPieceHave(TorrentId),
    PostTorrentFile(TorrentId),
    /// [`TorrentHandle::metadata`]: answered on the channel (not over a remote session).
    GetMetadata(TorrentId, mpsc::Sender<Option<crate::status::TorrentMetadata>>),
    ApplySettings(Box<Settings>),
    SetIpFilter(Arc<IpFilter>),
    SetPortFilter(PortFilter),
    /// [`SessionHandle::set_extra_trackers`]: stays with the process that owns the engine.
    SetExtraTrackers(Vec<Vec<String>>),
    PeerClass(PeerClassCommand),
    PauseSession,
    ResumeSession,
    /// libtorrent `reopen_network_sockets`.
    ReopenNetworkSockets,
    /// [`SessionHandle::hold_transfers`] (D70).
    HoldTransfers(bool),
    /// [`SessionHandle::whats_new_seen`] (D105): a remote session's server keeps it; a local
    /// engine has nothing to do with it.
    WhatsNewSeen(String),
    /// [`SessionHandle::set_metered`] (D108): stays with the process that owns the engine,
    /// whose host's connection it describes.
    SetMetered(Option<bool>),
    /// [`SessionHandle::ignore_transfer_cap`] (D108).
    IgnoreTransferCap,
    /// [`SessionHandle::reset_usage`] (D108).
    ResetUsage,
    /// [`SessionHandle::post_usage_history`] (D108).
    PostUsageHistory,
    /// Tests: the engine sees these interfaces and routes instead of the OS's (`None`: the
    /// OS's again) and reacts as to a network change.
    #[cfg(test)]
    SetFakeNetwork(Option<(Vec<crate::net::enum_net::IpInterface>, Vec<crate::net::enum_net::IpRoute>)>),
    Shutdown,
}

/// The peer class calls (libtorrent `session_handle`'s peer class functions). The getters and
/// `create_peer_class` carry a channel for the engine's answer.
#[derive(Debug)]
pub(crate) enum PeerClassCommand {
    Create(String, mpsc::Sender<PeerClassId>),
    Delete(PeerClassId),
    Get(PeerClassId, mpsc::Sender<Option<PeerClassInfo>>),
    Set(PeerClassId, PeerClassInfo),
    SetFilter(IpFilter),
    GetFilter(mpsc::Sender<IpFilter>),
    SetTypeFilter(PeerClassTypeFilter),
    GetTypeFilter(mpsc::Sender<PeerClassTypeFilter>),
}

/// State shared between handles and the engine thread.
pub(crate) struct Shared {
    tx: mpsc::Sender<Command>,
    /// Wakes the engine thread after a command is queued (a `mio::Waker` for the real engine).
    pub(crate) wake: Box<dyn Fn() + Send + Sync>,
    pub(crate) alerts: AlertQueue,
    /// What the engine does while it shuts down ([`Session::begin_shutdown`]).
    pub(crate) exit: ExitState,
}

/// How to start a [`Session`] (libtorrent `session_params`).
#[derive(Clone, Debug, Default)]
pub struct SessionParams {
    pub settings: Settings,
    /// Directory for `resume.db` and `metadata.pack`; `None` keeps nothing between runs.
    pub state_dir: Option<std::path::PathBuf>,
    /// This session's name in other programs' lists: the UPnP port mappings' description on
    /// the router (`Rookparcel (work)` for a profile, D42). `None`: `settings.user_agent`, as
    /// libtorrent does.
    pub label: Option<String>,
    /// The portable folder this session runs in (D42): `resume.db` keeps the save paths inside
    /// it relative to it, so the folder can move (`util::portable`).
    pub portable_root: Option<std::path::PathBuf>,
    /// Start with the transfers held ([`SessionHandle::hold_transfers`], D70): set before any
    /// torrent is restored or a socket opens.
    pub hold_transfers: bool,
}

/// Owns the engine thread. Dropping it shuts the engine down and waits for it, like
/// libtorrent's `session` destructor.
pub struct Session {
    pub(crate) handle: SessionHandle,
    thread: Option<JoinHandle<()>>,
}

impl Session {
    /// Starts the BitTorrent engine on its own network thread. With `state_dir`, torrents and
    /// their progress are saved there and restored on the next start.
    pub fn start(params: SessionParams) -> Result<Session, crate::Error> {
        let poll = mio::Poll::new()?;
        let waker = Arc::new(mio::Waker::new(poll.registry(), crate::engine::WAKER_TOKEN)?);
        let wake = waker.clone();
        let start = crate::engine::Start {
            state_dir: params.state_dir,
            label: params.label,
            portable_root: params.portable_root,
            hold_transfers: params.hold_transfers,
        };
        Ok(Session::spawn(
            params.settings,
            Box::new(move || {
                let _ = wake.wake();
            }),
            move |rx, shared, settings| crate::engine::run(poll, waker, rx, shared, settings, start),
        ))
    }

    /// Starts a simulated engine behind the real API (see [`crate::MockConfig`]).
    #[cfg(feature = "mock")]
    pub fn start_mock(settings: Settings, config: crate::MockConfig) -> Session {
        Session::spawn(settings, Box::new(|| {}), move |rx, shared, settings| {
            crate::mock::run(rx, shared, settings, config)
        })
    }

    pub(crate) fn spawn(
        settings: Settings,
        wake: Box<dyn Fn() + Send + Sync>,
        engine: impl FnOnce(mpsc::Receiver<Command>, Arc<Shared>, Settings) + Send + 'static,
    ) -> Session {
        let (tx, rx) = mpsc::channel();
        let shared = Arc::new(Shared {
            tx,
            wake,
            alerts: AlertQueue::new(settings.alert_queue_size),
            exit: ExitState::default(),
        });
        let engine_shared = shared.clone();
        let thread = std::thread::Builder::new()
            .name("lt-network".into())
            .spawn(move || engine(rx, engine_shared, settings))
            .expect("failed to spawn the network thread");
        Session { handle: SessionHandle { shared, batch: None }, thread: Some(thread) }
    }

    pub fn handle(&self) -> SessionHandle {
        self.handle.clone()
    }

    /// Stops the engine and waits for it to finish (also done on drop).
    pub fn shutdown(self) {
        self.begin_shutdown().wait();
    }

    /// Stops the engine and returns at once; the [`Exit`] shows what it is waiting for and can
    /// cut the waits short (D47).
    pub fn begin_shutdown(mut self) -> Exit {
        let thread = self.thread.take();
        if thread.is_some() {
            self.handle.send(Command::Shutdown);
        }
        Exit { shared: self.handle.shared.clone(), thread }
    }

    fn stop(&mut self) {
        if let Some(thread) = self.thread.take() {
            self.handle.send(Command::Shutdown);
            let _ = thread.join();
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Cheap, cloneable, thread-safe handle to a [`Session`]. Calls are asynchronous; after the
/// session has shut down they are silently ignored (alerts stop arriving).
#[derive(Clone)]
pub struct SessionHandle {
    pub(crate) batch: Option<mpsc::Sender<crate::remote::BatchCall>>,
    shared: Arc<Shared>,
}

impl SessionHandle {
    pub(crate) fn send(&self, cmd: Command) {
        if self.shared.tx.send(cmd).is_ok() {
            (self.shared.wake)();
        }
    }

    /// Asynchronously adds a torrent. Answered by [`Alert::TorrentAdded`] or
    /// [`Alert::AddTorrentFailed`].
    pub fn add_torrent(&self, params: AddTorrentParams) {
        self.send(Command::AddTorrent(Box::new(params)));
    }

    /// Answered by [`Alert::TorrentRemoved`] (and [`Alert::TorrentDeleted`] /
    /// [`Alert::TorrentDeleteFailed`] when deleting files).
    pub fn remove_torrent(&self, id: TorrentId, flags: RemoveFlags) {
        self.send(Command::RemoveTorrent(id, flags));
    }

    pub fn torrent(&self, id: TorrentId) -> TorrentHandle {
        TorrentHandle { id, session: self.clone() }
    }

    /// Requests an [`Alert::StateUpdate`] with every torrent whose status changed since the last
    /// request. Frontends call this once per refresh (µTorrent refreshes once a second).
    pub fn post_torrent_updates(&self) {
        self.send(Command::PostTorrentUpdates);
    }

    /// Requests an [`Alert::SessionStats`].
    pub fn post_session_stats(&self) {
        self.send(Command::PostSessionStats);
    }

    /// Requests an [`Alert::NetworkAdapters`]: the engine host's adapters, for "Use only this
    /// network" (D54).
    pub fn post_network_adapters(&self) {
        self.send(Command::PostNetworkAdapters);
    }

    /// Writes every torrent's resume data now, as at shutdown, and answers with
    /// [`Alert::ResumeDataSaved`] once it is on disk (before a standby or hibernation).
    pub fn save_resume_data(&self) {
        self.send(Command::SaveResumeData);
    }

    pub fn apply_settings(&self, settings: Settings) {
        self.shared.alerts.set_limit(settings.alert_queue_size);
        self.send(Command::ApplySettings(Box::new(settings)));
    }

    /// Replaces the session's IP filter (libtorrent `set_ip_filter`). It applies to torrents
    /// with [`TorrentFlags::APPLY_IP_FILTER`]: peers in blocked ranges are not added or
    /// connected, connections to them are closed, and incoming connections from them are
    /// refused, each with an [`Alert::PeerBlocked`].
    pub fn set_ip_filter(&self, filter: IpFilter) {
        self.send(Command::SetIpFilter(Arc::new(filter)));
    }

    /// Reads a block list (`ipfilter.dat` or P2P format, see [`IpFilter::parse`]) on the
    /// calling thread and makes it the session's IP filter. Returns the number of blocking rules
    /// and of the lines skipped.
    pub fn load_ip_filter(&self, path: impl AsRef<std::path::Path>) -> std::io::Result<IpFilterCounts> {
        let l = IpFilter::load(path)?;
        let counts = l.counts();
        self.set_ip_filter(l.filter);
        Ok(counts)
    }

    /// Replaces the session's port filter (libtorrent `set_port_filter`): peers listening on a
    /// blocked port are not added to any torrent.
    pub fn set_port_filter(&self, filter: PortFilter) {
        self.send(Command::SetPortFilter(filter));
    }

    /// The trackers every new public download gets besides its own (D66), in tiers: each inner
    /// list becomes one tier after the torrent's last. They are added when a torrent is added
    /// (for a magnet, once its metadata shows it is not private), never to a private torrent,
    /// a restored one or one added with [`TorrentFlags::NO_EXTRA_TRACKERS`]; torrents already
    /// in the session keep what they have. Not sent over a remote session: the list belongs
    /// to the process that owns the engine.
    ///
    /// [`TorrentFlags::NO_EXTRA_TRACKERS`]: crate::TorrentFlags::NO_EXTRA_TRACKERS
    pub fn set_extra_trackers(&self, tiers: Vec<Vec<String>>) {
        self.send(Command::SetExtraTrackers(tiers));
    }

    /// Sends a call that the engine answers, and waits for the answer (libtorrent's
    /// `sync_call`). `None` once the session is gone, or when the engine cannot answer (a
    /// remote session, the simulated engine). Never call it from the alert notify callback,
    /// which runs on the engine thread.
    fn sync_call<T>(&self, f: impl FnOnce(mpsc::Sender<T>) -> PeerClassCommand) -> Option<T> {
        let (tx, rx) = mpsc::channel();
        self.send(Command::PeerClass(f(tx)));
        rx.recv().ok()
    }

    /// Creates a peer class (libtorrent `create_peer_class`): no rate limits, priority 1,
    /// counted in the unchoke slots, connection limit factor 100. Peers join it through the
    /// peer class filter ([`SessionHandle::set_peer_class_filter`]) or the type filter
    /// ([`SessionHandle::set_peer_class_type_filter`]), which name classes 0 to 31 only. Ids of
    /// deleted classes are reused. Blocks until the engine answers; `None` once the session is
    /// gone.
    pub fn create_peer_class(&self, label: &str) -> Option<PeerClassId> {
        self.sync_call(|tx| PeerClassCommand::Create(label.to_owned(), tx))
    }

    /// Deletes a class made by [`SessionHandle::create_peer_class`] (libtorrent
    /// `delete_peer_class`). Peers in it keep it, with its limits, until they disconnect; its
    /// id is reused after that. The default classes ([`PeerClassId::GLOBAL`], `TCP`, `LOCAL`)
    /// are not deleted. Take the class out of the filters first: until its id is reused by
    /// another class, new peers that map to it join no class for that bit.
    pub fn delete_peer_class(&self, class: PeerClassId) {
        self.send(Command::PeerClass(PeerClassCommand::Delete(class)));
    }

    /// The settings of a class (libtorrent `get_peer_class`); `None` if there is no such
    /// class. The global class's limits are the session's rate limits.
    pub fn get_peer_class(&self, class: PeerClassId) -> Option<PeerClassInfo> {
        self.sync_call(|tx| PeerClassCommand::Get(class, tx)).flatten()
    }

    /// Changes a class (libtorrent `set_peer_class`): limits apply to the sum of all its peers'
    /// transfers; priorities are clamped to 1..=255 and limits of 1 to 9 become 10. The global
    /// class's limits are the session's rate limits (until the `upload_rate_limit` or
    /// `download_rate_limit` setting changes), and the tcp class's are set every tick by
    /// `mixed_mode_algorithm`.
    pub fn set_peer_class(&self, class: PeerClassId, info: PeerClassInfo) {
        self.send(Command::PeerClass(PeerClassCommand::Set(class, info)));
    }

    /// Maps address ranges to peer classes (libtorrent `set_peer_class_filter`): each range's
    /// flags are a mask of class bits ([`PeerClassId::mask`]). Connections made from then on
    /// join the classes of their address, then the type filter applies. The default maps every
    /// address to the global class; libtorrent's also puts the local networks and loopback in
    /// the local class, outside the global limits and the unchoke slots:
    ///
    /// ```
    /// # use rookparcel_core::{IpFilter, PeerClassId};
    /// let mut f = IpFilter::new();
    /// let (all, last) = ("0.0.0.0".parse().unwrap(), "255.255.255.255".parse().unwrap());
    /// f.add_rule(all, last, PeerClassId::GLOBAL.mask());
    /// let (lan, lan_end) = ("192.168.0.0".parse().unwrap(), "192.168.255.255".parse().unwrap());
    /// f.add_rule(lan, lan_end, PeerClassId::LOCAL.mask());
    /// ```
    pub fn set_peer_class_filter(&self, filter: IpFilter) {
        self.send(Command::PeerClass(PeerClassCommand::SetFilter(filter)));
    }

    /// libtorrent `get_peer_class_filter`.
    pub fn get_peer_class_filter(&self) -> Option<IpFilter> {
        self.sync_call(PeerClassCommand::GetFilter)
    }

    /// Adds and removes classes by socket type, after the peer class filter (libtorrent
    /// `set_peer_class_type_filter`). The default adds TCP sockets to the tcp class.
    /// Disallowing the global class for uTP sockets takes uTP peers out of the session's rate
    /// limits (what libtorrent's deprecated `rate_limit_utp = false` did).
    pub fn set_peer_class_type_filter(&self, filter: PeerClassTypeFilter) {
        self.send(Command::PeerClass(PeerClassCommand::SetTypeFilter(filter)));
    }

    /// libtorrent `get_peer_class_type_filter`.
    pub fn get_peer_class_type_filter(&self) -> Option<PeerClassTypeFilter> {
        self.sync_call(PeerClassCommand::GetTypeFilter)
    }

    /// Reads the network interfaces again and reopens the listen sockets, LSD and the port
    /// mappers to match, asking the routers for every port mapping again (libtorrent
    /// `reopen_network_sockets` with `reopen_map_ports`). The session does this by itself when
    /// the OS reports a network change; this is for when the caller knows better (a VPN came
    /// up through some other channel).
    pub fn reopen_network_sockets(&self) {
        self.send(Command::ReopenNetworkSockets);
    }

    /// Tests: pretend the OS reports these interfaces and routes (`None`: the real ones).
    #[cfg(test)]
    pub(crate) fn set_fake_network(
        &self,
        net: Option<(Vec<crate::net::enum_net::IpInterface>, Vec<crate::net::enum_net::IpRoute>)>,
    ) {
        self.send(Command::SetFakeNetwork(net));
    }

    /// [`TorrentHandle::scrape_tracker`] with `None` for each of these torrents, in one
    /// command, so the engine handles them in one round of its loop and their UDP scrapes share
    /// requests (up to 74 torrents each) for certain. Torrents without trackers are skipped.
    pub fn scrape_trackers(&self, ids: Vec<TorrentId>) {
        if !ids.is_empty() {
            self.send(Command::ScrapeTrackers(ids));
        }
    }

    /// Pauses every torrent without changing their own paused/auto-managed flags.
    pub fn pause(&self) {
        self.send(Command::PauseSession);
    }

    pub fn resume(&self) {
        self.send(Command::ResumeSession);
    }

    /// Holds every torrent and binds torrent traffic to nothing while `held` (D70): a setting
    /// the frontend cannot trust (an unreadable proxy, settings read differently from how the
    /// previous version saved them) waits for the user's confirmation. Never stored; the
    /// frontend sets it again at each start. Independent of [`SessionHandle::pause`], which
    /// the scheduler lifts.
    pub fn hold_transfers(&self, held: bool) {
        self.send(Command::HoldTransfers(held));
    }

    /// What's New (D105): the user has seen the new features up to `version`. Over a remote
    /// session the server stores it with its preferences ([`crate::remote::Hello`]'s
    /// `whats_new_seen`); a local engine ignores it (the GUI keeps its own).
    pub fn whats_new_seen(&self, version: &str) {
        self.send(Command::WhatsNewSeen(version.to_owned()));
    }

    /// Transfer cap (D108): whether the host's connection is metered, as its OS says; `None`
    /// when it cannot tell (the cap's "on metered connections" then counts, to be safe). Only
    /// the process that owns the engine says this: a remote session does not send it.
    pub fn set_metered(&self, metered: Option<bool>) {
        self.send(Command::SetMetered(metered));
    }

    /// Transfer cap (D108): go on past the cap until the window drops below it or the cap's
    /// settings change (µTorrent had no such choice; it waited for the window).
    pub fn ignore_transfer_cap(&self) {
        self.send(Command::IgnoreTransferCap);
    }

    /// Transfer cap (D108): forgets every day's bytes (µTorrent's Reset History).
    pub fn reset_usage(&self) {
        self.send(Command::ResetUsage);
    }

    /// Requests an [`Alert::UsageHistory`] (D108).
    pub fn post_usage_history(&self) {
        self.send(Command::PostUsageHistory);
    }

    /// See [`AlertQueue::set_notify`].
    pub fn set_alert_notify(&self, f: impl Fn() + Send + Sync + 'static) {
        self.shared.alerts.set_notify(Some(Arc::new(f)));
    }

    pub fn clear_alert_notify(&self) {
        self.shared.alerts.set_notify(None);
    }

    /// Takes all pending alerts (see [`AlertQueue::pop_all`]).
    pub fn pop_alerts(&self, out: &mut Vec<Alert>) {
        self.shared.alerts.pop_all(out);
    }
}

/// Handle to one torrent (libtorrent `torrent_handle`). Commands to a removed torrent are
/// ignored.
#[derive(Clone)]
pub struct TorrentHandle {
    id: TorrentId,
    session: SessionHandle,
}

impl TorrentHandle {
    pub fn id(&self) -> TorrentId {
        self.id
    }

    pub fn pause(&self) {
        self.session.send(Command::Pause(self.id));
    }

    pub fn resume(&self) {
        self.session.send(Command::Resume(self.id));
    }

    pub fn set_flags(&self, flags: TorrentFlags) {
        self.session.send(Command::SetFlags { id: self.id, flags, mask: flags });
    }

    pub fn unset_flags(&self, flags: TorrentFlags) {
        self.session.send(Command::SetFlags { id: self.id, flags: TorrentFlags::empty(), mask: flags });
    }

    pub fn queue_position(&self, m: QueueMove) {
        self.session.send(Command::Queue(self.id, m));
    }

    pub fn force_recheck(&self) {
        self.session.send(Command::ForceRecheck(self.id));
    }

    pub fn force_reannounce(&self) {
        self.session.send(Command::ForceReannounce(self.id));
    }

    /// Asks a tracker for the torrent's swarm counts (libtorrent `scrape_tracker`): the tracker
    /// at `index`, or with `None` (or an index past the list) the first one that has worked,
    /// else the first one. Answered by `Alert::ScrapeReply` or `Alert::ScrapeFailed`; works on
    /// stopped torrents too. Scrapes of several torrents asked for together go to a UDP tracker
    /// in one request (up to 74 torrents each).
    pub fn scrape_tracker(&self, index: Option<usize>) {
        self.session.send(Command::ScrapeTracker(self.id, index));
    }

    pub fn set_file_priority(&self, file: u32, priority: DownloadPriority) {
        self.session.send(Command::SetFilePriority { id: self.id, file, priority });
    }

    pub fn prioritize_files(&self, priorities: Vec<DownloadPriority>) {
        self.session.send(Command::PrioritizeFiles(self.id, priorities));
    }

    /// Bytes per second; 0 = unlimited.
    pub fn set_download_limit(&self, limit: u32) {
        self.session.send(Command::SetDownloadLimit(self.id, limit));
    }

    pub fn set_upload_limit(&self, limit: u32) {
        self.session.send(Command::SetUploadLimit(self.id, limit));
    }

    /// The most peers the torrent connects to (libtorrent `set_max_connections`); 0 = no limit
    /// of its own. Peers beyond a lowered limit are disconnected, the least useful first.
    pub fn set_max_connections(&self, limit: u32) {
        self.session.send(Command::SetMaxConnections(self.id, limit));
    }

    /// The most peers the torrent unchokes at a time, besides the optimistic unchoke
    /// (libtorrent `set_max_uploads`); 0 = no limit of its own.
    pub fn set_max_uploads(&self, limit: u32) {
        self.session.send(Command::SetMaxUploads(self.id, limit));
    }

    /// Replaces the tracker list (libtorrent `replace_trackers`): entries are sorted by tier,
    /// empty URLs and repeats dropped. Trackers that stay keep their state; new ones are
    /// announced to at once when the torrent runs. Saved with the torrent; answered by nothing
    /// (see [`TorrentHandle::post_trackers`]).
    pub fn replace_trackers(&self, trackers: Vec<crate::status::AnnounceEntry>) {
        self.session.send(Command::ReplaceTrackers(self.id, trackers));
    }

    /// Adds one tracker in its tier, unless the URL is in the list already (libtorrent
    /// `add_tracker`).
    pub fn add_tracker(&self, tracker: crate::status::AnnounceEntry) {
        self.session.send(Command::AddTracker(self.id, tracker));
    }

    /// Adds `addr` to the torrent's peer list and connects to it (libtorrent `connect_peer`).
    pub fn connect_peer(&self, addr: std::net::SocketAddr) {
        self.session.send(Command::ConnectPeer(self.id, addr));
    }

    /// Adds a BEP 19 web seed (libtorrent `add_url_seed`). Web seeds from the torrent file
    /// and added ones are saved with the torrent.
    pub fn add_url_seed(&self, url: impl Into<String>) {
        self.session.send(Command::AddWebSeed(self.id, url.into(), crate::metainfo::WebSeedKind::UrlSeed));
    }

    /// libtorrent `remove_url_seed`: a connection to it is closed.
    pub fn remove_url_seed(&self, url: impl Into<String>) {
        self.session.send(Command::RemoveWebSeed(self.id, url.into(), crate::metainfo::WebSeedKind::UrlSeed));
    }

    /// Adds a BEP 17 (Hoffman style) HTTP seed (libtorrent `add_http_seed`).
    pub fn add_http_seed(&self, url: impl Into<String>) {
        self.session.send(Command::AddWebSeed(self.id, url.into(), crate::metainfo::WebSeedKind::HttpSeed));
    }

    pub fn remove_http_seed(&self, url: impl Into<String>) {
        self.session.send(Command::RemoveWebSeed(
            self.id,
            url.into(),
            crate::metainfo::WebSeedKind::HttpSeed,
        ));
    }

    /// Answered by [`Alert::WebSeeds`].
    pub fn post_web_seeds(&self) {
        self.session.send(Command::PostWebSeeds(self.id));
    }

    /// Moves the torrent's files and its part file to `save_path` (libtorrent `move_storage`).
    /// A running torrent's disk jobs wait behind the move. A stopped torrent's files move too.
    /// Answered by [`Alert::StorageMoved`](crate::Alert::StorageMoved) or
    /// [`Alert::StorageMovedFailed`](crate::Alert::StorageMovedFailed). If files change during
    /// the move, cleanup or rollback may leave files in either folder. Check
    /// [`Alert::Log`](crate::Alert::Log) for paths to review.
    pub fn move_storage(&self, save_path: impl Into<String>, flags: MoveFlags) {
        self.session.send(Command::MoveStorage(self.id, save_path.into(), flags));
    }

    /// Stores file `file` under `new_name` (libtorrent `rename_file`): a path relative to the
    /// save path, torrent folder included (`"Folder/sub/name.ext"`), or an absolute path. A file
    /// already on disk is renamed, missing directories are made; later downloads go to the new
    /// path, and the name is kept across restarts. Answered by
    /// [`Alert::FileRenamed`](crate::Alert::FileRenamed) or
    /// [`Alert::FileRenameFailed`](crate::Alert::FileRenameFailed).
    pub fn rename_file(&self, file: u32, new_name: impl Into<String>) {
        self.session.send(Command::RenameFile(self.id, file, new_name.into()));
    }

    /// Answered by [`Alert::PeerInfo`].
    pub fn post_peer_info(&self) {
        self.session.send(Command::PostPeerInfo(self.id));
    }

    /// Answered by [`Alert::FileList`].
    pub fn post_file_list(&self) {
        self.session.send(Command::PostFileList(self.id));
    }

    /// Answered by [`Alert::FileProgress`].
    pub fn post_file_progress(&self) {
        self.session.send(Command::PostFileProgress(self.id));
    }

    /// Answered by [`Alert::TrackerList`].
    pub fn post_trackers(&self) {
        self.session.send(Command::PostTrackers(self.id));
    }

    /// Answered by [`Alert::PieceInfo`].
    pub fn post_piece_info(&self) {
        self.session.send(Command::PostPieceInfo(self.id));
    }

    /// Answered by [`Alert::PieceHave`]: only the pieces we have, for the Files tab's piece
    /// bars (D84), without [`Alert::PieceInfo`]'s availability and blocks.
    pub fn post_piece_have(&self) {
        self.session.send(Command::PostPieceHave(self.id));
    }

    /// The torrent as a `.torrent` file, answered by [`Alert::TorrentFile`] (libtorrent
    /// `torrent_file()` plus `write_torrent_file`).
    pub fn post_torrent_file(&self) {
        self.session.send(Command::PostTorrentFile(self.id));
    }

    /// The private flag, comment, creator, creation date and `source` of the torrent's
    /// metadata, whichever way it was added (a `.torrent`, a magnet once its metadata came, or
    /// restored from the state directory), waiting for the engine's answer (libtorrent
    /// `torrent_file()` read for these fields). A stopped torrent's metadata is read from the
    /// session store for the call and not kept. `None` for a removed torrent, one still
    /// fetching its metadata, once the session is gone, and over a remote session (the call
    /// does not cross the network). Never call it from the alert notify callback.
    pub fn metadata(&self) -> Option<crate::status::TorrentMetadata> {
        let (tx, rx) = mpsc::channel();
        self.session.send(Command::GetMetadata(self.id, tx));
        rx.recv().ok().flatten()
    }
}
