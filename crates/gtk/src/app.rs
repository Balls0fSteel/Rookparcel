//! The application: the engine session, the main window (menu bar, toolbar, category list,
//! torrent list, detail tabs, status bar), the alert loop and the torrent actions.
//!
//! The engine's alert notification runs on the engine thread; it only asks the main loop to
//! drain the queue (`MainContext::invoke`). Everything else happens on the GTK thread, with
//! the state in a thread-local [`App`] (the widgets that draw from it in [`Ui`], so drawing
//! never runs while the state is borrowed).

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::path::PathBuf;
use std::process::ExitCode;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib};
use rookparcel_core::fetch::{FetchOptions, FetchProxy, http_get};
use rookparcel_core::metainfo::{TorrentInfo, parse_magnet_uri};
use rookparcel_core::run_program::RunProgram;
use rookparcel_core::{
    AddTorrentParams, Alert, CapEvent, IpFilter, MoveCompleted, MoveFlags, QueueMove, RemoveFlags, Session,
    SessionHandle, SessionParams, SessionStats, TorrentFlags, TorrentId, TorrentSource, same_dir,
};
use rookparcel_frontend::auto_shutdown::{self, Action, AutoShutdown, Mode as AutoMode, Step, When};
use rookparcel_frontend::backup::restore::AFTER_RESTORE;
use rookparcel_frontend::columns::Column;
use rookparcel_frontend::detail::{
    Detail, FILES_PIECE_BARS_KEY, FILES_SORT_KEY, FILES_TREE_KEY, FileMarks, FileSort, PEERS_DL_KEY,
    PEERS_PORT_KEY, PRIORITIES, Tab, column_defs, column_is_required, column_order_pref_of, configurable,
    default_column_order, file_sort_from_pref, file_sort_pref, full_column_order, hidden_key, on_disk_path,
    order_key, sort_from_pref_of, sort_key,
};
use rookparcel_frontend::exclude::Pending;
use rookparcel_frontend::export::{self, ExportTarget, Exports};
use rookparcel_frontend::fake_check::Level;
use rookparcel_frontend::fake_hold;
use rookparcel_frontend::geoip::GeoIp;
use rookparcel_frontend::icon_pack;
use rookparcel_frontend::icons::{Icon, network_icon};
use rookparcel_frontend::import::{self, Begin, Client};
use rookparcel_frontend::integration::{Integration, MINIMIZED};
use rookparcel_frontend::ip_filter_list::{self, IpFilterList};
use rookparcel_frontend::ip_filter_log;
use rookparcel_frontend::lang::{self, gtk_mnemonic};
use rookparcel_frontend::limits;
use rookparcel_frontend::model::TorrentList;
use rookparcel_frontend::options::{self, GuiOptions, Options};
use rookparcel_frontend::prefs::Prefs;
use rookparcel_frontend::properties::{self, Properties, TorrentProps};
use rookparcel_frontend::rss::view::{self as rss_view, FeedForm, ItemRow};
use rookparcel_frontend::rss::{AddRequest, Download, FeedId, RssDownloader, Worker};
use rookparcel_frontend::scheduler::{Mode, Schedule, Scheduler};
use rookparcel_frontend::search::{Source as SearchSource, load_sources, store_sources};
use rookparcel_frontend::seeding::{SeedGoal, SeedingGoal};
use rookparcel_frontend::status::{self, done_bar, row_icon};
use rookparcel_frontend::tags::{self, TagState};
use rookparcel_frontend::torrent_folders::{self, TorrentFiles, TorrentFolders, Watcher};
use rookparcel_frontend::tracker_list::{self, TrackerList};
use rookparcel_frontend::ui_lock::{self, Form};
use rookparcel_frontend::update::{self, Checker, Kind, Manifest, Version};
use rookparcel_frontend::whats_new;
use rookparcel_frontend::{actions, add, create, fmt, help, profile, settings, setup_guide, tr};

use crate::detail::{Details, Visit, files_header_changed, header_changed};
use crate::list::{Content, List};
use crate::paths;
use crate::shutdown::{self, Power};
use crate::sidebar::{Pick, Sidebar};
use crate::table::Table;
use crate::tray::{Command as TrayCommand, Tray};

mod backup;
mod batch;

/// The application id (D-Bus name, desktop file, single instance).
pub const APP_ID: &str = rookparcel_frontend::integration::APP_ID;

/// The engine-side state.
struct App {
    window: gtk::ApplicationWindow,
    session: Option<Session>,
    handle: SessionHandle,
    list: TorrentList,
    stats: SessionStats,
    prefs: Prefs,
    /// The default save path (Preferences > Directories, else the Downloads folder).
    save_path: String,
    /// Torrents seen in a status update since start.
    known: HashSet<TorrentId>,
    /// Torrents seen downloading: their completion is announced.
    downloading: HashSet<TorrentId>,
    alerts: Vec<Alert>,
    /// What the detail tabs show, and the Logger and Speed history.
    detail: Detail,
    /// The torrent whose file list was asked for (it is asked once per selection).
    files_requested: Option<TorrentId>,
    /// Magnets waiting for their metadata before the Add New Torrent dialog opens.
    awaiting: add::AwaitingMetadata,
    /// A magnet's Add New Torrent dialog is open (they open one at a time).
    awaiting_dialog: bool,
    /// Info-hashes to move to the top of the queue once added ("Add to top of queue").
    queue_top: HashSet<String>,
    /// Preferences > Directories "Move completed downloads to".
    move_completed: Option<MoveCompleted>,
    /// Preferences > Queueing's seeding goal.
    seeding_goal: SeedingGoal,
    /// Preferences > Directories "Location of .torrents", the copies being stored and the
    /// auto-load folder's watch.
    torrent_folders: TorrentFolders,
    torrent_files: TorrentFiles,
    autoload: Watcher,
    /// Preferences > Scheduler, and the mode put into effect.
    schedule: Schedule,
    scheduler: Scheduler,
    /// Options > Auto Shutdown, and the standby or hibernation waiting for the resume data.
    auto_shutdown: AutoShutdown,
    suspend_pending: Option<Power>,
    /// The RSS Downloader (`rss.dat` beside `rookparcel.ini`), its fetches, and whether it
    /// changed since it was saved.
    rss: RssDownloader,
    rss_worker: Worker,
    rss_dirty: bool,
    /// The feed whose items the list shows (`Some(None)`: every feed's), and their rows.
    feed_view: Option<Option<FeedId>>,
    feed_rows: Vec<ItemRow>,
    /// The feed a Feeds row's menu is for (`None`: the Feeds row).
    menu_feed: Option<FeedId>,
    /// The tag a Tags row's menu is for (`None`: the Tags heading or No Tag; D76).
    menu_tag: Option<String>,
    /// The tags of Torrent menu > Tags' items, by their actions' index (`win.tag-<i>`; D76).
    menu_tags: Vec<String>,
    /// The update check (Preferences > General > Privacy, Help > Check for Updates) with the
    /// status bar's notice, and "Update to beta versions".
    updates: Checker,
    update_beta: bool,
    /// A listen port another program holds (another profile, D42): the network part says so.
    listen: status::ListenProblem,
    /// "Show current speed in the title bar" (`ui.title_speed`).
    title_speed: bool,
    /// The trackers added to new downloads (D66, Preferences > Advanced > Trackers); `None` in
    /// a remote window, whose server keeps its own list.
    trackers: Option<TrackerList>,
    /// The IP filter's list from the web (D75, Preferences > BitTorrent); `None` in a remote
    /// window, whose server keeps its own filter.
    ip_list: Option<IpFilterList>,
    /// The IP filter's blocked peers in the Logger (issue #42).
    block_log: ip_filter_log::BlockLog,
    /// The peers' countries (D82, `peers.resolve_country`): DB-IP's database, downloaded while
    /// the option is on. A remote window has one too: the lookups are made here, in a cache of
    /// its own server's settings folder.
    geoip: GeoIp,
    /// The language chosen when it is downloaded rather than compiled in (D111).
    languages: lang::download::Downloads,
    /// The programs started when a torrent is added or finishes (D67, Preferences > Advanced >
    /// Run Program); `None` in a remote window, whose server starts its own.
    run: Option<RunProgram>,
    /// Export .torrent: the files asked for and not written yet (D73).
    exports: Exports,
    /// Magnets added without the Add New Torrent dialog, until their files are known (D74).
    excluded: Pending,
    /// The fake download check (D93): magnets waiting for their file list, the held and marked
    /// torrents, fed every alert.
    checks: fake_hold::Checks,
}

/// The widgets that draw from [`App`].
struct Ui {
    list: List,
    sidebar: Rc<Sidebar>,
    status: [gtk::Label; 4],
    /// The network indicator before the first status text.
    net_icon: gtk::Image,
    /// The update notice at the status bar's start, shown until clicked (`App::updates`).
    update_link: gtk::LinkButton,
    paned: gtk::Paned,
    details: Rc<Details>,
    /// The list over the detail tabs.
    split: gtk::Paned,
    /// Holds the torrent list, or a feed's items in its place.
    list_scroll: gtk::ScrolledWindow,
    feed_table: Table,
    /// The toolbar's search box (Ctrl+F), and the menu beside it that picks what Enter in it
    /// does (`crate::search`).
    search: gtk::SearchEntry,
    search_menu: gtk::MenuButton,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static UI: RefCell<Option<Rc<Ui>>> = const { RefCell::new(None) };
    /// Started with `--minimized` (the autostart entry's "Start minimized"), until the tray
    /// came or did not.
    static START_MINIMIZED: Cell<bool> = const { Cell::new(false) };
    /// Quitting: the window closes instead of going into the tray.
    static QUITTING: Cell<bool> = const { Cell::new(false) };
    /// The main window closed and its session is stopping behind the closing window (D47),
    /// which ends the application once it is done: a quit meanwhile has nothing more to do.
    static CLOSING: Cell<bool> = const { Cell::new(false) };
    /// The desktop session is ending (`query-end`): the closing window shows at once.
    static LOGOUT: Cell<bool> = const { Cell::new(false) };
    /// The first window is on its way (after the new profile's question or a remote window's
    /// connection): another start before it comes makes no second one.
    static WINDOW_COMING: Cell<bool> = const { Cell::new(false) };
    static TRAY: RefCell<Option<Rc<Tray>>> = const { RefCell::new(None) };
    /// Torrents from the command line that came before the window (a remote window's, while
    /// it connects): opened once it is built.
    static PENDING: RefCell<Vec<Source>> = const { RefCell::new(Vec::new()) };
    /// The windows are locked behind the PIN (D69; `ui.locked` in the settings, saved at once).
    static LOCKED: Cell<bool> = const { Cell::new(false) };
    /// What the lock holds while the windows are locked.
    static LOCK: RefCell<LockState> = RefCell::new(LockState::default());
    /// The first start came with `--reset-lock`: asked before the window is built.
    static RESET_LOCK: Cell<bool> = const { Cell::new(false) };
    /// A newer version's question, held while the window was in the tray (a `--minimized`
    /// start at login): asked when the window is shown.
    static HELD_UPDATE: RefCell<Option<(Version, Version)>> = const { RefCell::new(None) };
    /// What's New after an update (D105), held until the window is shown: the version seen
    /// before this start, whose later features it shows.
    static HELD_WHATS_NEW: RefCell<Option<String>> = const { RefCell::new(None) };
    /// That reset removed the PIN before the Logger was there: it says so once it is.
    static PIN_RESET: Cell<bool> = const { Cell::new(false) };
    /// A Replace this profile (D109) applied at this start: the Logger's line, once it is there.
    static RESTORED: RefCell<Option<String>> = const { RefCell::new(None) };
    /// Import Backup's Replace this profile is staged: once this process has ended, `run` starts
    /// the profile again with `--after-restore` (D109).
    static RESTART: Cell<bool> = const { Cell::new(false) };
}

/// The windows' lock (D69) while it holds them.
#[derive(Default)]
struct LockState {
    /// The windows it hid, to show again.
    hidden: Vec<crate::lock::Hidden>,
    /// The PIN prompt while it is up.
    prompt: Option<crate::lock::Pin>,
    /// What waits for the unlock: message boxes, a downloaded torrent's Add dialog, an update
    /// offer.
    held: crate::lock::Held<Box<dyn FnOnce()>>,
    /// Torrents another start handed over: opened at the unlock, dropped when the prompt is
    /// cancelled.
    sources: Vec<Source>,
    /// Magnets' Add New Torrent dialogs wait.
    magnets: bool,
    /// Wrong PINs, in every PIN dialog.
    guard: ui_lock::Guard,
}

/// A torrent named on the command line.
enum Source {
    /// A `magnet:` or `http(s)` link.
    Link(String),
    Files(Vec<PathBuf>),
}

/// Opens a command-line torrent, or keeps it until the window is there.
fn open(source: Source) {
    // (borrowed: it is there)
    let built = APP.with(|a| a.try_borrow().map(|a| a.is_some()).unwrap_or(true));
    if !built {
        PENDING.with(|p| p.borrow_mut().push(source));
        return;
    }
    // locked, they wait for the PIN; a cancelled prompt drops them (D69)
    if locked() {
        LOCK.with(|l| l.borrow_mut().sources.push(source));
        return;
    }
    match source {
        Source::Link(link) => open_link(link),
        Source::Files(paths) => batch::external(paths),
    }
}

fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f)))
}

fn ui() -> Option<Rc<Ui>> {
    UI.with(|u| u.borrow().clone())
}

/// The detail tabs' view of the state ([`crate::detail::Peek`]): read-only, so it works while
/// the widgets draw.
fn peek(f: &mut Visit<'_>) {
    APP.with(|a| {
        let Ok(a) = a.try_borrow() else { return };
        let Some(a) = a.as_ref() else { return };
        let st = a.detail.id.and_then(|id| a.list.get(id).map(|st| (st, a.list.extra(id).user_paused)));
        f(&a.detail, st);
    });
}

/// The General tab's line for the shown torrent while the fake download check held or marked it
/// (D93): the Status column's text and the reasons (`detail::Suspicion`).
fn suspicion() -> Option<(String, String)> {
    APP.with(|a| {
        let a = a.try_borrow().ok()?;
        let a = a.as_ref()?;
        let id = a.detail.id?;
        let st = a.list.get(id)?;
        let x = a.list.extra(id);
        x.fake?;
        let why = a.checks.verdict(id).map(|v| v.summary()).unwrap_or_default();
        Some((status::row_status_text(st, x), why))
    })
}

/// The General tab's Comment line for the shown torrent (`detail::Comment`): read from the
/// engine once per selection, so it needs the state mutably.
fn comment_line() -> Option<(&'static str, String)> {
    with_app(|a| a.detail.comment(&a.handle)).flatten()
}

/// The reasons naming the file in Files tab row `row` (D93, `detail::FileMark`).
fn file_mark(row: usize) -> Option<String> {
    APP.with(|a| {
        let a = a.try_borrow().ok()?;
        let a = a.as_ref()?;
        let file = a.detail.file_index(row)?;
        a.checks.file_mark(a.detail.id?, file as usize).map(|(_, why)| why)
    })
}

/// `[16:47:12]`, the Logger's time stamp.
fn now_hms() -> String {
    glib::DateTime::now_local()
        .and_then(|t| t.format("[%H:%M:%S]"))
        .map(|s| s.to_string())
        .unwrap_or_default()
}

pub fn run() -> ExitCode {
    // first: the folders and the application id depend on it (D42); `--after-restore` (D109)
    // is no other switch's
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let after_restore = take_after_restore(&mut args);
    let bad_profile = match profile::split_args(&args) {
        Ok((name, _)) => {
            profile::init(name);
            None
        }
        Err(e) => Some(e),
    };
    // PaTorrent's folders become ours before anything reads them (D59)
    let still_patorrent = rookparcel_frontend::legacy::migrate().err();
    // after Replace this profile (D109): the old process is on its way out; this one waits for
    // it to let go of the profile, then applies the restore before the language is read
    let id = profile::current().app_id(APP_ID);
    let old_on_bus = after_restore && wait_after_restore(&id);
    let restore_failed = match after_restore && profile_locked() {
        true => apply_restore().err(),
        false => None,
    };
    // before the menu bar is built (`startup`); no Logger yet, so problems go to stderr
    let prefs = Prefs::load(paths::config_dir().join("rookparcel.ini"));
    if let Ok(now) = glib::DateTime::now_local() {
        fmt::set_utc_offset(now.utc_offset().as_seconds() as i32);
    }
    // the downloaded languages are kept beside the settings (D111)
    lang::set_tables_dir(Some(&paths::config_dir()));
    for p in lang::init(prefs.get("ui.language").unwrap_or_default()) {
        eprintln!("{p}");
    }
    if let Some(e) = bad_profile {
        eprintln!("{e}");
        return say_and_quit(tr!(ProfileBadName, name = e.given()));
    }
    if let Some(old) = still_patorrent {
        return say_and_quit(tr!(FolderInUse, folder = old.display()));
    }
    if let Some(text) = restore_failed {
        return say_and_quit(text);
    }
    // the raw command line, so links reach us as typed (GIO's file handling would turn a
    // `magnet:` argument into a file); a second start hands it to the first. A remote window
    // is a process of its own, never that first one (`crate::remote`)
    let remote = crate::remote::requested();
    let mut flags = gio::ApplicationFlags::HANDLES_COMMAND_LINE;
    // (and a start after a restore whose old process still has its name: it would get the start)
    if remote || old_on_bus {
        flags |= gio::ApplicationFlags::NON_UNIQUE;
    }
    // one instance per profile; `APP_ID` stays the icon's, the desktop entry's and the tray's
    // X11's WM_CLASS is the program name, which a dock matches to a desktop entry's name: the
    // profile's id, not the executable's (`AppRun.wrapped` in an AppImage). Wayland's app id is
    // the application's own.
    glib::set_prgname(Some(id.as_str()));
    glib::set_application_name("Rookparcel");
    let app = gtk::Application::builder().application_id(id).flags(flags).build();
    app.connect_startup(startup);
    // A logout asks first (`query-end`, through the session manager or the portal): quit as
    // File > Exit does, and the closing window holds the logout up until the state is saved
    // (D47). `register-session` is on by itself from GTK 4.20.
    app.set_register_session(true);
    app.connect_query_end(|_| {
        LOGOUT.with(|l| l.set(true));
        quit_app();
    });
    watch_quit_signals(quit_app);
    app.connect_activate(move |app| {
        if locked() {
            // another start, or the desktop's launcher: the PIN first (D69). (The active window
            // may be the hidden main one: GTK names it even unmapped.)
            ask_unlock(false);
        } else if let Some(w) = app.active_window() {
            w.present();
        } else if !WINDOW_COMING.with(|c| c.replace(true)) {
            let a = app.clone();
            create_profile(app, move || match remote {
                true => {
                    let b = a.clone();
                    crate::remote::connect(&a, move |session| build(&b, Some(session)));
                }
                false => build(&a, None),
            });
        }
    });
    app.connect_command_line(|app, cmdline| {
        // the autostart entry's "Start minimized"; a second start's switch is not for us
        if app.active_window().is_none() && cmdline.arguments().iter().any(|a| a.to_str() == Some(MINIMIZED))
        {
            START_MINIMIZED.with(|m| m.set(true));
        }
        // µTorrent's "Activate the program window": off, a running window stays where it is
        // for torrents (their Add New Torrent dialog still opens)
        // `--profile NAME` chose this instance; its name is never a torrent
        let args: Vec<String> =
            cmdline.arguments().iter().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
        let args = profile::split_args(&args).map_or(args, |(_, rest)| rest);
        let torrents = args.iter().any(|a| !a.starts_with("--"));
        // `--reset-lock`, for a forgotten PIN (D69): the running window asks; a first start
        // asks before its window is built
        let running = with_app(|_| ()).is_some();
        let reset = ui_lock::reset_requested(&args);
        if reset && !running {
            RESET_LOCK.with(|r| r.set(true));
        }
        // locked, the torrents wait for the PIN, which is asked for at once
        let stay = !locked()
            && app.active_window().is_some()
            && torrents
            && with_app(|a| !GuiOptions::load(&a.prefs, &a.save_path).activate_on_add).unwrap_or(false);
        if reset && running {
            reset_lock_running(app);
        } else if !stay {
            app.activate();
        }
        let mut files = Vec::new();
        for arg in &args {
            if arg.starts_with("--") {
                continue;
            }
            if arg.starts_with("magnet:") || arg.starts_with("http://") || arg.starts_with("https://") {
                open(Source::Link(arg.clone()));
            } else {
                // relative to the directory of the process that was started
                if let Some(path) = cmdline.create_file_for_arg(arg).path() {
                    files.push(path);
                }
            }
        }
        if !files.is_empty() {
            open(Source::Files(files));
        }
        glib::ExitCode::SUCCESS
    });
    let code = app.run();
    // the search helper (D51) never outlives the program
    rookparcel_frontend::search::helper::shutdown();
    // the tray goes while the toolkit is still there, not with the thread's locals at exit; so
    // does what the lock held (D69)
    TRAY.with(|t| t.borrow_mut().take());
    drop(LOCK.with(RefCell::take));
    // Auto Shutdown's Shut Down, once the session has saved its state and stopped
    if let Some(Err(e)) = shutdown::take_after_exit().map(shutdown::perform) {
        eprintln!("{e}");
    }
    // Import Backup's Replace this profile (D109): the new process waits for this one to end
    if RESTART.with(Cell::get) {
        let mut args = profile::current().args();
        args.push(AFTER_RESTORE.to_owned());
        match program() {
            Some(p) => {
                if let Err(e) = std::process::Command::new(p).args(args).spawn() {
                    eprintln!("{}", tr!(ErrStartRookparcel, error = e));
                }
            }
            None => eprintln!("the program's path is not known"),
        }
    }
    ExitCode::from(u8::from(code))
}

/// Takes `--after-restore` (D109) out of the arguments; whether it was there.
fn take_after_restore(args: &mut Vec<String>) -> bool {
    let before = args.len();
    args.retain(|a| a != AFTER_RESTORE);
    args.len() != before
}

/// After Replace this profile (D109, `--after-restore`): the old process is quitting. Waits up to
/// a minute for it to let go of the library (then takes it, so no other start gets it first),
/// and of its name on the session bus, so this start is not handed to it. Whether it still has
/// the name then.
fn wait_after_restore(id: &str) -> bool {
    use rookparcel_core::util::lockfile;
    use std::time::{Duration, Instant};
    let deadline = Instant::now() + Duration::from_secs(60);
    let pause = || std::thread::sleep(Duration::from_millis(200));
    let data = paths::data_dir();
    while lockfile::is_held(&data.join(lockfile::FILE_NAME)) && Instant::now() < deadline {
        pause();
    }
    // a lock still held is `build`'s message
    let _ = lock_library(&data);
    let Ok(bus) = gio::bus_get_sync(gio::BusType::Session, None::<&gio::Cancellable>) else { return false };
    let owned = || {
        bus.call_sync(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
            "NameHasOwner",
            Some(&(id,).to_variant()),
            Some(glib::VariantTy::new("(b)").expect("a type")),
            gio::DBusCallFlags::NONE,
            1000,
            None::<&gio::Cancellable>,
        )
        .ok()
        .and_then(|v| v.get::<(bool,)>())
        .is_some_and(|(b,)| b)
    };
    while owned() && Instant::now() < deadline {
        pause();
    }
    owned()
}

/// [`backup::wizard::after_start`] for this profile, with its library's lock held and before
/// anything reads its files: a staged Replace this profile goes in (D109). Its Logger line waits
/// in [`RESTORED`]; `Err` is the message to show before quitting.
fn apply_restore() -> Result<(), String> {
    match rookparcel_frontend::backup::wizard::after_start(&backup::this_layout()) {
        None => Ok(()),
        Some(Ok(text)) => {
            RESTORED.with(|r| *r.borrow_mut() = Some(text));
            Ok(())
        }
        Some(Err(text)) => Err(text),
    }
}

/// This executable, or the AppImage file.
fn program() -> Option<PathBuf> {
    std::env::var_os("APPIMAGE").map(PathBuf::from).or_else(|| std::env::current_exe().ok())
}

/// Shows `text` in a window of its own and ends: a message for a start that cannot go on before
/// the application has a window (a bad `--profile`).
fn say_and_quit(text: String) -> ExitCode {
    let app = gtk::Application::builder().flags(gio::ApplicationFlags::NON_UNIQUE).build();
    app.connect_activate(move |app| {
        let hold = app.hold();
        let d = gtk::AlertDialog::builder().message(text.as_str()).modal(true).build();
        d.choose(None::<&gtk::Window>, None::<&gio::Cancellable>, move |_| drop(hold));
    });
    // GTK must not read our arguments as its own
    app.run_with_args::<&str>(&[]);
    ExitCode::from(2)
}

/// Runs `then` when this process's profile has its folders: at once for the default profile
/// and an existing named one; after a yes for a named one that has none yet, made then (a
/// mistyped name should not start an empty client, D42). A no ends the application.
fn create_profile(app: &gtk::Application, then: impl FnOnce() + 'static) {
    let Some(name) = profile::current().name.clone() else { return then() };
    let (config, data) = (paths::config_dir(), paths::data_dir());
    if config.exists() || data.exists() {
        return then();
    }
    let hold = app.hold();
    let d = gtk::AlertDialog::builder()
        .message(tr!(ProfileCreate, name, folder = config.display()))
        .buttons([tr!(BtnCancel), tr!(BtnOk)])
        .cancel_button(0)
        .default_button(1)
        .modal(true)
        .build();
    d.choose(None::<&gtk::Window>, None::<&gio::Cancellable>, move |r| {
        let made = r == Ok(1)
            && [&config, &data].iter().all(|d| {
                match rookparcel_core::util::private_file::create_dir_all(d) {
                    Ok(()) => true,
                    Err(e) => {
                        eprintln!("cannot create {}: {e}", d.display());
                        false
                    }
                }
            });
        if made {
            then();
        }
        drop(hold);
    });
}

/// The few style rules the window needs: the Done column's taller bar with its text on it,
/// and lower buttons and fields. The theme's push button is about 34 px high, far above the
/// Win32 and Mac ones (14 dialog units, about 23 px); these rules bring buttons, entries and
/// drop-downs to about 28 px, level with each other in a row. `.text-button` is the class GTK
/// itself gives a button that holds only a label, so column headers, the spin buttons' arrows
/// and the window controls keep the theme's size.
const CSS: &str = "
progressbar.pa-done, progressbar.pa-done > trough { min-width: 16px; }
progressbar.pa-done > trough, progressbar.pa-done > trough > progress { min-height: 16px; }
.pa-done-text { font-size: smaller; }
button.pa-expander { min-width: 16px; min-height: 16px; padding: 0; }
button.pa-row-button { min-width: 16px; min-height: 16px; padding: 1px; margin: -2px 0; }
button.text-button { min-height: 18px; padding-top: 3px; padding-bottom: 3px; }
.toolbar > button { min-height: 16px; min-width: 16px; padding: 4px 6px; }
entry, spinbutton { min-height: 26px; }
dropdown > button, menubutton > button { min-height: 18px; padding-top: 3px; padding-bottom: 3px; }
";

/// The alternate row shading (`ui.alternate_rows`): the odd rows that [`crate::table::stripe`]
/// marks, a 16th of the text colour over the background as the Win32 lists' window colour at
/// 15/16. A selected or hovered row keeps the theme's colour.
const STRIPES: &str = "
row.pa-alt:not(:selected):not(:hover) { background-color: alpha(currentColor, 0.0625); }
";

thread_local! {
    /// [`STRIPES`], on the display while the preference is on.
    static STRIPES_CSS: gtk::CssProvider = {
        let css = gtk::CssProvider::new();
        css.load_from_string(STRIPES);
        css
    };
}

/// Shades every other row of the lists, or stops.
fn set_alternate_rows(on: bool) {
    let Some(display) = gtk::gdk::Display::default() else { return };
    STRIPES_CSS.with(|css| {
        // removed first, so that a second call does not add it twice
        gtk::style_context_remove_provider_for_display(&display, css);
        if on {
            gtk::style_context_add_provider_for_display(
                &display,
                css,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        }
    });
}

/// The menu bar and the application-wide actions and shortcuts.
fn startup(app: &gtk::Application) {
    // GTK takes its direction from gettext's locale, which we do not use: an Arabic, Hebrew
    // or Persian table mirrors every window
    if lang::right_to_left() {
        gtk::Widget::set_default_direction(gtk::TextDirection::Rtl);
    }
    // the icon pack (D91) before any icon is made: packs live in the default profile's folder,
    // so one is installed once for every profile; the choice is this profile's (a remote
    // window's too, as the language is). What went wrong waits for the Logger
    icon_pack::set_root(&paths::config_dir_of(None));
    let prefs = Prefs::load(paths::config_dir().join("rookparcel.ini"));
    icon_pack::select(prefs.get("ui.icon_pack").unwrap_or_default());
    let css = gtk::CssProvider::new();
    css.load_from_string(CSS);
    if let Some(display) = gtk::gdk::Display::default() {
        gtk::style_context_add_provider_for_display(&display, &css, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
        crate::icons::setup(&display);
    }
    // a test aid: the windows drawn into PNGs and their texts listed (`ROOKPARCEL_SNAPSHOTS`)
    crate::snapshots::start();
    let quit = action("quit", None);
    quit.connect_activate(|_, _| quit_app());
    app.add_action(&quit);
    let remote = action("connect-remote", None);
    let a = app.downgrade();
    remote.connect_activate(move |_, _| {
        if let Some(w) = a.upgrade().and_then(|a| a.active_window()) {
            crate::remote::start_remote_window(&w);
        }
    });
    app.add_action(&remote);
    // File > Profiles: the items name a profile ("" the default one); this one's is checked
    let current = profile::current().name.clone().unwrap_or_default();
    let switch = stateful_action("profile", Some(glib::VariantTy::STRING), &current.to_variant());
    switch.connect_activate(|_, v| {
        let name = v.and_then(|v| v.str()).unwrap_or_default();
        if Some(name) != profile::current().name.as_deref().or(Some("")) {
            start_profile((!name.is_empty()).then_some(name));
        }
    });
    app.add_action(&switch);
    let actions: [(&str, fn()); 3] = [
        ("profile-new", new_profile),
        ("profile-shortcut", profile_shortcut),
        ("profile-folder", profile_folder),
    ];
    for (name, f) in actions {
        let a = action(name, None);
        a.connect_activate(move |_, _| f());
        // a menu item is for a named profile's entry (the default one has the package's)
        if name == "profile-shortcut" {
            a.set_enabled(crate::integration::AVAILABLE && !profile::current().is_default());
        }
        app.add_action(&a);
    }
    set_keys(app, APP_KEYS, true);
    list_keys(app, true);

    let menubar = gio::Menu::new();
    let file = gio::Menu::new();
    item(&file, tr!(MenuAddTorrent), "win.add");
    item(&file, tr!(MenuAddUrl), "win.add-url");
    item(&file, tr!(MenuCreate), "win.create");
    // a remote window's server would not have the other client's files and folders, nor this
    // profile's (D109)
    if !crate::remote::requested() {
        let import_section = gio::Menu::new();
        import_section.append_submenu(Some(&gtk_mnemonic(tr!(MenuBackup))), &backup_menu());
        file.append_section(None, &import_section);
    }
    let remote_section = gio::Menu::new();
    // File > Profiles (D42)
    let profiles = gio::Menu::new();
    fill_profiles(&profiles);
    PROFILES_MENU.with(|m| *m.borrow_mut() = Some(profiles.clone()));
    remote_section.append_submenu(Some(&gtk_mnemonic(tr!(MenuProfiles))), &profiles);
    item(&remote_section, tr!(MenuConnectRemote), "app.connect-remote");
    file.append_section(None, &remote_section);
    let quit_section = gio::Menu::new();
    // Lock Rookparcel (D69) is not there while the lock is off (D71): `pin_changed` disables
    // its action then, which hides the item
    let lock = gio::MenuItem::new(Some(&gtk_mnemonic(tr!(MenuLock))), Some("win.lock"));
    lock.set_attribute_value("hidden-when", Some(&"action-disabled".to_variant()));
    quit_section.append_item(&lock);
    item(&quit_section, tr!(MenuExit), "app.quit");
    file.append_section(None, &quit_section);
    menubar.append_submenu(Some(&gtk_mnemonic(tr!(MenuFile))), &file);
    // Options > Columns: the list header's menu, filled with the window's actions (`add_actions`)
    let columns = gio::Menu::new();
    COLUMNS_MENU.with(|m| *m.borrow_mut() = Some(columns.clone()));
    menubar.append_submenu(Some(&gtk_mnemonic(tr!(MenuOptions))), &options_menu(&columns));
    let help = gio::Menu::new();
    let web = gio::Menu::new();
    item(&web, tr!(MenuWebsite), "win.website");
    if updates_here() {
        item(&web, tr!(MenuCheckUpdates), "win.check-updates");
    }
    item(&web, tr!(MenuStatistics), "win.statistics");
    item(&web, tr!(MenuWhatsNew), "win.whats-new");
    item(&web, tr!(MenuDonate), "win.donate");
    help.append_section(None, &web);
    let about = gio::Menu::new();
    item(&about, tr!(MenuAbout), "win.about");
    item(&about, tr!(MenuNotices), "win.notices");
    help.append_section(None, &about);
    menubar.append_submenu(Some(&gtk_mnemonic(tr!(MenuHelp))), &help);
    app.set_menubar(Some(&menubar));
}

/// File > Export/Import (D109): Export Backup and Import Backup, then the other clients' imports.
fn backup_menu() -> gio::Menu {
    let menu = gio::Menu::new();
    let backups = gio::Menu::new();
    item(&backups, tr!(MenuExportBackup), "win.export-backup");
    item(&backups, tr!(MenuImportBackup), "win.import-backup");
    menu.append_section(None, &backups);
    let clients = gio::Menu::new();
    for client in Client::ALL {
        item(&clients, client.menu_text(), &format!("win.import-{}", client.id()));
    }
    menu.append_section(None, &clients);
    menu
}

thread_local! {
    /// Options > Auto Shutdown's last section: empty, or the torrent chosen in When This
    /// Download Completes.
    static TORRENT_SHUTDOWN: gio::Menu = gio::Menu::new();
    /// The text it shows.
    static TORRENT_SHUTDOWN_TEXT: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// The menu bar's Options: Preferences, Setup Guide and RSS, then Columns (`columns`, the list
/// header's menu), then Auto Shutdown.
fn options_menu(columns: &gio::Menu) -> gio::Menu {
    let options = gio::Menu::new();
    item(&options, tr!(MenuPreferences), "win.preferences");
    item(&options, tr!(MenuSetupGuide), "win.setup-guide");
    item(&options, tr!(MenuRss), "win.rss");
    let columns_section = gio::Menu::new();
    columns_section.append_submenu(Some(&gtk_mnemonic(tr!(MenuColumns))), columns);
    options.append_section(None, &columns_section);
    // Disabled | the client | the computer
    let auto = gio::Menu::new();
    let mut section = gio::Menu::new();
    for (i, &m) in AutoMode::MENU.iter().enumerate() {
        item(&section, AutoMode::label(m), &format!("win.auto-shutdown-{i}"));
        if i == 0 || i == 2 || i == AutoMode::MENU.len() - 1 {
            auto.append_section(None, &section);
            section = gio::Menu::new();
        }
    }
    let auto_section = gio::Menu::new();
    // the torrent chosen in the torrent menu (D116), filled by `update_auto_shutdown_menu`
    TORRENT_SHUTDOWN.with(|m| auto.append_section(None, m));
    auto_section.append_submenu(Some(&gtk_mnemonic(tr!(MenuAutoShutdown))), &auto);
    options.append_section(None, &auto_section);
    options
}

/// The torrent list's column check items (`win.column-<key>`, made by `add_actions`), in
/// `columns`' order: the header's right-click menu and Options > Columns.
fn fill_columns(menu: &gio::Menu, columns: impl IntoIterator<Item = Column>) {
    menu.remove_all();
    for column in columns {
        menu.append(Some(column.title()), Some(&format!("win.{}", column_action(column))));
    }
}

/// The window action that shows or hides `column`.
fn column_action(column: Column) -> String {
    format!("column-{}", column.key())
}

static APP_KEYS: &[Keys] = &[
    ("win.add", &["<Control>o"]),
    ("win.add-url", &["<Control>u"]),
    ("win.create", &["<Control>n"]),
    ("win.find", &["<Control>f"]),
    ("win.preferences", &["<Control>p"]),
    ("win.setup-guide", &["<Control>g"]),
    // as the Win32 GUI's; Enter for Properties is the torrent list's own (`build`)
    ("win.start", &["<Control>s"]),
    ("win.stop", &["<Control>t"]),
    ("win.pause", &["<Control><Shift>p"]),
    // File > Lock Rookparcel (D69)
    ("win.lock", &[LOCK_KEY]),
    ("app.quit", &["<Control>q"]),
];

/// The torrent list's shortcuts whose keys also edit text. Application shortcuts run before
/// the focused widget sees the key, so they are taken off while the search box has the focus
/// (Delete and Ctrl+A then edit its text) and put back when it loses it.
static LIST_KEYS: [Keys; 3] = [
    ("win.remove", &["Delete"]),
    ("win.remove-data", &["<Shift>Delete"]),
    ("win.select-all", &["<Control>a"]),
];

/// The [`LIST_KEYS`] that remove torrents: off while the category list has the focus, whose
/// Delete deletes the selected tag (D76).
static REMOVE_KEYS: &[Keys] = LIST_KEYS.split_at(2).0;

/// An action and its shortcuts.
type Keys = (&'static str, &'static [&'static str]);

fn list_keys(app: &gtk::Application, on: bool) {
    set_keys(app, &LIST_KEYS, on);
}

fn set_keys(app: &gtk::Application, keys: &[Keys], on: bool) {
    for &(action, accels) in keys {
        app.set_accels_for_action(action, if on { accels } else { &[] });
    }
}

/// Takes the [`LIST_KEYS`] off while `entry` has the focus.
fn list_keys_off_in(app: &gtk::Application, entry: &impl IsA<gtk::Widget>) {
    keys_off_in(app, entry, &LIST_KEYS);
}

/// Takes `keys` off while `widget` or a widget in it has the focus.
fn keys_off_in(app: &gtk::Application, widget: &impl IsA<gtk::Widget>, keys: &'static [Keys]) {
    let focus = gtk::EventControllerFocus::new();
    let a = app.downgrade();
    focus.connect_enter(move |_| {
        if let Some(app) = a.upgrade() {
            set_keys(&app, keys, false);
        }
    });
    let a = app.downgrade();
    focus.connect_leave(move |_| {
        if let Some(app) = a.upgrade() {
            set_keys(&app, keys, true);
        }
    });
    widget.add_controller(focus);
}

/// Opens (`Some(true)`), closes (`Some(false)`) or toggles (`None`) the Files tab's folder in
/// `row` (D62), splicing the rows below it; true when the rows changed.
fn expand_file_folder(row: usize, to: Option<bool>) -> bool {
    let Some((old, changed, new)) = with_app(|a| {
        let old = a.detail.rows(Tab::Files);
        let changed = a.detail.set_file_folder_expanded(row, to);
        (old, changed, a.detail.rows(Tab::Files))
    }) else {
        return false;
    };
    if changed {
        if let Some(ui) = ui() {
            ui.details.files_spliced(row, old, new);
        }
    }
    changed
}

/// Shows the Files tab as the folder tree (`true`) or 2.2.1's plain list (D62), from
/// `win.files-tree` (View ▾ or the right-click menu); the choice is kept as [`FILES_TREE_KEY`].
fn set_files_tree(tree: bool) {
    let changed = with_app(|a| {
        let changed = a.detail.set_files_tree(tree);
        if changed {
            a.prefs.set_bool(FILES_TREE_KEY, tree);
        }
        changed
    });
    if changed == Some(true) {
        show_files_tree(tree);
    }
}

/// The Files tab's rows and the menus' check mark follow the view.
fn show_files_tree(tree: bool) {
    if let Some(a) = with_app(|a| a.window.lookup_action("files-tree")).flatten() {
        a.change_state(&tree.to_variant());
    }
    if let Some(ui) = ui() {
        ui.details.files_view_changed();
    }
}

/// Turns the Files tab's piece bars on or off (D84, `win.files-piece-bars`); the choice is kept
/// as [`FILES_PIECE_BARS_KEY`]. Turned on, the pieces are asked for at once.
fn set_files_piece_bars(on: bool) {
    let changed = with_app(|a| {
        let changed = a.detail.set_piece_bars(on);
        if changed {
            a.prefs.set_bool(FILES_PIECE_BARS_KEY, on);
        }
        changed
    });
    if changed == Some(true) {
        show_files_piece_bars(on);
        if on {
            request_detail();
        }
    }
}

/// Shows or hides the Peers tab's Port column (issue #18, `win.peers-port`, kept as
/// [`PEERS_PORT_KEY`]) or Peer dl. column (issue #17, `win.peers-dl`, [`PEERS_DL_KEY`]). Turned
/// off while the tab was sorted by it, the engine's order comes back and the kept sort goes.
fn set_peers_column(dl: bool, on: bool) {
    let Some(ui) = ui() else { return };
    let selected = ui.details.selected_list_rows(Tab::Peers);
    let changed = with_app(|a| {
        let keys = a.detail.row_keys(Tab::Peers, &selected);
        let before = a.detail.sort_of(Tab::Peers);
        let changed = if dl { a.detail.set_peer_dl_column(on) } else { a.detail.set_peer_port_column(on) };
        if !changed {
            return None;
        }
        a.prefs.set_bool(if dl { PEERS_DL_KEY } else { PEERS_PORT_KEY }, on);
        let sort = a.detail.sort_of(Tab::Peers);
        if sort == before {
            return Some(None);
        }
        // the sort by port went: the engine's order, the selection on the same peers
        if let Some(key) = sort_key(Tab::Peers) {
            match file_sort_pref(sort) {
                Some(v) => a.prefs.set(key, v),
                None => a.prefs.remove(key),
            }
        }
        Some(Some((sort, a.detail.rows_of_keys(Tab::Peers, &keys))))
    })
    .flatten();
    let Some(moved) = changed else { return };
    if dl {
        show_peers_dl(on);
    } else {
        show_peers_port(on);
    }
    if let Some((sort, rows)) = moved {
        // outside `with_app`: the headers signal their sort again (and change nothing)
        ui.details.show_list_sort(Tab::Peers, sort);
        ui.details.list_reordered(Tab::Peers, &rows, None);
    }
}

/// The Peers menu's check mark and the Port column follow the option.
fn show_peers_port(on: bool) {
    if let Some(a) = with_app(|a| a.window.lookup_action("peers-port")).flatten() {
        a.change_state(&on.to_variant());
    }
    if let Some(ui) = ui() {
        ui.details.peers_port_changed(on);
    }
}

/// The Peers menu's Show Peer Download Speed check mark and the column follow the option.
fn show_peers_dl(on: bool) {
    if let Some(a) = with_app(|a| a.window.lookup_action("peers-dl")).flatten() {
        a.change_state(&on.to_variant());
    }
    if let Some(ui) = ui() {
        ui.details.peers_dl_changed(on);
    }
}

/// The Files menu's check mark and the piece bars' column follow the option.
fn show_files_piece_bars(on: bool) {
    if let Some(a) = with_app(|a| a.window.lookup_action("files-piece-bars")).flatten() {
        a.change_state(&on.to_variant());
    }
    if let Some(ui) = ui() {
        ui.details.files_piece_bars_changed(on);
    }
}

/// The window action of the check item that shows or hides model column `col` of `tab`'s table
/// (issue #24). The Peers tab's Port and Peer dl. columns and the Files tab's piece bars keep
/// their own actions ([`detail_column_menu_action`]).
fn detail_column_action(tab: Tab, col: usize) -> String {
    format!("dcol-{}-{col}", tab.index())
}

/// The action a column's check item in the header menu of `tab`'s table runs, with its `win.`.
fn detail_column_menu_action(tab: Tab, col: usize) -> String {
    match Detail::column_uses_own_pref(tab, col) {
        Some(PEERS_PORT_KEY) => "win.peers-port".to_owned(),
        Some(PEERS_DL_KEY) => "win.peers-dl".to_owned(),
        Some(_) => "win.files-piece-bars".to_owned(),
        None => format!("win.{}", detail_column_action(tab, col)),
    }
}

/// The right-click menu of a detail tab's headers (issue #24): every column of the table, in the
/// order the tab starts with, as a check item (checked = shown).
fn detail_columns_menu(tab: Tab) -> gio::Menu {
    let menu = gio::Menu::new();
    let defs = column_defs(tab, true);
    for col in default_column_order(tab, true) {
        menu.append(
            Some(&lang::text(defs[col].0).replace('_', "__")),
            Some(&detail_column_menu_action(tab, col)),
        );
    }
    menu
}

/// Shows or hides column `col` of `tab`'s table from its header menu (issue #24); kept as
/// [`hidden_key`]'s list. Hidden while the tab was sorted by it, the rows' own order comes back
/// (and the kept sort goes), the selection staying on the same rows.
fn set_detail_column(tab: Tab, col: usize, on: bool) {
    let Some(ui) = ui() else { return };
    let (list_rows, file_rows) = (ui.details.selected_list_rows(tab), ui.details.selected_files());
    let (list_focus, file_focus) = (ui.details.focused_list_row(tab), ui.details.focused_file());
    let moved = with_app(|a| {
        let keys = a.detail.row_keys(tab, &list_rows);
        let focus_keys = list_focus.map(|f| a.detail.row_keys(tab, &[f]));
        let marks = a.detail.file_marks(&file_rows);
        let focus_marks = file_focus.map(|f| a.detail.file_marks(&[f]));
        let before = a.detail.sort_of(tab);
        if !a.detail.set_column_shown(tab, col, on) {
            return None;
        }
        if let Some(key) = hidden_key(tab) {
            match a.detail.hidden_pref(tab) {
                Some(v) => a.prefs.set(key, v),
                None => a.prefs.remove(key),
            }
        }
        let sort = a.detail.sort_of(tab);
        if sort == before {
            return Some(None);
        }
        if let Some(key) = sort_key(tab) {
            match file_sort_pref(sort) {
                Some(v) => a.prefs.set(key, v),
                None => a.prefs.remove(key),
            }
        }
        let (rows, show) = if tab == Tab::Files {
            let rows = a.detail.file_rows_of(&marks);
            let focus = focus_marks.and_then(|m| a.detail.file_rows_of(&m).first().copied());
            (rows, focus)
        } else {
            let rows = a.detail.rows_of_keys(tab, &keys);
            (rows, focus_keys.and_then(|k| a.detail.rows_of_keys(tab, &k).first().copied()))
        };
        let show = match show {
            Some(f) => Some((f, true)),
            None => rows.first().map(|&r| (r, false)),
        };
        Some(Some((sort, rows, show)))
    })
    .flatten();
    let Some(moved) = moved else { return };
    sync_detail_columns();
    if let Some((sort, rows, show)) = moved {
        // outside `with_app`: the headers signal their sort again (and change nothing)
        if tab == Tab::Files {
            ui.details.show_files_sort(sort);
            ui.details.files_reordered(&rows, show);
        } else {
            ui.details.show_list_sort(tab, sort);
            ui.details.list_reordered(tab, &rows, show);
        }
    }
}

/// The detail tables' columns and the check items of their header menus follow the state:
/// shown or hidden as `Detail::column_shown` says.
fn sync_detail_columns() {
    let Some(ui) = ui() else { return };
    let Some(window) = with_app(|a| a.window.clone()) else { return };
    let shown = with_app(|a| {
        let mut out = Vec::new();
        for tab in Tab::ALL.into_iter().filter(|&t| configurable(t)) {
            for col in 0..column_defs(tab, true).len() {
                out.push((tab, col, a.detail.column_shown(tab, col)));
            }
        }
        out
    })
    .unwrap_or_default();
    for (tab, col, on) in shown {
        ui.details.column_shown_changed(tab, col, on);
        if Detail::column_uses_own_pref(tab, col).is_none() {
            if let Some(a) = window.lookup_action(&detail_column_action(tab, col)) {
                a.change_state(&on.to_variant());
            }
        }
    }
}

/// The columns of a detail tab's table were dragged into `order` (all of them, left to right):
/// kept as [`order_key`] (issue #24).
fn detail_columns_dragged(tab: Tab, order: &[usize]) {
    with_app(|a| {
        let Some(key) = order_key(tab) else { return };
        let shown: Vec<usize> = order.iter().copied().filter(|&c| a.detail.column_shown(tab, c)).collect();
        match column_order_pref_of(tab, &shown, a.prefs.get(key)) {
            Some(v) => a.prefs.set(key, v),
            None => a.prefs.remove(key),
        }
    });
}

/// The Files tab's filter box got `text` (D50): the rows it lets through, the count beside it.
fn set_file_filter(text: &str) {
    if with_app(|a| a.detail.set_file_filter(text)) == Some(true) {
        if let Some(ui) = ui() {
            ui.details.files_filter_changed();
        }
    }
}

/// The Files tab's headers show `header` now (D78): a click on one sorts the rows as the Win32
/// header does ([`files_header_changed`]: the column's natural direction, reversed, then the
/// torrent's order), kept as [`FILES_SORT_KEY`]; the headers show the new sort and the selection
/// stays on the same files, the focused one (or the first selected) in view.
fn files_sort_changed(header: Option<FileSort>) {
    let Some(ui) = ui() else { return };
    let (selected, focused) = (ui.details.selected_files(), ui.details.focused_file());
    let Some(Some((sort, rows, show))) = with_app(|a| {
        let marks = a.detail.file_marks(&selected);
        let focus_marks = focused.map(|f| a.detail.file_marks(&[f]));
        let sort = files_header_changed(&mut a.detail, header)?;
        match file_sort_pref(sort) {
            Some(v) => a.prefs.set(FILES_SORT_KEY, v),
            None => a.prefs.remove(FILES_SORT_KEY),
        }
        let rows = a.detail.file_rows_of(&marks);
        let show = match focus_marks.and_then(|m| a.detail.file_rows_of(&m).first().copied()) {
            Some(f) => Some((f, true)),
            None => rows.first().map(|&r| (r, false)),
        };
        Some((sort, rows, show))
    }) else {
        return;
    };
    // outside `with_app`: this signals again (and changes nothing), and the cells read the state
    ui.details.show_files_sort(sort);
    ui.details.files_reordered(&rows, show);
}

/// The Trackers or the Peers tab's headers show `header` now (D78): as [`files_sort_changed`],
/// through [`header_changed`] (the column's natural direction, reversed, then the engine's
/// order), kept under [`sort_key`]; the selection stays on the same trackers or peers
/// ([`Detail::row_keys`]), the focused one (or the first selected) in view.
fn list_sort_changed(tab: Tab, header: Option<FileSort>) {
    let Some(ui) = ui() else { return };
    let (selected, focused) = (ui.details.selected_list_rows(tab), ui.details.focused_list_row(tab));
    let Some(Some((sort, rows, show))) = with_app(|a| {
        let keys = a.detail.row_keys(tab, &selected);
        let focus_key = focused.map(|f| a.detail.row_keys(tab, &[f]));
        let sort = header_changed(&mut a.detail, tab, header)?;
        if let Some(key) = sort_key(tab) {
            match file_sort_pref(sort) {
                Some(v) => a.prefs.set(key, v),
                None => a.prefs.remove(key),
            }
        }
        let rows = a.detail.rows_of_keys(tab, &keys);
        let show = match focus_key.and_then(|k| a.detail.rows_of_keys(tab, &k).first().copied()) {
            Some(f) => Some((f, true)),
            None => rows.first().map(|&r| (r, false)),
        };
        Some((sort, rows, show))
    }) else {
        return;
    };
    // outside `with_app`: this signals again (and changes nothing), and the cells read the state
    ui.details.show_list_sort(tab, sort);
    ui.details.list_reordered(tab, &rows, show);
}

/// What the Trackers or the Peers tab's selected rows show, while the tab has a sort and a
/// selection (shown or not: an update for a hidden tab re-sorts it too): the selection
/// follows them (D78).
fn sorted_list_keys(a: &App, tab: Tab) -> Option<Vec<String>> {
    a.detail.sort_of(tab)?;
    let ui = ui()?;
    let selected = ui.details.selected_list_rows(tab);
    if selected.is_empty() {
        return None;
    }
    Some(a.detail.row_keys(tab, &selected))
}

/// What the Files tab's selected rows show, to select them again once the rows moved.
fn files_marks(a: &App) -> FileMarks {
    let selected = ui().map(|ui| ui.details.selected_files()).unwrap_or_default();
    a.detail.file_marks(&selected)
}

thread_local! {
    /// File > Profiles' submenu, filled again after New Profile.
    static PROFILES_MENU: RefCell<Option<gio::Menu>> = const { RefCell::new(None) };
    /// Options > Columns' submenu, which is the list header's menu too.
    static COLUMNS_MENU: RefCell<Option<gio::Menu>> = const { RefCell::new(None) };
}

/// Fills File > Profiles (D42): the default profile and the named ones, then New Profile,
/// Create Shortcut (a named profile's menu item) and Open Profile Folder.
fn fill_profiles(menu: &gio::Menu) {
    menu.remove_all();
    let list = gio::Menu::new();
    for (name, _) in profile::menu(&paths::config_root()) {
        let text = name.clone().unwrap_or_else(|| lang::plain(tr!(MenuProfileDefault)));
        let i = gio::MenuItem::new(Some(&text), None);
        i.set_action_and_target_value(Some("app.profile"), Some(&name.unwrap_or_default().to_variant()));
        list.append_item(&i);
    }
    menu.append_section(None, &list);
    let more = gio::Menu::new();
    item(&more, tr!(MenuProfileNew), "app.profile-new");
    item(&more, tr!(MenuProfileShortcut), "app.profile-shortcut");
    item(&more, tr!(MenuProfileFolder), "app.profile-folder");
    menu.append_section(None, &more);
}

/// Starts another Rookparcel in profile `name` (`None`: the default one): this executable, or the
/// AppImage file; a running one of that profile comes to the front instead.
fn start_profile(name: Option<&str>) {
    let started = match program() {
        Some(p) => std::process::Command::new(p).args(profile::args_for(name)).spawn(),
        None => Err(std::io::Error::other("the program's path is not known")),
    };
    match started {
        // reaped when it ends, so it leaves no zombie behind
        Ok(mut child) => drop(std::thread::spawn(move || child.wait())),
        Err(e) => error(&tr!(ErrStartRookparcel, error = e), ""),
    }
}

/// File > Profiles > New Profile: asks a name, makes its folders and starts it.
fn new_profile() {
    input(tr!(ProfileNewTitle), tr!(ProfileNewPrompt), "", |text| {
        if text.is_empty() {
            return;
        }
        match profile::validate(&text) {
            Err(e) => error(&tr!(ProfileBadName, name = e.given()), ""),
            Ok(n) if n == profile::DEFAULT_NAME => start_profile(None),
            Ok(n) => {
                let dirs = [paths::config_dir_of(Some(&n)), paths::data_dir_of(Some(&n))];
                match dirs.iter().try_for_each(|d| rookparcel_core::util::private_file::create_dir_all(d)) {
                    Ok(()) => {
                        PROFILES_MENU.with(|m| m.borrow().as_ref().map(fill_profiles));
                        start_profile(Some(&n));
                    }
                    Err(e) => error(&tr!(ErrStartRookparcel, error = e), ""),
                }
            }
        }
    });
}

/// File > Profiles > Create Shortcut: the named profile's desktop entry joins the applications
/// menu.
fn profile_shortcut() {
    let label = profile::current().label();
    match crate::integration::show_profile_entry() {
        Ok(()) => info(&tr!(ProfileShortcutMenu, name = label)),
        Err(e) => error(&tr!(ErrDesktopIntegration, error = e), ""),
    }
}

/// File > Profiles > Open Profile Folder: this profile's settings folder.
fn profile_folder() {
    let Some(window) = with_app(|a| a.window.clone()) else { return };
    let launcher = gtk::FileLauncher::new(Some(&gio::File::for_path(paths::config_dir())));
    launcher.launch(Some(&window), None::<&gio::Cancellable>, |r| {
        if let Err(e) = r {
            eprintln!("cannot open the folder: {e}");
        }
    });
}

/// A menu item from a string table text (its `&` mnemonic as GTK's `_`).
fn item(menu: &gio::Menu, text: &str, action: &str) {
    menu.append(Some(&gtk_mnemonic(text)), Some(action));
}

/// What the torrent context menu shows besides its actions' states.
struct MenuState {
    labels: Vec<String>,
    /// Tags ▸'s tags, in order; item `i` is `win.tag-<i>` (D76).
    tags: Vec<String>,
    /// One finished torrent: "Open Containing Folder" names its own folder.
    single_done: bool,
    /// One torrent, held or marked by the fake download check: Why Suspicious? (D93).
    suspicious: bool,
    /// One unfinished torrent, or the one chosen: When This Download Completes ▸ (D116).
    when_done: bool,
}

/// The torrent context menu (right click on the list), as the Win32 client's.
fn torrent_menu(m: &MenuState) -> gio::Menu {
    let menu = gio::Menu::new();
    if m.suspicious {
        let why = gio::Menu::new();
        item(&why, tr!(MenuWhySuspicious), "win.why-suspicious");
        menu.append_section(None, &why);
    }
    let open = gio::Menu::new();
    item(&open, if m.single_done { tr!(MenuOpenFolder) } else { tr!(MenuOpenFolderMany) }, "win.open-folder");
    menu.append_section(None, &open);
    let run = gio::Menu::new();
    item(&run, tr!(MenuForceStart), "win.force-start");
    item(&run, tr!(MenuStart), "win.start");
    item(&run, tr!(MenuPause), "win.pause");
    item(&run, tr!(MenuStop), "win.stop");
    menu.append_section(None, &run);
    let queue = gio::Menu::new();
    item(&queue, tr!(MenuQueueUp), "win.queue-up");
    item(&queue, tr!(MenuQueueDown), "win.queue-down");
    item(&queue, tr!(MenuQueueTop), "win.queue-top");
    item(&queue, tr!(MenuQueueBottom), "win.queue-bottom");
    menu.append_section(None, &queue);
    let remove = gio::Menu::new();
    item(&remove, tr!(MenuRemove), "win.remove");
    let remove_and = gio::Menu::new();
    item(&remove_and, tr!(MenuDeleteData), "win.remove-data");
    remove.append_submenu(Some(&gtk_mnemonic(tr!(MenuRemoveAnd))), &remove_and);
    menu.append_section(None, &remove);
    let check = gio::Menu::new();
    item(&check, tr!(MenuRecheck), "win.recheck");
    item(&check, tr!(MenuUpdateTracker), "win.reannounce");
    menu.append_section(None, &check);
    let share = gio::Menu::new();
    item(&share, tr!(MenuCopyMagnet), "win.copy-magnet");
    item(&share, tr!(MenuExportTorrent), "win.export-torrent");
    menu.append_section(None, &share);
    let more = gio::Menu::new();
    let advanced = gio::Menu::new();
    item(&advanced, tr!(MenuSetLocation), "win.set-location");
    item(&advanced, tr!(MenuInitialSeeding), "win.super-seed");
    item(&advanced, tr!(MenuSequential), "win.sequential");
    item(&advanced, tr!(MenuFirstLast), "win.first-last");
    if m.when_done {
        // D116: Disabled | the actions
        let done = gio::Menu::new();
        let off = gio::Menu::new();
        item(&off, tr!(ShutdownDisabled), "win.when-done-0");
        done.append_section(None, &off);
        let on = gio::Menu::new();
        for (i, action) in Action::ALL.iter().enumerate() {
            item(&on, action.label(), &format!("win.when-done-{}", i + 1));
        }
        done.append_section(None, &on);
        advanced.append_submenu(Some(&gtk_mnemonic(tr!(MenuWhenDone))), &done);
    }
    more.append_submenu(Some(&gtk_mnemonic(tr!(MenuAdvanced))), &advanced);
    let bandwidth = gio::Menu::new();
    for (title, action) in [(tr!(MenuSetDownLimit), "win.dl-limit"), (tr!(MenuSetUpLimit), "win.ul-limit")] {
        let rates = gio::Menu::new();
        for kib in actions::LIMITS {
            let i = gio::MenuItem::new(Some(&actions::limit_text(kib)), None);
            i.set_action_and_target_value(Some(action), Some(&kib.to_variant()));
            rates.append_item(&i);
        }
        bandwidth.append_submenu(Some(&gtk_mnemonic(title)), &rates);
    }
    more.append_submenu(Some(&gtk_mnemonic(tr!(MenuBandwidth))), &bandwidth);
    let label = gio::Menu::new();
    let label_actions = gio::Menu::new();
    item(&label_actions, tr!(MenuNewLabel), "win.label-new");
    item(&label_actions, tr!(MenuRemoveLabel), "win.label-none");
    label.append_section(None, &label_actions);
    let names = gio::Menu::new();
    for l in &m.labels {
        // a label is the user's text: an underscore in it is not a mnemonic
        let i = gio::MenuItem::new(Some(&l.replace('_', "__")), None);
        i.set_action_and_target_value(Some("win.label"), Some(&l.to_variant()));
        names.append_item(&i);
    }
    label.append_section(None, &names);
    more.append_submenu(Some(&gtk_mnemonic(tr!(MenuLabel))), &label);
    more.append_submenu(Some(&gtk_mnemonic(tr!(MenuTags))), &tags_menu(&m.tags));
    menu.append_section(None, &more);
    let props = gio::Menu::new();
    item(&props, tr!(MenuProperties), "win.properties");
    menu.append_section(None, &props);
    menu
}

/// Torrent menu > Tags (D76), in Label's order: New Tag... and Remove All Tags, then a check
/// item per known tag (`win.tag-<i>`, its state set by [`menu_state`]).
fn tags_menu(tags: &[String]) -> gio::Menu {
    let menu = gio::Menu::new();
    let actions = gio::Menu::new();
    item(&actions, tr!(MenuNewTag), "win.tag-new");
    item(&actions, tr!(MenuRemoveAllTags), "win.tag-clear");
    menu.append_section(None, &actions);
    let names = gio::Menu::new();
    for (i, t) in tags.iter().enumerate() {
        // the user's text: neither its `&` nor its `_` is a mnemonic
        names.append(Some(&gtk_mnemonic(&tags::menu_text(t))), Some(&format!("win.tag-{i}")));
    }
    menu.append_section(None, &names);
    menu
}

/// The context menu for the selection: its texts, with the actions' check marks and greying set
/// to match (the label in common, the first torrent's limits, Initial Seeding for seeds only).
fn menu_state() -> Option<MenuState> {
    let ids = selected();
    let first = *ids.first()?;
    with_app(|a| {
        let label = a.list.extra(first).label;
        let label = ids.iter().all(|&id| a.list.extra(id).label == label).then(|| label.to_owned());
        let st = a.list.get(first);
        let kib = |b: u32| if b % 1024 == 0 { b / 1024 } else { u32::MAX };
        let (seeds, super_seeding) = super_seed_state(a, &ids);
        let moving = ids.iter().any(|&id| a.list.get(id).is_some_and(|s| s.moving_storage));
        let set = |name: &str, state: Option<glib::Variant>, enabled: bool| {
            if let Some(action) = a.window.lookup_action(name).and_downcast::<gio::SimpleAction>() {
                if let Some(state) = state {
                    action.set_state(&state);
                }
                action.set_enabled(enabled);
            }
        };
        // while the torrents differ, a label no item has
        set("label", Some(label.clone().unwrap_or_else(|| "\u{1}".into()).to_variant()), true);
        set("label-none", None, label.as_deref() != Some(""));
        set("dl-limit", Some(st.map_or(0, |s| kib(s.download_limit)).to_variant()), true);
        set("ul-limit", Some(st.map_or(0, |s| kib(s.upload_limit)).to_variant()), true);
        set("set-location", None, !moving);
        set("super-seed", Some(super_seeding.to_variant()), seeds);
        // the download order: for torrents still downloading (D73)
        let unfinished = actions::any_unfinished(&a.list, &ids);
        for (name, flag) in FLAG_ITEMS {
            set(name, Some(actions::all_flagged(&a.list, &ids, flag).to_variant()), unfinished);
        }
        // When This Download Completes ▸ (D116): for one unfinished torrent, or the chosen one
        let sts: Vec<_> = ids.iter().filter_map(|&id| a.list.get(id)).collect();
        let offered = sts.len() == ids.len() && a.auto_shutdown.offered(&sts);
        let chosen = a.auto_shutdown.action_for(first);
        for (i, action) in when_done_items().enumerate() {
            // what the computer can do, as Options > Auto Shutdown found out
            let mode = action.map(|x| AutoMode::new(x, When::Downloads));
            let can = AutoMode::MENU
                .iter()
                .position(|&m| m == mode)
                .and_then(|i| a.window.lookup_action(&format!("auto-shutdown-{i}")))
                .is_some_and(|x| x.is_enabled());
            set(&format!("when-done-{i}"), Some((chosen == action).to_variant()), offered && can);
        }
        // a magnet without its metadata has no .torrent yet
        set("export-torrent", None, actions::any_has_metadata(&a.list, &ids));
        // the server's folders are not on this computer
        set("open-folder", None, !crate::remote::is_remote());
        // Tags ▸ (D76): a check item per tag, its action made the first time it is needed; a
        // mixed tag (some of the torrents have it) shows unchecked, as GMenu has no third state
        let states = tags::states(&a.list, &ids);
        for (i, (_, state)) in states.iter().enumerate() {
            let name = format!("tag-{i}");
            if a.window.lookup_action(&name).is_none() {
                let action = stateful_action(&name, None, &false.to_variant());
                action.connect_activate(move |_, _| toggle_tag(i));
                a.window.add_action(&action);
            }
            set(&name, Some((*state == TagState::On).to_variant()), true);
        }
        set("tag-clear", None, tags::any_tagged(&a.list, &ids));
        a.menu_tags = states.into_iter().map(|(t, _)| t).collect();
        MenuState {
            labels: labels(a),
            tags: a.menu_tags.clone(),
            single_done: ids.len() == 1 && st.is_some_and(|s| s.is_finished),
            suspicious: matches!(ids[..], [id] if a.checks.level(id).is_some()),
            when_done: offered,
        }
    })
}

/// The Advanced submenu's flag check items besides Initial Seeding: (action, flag) (D73).
const FLAG_ITEMS: [(&str, TorrentFlags); 2] =
    [("sequential", TorrentFlags::SEQUENTIAL_DOWNLOAD), ("first-last", TorrentFlags::FIRST_LAST_PIECES)];

/// When This Download Completes' items (`win.when-done-<i>`): Disabled, then the actions.
fn when_done_items() -> impl Iterator<Item = Option<Action>> {
    std::iter::once(None).chain(Action::ALL.map(Some))
}

/// Advanced > When This Download Completes for the one selected torrent (D116).
fn set_when_done(action: Option<Action>) {
    let [id] = selected()[..] else { return };
    let chosen = with_app(|a| {
        let st = a.list.get(id)?;
        a.auto_shutdown.set_for_torrent(st, action).then(|| {
            a.auto_shutdown.text().unwrap_or_else(|| rookparcel_frontend::lang::plain(AutoMode::label(None)))
        })
    });
    if let Some(Some(what)) = chosen {
        log_line(&tr!(LogShutdown, what));
        update_auto_shutdown_menu();
        update_status();
        warn_of_password(action);
    }
}

/// Says so when the chosen action would stop at a password prompt (D117).
fn warn_of_password(action: Option<Action>) {
    if action.is_some_and(shutdown::needs_password) {
        log_line(&tr!(LogShutdown, what = tr!(ShutdownNeedsPassword)));
        error(tr!(ShutdownNeedsPassword), "");
    }
}

/// (every torrent is a seed, every torrent is super seeding), for "Initial Seeding".
fn super_seed_state(a: &App, ids: &[TorrentId]) -> (bool, bool) {
    let all = |f: &dyn Fn(&rookparcel_core::TorrentStatus) -> bool| {
        ids.iter().all(|&id| a.list.get(id).is_some_and(f))
    };
    (all(&|s| s.is_seeding), all(&|s| s.super_seeding))
}

/// `rookparcel.lock` in the library's folder, held until the process ends; the message for the
/// user when another process has it. One that cannot be made is let go: an unwritable folder
/// fails at the engine's start, which says why.
fn lock_library(dir: &std::path::Path) -> Result<(), String> {
    use rookparcel_core::util::lockfile;
    // taken once (a start after a restore takes it before the window, D109)
    if LIBRARY_LOCK.with(|k| k.borrow().is_some()) {
        return Ok(());
    }
    let made = rookparcel_core::util::private_file::create_dir_all(dir);
    match made.and_then(|()| lockfile::Lock::take(&dir.join(lockfile::FILE_NAME))) {
        Ok(l) => {
            LIBRARY_LOCK.with(|k| *k.borrow_mut() = Some(l));
            Ok(())
        }
        Err(e) if lockfile::is_taken(&e) => Err(tr!(FolderInUse, folder = dir.display())),
        // a portable folder never falls back to the user's own (D42)
        Err(e) if profile::current().portable_root.is_some() => {
            Err(tr!(PortableReadOnly, folder = dir.display(), error = e))
        }
        Err(_) => Ok(()),
    }
}

thread_local! {
    /// [`lock_library`]'s lock, held until the process ends.
    static LIBRARY_LOCK: RefCell<Option<rookparcel_core::util::lockfile::Lock>> = const { RefCell::new(None) };
}

/// Whether this process holds its library's lock.
fn profile_locked() -> bool {
    LIBRARY_LOCK.with(|k| k.borrow().is_some())
}

/// A start that cannot go on before its window: `text` (its first paragraph the heading), then
/// the application ends.
fn start_failed(app: &gtk::Application, text: &str) {
    let (message, detail) = text.split_once("\n\n").unwrap_or((text, ""));
    let hold = app.hold();
    let d = gtk::AlertDialog::builder().message(message).detail(detail).modal(true).build();
    d.choose(None::<&gtk::Window>, None::<&gio::Cancellable>, move |_| drop(hold));
}

/// A profile's first start (D53): the Setup Guide as the only window; Finish stores its answers
/// (the desktop integration in the system's places), Skip nothing; either way the guide is
/// marked as seen and the main window is built.
fn first_start_guide(app: &gtk::Application, mut opts: Options, prefs: Prefs, entry_written: bool) {
    opts.integration = crate::integration::read();
    let a = app.clone();
    // nothing else holds the application while the guide waits for GNOME (below)
    let hold = app.hold();
    let open = move || {
        let b = a.clone();
        crate::setup_guide::show(&a, None, opts, move |answer| {
            let mut prefs = prefs;
            if let Some(o) = &answer {
                o.store(&mut prefs);
                let set = crate::integration::read();
                if o.integration.normalized() != set {
                    if let Err(e) = crate::integration::write(&set, &o.integration) {
                        eprintln!("{}", tr!(ErrDesktopIntegration, error = e));
                    }
                }
            }
            setup_guide::mark_seen(&mut prefs);
            if let Err(e) = prefs.save() {
                eprintln!("cannot save the settings: {e}");
            }
            build(&b, None);
        });
        drop(hold);
    };
    // as the main window does: GNOME Shell reads a profile's new desktop entry about 5 s late
    if entry_written && gnome_shell() {
        glib::timeout_add_local_once(std::time::Duration::from_secs(6), open);
    } else {
        open();
    }
}

/// Options > Setup Guide (D53): its answers go the way Preferences' OK goes.
fn setup_guide_later() {
    let Some((window, mut options)) = with_app(|a| (a.window.clone(), Options::load(&a.prefs, &a.save_path)))
    else {
        return;
    };
    options.integration = crate::integration::read();
    let Some(app) = window.application() else { return };
    let before = options.clone();
    crate::setup_guide::show(&app, Some(window.upcast_ref::<gtk::Window>()), options, move |answer| {
        if let Some(o) = answer {
            // what changed meanwhile (a limit from the tray) stays
            let pages = setup_guide::pages(crate::setup_guide::features());
            with_app(|a| {
                let now = Options::load(&a.prefs, &a.save_path);
                apply_options(a, &setup_guide::rebase(&pages, &before, &o, &now));
            });
            apply_integration(&o);
        }
    });
}

/// Tells the engine whether the network is metered, for Transfer Cap's "On metered connections"
/// (D108): GIO's network monitor, which asks NetworkManager or the desktop portal. Sent now and
/// on every change. Only those two know: GIO's other monitors (netlink, the base one: FreeBSD,
/// Linux without NetworkManager) always say "not metered", so they are not asked and the cap
/// counts, as where nothing can tell. (A remote window's server decides for itself, so none runs
/// there.)
fn watch_metered(handle: &SessionHandle) {
    let monitor = gio::NetworkMonitor::default();
    let kind = monitor.type_().name();
    if kind != "GNetworkMonitorNM" && kind != "GNetworkMonitorPortal" {
        return;
    }
    let send = {
        let handle = handle.clone();
        move |m: &gio::NetworkMonitor| handle.set_metered(Some(m.is_network_metered()))
    };
    send(&monitor);
    monitor.connect_network_metered_notify(send.clone());
    monitor.connect_network_changed(move |m, _| send(m));
}

/// The main window, on a new engine session, or on `remote_session` in remote mode
/// (`crate::remote`).
fn build(app: &gtk::Application, remote_session: Option<Session>) {
    let config = paths::settings_dir();
    let data = paths::data_dir();
    // one process per library, also from another session or a computer sharing the folder
    // (D42; a second start in this session reached the first through D-Bus instead), taken before
    // anything reads the profile's files: a restore Replace this profile left goes in first (D109)
    if remote_session.is_none() {
        if let Err(text) = lock_library(&data).and_then(|()| apply_restore()) {
            start_failed(app, &text);
            return;
        }
    }
    let mut prefs = Prefs::load(config.join("rookparcel.ini"));
    let remote = crate::remote::get();
    // D70: what the file says before anything is written to it; an unreadable file or proxy
    // type starts the engine with the transfers held
    let check = if remote.is_none() {
        rookparcel_frontend::guard::on_start(&mut prefs, Some(&data))
    } else {
        Default::default()
    };
    check.hold_fetches();
    if let Some(r) = remote {
        // the server's engine settings and default folder are this window's; the language
        // (picked in `run`) is every window's
        if let Err(e) = rookparcel_core::util::private_file::create_dir_all(&config) {
            eprintln!("cannot create {}: {e}", config.display());
        }
        settings::store(&mut prefs, &r.hello.settings);
        prefs.set("dir.download", &r.hello.save_path);
        // and so is the icon pack (D91), which `startup` put in use
        let base = Prefs::load(paths::config_dir().join("rookparcel.ini"));
        for key in ["ui.language", "ui.icon_pack"] {
            match base.get(key) {
                Some(value) => prefs.set(key, value),
                None => prefs.remove(key),
            }
        }
    }
    // `--reset-lock` (D69): asked before anything else, then this again, which reads the file
    // the answer left
    if RESET_LOCK.with(|r| r.replace(false)) {
        let b = app.clone();
        ask_reset(app, ui_lock::has_pin(&prefs), move |remove| {
            if remove {
                let mut prefs = prefs;
                ui_lock::remove(&mut prefs);
                match prefs.save() {
                    Ok(()) => PIN_RESET.with(|r| r.set(true)),
                    Err(e) => eprintln!("cannot save the settings: {e}"),
                }
            }
            build(&b, remote_session);
        });
        return;
    }
    // (the language was picked in `run`)
    let downloads = glib::user_special_dir(glib::UserDirectory::Downloads)
        .unwrap_or_else(|| glib::home_dir().join("Downloads"))
        .to_string_lossy()
        .into_owned();
    // a seeding goal stored before 1.2.45
    rookparcel_frontend::seeding::migrate(&mut prefs);
    let mut opts = Options::load(&prefs, &downloads);
    // the first start of a profile, the default one included (D53): asked before
    // `first_run_settings` writes the first keys
    let first_start = remote.is_none() && setup_guide::should_show(&prefs);
    // PaTorrent's desktop and autostart entries become ours (D59)
    if remote.is_none() && crate::integration::AVAILABLE {
        if let Err(e) = crate::integration::adopt_patorrent() {
            eprintln!("PaTorrent's desktop entries: {e}");
        }
    }
    // a named profile's desktop entry, which the desktop matches to its windows (D42)
    let entry_written = remote.is_none()
        && crate::integration::AVAILABLE
        && crate::integration::profile_entry().unwrap_or_else(|e| {
            eprintln!("the profile's desktop entry: {e}");
            false
        });
    // a new profile or portable folder: a port of its own, kept from now on (D42)
    if remote.is_none() && profile::first_run_settings(&mut prefs, &mut opts.settings) {
        // with the guide, saved once it closes: quitting it leaves the file empty, to ask again
        if !first_start {
            if let Err(e) = prefs.save() {
                eprintln!("cannot save {}: {e}", config.display());
            }
        }
        // a portable folder's Downloads too
        opts = Options::load(&prefs, &downloads);
    }
    if first_start {
        // the Setup Guide before the engine starts, so nothing downloads before the answers;
        // then this again, which finds the file no longer empty
        first_start_guide(app, opts, prefs, entry_written);
        return;
    }
    // What's New after an update (D105), once the window is shown: a remote window asks what
    // the server's user has seen
    let whats_new_seen = match remote {
        Some(r) => Some(r.hello.whats_new_seen.clone()),
        None => whats_new::seen_at_start(&prefs),
    };
    HELD_WHATS_NEW.with(|h| *h.borrow_mut() = whats_new_seen);
    // the server keeps its own port
    if opts.gui.random_port && remote.is_none() {
        // µTorrent's "Randomize port each start" keeps the new port as the configured one
        settings::set_listen_port(&mut opts.settings, options::random_port());
        settings::store(&mut prefs, &opts.settings);
    }
    let save_path = opts.gui.download_dir.clone();
    set_alternate_rows(opts.gui.alternate_rows);

    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title(profile::name_build())
        .default_width(prefs.get_i32("gtk.width").unwrap_or(1000).max(400))
        .default_height(prefs.get_i32("gtk.height").unwrap_or(620).max(300))
        .show_menubar(true)
        .build();
    batch::install_drop(&window);
    if prefs.get_bool("gtk.maximized", false) {
        window.maximize();
    }
    if let Some(r) = remote {
        window.set_title(Some(&tr!(TitleRemote, version = profile::version(), label = r.label)));
    }

    // (the library's lock was taken above)
    let started = match remote_session {
        Some(s) => Ok(s),
        None => Session::start(SessionParams {
            settings: opts.settings.clone(),
            state_dir: Some(data),
            label: rookparcel_frontend::profile::current().engine_label(),
            portable_root: rookparcel_frontend::profile::current().portable_root.clone(),
            hold_transfers: check.hold,
        })
        .map_err(|e| (tr!(CannotStartEngine).to_owned(), e.to_string())),
    };
    let session = match started {
        Ok(s) => s,
        Err((message, detail)) => {
            window.present();
            let d = gtk::AlertDialog::builder().message(message).detail(detail).modal(true).build();
            let w = window.clone();
            d.choose(Some(&window), None::<&gio::Cancellable>, move |_| w.close());
            return;
        }
    };
    let handle = session.handle();
    if remote.is_none() {
        watch_metered(&handle);
    }

    // the widgets
    let render: crate::list::Render = Rc::new(|id, column| {
        with_app(|a| {
            let st = a.list.get(id)?;
            let text = column.text(st, a.list.extra(id));
            Some(match column {
                Column::Done => Content::Progress(
                    f64::from(st.progress_ppm) / 1e6,
                    done_bar(st, a.list.extra(id).user_paused),
                    text,
                ),
                Column::Name => Content::Named(row_icon(st, a.list.extra(id)), text),
                _ => Content::Text(text),
            })
        })
        .flatten()
    });
    let popup: crate::list::ContextMenu = Rc::new(move |widget, x, y| {
        let Some(ui) = ui() else { return };
        // built for each click: the labels and the check marks follow the selection
        if let Some(menu) = menu_state().map(|m| torrent_menu(&m)) {
            popup_menu(&menu, ui.list.view.upcast_ref(), widget, x, y);
        }
    });
    let list = List::new(&prefs.columns(), prefs.sort(), render, popup);
    let details = Details::new(
        peek,
        suspicion,
        comment_line,
        file_mark,
        prefs.get("ui.tab").and_then(Tab::from_key).unwrap_or(Tab::General),
        |_| {
            request_detail();
            refresh_details();
        },
        Rc::new(|widget, x, y| {
            // the Peers menu (D82), off the notebook as the Files menu
            if let Some(ui) = ui() {
                popup_menu(&crate::detail::peers_menu(), ui.details.notebook.upcast_ref(), widget, x, y);
            }
        }),
        Rc::new(move |widget, x, y| {
            // the menu hangs off the notebook, which outlives the table's cells
            if let Some(ui) = ui() {
                // Relocate takes one file, as in µTorrent, not a folder of the tree
                let rows = ui.details.selected_files();
                let one =
                    rows.len() == 1 && with_app(|a| a.detail.file_index(rows[0]).is_some()) == Some(true);
                if let Some(a) = with_app(|a| a.window.lookup_action("file-relocate")).flatten() {
                    if let Some(a) = a.downcast_ref::<gio::SimpleAction>() {
                        a.set_enabled(one);
                    }
                }
                let menu = crate::detail::files_menu(!crate::remote::is_remote());
                popup_menu(&menu, ui.details.notebook.upcast_ref(), widget, x, y);
            }
        }),
        Rc::new(expand_file_folder),
    );
    // a double click or Enter on a file opens it, as in µTorrent; on a folder of the tree it
    // opens or closes the folder (D62)
    details.connect_file_activate(|row| {
        if with_app(|a| a.detail.file_tree_row(row).is_some_and(|r| r.folder.is_some())) == Some(true) {
            expand_file_folder(row, None);
        } else {
            open_file(row, false);
        }
    });
    // the Speed tab's Cap and History graphs (D108)
    details.set_cap_hooks(crate::detail::CapHooks {
        post_usage_history: Box::new(|| {
            with_app(|a| a.handle.post_usage_history());
        }),
        cap_type: Box::new(|| {
            with_app(|a| Options::load(&a.prefs, &a.save_path).settings.transfer_cap_type).unwrap_or(2)
        }),
    });
    // the Files tab's quick filter (D50): the entry waits for a pause in the typing; the text
    // is never stored
    details.files_filter.connect_search_changed(|e| set_file_filter(&e.text()));
    // Escape empties it and gives the Files list the keyboard
    details.files_filter.connect_stop_search(|e| {
        e.set_text("");
        set_file_filter("");
        if let Some(ui) = ui() {
            ui.details.focus_files();
        }
    });
    list_keys_off_in(app, &details.files_filter);
    let sidebar = Sidebar::new(
        |pick| match pick {
            Pick::Torrents(filter) => {
                with_app(|a| a.list.set_filter(filter));
                show_feed_items(None);
                refresh();
            }
            Pick::Feed(feed) => show_feed_items(Some(feed)),
        },
        Rc::new(|feed, widget, x, y| {
            with_app(|a| a.menu_feed = feed);
            if let Some(ui) = ui() {
                popup_menu(&feed_menu(feed), ui.sidebar.widget.upcast_ref(), widget, x, y);
            }
        }),
        Rc::new(|tag, widget, x, y| {
            let deletable = tag.is_some();
            with_app(|a| {
                a.menu_tag = tag;
                if let Some(d) = a.window.lookup_action("tag-delete").and_downcast::<gio::SimpleAction>() {
                    d.set_enabled(deletable);
                }
            });
            if let Some(ui) = ui() {
                popup_menu(&tag_group_menu(), ui.sidebar.widget.upcast_ref(), widget, x, y);
            }
        }),
    );
    // its Delete deletes the selected tag, never the torrents
    keys_off_in(app, &sidebar.widget, REMOVE_KEYS);
    // a feed's items, in the torrent list's place while a feed is picked
    let feed_text: crate::table::CellText = Rc::new(|row, column| {
        APP.with(|a| {
            let a = a.try_borrow().ok()?;
            a.as_ref()?.feed_rows.get(row)?.cells.get(column).cloned()
        })
        .unwrap_or_default()
    });
    let item_menu: crate::table::ContextMenu = Rc::new(|widget, x, y| {
        let menu = gio::Menu::new();
        item(&menu, tr!(MenuDownload), "win.feed-item-download");
        let more = gio::Menu::new();
        item(&more, tr!(MenuRss), "win.rss");
        menu.append_section(None, &more);
        if let Some(ui) = ui() {
            popup_menu(&menu, ui.feed_table.view.upcast_ref(), widget, x, y);
        }
    });
    let feed_table = Table::new(&rss_view::ITEM_COLUMNS, feed_text, None, Some(item_menu));
    feed_table.view.connect_activate(|_, _| download_feed_items());
    let status: [gtk::Label; 4] = std::array::from_fn(|_| {
        let l = gtk::Label::new(None);
        l.set_xalign(0.0);
        l.set_margin_start(6);
        l.set_margin_end(6);
        l
    });

    let toolbar = gtk::Box::new(gtk::Orientation::Horizontal, 2);
    toolbar.add_css_class("toolbar");
    // a button's tooltip: its name, then its help (D55)
    for item in [
        Some((Icon::AddTorrent, "win.add", tr!(ToolAddTorrent), help!(ToolAddTorrent))),
        Some((Icon::AddUrl, "win.add-url", tr!(ToolAddUrl), help!(ToolAddUrl))),
        Some((Icon::Create, "win.create", tr!(ToolCreate), help!(ToolCreate))),
        None,
        Some((Icon::Remove, "win.remove", tr!(ToolRemove), help!(ToolRemove))),
        None,
        Some((Icon::Start, "win.start", tr!(ToolStart), help!(ToolStart))),
        Some((Icon::Pause, "win.pause", tr!(ToolPause), help!(ToolPause))),
        Some((Icon::Stop, "win.stop", tr!(ToolStop), help!(ToolStop))),
        None,
        Some((Icon::Up, "win.queue-up", tr!(ToolQueueUp), help!(ToolQueueUp))),
        Some((Icon::Down, "win.queue-down", tr!(ToolQueueDown), help!(ToolQueueDown))),
        None,
        Some((Icon::Rss, "win.rss", tr!(ToolRss), help!(ToolRss))),
    ] {
        match item {
            Some((icon, action, name, about)) => {
                let b = gtk::Button::new();
                b.set_child(Some(&crate::icons::toolbar_image(icon)));
                b.set_action_name(Some(action));
                b.set_tooltip_text(Some(&format!("{name}\n{about}")));
                b.add_css_class("flat");
                toolbar.append(&b);
            }
            None => toolbar.append(&gtk::Separator::new(gtk::Orientation::Vertical)),
        }
    }
    // the search box at the toolbar's end, as 2.2.1's: names containing the text (the entry
    // waits for a pause in the typing before `search-changed`)
    let search = gtk::SearchEntry::new();
    fit_cue(&search, tr!(SearchCue));
    search.set_valign(gtk::Align::Center);
    search.connect_search_changed(|e| {
        // with a search source picked the text is a query, not a filter
        if crate::search::mode() != crate::search::Mode::Filter {
            return;
        }
        let text = e.text();
        with_app(|a| a.list.set_search(&text));
        refresh();
    });
    // with a search source picked, Enter searches it (D41)
    search.connect_activate(|e| {
        let mode = crate::search::mode();
        if mode == crate::search::Mode::Filter {
            return;
        }
        let Some(window) = with_app(|a| a.window.clone()) else { return };
        crate::search::search(&window, Rc::new(SearchHost), &e.text(), mode);
    });
    // Escape empties it and gives the list the keyboard
    search.connect_stop_search(|e| {
        e.set_text("");
        if let Some(ui) = ui() {
            ui.list.view.grab_focus();
        }
    });
    list_keys_off_in(app, &search);
    // the menu beside it: the name filter, the search sources, Manage Sources
    let search_menu = gtk::MenuButton::new();
    search_menu.set_valign(gtk::Align::Center);
    search_menu.set_tooltip_text(Some(tr!(SearchTitle)));
    search_menu.set_menu_model(Some(&crate::search::toolbar_menu(&load_sources(&prefs))));
    let search_box = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    search_box.add_css_class("linked");
    search_box.set_hexpand(true);
    search_box.set_halign(gtk::Align::End);
    search_box.set_margin_end(4);
    search_box.append(&search);
    search_box.append(&search_menu);
    toolbar.append(&search_box);

    let side_scroll = gtk::ScrolledWindow::builder()
        .child(&sidebar.widget)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .build();
    let list_scroll = gtk::ScrolledWindow::builder().child(&list.view).hexpand(true).vexpand(true).build();
    // The list keeps a minimum (its column header) and is not shrunk below it. A shrinkable
    // start child counts 0 in GtkPaned's minimum but at least 1 px in `gtk_paned_compute_position`
    // (`max = MAX (1, allocation - end_child_req)`), so a split given exactly its minimum
    // measured the tabs 1 px short: "Trying to measure GtkNotebook ... for height of 109, but it
    // needs at least 110" on macOS (GTK 4.20). With a minimum of its own the two agree.
    list_scroll.set_size_request(-1, 24);
    let split = gtk::Paned::new(gtk::Orientation::Vertical);
    split.set_start_child(Some(&list_scroll));
    split.set_shrink_start_child(false);
    split.set_end_child(Some(&details.notebook));
    split.set_resize_end_child(false);
    split.set_shrink_end_child(false);
    split.set_position(prefs.get_i32("gtk.split").unwrap_or(330));
    let paned = gtk::Paned::new(gtk::Orientation::Horizontal);
    paned.set_start_child(Some(&side_scroll));
    paned.set_end_child(Some(&split));
    paned.set_shrink_start_child(false);
    paned.set_resize_start_child(false);
    // wide enough for "En téléchargement (12)" and its like (the rows ellipsize below that)
    paned.set_position(prefs.get_i32("gtk.sidebar").unwrap_or(200));
    let statusbar = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    let update_link = gtk::LinkButton::new(update::WEBSITE_URL);
    update_link.set_visible(false);
    update_link.set_margin_start(6);
    // the link opens the release's page; the notice has done its job then
    update_link.connect_activate_link(|_| {
        with_app(|a| a.updates.dismiss());
        glib::idle_add_local_once(show_update_notice);
        glib::Propagation::Proceed
    });
    statusbar.append(&update_link);
    let net_icon = crate::icons::state_image();
    net_icon.set_margin_start(6);
    statusbar.append(&net_icon);
    for (i, l) in status.iter().enumerate() {
        if i > 0 {
            statusbar.append(&gtk::Separator::new(gtk::Orientation::Vertical));
        }
        l.set_hexpand(i == 0);
        statusbar.append(l);
    }
    // "Port N in use" (another profile holds it, D42): a click leads to the port
    let net_click = gtk::GestureClick::new();
    net_click.connect_released(|_, _, _, _| {
        // the text shown names the cap before the port (`network::status_text`)
        if rookparcel_frontend::transfer_cap::status().stopped {
            // "Stopped by transfer cap": µTorrent opened the cap's page from it (D108)
            preferences_at(Some("transfer_cap"));
        } else if with_app(|a| a.listen.port().is_some()) == Some(true) {
            preferences_at(Some("connection"));
        }
    });
    status[0].add_controller(net_click);
    // the download and upload parts: a click (either button) sets the global limit
    for (label, download) in [(&status[2], true), (&status[3], false)] {
        label.set_tooltip_text(Some(limits::tooltip(download)));
        let click = gtk::GestureClick::new();
        click.set_button(0);
        click.connect_released(move |g, _, x, y| {
            if matches!(g.current_button(), 1 | 3) {
                if let Some(w) = g.widget() {
                    limit_popup(download, &w, x, y);
                }
            }
        });
        label.add_controller(click);
    }
    statusbar.set_margin_top(2);
    statusbar.set_margin_bottom(2);
    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
    root.append(&toolbar);
    root.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    root.append(&paned);
    root.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    root.append(&statusbar);
    window.set_child(Some(&root));

    // sorting by the header: the frontend sorts, the header shows it
    if let Some(sorter) = list.view.sorter() {
        sorter.connect_changed(|_, _| {
            let Some(ui) = ui() else { return };
            let sort = ui.list.sort();
            with_app(|a| a.list.set_sort(sort));
            refresh();
        });
    }
    // a double click opens a finished torrent's folder and the others' Properties, as in µTorrent
    list.view.connect_activate(|_, position| {
        let Some(id) = ui().and_then(|ui| ui.list.model.id_at(position)) else { return };
        if with_app(|a| a.list.get(id).is_some_and(|st| st.is_finished)) == Some(true) {
            open_folder(&[id]);
        } else {
            show_properties();
        }
    });
    // Enter is Properties for every torrent, as on Win32 (the view would activate the row and
    // open a finished torrent's folder); with Ctrl, Shift or Alt it stays the view's
    let enter = gtk::EventControllerKey::new();
    enter.set_propagation_phase(gtk::PropagationPhase::Capture);
    enter.connect_key_pressed(|_, key, _, state| {
        use gtk::gdk::{Key, ModifierType};
        let modified =
            state.intersects(ModifierType::CONTROL_MASK | ModifierType::SHIFT_MASK | ModifierType::ALT_MASK);
        if modified || !matches!(key, Key::Return | Key::KP_Enter | Key::ISO_Enter) {
            return glib::Propagation::Proceed;
        }
        show_properties();
        glib::Propagation::Stop
    });
    list.view.add_controller(enter);
    list.selection.connect_selection_changed(|_, _, _| selection_changed());

    add_actions(&window, &list);
    // magnets whose dialog was still to come at the last exit
    let awaiting = add::AwaitingMetadata::load(&prefs);
    // magnets added without the dialog whose files were still to be left out (D74)
    let excluded = Pending::load(&prefs);
    // and the fake download check's marks (`torrent.<key>.fake`, D93)
    let checks = fake_hold::Checks::load(&prefs);
    let update_seen = prefs.get("update.seen").and_then(Version::parse);
    let files_tree = prefs.get_bool(FILES_TREE_KEY, true);
    let mut detail = Detail::default();
    detail.set_files_tree(files_tree);
    // the Files tab's piece bars (D84), off unless turned on before
    let files_piece_bars = prefs.get_bool(FILES_PIECE_BARS_KEY, false);
    detail.set_piece_bars(files_piece_bars);
    // the Peers tab's Port column (issue #18), on unless turned off before; before the sorts,
    // as a sort by port is none while it is off
    let peers_port = prefs.get_bool(PEERS_PORT_KEY, true);
    detail.set_peer_port_column(peers_port);
    // and its Peer dl. column (issue #17)
    let peers_dl = prefs.get_bool(PEERS_DL_KEY, true);
    detail.set_peer_dl_column(peers_dl);
    // the columns the detail tabs hide (issue #24); before the sorts, as a sort by a hidden
    // column is none
    for tab in Tab::ALL.into_iter().filter(|&t| configurable(t)) {
        if let Some(key) = hidden_key(tab) {
            detail.set_hidden_pref(tab, prefs.get(key));
        }
    }
    // the Files tab's sort as last left (D78); its headers show it once the state is there
    detail.set_file_sort(prefs.get(FILES_SORT_KEY).and_then(file_sort_from_pref));
    let files_sort = detail.file_sort();
    // the Trackers and the Peers tab's sorts as last left (D78)
    for tab in [Tab::Trackers, Tab::Peers] {
        let sort = sort_key(tab).and_then(|k| prefs.get(k)).and_then(|v| sort_from_pref_of(tab, v));
        detail.set_sort_of(tab, sort);
    }
    let list_sorts = [Tab::Trackers, Tab::Peers].map(|tab| (tab, detail.sort_of(tab)));
    let ui = Rc::new(Ui {
        list,
        sidebar,
        status,
        net_icon,
        update_link,
        paned,
        details,
        split,
        list_scroll,
        feed_table,
        search,
        search_menu,
    });
    UI.with(|u| *u.borrow_mut() = Some(ui));
    // locked when it last ran (D69): from here on, nothing shows a window over the list
    let start_locked = ui_lock::is_locked(&prefs);
    LOCKED.with(|l| l.set(start_locked));
    APP.with(|a| {
        *a.borrow_mut() = Some(App {
            window: window.clone(),
            session: Some(session),
            handle: handle.clone(),
            list: {
                // the known tags (D76), before the torrents come
                let mut list = TorrentList::new();
                tags::load_into(&mut list, &prefs);
                list
            },
            stats: SessionStats::default(),
            prefs,
            save_path,
            known: HashSet::new(),
            downloading: HashSet::new(),
            alerts: Vec::new(),
            detail,
            files_requested: None,
            awaiting,
            awaiting_dialog: false,
            queue_top: HashSet::new(),
            move_completed: opts.gui.move_completed(),
            seeding_goal: opts.gui.seeding_goal(),
            torrent_folders: opts.gui.torrent_folders.clone(),
            torrent_files: TorrentFiles::new(),
            autoload: Watcher::new(),
            schedule: opts.gui.schedule.clone(),
            scheduler: Scheduler::new(),
            auto_shutdown: AutoShutdown::default(),
            suspend_pending: None,
            rss: RssDownloader::load(&rss_file()),
            // a fetch finished on its thread: its result is taken on the main loop
            rss_worker: Worker::new(|| glib::MainContext::default().invoke(rss_collect)),
            rss_dirty: false,
            feed_view: None,
            feed_rows: Vec::new(),
            menu_feed: None,
            menu_tag: None,
            menu_tags: Vec::new(),
            updates: Checker::new(
                opts.gui.check_updates && updates_here(),
                std::time::Instant::now(),
                update_seen,
            ),
            update_beta: opts.gui.update_beta,
            listen: status::ListenProblem::new(settings::listen_port(&opts.settings)),
            title_speed: opts.gui.title_speed,
            trackers: remote.is_none().then(|| {
                let cache = paths::settings_dir().join(tracker_list::CACHE_FILE);
                TrackerList::new(Some(cache), tracker_list::Config::of(&opts.gui))
            }),
            run: remote.is_none().then(|| {
                let (added, finished) = opts.gui.run_commands();
                RunProgram::new(added, finished)
            }),
            // before the filter is loaded (D75)
            ip_list: remote.is_none().then(|| {
                IpFilterList::new(Some(paths::settings_dir()), ip_filter_list::Config::of(&opts.gui))
            }),
            block_log: ip_filter_log::BlockLog::new(opts.settings.ip_filter_log_minutes),
            geoip: GeoIp::of(Some(paths::settings_dir()), &opts.gui),
            languages: {
                let mut d = lang::download::Downloads::new();
                d.configure(&opts.gui.language, &lang::system_languages());
                d
            },
            exports: Exports::new(),
            excluded,
            checks,
        })
    });
    with_app(|a| {
        let sort = a.prefs.sort();
        a.list.set_sort(sort);
        if let Some(line) = auto_shutdown::last_run_line(&mut a.prefs) {
            a.detail.push_log(format!("{} {line}", now_hms()));
            // told once, also if this run ends badly
            save_prefs(a);
        }
        // before anything is added: the first download gets the list too
        send_extra_trackers(a);
        // a server applies its own block list; the list from the web (D75) is the copy kept of
        // it, and nothing until the first fetch brings one
        if opts.gui.ip_filter && remote.is_none() {
            load_ip_filter(a, &opts.gui);
        } else if remote.is_none() {
            // issue #42: an unused list is not taken for one in force
            if let Some(line) = ip_filter_log::unused_line(&opts.gui, &paths::settings_dir()) {
                a.detail.push_log(format!("{} {line}", now_hms()));
            }
        }
    });
    // the Files tab's view as last left (D62): the rows and the menus' check mark
    show_files_tree(files_tree);
    // the Files menu's Show Piece Bars check mark and the column (D84)
    show_files_piece_bars(files_piece_bars);
    // the Peers menu's check mark (D82)
    show_resolve_countries(opts.gui.resolve_country);
    // the Peers menu's Show Port Column check mark and the column (issue #18)
    show_peers_port(peers_port);
    // and Show Peer Download Speed (issue #17)
    show_peers_dl(peers_dl);
    // the Files tab's sort (D78): the headers show the stored one (the model has it, so the
    // signal this gives is no click)
    if let Some(ui) = self::ui() {
        // the order each tab's columns were dragged into (issue #24; the columns that are not
        // shown keep their place), and the header menus that show and hide them
        for tab in Tab::ALL.into_iter().filter(|&t| configurable(t)) {
            let order =
                with_app(|a| full_column_order(tab, true, order_key(tab).and_then(|k| a.prefs.get(k))));
            ui.details.connect_column_order(tab, &order.unwrap_or_default(), move |order| {
                detail_columns_dragged(tab, &order);
            });
            ui.details.set_column_menu(tab, detail_columns_menu(tab).upcast_ref());
        }
        sync_detail_columns();
        ui.details.connect_files_sort(files_sort_changed);
        ui.details.show_files_sort(files_sort);
        for (tab, sort) in list_sorts {
            ui.details.connect_list_sort(tab, move |header| list_sort_changed(tab, header));
            ui.details.show_list_sort(tab, sort);
        }
    }
    // File > Lock Rookparcel only while the lock is on (D71), and what `--reset-lock` did before the Logger was there
    pin_changed();
    if PIN_RESET.with(|r| r.replace(false)) {
        log_line(tr!(LogLockPinRemoved));
    }
    if let Some(text) = RESTORED.with(RefCell::take) {
        log_line(&text);
    }
    for line in &check.log {
        log_line(line);
    }

    // the engine host's network adapters, for Preferences > Connection (D54)
    handle.post_network_adapters();
    // the engine's alerts: drained on the main loop
    handle.set_alert_notify(|| {
        glib::MainContext::default().invoke(on_alerts);
    });
    // the notification fires when the queue goes from empty to not: drain what the engine
    // queued while it started, or it never would
    on_alerts();
    let h = handle.clone();
    glib::timeout_add_seconds_local(1, move || {
        h.post_torrent_updates();
        h.post_session_stats();
        request_detail();
        let step = with_app(|a| {
            run_scheduler(a, None);
            autoload(a);
            rss_timer(a);
            tracker_list_timer(a);
            ip_list_timer(a);
            geoip_timer(a);
            languages_timer(a);
            let now = std::time::Instant::now();
            // issue #42: the blocked peers' summary when the period is over
            if let Some(line) = a.block_log.tick(now) {
                a.detail.push_log(format!("{} {line}", now_hms()));
            }
            let list = &a.list;
            let step = a.auto_shutdown.check(list.ids().filter_map(|id| list.get(id)), now);
            // GNOME's Reduce Animation (and other desktops' like it)
            let still = gtk::Settings::default().is_some_and(|s| !s.is_gtk_enable_animations());
            let marked = a.list.set_shutdown_mark(a.auto_shutdown.mark(now, still));
            (step, a.updates.due(now), marked)
        });
        if let Some((step, check, marked)) = step {
            if marked {
                refresh();
            }
            if check {
                start_update_check();
            }
            auto_shutdown_step(step);
        }
        glib::ControlFlow::Continue
    });
    handle.post_torrent_updates();
    handle.post_session_stats();

    window.connect_close_request(|w| {
        // µTorrent's "Close to tray"; Exit and the other ways to quit go through `quit_app`
        let to_tray = !QUITTING.with(Cell::get)
            && tray_shown()
            && with_app(|a| a.prefs.get_bool("ui.close_to_tray", true)) == Some(true);
        if to_tray {
            hide_window(w.upcast_ref());
            return glib::Propagation::Stop;
        }
        shutdown();
        glib::Propagation::Proceed
    });
    update_status();
    if start_locked {
        // Locked behind the PIN (D69): the window is never shown, and existing unmapped it
        // keeps the application running. The prompt asks at once (it stands in for the window
        // until a tray comes); with `--minimized` it starts minimized, as the window would, and
        // goes once the tray is there. Torrents named on the command line wait for the PIN.
        start_tray(&window);
        ask_unlock(START_MINIMIZED.with(Cell::get));
        for source in PENDING.with(|p| p.take()) {
            open(source);
        }
        return;
    }
    // GNOME Shell reads a new desktop entry about 5 s after it appears, and a window shown
    // before then keeps a generic icon in the overview (in the Flatpak, the default app's
    // group): a profile's first window waits for it there (D42). Other desktops show it at once.
    if entry_written && !START_MINIMIZED.with(|m| m.get()) && gnome_shell() {
        let w = window.clone();
        glib::timeout_add_local_once(std::time::Duration::from_secs(6), move || {
            // (not over a lock taken meanwhile, from the tray)
            if !locked() {
                w.present();
                glib::idle_add_local_once(show_held_whats_new);
            }
        });
    } else {
        window.present();
        if !START_MINIMIZED.with(Cell::get) {
            glib::idle_add_local_once(show_held_whats_new);
        }
    }
    start_tray(&window);
    if START_MINIMIZED.with(|m| m.get()) {
        // into the tray once it is there (`tray_shown`); minimized until then, or for good
        // without one
        window.minimize();
    } else if opts.gui.check_association
        && remote.is_none()
        && crate::integration::AVAILABLE
        && crate::integration::associations_settable()
    {
        glib::idle_add_local_once(check_association);
    }
    for source in PENDING.with(|p| p.take()) {
        open(source);
    }
}

/// The desktop is GNOME's (`XDG_CURRENT_DESKTOP` names it, as in Ubuntu's `ubuntu:GNOME`).
fn gnome_shell() -> bool {
    std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.split(':').any(|s| s.eq_ignore_ascii_case("GNOME")))
}

// ---- the tray ---------------------------------------------------------------------------------

fn tray() -> Option<Rc<Tray>> {
    TRAY.with(|t| t.borrow().clone())
}

/// A tray is on screen (a StatusNotifierWatcher took the item).
fn tray_shown() -> bool {
    tray().is_some_and(|t| t.shown())
}

/// The tray icon (on the session bus), and "Minimize to tray" on the
/// window's state.
fn start_tray(window: &gtk::ApplicationWindow) {
    let tray = Tray::start(crate::tray::Hooks {
        activate: Box::new(toggle_window),
        command: Box::new(tray_command),
        limits: Box::new(|download| with_app(|a| limits::menu(&a.prefs, a.scheduler.mode(), download))),
        set_limit: Box::new(tray_limit),
        state: Box::new(|| {
            // Lock is offered with a PIN, and never while the lock is off (D71)
            let (window_visible, has_pin) = with_app(|a| {
                (a.window.is_visible(), ui_lock::enabled(&a.prefs) && ui_lock::has_pin(&a.prefs))
            })
            .unwrap_or((true, false));
            crate::tray::State { window_visible, locked: locked(), has_pin }
        }),
        shown: Box::new(|on| {
            // started minimized: into the tray as soon as there is one
            let start = START_MINIMIZED.with(|m| m.replace(false));
            if on && start {
                if let Some(w) = with_app(|a| a.window.clone()).filter(|w| !w.is_active()) {
                    hide_window(w.upcast_ref());
                }
            }
            prompt_follows_tray(on, start);
            if !on {
                tray_went();
            }
        }),
    });
    TRAY.with(|t| *t.borrow_mut() = tray);
    // the window's surface, which a window not shown yet does not have (GNOME's delayed first
    // window, a start locked behind the PIN): watched once it is realized
    watch_minimize(window);
    window.connect_realize(watch_minimize);
}

/// The tray went away (its host stopped or restarted): nothing would be left to bring the
/// windows back with. Locked, the PIN prompt stands in (a prompt up already only lost its
/// Cancel, `prompt_follows_tray`), as at a lock without a tray; a main window hidden in the tray
/// comes back. Not while quitting: the panel can go before the program at a logout.
fn tray_went() {
    if QUITTING.with(Cell::get) || CLOSING.with(Cell::get) {
        return;
    }
    if locked() {
        if LOCK.with(|l| l.borrow().prompt.is_none()) {
            ask_unlock(false);
        }
    } else if with_app(|a| !a.window.is_visible()) == Some(true) {
        show_window();
    }
}

/// "Minimize to tray": the window goes into the tray when its surface is minimized.
fn watch_minimize(window: &gtk::ApplicationWindow) {
    let Some(toplevel) = window.surface().and_downcast::<gtk::gdk::Toplevel>() else { return };
    let w = window.downgrade();
    toplevel.connect_state_notify(move |t| {
        let minimized = t.state().contains(gtk::gdk::ToplevelState::MINIMIZED);
        let to_tray = with_app(|a| a.prefs.get_bool("ui.minimize_to_tray", false)) == Some(true);
        if let (true, true, true, Some(w)) = (minimized, to_tray, tray_shown(), w.upgrade()) {
            hide_window(w.upcast_ref());
        }
        // restored from the dock (a minimized start without a tray): What's New, if held
        if !minimized && HELD_WHATS_NEW.with(|h| h.borrow().is_some()) {
            glib::idle_add_local_once(show_held_whats_new);
        }
    });
}

/// Hides the window into the tray.
fn hide_window(w: &gtk::Window) {
    w.set_visible(false);
    if let Some(t) = tray() {
        t.menu_changed();
    }
}

/// A click on the tray icon: the window comes to the front, or goes into the tray when it is
/// in front already. Locked, the PIN is asked for first (D69).
fn toggle_window() {
    if locked() {
        return ask_unlock(false);
    }
    let Some(w) = with_app(|a| a.window.clone()) else { return };
    if w.is_visible() && w.is_active() {
        hide_window(w.upcast_ref());
    } else {
        show_window();
    }
}

/// The main window comes to the front; locked, the PIN is asked for first (D69).
fn show_window() {
    if locked() {
        return ask_unlock(false);
    }
    let Some(w) = with_app(|a| a.window.clone()) else { return };
    w.set_visible(true);
    w.unminimize();
    w.present();
    if let Some(t) = tray() {
        t.menu_changed();
    }
    if let Some((v, current)) = HELD_UPDATE.with(|h| h.borrow_mut().take()) {
        glib::idle_add_local_once(move || ask_open_release(&v, &current));
    }
    glib::idle_add_local_once(show_held_whats_new);
}

/// What's New held since the start (D105), now that the window is shown.
fn show_held_whats_new() {
    if locked() || with_app(|a| a.window.is_visible()) != Some(true) {
        return;
    }
    if let Some(seen) = HELD_WHATS_NEW.with(|h| h.borrow_mut().take()) {
        show_whats_new(Some(seen));
    }
}

/// What's New (D105): after an update the features newer than `seen` worth a look; Help >
/// What's New (`None`) every one. Finish applies the answers as Preferences' OK does; either
/// way this version's features are seen from now on, here or, in a remote window, on the
/// server (where the Web UI and other windows ask no more).
fn show_whats_new(seen: Option<String>) {
    let Some((window, mut options)) = with_app(|a| (a.window.clone(), Options::load(&a.prefs, &a.save_path)))
    else {
        return;
    };
    let entries = match &seen {
        Some(seen) => whats_new::pending(seen, &options),
        None => whats_new::all(),
    };
    let Some(app) = window.application().filter(|_| !entries.is_empty()) else {
        mark_whats_new_seen();
        return;
    };
    options.integration = crate::integration::read();
    let guide = setup_guide::Guide::whats_new(&entries);
    let pages = setup_guide::Guide::whats_new(&entries).pages;
    let before = options.clone();
    let parent = window.upcast_ref::<gtk::Window>();
    crate::setup_guide::show_guide(&app, Some(parent), options, guide, move |answer| {
        if let Some(o) = answer {
            // what changed meanwhile (a limit from the tray) stays
            with_app(|a| {
                let now = Options::load(&a.prefs, &a.save_path);
                apply_options(a, &setup_guide::rebase(&pages, &before, &o, &now));
            });
            apply_integration(&o);
        }
        mark_whats_new_seen();
    });
}

/// This version's features as seen (D105): in a remote window the server keeps it, else the
/// window's own settings.
fn mark_whats_new_seen() {
    with_app(|a| match crate::remote::get() {
        Some(r) => a.handle.whats_new_seen(&whats_new::seen_now(&r.hello.whats_new_seen)),
        None => {
            if whats_new::mark_seen(&mut a.prefs) {
                save_prefs(a);
            }
        }
    });
}

fn tray_command(c: TrayCommand) {
    match c {
        TrayCommand::Toggle => toggle_window(),
        // the locked menu has none of these: a click on a menu the host kept from before
        TrayCommand::AddTorrent | TrayCommand::AddUrl | TrayCommand::StartAll | TrayCommand::StopAll
            if locked() => {}
        TrayCommand::AddTorrent => {
            show_window();
            add_files();
        }
        TrayCommand::AddUrl => {
            show_window();
            add_url();
        }
        TrayCommand::StartAll | TrayCommand::StopAll => {
            with_app(|a| {
                let ids: Vec<TorrentId> = a.list.ids().collect();
                for id in ids {
                    // a torrent the fake download check holds stays held (D93)
                    if c == TrayCommand::StartAll && a.checks.is_held(id) {
                        continue;
                    }
                    let t = a.handle.torrent(id);
                    if c == TrayCommand::StartAll {
                        actions::start(&t);
                    } else {
                        actions::stop(&t);
                    }
                    set_paused(a, id, false);
                }
                a.handle.post_torrent_updates();
            });
        }
        // a submenu: its choices come through `tray_limit`
        TrayCommand::Limit(_) => {}
        TrayCommand::Lock => lock_windows(),
        // also while locked, without the PIN (D69)
        TrayCommand::Exit => quit_app(),
    }
}

/// A choice of the tray's Set Download/Upload Limit (`None`: Custom..., Preferences >
/// Bandwidth over the window); none while locked (a click on a menu the host kept from before).
fn tray_limit(download: bool, bytes: Option<u32>) {
    if locked() {
        return;
    }
    match bytes {
        Some(bytes) => set_global_limit(download, bytes),
        None => {
            show_window();
            preferences_at(Some("bandwidth"));
        }
    }
}

/// File > Exit, the tray's Exit, Ctrl+Q, Auto Shutdown: every window closes, the main one
/// saves and stops the session on the way.
fn quit_app() {
    QUITTING.with(|q| q.set(true));
    if CLOSING.with(Cell::get) {
        // the tray's Exit, SIGTERM or Ctrl+C after the main window closed: its session is still
        // saving, and the application ends with that, not before it
        return;
    }
    let Some(app) = with_app(|a| a.window.application()).flatten() else {
        // nothing started yet (a start-up question or error is up): nothing to save
        if let Some(app) = gio::Application::default() {
            app.quit();
        }
        return;
    };
    for w in app.windows() {
        close_window(&w);
    }
}

/// A plain SIGTERM (systemd ending the session or the unit, `kill`) or Ctrl+C in a terminal
/// quits the same way (`on_quit`) instead of dying with the resume data unsaved. 15 and 2 on
/// Linux and the BSDs. Every one of them, not only the first: GLib puts the default action back
/// once a signal's last handler is removed, so a second SIGTERM in the closing window would
/// kill the process mid-save.
fn watch_quit_signals(on_quit: fn()) {
    for signal in [15, 2] {
        glib::unix_signal_add_local(signal, move || {
            on_quit();
            glib::ControlFlow::Continue
        });
    }
}

/// Closes `w` as the title bar's close would. `gtk_window_close` does nothing for a window that
/// was never realized (the main window of a start locked behind the PIN, D69), which gets the
/// same close request by hand; one destroyed meanwhile (it left the application) is left alone.
fn close_window(w: &gtk::Window) {
    if w.is_realized() {
        w.close();
    } else if w.application().is_some() && !w.emit_by_name::<bool>("close-request", &[]) {
        w.destroy();
    }
}

// ---- the windows' lock (D69) ------------------------------------------------------------------
// A PIN hides every window; showing them again asks for it (`crate::lock`'s prompt). It is
// privacy, not security (`rookparcel_frontend::ui_lock`). While locked, nothing opens a window
// over the hidden ones: message boxes, Add dialogs and update offers wait, completions are not
// announced, the tray offers only Show and Exit. Exit and Quit need no PIN.

/// The windows are locked.
fn locked() -> bool {
    LOCKED.with(Cell::get)
}

/// Runs `f` now, or at the unlock while the windows are locked: something that would open a
/// window over them (also the other windows' own boxes, as Create New Torrent's error).
pub(crate) fn when_unlocked(f: impl FnOnce() + 'static) {
    if locked() {
        LOCK.with(|l| l.borrow_mut().held.push(Box::new(f)));
    } else {
        f();
    }
}

/// [`when_unlocked`] for async steps: returns at once, or once the windows are unlocked again
/// (after they are back on screen), for a step about to open a window over them (the search
/// helper's progress windows, boxes and site picker, after the work they wait for).
pub(crate) async fn until_unlocked() {
    // locked again before this step ran: it waits for that unlock too
    while locked() {
        let slot: Rc<RefCell<(bool, Option<std::task::Waker>)>> = Rc::default();
        let s = slot.clone();
        // `push`, never dropped as a held message box can be: a dropped one would never wake this
        when_unlocked(move || {
            let waker = {
                let mut s = s.borrow_mut();
                s.0 = true;
                s.1.take()
            };
            if let Some(w) = waker {
                w.wake();
            }
        });
        std::future::poll_fn(|cx| {
            let mut s = slot.borrow_mut();
            if s.0 {
                std::task::Poll::Ready(())
            } else {
                s.1 = Some(cx.waker().clone());
                std::task::Poll::Pending
            }
        })
        .await;
    }
}

/// File > Lock Rookparcel (Ctrl+L) and the tray's Lock: the lock is saved at once and every
/// window on screen hides but the Auto Shutdown countdown. Without a PIN, Set PIN comes first,
/// and its OK locks. Nothing while the lock is off (D71; a command the hidden item's action
/// or a stale tray menu still brought).
fn lock_windows() {
    if locked() || !with_app(|a| ui_lock::enabled(&a.prefs)).unwrap_or(false) {
        return;
    }
    let Some(has_pin) = with_app(|a| {
        let ok = ui_lock::lock(&mut a.prefs);
        if ok {
            save_prefs(a);
        }
        ok
    }) else {
        return;
    };
    if !has_pin {
        return pin_form(Form::Set, None, |ok| {
            if ok {
                lock_windows();
            }
        });
    }
    LOCKED.with(|l| l.set(true));
    let countdown = shutdown::window();
    let hidden = crate::lock::hide_windows(|w| countdown.as_ref() == Some(w));
    LOCK.with(|l| l.borrow_mut().hidden = hidden);
    if let Some(t) = tray() {
        t.menu_changed();
    }
    // without a tray nothing would be left to show them with: the prompt stands in
    if !tray_shown() {
        ask_unlock(false);
    }
}

/// File > Lock Rookparcel's shortcut (D69).
const LOCK_KEY: &str = "<Control>l";

/// [`LOCK_KEY`] in one of the program's own windows besides the main one (Create New Torrent,
/// Preferences, Properties, RSS, Search, Add...): the menu's `win.lock` and the application's
/// shortcut for it reach only the main window, and a modal dialog keeps the key from it. As
/// the window's last handler, after the focused control's own keys (an entry has none for
/// Ctrl+L); the key goes on when the lock is off (D71) or the windows are locked already. Not
/// in the PIN dialogs: a second Set PIN would open over the first.
pub(crate) fn lock_key(window: &gtk::Window) {
    let keys = gtk::ShortcutController::new();
    keys.add_shortcut(gtk::Shortcut::new(
        gtk::ShortcutTrigger::parse_string(LOCK_KEY),
        Some(gtk::CallbackAction::new(|_, _| {
            if locked() || !with_app(|a| ui_lock::enabled(&a.prefs)).unwrap_or(false) {
                return glib::Propagation::Proceed;
            }
            lock_windows();
            glib::Propagation::Stop
        })),
    ));
    window.add_controller(keys);
}

/// Asks for the PIN to show the windows; a prompt already up comes to the front. `minimized`:
/// a locked start with `--minimized`.
fn ask_unlock(minimized: bool) {
    if let Some(w) = LOCK.with(|l| l.borrow().prompt.as_ref().map(|p| p.window.clone())) {
        w.unminimize();
        w.present();
        return;
    }
    let Some(app) = with_app(|a| a.window.application()).flatten() else { return };
    let pin = crate::lock::dialog(
        &app,
        Form::Unlock,
        None,
        |pin, _, _| submit_pin(Form::Unlock, pin, "", ""),
        unlocked,
        prompt_cancelled,
    );
    pin.set_cancel(tray_shown());
    if minimized {
        pin.window.minimize();
    }
    let window = pin.window.clone();
    LOCK.with(|l| l.borrow_mut().prompt = Some(pin));
    window.present();
}

/// What a PIN dialog's OK does (`ui_lock::submit`), saved at once; the `Err` is the dialog's
/// message.
fn submit_pin(form: Form, current: &str, new: &str, repeat: &str) -> Result<(), String> {
    let mut guard = LOCK.with(|l| std::mem::take(&mut l.borrow_mut().guard));
    let now = std::time::Instant::now();
    let done = with_app(|a| {
        let r = ui_lock::submit(form, &mut a.prefs, &mut guard, current, new, repeat, now);
        if r.is_ok() {
            save_prefs(a);
        }
        r
    });
    LOCK.with(|l| l.borrow_mut().guard = guard);
    done.unwrap_or_else(|| Err(tr!(ErrNotRunning).to_owned()))
}

/// The right PIN: the windows come back as they were, then what waited for them.
fn unlocked() {
    LOCKED.with(|l| l.set(false));
    let (hidden, held, sources, magnets) = LOCK.with(|l| {
        let mut l = l.borrow_mut();
        l.prompt = None;
        (
            std::mem::take(&mut l.hidden),
            l.held.take(),
            std::mem::take(&mut l.sources),
            std::mem::replace(&mut l.magnets, false),
        )
    });
    // none was on screen (the window was in the tray, or the program started locked)
    if !crate::lock::show_windows(hidden) {
        show_window();
    }
    if let Some(t) = tray() {
        t.menu_changed();
    }
    for source in sources {
        open(source);
    }
    for f in held {
        f();
    }
    if magnets {
        magnet_dialogs();
    }
    // a newer version found while locked (the window hidden) is asked about once the main
    // window is back; one that was in the tray before the lock keeps it held
    if with_app(|a| a.window.is_visible()) == Some(true) {
        if let Some((v, current)) = HELD_UPDATE.with(|h| h.borrow_mut().take()) {
            glib::idle_add_local_once(move || ask_open_release(&v, &current));
        }
    }
}

/// The prompt's Cancel or close: the torrents handed over meanwhile are dropped. Without a
/// tray it stood in for the main window, and closing it quits, as closing that one would.
fn prompt_cancelled() {
    let dropped = LOCK.with(|l| {
        let mut l = l.borrow_mut();
        l.prompt = None;
        std::mem::take(&mut l.sources)
    });
    drop(dropped);
    if !tray_shown() && !QUITTING.with(Cell::get) {
        quit_app();
    }
}

/// The tray came (`on`) or went while the prompt is up: the prompt has Cancel only with a
/// tray, and one that came takes the place of a minimized prompt the user is not at (a start
/// locked with `--minimized`: `start`). A prompt on screen stays even when it does not have the
/// keyboard yet: at a start the tray often comes before the window manager's focus does.
fn prompt_follows_tray(on: bool, start: bool) {
    let Some(pin) = LOCK.with(|l| l.borrow().prompt.clone()) else { return };
    pin.set_cancel(on);
    if on && !pin.window.is_active() && (start || crate::lock::minimized(&pin.window)) {
        // not a cancel: the torrents handed over keep waiting
        LOCK.with(|l| l.borrow_mut().prompt = None);
        pin.window.destroy();
    }
}

/// A PIN dialog over `parent`, modal (the main window for `None`): Preferences > Advanced >
/// UI Lock's Set, Change and Remove PIN and its switch turned off (D71, over Preferences), and
/// Set PIN for File > Lock Rookparcel without a PIN. Its OK is saved at once and the menu and
/// the tray follow (`pin_changed`), then `done(true)`; Cancel or a close runs `done(false)`.
fn pin_form(form: Form, parent: Option<gtk::Window>, done: impl Fn(bool) + 'static) {
    let Some((window, Some(app))) = with_app(|a| (a.window.clone(), a.window.application())) else {
        return;
    };
    let parent = parent.unwrap_or_else(|| window.upcast());
    let done = Rc::new(done);
    let cancelled = done.clone();
    let pin = crate::lock::dialog(
        &app,
        form,
        Some(&parent),
        move |current, new, repeat| submit_pin(form, current, new, repeat),
        move || {
            pin_changed();
            done(true);
        },
        move || cancelled(false),
    );
    pin.window.present();
}

/// File > Lock Rookparcel (Ctrl+L) is there only while the lock is on (D71): its action is
/// disabled while off, which hides the item (`hidden-when`) and takes the shortcut. The tray's
/// Lock follows whether a PIN is set and the lock is on.
fn pin_changed() {
    let Some((window, on)) = with_app(|a| (a.window.clone(), ui_lock::enabled(&a.prefs))) else {
        return;
    };
    if let Some(a) = window.lookup_action("lock").and_downcast::<gio::SimpleAction>() {
        a.set_enabled(on);
    }
    if let Some(t) = tray() {
        t.menu_changed();
    }
}

/// `--reset-lock`, for a forgotten PIN: with a PIN set, asks whether to remove it (`done(true)`
/// for OK); without one, says there is none (`done(false)`). Over no window: every one may be
/// hidden behind the lock, or none be built yet.
fn ask_reset(app: &gtk::Application, has_pin: bool, done: impl FnOnce(bool) + 'static) {
    let hold = app.hold();
    let d = gtk::AlertDialog::builder().modal(true);
    let d = if has_pin {
        d.message(tr!(LockResetAsk)).buttons([tr!(BtnCancel), tr!(BtnOk)]).cancel_button(0).default_button(1)
    } else {
        d.message(tr!(LockResetNone)).buttons([tr!(BtnOk)]).cancel_button(0).default_button(0)
    };
    d.build().choose(None::<&gtk::Window>, None::<&gio::Cancellable>, move |r| {
        done(has_pin && r == Ok(1));
        drop(hold);
    });
}

/// `--reset-lock` from another start, given to this running one: asked here. OK removes the
/// PIN, which unlocks; then the window comes forward as for any other start (asking for the PIN
/// if it is still locked).
fn reset_lock_running(app: &gtk::Application) {
    let has_pin = with_app(|a| ui_lock::has_pin(&a.prefs)).unwrap_or(false);
    ask_reset(app, has_pin, |remove| {
        if remove {
            with_app(|a| {
                ui_lock::remove(&mut a.prefs);
                save_prefs(a);
            });
            log_line(tr!(LogLockPinRemoved));
            pin_changed();
            if locked() {
                // the prompt goes with the PIN
                if let Some(pin) = LOCK.with(|l| l.borrow_mut().prompt.take()) {
                    pin.window.destroy();
                }
                return unlocked();
            }
        }
        show_window();
    });
}

/// Desktop notifications for downloads that completed (Preferences > UI Settings "Show
/// balloon notifications", µTorrent's tray balloons).
fn notify_completed(names: Vec<String>) {
    let Some((app, on)) = with_app(|a| (a.window.application(), a.prefs.get_bool("ui.balloons", true)))
    else {
        return;
    };
    let Some(app) = app.filter(|_| on) else { return };
    for name in names {
        if crate::remote::is_remote() {
            notify_directly(tr!(BalloonComplete), &name);
            continue;
        }
        let n = gio::Notification::new(tr!(BalloonComplete));
        n.set_body(Some(&name));
        app.send_notification(Some(&format!("complete-{name}")), &n);
    }
}

/// Desktop notifications for the transfer cap's warning and stop (D108), under the same
/// "Show balloon notifications" setting as the completed downloads. They name no torrent, so
/// the UI lock does not hold them back.
fn notify_cap(texts: Vec<String>) {
    let Some((app, on)) = with_app(|a| (a.window.application(), a.prefs.get_bool("ui.balloons", true)))
    else {
        return;
    };
    let Some(app) = app.filter(|_| on) else { return };
    for text in texts {
        if crate::remote::is_remote() {
            notify_directly(tr!(PageTransferCap), &text);
            continue;
        }
        let n = gio::Notification::new(tr!(PageTransferCap));
        n.set_body(Some(&text));
        // one at a time: a stop replaces the warning before it
        app.send_notification(Some("transfer-cap"), &n);
    }
}

/// A desktop notification from `org.freedesktop.Notifications` itself: a remote window
/// (`NON_UNIQUE`) has no bus name of its own, which `GNotification` needs.
fn notify_directly(summary: &str, body: &str) {
    let Ok(bus) = gio::bus_get_sync(gio::BusType::Session, None::<&gio::Cancellable>) else { return };
    let hints = std::collections::HashMap::<String, glib::Variant>::new();
    let args = ("Rookparcel", 0u32, "", summary, body, Vec::<String>::new(), hints, -1i32).to_variant();
    bus.call(
        Some("org.freedesktop.Notifications"),
        "/org/freedesktop/Notifications",
        "org.freedesktop.Notifications",
        "Notify",
        Some(&args),
        None,
        gio::DBusCallFlags::NONE,
        -1,
        None::<&gio::Cancellable>,
        |r| {
            if let Err(e) = r {
                eprintln!("cannot show a notification: {e}");
            }
        },
    );
}

/// Preferences > General "Check association on startup": asks to make Rookparcel the program
/// for `.torrent` files and `magnet:` links when it is not.
fn check_association() {
    let Some(window) = with_app(|a| a.window.clone()) else { return };
    let set = crate::integration::read();
    if set.torrent && set.magnet {
        return;
    }
    let d = gtk::AlertDialog::builder()
        .message(tr!(AskAssociate))
        .buttons([tr!(BtnCancel), tr!(BtnOk)])
        .cancel_button(0)
        .default_button(1)
        .modal(true)
        .build();
    d.choose(Some(&window), None::<&gio::Cancellable>, move |r| {
        if r != Ok(1) {
            return;
        }
        let want = Integration { torrent: true, magnet: true, ..set };
        if let Err(e) = crate::integration::write(&set, &want) {
            error(&tr!(ErrAssociate, error = e), "");
        }
    });
}

/// Preferences > General's Desktop Integration, when the dialog's boxes differ from what is set.
fn apply_integration(o: &Options) {
    let set = crate::integration::read();
    if o.integration.normalized() == set {
        return;
    }
    if let Err(e) = crate::integration::write(&set, &o.integration) {
        error(&tr!(ErrDesktopIntegration, error = e), "");
    }
}

/// Saves the layout, then stops the engine (it saves its state; D47's closing window shows what
/// it waits for).
/// What the main window keeps of itself (columns, sort, panes, tab, size), into `prefs`: at exit,
/// and before Export Backup (D109).
fn store_window(prefs: &mut Prefs, ui: &Ui, window: &gtk::ApplicationWindow) {
    prefs.set_columns(&ui.list.layout());
    prefs.set_sort(ui.list.sort());
    prefs.set("gtk.sidebar", ui.paned.position());
    prefs.set("ui.tab", ui.details.tab().key());
    prefs.set("gtk.split", ui.split.position());
    let (w, h) = window.default_size();
    prefs.set("gtk.width", w);
    prefs.set("gtk.height", h);
    prefs.set_bool("gtk.maximized", window.is_maximized());
}

fn shutdown() {
    let Some(ui) = ui() else { return };
    let app = APP.with(|a| a.borrow_mut().take());
    let Some(mut app) = app else { return };
    store_window(&mut app.prefs, &ui, &app.window);
    if let Err(e) = app.prefs.save() {
        eprintln!("cannot save the settings: {e}");
    }
    if let Err(e) = app.rss.save(&rss_file()) {
        eprintln!("cannot save {}: {e}", rss_file().display());
    }
    app.handle.clear_alert_notify();
    if let Some(s) = app.session.take() {
        // behind the closing window when it takes long; the application lives until it is done
        match app.window.application() {
            Some(gtk_app) => {
                CLOSING.with(|c| c.set(true));
                crate::closing::start(&gtk_app, s.begin_shutdown(), LOGOUT.with(Cell::get));
            }
            None => s.shutdown(),
        }
    }
    UI.with(|u| u.borrow_mut().take());
}

fn on_alerts() {
    let mut errors = Vec::new();
    let mut magnet_ready = false;
    let mut suspend = None;
    // an export waits for it (D109)
    let mut resume_saved = false;
    let mut completed = Vec::new();
    // the transfer cap's warnings and stops (D108), for the desktop notification
    let mut cap_notices = Vec::new();
    // the Files tab's sort order and selection before a file list or progress moved its rows
    let mut files_moved: Option<(u64, FileMarks)> = None;
    // the Peers and the Trackers tab's selected rows' keys before an update re-sorted them
    let mut peers_moved: Option<Vec<String>> = None;
    let mut trackers_moved: Option<Vec<String>> = None;
    let done = with_app(|a| {
        // the alerts a dialog saved while it waited (fetch_trackers) come first
        let mut alerts = properties::take_alerts(&a.handle, &mut a.alerts);
        for alert in alerts.drain(..) {
            // the adapters and the network status (D54)
            rookparcel_frontend::network::on_alert(&alert);
            let label_of = |id| Some(a.list.extra(id).label.to_owned());
            if let Some((id, dir)) =
                a.move_completed.as_mut().and_then(|m| m.on_alert(&alert, &a.handle, label_of))
            {
                let name = a.list.get(id).map(|st| st.name.clone()).unwrap_or_default();
                a.detail.push_log(format!("{} {}", now_hms(), tr!(LogMovingCompleted, name, dir)));
                a.handle.post_torrent_updates();
            }
            // the fake download check (D93), before Run Program, which waits for it; it counts
            // only the files D74 leaves in
            let seed_only = a.scheduler.mode() == Mode::SeedOnly;
            let (prefs, save_path) = (&a.prefs, &a.save_path);
            let outcomes =
                a.checks.on_alert(&alert, &a.handle, || GuiOptions::load(prefs, save_path), seed_only);
            if !outcomes.is_empty() {
                let added = match &alert {
                    Alert::TorrentAdded { name, .. } => Some(name.as_str()),
                    _ => None,
                };
                on_fake_outcomes(a, outcomes, added);
            }
            if a.checks.save(&mut a.prefs) {
                save_prefs(a);
            }
            // Run Program (D67): every alert, it starts the programs itself; a magnet's "added"
            // program waits for its Add dialog's OK, and a torrent's for the fake download check
            // to let it go (D93: never, while it is held)
            let label_of = |id| Some(a.list.extra(id).label.to_owned());
            if let Some(r) = &mut a.run {
                let (awaiting, checks) = (&a.awaiting, &a.checks);
                let held = |id| awaiting.holds(id) || checks.keeps_upload_mode(id);
                for line in r.on_alert_held(&alert, label_of, held) {
                    a.detail.push_log(format!("{} {line}", now_hms()));
                }
            }
            for line in a.torrent_files.on_alert(&alert, &a.torrent_folders, &a.handle) {
                a.detail.push_log(format!("{} {line}", now_hms()));
            }
            // Export .torrent (D73): a failed export to a chosen file gets a box too
            if let Some(done) = a.exports.on_alert(&alert) {
                a.detail.push_log(format!("{} {}", now_hms(), done.log_line()));
                if let (true, Err(e)) = (done.to_file, &done.result) {
                    errors.push((tr!(CannotExport, name = done.name), e.clone()));
                }
            }
            // magnets added without the dialog: their files once known (D74); the file list it
            // asks for is matched below only when the Files tab shows that torrent
            a.excluded.on_alert(&alert, &a.handle);
            if a.excluded.save(&mut a.prefs) {
                save_prefs(a);
            }
            magnet_ready |= a.awaiting.on_alert(&alert, &a.handle, &mut a.prefs);
            a.listen.on_alert(&alert);
            match alert {
                Alert::StateUpdate(v) => {
                    for st in &v {
                        if a.known.insert(st.id) {
                            // restored or added during Seeding only hours
                            if a.scheduler.mode() == Mode::SeedOnly
                                && !st.flags.contains(TorrentFlags::UPLOAD_MODE)
                            {
                                a.handle.torrent(st.id).set_flags(TorrentFlags::UPLOAD_MODE);
                            }
                            // first sight: what only the frontend knows
                            let key = st.info_hashes.key_hex();
                            if let Some(l) = a.prefs.get(&format!("torrent.{key}.label")) {
                                let l = l.to_owned();
                                a.list.set_label(st.id, &l);
                            }
                            // its tags (D76); a name new to the known ones is written back
                            if tags::on_first_sight(&mut a.list, &mut a.prefs, st.id, &key) {
                                save_prefs(a);
                            }
                            if a.prefs.get_bool(&format!("torrent.{key}.paused"), false) {
                                a.list.set_user_paused(st.id, true);
                            }
                        }
                        if !st.is_finished {
                            a.downloading.insert(st.id);
                        }
                        seeding_goal(a, st);
                    }
                    a.list.update(v);
                }
                Alert::SessionStats(s) => {
                    a.stats = s;
                    crate::statistics::update(&a.stats);
                    a.detail.push_speed(s.download_rate, s.upload_rate);
                }
                Alert::TorrentAdded { id, info_hashes, ref name } => {
                    a.detail.push_log(format!("{} {}", now_hms(), tr!(LogAdded, name)));
                    if a.queue_top.remove(&info_hashes.key_hex()) {
                        a.handle.torrent(id).queue_position(QueueMove::Top);
                    }
                    a.handle.post_torrent_updates();
                }
                Alert::AddTorrentFailed { ref name, ref error, .. } => {
                    a.detail.push_log(format!("{} {}", now_hms(), alert.message()));
                    errors.push((tr!(CannotAdd, name), error.to_string()));
                }
                Alert::TorrentRemoved { id, info_hashes } => {
                    a.list.remove(id);
                    a.known.remove(&id);
                    a.downloading.remove(&id);
                    let key = info_hashes.key_hex();
                    a.prefs.remove(&format!("torrent.{key}.label"));
                    tags::forget_torrent(&mut a.prefs, &key);
                    a.prefs.remove(&format!("torrent.{key}.paused"));
                    SeedGoal::forget(&mut a.prefs, &key);
                }
                Alert::RemoteDisconnected { ref message } => {
                    a.detail.push_log(format!("{} {}", now_hms(), alert.message()));
                    let label = crate::remote::get().map_or("", |r| r.label.as_str());
                    a.window.set_title(Some(&tr!(TitleDisconnected, version = profile::version(), label)));
                    errors.push((tr!(ErrRemoteLost, label, message), String::new()));
                }
                Alert::TorrentFinished { id } => {
                    let name = a.list.get(id).map(|st| st.name.clone()).unwrap_or_default();
                    a.detail.push_log(format!("{} {}", now_hms(), tr!(LogFinished, name)));
                    // a download that completed, not a restored or checked seed
                    if a.downloading.remove(&id) {
                        completed.push(name);
                    }
                }
                Alert::FileRenamed { id, .. } | Alert::FileRenameFailed { id, .. } => {
                    let name = a.list.get(id).map(|st| st.name.clone()).unwrap_or_default();
                    a.detail.push_log(format!("{} {name}: {}", now_hms(), alert.message()));
                    // a refused Relocate (the target exists: the engine never overwrites a file)
                    if let Alert::FileRenameFailed { ref error, .. } = alert {
                        errors.push((tr!(CannotRelocate, name), error.to_string()));
                    }
                    if a.detail.id == Some(id) {
                        a.handle.torrent(id).post_file_list();
                    }
                }
                Alert::PeerInfo { id, peers } if a.detail.id == Some(id) => {
                    if peers_moved.is_none() {
                        peers_moved = sorted_list_keys(a, Tab::Peers);
                    }
                    a.detail.set_peers(peers)
                }
                Alert::TrackerList { id, trackers, sources } if a.detail.id == Some(id) => {
                    if trackers_moved.is_none() {
                        trackers_moved = sorted_list_keys(a, Tab::Trackers);
                    }
                    a.detail.set_trackers(trackers, sources)
                }
                Alert::FileList { id, files } if a.detail.id == Some(id) => {
                    if a.detail.file_sort().is_some() && files_moved.is_none() {
                        files_moved = Some((a.detail.file_order(), files_marks(a)));
                    }
                    a.detail.set_files(files);
                }
                Alert::FileProgress { id, done } if a.detail.id == Some(id) => {
                    // only a sort by Done or % moves rows as the download goes on
                    let by_progress = a.detail.file_sort().is_some_and(|(col, _)| col == 2 || col == 3);
                    if by_progress && files_moved.is_none() {
                        files_moved = Some((a.detail.file_order(), files_marks(a)));
                    }
                    a.detail.set_file_done(done);
                }
                Alert::PieceInfo { id, have, availability, downloading } if a.detail.id == Some(id) => {
                    a.detail.have = Some(have);
                    a.detail.availability = availability;
                    a.detail.partial = downloading;
                }
                // the Files tab's piece bars (D84); the tab on screen is redrawn after the
                // alerts in any case
                Alert::PieceHave { id, have } if a.detail.id == Some(id) => {
                    a.detail.set_have(have);
                }
                // standby and hibernation wait for the state on disk
                Alert::ResumeDataSaved => {
                    suspend = a.suspend_pending.take();
                    resume_saved = true;
                }
                Alert::PeerInfo { .. }
                | Alert::TrackerList { .. }
                | Alert::FileList { .. }
                | Alert::FileProgress { .. }
                | Alert::PieceInfo { .. }
                | Alert::PieceHave { .. }
                | Alert::TorrentFile { .. } => {}
                // the mappers' step-by-step chatter stays out of the Logger, as in the Win32 one
                Alert::PortmapLog { .. } => {}
                // kept by `network::on_alert` for Preferences > Connection
                Alert::NetworkAdapters(_) => {}
                // the transfer cap's history (D108), for Preferences and the Speed tab
                Alert::UsageHistory(_) => {}
                // the Logger line in the user's language; a warning and a stop also get a notice
                Alert::TransferCap { event, used, limit } => {
                    let text = rookparcel_frontend::transfer_cap::alert_text(event, used, limit);
                    a.detail.push_log(format!("{} {text}", now_hms()));
                    if event != CapEvent::Cleared {
                        cap_notices.push(text);
                    }
                }
                // on the Trackers tab; the engine logs a private torrent left without a tracker
                Alert::TrackerError { .. } | Alert::ScrapeFailed { .. } => {}
                // "received N peers" after every announce: the Trackers tab has the numbers
                Alert::TrackerReply { .. } | Alert::DhtReply { .. } => {}
                // issue #42: the IP filter's blocks, once per address per period
                other if ip_filter_log::blocked_ip(&other).is_some() => {
                    let ip = ip_filter_log::blocked_ip(&other).unwrap();
                    for line in a.block_log.on_blocked(ip, std::time::Instant::now()) {
                        a.detail.push_log(format!("{} {line}", now_hms()));
                    }
                }
                other => {
                    let name = other.torrent().and_then(|id| a.list.get(id)).map(|st| st.name.clone());
                    a.detail.push_log(match name {
                        Some(n) => format!("{} {n}: {}", now_hms(), other.message()),
                        None => format!("{} {}", now_hms(), other.message()),
                    });
                }
            }
        }
        a.alerts = alerts;
        // the Files tab's rows that show the files selected before they moved
        let files_moved = files_moved
            .filter(|(order, _)| a.detail.file_order() != *order)
            .map(|(_, marks)| a.detail.file_rows_of(&marks));
        // the Peers and the Trackers tab's rows that show the selected ones now (none: gone)
        let lists_moved: Vec<(Tab, Vec<usize>)> =
            [(Tab::Peers, peers_moved), (Tab::Trackers, trackers_moved)]
                .into_iter()
                .filter_map(|(tab, keys)| Some((tab, a.detail.rows_of_keys(tab, &keys?))))
                .collect();
        (files_moved, lists_moved)
    });
    let Some((files_moved, lists_moved)) = done else {
        return;
    };
    refresh();
    // a removed torrent may have been the one shown
    selection_changed();
    refresh_details();
    // a sort moved the Files tab's rows (D78): the selection follows its files, and the list is
    // not scrolled
    if let (Some(rows), Some(ui)) = (files_moved, ui()) {
        ui.details.files_reordered(&rows, None);
    }
    // so did the Peers or the Trackers tab's: the selection follows its peers or trackers
    if let Some(ui) = ui() {
        for (tab, rows) in lists_moved {
            ui.details.list_reordered(tab, &rows, None);
        }
    }
    update_status();
    // while locked, the boxes and the magnets' Add dialogs wait for the unlock, and the
    // completions, which name torrents, are not announced at all (D69)
    for (message, detail) in errors {
        error(&message, &detail);
    }
    if magnet_ready {
        magnet_dialogs();
    }
    if !locked() {
        notify_completed(completed);
    }
    notify_cap(cap_notices);
    if let Some(Err(e)) = suspend.map(shutdown::perform) {
        log_line(&tr!(LogShutdown, what = e.replace('\n', " ")));
        error(&e, "");
    }
    if resume_saved {
        backup::resume_data_saved();
    }
}

/// Rebuilds the list's rows if the view changed (keeping the selection), redraws the cells on
/// screen and the category counts.
fn refresh() {
    let Some(ui) = ui() else { return };
    let Some(ids) = with_app(|a| {
        a.list.refresh();
        a.list.view().iter().map(|id| id.to_raw()).collect::<Vec<_>>()
    }) else {
        return;
    };
    let selected = ui.list.selected();
    if ui.list.model.set_ids(ids) {
        ui.list.select(&selected);
    }
    ui.list.redraw();
    APP.with(|a| {
        if let Ok(a) = a.try_borrow() {
            if let Some(a) = a.as_ref() {
                let feeds: Vec<(FeedId, String)> =
                    a.rss.feeds.iter().map(|f| (f.id, f.name().to_owned())).collect();
                ui.sidebar.update(&a.list, &feeds);
            }
        }
    });
    // a label or feed shown that went away gives the list back to the torrents
    let gone = with_app(|a| match ui.sidebar.current() {
        Pick::Torrents(f) if *a.list.filter() != f => {
            a.list.set_filter(f);
            true
        }
        Pick::Torrents(_) => a.feed_view.is_some(),
        Pick::Feed(_) => false,
    });
    if gone == Some(true) {
        show_feed_items(None);
        refresh();
    }
}

/// The torrent the detail tabs show: the first selected one.
fn selection_changed() {
    let Some(ui) = ui() else { return };
    let id = ui.list.selected().first().copied();
    let changed = with_app(|a| {
        let changed = a.detail.id != id;
        a.detail.select(id);
        if changed {
            a.files_requested = None;
        }
        changed
    });
    if changed == Some(true) {
        ui.details.torrent_changed();
        request_detail();
        ui.details.refresh();
    }
}

/// Asks the engine for what the detail tab on screen needs.
fn request_detail() {
    let Some(tab) = ui().map(|ui| ui.details.tab()) else { return };
    with_app(|a| {
        let Some(id) = a.detail.id else { return };
        let t = a.handle.torrent(id);
        match tab {
            Tab::General | Tab::Pieces => t.post_piece_info(),
            Tab::Trackers => t.post_trackers(),
            Tab::Peers => t.post_peer_info(),
            Tab::Files => {
                if a.files_requested != Some(id) {
                    a.files_requested = Some(id);
                    t.post_file_list();
                }
                t.post_file_progress();
                // only while the piece bars are on (D84)
                let had = a.list.get(id).map(|s| s.num_pieces);
                if a.detail.piece_bars() && a.detail.piece_have_due(had) {
                    t.post_piece_have();
                }
            }
            Tab::Speed | Tab::Logger => {}
        }
    });
}

fn refresh_details() {
    if let Some(ui) = ui() {
        ui.details.refresh();
    }
}

/// Opens `menu` at (x, y) of `widget`, hung off `parent`.
pub(crate) fn popup_menu(menu: &gio::Menu, parent: &gtk::Widget, widget: &gtk::Widget, x: f64, y: f64) {
    let at = widget
        .compute_point(parent, &gtk::graphene::Point::new(x as f32, y as f32))
        .unwrap_or_else(|| gtk::graphene::Point::new(x as f32, y as f32));
    let popover = gtk::PopoverMenu::from_model(Some(menu));
    popover.set_parent(parent);
    popover.set_has_arrow(false);
    popover.set_pointing_to(Some(&gtk::gdk::Rectangle::new(at.x() as i32, at.y() as i32, 1, 1)));
    popover.connect_closed(|p| {
        let p = p.clone();
        // unparent once the menu's action has run
        glib::idle_add_local_once(move || p.unparent());
    });
    popover.popup();
}

/// The main window's title: with "Show current speed in the title bar" µTorrent's
/// `D:… U:… - Rookparcel …`, else the name; set when it changes. A remote window's title names
/// its server (or says it is disconnected) and is left as it is.
fn sync_title(a: &App) {
    if crate::remote::is_remote() {
        return;
    }
    let title = if a.title_speed {
        fmt::title_speed(a.stats.download_rate, a.stats.upload_rate, &profile::name_build())
    } else {
        profile::name_build()
    };
    if a.window.title().as_deref() != Some(title.as_str()) {
        a.window.set_title(Some(&title));
    }
}

fn update_status() {
    let Some(ui) = ui() else { return };
    let Some((texts, has_incoming, net_tip)) = with_app(|a| {
        let s = &a.stats;
        let net = match a.listen.text() {
            Some(t) => t,
            None if s.has_incoming_connections => tr!(NetOk).to_owned(),
            None => tr!(NetNoIncoming).to_owned(),
        };
        let net = rookparcel_frontend::network::with_status(s, net);
        let caps = [true, false]
            .map(|download| limits::in_force(&a.prefs, &a.schedule, a.scheduler.mode(), download));
        let [down, up] = status::bar_rates(s, caps);
        let shutdown = a.auto_shutdown.text();
        let texts = [
            status::net_part(net, [a.scheduler.status_text(), shutdown.as_deref()]),
            tr!(BarDht, count = s.dht_nodes),
            down,
            up,
        ];
        sync_title(a);
        let tip = status::net_tip(rookparcel_frontend::network::tooltip(s), shutdown.as_deref());
        (texts, s.has_incoming_connections, tip)
    }) else {
        return;
    };
    if ui.status[0].tooltip_text().as_deref() != Some(net_tip.as_str()) {
        ui.status[0].set_tooltip_text(Some(&net_tip));
    }
    crate::icons::set_state(&ui.net_icon, network_icon(has_incoming));
    if let Some(t) = tray() {
        t.sync_limits();
        let tip = with_app(|a| {
            let s = &a.stats;
            tr!(
                TrayTip,
                version = profile::version(),
                down = fmt::speed_always(s.download_rate),
                up = fmt::speed_always(s.upload_rate)
            )
        });
        if let Some(tip) = tip {
            t.set_tooltip(&tip);
        }
    }
    for (label, text) in ui.status.iter().zip(texts) {
        if label.text() != text {
            label.set_text(&text);
        }
    }
    // a pack's state icons are read as the rows and this bar first draw them (D91)
    with_app(log_icon_notices);
}

/// The icon pack reader's problems (D91: a pack gone, a file refused) into the Logger. Cheap
/// when there are none, so it runs after every redraw that may have read a pack's file.
fn log_icon_notices(a: &mut App) {
    for n in icon_pack::take_notices() {
        a.detail.push_log(format!("{} {n}", now_hms()));
    }
}

/// A message box over the main window; locked, it waits for the unlock (D69).
fn error(message: &str, detail: &str) {
    if locked() {
        let (message, detail) = (message.to_owned(), detail.to_owned());
        return LOCK.with(|l| l.borrow_mut().held.push_message(Box::new(move || error(&message, &detail))));
    }
    let Some(window) = with_app(|a| a.window.clone()) else { return };
    gtk::AlertDialog::builder().message(message).detail(detail).modal(true).build().show(Some(&window));
}

fn info(message: &str) {
    if locked() {
        let message = message.to_owned();
        return LOCK.with(|l| l.borrow_mut().held.push_message(Box::new(move || info(&message))));
    }
    let Some(window) = with_app(|a| a.window.clone()) else { return };
    gtk::AlertDialog::builder().message(message).modal(true).build().show(Some(&window));
}

// --- actions -------------------------------------------------------------------------------

/// The actions that act while the windows are locked (D69): Quit, as the tray's Exit (no PIN
/// needed), and File > Lock (which does nothing then). The tray and the PIN prompt need none.
const LOCKED_ACTIONS: [&str; 2] = ["quit", "lock"];

/// A new action of the window (`win.`) or the application (`app.`), refused while the windows
/// are locked ([`gate`]). Every action of theirs is made here or by [`stateful_action`].
fn action(name: &str, parameter: Option<&glib::VariantTy>) -> gio::SimpleAction {
    gate(gio::SimpleAction::new(name, parameter), locked)
}

/// [`action`] with a state.
fn stateful_action(
    name: &str,
    parameter: Option<&glib::VariantTy>,
    state: &glib::Variant,
) -> gio::SimpleAction {
    gate(gio::SimpleAction::new_stateful(name, parameter, state), locked)
}

/// The lock's check as `a`'s first handler (G1): while `is_locked`, an activation of anything
/// but [`LOCKED_ACTIONS`] stops there, before the action's own handler, connected after this
/// one. Not only the menus and shortcuts of the hidden window: a GtkApplicationWindow exports
/// its `win.` actions, and the application its `app.` ones, on the session bus
/// (`org.gtk.Actions`), where any program of the session can activate them, so a locked
/// window would otherwise copy magnet links (private trackers' passkeys) to the clipboard,
/// export torrents, make and delete tags, start and remove torrents.
fn gate(a: gio::SimpleAction, is_locked: fn() -> bool) -> gio::SimpleAction {
    a.connect_activate(move |a, _| {
        if is_locked() && !LOCKED_ACTIONS.contains(&a.name().as_str()) {
            a.stop_signal_emission_by_name("activate");
        }
    });
    a
}

fn add_actions(window: &gtk::ApplicationWindow, list: &List) {
    let simple = |name: &str, f: fn()| {
        let a = action(name, None);
        a.connect_activate(move |_, _| f());
        window.add_action(&a);
    };
    simple("add", add_files);
    simple("add-url", add_url);
    simple("create", create_torrent);
    // Ctrl+F: in the Files tab its filter box (D50), elsewhere the toolbar's search box
    simple("find", || {
        if let Some(ui) = ui() {
            if ui.details.focus_in_files() {
                ui.details.files_filter.grab_focus();
            } else {
                ui.search.grab_focus();
            }
        }
    });
    for client in Client::ALL {
        let a = action(&format!("import-{}", client.id()), None);
        a.connect_activate(move |_, _| import_from(client, None));
        // the files and folders are this computer's, not a remote server's
        a.set_enabled(!crate::remote::is_remote());
        window.add_action(&a);
    }
    // so is the profile (D109)
    let backups: [(&str, fn()); 2] =
        [("export-backup", backup::export_backup), ("import-backup", backup::import_backup)];
    for (name, f) in backups {
        let a = action(name, None);
        a.connect_activate(move |_, _| f());
        a.set_enabled(!crate::remote::is_remote());
        window.add_action(&a);
    }
    simple("rss", || show_rss(None));
    // the toolbar search box's menu (`crate::search::toolbar_menu`)
    let search_mode = stateful_action(
        "search-mode",
        Some(glib::VariantTy::STRING),
        &crate::search::Mode::Filter.target().to_variant(),
    );
    search_mode.connect_activate(|_, v| {
        if let Some(t) = v.and_then(|v| v.get::<String>()) {
            set_search_mode(crate::search::Mode::from_target(&t));
        }
    });
    window.add_action(&search_mode);
    simple("search-sources", || {
        let Some(window) = with_app(|a| a.window.clone()) else { return };
        crate::search::show_sources(window.upcast_ref(), Rc::new(SearchHost));
    });
    simple("feed-item-download", download_feed_items);
    for name in ["feed-add", "feed-edit", "feed-toggle", "feed-update", "feed-remove", "feed-rss"] {
        let a = action(name, None);
        a.connect_activate(move |_, _| feed_command(name));
        window.add_action(&a);
    }
    simple("remove", || remove(false));
    simple("remove-data", || remove(true));
    simple("open-folder", || open_folder(&selected()));
    // Ctrl+A: in the Files list the rows its filter shows, elsewhere the torrents
    simple("select-all", || {
        if let Some(ui) = ui() {
            if ui.details.focus_in_files() {
                ui.details.select_all_files();
            } else {
                ui.list.selection.select_all();
            }
        }
    });
    simple("about", about);
    simple("notices", third_party_notices);
    simple("website", || open_uri(update::WEBSITE_URL));
    simple("statistics", || {
        if let Some((window, stats)) = with_app(|a| (a.window.clone(), a.stats)) {
            crate::statistics::show(&window, &stats);
        }
    });
    simple("donate", || {
        if let Some(window) = with_app(|a| a.window.clone()) {
            crate::donate::show(&window);
        }
    });
    simple("whats-new", || show_whats_new(None));
    simple("check-updates", || {
        if with_app(|a| a.updates.start_manual()) == Some(true) {
            start_update_check();
        }
    });
    simple("preferences", preferences);
    simple("setup-guide", setup_guide_later);
    // File > Lock Rookparcel (D69); the PIN is managed in Preferences > Advanced > UI Lock (D71)
    simple("lock", lock_windows);
    simple("properties", show_properties);
    // the torrent menu's Why Suspicious? (D93), on one torrent the fake download check held or
    // marked
    simple("why-suspicious", || {
        if let [id] = selected()[..] {
            review_suspicious(id);
        }
    });
    simple("set-location", set_download_location);
    simple("label-new", || {
        input(tr!(NewLabelTitle), tr!(NewLabelPrompt), "", |l| {
            if !l.is_empty() {
                set_label(&l);
            }
        })
    });
    simple("label-none", || set_label(""));
    let label = stateful_action("label", Some(glib::VariantTy::STRING), &"".to_variant());
    label.connect_activate(|_, v| {
        if let Some(l) = v.and_then(|v| v.get::<String>()) {
            set_label(&l);
        }
    });
    window.add_action(&label);
    // Torrent menu > Tags (D76); the tags' own items (`tag-<i>`) are made by `menu_state`
    simple("tag-new", || {
        input(tr!(NewTagTitle), tr!(NewTagPrompt), "", |name| {
            let ids = selected();
            let r = with_app(|a| {
                let r = tags::add(&mut a.list, &mut a.prefs, &ids, &name);
                save_prefs(a);
                r
            });
            if let Some(Err(e)) = r {
                error(&e.text(), "");
            }
            refresh();
        })
    });
    simple("tag-clear", || {
        let ids = selected();
        with_app(|a| {
            tags::clear(&mut a.list, &mut a.prefs, &ids);
            save_prefs(a);
        });
        refresh();
    });
    // the category list's Tags group (D76): New Tag... only makes the tag, Delete Tag asks first
    simple("tag-create", || {
        input(tr!(NewTagTitle), tr!(NewTagPrompt), "", |name| {
            let r = with_app(|a| {
                let r = tags::create(&mut a.list, &mut a.prefs, &name);
                save_prefs(a);
                r
            });
            if let Some(Err(e)) = r {
                error(&e.text(), "");
            }
            refresh();
        })
    });
    simple("tag-delete", || {
        if let Some(name) = with_app(|a| a.menu_tag.clone()).flatten() {
            delete_tag(name);
        }
    });
    // the selected tag row's delete button and Delete key: that row's tag, asked first
    let delete_row = action(crate::sidebar::DELETE_TAG_ACTION, Some(glib::VariantTy::STRING));
    delete_row.connect_activate(|_, v| {
        if let Some(name) = v.and_then(|v| v.get::<String>()).filter(|n| !n.is_empty()) {
            delete_tag(name);
        }
    });
    window.add_action(&delete_row);
    for (name, download) in [("dl-limit", true), ("ul-limit", false)] {
        let a = stateful_action(name, Some(glib::VariantTy::UINT32), &0u32.to_variant());
        a.connect_activate(move |_, v| {
            if let Some(kib) = v.and_then(|v| v.get::<u32>()) {
                set_limit(download, kib.saturating_mul(1024));
            }
        });
        window.add_action(&a);
    }
    // the status bar's limit menus (`limit_popup`): the global limits, bytes per second
    for (name, download) in LIMIT_ACTIONS.into_iter().zip([true, false]) {
        let a = stateful_action(name, Some(glib::VariantTy::UINT32), &0u32.to_variant());
        a.connect_activate(move |_, v| {
            if let Some(bytes) = v.and_then(|v| v.get::<u32>()) {
                set_global_limit(download, bytes);
            }
        });
        window.add_action(&a);
    }
    let custom = action("limit-custom", None);
    custom.connect_activate(|_, _| preferences_at(Some("bandwidth")));
    window.add_action(&custom);
    // the scheduler's note above them: never enabled, so shown greyed (an item without an
    // action is not)
    let note = action("limit-note", None);
    note.set_enabled(false);
    window.add_action(&note);
    let super_seed = stateful_action("super-seed", None, &false.to_variant());
    super_seed.connect_activate(|_, _| toggle_super_seeding());
    window.add_action(&super_seed);
    // Advanced > Download in Sequential Order, First and Last Pieces First (D73)
    for (name, flag) in FLAG_ITEMS {
        let a = stateful_action(name, None, &false.to_variant());
        a.connect_activate(move |_, _| {
            let ids = selected();
            with_app(|a| actions::toggle_flag(&a.handle, &a.list, &ids, flag));
        });
        window.add_action(&a);
    }
    simple("copy-magnet", copy_magnets);
    simple("export-torrent", export_torrents);
    // Options > Auto Shutdown: one check item per mode, the chosen one checked
    for (i, &mode) in AutoMode::MENU.iter().enumerate() {
        let a = stateful_action(&format!("auto-shutdown-{i}"), None, &(i == 0).to_variant());
        a.connect_activate(move |_, _| {
            with_app(|a| a.auto_shutdown.set_mode(mode));
            update_auto_shutdown_menu();
            update_status();
            warn_of_password(mode.map(|m| m.action));
        });
        window.add_action(&a);
    }
    // the torrent chosen in the torrent menu: shown checked, it does nothing (D116)
    window.add_action(&stateful_action("auto-shutdown-torrent", None, &true.to_variant()));
    for (i, choice) in when_done_items().enumerate() {
        let a = stateful_action(&format!("when-done-{i}"), None, &false.to_variant());
        a.connect_activate(move |_, _| set_when_done(choice));
        window.add_action(&a);
    }
    // Standby, Hibernate and Shut Down need logind; asked once the window is up
    let w = window.downgrade();
    glib::idle_add_local_once(move || {
        let Some(window) = w.upgrade() else { return };
        for (i, m) in AutoMode::MENU.iter().enumerate() {
            let Some(m) = m.filter(|m| m.action.is_power()) else { continue };
            if let Some(a) =
                window.lookup_action(&format!("auto-shutdown-{i}")).and_downcast::<gio::SimpleAction>()
            {
                a.set_enabled(shutdown::available(m.action));
            }
        }
    });
    for (name, folder) in [("file-open", false), ("file-open-folder", true)] {
        let a = action(name, None);
        a.connect_activate(move |_, _| {
            if let Some(row) = ui().and_then(|ui| ui.details.selected_files().first().copied()) {
                open_file(row, folder);
            }
        });
        window.add_action(&a);
    }
    // Tree View (D62), a check item under the Files tab's View ▾ and in its right-click menu;
    // its state follows `show_files_tree`
    let files_tree = stateful_action("files-tree", None, &true.to_variant());
    files_tree.connect_activate(|a, _| {
        let tree = a.state().and_then(|s| s.get::<bool>()).unwrap_or(true);
        set_files_tree(!tree);
    });
    window.add_action(&files_tree);
    // the Files menu's Show Piece Bars check item (D84); its state follows
    // `show_files_piece_bars`
    let piece_bars = stateful_action("files-piece-bars", None, &false.to_variant());
    piece_bars.connect_activate(|a, _| {
        let on = a.state().and_then(|s| s.get::<bool>()).unwrap_or(false);
        set_files_piece_bars(!on);
    });
    window.add_action(&piece_bars);
    // the Peers menu's Resolve Countries check item (D82); its state follows
    // `show_resolve_countries`
    let countries = stateful_action("resolve-countries", None, &false.to_variant());
    countries.connect_activate(|a, _| {
        let on = a.state().and_then(|s| s.get::<bool>()).unwrap_or(false);
        set_resolve_countries(!on);
    });
    window.add_action(&countries);
    // the Peers menu's Show Port Column check item (issue #18); its state follows
    // `show_peers_port`
    let peers_port = stateful_action("peers-port", None, &true.to_variant());
    peers_port.connect_activate(|a, _| {
        let on = a.state().and_then(|s| s.get::<bool>()).unwrap_or(true);
        set_peers_column(false, !on);
    });
    window.add_action(&peers_port);
    // and Show Peer Download Speed (issue #17); its state follows `show_peers_dl`
    let peers_dl = stateful_action("peers-dl", None, &true.to_variant());
    peers_dl.connect_activate(|a, _| {
        let on = a.state().and_then(|s| s.get::<bool>()).unwrap_or(true);
        set_peers_column(true, !on);
    });
    window.add_action(&peers_dl);
    // the detail tables' header menus (issue #24): one check item per column; the first column
    // stays (ticked and greyed), and the Port, Peer dl. and piece bars columns use the actions
    // above
    for tab in Tab::ALL.into_iter().filter(|&t| configurable(t)) {
        for col in 0..column_defs(tab, true).len() {
            if Detail::column_uses_own_pref(tab, col).is_some() {
                continue;
            }
            let required = column_is_required(tab, col);
            let a = stateful_action(&detail_column_action(tab, col), None, &true.to_variant());
            a.set_enabled(!required);
            a.connect_activate(move |a, _| {
                let on = a.state().and_then(|s| s.get::<bool>()).unwrap_or(true);
                set_detail_column(tab, col, !on);
            });
            window.add_action(&a);
        }
    }
    let relocate = action("file-relocate", None);
    relocate.connect_activate(|_, _| {
        if let Some(row) = ui().and_then(|ui| ui.details.selected_files().first().copied()) {
            relocate_file(row);
        }
    });
    window.add_action(&relocate);
    // None: Prioritize by File Order
    let prios = PRIORITIES.iter().enumerate().map(|(i, &(_, prio))| (format!("file-prio-{i}"), Some(prio)));
    for (name, prio) in prios.chain([("file-by-order".to_owned(), None)]) {
        let a = action(&name, None);
        a.connect_activate(move |_, _| {
            let Some(rows) = ui().map(|ui| ui.details.selected_files()) else { return };
            with_app(|a| {
                let Some(id) = a.detail.id else { return };
                let t = a.handle.torrent(id);
                // by file order takes the whole torrent while the filter hides some (D50)
                // a folder of the tree stands for its (shown) files (D62)
                let files: Vec<u32> = if prio.is_none() && a.detail.file_filter.is_on() {
                    a.detail.all_files()
                } else {
                    a.detail.file_indexes(&rows)
                };
                let set = match prio {
                    Some(prio) => files.into_iter().map(|f| (f, prio)).collect(),
                    None => rookparcel_frontend::detail::by_file_order(&files),
                };
                for (f, prio) in set {
                    t.set_file_priority(f, prio);
                }
                // read the list back to show the new priorities
                a.files_requested = None;
            });
            request_detail();
        });
        window.add_action(&a);
    }
    for name in [
        "start",
        "force-start",
        "pause",
        "stop",
        "queue-up",
        "queue-down",
        "queue-top",
        "queue-bottom",
        "recheck",
        "reannounce",
    ] {
        let a = action(name, None);
        let n = name.to_owned();
        a.connect_activate(move |_, _| torrent_action(&n));
        window.add_action(&a);
    }
    // the header's menu: one check item per column; the same menu is Options > Columns
    for (column, col) in &list.columns {
        let action = stateful_action(&column_action(*column), None, &col.is_visible().to_variant());
        // Name always shows (Win32 greys it, the Mac leaves it out): a ticked item that is greyed
        if *column == Column::Name {
            col.set_visible(true);
            action.set_state(&true.to_variant());
            action.set_enabled(false);
        }
        let col = col.clone();
        action.connect_activate(move |a, _| {
            let on = !a.state().and_then(|s| s.get::<bool>()).unwrap_or(true);
            a.set_state(&on.to_variant());
            col.set_visible(on);
        });
        window.add_action(&action);
    }
    let columns = COLUMNS_MENU.with(|m| m.borrow_mut().get_or_insert_with(gio::Menu::new).clone());
    fill_columns(&columns, list.columns.iter().map(|&(c, _)| c));
    for (_, col) in &list.columns {
        col.set_header_menu(Some(&columns));
    }
}

fn selected() -> Vec<TorrentId> {
    ui().map(|ui| ui.list.selected()).unwrap_or_default()
}

fn torrent_action(name: &str) {
    let mut ids = selected();
    // Start on a torrent the fake download check holds opens its reasons instead (one), or
    // leaves it held (several, D93)
    if matches!(name, "start" | "force-start") {
        let held: Vec<TorrentId> =
            with_app(|a| ids.iter().copied().filter(|&t| a.checks.is_held(t)).collect()).unwrap_or_default();
        if let ([one], [_]) = (&held[..], &ids[..]) {
            review_suspicious(*one);
            return;
        }
        ids.retain(|t| !held.contains(t));
    }
    with_app(|a| {
        // moving several up or to the top keeps their order: the first one goes last
        let ids: Vec<TorrentId> =
            if matches!(name, "queue-up" | "queue-top") { ids.iter().rev().copied().collect() } else { ids };
        for id in ids {
            let t = a.handle.torrent(id);
            match name {
                "start" => {
                    actions::start(&t);
                    set_paused(a, id, false);
                }
                "force-start" => {
                    actions::force_start(&t);
                    set_paused(a, id, false);
                }
                "pause" => {
                    actions::stop(&t);
                    set_paused(a, id, true);
                }
                "stop" => {
                    actions::stop(&t);
                    set_paused(a, id, false);
                }
                "queue-up" => t.queue_position(QueueMove::Up),
                "queue-down" => t.queue_position(QueueMove::Down),
                "queue-top" => t.queue_position(QueueMove::Top),
                "queue-bottom" => t.queue_position(QueueMove::Bottom),
                "recheck" => {
                    // a held torrent is not started (D93): its check runs once the review lets it go
                    let stopped = a.list.get(id).is_some_and(|s| s.flags.contains(TorrentFlags::PAUSED));
                    actions::recheck(&t, stopped && !a.checks.is_held(id));
                    if stopped {
                        set_paused(a, id, false);
                    }
                }
                "reannounce" => t.force_reannounce(),
                _ => {}
            }
        }
        a.handle.post_torrent_updates();
    });
}

/// The context menu's Properties: the Torrent Properties dialog for the selected torrents; OK
/// applies what changed to each one.
fn show_properties() {
    let ids = selected();
    let Some(Some((window, title, props))) = with_app(|a| {
        let ids: Vec<TorrentId> = ids.iter().copied().filter(|&id| a.list.get(id).is_some()).collect();
        if ids.is_empty() {
            return None;
        }
        let trackers =
            properties::fetch_trackers(&a.handle, &ids, &mut a.alerts, std::time::Duration::from_secs(2));
        let mut items = Vec::new();
        let mut names = Vec::new();
        for id in &ids {
            let Some(st) = a.list.get(*id) else { continue };
            let mut t = TorrentProps::new(st, trackers.get(id).map(Vec::as_slice), &a.prefs);
            t.private = a.handle.torrent(*id).metadata().is_some_and(|m| m.private);
            items.push(t);
            names.push(st.name.clone());
        }
        let defaults = GuiOptions::load(&a.prefs, &a.save_path).property_defaults();
        Some((a.window.clone(), crate::properties::title(&names), Properties::load(&items, defaults)))
    }) else {
        return;
    };
    // the alerts popped while waiting for the tracker lists
    glib::idle_add_local_once(on_alerts);
    crate::properties::show(&window, &title, props, move |changes| {
        let Some(changes) = changes.filter(|c| !c.is_empty()) else { return };
        with_app(|a| {
            let defaults = GuiOptions::load(&a.prefs, &a.save_path).property_defaults();
            for &id in &ids {
                let Some(st) = a.list.get(id) else { continue };
                let key = st.info_hashes.key_hex();
                changes.apply(&a.handle.torrent(id));
                changes.store(&mut a.prefs, &key, &defaults);
            }
            save_prefs(a);
            a.handle.post_torrent_updates();
        });
        request_detail();
    });
}

/// Torrent menu > Tags > a tag's item (`win.tag-<i>`, D76): on for every selected torrent, or
/// off when they all have it.
fn toggle_tag(i: usize) {
    let ids = selected();
    with_app(|a| {
        if let Some(name) = a.menu_tags.get(i).cloned() {
            tags::toggle(&mut a.list, &mut a.prefs, &ids, &name);
            save_prefs(a);
        }
    });
    refresh();
}

/// The category list's menu on the Tags group (D76): New Tag... and Delete Tag (`win.tag-delete`
/// is enabled for a tag's row only).
fn tag_group_menu() -> gio::Menu {
    let menu = gio::Menu::new();
    let actions = gio::Menu::new();
    item(&actions, tr!(MenuNewTag), "win.tag-create");
    item(&actions, tr!(MenuDeleteTag), "win.tag-delete");
    menu.append_section(None, &actions);
    menu
}

/// The Tags group's Delete Tag (D76): after asking, `name` (the tag the menu was opened on, or
/// the selected tag row's) is no longer known and every torrent loses it; a list filtered by it
/// shows all torrents again.
fn delete_tag(name: String) {
    let Some(window) = with_app(|a| a.window.clone()) else { return };
    let d = gtk::AlertDialog::builder()
        .message(tr!(AskDeleteTag, name = name.as_str()))
        .buttons([tr!(BtnCancel), tr!(BtnOk)])
        .cancel_button(0)
        .default_button(1)
        .modal(true)
        .build();
    d.choose(Some(&window), None::<&gio::Cancellable>, move |r| {
        if r != Ok(1) {
            return;
        }
        with_app(|a| {
            if tags::delete(&mut a.list, &mut a.prefs, &name) {
                save_prefs(a);
            }
        });
        // the sidebar follows the list's filter (All when the deleted tag was shown)
        refresh();
    });
}

fn set_label(label: &str) {
    let ids = selected();
    with_app(|a| {
        for id in ids {
            a.list.set_label(id, label);
            if let Some(st) = a.list.get(id) {
                let key = format!("torrent.{}.label", st.info_hashes.key_hex());
                if label.is_empty() {
                    a.prefs.remove(&key);
                } else {
                    a.prefs.set(&key, label);
                }
            }
        }
        save_prefs(a);
    });
    refresh();
}

/// The window's actions of the global download and upload limits ([`limit_popup`]).
const LIMIT_ACTIONS: [&str; 2] = ["global-dl-limit", "global-ul-limit"];

/// A click on the status bar's download or upload part: the global limit's menu at (x, y) of
/// `widget` ([`limits::menu`]), the scheduler's note greyed on top while it limits (and the
/// choices greyed with it), then Custom..., which opens Preferences > Bandwidth.
fn limit_popup(download: bool, widget: &gtk::Widget, x: f64, y: f64) {
    let Some((m, window)) =
        with_app(|a| (limits::menu(&a.prefs, a.scheduler.mode(), download), a.window.clone()))
    else {
        return;
    };
    let name = LIMIT_ACTIONS[usize::from(!download)];
    // the check mark is the action's state, the greying its being enabled
    if let Some(a) = window.lookup_action(name).and_downcast::<gio::SimpleAction>() {
        let configured = m.choices.iter().find(|c| c.checked).map_or(0, |c| c.bytes);
        a.set_state(&configured.to_variant());
        a.set_enabled(m.enabled);
    }
    let menu = gio::Menu::new();
    if let Some(note) = m.note {
        let notes = gio::Menu::new();
        notes.append(Some(note), Some("win.limit-note"));
        menu.append_section(None, &notes);
    }
    let choices = gio::Menu::new();
    for c in &m.choices {
        let i = gio::MenuItem::new(Some(&c.text), None);
        i.set_action_and_target_value(Some(&format!("win.{name}")), Some(&c.bytes.to_variant()));
        choices.append_item(&i);
    }
    menu.append_section(None, &choices);
    let custom = gio::Menu::new();
    custom.append(Some(&gtk_mnemonic(m.custom)), Some("win.limit-custom"));
    menu.append_section(None, &custom);
    popup_menu(&menu, widget, widget, x, y);
}

/// A choice of [`limit_popup`] or the tray's Set Download/Upload Limit: the global limit,
/// stored and applied as Preferences' OK does (through the scheduler; a remote window's server
/// gets it with its settings).
fn set_global_limit(download: bool, bytes: u32) {
    with_app(|a| {
        let mut o = Options::load(&a.prefs, &a.save_path);
        limits::set(&mut o, download, bytes);
        // saved by `apply_options`; not Preferences' confirmation of every setting (D70)
        apply_options(a, &o);
    });
    update_status();
}

/// Bandwidth Allocation: the selected torrents' download or upload limit (bytes per second).
fn set_limit(download: bool, bytes: u32) {
    let ids = selected();
    with_app(|a| {
        for id in ids {
            let t = a.handle.torrent(id);
            if download {
                t.set_download_limit(bytes);
            } else {
                t.set_upload_limit(bytes);
            }
        }
        a.handle.post_torrent_updates();
    });
}

/// Advanced > Initial Seeding: on for all unless every selected torrent has it, as in µTorrent.
fn toggle_super_seeding() {
    let ids = selected();
    with_app(|a| {
        let (_, on) = super_seed_state(a, &ids);
        for id in ids {
            let t = a.handle.torrent(id);
            if on {
                t.unset_flags(TorrentFlags::SUPER_SEEDING);
            } else {
                t.set_flags(TorrentFlags::SUPER_SEEDING);
            }
        }
        a.handle.post_torrent_updates();
    });
}

/// Copy Magnet Link: the selected torrents' magnet links on the clipboard, one per line, with
/// their trackers when the engine lists them within 2 s (D73).
fn copy_magnets() {
    let ids = selected();
    let Some((window, text)) = with_app(|a| {
        let wait = std::time::Duration::from_secs(2);
        let text = export::magnet_links(&a.handle, &a.list, &ids, &mut a.alerts, wait);
        (a.window.clone(), text)
    }) else {
        return;
    };
    // the alerts popped while waiting for the tracker lists
    glib::idle_add_local_once(on_alerts);
    if !text.is_empty() {
        WidgetExt::display(&window).clipboard().set_text(&text);
    }
}

/// Export .torrent: one torrent to a file chosen in a Save dialog, several into a chosen folder
/// (D73). Magnets still without their metadata are left out; the files are written when the
/// engine hands them over (`on_alerts`).
fn export_torrents() {
    let ids = selected();
    let Some(Some((window, torrents))) = with_app(|a| {
        let torrents: Vec<(TorrentId, String)> = ids
            .iter()
            .filter_map(|&id| a.list.get(id).filter(|s| s.has_metadata).map(|s| (id, s.name.clone())))
            .collect();
        (!torrents.is_empty()).then(|| (a.window.clone(), torrents))
    }) else {
        return;
    };
    let single = (torrents.len() == 1).then(|| torrents[0].1.clone());
    let request = move |target: ExportTarget| {
        with_app(|a| a.exports.request(&a.handle, &torrents, &target));
    };
    match single {
        Some(name) => {
            let filter = gtk::FileFilter::new();
            filter.set_name(Some(tr!(FilterTorrents)));
            filter.add_pattern("*.torrent");
            let filters = gio::ListStore::new::<gtk::FileFilter>();
            filters.append(&filter);
            let dialog = gtk::FileDialog::builder()
                .title(lang::plain(tr!(ExportTitle)))
                .modal(true)
                .filters(&filters)
                .initial_name(export::export_file_name(&name))
                .build();
            // the file chooser asks before replacing a file
            dialog.save(Some(&window), None::<&gio::Cancellable>, move |r| {
                if let Some(path) = r.ok().and_then(|f| f.path()) {
                    request(ExportTarget::File(path));
                }
            });
        }
        None => {
            let dialog = gtk::FileDialog::builder().title(tr!(ExportFolderTitle)).modal(true).build();
            dialog.select_folder(Some(&window), None::<&gio::Cancellable>, move |r| {
                if let Some(dir) = r.ok().and_then(|f| f.path()) {
                    request(ExportTarget::Folder(dir));
                }
            });
        }
    }
}

/// Advanced > Set Download Location: a folder, then the selected torrents' files move there
/// (µTorrent 2.2.1 moves them; files already there are replaced, libtorrent's default).
fn set_download_location() {
    let ids = selected();
    let found = with_app(|a| {
        let st = a.list.get(*ids.first()?)?;
        Some((a.window.clone(), st.save_path.clone()))
    });
    let Some(Some((window, start))) = found else { return };
    let move_to = move |dir: String| {
        if dir.is_empty() {
            return;
        }
        with_app(|a| {
            for &id in &ids {
                let Some(st) = a.list.get(id) else { continue };
                if same_dir(&st.save_path, &dir) {
                    continue;
                }
                let name = st.name.clone();
                a.handle.torrent(id).move_storage(dir.clone(), MoveFlags::AlwaysReplaceFiles);
                a.detail.push_log(format!("{} {}", now_hms(), tr!(LogMovingTo, name, dir)));
            }
            a.handle.post_torrent_updates();
        });
        refresh_details();
    };
    if crate::remote::is_remote() {
        // a folder on the server, typed (the Web UI's question)
        let text = tr!(WebSetLocation);
        let (title, prompt) = text.split_once("\n\n").unwrap_or((text, text));
        return input(title, prompt, &start, move_to);
    }
    let dialog = gtk::FileDialog::builder().title(tr!(PickLocation)).modal(true).build();
    if std::path::Path::new(&start).is_dir() {
        dialog.set_initial_folder(Some(&gio::File::for_path(&start)));
    }
    dialog.select_folder(Some(&window), None::<&gio::Cancellable>, move |r| {
        if let Some(dir) = r.ok().and_then(|f| f.path()) {
            move_to(dir.to_string_lossy().into_owned());
        }
    });
}

fn set_paused(a: &mut App, id: TorrentId, paused: bool) {
    a.list.set_user_paused(id, paused);
    if let Some(st) = a.list.get(id) {
        let key = format!("torrent.{}.paused", st.info_hashes.key_hex());
        if paused {
            a.prefs.set_bool(&key, true);
        } else {
            a.prefs.remove(&key);
        }
    }
}

fn remove(with_data: bool) {
    let ids = selected();
    if ids.is_empty() {
        return;
    }
    let Some((window, confirm, names)) = with_app(|a| {
        let gui = GuiOptions::load(&a.prefs, &a.save_path);
        let names: Vec<String> =
            ids.iter().filter_map(|id| a.list.get(*id).map(|s| s.name.clone())).collect();
        (a.window.clone(), gui.confirm_delete || with_data, names)
    }) else {
        return;
    };
    let flags = if with_data {
        RemoveFlags::DELETE_FILES | RemoveFlags::DELETE_PARTFILE
    } else {
        RemoveFlags::DELETE_PARTFILE
    };
    let go = move || {
        with_app(|a| {
            for id in &ids {
                a.handle.remove_torrent(*id, flags);
            }
        });
    };
    if !confirm {
        go();
        return;
    }
    let message = match (names.as_slice(), with_data) {
        ([name], false) => tr!(AskRemove, name),
        ([name], true) => tr!(AskRemoveData, name),
        (_, false) => tr!(AskRemoveMany, count = names.len()),
        (_, true) => tr!(AskRemoveDataMany, count = names.len()),
    };
    let d = gtk::AlertDialog::builder()
        .message(message)
        .detail(if with_data { tr!(RemoveDeletesDataTrash) } else { tr!(RemoveKeepsData) })
        .buttons([tr!(BtnCancel), tr!(BtnRemove)])
        .cancel_button(0)
        .default_button(1)
        .modal(true)
        .build();
    d.choose(Some(&window), None::<&gio::Cancellable>, move |r| {
        if r == Ok(1) {
            go();
        }
    });
}

/// Why Suspicious? (D93): the reasons the fake download check gave for `id` and what to do. A
/// held torrent can skip the flagged files (when that leaves something it passes), download
/// anyway (asked again) or be removed; a marked one can lose its warning or be removed.
fn review_suspicious(id: TorrentId) {
    use fake_hold::Choice;
    let Some((window, r)) = with_app(|a| {
        let r = a.checks.review(id, a.list.get(id).map_or("", |st| st.name.as_str()))?;
        Some((a.window.clone(), r))
    })
    .flatten() else {
        return;
    };
    let shown = r.clone();
    review_window(&window.clone(), &shown, move |picked| {
        let Some(&(choice, _)) = r.choices.get(picked) else {
            return;
        };
        match choice {
            Choice::Close => {}
            // asked again first
            Choice::Anyway => {
                let confirm = gtk::AlertDialog::builder()
                    .message(r.confirm_anyway())
                    .buttons([lang::plain(tr!(BtnCancel)), lang::plain(tr!(FcDownloadAnyway))])
                    .cancel_button(0)
                    .default_button(0)
                    .modal(true)
                    .build();
                confirm.choose(Some(&window), None::<&gio::Cancellable>, move |r| {
                    if r == Ok(1) {
                        suspicious_chosen(id, Choice::Anyway);
                    }
                });
            }
            _ => suspicious_chosen(id, choice),
        }
    });
}

/// Why Suspicious?'s window over `parent` (D93): the heading in bold, the reasons, Show the
/// Files (closed: the files, those the reasons name first), the note and a button per choice.
/// `chosen` gets the button's index; the last choice (Keep on Hold, Close) also answers
/// Escape and the close box. No button is the default: Enter lets nothing go.
fn review_window(parent: &gtk::ApplicationWindow, r: &fake_hold::Review, chosen: impl Fn(usize) + 'static) {
    let window = gtk::Window::builder()
        .title(tr!(FcTitle))
        .modal(true)
        .transient_for(parent)
        .default_width(480)
        .build();
    let body = gtk::Box::new(gtk::Orientation::Vertical, 8);
    body.set_margin_top(12);
    body.set_margin_bottom(12);
    body.set_margin_start(12);
    body.set_margin_end(12);
    let text = |s: &str| {
        let l = gtk::Label::new(Some(s));
        l.set_xalign(0.0);
        l.set_wrap(true);
        l.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        l.set_max_width_chars(60);
        l.set_selectable(true);
        l
    };
    let heading = text(&r.heading);
    let attrs = gtk::pango::AttrList::new();
    attrs.insert(gtk::pango::AttrInt::new_weight(gtk::pango::Weight::Bold));
    heading.set_attributes(Some(&attrs));
    body.append(&heading);
    body.append(&text(&r.reasons_text()));
    if !r.files.is_empty() {
        // one line per file, cut in the middle when long (the name's end, its type, stays in
        // sight; the tooltip has it whole): a wrapped label in a scrolled window is measured
        // too short and cut off
        let files = gtk::Box::new(gtk::Orientation::Vertical, 2);
        files.set_margin_start(12);
        let mut height = 0;
        for f in &r.files {
            let line = f.line();
            let l = gtk::Label::new(Some(&line));
            l.set_xalign(0.0);
            l.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
            l.set_tooltip_text(Some(&line));
            height += l.measure(gtk::Orientation::Vertical, -1).1 + 2;
            files.append(&l);
        }
        // an open window grows only to its contents' minimum: the list asks for its lines'
        // height (up to 260 px, then it scrolls) as its minimum
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .min_content_height(height.min(260))
            .max_content_height(260)
            .child(&files)
            .build();
        let inside = gtk::Box::new(gtk::Orientation::Vertical, 4);
        inside.append(&scroll);
        if r.more > 0 {
            let more = text(&tr!(FcMoreFiles, count = r.more));
            more.set_margin_start(12);
            inside.append(&more);
        }
        let expander = gtk::Expander::new(Some(&r.files_label()));
        expander.set_child(Some(&inside));
        body.append(&expander);
    }
    let note = text(tr!(FcNote));
    note.add_css_class("dim-label");
    body.append(&note);
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    buttons.set_halign(gtk::Align::End);
    buttons.set_margin_top(6);
    let chosen = Rc::new(chosen);
    // set once a button decided: the close that follows is no Escape
    let finished = Rc::new(Cell::new(false));
    let last = r.choices.len().saturating_sub(1);
    for (i, (_, label)) in r.choices.iter().enumerate() {
        let b = gtk::Button::with_label(&lang::plain(label));
        let (w, c, f) = (window.downgrade(), chosen.clone(), finished.clone());
        b.connect_clicked(move |_| {
            f.set(true);
            if let Some(w) = w.upgrade() {
                w.close();
            }
            c(i);
        });
        buttons.append(&b);
    }
    body.append(&buttons);
    window.set_child(Some(&body));
    let keys = gtk::EventControllerKey::new();
    let w = window.downgrade();
    keys.connect_key_pressed(move |_, key, _, _| {
        if key != gtk::gdk::Key::Escape {
            return glib::Propagation::Proceed;
        }
        if let Some(w) = w.upgrade() {
            w.close();
        }
        glib::Propagation::Stop
    });
    window.add_controller(keys);
    window.connect_close_request(move |_| {
        if !finished.replace(true) {
            chosen(last);
        }
        glib::Propagation::Proceed
    });
    // the keyboard starts on the last button, which lets nothing go
    GtkWindowExt::set_focus(&window, buttons.last_child().as_ref());
    window.present();
}

/// Carries out Why Suspicious?'s `choice` on `id` (D93), but Close.
fn suspicious_chosen(id: TorrentId, choice: fake_hold::Choice) {
    use fake_hold::Choice;
    with_app(|a| {
        match choice {
            // the files stay: nothing of a held torrent was downloaded, and a marked one's are
            // the user's to judge
            Choice::Remove => a.handle.remove_torrent(id, RemoveFlags::DELETE_PARTFILE),
            Choice::Close => return,
            _ => {
                let seed_only = a.scheduler.mode() == Mode::SeedOnly;
                if a.checks.choose(id, choice, &a.handle, seed_only) && choice != Choice::Clear {
                    // started: no pause mark of ours keeps it stopped
                    set_paused(a, id, false);
                }
            }
        }
        let level = a.checks.level(id);
        a.list.set_fake_mark(id, level);
        // the check's mark, and the pause mark taken off
        a.checks.save(&mut a.prefs);
        save_prefs(a);
        a.handle.post_torrent_updates();
    });
    refresh();
    refresh_details();
}

fn open_folder(ids: &[TorrentId]) {
    // (a remote window's double click on a finished torrent does nothing, as the Web UI's)
    if crate::remote::is_remote() {
        return;
    }
    let Some((window, path)) = with_app(|a| {
        let st = a.list.get(*ids.first()?)?;
        // a single-file torrent still downloading is `name.!ut` on disk (D77)
        Some((a.window.clone(), on_disk_path(&PathBuf::from(&st.save_path).join(&st.name))))
    })
    .flatten() else {
        return;
    };
    let launcher = gtk::FileLauncher::new(Some(&gio::File::for_path(&path)));
    launcher.open_containing_folder(Some(&window), None::<&gio::Cancellable>, |r| {
        if let Err(e) = r {
            eprintln!("cannot open the folder: {e}");
        }
    });
}

/// The Files tab's Open (a double click, Enter, the menu) and Open Containing Folder for its
/// row `row`. Open hands the file (or the tree's folder) to its default program; a file not on
/// disk yet does nothing.
/// The folder shows the file once it exists, else the nearest folder inside the save path that
/// does.
fn open_file(row: usize, folder: bool) {
    if crate::remote::is_remote() {
        return;
    }
    let Some((window, save, path)) = with_app(|a| {
        let st = a.list.get(a.detail.id?)?;
        Some((a.window.clone(), PathBuf::from(&st.save_path), a.detail.file_path(row, &st.save_path)?))
    })
    .flatten() else {
        return;
    };
    // an unfinished file may be `name.!ut` (or a qBittorrent `.!qB`) on disk (D77)
    let path = on_disk_path(&path);
    let done = |r: Result<(), glib::Error>| {
        if let Err(e) = r {
            eprintln!("cannot open the file: {e}");
        }
    };
    if folder && path.exists() {
        let launcher = gtk::FileLauncher::new(Some(&gio::File::for_path(&path)));
        launcher.open_containing_folder(Some(&window), None::<&gio::Cancellable>, done);
    } else if folder {
        let shown = path.ancestors().skip(1).take_while(|p| p.starts_with(&save)).find(|p| p.is_dir());
        let launcher = gtk::FileLauncher::new(Some(&gio::File::for_path(shown.unwrap_or(&save))));
        launcher.launch(Some(&window), None::<&gio::Cancellable>, done);
    } else if path.is_file() || path.is_dir() {
        // a folder of the tree (D62) opens in the file manager
        let launcher = gtk::FileLauncher::new(Some(&gio::File::for_path(&path)));
        launcher.launch(Some(&window), None::<&gio::Cancellable>, done);
    }
}

/// The Files tab's Relocate for its row `row`: the file moves where the user picks, or, when it
/// is not on disk, the torrent looks for it there (a Force Re-check counts what is there).
fn relocate_file(row: usize) {
    if crate::remote::is_remote() {
        return;
    }
    let Some((window, id, file, path)) = with_app(|a| {
        let id = a.detail.id?;
        let st = a.list.get(id)?;
        Some((a.window.clone(), id, a.detail.file_index(row)?, a.detail.file_path(row, &st.save_path)?))
    })
    .flatten() else {
        return;
    };
    let mut dialog = gtk::FileDialog::builder().title(tr!(PickRelocate)).modal(true);
    if let Some(name) = path.file_name() {
        dialog = dialog.initial_name(name.to_string_lossy().as_ref());
    }
    let dialog = dialog.build();
    if let Some(dir) = path.parent().filter(|d| d.is_dir()) {
        dialog.set_initial_folder(Some(&gio::File::for_path(dir)));
    }
    // the file chooser asks before "replacing" a file; the engine never overwrites one
    dialog.save(Some(&window), None::<&gio::Cancellable>, move |r| {
        let Some(to) = r.ok().and_then(|f| f.path()).filter(|to| *to != path) else { return };
        with_app(|a| {
            a.handle.torrent(id).rename_file(file, to.to_string_lossy().into_owned());
            a.files_requested = None;
        });
        request_detail();
    });
}

fn add_files() {
    let Some(window) = with_app(|a| a.window.clone()) else { return };
    let filter = gtk::FileFilter::new();
    filter.set_name(Some(tr!(FilterTorrents)));
    filter.add_pattern("*.torrent");
    filter.add_mime_type("application/x-bittorrent");
    let filters = gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&filter);
    let dialog = gtk::FileDialog::builder().title(tr!(PickTorrent)).modal(true).filters(&filters).build();
    dialog.open_multiple(Some(&window), None::<&gio::Cancellable>, |r| {
        let Ok(files) = r else { return };
        when_unlocked(move || {
            let mut paths = Vec::new();
            for f in files.iter::<gio::File>().flatten() {
                if let Some(path) = f.path() {
                    paths.push(path);
                } else {
                    let uri = f.uri();
                    if uri.starts_with("http://") || uri.starts_with("https://") {
                        download(uri.to_string());
                    }
                }
            }
            batch::open_files(paths);
        });
    });
}

/// A `magnet:` link or the `http(s)://` URL of a `.torrent`.
fn open_link(link: String) {
    if link.starts_with("magnet:") {
        add_magnet(link);
    } else {
        download(link);
    }
}

/// A `.torrent`'s contents, through the Add New Torrent dialog unless Preferences turned it off
/// (files the engine cannot read are handed to it anyway, so it reports why).
fn add_torrent_file(bytes: Vec<u8>) {
    let Some((window, show, setup)) = with_app(|a| {
        let gui = GuiOptions::load(&a.prefs, &a.save_path);
        let setup = add::Setup::new(&gui, &a.prefs, labels(a));
        (a.window.clone(), gui.show_add_dialog, setup)
    }) else {
        return;
    };
    let ti = match TorrentInfo::from_bytes(&bytes) {
        Ok(ti) if show => ti,
        _ => return add(TorrentSource::TorrentFile(bytes)),
    };
    let key = ti.info_hashes().key_hex();
    if with_app(|a| in_list(a, &key).is_some()) == Some(true) {
        info(&tr!(InfoAlreadyInList, name = ti.name()));
        return;
    }
    let ti2 = ti.clone();
    let fake_check = setup.fake_check;
    crate::add::show(&window, &ti, setup, move |choice| {
        let Some(choice) = choice else { return };
        with_app(|a| {
            add::remember_dir(&mut a.prefs, &choice.save_path);
            // what the fake download check finds in the files chosen only marks it (D93), once
            // the engine has it; saved below
            if fake_check && !crate::remote::is_remote() {
                let v = fake_hold::verdict_of(&ti2, &choice.file_priorities);
                a.checks.record(&key, None, v, choice.file_priorities.clone());
                a.checks.save(&mut a.prefs);
            }
            if !choice.label.is_empty() {
                // picked up when the torrent first shows up in the list, like a restored label
                a.prefs.set(&format!("torrent.{key}.label"), &choice.label);
            }
            if choice.top_of_queue {
                a.queue_top.insert(key);
            }
            save_prefs(a);
            let mut p = AddTorrentParams::new(TorrentSource::TorrentFile(bytes), a.save_path.clone());
            GuiOptions::load(&a.prefs, &a.save_path).apply_to_new(&mut p);
            choice.apply_to(&ti2, &mut p);
            add_to_session(a, p);
        });
    });
}

/// A magnet link. With the Add New Torrent dialog on, the magnet joins the session in upload
/// mode to fetch its metadata, and the dialog opens once the file list is known
/// ([`add::AwaitingMetadata`], [`magnet_dialogs`]); otherwise it is added directly.
fn add_magnet(uri: String) {
    let show = with_app(|a| GuiOptions::load(&a.prefs, &a.save_path).show_add_dialog).unwrap_or(false);
    let key = match parse_magnet_uri(&uri) {
        Ok(m) if show => m.info_hashes.key_hex(),
        // the engine reports a broken link
        _ => return add(TorrentSource::Magnet(uri)),
    };
    if let Some(name) = with_app(|a| in_list(a, &key)).flatten() {
        info(&tr!(InfoAlreadyInList, name));
        return;
    }
    with_app(|a| {
        let save_path = a.save_path.clone();
        let mut p = AddTorrentParams::new(TorrentSource::Magnet(uri), save_path.clone());
        GuiOptions::load(&a.prefs, &a.save_path).apply_to_new(&mut p);
        add::AwaitingMetadata::prepare(&mut p);
        a.awaiting.insert(&mut a.prefs, &key, &save_path);
        save_prefs(a);
        add_to_session(a, p);
    });
}

/// The Add New Torrent dialog for each magnet whose metadata arrived, one at a time. OK gives
/// the torrent the choices and starts it (or leaves it stopped); Cancel removes it with its
/// part file (nothing else was written).
fn magnet_dialogs() {
    // locked, they wait for the unlock (D69)
    if locked() {
        return LOCK.with(|l| l.borrow_mut().magnets = true);
    }
    let next = with_app(|a| {
        if a.awaiting_dialog {
            return None;
        }
        let key = a.awaiting.ready().into_iter().next()?;
        let w = a.awaiting.get(&key)?.clone();
        let gui = GuiOptions::load(&a.prefs, &a.save_path);
        let setup = add::Setup::for_magnet(&gui, &a.prefs, labels(a), &w.save_path);
        a.awaiting_dialog = true;
        Some((a.window.clone(), key, w, setup))
    })
    .flatten();
    let Some((window, key, w, setup)) = next else { return };
    let (Some(id), Some(ti)) = (w.id, w.ti.clone()) else { return };
    let fake_check = setup.fake_check;
    crate::add::show(&window, &ti.clone(), setup, move |choice| {
        with_app(|a| {
            a.awaiting_dialog = false;
            a.awaiting.finish(&mut a.prefs, &key);
            match choice {
                Some(c) => {
                    add::remember_dir(&mut a.prefs, &c.save_path);
                    if !c.label.is_empty() {
                        a.prefs.set(&format!("torrent.{key}.label"), &c.label);
                        a.list.set_label(id, &c.label);
                    }
                    let seed_only = a.scheduler.mode() == Mode::SeedOnly;
                    c.apply_to_torrent(&a.handle.torrent(id), &ti, &w.save_path, seed_only);
                    // what the fake download check finds in the files chosen only marks it (D93)
                    if fake_check && !crate::remote::is_remote() {
                        let v = fake_hold::verdict_of(&ti, &c.file_priorities);
                        let marked = !v.is_clean();
                        a.checks.record(&key, Some(id), v, c.file_priorities.clone());
                        a.list.set_fake_mark(id, marked.then_some(Level::Warn));
                        a.checks.save(&mut a.prefs);
                    }
                    a.handle.post_torrent_updates();
                }
                None => {
                    // never "added" for Run Program, not even by a status already on its way
                    a.awaiting.cancel(id);
                    a.handle.remove_torrent(id, RemoveFlags::DELETE_PARTFILE);
                }
            }
            save_prefs(a);
        });
        // the next one, if another is ready
        glib::idle_add_local_once(magnet_dialogs);
    });
}

/// File > Import from qBittorrent / µTorrent: the client's usual folder (or one picked), a
/// yes/no question, then the torrents added with their resume data.
fn import_from(client: Client, picked: Option<PathBuf>) {
    if crate::remote::is_remote() {
        return;
    }
    let Some(window) = with_app(|a| a.window.clone()) else { return };
    match import::begin(client, picked.as_deref()) {
        Begin::Refuse(message) => info(&message),
        Begin::PickFolder(title) => {
            let dialog = gtk::FileDialog::builder().title(title).modal(true).build();
            dialog.select_folder(Some(&window), None::<&gio::Cancellable>, move |r| {
                if let Some(dir) = r.ok().and_then(|f| f.path()) {
                    import_from(client, Some(dir));
                }
            });
        }
        Begin::Confirm(question, found) => {
            let (message, detail) = question.split_once("\n\n").unwrap_or((&question, ""));
            let d = gtk::AlertDialog::builder()
                .message(message)
                .detail(detail)
                .buttons([tr!(BtnCancel), tr!(BtnOk)])
                .cancel_button(0)
                .default_button(1)
                .modal(true)
                .build();
            d.choose(Some(&window), None::<&gio::Cancellable>, move |r| {
                if r != Ok(1) {
                    return;
                }
                let summary = with_app(|a| {
                    let keys: HashSet<String> = a
                        .list
                        .ids()
                        .filter_map(|id| a.list.get(id))
                        .map(|s| s.info_hashes.key_hex())
                        .collect();
                    let done = import::finish(client, found, &mut a.prefs, |key| keys.contains(key));
                    // the labels and pause marks are read when the torrents first show up
                    save_prefs(a);
                    for line in &done.log {
                        a.detail.push_log(format!("{} {line}", now_hms()));
                    }
                    for p in done.add {
                        add_to_session(a, p);
                    }
                    done.summary
                });
                refresh_details();
                if let Some(summary) = summary {
                    info(&summary);
                }
            });
        }
    }
}

/// Adds without the dialog, with the Preferences' defaults (the dialog turned off, a link or
/// file it cannot show, File > Add Torrent from URL and the command line through these).
fn add(source: TorrentSource) {
    with_app(|a| {
        let mut p = AddTorrentParams::new(source, a.save_path.clone());
        let gui = GuiOptions::load(&a.prefs, &a.save_path);
        gui.apply_to_new(&mut p);
        add_without_dialog(a, p, &gui);
    });
}

/// A torrent added without the Add New Torrent dialog (its setting off, the auto-load folder,
/// RSS): the files Preferences leave out are not downloaded (D74), a magnet's once its metadata
/// has arrived. Not for the dialog's adds, restored torrents, imports or Create's seed.
fn add_without_dialog(a: &mut App, mut p: AddTorrentParams, gui: &GuiOptions) {
    a.excluded.add(&mut p, gui, |h| a.list.has(h));
    // then the fake download check (D93): a fake `.torrent` is added held, a magnet waits in
    // upload mode for its file list; not in a window connected to a server (BACKLOG)
    if !crate::remote::is_remote() {
        a.checks.on_add(&mut p, gui, |h| a.list.has(h));
    }
    if a.excluded.save(&mut a.prefs) | a.checks.save(&mut a.prefs) {
        save_prefs(a);
    }
    add_to_session(a, p);
}

/// The fake download check's decisions (D93): the list's marks and the Logger's lines (`added`:
/// the name a torrent-added alert gave).
fn on_fake_outcomes(a: &mut App, outcomes: Vec<fake_hold::Outcome>, added: Option<&str>) {
    use fake_hold::Outcome;
    for o in outcomes {
        let (id, mark, verdict) = match o {
            Outcome::Held(id, v) => (id, Some(Level::Hold), Some(v)),
            Outcome::Warned(id, v) => (id, Some(Level::Warn), Some(v)),
            Outcome::Clean(id) => (id, None, None),
            Outcome::Reasons(id) => (id, a.checks.level(id), None),
        };
        a.list.set_fake_mark(id, mark);
        // a mark read back after a restart has no reasons yet, and says nothing
        if let (Some(level), Some(v)) = (mark, verdict.filter(|v| !v.is_clean())) {
            let name = a.list.get(id).map_or(added.unwrap_or_default(), |st| st.name.as_str());
            let line = fake_hold::log_line(level, name, &v);
            a.detail.push_log(format!("{} {line}", now_hms()));
        }
    }
}

/// Hands a torrent to the engine (in upload mode during Seeding only hours); a `.torrent`'s copy
/// is stored once it is added.
fn add_to_session(a: &mut App, mut p: AddTorrentParams) {
    a.scheduler.apply_to_new(&mut p);
    a.torrent_files.adding(&a.torrent_folders, &p);
    a.handle.add_torrent(p);
}

/// Preferences > Directories "Automatically load .torrents from": the new files in the folder
/// are added without the Add New Torrent dialog, as µTorrent added them, and renamed to
/// `.torrent.loaded` (or deleted) once the engine has them.
fn autoload(a: &mut App) {
    let Some(dir) = a.torrent_folders.loads_from().map(PathBuf::from) else { return };
    // scanned and read on a thread of its own: the folder may be on a slow share
    let Some(scan) = a.autoload.poll(&dir, std::time::Instant::now()) else { return };
    if let Some(e) = scan.error {
        a.detail.push_log(format!("{} {}", now_hms(), tr!(LogAutoloadError, error = e)));
    }
    for (path, read) in scan.files {
        let (bytes, ti, source) = match read {
            Ok(r) => r,
            Err(e) => {
                let line = tr!(FoldersNotLoaded, path = path.display(), error = e);
                a.detail.push_log(format!("{} {line}", now_hms()));
                continue;
            }
        };
        if in_list(a, &ti.info_hashes().key_hex()).is_some() {
            let line = torrent_folders::loaded(ti.name(), &source, a.torrent_folders.autoload_delete);
            a.detail.push_log(format!("{} {}", now_hms(), tr!(LogAlreadyInList, line)));
            continue;
        }
        a.torrent_files.loading(&ti, source);
        let mut p = AddTorrentParams::new(TorrentSource::TorrentFile(bytes), a.save_path.clone());
        let gui = GuiOptions::load(&a.prefs, &a.save_path);
        gui.apply_to_new(&mut p);
        add_without_dialog(a, p, &gui);
    }
}

/// The Auto Shutdown items' check marks: the mode in force.
fn update_auto_shutdown_menu() {
    // a countdown opened while locked is not modal: a new choice ends it, and its window goes
    if with_app(|a| a.auto_shutdown.counting_down()) == Some(false) {
        shutdown::close();
    }
    let Some((window, mode, torrent)) =
        with_app(|a| (a.window.clone(), a.auto_shutdown.mode(), a.auto_shutdown.torrent_text()))
    else {
        return;
    };
    TORRENT_SHUTDOWN.with(|m| {
        m.remove_all();
        TORRENT_SHUTDOWN_TEXT.with(|t| t.borrow_mut().clone_from(&torrent));
        if let Some(text) = torrent {
            // a torrent's name: its underscores are no mnemonic
            m.append(Some(&text.replace('_', "__")), Some("win.auto-shutdown-torrent"));
        }
    });
    for (i, &m) in AutoMode::MENU.iter().enumerate() {
        if let Some(a) =
            window.lookup_action(&format!("auto-shutdown-{i}")).and_downcast::<gio::SimpleAction>()
        {
            a.set_state(&(m == mode).to_variant());
        }
    }
}

/// Options > Auto Shutdown: the timer's step. The countdown opens when the work is done and
/// closes when time is up (then it acts) or new work comes.
fn auto_shutdown_step(step: Step) {
    match step {
        Step::Wait => {
            // a chosen magnet has its name now
            let text = with_app(|a| a.auto_shutdown.torrent_text()).flatten();
            if text != TORRENT_SHUTDOWN_TEXT.with(|t| t.borrow().clone()) {
                update_auto_shutdown_menu();
            }
        }
        Step::Start(secs) => {
            let locked = locked();
            let Some(Some((window, mode, text))) = with_app(|a| {
                let text = a.auto_shutdown.countdown_text(secs, locked);
                a.auto_shutdown.mode().map(|m| (a.window.clone(), m, text))
            }) else {
                return;
            };
            log_line(&tr!(LogShutdownDone, what = mode.action.doing(), secs));
            // it shows while locked too, standing alone and naming no torrent then (D69)
            let parent = (!locked).then_some(&window);
            shutdown::open(parent, &text, || {
                with_app(|a| a.auto_shutdown.set_mode(None));
                log_line(tr!(LogShutdownCancelled));
                update_auto_shutdown_menu();
                update_status();
            });
        }
        Step::Tick(secs) => {
            let locked = locked();
            if let Some(text) = with_app(|a| a.auto_shutdown.countdown_text(secs, locked)) {
                shutdown::tick(&text);
            }
        }
        Step::Gone => {
            shutdown::close();
            if let Some(text) = with_app(|a| a.auto_shutdown.gone_text()) {
                log_line(&text);
            }
            update_auto_shutdown_menu();
        }
        Step::Abort => {
            shutdown::close();
            log_line(tr!(LogShutdownNewWork));
        }
        Step::Act(action) => {
            shutdown::close();
            auto_shutdown_act(action);
        }
    }
}

/// Quit as File > Exit does (state saved on the way out); Shut Down after that; Standby and
/// Hibernate once the engine has written the resume data (`ResumeDataSaved` in `on_alerts`).
fn auto_shutdown_act(action: auto_shutdown::Action) {
    log_line(&tr!(LogShutdown, what = action.doing()));
    update_auto_shutdown_menu();
    match Power::of(action) {
        Some(p @ (Power::Standby | Power::Hibernate)) => {
            with_app(|a| {
                save_prefs(a);
                a.suspend_pending = Some(p);
                a.handle.save_resume_data();
            });
        }
        p => {
            // this run's Logger goes with it: the next start's says why it ended
            with_app(|a| {
                let now = clock().map_or(0, |(t, _)| t);
                a.auto_shutdown.remember(&mut a.prefs, now);
                save_prefs(a);
            });
            if let Some(p) = p {
                shutdown::after_exit(p);
            }
            quit_app();
        }
    }
}

fn log_line(text: &str) {
    with_app(|a| a.detail.push_log(format!("{} {text}", now_hms())));
}

/// The local clock: seconds since 1970 and the zone's offset east of UTC.
fn clock() -> Option<(i64, i32)> {
    let t = glib::DateTime::now_local().ok()?;
    Some((t.to_unix(), t.utc_offset().as_seconds() as i32))
}

/// Puts the scheduler's mode for this hour into effect. `applied`: the options just applied
/// (their settings go to the engine through the scheduler, even if the mode stays).
fn run_scheduler(a: &mut App, applied: Option<&Options>) {
    let Some((now, offset)) = clock() else {
        if let Some(o) = applied {
            a.handle.apply_settings(o.settings.clone());
        }
        return;
    };
    if applied.is_none() && a.schedule.mode_at(now, offset) == a.scheduler.mode() {
        return;
    }
    let loaded;
    let o = match applied {
        Some(o) => o,
        None => {
            loaded = Options::load(&a.prefs, &a.save_path);
            &loaded
        }
    };
    let old = a.scheduler.mode();
    let Some(c) = a.scheduler.update(&a.schedule, &o.settings, now, offset, applied.is_some()) else {
        return;
    };
    if let Some(s) = c.settings {
        a.handle.apply_settings(s);
    }
    match c.pause_session {
        Some(true) => a.handle.pause(),
        Some(false) => a.handle.resume(),
        None => {}
    }
    if let Some(on) = c.upload_mode {
        for id in a.list.ids() {
            let t = a.handle.torrent(id);
            if on {
                t.set_flags(TorrentFlags::UPLOAD_MODE);
            } else if !a.awaiting.holds(id) && !a.checks.keeps_upload_mode(id) {
                // a magnet waiting for the Add dialog stays in upload mode until its OK, and one
                // the fake download check waits for or holds until it is let go (D93)
                t.unset_flags(TorrentFlags::UPLOAD_MODE);
            }
        }
    }
    if c.mode != old {
        a.detail.push_log(format!("{} {}", now_hms(), tr!(LogScheduler, mode = c.mode.label())));
    }
}

/// Preferences > Queueing's seeding goal (or the torrent's own, from Properties) for a finished
/// torrent.
fn seeding_goal(a: &mut App, st: &rookparcel_core::TorrentStatus) {
    let goal = a.seeding_goal;
    if let Some(line) = goal.run(&mut a.prefs, st, &a.handle.torrent(st.id)) {
        a.detail.push_log(format!("{} {line}", now_hms()));
    }
}

/// The name of the torrent in the list with info-hash `key` (`InfoHashes::key_hex`).
fn in_list(a: &App, key: &str) -> Option<String> {
    a.list
        .ids()
        .find_map(|id| a.list.get(id).filter(|s| s.info_hashes.key_hex() == key))
        .map(|s| s.name.clone())
}

/// The labels in use, for the dialog's Label list.
fn labels(a: &App) -> Vec<String> {
    a.list.labels().into_iter().map(|(l, _)| l).collect()
}

/// Preferences' OK or Apply (D70): the user saw the settings and confirmed them. After
/// [`apply_options`], so the engine has the new settings and IP filter before a held start goes
/// on; never the Setup Guide or the tracker list's update.
fn confirm_settings(a: &mut App) {
    rookparcel_frontend::guard::confirm(&mut a.prefs);
    save_prefs(a);
    a.handle.hold_transfers(false);
}

fn save_prefs(a: &mut App) {
    if let Err(e) = a.prefs.save() {
        a.detail.push_log(format!("{} {}", now_hms(), tr!(LogPrefsNotSaved, error = e)));
    }
}

/// Fetches a `.torrent` on a worker thread (through the session's proxy, as the RSS fetches
/// and the Win32 GUI do), then adds it.
fn download(url: String) {
    let proxy = with_app(|a| rss_proxy(a)).flatten();
    std::thread::spawn(move || {
        let result = http_get(&url, &FetchOptions { proxy, ..FetchOptions::default() })
            .map_err(|e| e.to_string())
            .and_then(|r| if r.status == 200 { Ok(r.body) } else { Err(format!("HTTP {}", r.status)) });
        glib::MainContext::default().invoke(move || {
            // its Add New Torrent dialog waits for the unlock (D69)
            when_unlocked(move || match result {
                Ok(bytes) => add_torrent_file(bytes),
                Err(e) => error(&tr!(CannotDownload, url), &e),
            })
        });
    });
}

/// A one-line input box (New Label); `done` gets the trimmed text on OK.
fn input(title: &str, prompt: &str, initial: &str, done: impl Fn(String) + 'static) {
    let Some(window) = with_app(|a| a.window.clone()) else { return };
    let dialog = gtk::Window::builder()
        .title(title)
        .transient_for(&window)
        .modal(true)
        .default_width(360)
        .resizable(false)
        .build();
    lock_key(&dialog);
    let entry = gtk::Entry::new();
    entry.set_text(initial);
    entry.set_activates_default(true);
    let ok = gtk::Button::with_mnemonic(&gtk_mnemonic(tr!(BtnOk)));
    ok.add_css_class("suggested-action");
    let cancel = gtk::Button::with_mnemonic(&gtk_mnemonic(tr!(BtnCancel)));
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    buttons.set_halign(gtk::Align::End);
    buttons.append(&cancel);
    buttons.append(&ok);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 8);
    body.set_margin_top(12);
    body.set_margin_bottom(12);
    body.set_margin_start(12);
    body.set_margin_end(12);
    let label = gtk::Label::new(Some(prompt));
    label.set_xalign(0.0);
    label.set_wrap(true);
    body.append(&label);
    body.append(&entry);
    body.append(&buttons);
    dialog.set_child(Some(&body));
    dialog.set_default_widget(Some(&ok));
    let d = dialog.downgrade();
    cancel.connect_clicked(move |_| {
        if let Some(d) = d.upgrade() {
            d.close();
        }
    });
    let (d, e) = (dialog.downgrade(), entry.downgrade());
    ok.connect_clicked(move |_| {
        let (Some(d), Some(e)) = (d.upgrade(), e.upgrade()) else { return };
        let text = e.text().trim().to_owned();
        d.close();
        done(text);
    });
    dialog.present();
}

fn add_url() {
    let Some(window) = with_app(|a| a.window.clone()) else { return };
    let dialog = gtk::Window::builder()
        .title(tr!(AddUrlTitle))
        .transient_for(&window)
        .modal(true)
        .default_width(460)
        .resizable(false)
        .build();
    lock_key(&dialog);
    let entry = gtk::Entry::new();
    entry.set_placeholder_text(Some(tr!(UrlPlaceholder)));
    entry.set_activates_default(true);
    // a link on the clipboard is offered
    let clip = entry.clipboard();
    let e = entry.downgrade();
    clip.read_text_async(None::<&gio::Cancellable>, move |r| {
        if let (Ok(Some(t)), Some(e)) = (r, e.upgrade()) {
            let t = t.trim();
            if e.text().is_empty() && (t.starts_with("magnet:") || t.starts_with("http")) {
                e.set_text(t);
                e.select_region(0, -1);
            }
        }
    });
    let ok = gtk::Button::with_mnemonic(&gtk_mnemonic(tr!(BtnOk)));
    ok.add_css_class("suggested-action");
    let cancel = gtk::Button::with_mnemonic(&gtk_mnemonic(tr!(BtnCancel)));
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    buttons.set_halign(gtk::Align::End);
    buttons.append(&cancel);
    buttons.append(&ok);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 8);
    body.set_margin_top(12);
    body.set_margin_bottom(12);
    body.set_margin_start(12);
    body.set_margin_end(12);
    let prompt = gtk::Label::new(Some(tr!(AddUrlPrompt)));
    prompt.set_xalign(0.0);
    body.append(&prompt);
    body.append(&entry);
    body.append(&buttons);
    dialog.set_child(Some(&body));
    dialog.set_default_widget(Some(&ok));
    let d = dialog.downgrade();
    cancel.connect_clicked(move |_| {
        if let Some(d) = d.upgrade() {
            d.close();
        }
    });
    let (d, e) = (dialog.downgrade(), entry.downgrade());
    ok.connect_clicked(move |_| {
        let (Some(d), Some(e)) = (d.upgrade(), e.upgrade()) else { return };
        let url = e.text().trim().to_owned();
        d.close();
        if url.starts_with("magnet:") {
            add_magnet(url);
        } else if url.starts_with("http://") || url.starts_with("https://") {
            download(url);
        } else if !url.is_empty() {
            error(tr!(ErrNotALink), &url);
        }
    });
    dialog.present();
}

/// Options > Preferences. OK and Apply store the options and apply them without a restart.
fn preferences() {
    preferences_at(None);
}

/// [`preferences`] at the page whose key is `page`.
fn preferences_at(page: Option<&str>) {
    let Some((window, mut options)) = with_app(|a| {
        // the list in "Use only this network" refreshes for the next time it opens
        a.handle.post_network_adapters();
        (a.window.clone(), Options::load(&a.prefs, &a.save_path))
    }) else {
        return;
    };
    // as the system has it now
    options.integration = crate::integration::read();
    let hooks = crate::preferences::Hooks {
        apply: Box::new(|o| {
            with_app(|a| {
                apply_options(a, o);
                confirm_settings(a);
            });
            apply_integration(o);
        }),
        reload_ip_filter: Box::new(|path| {
            with_app(|a| {
                let r = a.handle.load_ip_filter(path).map_err(|e| e.to_string());
                log_ip_filter(a, path, &r);
                r.map(|c| c.rules)
            })
            .unwrap_or_else(|| Err(tr!(ErrNotRunning).to_owned()))
        }),
        update_tracker_list: Box::new(|gui| {
            with_app(|a| {
                // the page's tracker settings alone, over what is stored
                let mut o = Options::load(&a.prefs, &a.save_path);
                o.gui.trackers_append = gui.trackers_append;
                o.gui.trackers_list.clone_from(&gui.trackers_list);
                o.gui.trackers_from_url = gui.trackers_from_url;
                o.gui.trackers_url.clone_from(&gui.trackers_url);
                apply_options(a, &o);
                if let Some(l) = &mut a.trackers {
                    l.refresh_now();
                }
            });
        }),
        tracker_status: Box::new(|from_url, url| {
            with_app(|a| a.trackers.as_ref().map(|l| l.status_for(from_url, url)))
                .flatten()
                .unwrap_or_default()
        }),
        update_ip_filter: Box::new(|gui| {
            with_app(|a| {
                // the page's IP filter settings alone, over what is stored
                let mut o = Options::load(&a.prefs, &a.save_path);
                o.gui.ip_filter = gui.ip_filter;
                o.gui.ip_filter_path.clone_from(&gui.ip_filter_path);
                o.gui.ip_filter_from_url = gui.ip_filter_from_url;
                o.gui.ip_filter_url.clone_from(&gui.ip_filter_url);
                apply_options(a, &o);
                if let Some(l) = &mut a.ip_list {
                    l.refresh_now();
                }
            });
        }),
        ip_filter_status: Box::new(|from_url, url| {
            with_app(|a| a.ip_list.as_ref().map(|l| l.status_for(from_url, url)))
                .flatten()
                .unwrap_or_default()
        }),
        settings_dir: paths::settings_dir(),
        tray: tray_shown(),
        // Advanced > UI Lock (D71): acts at once, never on OK
        lock_state: Box::new(|| with_app(|a| ui_lock::State::of(&a.prefs)).unwrap_or(ui_lock::State::Off)),
        lock_enable: Box::new(|on| {
            with_app(|a| {
                ui_lock::set_enabled(&mut a.prefs, on);
                save_prefs(a);
            });
            pin_changed();
        }),
        pin_form: Box::new(|form, parent, then| pin_form(form, Some(parent.clone()), move |_| then())),
        // the Transfer Cap page (D108): the buttons act at once
        post_usage_history: Box::new(|| {
            with_app(|a| a.handle.post_usage_history());
        }),
        reset_usage: Box::new(|| {
            with_app(|a| a.handle.reset_usage());
        }),
        resume_anyway: Box::new(|| {
            with_app(|a| a.handle.ignore_transfer_cap());
        }),
    };
    crate::preferences::show(&window, options, hooks, page);
}

/// Stores `o` and hands it to the engine and the window.
fn apply_options(a: &mut App, o: &Options) {
    let old = Options::load(&a.prefs, &a.save_path);
    // issue #42: a new period length ends the one under way
    if let Some(line) = a.block_log.set_minutes(o.settings.ip_filter_log_minutes, std::time::Instant::now()) {
        a.detail.push_log(format!("{} {line}", now_hms()));
    }
    a.listen.set_configured(settings::listen_port(&o.settings));
    o.store(&mut a.prefs);
    save_prefs(a);
    // one language and one icon pack for every window: they live in the local client's
    // settings (only what changed is written there, so another window's choice is kept)
    let shared: Vec<(&str, &str)> = [
        ("ui.language", &o.gui.language, &old.gui.language),
        ("ui.icon_pack", &o.gui.icon_pack, &old.gui.icon_pack),
    ]
    .into_iter()
    .filter(|(_, now, before)| now != before)
    .map(|(key, now, _)| (key, now.trim()))
    .collect();
    if crate::remote::is_remote() && !shared.is_empty() {
        let mut base = Prefs::load(paths::config_dir().join("rookparcel.ini"));
        for (key, value) in shared {
            match value {
                "" => base.remove(key),
                value => base.set(key, value),
            }
        }
        if let Err(e) = base.save() {
            a.detail.push_log(format!("{} {}", now_hms(), tr!(LogPrefsNotSaved, error = e)));
        }
    }
    a.save_path = o.gui.download_dir.clone();
    // the engine settings, as the scheduler's hour changes them
    a.schedule = o.gui.schedule.clone();
    run_scheduler(a, Some(o));
    o.gui.update_move_completed(&mut a.move_completed);
    a.seeding_goal = o.gui.seeding_goal();
    a.torrent_folders = o.gui.torrent_folders.clone();
    // (a remote window has none: its server keeps its own list)
    if let Some(l) = &mut a.trackers {
        l.configure(tracker_list::Config::of(&o.gui));
    }
    send_extra_trackers(a);
    // (nor a Run Program: its server starts its own)
    if let Some(r) = &mut a.run {
        let (added, finished) = o.gui.run_commands();
        r.set(added, finished);
    }
    a.updates.set_automatic(o.gui.check_updates && updates_here(), std::time::Instant::now());
    a.update_beta = o.gui.update_beta;
    // the title gains or loses the speeds now, not at the next second
    a.title_speed = o.gui.title_speed;
    sync_title(a);
    if o.gui.alternate_rows != old.gui.alternate_rows {
        set_alternate_rows(o.gui.alternate_rows);
    }
    // another icon pack (D91) at once, no restart: the themed images now, the state icons at
    // the next refresh, as after a theme change
    if o.gui.icon_pack != old.gui.icon_pack {
        if icon_pack::select(&o.gui.icon_pack) {
            crate::icons::pack_changed();
        }
        log_icon_notices(a);
    }
    if o.gui.pex != old.gui.pex {
        for id in a.list.ids() {
            let t = a.handle.torrent(id);
            if o.gui.pex {
                t.unset_flags(TorrentFlags::DISABLE_PEX);
            } else {
                t.set_flags(TorrentFlags::DISABLE_PEX);
            }
        }
    }
    // D111: a downloaded language is fetched now, for the next start
    a.languages.configure(&o.gui.language, &lang::system_languages());
    // peer countries (D82): the database loads or goes, the Peers menu's check mark follows
    a.geoip.configure(o.gui.resolve_country);
    if let Some(action) = a.window.lookup_action("resolve-countries") {
        action.change_state(&o.gui.resolve_country.to_variant());
    }
    // the list from the web (D75) follows the new fields, before the filter is loaded (a copy
    // kept of another address stays, unused, until a list of the new one is saved)
    if let Some(l) = &mut a.ip_list {
        l.configure(ip_filter_list::Config::of(&o.gui));
    }
    let dir = paths::settings_dir();
    let source = |g: &GuiOptions| {
        (g.ip_filter, g.ip_filter_file(&dir), g.ip_filter_from_url, g.ip_filter_url.trim().to_owned())
    };
    let changed = source(&o.gui) != source(&old.gui);
    // a server applies its own block list
    if changed && !crate::remote::is_remote() {
        if o.gui.ip_filter {
            load_ip_filter(a, &o.gui);
        } else {
            a.handle.set_ip_filter(IpFilter::new());
            a.detail.push_log(format!("{} {}", now_hms(), tr!(LogIpFilterOff)));
        }
    }
}

/// Loads the configured block list (`ipfilter.dat` in the settings folder by default), or the
/// copy kept of the list from the web (D75). With nothing fetched from that address yet (a
/// copy of another address is not its list) the rules in force stay, none at start: the fetch
/// brings the new ones, and the Logger says so.
fn load_ip_filter(a: &mut App, gui: &GuiOptions) {
    let Some(path) = ip_filter_list::list_file(gui, &paths::settings_dir()) else {
        if let Some(line) = ip_filter_list::not_loaded_line(gui) {
            a.detail.push_log(format!("{} {line}", now_hms()));
        }
        return;
    };
    let r = a.handle.load_ip_filter(&path).map_err(|e| e.to_string());
    log_ip_filter(a, &path, &r);
}

/// Once a second: takes a fetched block list (the engine gets it) and starts a fetch that is
/// due (on a thread of its own, through the proxy the feeds use).
fn ip_list_timer(a: &mut App) {
    let Some(mut list) = a.ip_list.take() else { return };
    let lines = list.tick(|| rss_proxy(a));
    let filter = list.take_filter();
    a.ip_list = Some(list);
    if let Some(f) = filter {
        a.handle.set_ip_filter(f);
    }
    for line in lines {
        a.detail.push_log(format!("{} {line}", now_hms()));
    }
}

// ---- peer countries (D82) ---------------------------------------------------------------------

/// Once a second: takes DB-IP's downloaded database (published for the Peers tab) and starts a
/// download that is due, as [`ip_list_timer`] does.
fn geoip_timer(a: &mut App) {
    // the proxy the feeds use (`rss_proxy`), asked only when a download starts
    let lines = a.geoip.tick(|| FetchProxy::from_settings(&Options::load(&a.prefs, &a.save_path).settings));
    for line in lines {
        a.detail.push_log(format!("{} {line}", now_hms()));
    }
}

/// Once a second: a downloaded language that is due (D111), through the feeds' proxy.
fn languages_timer(a: &mut App) {
    let lines =
        a.languages.tick(|| FetchProxy::from_settings(&Options::load(&a.prefs, &a.save_path).settings));
    for line in lines {
        a.detail.push_log(format!("{} {line}", now_hms()));
    }
}

/// The Peers menu's Resolve Countries (D82): the option is stored and the database loads (or
/// is dropped); the Peers tab shows the flags (or not) at once.
fn set_resolve_countries(on: bool) {
    let changed = with_app(|a| {
        let mut gui = GuiOptions::load(&a.prefs, &a.save_path);
        if gui.resolve_country == on {
            return false;
        }
        gui.resolve_country = on;
        gui.store(&mut a.prefs);
        save_prefs(a);
        a.geoip.configure(on);
        true
    });
    show_resolve_countries(on);
    if changed == Some(true) {
        refresh_details();
    }
}

/// The Peers menu's check mark shows whether peer countries are on.
fn show_resolve_countries(on: bool) {
    if let Some(a) = with_app(|a| a.window.lookup_action("resolve-countries")).flatten() {
        a.change_state(&on.to_variant());
    }
}

fn log_ip_filter(a: &mut App, path: &std::path::Path, r: &Result<rookparcel_core::IpFilterCounts, String>) {
    for line in ip_filter_log::load_lines(path.display(), r) {
        a.detail.push_log(format!("{} {line}", now_hms()));
    }
}

// ---- trackers added to new downloads (D66) ----------------------------------------------------

/// Hands the engine the tracker list when it is not the one it has.
fn send_extra_trackers(a: &mut App) {
    if let Some(tiers) = a.trackers.as_mut().and_then(TrackerList::take_tiers) {
        a.handle.set_extra_trackers(tiers);
    }
}

/// Once a second: takes a fetched list, starts a fetch that is due (on a thread of its own,
/// through the proxy the feeds use), and sends the engine a list that changed.
fn tracker_list_timer(a: &mut App) {
    let Some(mut list) = a.trackers.take() else { return };
    let lines = list.tick(|| rss_proxy(a));
    a.trackers = Some(list);
    for line in lines {
        a.detail.push_log(format!("{} {line}", now_hms()));
    }
    send_extra_trackers(a);
}

// ---- RSS ------------------------------------------------------------------------------------
// The RSS Downloader (`rookparcel_frontend::rss`): the timer starts the refreshes that are due,
// the fetches run on the worker's threads and wake the main loop, and `rss_collect` takes their
// results here and adds what the filters chose.

/// `rss.dat`, beside `rookparcel.ini`.
fn rss_file() -> PathBuf {
    paths::settings_dir().join(rookparcel_frontend::rss::store::FILE_NAME)
}

fn unix_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// The proxy feeds and their downloads go through: the engine's, when it carries HTTP
/// tracker connections.
fn rss_proxy(a: &App) -> Option<FetchProxy> {
    FetchProxy::from_settings(&Options::load(&a.prefs, &a.save_path).settings)
}

/// Whether this GUI checks for updates: not in a build without the check, nor in a Flatpak,
/// which Flathub updates.
fn updates_here() -> bool {
    update::AVAILABLE && !crate::integration::packaged()
}

/// Asks the website for the releases on a worker thread (`update::fetch`, through the proxy
/// the RSS feeds use); the result comes back on the main loop.
fn start_update_check() {
    let proxy = with_app(|a| rss_proxy(a)).flatten();
    std::thread::spawn(move || {
        let result = update::fetch(proxy);
        glib::MainContext::default().invoke(move || update_done(result));
    });
}

/// A check's result: an automatic check's newer version goes to the status bar (until clicked)
/// and to the Logger, and once per version into a dialog (D44); its failure goes to the Logger
/// only. Help > Check for Updates answers in a dialog. The newest version a dialog was shown
/// for is kept as `update.seen`.
fn update_done(result: Result<Manifest, String>) {
    let current = Version::current();
    let Some(f) = with_app(|a| {
        let f = a.updates.finish(result, &current, a.update_beta);
        let line = match (&f.kind, &f.answer) {
            (Kind::Automatic, Ok(Some(v))) => {
                Some(tr!(LogUpdateAvailable, version = v, url = v.release_url()))
            }
            (Kind::Automatic, Err(e)) => Some(tr!(LogUpdateFailed, error = e)),
            _ => None,
        };
        if let Some(line) = line {
            a.detail.push_log(format!("{} {line}", now_hms()));
        }
        if let Some(seen) = a.updates.seen() {
            a.prefs.set("update.seen", seen.to_string());
        }
        f
    }) else {
        return;
    };
    match (f.kind, f.answer) {
        (Kind::Automatic, Ok(Some(v))) => {
            show_update_notice();
            // not over the desktop of a window in the tray: the question waits for the window
            let hidden = with_app(|a| !a.window.is_visible()) == Some(true);
            if f.announce && hidden {
                HELD_UPDATE.with(|h| *h.borrow_mut() = Some((v, current)));
            } else if f.announce {
                ask_open_release(&v, &current);
            }
        }
        (Kind::Automatic, Ok(None)) => show_update_notice(),
        (Kind::Automatic, Err(_)) => {}
        (Kind::Manual, Ok(Some(v))) => ask_open_release(&v, &current),
        (Kind::Manual, Ok(None)) => info(&tr!(UpdateNewest, version = current)),
        (Kind::Manual, Err(e)) => error(&tr!(UpdateFailed, error = e), ""),
    }
}

/// "Rookparcel {v} is available. Open its download page?": OK opens the release's page. Locked,
/// the question waits for the unlock (D69).
fn ask_open_release(v: &Version, current: &Version) {
    if locked() {
        let (v, current) = (v.clone(), current.clone());
        return when_unlocked(move || ask_open_release(&v, &current));
    }
    let Some(window) = with_app(|a| a.window.clone()) else { return };
    let d = gtk::AlertDialog::builder()
        .message(lang::plain(tr!(MenuCheckUpdates)))
        .detail(tr!(UpdateNewer, version = v, current))
        .buttons([tr!(BtnCancel), tr!(BtnOk)])
        .cancel_button(0)
        .default_button(1)
        .modal(true)
        .build();
    let url = v.release_url();
    d.choose(Some(&window), None::<&gio::Cancellable>, move |r| {
        if r == Ok(1) {
            open_uri(&url);
        }
    });
}

/// Shows the status bar's update notice for the newer version `App::updates` holds, or hides
/// it.
fn show_update_notice() {
    let (Some(ui), Some(notice)) = (ui(), with_app(|a| a.updates.notice().cloned())) else { return };
    match notice {
        Some(v) => {
            ui.update_link.set_uri(&v.release_url());
            ui.update_link.set_label(&tr!(UpdateNotice, version = v));
            ui.update_link.set_visible(true);
        }
        None => ui.update_link.set_visible(false),
    }
}

/// Opens `uri` in the default browser.
fn open_uri(uri: &str) {
    let Some(window) = with_app(|a| a.window.clone()) else { return };
    gtk::UriLauncher::new(uri).launch(Some(&window), None::<&gio::Cancellable>, |r| {
        if let Err(e) = r {
            eprintln!("cannot open the link: {e}");
        }
    });
}

/// Once a second: the refreshes that are due, and `rss.dat` when it changed.
fn rss_timer(a: &mut App) {
    let now = unix_now();
    if a.rss.next_due().is_some_and(|t| t <= now)
        && a.rss.due_feeds(now).iter().any(|&id| !a.rss_worker.is_busy(id))
    {
        let proxy = rss_proxy(a);
        a.rss_worker.refresh_due(&a.rss, now, proxy.as_ref());
    }
    if a.rss_dirty {
        a.rss_dirty = false;
        if let Err(e) = a.rss.save(&rss_file()) {
            let line = tr!(LogNotSaved, file = rss_file().display(), error = e);
            a.detail.push_log(format!("{} {line}", now_hms()));
        }
    }
}

/// Starts refreshing feed `feed` now (`None`: every enabled feed).
fn rss_update(a: &mut App, feed: Option<FeedId>) {
    let proxy = rss_proxy(a);
    let ids: Vec<FeedId> = match feed {
        Some(id) => vec![id],
        None => a.rss.feeds.iter().filter(|f| f.enabled).map(|f| f.id).collect(),
    };
    for id in ids {
        a.rss_worker.refresh(&a.rss, id, proxy.as_ref());
    }
}

/// A fetch finished: the results into the downloader, and their torrents into the session.
fn rss_collect() {
    let Some(changed) = with_app(|a| {
        let proxy = rss_proxy(a);
        let c = a.rss_worker.collect(&mut a.rss, unix_now(), proxy.as_ref());
        for line in c.log {
            a.detail.push_log(format!("{} {line}", now_hms()));
        }
        for (req, d) in c.adds {
            rss_add(a, req, d);
        }
        a.rss_dirty |= c.changed;
        c.changed
    }) else {
        return;
    };
    if changed {
        rss_changed();
    }
    refresh_details();
}

/// What follows the downloader: the open RSS Downloader window, the Feeds rows and the feed
/// items in the list.
fn rss_changed() {
    crate::rss::changed();
    refresh();
    refresh_feed_rows();
}

/// Shows feed items in the list (`Some(None)`: every feed's) or, with `None`, the torrents.
fn show_feed_items(view: Option<Option<FeedId>>) {
    let Some(ui) = ui() else { return };
    let Some(n) = with_app(|a| {
        a.feed_view = view;
        a.feed_rows = view.map(|f| rss_view::item_rows(&a.rss, f)).unwrap_or_default();
        a.feed_rows.len()
    }) else {
        return;
    };
    let child: gtk::Widget =
        if view.is_some() { ui.feed_table.view.clone().upcast() } else { ui.list.view.clone().upcast() };
    if ui.list_scroll.child().as_ref() != Some(&child) {
        ui.list_scroll.set_child(Some(&child));
    }
    if view.is_some() {
        ui.feed_table.unselect_all();
        ui.feed_table.update(n);
    }
}

/// The feed items again after a fetch (when the list shows them).
fn refresh_feed_rows() {
    let Some(ui) = ui() else { return };
    let n = with_app(|a| {
        let view = a.feed_view?;
        a.feed_rows = rss_view::item_rows(&a.rss, view);
        Some(a.feed_rows.len())
    })
    .flatten();
    if let Some(n) = n {
        ui.feed_table.update(n);
    }
}

/// Downloads the selected feed items (a double click, or the menu's Download).
fn download_feed_items() {
    let Some(rows) = ui().map(|ui| ui.feed_table.selected()) else { return };
    with_app(|a| {
        let now = unix_now();
        let picked: Vec<(FeedId, String)> =
            rows.iter().filter_map(|&r| a.feed_rows.get(r)).map(|r| (r.feed, r.id.clone())).collect();
        let reqs: Vec<AddRequest> =
            picked.into_iter().filter_map(|(feed, id)| a.rss.request_item(feed, &id, now)).collect();
        rss_download(a, reqs);
    });
    refresh_feed_rows();
    refresh_details();
}

/// The right-click menu of a Feeds row (µTorrent's: Add RSS Feed, Edit Feed, Disable Feed,
/// Update Feed, Delete Feed), for `feed` (`None`: the Feeds row).
fn feed_menu(feed: Option<FeedId>) -> gio::Menu {
    let enabled = with_app(|a| feed.and_then(|id| a.rss.feed(id)).is_none_or(|f| f.enabled)).unwrap_or(true);
    if let Some(window) = with_app(|a| a.window.clone()) {
        for name in ["feed-edit", "feed-toggle", "feed-remove"] {
            if let Some(a) = window.lookup_action(name).and_downcast::<gio::SimpleAction>() {
                a.set_enabled(feed.is_some());
            }
        }
    }
    let menu = gio::Menu::new();
    let feeds = gio::Menu::new();
    item(&feeds, tr!(MenuAddFeed), "win.feed-add");
    item(&feeds, tr!(MenuEditFeed), "win.feed-edit");
    item(&feeds, if enabled { tr!(MenuDisableFeed) } else { tr!(MenuEnableFeed) }, "win.feed-toggle");
    item(&feeds, tr!(MenuUpdateFeed), "win.feed-update");
    item(&feeds, tr!(MenuDeleteFeed), "win.feed-remove");
    menu.append_section(None, &feeds);
    let more = gio::Menu::new();
    item(&more, tr!(MenuRss), "win.feed-rss");
    menu.append_section(None, &more);
    menu
}

/// A Feeds row menu's command on the feed it was opened for.
fn feed_command(name: &str) {
    let Some((window, feed)) = with_app(|a| (a.window.clone(), a.menu_feed)) else { return };
    match name {
        "feed-add" => crate::rss::add_feed_dialog(window.upcast_ref(), |form| {
            with_app(|a| {
                let id = form.add_to(&mut a.rss);
                a.rss_dirty = true;
                rss_update(a, Some(id));
            });
            rss_changed();
        }),
        "feed-edit" => {
            let Some(id) = feed else { return };
            let Some(form) = with_app(|a| a.rss.feed(id).map(FeedForm::of)).flatten() else { return };
            crate::rss::feed_dialog(window.upcast_ref(), tr!(RssEditFeed), form, move |form| {
                with_app(|a| {
                    if form.store(&mut a.rss, id) {
                        rss_update(a, Some(id));
                    }
                    a.rss_dirty = true;
                });
                rss_changed();
            });
        }
        "feed-toggle" => {
            with_app(|a| {
                if let Some(f) = feed.and_then(|id| a.rss.feed_mut(id)) {
                    f.enabled = !f.enabled;
                    a.rss_dirty = true;
                }
            });
        }
        "feed-update" => {
            with_app(|a| rss_update(a, feed));
        }
        "feed-remove" => {
            let Some(id) = feed else { return };
            let name =
                with_app(|a| a.rss.feed(id).map(|f| f.name().to_owned())).flatten().unwrap_or_default();
            let d = gtk::AlertDialog::builder()
                .message(tr!(AskDeleteFeed, name))
                .buttons([tr!(BtnCancel), tr!(BtnOk)])
                .cancel_button(0)
                .default_button(1)
                .modal(true)
                .build();
            d.choose(Some(&window), None::<&gio::Cancellable>, move |r| {
                if r == Ok(1) {
                    with_app(|a| {
                        a.rss.remove_feed(id);
                        a.rss_dirty = true;
                    });
                    rss_changed();
                }
            });
        }
        "feed-rss" => show_rss(feed),
        _ => {}
    }
}

/// Adds a torrent the downloader asked for: its label, "highest priority" (the top of the
/// queue once added) and "paused state" (µTorrent's Pause) as the Add dialog's would be.
fn rss_add(a: &mut App, req: AddRequest, d: Download) {
    if let Some(key) = d.info_hashes().map(|h| h.key_hex()) {
        if in_list(a, &key).is_some() {
            a.detail.push_log(format!("{} {}", now_hms(), tr!(LogRssAlreadyInList, title = req.title)));
            return;
        }
        // picked up when the torrent first shows up in the list, like a restored label
        if !req.label.is_empty() {
            a.prefs.set(&format!("torrent.{key}.label"), &req.label);
        }
        if req.paused {
            a.prefs.set_bool(&format!("torrent.{key}.paused"), true);
        }
        if req.top_priority {
            a.queue_top.insert(key);
        }
    }
    let magnet = matches!(d, Download::Magnet(_));
    let mut p = AddTorrentParams::new(d.into_source(), a.save_path.clone());
    let gui = GuiOptions::load(&a.prefs, &a.save_path);
    gui.apply_to_new(&mut p);
    req.apply_to(&mut p);
    if magnet {
        // the item's title until the metadata names it
        p.name = Some(req.title.clone());
    }
    add_without_dialog(a, p, &gui);
    save_prefs(a);
}

/// Starts the downloads `reqs` ask for (the magnet links are added at once).
fn rss_download(a: &mut App, reqs: Vec<AddRequest>) {
    if reqs.is_empty() {
        return;
    }
    for r in &reqs {
        let feed = a.rss.feed(r.feed).map(|f| f.name().to_owned()).unwrap_or_default();
        a.detail.push_log(format!("{} {}", now_hms(), tr!(RssLogDownloading, name = feed, title = r.title)));
    }
    let proxy = rss_proxy(a);
    for (req, d) in a.rss_worker.download(reqs, proxy.as_ref()) {
        rss_add(a, req, d);
    }
    a.rss_dirty = true;
}

/// Options > RSS Downloader, with `feed` picked. The window edits the live downloader; when it
/// closes the filters run over the feeds' current items (they may have changed).
fn show_rss(feed: Option<FeedId>) {
    let Some(window) = with_app(|a| a.window.clone()) else { return };
    crate::rss::show(&window, Rc::new(AppHost), feed, || {
        with_app(|a| {
            let now = unix_now();
            let ids: Vec<FeedId> = a.rss.feeds.iter().map(|f| f.id).collect();
            let reqs: Vec<AddRequest> = ids.into_iter().flat_map(|id| a.rss.process(id, now)).collect();
            rss_download(a, reqs);
            a.rss_dirty = true;
        });
        rss_changed();
        refresh_details();
    });
}

/// What the RSS Downloader window asks of the main window.
struct AppHost;

impl crate::rss::Host for AppHost {
    fn view(&self, f: &mut dyn FnMut(&RssDownloader)) {
        with_app(|a| f(&a.rss));
    }

    fn edit(&self, f: &mut dyn FnMut(&mut RssDownloader)) {
        with_app(|a| {
            f(&mut a.rss);
            a.rss_dirty = true;
        });
    }

    fn updating(&self, id: FeedId) -> bool {
        with_app(|a| a.rss_worker.is_busy(id)).unwrap_or(false)
    }

    fn update(&self, id: Option<FeedId>) {
        with_app(|a| rss_update(a, id));
    }

    fn labels(&self) -> Vec<String> {
        with_app(|a| labels(a)).unwrap_or_default()
    }
}

// The torrent search (D41, `crate::search`): the toolbar search box's menu picks what Enter in
// it does; the sources are this window's preferences (`search.source.N.*`; a remote window's
// own, as its RSS feeds are), searched from this computer.

/// Picks what Enter in the toolbar's search box does: the menu's radio item, the box's hint,
/// and the list's name filter (only the filter mode filters).
fn set_search_mode(mode: crate::search::Mode) {
    crate::search::set_mode(mode);
    let Some(ui) = ui() else { return };
    if let Some(window) = with_app(|a| a.window.clone()) {
        if let Some(a) = window.lookup_action("search-mode").and_downcast::<gio::SimpleAction>() {
            a.set_state(&mode.target().to_variant());
        }
    }
    let filter = mode == crate::search::Mode::Filter;
    fit_cue(&ui.search, if filter { tr!(SearchCue) } else { tr!(SearchQueryCue) });
    let text = if filter { ui.search.text().to_string() } else { String::new() };
    with_app(|a| a.list.set_search(&text));
    refresh();
    ui.search.grab_focus();
}

/// What the search windows ask of the main window.
struct SearchHost;

impl crate::search::Host for SearchHost {
    fn sources(&self) -> Vec<SearchSource> {
        with_app(|a| load_sources(&a.prefs)).unwrap_or_default()
    }

    fn store(&self, sources: &[SearchSource]) {
        let Some(old) = with_app(|a| {
            let old = load_sources(&a.prefs);
            store_sources(&mut a.prefs, sources);
            save_prefs(a);
            old
        }) else {
            return;
        };
        if let Some(ui) = ui() {
            ui.search_menu.set_menu_model(Some(&crate::search::toolbar_menu(sources)));
        }
        let mode = crate::search::mode();
        let now = crate::search::remap(mode, &old, sources);
        if now != mode {
            set_search_mode(now);
        }
    }

    fn proxy(&self) -> Option<FetchProxy> {
        with_app(|a| rss_proxy(a)).flatten()
    }

    fn in_list(&self, info_hash: &str) -> Option<String> {
        with_app(|a| in_list(a, info_hash)).flatten()
    }

    fn add(&self, download: Download) {
        // a result that comes after a lock: its Add New Torrent dialog waits (D69)
        when_unlocked(move || match download {
            Download::Torrent(bytes) => add_torrent_file(bytes),
            Download::Magnet(uri) => add_magnet(uri),
        });
    }

    /// The profile's data folder (a program of 100 MB and more is data, not settings) and the
    /// session's proxy, which the search helper is given for its own fetches.
    fn helper(&self) -> Option<(PathBuf, Option<rookparcel_frontend::search::helper::HelperProxy>)> {
        let proxy = with_app(|a| {
            rookparcel_frontend::search::helper::HelperProxy::from_settings(
                &Options::load(&a.prefs, &a.save_path).settings,
            )
        })
        .flatten();
        Some((crate::paths::data_dir(), proxy))
    }
}

/// File > Create New Torrent; with "Start seeding" the new torrent is added with the source's
/// folder as its save path (the files are checked, then it seeds).
fn create_torrent() {
    let Some((window, r)) = with_app(|a| (a.window.clone(), create::Remembered::load(&a.prefs))) else {
        return;
    };
    crate::create::show(&window, r, |r, created| {
        with_app(|a| {
            r.store(&mut a.prefs);
            save_prefs(a);
            if let Some((created, Some(save))) = created {
                add_to_session(a, create::seed_params(created.bytes, &save));
            }
        });
    });
}

/// Help > Third-Party Notices.
fn third_party_notices() {
    let Some(window) = with_app(|a| a.window.clone()) else { return };
    crate::notices::show(&window);
}

fn about() {
    let Some(window) = with_app(|a| a.window.clone()) else { return };
    gtk::AboutDialog::builder()
        .transient_for(&window)
        .modal(true)
        .program_name("Rookparcel")
        .logo_icon_name(APP_ID)
        .version(profile::version())
        .comments(tr!(AboutShort))
        .website("https://github.com/Balls0fSteel/Rookparcel")
        .build()
        .present();
}

/// A search box's placeholder `cue`, and a width that shows it whole: 200 px, or the cue's
/// width and the box's icons and padding where a translation is longer ("Rechercher dans les
/// noms des torrents"), up to 360 px.
pub fn fit_cue(entry: &gtk::SearchEntry, cue: &str) {
    entry.set_placeholder_text(Some(cue));
    entry.update_property(&[gtk::accessible::Property::Label(cue)]);
    entry.set_width_chars(1);
    let text = entry.create_pango_layout(Some(cue)).pixel_size().0;
    entry.set_size_request((text + 40).clamp(200, 360), -1);
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    #[test]
    fn accelerators_are_unique_across_application_window_and_list() {
        let mut seen = std::collections::HashMap::new();
        for &(action, keys) in APP_KEYS.iter().chain(&LIST_KEYS) {
            for key in keys {
                let lower = key.to_ascii_lowercase();
                let mut parts: Vec<_> = lower.split('>').collect();
                parts.sort_unstable();
                let previous = seen.insert(parts.join(">"), action);
                assert!(previous.is_none(), "{key}: {action} conflicts with {previous:?}");
            }
        }
    }

    /// Bug hunt 14, once more: a SIGTERM while the closing window waits for a SIGTERM-started
    /// close quits again (and `quit_app` then leaves the closing window to end the application)
    /// instead of killing the process. Without the handler the test run itself would end here.
    #[test]
    fn every_quit_signal_is_handled() {
        static QUITS: AtomicUsize = AtomicUsize::new(0);
        // the `_local` sources go to the global default context, as the application's do
        let context = glib::MainContext::default();
        let _owner = context.acquire().unwrap();
        watch_quit_signals(|| {
            QUITS.fetch_add(1, Ordering::SeqCst);
        });
        let pid = std::process::id().to_string();
        for n in 1..=3 {
            // to the whole process, as `kill` and systemd send it
            let sent = std::process::Command::new("kill").args(["-s", "TERM", &pid]).status();
            assert!(sent.is_ok_and(|s| s.success()));
            while QUITS.load(Ordering::SeqCst) < n {
                context.iteration(true);
            }
        }
    }

    /// The menu's actions in order, each with the submenu it sits in (`""`: the top level).
    fn menu_actions(model: &gio::MenuModel, submenu: &str, out: &mut Vec<(String, String)>) {
        for i in 0..model.n_items() {
            let action = model.item_attribute_value(i, "action", None).and_then(|v| v.get::<String>());
            if let Some(action) = action {
                out.push((submenu.to_owned(), action));
            }
            if let Some(section) = model.item_link(i, "section") {
                menu_actions(&section, submenu, out);
            }
            if let Some(sub) = model.item_link(i, "submenu") {
                let label = model.item_attribute_value(i, "label", None).and_then(|v| v.get::<String>());
                menu_actions(&sub, &label.unwrap_or_default(), out);
            }
        }
    }

    /// File > Export/Import (D109): Export and Import Backup, then the other clients' imports, in
    /// sections of their own.
    #[test]
    fn export_import_holds_the_backups_then_the_client_imports() {
        let menu = backup_menu();
        assert_eq!(menu.n_items(), 2);
        let mut out = Vec::new();
        menu_actions(menu.upcast_ref(), "", &mut out);
        let actions: Vec<String> = out.into_iter().map(|(_, a)| a).collect();
        let mut expected = vec!["win.export-backup".to_owned(), "win.import-backup".to_owned()];
        expected.extend(Client::ALL.iter().map(|c| format!("win.import-{}", c.id())));
        assert_eq!(actions, expected);
    }

    #[test]
    fn after_restore_is_taken_out_of_the_arguments() {
        let mut args: Vec<String> =
            ["--profile", "work", AFTER_RESTORE, "a.torrent"].map(String::from).to_vec();
        assert!(take_after_restore(&mut args));
        assert_eq!(args, ["--profile", "work", "a.torrent"]);
        assert!(!take_after_restore(&mut args));
        assert_eq!(args.len(), 3);
    }

    /// G1: while the windows are locked an action does nothing, whether a menu, a shortcut or
    /// another program on the session bus (`org.gtk.Actions`) activates it, but Quit and Lock;
    /// unlocked, every one acts. Every action of the window and the application is made by
    /// `action` or `stateful_action`, which put the check first.
    #[test]
    fn actions_are_refused_while_locked() {
        thread_local! {
            static FAKE: Cell<bool> = const { Cell::new(false) };
        }
        fn fake() -> bool {
            FAKE.with(Cell::get)
        }
        let names =
            ["copy-magnet", "export-torrent", "tag-new", "tag-delete", "sequential", "tag-0", "quit", "lock"];
        use gio::SimpleAction as Plain;
        let ran = Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
        let group = gio::SimpleActionGroup::new();
        for name in names {
            let a = gate(Plain::new(name, None), fake);
            let r = ran.clone();
            a.connect_activate(move |a, _| r.borrow_mut().push(a.name().to_string()));
            group.add_action(&a);
        }
        let stateful = gate(Plain::new_stateful("first-last", None, &false.to_variant()), fake);
        let r = ran.clone();
        stateful.connect_activate(move |a, _| {
            a.set_state(&true.to_variant());
            r.borrow_mut().push("first-last".into());
        });
        group.add_action(&stateful);
        FAKE.with(|f| f.set(true));
        for name in names.iter().chain(&["first-last"]) {
            group.activate_action(name, None);
        }
        assert_eq!(*ran.borrow(), ["quit", "lock"]);
        assert_eq!(stateful.state().and_then(|s| s.get::<bool>()), Some(false));
        FAKE.with(|f| f.set(false));
        ran.borrow_mut().clear();
        for name in names.iter().chain(&["first-last"]) {
            group.activate_action(name, None);
        }
        assert_eq!(ran.borrow().len(), names.len() + 1);
        assert_eq!(stateful.state().and_then(|s| s.get::<bool>()), Some(true));
        // the windows' own lock state is the one the made actions ask
        let done = Rc::new(Cell::new(0));
        let a = action("export-torrent", None);
        let d = done.clone();
        a.connect_activate(move |_, _| d.set(d.get() + 1));
        LOCKED.with(|l| l.set(true));
        a.activate(None);
        assert_eq!(done.get(), 0);
        LOCKED.with(|l| l.set(false));
        a.activate(None);
        assert_eq!(done.get(), 1);
        // no action made any other way: only the two helpers call the constructors
        let src = include_str!("app.rs");
        assert_eq!(src.matches(concat!("gio::SimpleAction", "::new")).count(), 2);
    }

    /// D73: the download order check items follow Initial Seeding in Advanced; Copy Magnet Link
    /// and Export .torrent sit in the top level, in their own section, before Advanced.
    #[test]
    fn the_torrent_menu_has_the_d73_items() {
        let state = MenuState {
            labels: Vec::new(),
            tags: Vec::new(),
            single_done: false,
            suspicious: false,
            when_done: true,
        };
        let menu = torrent_menu(&state);
        let mut items = Vec::new();
        menu_actions(menu.upcast_ref(), "", &mut items);
        let at = |action: &str| items.iter().position(|(_, a)| a == action).unwrap();
        let advanced = gtk_mnemonic(tr!(MenuAdvanced));
        // When This Download Completes ▸ (D116)
        for (i, _) in when_done_items().enumerate() {
            assert_eq!(items[at(&format!("win.when-done-{i}"))].0, gtk_mnemonic(tr!(MenuWhenDone)));
        }
        for action in ["win.super-seed", "win.sequential", "win.first-last"] {
            assert_eq!(items[at(action)].0, advanced, "{action}");
        }
        assert_eq!(at("win.sequential"), at("win.super-seed") + 1);
        assert_eq!(at("win.first-last"), at("win.sequential") + 1);
        for action in ["win.copy-magnet", "win.export-torrent"] {
            assert_eq!(items[at(action)].0, "", "{action}");
        }
        assert_eq!(at("win.export-torrent"), at("win.copy-magnet") + 1);
        assert!(at("win.reannounce") < at("win.copy-magnet"));
        assert!(at("win.export-torrent") < at("win.set-location"));
        // their own section: not in Update Tracker's
        let sections: Vec<gio::MenuModel> =
            (0..menu.n_items()).filter_map(|i| menu.item_link(i, "section")).collect();
        let actions_of = |m: &gio::MenuModel| {
            let mut v = Vec::new();
            menu_actions(m, "", &mut v);
            v.into_iter().map(|(_, a)| a).collect::<Vec<_>>()
        };
        assert!(sections.iter().any(|s| actions_of(s) == ["win.copy-magnet", "win.export-torrent"]));
        // the two check items' actions are the ones `add_actions` makes from FLAG_ITEMS
        assert_eq!(FLAG_ITEMS.map(|(n, _)| format!("win.{n}")), ["win.sequential", "win.first-last"]);
        // D93: Why Suspicious? only for one torrent the fake download check held or marked, first
        assert!(!items.iter().any(|(_, a)| a == "win.why-suspicious"));
        // no such submenu where the choice is not offered
        let menu = torrent_menu(&MenuState { suspicious: true, when_done: false, ..state });
        let mut items = Vec::new();
        menu_actions(menu.upcast_ref(), "", &mut items);
        assert!(!items.iter().any(|(_, a)| a.starts_with("win.when-done")));
        assert_eq!(items[0], (String::new(), "win.why-suspicious".to_owned()));
    }

    /// D76: Tags follows Label and has its order: New Tag... and Remove All Tags, then a check
    /// item per tag; a tag's `&` and `_` are its own text.
    #[test]
    fn the_torrent_menu_has_the_tags_submenu() {
        let tags = vec!["R&B".to_owned(), "my_tag".to_owned()];
        let menu = torrent_menu(&MenuState {
            labels: vec!["x".into()],
            tags,
            single_done: false,
            suspicious: false,
            when_done: false,
        });
        let mut items = Vec::new();
        menu_actions(menu.upcast_ref(), "", &mut items);
        let at = |action: &str| items.iter().position(|(_, a)| a == action).unwrap();
        let tags_menu = gtk_mnemonic(tr!(MenuTags));
        for action in ["win.tag-0", "win.tag-1", "win.tag-new", "win.tag-clear"] {
            assert_eq!(items[at(action)].0, tags_menu, "{action}");
        }
        assert!(at("win.label") < at("win.tag-new"));
        // Label's order: the commands first, then the names
        assert!(at("win.tag-new") < at("win.tag-clear") && at("win.tag-clear") < at("win.tag-0"));
        assert!(at("win.tag-0") < at("win.tag-1"));
        let sub = tags_menu_model(&menu);
        let texts: Vec<String> = (0..sub.n_items())
            .filter_map(|i| sub.item_link(i, "section"))
            .flat_map(|s| {
                (0..s.n_items())
                    .filter_map(|i| s.item_attribute_value(i, "label", None).and_then(|v| v.get::<String>()))
                    .collect::<Vec<_>>()
            })
            .collect();
        assert_eq!(texts.len(), 4, "{texts:?}");
        assert_eq!(texts[2..], ["R&B".to_owned(), "my__tag".to_owned()]);
        let group = tag_group_menu();
        let mut items = Vec::new();
        menu_actions(group.upcast_ref(), "", &mut items);
        let actions: Vec<&str> = items.iter().map(|(_, a)| a.as_str()).collect();
        assert_eq!(actions, ["win.tag-create", "win.tag-delete"]);
    }

    /// Options > Columns is the list header's menu itself, in a section of its own after RSS
    /// and before Auto Shutdown: a check item per column, the actions `add_actions` makes.
    #[test]
    fn options_hold_the_header_columns() {
        let columns = gio::Menu::new();
        fill_columns(&columns, Column::ALL);
        let options = options_menu(&columns);
        let mut items = Vec::new();
        menu_actions(options.upcast_ref(), "", &mut items);
        let expected: Vec<String> =
            Column::ALL.iter().map(|&c| format!("win.{}", column_action(c))).collect();
        let title = gtk_mnemonic(tr!(MenuColumns));
        let in_columns: Vec<&String> = items.iter().filter(|(s, _)| *s == title).map(|(_, a)| a).collect();
        assert_eq!(in_columns, expected.iter().collect::<Vec<_>>());
        let at = |action: &str| items.iter().position(|(_, a)| a == action).unwrap();
        assert!(at("win.rss") < at(&expected[0]));
        assert!(at(&expected[expected.len() - 1]) < at("win.auto-shutdown-0"));
        let sections: Vec<gio::MenuModel> =
            (0..options.n_items()).filter_map(|i| options.item_link(i, "section")).collect();
        let shared = sections.iter().filter(|s| s.n_items() == 1).filter_map(|s| s.item_link(0, "submenu"));
        assert_eq!(shared.filter(|m| *m == columns.clone().upcast::<gio::MenuModel>()).count(), 1);
        // filled again (a second window) it holds each column once
        fill_columns(&columns, Column::ALL);
        assert_eq!(columns.n_items() as usize, Column::ALL.len());
    }

    /// (action, label) of a menu's items, in order.
    fn items(menu: &gio::Menu) -> Vec<(String, String)> {
        let attr = |i, name: &str| {
            menu.item_attribute_value(i, name, None).and_then(|v| v.get::<String>()).unwrap_or_default()
        };
        (0..menu.n_items()).map(|i| (attr(i, "action"), attr(i, "label"))).collect()
    }

    #[test]
    fn the_detail_tabs_header_menus_list_every_column_of_the_table() {
        // issue #24: every tab with a column menu lists all its columns, titled as the headers
        for tab in [Tab::Trackers, Tab::Peers, Tab::Pieces, Tab::Files] {
            let items = items(&detail_columns_menu(tab));
            let defs = column_defs(tab, true);
            assert_eq!(items.len(), defs.len(), "{tab:?}");
            for (col, def) in defs.iter().enumerate() {
                let action = detail_column_menu_action(tab, col);
                let found = items.iter().find(|(a, _)| *a == action);
                assert_eq!(found.map(|(_, l)| l.as_str()), Some(lang::text(def.0)), "{tab:?} {col}");
            }
        }
        // the columns with a switch of their own use its action, so the two menus agree
        let peers = items(&detail_columns_menu(Tab::Peers));
        assert!(peers.iter().any(|(a, _)| a == "win.peers-port"));
        assert!(peers.iter().any(|(a, _)| a == "win.peers-dl"));
        assert!(items(&detail_columns_menu(Tab::Files)).iter().any(|(a, _)| a == "win.files-piece-bars"));
        // the Peers menu lists the Port column where the table has it, after the IP column
        assert_eq!(peers[1].0, "win.peers-port");
        // the other columns have an action each
        assert_eq!(detail_column_action(Tab::Pieces, 2), format!("dcol-{}-2", Tab::Pieces.index()));
        assert!(column_is_required(Tab::Trackers, 0) && !column_is_required(Tab::Trackers, 1));
    }

    /// The Tags submenu of the torrent menu.
    fn tags_menu_model(menu: &gio::Menu) -> gio::MenuModel {
        fn find(m: &gio::MenuModel, title: &str) -> Option<gio::MenuModel> {
            for i in 0..m.n_items() {
                if let Some(sub) = m.item_link(i, "submenu") {
                    let label = m.item_attribute_value(i, "label", None).and_then(|v| v.get::<String>());
                    if label.as_deref() == Some(title) {
                        return Some(sub);
                    }
                }
                if let Some(found) = m.item_link(i, "section").and_then(|s| find(&s, title)) {
                    return Some(found);
                }
            }
            None
        }
        find(menu.upcast_ref(), &gtk_mnemonic(tr!(MenuTags))).unwrap()
    }
}
