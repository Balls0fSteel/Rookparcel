//! UI-agnostic client logic shared by every Rookparcel frontend (Win32, GTK, nox).
//!
//! Anything that decides *what* the user sees or *what* a user action means lives here, so the
//! frontends only decide *how* it is drawn:
//!
//! * [`lang`]: the string tables: every user-visible string by key, per language ([`tr!`]).
//! * [`fmt`]: µTorrent-style number formatting (sizes, speeds, ETA, ratio, percent).
//! * [`status`]: status text ("[F] Downloading", "Queued Seed", ...) and category filters.
//! * [`add`]: the Add New Torrent dialog's file tree, choices and recent save folders.
//! * [`actions`]: µTorrent's Start / Force Start / Pause / Stop on top of libtorrent's flags.
//! * [`columns`]: the torrent list's columns (titles, widths, cell text, sort order).
//! * [`detail`]: the Trackers, Peers and Files tabs' columns and cell text.
//! * [`model`]: the filtered, sorted torrent list behind a virtual list view.
//! * [`tags`]: tags (D76): the names, the preferences and a selection's Tags commands.
//! * [`prefs`]: a small `key=value` preferences file for layout and frontend options.
//! * [`settings`]: the engine settings by libtorrent name (the Advanced preferences table).
//! * [`secret`]: the proxy password sealed with DPAPI in the preferences file (Windows).
//! * [`options`]: what the Preferences dialog edits, loaded from and stored to the preferences.
//! * [`palette`]: the colours of the parts the GUIs draw themselves, for light and dark pages.
//! * [`scheduler`]: the weekly scheduler (table, modes, what to change when the hour turns).
//! * [`torrent_folders`]: the `.torrent` folders (stored copies, finished jobs, auto-load).
//! * [`export`]: Copy Magnet Link and Export .torrent (D73).
//! * [`backup`]: File > Export/Import: a profile as an editable zip, checked on the way back (D109).
//! * [`exclude`]: files left unchecked when a torrent is added (D74), by [`patterns`].
//! * [`ip_filter_list`]: the IP filter's block list fetched from a web address (D75).
//! * [`ip_filter_log`]: the IP filter's Logger lines: loads, an unused list, blocked peers (#42).
//! * [`rss`]: RSS / Atom feeds and the RSS Downloader (filters, episodes, history, `rss.dat`).
//! * [`properties`]: the Torrent Properties dialog (trackers, limits, seeding goal, switches).
//! * [`remote`]: remote mode's Connect to Remote step (the form, certificates, failure texts).
//! * [`seeding`]: the seeding goal: when a queued seed is stopped or held to an upload rate.
//! * [`auto_shutdown`]: Options > Auto Shutdown (quit, standby, hibernate or shut down when done).
//! * [`scrape`]: the periodic scrape that gives stopped and queued torrents their swarm counts.
//! * [`update`]: the update check: when, what is newer, the status bar's notice.
//! * [`import`]: File > Import: torrents from qBittorrent's `BT_backup` or µTorrent's `resume.dat`.
//! * [`profile`]: profiles and portable mode: which folder this process keeps its files in.
//! * [`network`]: "Use only this network" (D54): the adapters, the rule's controls, the status.
//! * [`setup_guide`]: the Setup Guide (D53): the first start's questions and what they set.
//! * [`whats_new`]: What's New (D105): after an update, the new features worth a look, once.
//! * [`app`]: the toolkit-free controller a GUI drives (D61): the alert loop, the timer and
//!   the torrent commands of GTK's `App`, without widgets.

/// The version a build shows (title bars, About, `--version`): [`rookparcel_core::VERSION`] with
/// `-dev.<commit>` when it is not a tagged release, and `.dirty` from `1_build.bat` when the tree
/// had uncommitted changes (`build.rs`, D37). Protocol and update-check code keeps the plain
/// version; this is for telling builds apart.
pub const BUILD: &str = env!("ROOKPARCEL_BUILD_VERSION");

/// "Rookparcel <build>", where µTorrent 2.2.1 showed "µTorrent 2.2.1": the main window's title
/// and the tray icon's tooltip.
pub const NAME_BUILD: &str = concat!("Rookparcel ", env!("ROOKPARCEL_BUILD_VERSION"));

pub mod actions;
pub mod add;
pub mod app;
pub mod auto_shutdown;
pub mod backup;
pub mod batch;
pub mod closing;
pub mod columns;
pub mod create;
pub mod detail;
pub mod exclude;
pub mod export;
pub mod fake_check;
pub mod fake_hold;
pub mod fmt;
pub mod geoip;
pub mod guard;
pub mod help;
pub mod icon_pack;
pub mod icons;
pub mod import;
pub mod integration;
pub mod ip_filter_list;
pub mod ip_filter_log;
pub mod lang;
pub mod legacy;
pub mod limits;
pub mod model;
pub mod network;
pub mod options;
pub mod palette;
pub mod patterns;
pub mod pref_pages;
pub mod prefs;
pub mod profile;
pub mod properties;
pub mod remote;
pub mod rss;
pub mod scheduler;
pub mod scrape;
pub mod search;
pub mod secret;
pub mod seeding;
pub mod settings;
pub mod setup_guide;
pub mod statistics;
pub mod status;
pub mod tags;
pub mod torrent_folders;
pub mod tracker_list;
pub mod transfer_cap;
pub mod typeahead;
pub mod ui_lock;
pub mod update;
pub mod whats_new;

/// D46. This is a build choice, never read from the running user's environment.
pub const STORE: bool =
    cfg!(windows) && (option_env!("ROOKPARCEL_STORE").is_some() || option_env!("PATORRENT_STORE").is_some());
