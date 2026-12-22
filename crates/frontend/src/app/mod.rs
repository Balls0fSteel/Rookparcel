//! The toolkit-free controller a GUI drives (D61): GTK's `App` without its widgets.
//!
//! [`Core`] holds the session, the torrent list and everything only the frontend knows (labels,
//! pause marks, magnets awaiting metadata, the scheduler, seeding goals, the `.torrent` folders,
//! RSS, the update check, Auto Shutdown) and does what GTK's `app.rs` does with them. It never
//! draws, asks or opens anything: what a GUI has to show or do comes back as [`Events`] or as
//! return values (dialogs to open, messages, notifications, power actions), and the GUI calls
//! back with the user's answer.
//!
//! Threading: `Core` lives on the GUI's main thread. The engine's alert notification and the
//! workers (RSS fetches, the update check, `.torrent` downloads) call the [`Start::wake`]
//! closure from their own threads; the GUI hands that to its main thread and calls
//! [`Core::on_wake`] there. A 1 s timer calls [`Core::tick`].
//!
//! The parts: `alerts` (the alert loop), `tick` (the timer: scheduler, seeding goals, auto-load,
//! Auto Shutdown, the update check), `commands` (torrent actions, menus, Preferences), `add`
//! (adding torrents, the Add New Torrent dialog's flow), `rss` (the RSS Downloader and the feed
//! view), `status` (status bar, titles), `dirs` (where a GUI keeps its files), `layout` (the
//! macOS main window's layout in the preferences).

mod add;
mod alerts;
mod commands;
mod dirs;
pub mod drawn;
mod layout;
mod rss;
mod status;
mod tick;

#[cfg(test)]
mod tests;

pub use add::{AddRequest, AddStep};
pub use commands::{MenuState, TorrentAction};
pub use dirs::{Dirs, Os, dirs, dirs_for, lock_library};
pub use layout::Layout;
pub use status::{StatusBar, UpdateOffer};

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use rookparcel_core::fetch::FetchProxy;
use rookparcel_core::run_program::RunProgram;
use rookparcel_core::{Alert, Exit, MoveCompleted, Session, SessionHandle, SessionStats, TorrentId};

use crate::add::AwaitingMetadata;
use crate::auto_shutdown::{Action, AutoShutdown, Step};
use crate::detail::{Detail, Tab};
use crate::exclude::Pending;
use crate::export::Exports;
use crate::geoip::{CountryTable, GeoIp};
use crate::ip_filter_list::{self, IpFilterList};
use crate::model::TorrentList;
use crate::options::{GuiOptions, Options};
use crate::prefs::Prefs;
use crate::rss::view::ItemRow;
use crate::rss::{FeedId, RssDownloader, Worker};
use crate::scheduler::{Schedule, Scheduler};
use crate::seeding::SeedingGoal;
use crate::status::ListenProblem;
use crate::torrent_folders::{TorrentFiles, TorrentFolders, Watcher};
use crate::tracker_list::{self, TrackerList};
use crate::update::{Checker, Manifest, Version};
use crate::{fmt, profile, settings, tr};

/// Who a worker wakes the GUI for; the GUI passes it on to [`Core::on_wake`] on its main thread.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wakeup {
    /// The engine queued alerts.
    Alerts,
    /// An RSS fetch or download finished.
    Rss,
    /// The update check answered.
    Update,
    /// A `.torrent` download ([`Core::add_url`], [`Core::add_link`]) finished.
    Fetched,
}

/// Called from any thread to wake the GUI's main thread.
pub type Wake = Arc<dyn Fn(Wakeup) + Send + Sync>;

/// The local clock: seconds since 1970 and the zone's offset east of UTC (`None` when it cannot
/// be read). The scheduler's hour, the Logger's time stamps and RSS go by it.
pub type Clock = Arc<dyn Fn() -> Option<(i64, i32)> + Send + Sync>;

/// The system's clock with the offset [`fmt::set_utc_offset`] last set (a GUI keeps that
/// current, or passes a clock of its own that asks the OS each time).
pub fn system_clock() -> Clock {
    Arc::new(|| {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs() as i64;
        Some((now, fmt::utc_offset()))
    })
}

/// A remote window's server (remote mode).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Remote {
    /// `host:port`, as the title bar shows it.
    pub label: String,
    /// What's New (D105): the newest version whose features the server's user has seen
    /// ([`rookparcel_core::remote::Hello::whats_new_seen`]).
    pub whats_new_seen: String,
}

/// What [`Core::start`] needs; the GUI makes the session (or the remote connection) first.
pub struct Start {
    /// The engine session, or a remote server's ([`rookparcel_core::remote::connect`]).
    pub session: Session,
    /// In remote mode, the server.
    pub remote: Option<Remote>,
    /// The window's `rookparcel.ini` (in remote mode with the server's settings in it,
    /// [`adopt_server`]).
    pub prefs: Prefs,
    /// The options the session was started with ([`prepare_options`]).
    pub options: Options,
    pub dirs: Dirs,
    pub wake: Wake,
    pub clock: Clock,
    /// This GUI checks for updates at all ([`crate::update::AVAILABLE`] and not a packaged
    /// build that a store updates).
    pub updates: bool,
    /// The session is the simulated engine (a `--demo`): nothing is fetched from the web for
    /// it (the tracker list's address, D66).
    pub demo: bool,
}

/// The OS action Auto Shutdown asks for (Quit is the app's own exit).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Power {
    Standby,
    Hibernate,
    ShutDown,
}

impl Power {
    /// The power action of an Auto Shutdown action; `None` for Quit.
    pub fn of(action: Action) -> Option<Power> {
        match action {
            Action::Quit => None,
            Action::Standby => Some(Power::Standby),
            Action::Hibernate => Some(Power::Hibernate),
            Action::ShutDown => Some(Power::ShutDown),
        }
    }
}

/// What changed and what the GUI has to do, from one call into [`Core`]. The flags say what to
/// redraw; the rest is to show or do, in order.
#[derive(Debug, Default)]
pub struct Events {
    /// The torrents' cells (values, labels, pause marks): redraw the visible rows.
    pub rows: bool,
    /// The list's view (rows added, removed, moved, filtered): reload it, keeping the selection
    /// by [`TorrentId`].
    pub view: bool,
    /// The sidebar's counts, labels or feeds.
    pub sidebar: bool,
    /// What the detail tabs show (their data or the Logger).
    pub detail: bool,
    /// The status bar ([`Core::status_bar`]) and the tray tip ([`Core::tray_tip`]).
    pub status: bool,
    /// The window title ([`Core::title`]).
    pub title: bool,
    /// The feed items the list shows instead of the torrents ([`Core::feed_rows`]), and an open
    /// RSS Downloader window.
    pub feeds: bool,
    /// Error messages to show: (message, detail).
    pub errors: Vec<(String, String)>,
    /// Information messages to show.
    pub infos: Vec<String>,
    /// Downloads that completed, by name, for a notification (only with Preferences' "Show
    /// balloon notifications", `ui.balloons`).
    pub completed: Vec<String>,
    /// The transfer cap's warning and stop (D108), for a notification like `completed`'s (with
    /// the same preference); they name no torrent, so the windows' lock keeps them.
    pub cap_notices: Vec<String>,
    /// A magnet's metadata arrived: open [`Core::next_magnet_dialog`].
    pub magnet_ready: bool,
    /// Add New Torrent dialogs to open, for `.torrent` files that finished downloading.
    pub adds: Vec<AddRequest>,
    /// A remote window lost its server (the error is in `errors`, the title says so).
    pub remote_lost: bool,
    /// Auto Shutdown: open the countdown (`Start`), update it (`Tick`), close it (`Abort`,
    /// `Act`). `Act`'s consequences come in `quit` and `power_after_exit`, or later in `power`.
    pub auto_shutdown: Option<Step>,
    /// Put the computer on standby or into hibernation now (the resume data is saved).
    pub power: Option<Power>,
    /// Quit the application, as File > Exit does.
    pub quit: bool,
    /// After quitting, once the session has shut down: shut the computer down.
    pub power_after_exit: Option<Power>,
    /// Offer this version in a dialog (OK opens its page).
    pub update: Option<UpdateOffer>,
    /// The status bar's update notice ([`Core::update_notice`]) appeared or went away.
    pub update_notice: bool,
    /// The list's alternating row colours were switched to this (Preferences).
    pub alternate_rows: Option<bool>,
    /// Start on one torrent the fake download check holds (D93): open its Why Suspicious?
    /// ([`Core::review`]) instead.
    pub review: Option<TorrentId>,
}

impl Events {
    /// Adds `other`'s flags and messages to these.
    pub fn merge(&mut self, other: Events) {
        self.rows |= other.rows;
        self.view |= other.view;
        self.sidebar |= other.sidebar;
        self.detail |= other.detail;
        self.status |= other.status;
        self.title |= other.title;
        self.feeds |= other.feeds;
        self.errors.extend(other.errors);
        self.infos.extend(other.infos);
        self.completed.extend(other.completed);
        self.cap_notices.extend(other.cap_notices);
        self.magnet_ready |= other.magnet_ready;
        self.adds.extend(other.adds);
        self.remote_lost |= other.remote_lost;
        self.auto_shutdown = other.auto_shutdown.or(self.auto_shutdown);
        self.power = other.power.or(self.power);
        self.quit |= other.quit;
        self.power_after_exit = other.power_after_exit.or(self.power_after_exit);
        self.update = other.update.or(self.update.take());
        self.update_notice |= other.update_notice;
        self.alternate_rows = other.alternate_rows.or(self.alternate_rows);
        self.review = other.review.or(self.review);
    }

    /// While the windows are locked (D69, [`crate::ui_lock`]): takes out what would open a
    /// window by itself (errors, infos, Add New Torrent dialogs, a magnet's dialog, an update
    /// offer), to be [merged](Events::merge) back and shown after the unlock, and drops the
    /// completion notifications, which name torrents. The flags and the rest stay here.
    pub fn take_popups(&mut self) -> Events {
        self.completed.clear();
        Events {
            errors: std::mem::take(&mut self.errors),
            infos: std::mem::take(&mut self.infos),
            adds: std::mem::take(&mut self.adds),
            magnet_ready: std::mem::take(&mut self.magnet_ready),
            update: self.update.take(),
            review: self.review.take(),
            ..Events::default()
        }
    }
}

/// A finished `.torrent` download: its URL, and the file or why not.
type Fetched = (String, Result<Vec<u8>, String>);

/// The controller: one per main window.
pub struct Core {
    session: Option<Session>,
    handle: SessionHandle,
    remote: Option<Remote>,
    /// A remote window's server went away.
    remote_lost: bool,
    dirs: Dirs,
    wake: Wake,
    clock: Clock,
    /// [`Start::updates`].
    updates_here: bool,
    list: TorrentList,
    stats: SessionStats,
    prefs: Prefs,
    /// The default save path (Preferences > Directories).
    save_path: String,
    /// Torrents seen in a status update since start.
    known: HashSet<TorrentId>,
    /// Torrents seen downloading: their completion is announced.
    downloading: HashSet<TorrentId>,
    /// Alerts a dialog's wait popped (`properties::fetch_trackers`), for the next drain.
    alerts: Vec<Alert>,
    /// What the detail tabs show, and the Logger and Speed history.
    detail: Detail,
    /// The detail tab on screen.
    tab: Tab,
    /// The torrent whose file list was asked for (it is asked once per selection).
    files_requested: Option<TorrentId>,
    /// Magnets waiting for their metadata before the Add New Torrent dialog opens.
    awaiting: AwaitingMetadata,
    /// A magnet's Add New Torrent dialog is open (they open one at a time).
    awaiting_dialog: bool,
    /// Info-hashes to move to the top of the queue once added ("Add to top of queue").
    queue_top: HashSet<String>,
    move_completed: Option<MoveCompleted>,
    seeding_goal: SeedingGoal,
    torrent_folders: TorrentFolders,
    torrent_files: TorrentFiles,
    /// Export .torrent's files waiting for the engine.
    exports: Exports,
    /// Magnets added without the Add New Torrent dialog, until their files are known (D74).
    excluded: Pending,
    /// The fake download check (D93): magnets waiting for their file list, the held and marked
    /// torrents. Never fed an add in a remote window: the server's engine is not this window's
    /// to hold (BACKLOG).
    checks: crate::fake_hold::Checks,
    autoload: Watcher,
    schedule: Schedule,
    scheduler: Scheduler,
    auto_shutdown: AutoShutdown,
    /// The system has animations turned off ([`Core::set_still`]).
    still: bool,
    /// The standby or hibernation waiting for the resume data.
    suspend_pending: Option<Power>,
    rss: RssDownloader,
    rss_worker: Worker,
    rss_dirty: bool,
    /// The feed whose items the list shows (`Some(None)`: every feed's), and their rows.
    feed_view: Option<Option<FeedId>>,
    feed_rows: Vec<ItemRow>,
    updates: Checker,
    update_beta: bool,
    /// [`Start::demo`].
    demo: bool,
    /// What's New (D105) after this start, held until the window is shown
    /// ([`Core::take_whats_new`]): the version seen before.
    whats_new_held: Option<String>,
    /// The trackers added to new downloads (D66); `None` in a remote window, whose server
    /// keeps its own list.
    trackers: Option<TrackerList>,
    /// What the engine was last given of them.
    extra_trackers: Vec<Vec<String>>,
    /// The IP filter's list from the web (D75); `None` in a remote window, whose server keeps
    /// its own filter.
    ip_list: Option<IpFilterList>,
    /// The IP filter's blocked peers in the Logger (issue #42).
    block_log: crate::ip_filter_log::BlockLog,
    /// Peer countries (D82): DB-IP's list and its download while `peers.resolve_country` is
    /// on. A remote window has one too: its peers are looked up here, with this Mac's copy of
    /// the list. A demo's is the built-in table, never downloaded.
    geoip: GeoIp,
    /// The language chosen when it is downloaded rather than compiled in (D111); none in a demo.
    languages: Option<crate::lang::download::Downloads>,
    /// The programs started when a torrent is added or finishes (D67); `None` in a remote
    /// window, whose server starts its own, and in a demo, whose torrents are not real.
    run: Option<RunProgram>,
    /// The update check's answer, from its thread.
    update_result: Arc<Mutex<Option<Result<Manifest, String>>>>,
    /// Finished `.torrent` downloads: (URL, the file or why not).
    fetched: Arc<Mutex<Vec<Fetched>>>,
    /// A listen port another program holds (another profile, D42).
    listen: ListenProblem,
    /// "Show current speed in the title bar".
    title_speed: bool,
    /// What happened since the last [`Events`] were handed out.
    ev: Events,
    last_title: String,
    last_view: u64,
    last_generation: u64,
}

/// `[16:47:12]`, the Logger's time stamp for `unix` at `offset` seconds east of UTC.
pub fn hms(unix: i64, offset: i32) -> String {
    let t = (unix + i64::from(offset)).rem_euclid(86_400);
    format!("[{:02}:{:02}:{:02}]", t / 3600, t % 3600 / 60, t % 60)
}

/// The options a main window starts with, from its `rookparcel.ini` (GTK `build`'s first part):
/// a new profile's or portable folder's first start takes a port of its own (D42, saved at
/// once unless the Setup Guide is to come first); "Randomize port each start" picks a new one.
/// `downloads` is the system's Downloads folder; `remote`: a remote window (the server keeps
/// its own port). Returns the options and whether the Setup Guide is to be shown first (D53),
/// in which case the GUI shows it and calls this again afterwards.
pub fn prepare_options(prefs: &mut Prefs, downloads: &str, remote: bool) -> (Options, bool) {
    // a seeding goal stored before 1.2.45
    crate::seeding::migrate(prefs);
    let mut opts = Options::load(prefs, downloads);
    // asked before `first_run_settings` writes the first keys
    let first_start = !remote && crate::setup_guide::should_show(prefs);
    if !remote && profile::first_run_settings(prefs, &mut opts.settings) {
        // with the guide, saved once it closes: quitting it leaves the file empty, to ask again
        if !first_start {
            if let Err(e) = prefs.save() {
                eprintln!("cannot save the settings: {e}");
            }
        }
        // a portable folder's Downloads too
        opts = Options::load(prefs, downloads);
    }
    if first_start {
        return (opts, true);
    }
    if opts.gui.random_port && !remote {
        settings::set_listen_port(&mut opts.settings, crate::options::random_port());
        settings::store(prefs, &opts.settings);
    }
    (opts, false)
}

/// The tracker list's preferences (D66). A demo's list is never fetched from the web.
fn tracker_config(gui: &GuiOptions, demo: bool) -> tracker_list::Config {
    let c = tracker_list::Config::of(gui);
    tracker_list::Config { from_url: c.from_url && !demo, ..c }
}

/// The IP filter list's preferences (D75). A demo's list is never fetched from the web.
fn ip_list_config(gui: &GuiOptions, demo: bool) -> ip_filter_list::Config {
    let c = ip_filter_list::Config::of(gui);
    ip_filter_list::Config { from_url: c.from_url && !demo, ..c }
}

/// Whether the country table in use is another than `before` (one came, went or replaced it).
fn table_changed(before: Option<&Arc<CountryTable>>, now: Option<&Arc<CountryTable>>) -> bool {
    match (before, now) {
        (Some(a), Some(b)) => !Arc::ptr_eq(a, b),
        (None, None) => false,
        _ => true,
    }
}

/// A remote window's preferences: the server's engine settings and default folder are the
/// window's; the language is the local client's (`base`, its `rookparcel.ini`).
pub fn adopt_server(prefs: &mut Prefs, hello: &rookparcel_core::remote::Hello, base: &Prefs) {
    settings::store(prefs, &hello.settings);
    prefs.set("dir.download", &hello.save_path);
    match base.get("ui.language") {
        Some(code) => prefs.set("ui.language", code),
        None => prefs.remove("ui.language"),
    }
}

impl Core {
    /// Takes over the session (GTK `build`'s model part): the list's sort from the
    /// preferences, the IP filter, the network adapters, the alert notification (through
    /// [`Start::wake`]) and a first drain of the alerts the engine queued while it started
    /// (their [`Events`] come with the first call that returns some).
    pub fn start(s: Start) -> Core {
        let Start { session, remote, prefs, options: opts, dirs, wake, clock, updates, demo } = s;
        // What's New (D105): a remote window asks what the server's user has seen; a first
        // start had the Setup Guide, which marked it, and a demo asks nothing
        let whats_new_held = match &remote {
            Some(r) => Some(r.whats_new_seen.clone()),
            None if demo => None,
            None => crate::whats_new::seen_at_start(&prefs),
        };
        let handle = session.handle();
        let awaiting = AwaitingMetadata::load(&prefs);
        let excluded = Pending::load(&prefs);
        let checks = crate::fake_hold::Checks::load(&prefs);
        let update_seen = prefs.get("update.seen").and_then(Version::parse);
        let tab = prefs.get("ui.tab").and_then(Tab::from_key).unwrap_or(Tab::General);
        let rss = RssDownloader::load(&dirs.settings.join(crate::rss::store::FILE_NAME));
        // a demo keeps no list from the web, and so no cache of one
        let cache = (!demo).then(|| dirs.settings.join(tracker_list::CACHE_FILE));
        let trackers = remote.is_none().then(|| TrackerList::new(cache, tracker_config(&opts.gui, demo)));
        // before the filter is loaded (D75)
        let ip_list = remote.is_none().then(|| {
            IpFilterList::new((!demo).then(|| dirs.settings.clone()), ip_list_config(&opts.gui, demo))
        });
        // lookups are local, so a remote window resolves its server's peers itself
        let geoip = if demo {
            GeoIp::demo(opts.gui.resolve_country)
        } else {
            GeoIp::of(Some(dirs.settings.clone()), &opts.gui)
        };
        let languages = (!demo).then(|| {
            let mut d = crate::lang::download::Downloads::new();
            d.configure(&opts.gui.language, &crate::lang::system_languages());
            d
        });
        let run = (remote.is_none() && !demo).then(|| {
            let (added, finished) = opts.gui.run_commands();
            RunProgram::new(added, finished)
        });
        let w = wake.clone();
        let mut list = TorrentList::new();
        crate::tags::load_into(&mut list, &prefs);
        let mut detail = Detail::default();
        detail.set_piece_bars(prefs.get_bool(crate::detail::FILES_PIECE_BARS_KEY, false));
        detail.set_peer_port_column(prefs.get_bool(crate::detail::PEERS_PORT_KEY, true));
        detail.set_peer_dl_column(prefs.get_bool(crate::detail::PEERS_DL_KEY, true));
        // the columns the detail tabs hide (issue #24)
        for tab in Tab::ALL {
            if let Some(key) = crate::detail::hidden_key(tab) {
                detail.set_hidden_pref(tab, prefs.get(key));
            }
        }
        let mut core = Core {
            session: Some(session),
            handle: handle.clone(),
            remote,
            remote_lost: false,
            dirs,
            wake: wake.clone(),
            clock,
            updates_here: updates,
            list,
            stats: SessionStats::default(),
            save_path: opts.gui.download_dir.clone(),
            prefs,
            known: HashSet::new(),
            downloading: HashSet::new(),
            alerts: Vec::new(),
            detail,
            tab,
            files_requested: None,
            awaiting,
            awaiting_dialog: false,
            queue_top: HashSet::new(),
            move_completed: opts.gui.move_completed(),
            seeding_goal: opts.gui.seeding_goal(),
            torrent_folders: opts.gui.torrent_folders.clone(),
            torrent_files: TorrentFiles::new(),
            exports: Exports::new(),
            excluded,
            checks,
            autoload: Watcher::new(),
            schedule: opts.gui.schedule.clone(),
            scheduler: Scheduler::new(),
            auto_shutdown: AutoShutdown::default(),
            still: false,
            suspend_pending: None,
            rss,
            rss_worker: Worker::new(move || w(Wakeup::Rss)),
            rss_dirty: false,
            feed_view: None,
            feed_rows: Vec::new(),
            updates: Checker::new(opts.gui.check_updates && updates, Instant::now(), update_seen),
            update_beta: opts.gui.update_beta,
            demo,
            whats_new_held,
            trackers,
            extra_trackers: Vec::new(),
            ip_list,
            block_log: crate::ip_filter_log::BlockLog::new(opts.settings.ip_filter_log_minutes),
            geoip,
            languages,
            run,
            update_result: Arc::new(Mutex::new(None)),
            fetched: Arc::new(Mutex::new(Vec::new())),
            listen: ListenProblem::new(settings::listen_port(&opts.settings)),
            title_speed: opts.gui.title_speed,
            ev: Events::default(),
            last_title: String::new(),
            last_view: u64::MAX,
            last_generation: u64::MAX,
        };
        let sort = core.prefs.sort();
        core.list.set_sort(sort);
        if let Some(line) = crate::auto_shutdown::last_run_line(&mut core.prefs) {
            core.log(line);
            // told once, also if this run ends badly
            core.save_prefs();
        }
        // before anything is added: the first download gets the list too
        core.send_extra_trackers();
        // a server applies its own block list
        if opts.gui.ip_filter && core.remote.is_none() {
            core.load_ip_filter(&opts.gui);
        } else if core.remote.is_none() {
            // issue #42: an unused list is not taken for one in force
            if let Some(line) = crate::ip_filter_log::unused_line(&opts.gui, &core.dirs.settings) {
                core.log(line);
            }
        }
        // the engine host's network adapters, for Preferences > Connection (D54)
        handle.post_network_adapters();
        handle.set_alert_notify(move || wake(Wakeup::Alerts));
        // the notification fires when the queue goes from empty to not: drain what the engine
        // queued while it started, or it never would
        core.drain();
        handle.post_torrent_updates();
        handle.post_session_stats();
        core.ev.status = true;
        core.ev.title = true;
        core
    }

    /// Whether the system has animations turned off: the row Auto Shutdown waits for then shows
    /// its state and the choice together rather than in turn (D118).
    pub fn set_still(&mut self, still: bool) {
        self.still = still;
    }

    /// Ends the window's session (GTK `shutdown`'s model part): the preferences (with the
    /// detail tab; the GUI puts its layout in [`Core::prefs_mut`] first) and `rss.dat` are
    /// saved, the alert notification is cleared, and the engine starts shutting down. The
    /// [`Exit`] says when it is done (D47's closing window); `None` if it was called before.
    pub fn shutdown(&mut self) -> Option<Exit> {
        let session = self.session.take()?;
        self.prefs.set("ui.tab", self.tab.key());
        if let Err(e) = self.prefs.save() {
            eprintln!("cannot save the settings: {e}");
        }
        let file = self.rss_file();
        if let Err(e) = self.rss.save(&file) {
            eprintln!("cannot save {}: {e}", file.display());
        }
        self.handle.clear_alert_notify();
        Some(session.begin_shutdown())
    }

    /// What happened since the last call that returned [`Events`] (for a GUI that ran commands
    /// returning none).
    pub fn events(&mut self) -> Events {
        self.take_events()
    }

    /// The torrents.
    pub fn list(&self) -> &TorrentList {
        &self.list
    }

    /// The torrents, to change the filter, search or sort (then [`Core::events`]).
    pub fn list_mut(&mut self) -> &mut TorrentList {
        &mut self.list
    }

    /// The detail tabs' data, the Logger and the Speed history.
    pub fn detail(&self) -> &Detail {
        &self.detail
    }

    /// The General tab's Comment line for the selected torrent ([`Detail::comment`]).
    pub fn detail_comment(&mut self) -> Option<(&'static str, String)> {
        self.detail.comment(&self.handle)
    }

    /// The detail tab on screen.
    pub fn tab(&self) -> Tab {
        self.tab
    }

    pub fn prefs(&self) -> &Prefs {
        &self.prefs
    }

    /// The preferences, for the GUI's own keys (layout, window size); [`Core::save_prefs`]
    /// writes them.
    pub fn prefs_mut(&mut self) -> &mut Prefs {
        &mut self.prefs
    }

    /// What's New after this start (D105), once the window is shown: the features newer than
    /// the version seen before that are worth a look (maybe none); `None` once taken, or when
    /// nothing was held (a demo). The GUI shows them ([`crate::setup_guide::Guide::whats_new`])
    /// and calls [`Core::whats_new_seen`] either way.
    pub fn take_whats_new(&mut self) -> Option<Vec<&'static crate::whats_new::Entry>> {
        let seen = self.whats_new_held.take()?;
        Some(crate::whats_new::pending(&seen, &self.options()))
    }

    /// This version's features as seen (D105): a remote window tells the server, which keeps
    /// it for its Web UI and other windows; a local one keeps it in `rookparcel.ini`.
    pub fn whats_new_seen(&mut self) {
        match &self.remote {
            Some(r) => self.handle.whats_new_seen(&crate::whats_new::seen_now(&r.whats_new_seen)),
            None => {
                if crate::whats_new::mark_seen(&mut self.prefs) {
                    self.save_prefs();
                }
            }
        }
    }

    /// Writes `rookparcel.ini`; a failure goes to the Logger.
    pub fn save_prefs(&mut self) {
        if let Err(e) = self.prefs.save() {
            self.log(tr!(LogPrefsNotSaved, error = e));
        }
    }

    /// The session's handle, for what `Core` does not cover.
    pub fn handle(&self) -> &SessionHandle {
        &self.handle
    }

    /// The last session statistics.
    pub fn stats(&self) -> &SessionStats {
        &self.stats
    }

    /// The window's folders.
    pub fn dirs(&self) -> &Dirs {
        &self.dirs
    }

    /// A remote window's server.
    pub fn remote(&self) -> Option<&Remote> {
        self.remote.as_ref()
    }

    pub fn is_remote(&self) -> bool {
        self.remote.is_some()
    }

    /// The default save path.
    pub fn save_path(&self) -> &str {
        &self.save_path
    }

    /// Preferences' frontend options as they are now.
    pub fn gui_options(&self) -> GuiOptions {
        GuiOptions::load(&self.prefs, &self.save_path)
    }

    /// Every option as it is now (what Preferences opens with; the GUI fills in
    /// [`Options::integration`]).
    pub fn options(&self) -> Options {
        Options::load(&self.prefs, &self.save_path)
    }

    /// Every torrent's id.
    pub fn ids(&self) -> Vec<TorrentId> {
        self.list.ids().collect()
    }

    /// The labels in use, for the label menus and the Add dialog.
    pub fn labels(&self) -> Vec<String> {
        self.list.labels().into_iter().map(|(l, _)| l).collect()
    }

    /// Every known tag (D76), used or not, in order: the sidebar's Tags group takes them with
    /// their counts from [`TorrentList::tag_counts`].
    pub fn tags(&self) -> Vec<String> {
        self.list.tags().to_vec()
    }

    /// The name of the torrent in the list with info-hash `key` (`InfoHashes::key_hex`).
    pub fn in_list(&self, key: &str) -> Option<String> {
        self.list
            .ids()
            .find_map(|id| self.list.get(id).filter(|s| s.info_hashes.key_hex() == key))
            .map(|s| s.name.clone())
    }

    /// The proxy feeds, `.torrent` downloads, searches and the update check go through: the
    /// engine's, when it carries HTTP tracker connections.
    pub fn proxy(&self) -> Option<FetchProxy> {
        FetchProxy::from_settings(&self.options().settings)
    }

    // ---- trackers added to new downloads (D66) ------------------------------------------------

    /// The preferences' tracker lists as they are in `gui`, from now on.
    pub(super) fn configure_trackers(&mut self, gui: &GuiOptions) {
        let demo = self.demo;
        if let Some(l) = &mut self.trackers {
            l.configure(tracker_config(gui, demo));
        }
        self.send_extra_trackers();
    }

    /// Hands the engine the list when it is not the one it has.
    fn send_extra_trackers(&mut self) {
        if let Some(tiers) = self.trackers.as_mut().and_then(TrackerList::take_tiers) {
            self.extra_trackers.clone_from(&tiers);
            self.handle.set_extra_trackers(tiers);
        }
    }

    /// The timer's part: takes a fetched list, starts a fetch that is due (on a thread of its
    /// own, through the proxy the feeds use), and sends the engine a list that changed.
    pub(super) fn tracker_list_timer(&mut self) {
        let Some(mut list) = self.trackers.take() else { return };
        let lines = list.tick(|| self.proxy());
        self.trackers = Some(list);
        for line in lines {
            self.log(line);
        }
        self.send_extra_trackers();
    }

    /// The trackers the engine adds to new public downloads now (none in a remote window: its
    /// server's own list applies).
    pub fn extra_trackers(&self) -> &[Vec<String>] {
        &self.extra_trackers
    }

    /// The tracker list from the web, for a Preferences page's status line
    /// ([`TrackerList::status_for`]); `None` in a remote window.
    pub fn tracker_list(&self) -> Option<&TrackerList> {
        self.trackers.as_ref()
    }

    /// Preferences > Advanced > Trackers' status line for the list from the web
    /// ([`TrackerList::status`]); empty when there is none to show.
    pub fn tracker_list_status(&self) -> String {
        self.trackers.as_ref().map(TrackerList::status).unwrap_or_default()
    }

    /// The page's Update Now, after [`Core::apply_options`] with the page's fields: the list is
    /// fetched at the next [`Core::tick`].
    pub fn update_tracker_list(&mut self) {
        if let Some(l) = &mut self.trackers {
            l.refresh_now();
        }
    }

    // ---- the IP filter's list from the web (D75) ----------------------------------------------

    /// The preferences' IP filter source as it is in `gui`, from now on.
    pub(super) fn configure_ip_list(&mut self, gui: &GuiOptions) {
        let demo = self.demo;
        if let Some(l) = &mut self.ip_list {
            l.configure(ip_list_config(gui, demo));
        }
    }

    /// The timer's part: takes a fetched list (the engine gets it), starts a fetch that is due.
    pub(super) fn ip_list_timer(&mut self) {
        let Some(mut list) = self.ip_list.take() else { return };
        let lines = list.tick(|| self.proxy());
        let filter = list.take_filter();
        self.ip_list = Some(list);
        if let Some(f) = filter {
            self.handle.set_ip_filter(f);
        }
        for line in lines {
            self.log(line);
        }
    }

    /// The IP filter's list from the web, for a Preferences page's status line
    /// ([`IpFilterList::status_for`]); `None` in a remote window.
    pub fn ip_filter_list(&self) -> Option<&IpFilterList> {
        self.ip_list.as_ref()
    }

    /// Preferences > BitTorrent's status line for the list from the web
    /// ([`IpFilterList::status`]); empty when there is none to show.
    pub fn ip_filter_status(&self) -> String {
        self.ip_list.as_ref().map(IpFilterList::status).unwrap_or_default()
    }

    /// The page's Update Now, after [`Core::apply_options`] with the page's fields: the list is
    /// fetched at the next [`Core::tick`].
    pub fn update_ip_filter(&mut self) {
        if let Some(l) = &mut self.ip_list {
            l.refresh_now();
        }
    }

    // ---- peer countries (D82) ------------------------------------------------------------------

    /// Whether the Peers tab shows its peers' countries (`peers.resolve_country`): while on,
    /// its first column has room for a flag, which [`Detail::peer_country`] gives once the
    /// list is there.
    pub fn resolve_countries(&self) -> bool {
        self.geoip.enabled()
    }

    /// The peer countries' database for a status line ([`GeoIp::status`]): empty while off.
    pub fn geoip_status(&self) -> String {
        self.geoip.status()
    }

    /// The Peers tab's Resolve Countries: the option stored (and saved) and put into effect,
    /// as Preferences' check box does.
    pub fn set_resolve_countries(&mut self, on: bool) -> Events {
        self.prefs.set_bool("peers.resolve_country", on);
        self.save_prefs();
        self.configure_geoip(on);
        self.take_events()
    }

    /// Peer countries on or off from now on; the detail tab redraws when that changes what the
    /// Peers tab shows.
    pub(super) fn configure_geoip(&mut self, on: bool) {
        let (was, before) = (self.geoip.enabled(), self.geoip.table().cloned());
        self.geoip.configure(on);
        if was != on || table_changed(before.as_ref(), self.geoip.table()) {
            self.ev.detail = true;
        }
    }

    /// The timer's part: takes a downloaded list (the Peers tab redraws with it), starts a
    /// download that is due, through the proxy the feeds use.
    pub(super) fn geoip_timer(&mut self) {
        let before = self.geoip.table().cloned();
        let (prefs, save_path) = (&self.prefs, &self.save_path);
        let lines = self.geoip.tick(|| FetchProxy::from_settings(&Options::load(prefs, save_path).settings));
        if table_changed(before.as_ref(), self.geoip.table()) {
            self.ev.detail = true;
        }
        for line in lines {
            self.log(line);
        }
    }

    /// The language chosen (`ui.language`) from now on: one downloaded rather than compiled in
    /// is fetched if it is not here (D111); the windows show it at their next start.
    pub(super) fn configure_languages(&mut self, choice: &str) {
        if let Some(d) = &mut self.languages {
            d.configure(choice, &crate::lang::system_languages());
        }
    }

    /// The timer's part for [`Core::configure_languages`]: a download that is due, through the
    /// proxy the feeds use.
    pub(super) fn languages_timer(&mut self) {
        let Some(d) = &mut self.languages else { return };
        let (prefs, save_path) = (&self.prefs, &self.save_path);
        let lines = d.tick(|| FetchProxy::from_settings(&Options::load(prefs, save_path).settings));
        for line in lines {
            self.log(line);
        }
    }

    // ---- Run Program (D67) --------------------------------------------------------------------

    /// The preferences' two command lines as they are in `gui`, from now on.
    pub(super) fn configure_run(&mut self, gui: &GuiOptions) {
        if let Some(r) = &mut self.run {
            let (added, finished) = gui.run_commands();
            r.set(added, finished);
        }
    }

    /// Whether this window starts a program when a torrent is added or finishes: never a
    /// remote window (its server does) nor a demo.
    pub fn run_enabled(&self) -> bool {
        self.run.as_ref().is_some_and(RunProgram::enabled)
    }

    /// A line in the Logger, with the time.
    pub fn log(&mut self, text: impl AsRef<str>) {
        let stamp = (self.clock)().map(|(t, o)| hms(t, o)).unwrap_or_default();
        self.detail.push_log(format!("{stamp} {}", text.as_ref()));
        self.ev.detail = true;
    }

    /// `rss.dat`, beside `rookparcel.ini`.
    fn rss_file(&self) -> PathBuf {
        self.dirs.settings.join(crate::rss::store::FILE_NAME)
    }

    /// Seconds since 1970 by [`Start::clock`].
    fn unix_now(&self) -> i64 {
        (self.clock)().map_or(0, |(t, _)| t)
    }

    /// The events gathered, after bringing the list's view up to date.
    fn take_events(&mut self) -> Events {
        self.list.refresh();
        let view = self.list.view_generation();
        if view != self.last_view {
            self.last_view = view;
            self.ev.view = true;
        }
        let generation = self.list.generation();
        if generation != self.last_generation {
            self.last_generation = generation;
            self.ev.rows = true;
            self.ev.sidebar = true;
        }
        let title = self.title();
        if title != self.last_title {
            self.last_title = title;
            self.ev.title = true;
        }
        std::mem::take(&mut self.ev)
    }
}
