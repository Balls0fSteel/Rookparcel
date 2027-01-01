//! The µTorrent 2.2.1 main window: menu, toolbar, category tree, torrent list, detail tabs and
//! status bar, on the real engine.
//!
//! Threading: the engine runs on its own thread and only ever posts `WM_APP_ALERTS` here. All
//! window state lives in a thread-local [`App`]. Controls send notifications synchronously, so
//! state is borrowed only for short stretches and never across a call that can notify back
//! (list view selection changes, tree selection, message boxes, menus).

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::{Arc, Mutex, MutexGuard};

use rookparcel_core::fetch::FetchProxy;
use rookparcel_core::metainfo::TorrentInfo;
use rookparcel_core::run_program::RunProgram;
use rookparcel_core::util::lockfile;
use rookparcel_core::util::time::{local_utc_offset, unix_now};
use rookparcel_core::{
    AddTorrentParams, Alert, CapEvent, IpFilter, MockConfig, MoveCompleted, MoveFlags, QueueMove,
    RemoveFlags, Session, SessionHandle, SessionParams, SessionStats, Settings, TorrentFlags, TorrentId,
    TorrentSource, same_dir,
};
use rookparcel_frontend::auto_shutdown::{self, Action as AutoAction, AutoShutdown, Mode as AutoMode, Step};
use rookparcel_frontend::backup::wizard::{self, Target};
use rookparcel_frontend::backup::{Layout, restore};
use rookparcel_frontend::columns::Column;
use rookparcel_frontend::detail::{self, PRIORITIES};
use rookparcel_frontend::fake_check::Level;
use rookparcel_frontend::fake_hold;
use rookparcel_frontend::geoip::{Country, GeoIp};
use rookparcel_frontend::icon_pack;
use rookparcel_frontend::icons::{
    PRIORITY_ICONS, UiIcon, category_icon, network_icon, tab_icon, toolbar_size,
};
use rookparcel_frontend::import;
use rookparcel_frontend::ip_filter_list::{self, IpFilterList};
use rookparcel_frontend::ip_filter_log;
use rookparcel_frontend::lang::{self, S};
use rookparcel_frontend::limits;
use rookparcel_frontend::model::{Filter, TorrentList};
use rookparcel_frontend::options::{self, GuiOptions, Options};
use rookparcel_frontend::pref_pages::Features;
use rookparcel_frontend::prefs::Prefs;
use rookparcel_frontend::properties::{self, Properties, TorrentProps};
use rookparcel_frontend::rss::view::{self as rss_view, ItemRow};
use rookparcel_frontend::rss::{AddRequest, Download, FeedId, RssDownloader, Worker};
use rookparcel_frontend::scheduler::{Mode, Schedule, Scheduler};
use rookparcel_frontend::scrape::Scrapes;
use rookparcel_frontend::search::{Source as SearchSource, load_sources, store_sources};
use rookparcel_frontend::seeding::{SeedGoal, SeedingGoal};
use rookparcel_frontend::setup_guide;
use rookparcel_frontend::status::{self, Category, row_icon};
use rookparcel_frontend::tags::{self, TagState};
use rookparcel_frontend::torrent_folders::{self, TorrentFiles, TorrentFolders, Watcher};
use rookparcel_frontend::tracker_list::{self, TrackerList};
use rookparcel_frontend::transfer_cap::{self, Chart, SpeedGraph};
use rookparcel_frontend::ui_lock::{self, Form};
use rookparcel_frontend::update::{self, Checker, Kind, Manifest, Version};
use rookparcel_frontend::whats_new;
use rookparcel_frontend::{actions, add, create, exclude, export, fmt, profile, settings, tr};
use rookparcel_nox::webui::{AutoShutdownRequest, AutoShutdownState, Rss, WebUi};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::DataExchange::COPYDATASTRUCT;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Shutdown::{ShutdownBlockReasonCreate, ShutdownBlockReasonDestroy};
use windows_sys::Win32::System::SystemInformation::{GetLocalTime, GetSystemTime};
use windows_sys::Win32::System::Time::SystemTimeToFileTime;
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::HiDpi::{GetDpiForWindow, SystemParametersInfoForDpi};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, GetKeyState, IsWindowEnabled, ReleaseCapture, SetCapture, SetFocus, VK_ADD, VK_CONTROL,
    VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_LEFT, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SUBTRACT,
    VK_TAB, VK_UP,
};
use windows_sys::Win32::UI::Shell::{
    DefSubclassProc, DragAcceptFiles, DragFinish, DragQueryFileW, FOLDERID_Downloads, HDROP,
    SHGetKnownFolderPath, SetWindowSubclass, ShellExecuteW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::{PCWSTR, w};

use crate::closing;
use crate::controls;
use crate::details::{self, Detail, Page, PaintCtx};
use crate::dialogs;
use crate::icons::{self, Icon};
use crate::integration::{self, Integration, Keys};
use crate::lock::{self, LockUi, Popup, ResetBy};
use crate::search::{self as search_ui, SearchMode};
use crate::shutdown::{self, Outcome, Power};
use crate::tray;
use crate::updater;
use crate::util::{child, copy_to, exe_path, point_from_lparam, rtl, scale, send, unscale, wide};
use crate::webui_host::{self, Edit, Setup as WebSetup, Status as WebStatus, View as WebView, WindowHost};
use rookparcel_frontend::STORE;

#[path = "bench.rs"]
mod bench;

pub const WM_APP_ALERTS: u32 = WM_APP + 1;
const WM_APP_TRAY: u32 = WM_APP + 2;
/// A URL download finished; `lParam` names its `UrlResult` (`posted`).
const WM_APP_URL: u32 = WM_APP + 3;
/// Arguments forwarded by a second instance are waiting in [`FORWARDED_ARGS`].
const WM_APP_ARGS: u32 = WM_APP + 4;
/// Auto Shutdown: the work is done, show the countdown; `wParam` = seconds.
const WM_APP_COUNTDOWN: u32 = WM_APP + 5;
/// An RSS fetch finished (posted from its worker thread): `App::rss_worker` has a result.
const WM_APP_RSS: u32 = WM_APP + 7;
/// A magnet added through the Add New Torrent dialog has its metadata: `App::awaiting` has it.
const WM_APP_MAGNET: u32 = WM_APP + 8;
/// An update check finished (posted from its worker thread); `lParam` is a
/// `Box<Result<Manifest, String>>`.
const WM_APP_UPDATE: u32 = WM_APP + 9;
/// The Web UI this window serves: what a browser changed is queued (`wparam` 0), or a browser
/// asked for the exit (`wparam` 1).
pub(crate) const WM_APP_WEBUI: u32 = WM_APP + 10;
// WM_APP + 11 is `theme::WM_APP_THEME`.
/// Rookparcel is locked and was asked to show itself (D69): the PIN prompt, or the open one to
/// the front. Posted, so that no prompt runs inside a message another program waits for.
const WM_APP_UNLOCK: u32 = WM_APP + 12;
/// A second start asked to remove the PIN (`lock::COPYDATA_RESET_LOCK`); `wParam` is the
/// `lock::ResetBy` code.
const WM_APP_RESET_LOCK: u32 = WM_APP + 13;
/// Preferences chose another icon pack (D91): every icon is drawn again from it, once the
/// state that applied the choice is released.
const WM_APP_ICONS: u32 = WM_APP + 14;
/// The main window was shown: the box about a newer version, held while it was hidden or
/// minimized ([`update_done`]), comes now. Posted, as the window may be shown inside a message
/// another program waits for (the tray's click).
const WM_APP_HELD_UPDATE: u32 = WM_APP + 15;
/// What's New (D105) after an update, once the main window is shown ([`App::whats_new_held`]).
/// Posted, as the window may be shown inside a message another program waits for.
const WM_APP_WHATS_NEW: u32 = WM_APP + 16;
/// `COPYDATASTRUCT::dwData` for arguments forwarded by a second instance.
pub const COPYDATA_ARGS: usize = 0x4c54_4152;

/// The arguments a second instance forwarded, or `None` for another message or no data. A
/// `WM_COPYDATA` with `cbData` 0 may carry a null `lpData` (SEC-25).
pub(crate) fn copydata_args(cds: &COPYDATASTRUCT) -> Option<Vec<String>> {
    if cds.dwData != COPYDATA_ARGS || cds.lpData.is_null() || cds.cbData < 2 || cds.lpData as usize % 2 != 0 {
        return None;
    }
    // SAFETY: the sender's cbData bytes at lpData, valid while the message is handled
    let words = unsafe { std::slice::from_raw_parts(cds.lpData as *const u16, cds.cbData as usize / 2) };
    Some(dialogs::split_nul(words))
}

/// Takes `WM_COPYDATA` only from processes of this window's integrity level or above, the
/// default that `MSGFLT_ALLOW` used to lift (SEC-25): forwarded sources may be added without a
/// dialog, so a sandboxed (low integrity) process must not send them, nor a standard one to a
/// Rookparcel running as administrator.
pub(crate) unsafe fn refuse_lower_integrity_copydata(hwnd: HWND) {
    unsafe { ChangeWindowMessageFilterEx(hwnd, WM_COPYDATA, MSGFLT_DISALLOW, null_mut()) };
}

/// The main window's class for the installed copy's folder (`%APPDATA%\Rookparcel`), which the
/// installer looks for (`FindWindow` in `rookparcel.nsi`).
const DEFAULT_MAIN_CLASS: &str = "RookparcelMainWnd";

/// The main window's class, keyed by its settings folder ([`main_class_name`]), so a second
/// start hands its torrents to the window of its own folder (`instance` in `main.rs`) and
/// never to a portable copy's, or the other way round.
pub fn main_class() -> PCWSTR {
    static CLASS: std::sync::OnceLock<Vec<u16>> = std::sync::OnceLock::new();
    CLASS.get_or_init(|| wide(&own_main_class_name())).as_ptr()
}

/// [`main_class_name`] for this copy: keyed by the folder it really keeps its files in
/// ([`instance_dir`]). The Microsoft Store build with a private AppData folder (D109,
/// `docs/work/msix.md`) gets a class of its own, so the regular copy's second start never
/// hands its torrents to the Store copy's window, nor the other way round; one sharing the
/// real folder (setup installed first, D46) keeps the installed copy's class.
fn own_main_class_name() -> String {
    let p = profile::current();
    let (dir, real) = (base_data_dir(), instance_dir(&base_data_dir()));
    main_class_name(&real, p.is_default() && p.portable_root.is_none() && real == dir)
}

/// The folder that tells this copy's single instance apart (its mutex and main window class):
/// `dir`, or for the Microsoft Store build the package's private copy of it when Windows keeps
/// it there ([`crate::backup::real_folder`]). Two copies with separate files are separate
/// instances; two on the same files are one.
pub fn instance_dir(dir: &Path) -> PathBuf {
    crate::backup::real_folder(dir)
}

/// The class of the hidden window that takes a second start's arguments while a first start's
/// Setup Guide runs (D53), when there is no main window yet: [`main_class`]'s name with
/// `.Waiting`, which `instance` in `main.rs` looks for when it finds no main window.
pub fn waiting_class() -> PCWSTR {
    static CLASS: std::sync::OnceLock<Vec<u16>> = std::sync::OnceLock::new();
    CLASS.get_or_init(|| wide(&format!("{}.Waiting", own_main_class_name()))).as_ptr()
}

/// What second starts handed to the waiting window, added once the main window exists.
static WAITING_ARGS: Mutex<Vec<String>> = Mutex::new(Vec::new());

thread_local! {
    /// What second starts handed to the main window, added (`WM_APP_ARGS`) once their
    /// `WM_COPYDATA` has returned; both run on the window's thread. Kept outside the window's
    /// state, which may be borrowed, or taken during the close, when the message arrives.
    static FORWARDED_ARGS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// Takes the arguments [`take_forwarded`] parked.
fn take_forwarded_args() -> Vec<String> {
    FORWARDED_ARGS.with(|f| std::mem::take(&mut *f.borrow_mut()))
}

/// The main window's answer to a second start's arguments (`WM_COPYDATA`): parked for
/// `WM_APP_ARGS` and 1, or 0 while the window closes ([`EXITING_PROP`]): its engine is
/// stopping, so the second start waits for this process to end and runs them itself.
unsafe fn take_forwarded(hwnd: HWND, args: Vec<String>) -> LRESULT {
    unsafe {
        if !GetPropW(hwnd, EXITING_PROP).is_null() {
            return 0;
        }
        // The first posted message can drain several starts together.
        let count = args.len();
        FORWARDED_ARGS.with(|f| f.borrow_mut().extend(args));
        PostMessageW(hwnd, WM_APP_ARGS, count, 0);
        1
    }
}

unsafe extern "system" fn waiting_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_COPYDATA {
        if lparam != 0 {
            // SAFETY: a WM_COPYDATA's lparam points at its COPYDATASTRUCT while it is handled
            if let Some(args) = copydata_args(unsafe { &*(lparam as *const COPYDATASTRUCT) }) {
                WAITING_ARGS.lock().unwrap_or_else(|e| e.into_inner()).extend(args);
            }
        }
        return 1;
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// Creates the waiting window: hidden, and top level so that `FindWindow` finds it. Null if
/// it could not be made (a second start then waits for the main window as before).
unsafe fn waiting_window() -> HWND {
    unsafe {
        let instance = GetModuleHandleW(null());
        let mut wc: WNDCLASSEXW = zeroed();
        wc.cbSize = size_of::<WNDCLASSEXW>() as u32;
        wc.lpfnWndProc = Some(waiting_proc);
        wc.hInstance = instance;
        wc.lpszClassName = waiting_class();
        RegisterClassExW(&wc);
        let hwnd = CreateWindowExW(
            0,
            waiting_class(),
            null(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if !hwnd.is_null() {
            refuse_lower_integrity_copydata(hwnd);
        }
        hwnd
    }
}

/// Closes the waiting window and returns what it was handed.
unsafe fn close_waiting_window(hwnd: HWND) -> Vec<String> {
    if !hwnd.is_null() {
        unsafe { DestroyWindow(hwnd) };
    }
    std::mem::take(&mut *WAITING_ARGS.lock().unwrap_or_else(|e| e.into_inner()))
}

/// [`DEFAULT_MAIN_CLASS`] for the default folder; for any other, the name with `.` and 16 hex
/// digits of the FNV-1a 64 hash of the folder in lower case (Windows paths ignore case).
pub(crate) fn main_class_name(dir: &Path, default: bool) -> String {
    if default {
        return DEFAULT_MAIN_CLASS.to_owned();
    }
    let hash = dir
        .to_string_lossy()
        .to_lowercase()
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    format!("{DEFAULT_MAIN_CLASS}.{hash:016x}")
}

/// Set on the main window while it saves its state and stops the engine: a second instance
/// then waits for this one to exit and starts in its place (`instance` in `main.rs`), as the
/// window takes no torrents any more.
pub const EXITING_PROP: PCWSTR = w!("Rookparcel.Exiting");
/// A remote window's class: a second local start looks for [`main_class`] only, so it never
/// hands its torrents to a remote window.
const REMOTE_CLASS: PCWSTR = w!("RookparcelRemoteWnd");
const FIELD_CLASS: PCWSTR = w!("RookparcelGeneralField");
const PANEL_CLASS: PCWSTR = w!("RookparcelPanel");
const TIMER_REFRESH: usize = 1;
const TIMER_OPEN: usize = 3;

const IDC_TOOLBAR: usize = 10;
const IDC_TREE: usize = 11;
const IDC_LIST: usize = 12;
const IDC_TABS: usize = 13;
const IDC_STATUS: usize = 14;
/// The toolbar's search box.
const IDC_SEARCH: usize = 15;
/// The arrow beside it that opens its drop-down (filter, or search a source; D41).
const IDC_SEARCH_MENU: usize = 16;
/// The Files tab's filter box and the count beside it (D50).
const IDC_FILES_FILTER: usize = 17;
const IDC_FILES_COUNT: usize = 18;
/// The × at the filter box's right end that empties it, shown while it has text.
const IDC_FILES_CLEAR: usize = 19;
/// The count's `SS_RIGHT | SS_CENTERIMAGE | SS_NOPREFIX`.
const FILES_COUNT_STYLE: u32 = 0x2 | 0x200 | 0x80;
const IDC_PAGE: usize = 20;
/// The pieces list inside the Pieces panel.
const IDC_PIECE_LIST: usize = 30;
/// The View ▾ button at the left of the strip over the Files and Peers tabs: the tab's display
/// options, which its right-click menu also has.
const IDC_DETAIL_VIEW: usize = 32;
/// The Speed tab's graph drop-down (D108), a child of the Speed panel.
const IDC_SPEED_GRAPH: usize = 33;
/// How often the Speed tab asks the engine for the daily history while it shows a chart (D108).
const USAGE_HISTORY_EVERY: std::time::Duration = std::time::Duration::from_secs(30);
/// Tree item parameters from here on are the Feeds branch (`App::feed_tree` index).
const FEED_PARAM: usize = 1_000_000;

mod cmd {
    pub const ADD: u16 = 100;
    pub const ADD_URL: u16 = 101;
    pub const CREATE: u16 = 102;
    pub const EXIT: u16 = 103;
    pub const PREFS: u16 = 104;
    pub const SHOW_TOOLBAR: u16 = 105;
    pub const SHOW_DETAILS: u16 = 106;
    pub const SHOW_STATUS: u16 = 107;
    pub const SHOW_TREE: u16 = 108;
    pub const ABOUT: u16 = 109;
    pub const REMOVE: u16 = 110;
    pub const REMOVE_DATA: u16 = 111;
    pub const START: u16 = 112;
    pub const FORCE_START: u16 = 113;
    pub const PAUSE: u16 = 114;
    pub const STOP: u16 = 115;
    pub const UP: u16 = 116;
    pub const DOWN: u16 = 117;
    pub const RECHECK: u16 = 118;
    pub const REANNOUNCE: u16 = 119;
    pub const OPEN_FOLDER: u16 = 120;
    pub const SELECT_ALL: u16 = 121;
    pub const TRAY_TOGGLE: u16 = 122;
    pub const START_ALL: u16 = 123;
    pub const STOP_ALL: u16 = 124;
    pub const LABEL_NEW: u16 = 125;
    pub const LABEL_NONE: u16 = 126;
    pub const CLOSE_TO_TRAY: u16 = 127;
    pub const MIN_TO_TRAY: u16 = 128;
    pub const QUEUE_TOP: u16 = 129;
    pub const QUEUE_BOTTOM: u16 = 130;
    pub const SUPER_SEED: u16 = 131;
    pub const SET_LOCATION: u16 = 132;
    pub const PROPERTIES: u16 = 133;
    pub const RSS: u16 = 134;
    pub const FEED_ADD: u16 = 135;
    pub const FEED_EDIT: u16 = 136;
    pub const FEED_TOGGLE: u16 = 137;
    pub const FEED_UPDATE: u16 = 138;
    pub const FEED_REMOVE: u16 = 139;
    pub const ITEM_DOWNLOAD: u16 = 140;
    pub const CONNECT_REMOTE: u16 = 141;
    pub const NOTICES: u16 = 142;
    pub const CHECK_UPDATES: u16 = 143;
    pub const WEBSITE: u16 = 144;
    /// Ctrl+F: to the search box.
    pub const FIND: u16 = 145;
    /// The search box's drop-down: Manage Sources.
    pub const SEARCH_MANAGE: u16 = 146;
    /// The Files tab's menu: Open, Open Containing Folder, Prioritize by File Order, Relocate.
    pub const FILE_OPEN: u16 = 147;
    pub const FILE_OPEN_FOLDER: u16 = 148;
    pub const FILE_BY_ORDER: u16 = 149;
    pub const FILE_RELOCATE: u16 = 150;
    /// File > Profiles (D42): New Profile, Create Shortcut, Open Profile Folder.
    pub const PROFILE_NEW: u16 = 151;
    pub const PROFILE_SHORTCUT: u16 = 152;
    pub const PROFILE_FOLDER: u16 = 153;
    /// Options > Setup Guide (D53), Ctrl+G.
    pub const SETUP_GUIDE: u16 = 154;
    /// The Files tab's menu: Tree View, as its box beside the filter (D62).
    pub const FILES_TREE: u16 = 155;
    /// Help > Donate.
    pub const DONATE: u16 = 156;
    /// Help > Statistics (D65).
    pub const STATISTICS: u16 = 157;
    /// File > Lock Rookparcel (D69), Ctrl+L, and the tray menu's; not there while the lock is
    /// off (D71).
    pub const LOCK: u16 = 158;
    /// The torrent menu's Advanced > Download in Sequential Order, Download First and Last
    /// Pieces First, and its Copy Magnet Link and Export .torrent (D73).
    pub const SEQUENTIAL: u16 = 159;
    pub const FIRST_LAST: u16 = 160;
    pub const COPY_MAGNET: u16 = 161;
    pub const EXPORT_TORRENT: u16 = 162;
    /// The torrent menu's Tags > New Tag... and Remove All Tags (D76); the sidebar's New Tag...
    /// and Delete Tag (its own menu, run where it is shown).
    pub const TAG_NEW: u16 = 163;
    pub const TAG_CLEAR: u16 = 164;
    pub const TAG_DELETE: u16 = 165;
    /// The Peers tab's menu: Resolve Countries (D82), `peers.resolve_country`.
    pub const RESOLVE_COUNTRIES: u16 = 166;
    /// The Files tab's menu: Show Piece Bars (D84), `ui.files_piece_bars`.
    pub const FILES_PIECE_BARS: u16 = 167;
    /// The category list's buttons on the Tags group (and the Delete key there): New Tag...
    /// (made known, on no torrent) and Delete Tag on the selected tag's row.
    pub const TREE_TAG_NEW: u16 = 168;
    pub const TREE_TAG_DELETE: u16 = 169;
    /// The torrent menu's Why Suspicious? (D93), on one torrent the fake download check held or
    /// marked.
    pub const WHY_SUSPICIOUS: u16 = 170;
    /// The Peers tab's menu: Show Port Column (issue #18), `ui.peers_port`.
    pub const PEERS_PORT_COLUMN: u16 = 171;
    /// The Peers tab's menu: Show Peer Download Speed (issue #17, D96), `ui.peers_dl`.
    pub const PEERS_DL_COLUMN: u16 = 172;
    /// The status bar's and tray's global limit menus: Custom..., Preferences > Bandwidth.
    pub const LIMIT_CUSTOM: u16 = 173;
    /// Help > What's New (D105).
    pub const WHATS_NEW: u16 = 174;
    /// The General tab's menu (issue #34): Copy (the field under the pointer) and Copy All.
    pub const GENERAL_COPY: u16 = 175;
    pub const GENERAL_COPY_ALL: u16 = 176;
    /// File > Export/Import > Export Backup... and Import Backup... (D109).
    pub const EXPORT_BACKUP: u16 = 177;
    pub const IMPORT_BACKUP: u16 = 178;
    /// A detail table's header menu (issue #24): [`cmd::DETAIL_COLUMN_BASE`] + the model's column.
    pub const DETAIL_COLUMN_BASE: u16 = 2400;
    /// File > Profiles' list, by `profile::menu` index (at most 256 entries).
    pub const PROFILE_BASE: u16 = 3700;
    /// The torrent menu's Label list, by `App::menu_labels` index (at most `LABEL_COUNT`).
    pub const LABEL_BASE: u16 = 1000;
    pub const LABEL_COUNT: u16 = 900;
    /// The torrent menu's Tags list (D76), by `App::menu_tags` index: room for every tag that
    /// can be known (`tags::MAX_TAGS`), so none is left out.
    pub const TAG_BASE: u16 = 4000;
    pub const TAG_COUNT: u16 = rookparcel_frontend::tags::MAX_TAGS as u16;
    pub const DL_LIMIT_BASE: u16 = 2000;
    pub const UL_LIMIT_BASE: u16 = 2100;
    /// The status bar's and tray's global download and upload limit menus, by
    /// `limits::Menu::choices` index (the presets and a configured limit that is none).
    pub const GLOBAL_DL_BASE: u16 = 2200;
    pub const GLOBAL_UL_BASE: u16 = 2300;
    pub const GLOBAL_LIMIT_COUNT: u16 = super::LIMITS.len() as u16 + 1;
    pub const COLUMN_BASE: u16 = 3000;
    pub const FILE_PRIO_BASE: u16 = 3100;
    /// Options > Auto Shutdown, by `auto_shutdown::AutoMode::MENU` index.
    pub const AUTO_SHUTDOWN_BASE: u16 = 3200;
    /// Its last item, there while a torrent is chosen in the torrent menu: checked, does nothing.
    pub const AUTO_SHUTDOWN_TORRENT: u16 = AUTO_SHUTDOWN_BASE + super::AutoMode::MENU.len() as u16;
    /// The torrent menu's Advanced > When This Download Completes (D116): Disabled, then by
    /// `auto_shutdown::Action::ALL` index.
    pub const WHEN_DONE_BASE: u16 = 3250;
    pub const WHEN_DONE_COUNT: u16 = 1 + super::AutoAction::ALL.len() as u16;
    /// File > Import, by `import::Client::ALL` index.
    pub const IMPORT_BASE: u16 = 3300;
    /// The search box's drop-down, by `search::mode_menu` index (at most 2 + 256 entries).
    pub const SEARCH_MODE_BASE: u16 = 3400;
}

use rookparcel_frontend::actions::LIMITS;

const TOOLBAR: [Option<(Icon, u16, S)>; 15] = [
    Some((Icon::AddTorrent, cmd::ADD, S::ToolAddTorrent)),
    Some((Icon::AddUrl, cmd::ADD_URL, S::ToolAddUrl)),
    Some((Icon::Create, cmd::CREATE, S::ToolCreate)),
    None,
    Some((Icon::Remove, cmd::REMOVE, S::ToolRemove)),
    None,
    Some((Icon::Start, cmd::START, S::ToolStart)),
    Some((Icon::Pause, cmd::PAUSE, S::ToolPause)),
    Some((Icon::Stop, cmd::STOP, S::ToolStop)),
    None,
    Some((Icon::Up, cmd::UP, S::ToolQueueUp)),
    Some((Icon::Down, cmd::DOWN, S::ToolQueueDown)),
    None,
    Some((Icon::Rss, cmd::RSS, S::ToolRss)),
    Some((Icon::Preferences, cmd::PREFS, S::ToolPreferences)),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Split {
    Tree,
    Details,
}

struct UrlResult {
    url: String,
    data: Result<UrlBody, String>,
}

/// What a URL gave: a `.torrent`'s contents, or the `magnet:` link it redirected to.
enum UrlBody {
    Torrent(Vec<u8>),
    Magnet(String),
}

struct App {
    hwnd: HWND,
    session: Option<Session>,
    handle: SessionHandle,
    list: TorrentList,
    stats: SessionStats,
    prefs: Prefs,
    save_path: String,
    dpi: u32,
    font: HFONT,
    bold: HFONT,
    icon_big: HICON,
    icon_small: HICON,
    images: (HIMAGELIST, HIMAGELIST),
    /// The state icons (the torrent list's Name column, the Trackers tab) and their size.
    states: (HIMAGELIST, usize),
    /// The status bar's network indicator: no incoming connection seen yet, one seen.
    net_icons: [HICON; 2],
    /// The category list's and the detail tabs' symbols ([`UiIcon`] order).
    nav_images: HIMAGELIST,
    /// Which of them the status bar shows (`None`: not since the icons were made).
    net_shown: Option<bool>,
    /// A listen port another program holds (another profile, D42): the network part says so.
    listen: status::ListenProblem,

    toolbar: HWND,
    /// The search box at the toolbar's right end, the arrow beside it (a one-button toolbar)
    /// and what Enter in it does (`ui.search_source`).
    search: HWND,
    search_menu: HWND,
    search_mode: SearchMode,
    /// The Search Results window and the Search Sources dialog while they are open.
    search_window: HWND,
    search_sources: HWND,
    tree: HWND,
    lv: HWND,
    tabs: HWND,
    status: HWND,
    pages: [HWND; 7],
    /// The Pieces panel's list of pieces being downloaded (a child of the panel).
    piece_list: HWND,
    /// The model's columns each detail list has now, by [`Tab::index`], in the list's own order
    /// ([`Detail::shown_columns`] at the last [`rebuild_detail_columns`]): a list's column `i`
    /// shows model column `detail_cols[page][i]` (issue #24).
    detail_cols: [Vec<usize>; 7],
    /// The Files tab's filter box at its top right, the "Files: 12 of 3,400" beside it and
    /// the count's text (D50).
    files_filter: HWND,
    files_clear: HWND,
    files_count: HWND,
    files_count_text: String,
    /// The tree's folder and file icons (D62).
    file_icons: crate::add::ShellIcons,
    /// The View ▾ button over the Files and Peers tabs (`IDC_DETAIL_VIEW`).
    detail_view: HWND,
    /// The Speed tab's graph drop-down (D108), what it shows (for as long as the program runs,
    /// not saved), when the engine was last asked for the daily history for it, and the
    /// chart's day under the pointer.
    speed_combo: HWND,
    speed_graph: SpeedGraph,
    usage_asked: Option<std::time::Instant>,
    speed_hover: Option<usize>,

    show_toolbar: bool,
    show_details: bool,
    show_status: bool,
    show_tree: bool,
    /// At 96 DPI.
    tree_w: i32,
    detail_h: i32,
    split_tree: RECT,
    split_details: RECT,
    drag: Option<Split>,

    /// Every column in display order with its width at 96 DPI (negative = hidden).
    columns: Vec<(Column, i32)>,
    /// List view column index → column.
    shown: Vec<Column>,

    page: Page,
    detail: Detail,
    /// How far the General tab is scrolled down, in pixels (it scrolls where the pane is lower
    /// than [`crate::details::general_height`]).
    general_scroll: i32,
    /// The torrent whose file list the Files tab has requested.
    files_requested: Option<TorrentId>,
    /// The category tree's rows by item parameter: the fixed ones ([`TREE_FIXED`]), then one
    /// per label and one per known tag ([`group_rows`]).
    tree_items: Vec<(HTREEITEM, Filter)>,
    tree_texts: Vec<String>,
    /// The label and tag rows are being rebuilt: the tree's selection changes are not the
    /// user's.
    tree_busy: bool,
    /// `list.generation()` when the tree counts were last computed.
    tree_generation: Option<u64>,
    /// Labels and tags offered by the last context menu, by command offset.
    menu_labels: Vec<String>,
    menu_tags: Vec<String>,

    known: HashSet<TorrentId>,
    /// Torrents seen incomplete in this session (for the completion balloon).
    downloading: HashSet<TorrentId>,
    alerts: Vec<Alert>,
    /// Selection is being restored after a re-sort; ignore the change notifications.
    restoring: bool,
    /// The local session is still restoring its saved torrents: "Restoring torrents..." in the
    /// status bar until `Alert::TorrentsRestored` (or the store failing to open).
    restoring_torrents: bool,
    tray_tip: String,
    /// "Show current speed in the title bar" (`ui.title_speed`), and the title last set.
    title_speed: bool,
    title: String,
    status_texts: Vec<String>,
    /// The network part's tooltip text ("Your address as trackers see it", D54).
    net_tip: String,
    /// The network part's own tooltip ([`place_net_tip`]), and where and what it was last put.
    net_part_tip: HWND,
    net_tip_at: Option<(i32, i32, i32, i32, String)>,
    /// The download and upload parts' own tooltips ([`place_limit_tips`]), and where they were
    /// last put.
    limit_tips: [HWND; 2],
    limit_tips_at: [Option<(i32, i32, i32, i32)>; 2],
    /// Our other windows (Statistics, Search Results) hidden with the main window into the
    /// tray, with whether each was minimized: shown again with it ([`hide_to_tray`]).
    tray_hidden: Vec<(HWND, bool)>,
    /// A newer version's box, waiting for the window to be shown (`WM_APP_HELD_UPDATE`).
    update_held: Option<Version>,
    /// What's New (D105) after an update, waiting for the window to be shown
    /// (`WM_APP_WHATS_NEW`): the version seen before this start, whose later features it shows.
    whats_new_held: Option<String>,
    /// Explorer can start one process per file. Wait briefly for the other paths.
    opening: Vec<String>,
    quitting: bool,
    taskbar_created: u32,
    /// Torrents (by `InfoHashes::key_hex`) to move to the top of the queue once added.
    queue_top: HashSet<String>,
    /// Magnets waiting for their metadata before the Add New Torrent dialog opens, and whether
    /// such a dialog is open now.
    awaiting: add::AwaitingMetadata,
    awaiting_dialog: bool,
    /// Preferences > Directories "Move completed downloads to", fed every alert.
    move_completed: Option<MoveCompleted>,
    /// Preferences > Scheduler, and the mode it has put into effect.
    schedule: Schedule,
    scheduler: Scheduler,
    /// Preferences > Directories "Location of .torrents", the helper that stores and moves the
    /// copies (fed every alert) and the auto-load folder's watcher (run from the timer).
    torrent_folders: TorrentFolders,
    torrent_files: TorrentFiles,
    /// Torrent menu > Export .torrent: the files asked for and not written yet (fed every alert).
    exports: export::Exports,
    autoload: Watcher,
    /// Preferences > Queueing "Seeding Goal", checked on every status update.
    seeding_goal: SeedingGoal,
    /// The periodic scrape that gives stopped and queued torrents their swarm counts (run from
    /// the timer).
    scrapes: Scrapes,
    /// Preferences > Advanced > Trackers (D66): the trackers every new download gets, typed and
    /// fetched from the web (run from the timer, which hands the engine each new list). `None`
    /// in a remote window, whose server has its own, and in a demo, which fetches nothing.
    trackers: Option<TrackerList>,
    /// Preferences > BitTorrent > IP Filter's list from the web (D75), run from the timer, which
    /// hands the engine each new list. `None` in a remote window, whose server has its own
    /// filter; a demo's is never fetched and keeps nothing ([`ip_list_config`]).
    ip_list: Option<IpFilterList>,
    /// The IP filter's blocked peers in the Logger (issue #42).
    block_log: ip_filter_log::BlockLog,
    /// Peer countries (D82): DB-IP's database while `peers.resolve_country` is on, run from the
    /// timer. In a remote window too (the lookups are this machine's); a demo's is the built-in
    /// table. `None` only before the window is set up.
    geoip: Option<GeoIp>,
    /// The language chosen when it is downloaded rather than compiled in (D111); none in a demo.
    languages: Option<lang::download::Downloads>,
    /// The Peers tab's flags at the window's DPI ([`icons::flag_images`]), and the table they
    /// were last drawn from (its address; 0: none): the Peers list has them only while there
    /// is a table, so the IP cells have no empty room for one otherwise ([`sync_peer_flags`]).
    flags: HIMAGELIST,
    flags_table: usize,
    /// A `--demo` window: its engine is a mock, and it fetches no lists from the web.
    demo: bool,
    /// Magnets added without the Add New Torrent dialog, until their files are known (D74),
    /// fed every alert.
    excluded: exclude::Pending,
    /// The fake download check (D93): magnets waiting for their file list, the held and marked
    /// torrents, fed every alert.
    checks: fake_hold::Checks,
    /// Preferences > Advanced > Run Program (D67): the programs started when a torrent is added
    /// and when one finishes downloading, fed every alert. `None` in a remote window, whose
    /// server runs its own, and in a demo, which never starts a program.
    run_program: Option<RunProgram>,
    /// The RSS Downloader (`rss.dat` beside `rookparcel.ini`) with its fetches and whether it
    /// changed since it was saved (`Rss::dirty`), shared with the Web UI this window serves
    /// (`Hosted::rss`: one model, edited from both sides; see [`rss_lock`]), and its dialog
    /// while that is open.
    rss: Arc<Mutex<Rss>>,
    rss_dialog: HWND,
    /// The tree's Feeds branch: the Feeds node (`None`), then one node per feed.
    feed_tree: Vec<(HTREEITEM, Option<FeedId>)>,
    /// The Feeds branch is being rebuilt: its selection changes are not the user's.
    feed_tree_busy: bool,
    /// The list shows feed items instead of torrents (`Some(None)`: every feed's), as µTorrent
    /// did when a feed was picked in the tree; their rows.
    feed_view: Option<Option<FeedId>>,
    feed_rows: Vec<ItemRow>,
    /// Options > Auto Shutdown (this run only), checked on the timer.
    auto_shutdown: AutoShutdown,
    /// Standby or hibernation waiting for the engine's `ResumeDataSaved`.
    suspend_pending: Option<Power>,
    /// The update check (Preferences > General > Privacy, Help > Check for Updates) with the
    /// status bar's notice, and "Update to beta versions".
    updates: Checker,
    update_beta: bool,
    /// The Web UI this window serves (Preferences > Web UI, D40), its host side (what a
    /// browser changed, queued for `WM_APP_WEBUI`), where it stands, and the torrents by
    /// `InfoHashes::key_hex` for the `torrent.<key>.*` keys it hands back.
    web: Option<WebUi>,
    web_host: Arc<WindowHost>,
    web_status: WebStatus,
    keys: HashMap<String, TorrentId>,
    /// The windows' lock (D69): the windows it hid, what waits for the PIN, the wrong PINs.
    /// Whether it is locked is `ui_lock::is_locked(&prefs)`.
    lock: LockUi<UrlResult>,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Whether the windows are locked (D69); false once the app is gone.
fn is_locked() -> bool {
    with_app(|a| ui_lock::is_locked(&a.prefs)) == Some(true)
}

fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f)))
}

/// Where settings and state live: [`base_data_dir`], or a remote window's own folder in it
/// (`remote_ui::data_dir`).
pub fn data_dir() -> PathBuf {
    match crate::remote_ui::get() {
        Some(r) => crate::remote_ui::data_dir(&base_data_dir(), &r.label),
        None => base_data_dir(),
    }
}

/// The settings folder: the profile's folder ([`profile::within`]) in [`app_root`].
pub fn base_data_dir() -> PathBuf {
    profile::within(&app_root(), profile::current().name.as_deref())
}

/// The application root: beside the exe when `rookparcel.ini` is there (portable, like
/// µTorrent's `settings.dat`; `rookparcel_frontend::profile`), else `%APPDATA%\Rookparcel`. The
/// default profile's folder, holding `profiles\` for the others.
pub fn app_root() -> PathBuf {
    if let Some(root) = &profile::current().portable_root {
        return root.clone();
    }
    let exe_dir = exe_path().parent().map(Path::to_path_buf).unwrap_or_default();
    std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("Rookparcel")).unwrap_or(exe_dir)
}

/// Says that `--profile` was given no usable name, in the default profile's language.
pub fn bad_profile(e: &profile::NameError) {
    let prefs = Prefs::load(app_root().join("rookparcel.ini"));
    lang::set_tables_dir(Some(&app_root()));
    lang::init(prefs.get("ui.language").unwrap_or_default());
    dialogs::error(null_mut(), &tr!(ProfileBadName, name = e.given()));
}

/// Says that PaTorrent's folder `old` is still in use and could not become Rookparcel's (D59).
pub fn folder_in_use(old: &Path) {
    let prefs = Prefs::load(old.join(rookparcel_frontend::legacy::OLD_INI));
    lang::init(prefs.get("ui.language").unwrap_or_default());
    dialogs::error(null_mut(), &tr!(FolderInUse, folder = old.display()));
}

/// A named profile that has no folder yet is made after a question, so a mistyped name does
/// not start an empty client (D42); false when the user said no.
fn create_profile(dir: &Path) -> bool {
    let Some(name) = &profile::current().name else { return true };
    if dir.exists() {
        return true;
    }
    if !dialogs::ask(null_mut(), &tr!(ProfileCreate, name, folder = dir.display())) {
        return false;
    }
    if let Err(e) = rookparcel_core::util::private_file::create_dir_all(dir) {
        dialogs::error(null_mut(), &format!("{}: {e}", dir.display()));
        return false;
    }
    true
}

fn downloads_folder() -> String {
    unsafe {
        let mut p: *mut u16 = null_mut();
        if SHGetKnownFolderPath(&FOLDERID_Downloads, 0, null_mut(), &mut p) == 0 && !p.is_null() {
            let s = crate::util::from_wide_ptr(p);
            windows_sys::Win32::System::Com::CoTaskMemFree(p as *const c_void);
            return s;
        }
    }
    std::env::var("USERPROFILE").map(|h| format!("{h}\\Downloads")).unwrap_or_else(|_| ".".into())
}

/// Seconds east of UTC, from the difference between local and UTC wall-clock time.
fn utc_offset() -> i32 {
    unsafe {
        let (mut st_l, mut st_u) = (zeroed(), zeroed());
        GetLocalTime(&mut st_l);
        GetSystemTime(&mut st_u);
        let (mut fl, mut fu) = (zeroed(), zeroed());
        SystemTimeToFileTime(&st_l, &mut fl);
        SystemTimeToFileTime(&st_u, &mut fu);
        let t = |f: windows_sys::Win32::Foundation::FILETIME| {
            ((f.dwHighDateTime as i64) << 32) | f.dwLowDateTime as i64
        };
        whole_minutes(t(fl) - t(fu))
    }
}

/// 100 ns units to seconds, rounded to whole minutes, west of UTC (negative) too.
fn whole_minutes(diff: i64) -> i32 {
    ((diff.div_euclid(10_000_000) + 30).div_euclid(60) * 60) as i32
}

fn now_hms() -> String {
    let st = unsafe {
        let mut st = zeroed();
        GetLocalTime(&mut st);
        st
    };
    format!("[{:02}:{:02}:{:02}]", st.wHour, st.wMinute, st.wSecond)
}

pub struct Args {
    pub demo: Option<usize>,
    /// Drive a rookparcel-nox elsewhere (`remote_ui`) instead of an engine of our own.
    pub remote: bool,
    /// Start in the tray, without showing the window.
    pub minimized: bool,
    /// Remove the lock's PIN after asking (D69): `--reset-lock`, or Ctrl held (`main` adds it).
    pub reset: Option<ResetBy>,
    pub sources: Vec<String>,
    /// The start after Import Backup's Replace (D109, `--after-restore`, which `main` takes out
    /// first): the old process's lock is waited for, then the staged files go in.
    pub after_restore: bool,
}

pub fn parse_args(args: &[String]) -> Args {
    let mut out = Args {
        demo: None,
        remote: false,
        minimized: false,
        reset: None,
        sources: Vec::new(),
        after_restore: false,
    };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--demo" => out.demo = it.next().and_then(|n| n.parse().ok()),
            "--remote" => out.remote = true,
            // the shell's one argument; what follows is a link split at a raw `"` (SEC-18)
            integration::SHELL => {
                out.sources.extend(it.next().cloned());
                break;
            }
            s if s.eq_ignore_ascii_case(integration::MINIMIZED) => out.minimized = true,
            s if ui_lock::is_reset_switch(s) => out.reset = Some(ResetBy::Switch),
            s if s.starts_with("--") => {}
            s => out.sources.push(s.to_owned()),
        }
    }
    out
}

/// Picks the language from `rookparcel.ini` in [`base_data_dir`] (one language for every
/// window, remote ones included); what went wrong, for the Logger.
fn init_language() -> Vec<String> {
    // the downloaded languages are kept beside the settings (D111)
    lang::set_tables_dir(Some(&base_data_dir()));
    let problems = lang::init(&language_choice());
    if lang::right_to_left() {
        // every window created from here on is mirrored, its controls with it
        unsafe { SetProcessDefaultLayout(LAYOUT_RTL) };
    }
    problems
}

/// Preferences > General's language (`ui.language`), which lives in [`base_data_dir`]'s
/// `rookparcel.ini` even for a remote window (whose other options are in its own folder).
fn language_choice() -> String {
    Prefs::load(base_data_dir().join("rookparcel.ini")).get("ui.language").unwrap_or_default().to_owned()
}

/// The theme every window of this computer has (`ui.theme` of the local settings; a remote
/// window's own folder takes it over, as the language), read before any window exists.
fn theme_choice() -> String {
    Prefs::load(base_data_dir().join("rookparcel.ini")).get("ui.theme").unwrap_or_default().to_owned()
}

/// The icon pack every window of this computer has (`ui.icon_pack` of the local settings,
/// D91; a remote window's own folder takes it over, as the theme).
fn icon_pack_choice() -> String {
    Prefs::load(base_data_dir().join("rookparcel.ini"))
        .get("ui.icon_pack")
        .unwrap_or_default()
        .trim()
        .to_owned()
}

/// How long the start after a restore (D109) waits for the old process to end and let go of
/// the profile's lock.
pub const RESTORE_WAIT: std::time::Duration = std::time::Duration::from_secs(60);

/// `rookparcel.lock` in `dir`, held until the process ends; `Err` after telling the user that
/// another process has it (after trying again for `wait`: the start after a restore, D109), or
/// that a portable folder cannot be written (never a fall-back to `%APPDATA%`, which would
/// split one user's data in two); `None` when it cannot be made otherwise (a read-only folder
/// fails later, and says so, where the settings are written).
fn lock_folder(dir: &Path, wait: std::time::Duration) -> Result<Option<lockfile::Lock>, ()> {
    let deadline = std::time::Instant::now() + wait;
    let taken = loop {
        let made = rookparcel_core::util::private_file::create_dir_all(dir);
        match made.and_then(|()| lockfile::Lock::take(&dir.join(lockfile::FILE_NAME))) {
            Err(e) if lockfile::is_taken(&e) && std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
            r => break r,
        }
    };
    match taken {
        Ok(l) => Ok(Some(l)),
        Err(e) if lockfile::is_taken(&e) => {
            dialogs::error(null_mut(), &tr!(FolderInUse, folder = dir.display()));
            Err(())
        }
        Err(e) if profile::current().portable_root.is_some() => {
            dialogs::error(null_mut(), &tr!(PortableReadOnly, folder = dir.display(), error = e));
            Err(())
        }
        Err(_) => Ok(None),
    }
}

/// The panel class is shared process-wide. Every test window must register it
/// with the same redraw styles as the app, whichever test creates it first.
unsafe fn register_main_classes(instance: windows_sys::Win32::Foundation::HINSTANCE, class: PCWSTR) {
    unsafe {
        let mut wc: WNDCLASSEXW = zeroed();
        wc.cbSize = size_of::<WNDCLASSEXW>() as u32;
        wc.lpfnWndProc = Some(wndproc);
        wc.hInstance = instance;
        wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        wc.hbrBackground = (COLOR_BTNFACE + 1) as usize as HBRUSH;
        wc.lpszClassName = class;
        RegisterClassExW(&wc);
        wc.lpfnWndProc = Some(panel_proc);
        wc.hbrBackground = null_mut();
        wc.style = CS_HREDRAW | CS_VREDRAW;
        wc.lpszClassName = PANEL_CLASS;
        RegisterClassExW(&wc);
        wc.lpfnWndProc = Some(field_proc);
        wc.lpszClassName = FIELD_CLASS;
        RegisterClassExW(&wc);
    }
}

pub fn run(args: Args) -> i32 {
    // before any window or message box
    let lang_problems = init_language();
    // light or dark, decided before any window exists (D64): the profile prompt and the
    // Connect to Remote dialog come before the settings below are loaded, and a remote window
    // takes this computer's theme (found light on the Windows 11 VM, 2026-11-09)
    crate::theme::init(crate::theme::Mode::from_key(&theme_choice()));
    unsafe {
        let icc = INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_WIN95_CLASSES
                | ICC_BAR_CLASSES
                | ICC_TAB_CLASSES
                | ICC_LISTVIEW_CLASSES
                | ICC_TREEVIEW_CLASSES,
        };
        InitCommonControlsEx(&icc);
    }
    fmt::set_utc_offset(utc_offset());
    if !create_profile(&base_data_dir()) {
        return 0;
    }
    if let Some(name) = &profile::current().name {
        // the taskbar groups and pins each profile's windows apart from the others'
        let id = wide(&format!("Rookparcel.{name}"));
        unsafe { windows_sys::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID(id.as_ptr()) };
    }
    let remote_session = match args.remote {
        true => match crate::remote_ui::connect_interactive() {
            Some(s) => Some(s),
            None => return 0,
        },
        false => None,
    };
    let local = args.demo.is_none() && remote_session.is_none();
    let dir = data_dir();
    // one process per folder, also from another session or a computer sharing it (D42); a
    // second start in this session has already handed its torrents over (`instance`)
    let wait = if args.after_restore { RESTORE_WAIT } else { std::time::Duration::ZERO };
    let _lock = match local.then(|| lock_folder(&dir, wait)) {
        Some(Err(())) => return 1,
        l => l.and_then(Result::ok).flatten(),
    };
    // a Replace staged by Import Backup (D109) goes in with the lock held and before anything
    // reads the profile's files; what it did reaches the Logger once the window has one
    let restored = match local.then(|| wizard::after_start(&this_layout())).flatten() {
        Some(Err(e)) => {
            dialogs::error(null_mut(), &e);
            return 1;
        }
        Some(Ok(text)) => Some(text),
        None => None,
    };
    let mut prefs = Prefs::load(dir.join("rookparcel.ini"));
    // D70: what the file says before anything is written to it; an unreadable file or proxy
    // type starts the engine with the transfers held
    let check = if local {
        rookparcel_frontend::guard::on_start(&mut prefs, Some(&dir.join("state")))
    } else {
        Default::default()
    };
    check.hold_fetches();
    if let Some(r) = crate::remote_ui::get() {
        // the server's engine settings and default folder are this window's
        let _ = std::fs::create_dir_all(&dir);
        settings::store(&mut prefs, &r.hello.settings);
        prefs.set("dir.download", &r.hello.save_path);
        // Preferences shows the language every window has (`language_choice`)
        match language_choice().as_str() {
            "" => prefs.remove("ui.language"),
            code => prefs.set("ui.language", code),
        }
        // and the theme (D64)
        match theme_choice().as_str() {
            "" => prefs.remove("ui.theme"),
            key => prefs.set("ui.theme", key),
        }
        // and the icon pack (D91)
        match icon_pack_choice().as_str() {
            "" => prefs.remove("ui.icon_pack"),
            id => prefs.set("ui.icon_pack", id),
        }
    }
    // a forgotten lock PIN (D69): asked before any window shows
    let pin_removed = args.reset.is_some_and(|by| reset_at_start(&mut prefs, by));
    // a locked Rookparcel starts in the tray and asks for the PIN before it shows anything
    let start_locked = ui_lock::is_locked(&prefs);
    // a seeding goal stored before 1.2.45
    rookparcel_frontend::seeding::migrate(&mut prefs);
    let mut opts = Options::load(&prefs, &downloads_folder());
    controls::set_alternate_rows(opts.gui.alternate_rows);
    // light or dark, decided before any window exists (D64)
    crate::theme::init(crate::theme::Mode::from_key(&opts.gui.theme));
    // the icon pack (D91) before the first icon is drawn; packs live in the application root,
    // shared by every profile. What went wrong reaches the Logger once the window has one.
    icon_pack::set_root(&app_root());
    let mut icons_chosen = opts.gui.icon_pack.clone();
    icon_pack::select(&icons_chosen);
    // the first start of any profile (a settings file without keys) opens the Setup Guide
    // (D53), asked before the first keys are written
    let first_start = local && setup_guide::should_show(&prefs);
    // a new profile or portable folder: a port of its own (and the portable folder's
    // Downloads), kept from now on (D42)
    if local && profile::first_run_settings(&mut prefs, &mut opts.settings) {
        // with the guide, saved once it closes: quitting it leaves the file empty, to ask again
        if !first_start {
            let _ = prefs.save();
        }
        opts = Options::load(&prefs, &downloads_folder());
    }
    // a torrent or link opened while the guide is up waits in a hidden window and is added
    // once the main window exists, not lost (D53)
    let mut waiting: HWND = null_mut();
    if first_start {
        waiting = unsafe { waiting_window() };
        // before the main window and the engine, so nothing downloads before the answers;
        // the setup of an installed copy asked about associations and autostart already
        let (guide_opts, old) = guide_options(&prefs, &downloads_folder());
        let features = Features { desktop: !STORE && updater::installed().is_none(), ..Features::default() };
        if let Some(new) = crate::setup_guide::show(null_mut(), guide_opts, features) {
            write_guide_integration(null_mut(), &old, &new.integration);
            new.store(&mut prefs);
        }
        setup_guide::mark_seen(&mut prefs);
        let _ = prefs.save();
        opts = Options::load(&prefs, &downloads_folder());
        controls::set_alternate_rows(opts.gui.alternate_rows);
        crate::theme::init(crate::theme::Mode::from_key(&opts.gui.theme));
        if opts.gui.icon_pack != icons_chosen {
            icons_chosen = opts.gui.icon_pack.clone();
            icon_pack::select(&icons_chosen);
        }
    }
    if opts.gui.random_port && local {
        // µTorrent's "Randomize port each start" keeps the new port as the configured one
        settings::set_listen_port(&mut opts.settings, options::random_port());
        settings::store(&mut prefs, &opts.settings);
    }

    let session = match (remote_session, args.demo) {
        (Some(s), _) => s,
        (None, Some(n)) => Session::start_mock(
            Settings::default(),
            MockConfig {
                initial_torrents: n,
                active_fraction: 0.02,
                // to look at the closing window (D47)
                slow_exit: std::env::var("ROOKPARCEL_DEMO_SLOW_EXIT")
                    .ok()
                    .and_then(|s| s.parse().ok())
                    .map(std::time::Duration::from_secs),
                ..MockConfig::default()
            },
        ),
        (None, None) => {
            let settings = opts.settings.clone();
            match Session::start(SessionParams {
                settings,
                state_dir: Some(dir.join("state")),
                label: rookparcel_frontend::profile::current().engine_label(),
                portable_root: rookparcel_frontend::profile::current().portable_root.clone(),
                hold_transfers: check.hold,
            }) {
                Ok(s) => s,
                Err(e) => {
                    dialogs::error(null_mut(), &tr!(ErrEngineStart, error = e));
                    return 1;
                }
            }
        }
    };

    unsafe {
        let instance = GetModuleHandleW(null());
        let class = if crate::remote_ui::is_remote() { REMOTE_CLASS } else { main_class() };
        register_main_classes(instance, class);

        let title = wide(&profile::name_build());
        let hwnd = CreateWindowExW(
            WS_EX_ACCEPTFILES,
            class,
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            null_mut(),
            main_menu(),
            instance,
            null(),
        );
        if hwnd.is_null() {
            return 1;
        }
        crate::theme::theme_window(hwnd);
        init(hwnd, session, prefs);
        with_app(|a| {
            a.listen.set_configured(settings::listen_port(&opts.settings));
            // a demo has no store, a remote session restored long ago
            a.restoring_torrents = local;
            if local {
                // the engine has the list before the first torrent is added below (D66)
                let cache = dir.join(tracker_list::CACHE_FILE);
                a.trackers = Some(TrackerList::new(Some(cache), tracker_list::Config::of(&opts.gui)));
                tracker_list_timer(a);
                // before the first alert of this session is read (D67)
                let (added, finished) = opts.gui.run_commands();
                a.run_program = Some(RunProgram::new(added, finished));
            }
            // before the filter is loaded below (D75); a demo keeps no list and fetches none
            a.demo = args.demo.is_some();
            if !crate::remote_ui::is_remote() {
                let config = ip_list_config(&opts.gui, a.demo);
                a.ip_list = Some(IpFilterList::new(local.then(|| dir.clone()), config));
            }
            // peer countries (D82): a remote window resolves with its own copy; a demo's table
            // is built in and nothing is fetched or kept
            a.geoip = Some(if a.demo {
                GeoIp::demo(opts.gui.resolve_country)
            } else {
                GeoIp::of(Some(dir.clone()), &opts.gui)
            });
            // D111: the language of every window of this computer, kept in its folder
            a.languages = (!a.demo).then(|| {
                let mut d = lang::download::Downloads::new();
                d.configure(&language_choice(), &lang::system_languages());
                d
            });
        });
        sync_peer_flags();
        for p in lang_problems {
            log_line(&p);
        }
        if let Some(text) = &restored {
            log_line(text);
        }
        if pin_removed {
            log_line(tr!(LogLockPinRemoved));
        }
        for line in &check.log {
            log_line(line);
        }
        log_icon_notices();
        if let Some(r) = crate::remote_ui::get() {
            let title = wide(&tr!(TitleRemote, version = profile::version(), label = r.label));
            SetWindowTextW(hwnd, title.as_ptr());
        }
        // the server applies its own block list; one from the web not fetched yet comes with
        // its fetch (`ip_list_timer`)
        with_app(|a| {
            // issue #42: the blocked peers' period, and an unused list not taken for one in force
            a.block_log.set_minutes(opts.settings.ip_filter_log_minutes, std::time::Instant::now());
            if let Some(line) = auto_shutdown::last_run_line(&mut a.prefs) {
                a.detail.push_log(format!("{} {line}", now_hms()));
                // told once, also if this run ends badly
                save_prefs_now(a);
            }
            if opts.gui.ip_filter && local {
                load_ip_filter(a, &opts.gui);
            } else if local && let Some(line) = ip_filter_log::unused_line(&opts.gui, &data_dir()) {
                a.detail.push_log(format!("{} {line}", now_hms()));
            }
        });
        restore_placement(hwnd, args.minimized || start_locked);
        // What's New after an update (D105), once the window shows: a remote window asks what
        // the server's user has seen; a first start had the Setup Guide, a demo asks nothing
        let whats_new_seen = match crate::remote_ui::get() {
            Some(r) => Some(r.hello.whats_new_seen.clone()),
            None if local && !first_start => with_app(|a| whats_new::seen_at_start(&a.prefs)).flatten(),
            None => None,
        };
        if let Some(seen) = whats_new_seen {
            with_app(|a| a.whats_new_held = Some(seen));
        }
        if local && !STORE {
            // PaTorrent's associations and autostart entries become ours (D59)
            let _ = integration::adopt_patorrent(&Keys::user(), &exe_path());
            // an association from before `--shell` (SEC-18); failing leaves it as it was
            let _ = integration::upgrade(&Keys::user(), &exe_path(), profile::current().name.as_deref());
        }
        // not at a login's minimized start, where nobody asked for the window, nor while locked
        if !STORE && opts.gui.check_association && local && !args.minimized && !start_locked {
            check_association(hwnd);
        }
        // the main window takes second starts from now on
        let mut sources = args.sources.clone();
        sources.extend(close_waiting_window(waiting));
        // locked: held, and the PIN asked for
        external_sources(hwnd, &sources, args.sources.len());
        // What's New (D105) after the torrents opened with this start (their dialogs first)
        if with_app(|a| a.whats_new_held.is_some()) == Some(true) {
            PostMessageW(hwnd, WM_APP_WHATS_NEW, 0, 0);
        }
        // a locked start by hand asks for the PIN at once; Cancel leaves it in the tray
        if start_locked && !args.minimized && sources.is_empty() {
            PostMessageW(hwnd, WM_APP_UNLOCK, 0, 0);
        }

        let accels = accelerators();
        let haccel = CreateAcceleratorTableW(accels.as_ptr(), accels.len() as i32);
        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if search_key(&msg) || files_filter_key(&msg) {
                continue;
            }
            // the modeless Search Results window's Tab, Enter and Esc (and none of the main
            // window's shortcuts while it has the focus)
            let results = with_app(|a| a.search_window).unwrap_or(null_mut());
            if !results.is_null() && IsDialogMessageW(results, &msg) != 0 {
                continue;
            }
            // the same for the modeless Statistics window: Enter and Esc close it
            let statistics = crate::statistics::window();
            if !statistics.is_null() && IsDialogMessageW(statistics, &msg) != 0 {
                continue;
            }
            if msg.message == WM_KEYDOWN && msg.wParam as u16 == VK_TAB && main_tab(msg.hwnd) {
                continue;
            }
            // typing in the search box or the Files filter: Delete and Ctrl+A edit its text,
            // not the list; Enter is the list's Properties key, every other control keeps its own Enter
            let (in_search, in_list) =
                with_app(|a| ((a.search == msg.hwnd || a.files_filter == msg.hwnd), a.lv == msg.hwnd))
                    .unwrap_or((false, false));
            let enter = msg.message == WM_KEYDOWN && msg.wParam as u16 == VK_RETURN;
            // Delete in the category list never removes torrents: on a tag's row it deletes the
            // tag (after asking), elsewhere it does nothing
            if msg.message == WM_KEYDOWN
                && msg.wParam as u16 == VK_DELETE
                && with_app(|a| a.tree == msg.hwnd) == Some(true)
            {
                if GetKeyState(VK_SHIFT as i32) >= 0 && selected_tree_tag().is_some() {
                    PostMessageW(hwnd, WM_COMMAND, cmd::TREE_TAG_DELETE as WPARAM, 0);
                }
                continue;
            }
            if in_search || (enter && !in_list) || TranslateAcceleratorW(hwnd, haccel, &msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        DestroyAcceleratorTable(haccel);
    }
    // Import Backup's Replace (D109): everything saved, a new process of this profile waits
    // for this one to end and puts the backup in
    if RESTART_AFTER_RESTORE.get() {
        let mut restart = profile::args_for(profile::current().name.as_deref());
        restart.push(restore::AFTER_RESTORE.to_owned());
        if let Err(e) = std::process::Command::new(exe_path()).args(restart).spawn() {
            dialogs::error(null_mut(), &tr!(ErrStartRookparcel, error = e));
        }
    }
    // Auto Shutdown's Shut Down, once the session has saved its state and stopped
    if let Some(Err(e)) = shutdown::take_after_exit().map(shutdown::perform) {
        dialogs::error(null_mut(), &e);
    }
    0
}

thread_local! {
    /// Import Backup's Replace quit the window: a new process starts once the session is saved.
    static RESTART_AFTER_RESTORE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// This profile's folders (D109): the settings folder with the library in its `state`.
fn this_layout() -> Layout {
    let p = profile::current();
    Layout::win32(base_data_dir(), p.portable_root.clone(), p.name.clone())
}

fn accelerators() -> [ACCEL; 14] {
    [
        ACCEL { fVirt: FCONTROL | FVIRTKEY, key: b'O' as u16, cmd: cmd::ADD },
        ACCEL { fVirt: FCONTROL | FVIRTKEY, key: b'U' as u16, cmd: cmd::ADD_URL },
        ACCEL { fVirt: FCONTROL | FVIRTKEY, key: b'N' as u16, cmd: cmd::CREATE },
        ACCEL { fVirt: FCONTROL | FVIRTKEY, key: b'P' as u16, cmd: cmd::PREFS },
        ACCEL { fVirt: FCONTROL | FVIRTKEY, key: b'G' as u16, cmd: cmd::SETUP_GUIDE },
        ACCEL { fVirt: FCONTROL | FVIRTKEY, key: b'A' as u16, cmd: cmd::SELECT_ALL },
        ACCEL { fVirt: FCONTROL | FVIRTKEY, key: b'F' as u16, cmd: cmd::FIND },
        ACCEL { fVirt: FCONTROL | FVIRTKEY, key: b'L' as u16, cmd: cmd::LOCK },
        ACCEL { fVirt: FVIRTKEY, key: VK_DELETE, cmd: cmd::REMOVE },
        ACCEL { fVirt: FSHIFT | FVIRTKEY, key: VK_DELETE, cmd: cmd::REMOVE_DATA },
        ACCEL { fVirt: FCONTROL | FVIRTKEY, key: b'S' as u16, cmd: cmd::START },
        ACCEL { fVirt: FCONTROL | FVIRTKEY, key: b'T' as u16, cmd: cmd::STOP },
        ACCEL { fVirt: FCONTROL | FSHIFT | FVIRTKEY, key: b'P' as u16, cmd: cmd::PAUSE },
        // Properties; only from the torrent list, see the loop
        ACCEL { fVirt: FVIRTKEY, key: VK_RETURN, cmd: cmd::PROPERTIES },
    ]
}

unsafe fn main_menu() -> HMENU {
    unsafe {
        let bar = CreateMenu();
        let file = CreatePopupMenu();
        append(file, cmd::ADD, &shortcut(tr!(MenuAddTorrent), Hotkey::Ctrl('O')));
        append(file, cmd::ADD_URL, &shortcut(tr!(MenuAddUrl), Hotkey::Ctrl('U')));
        append(file, cmd::CREATE, &shortcut(tr!(MenuCreate), Hotkey::Ctrl('N')));
        separator(file);
        // a remote server would read its own disk, not this computer's
        let remote = crate::remote_ui::is_remote();
        // File > Export/Import (D109): the backups, then the other clients' imports
        let backup = CreatePopupMenu();
        append_flags(backup, grayed(remote), cmd::EXPORT_BACKUP, tr!(MenuExportBackup));
        append_flags(backup, grayed(remote), cmd::IMPORT_BACKUP, tr!(MenuImportBackup));
        separator(backup);
        for (i, c) in import::Client::ALL.iter().enumerate() {
            append_flags(backup, grayed(remote), cmd::IMPORT_BASE + i as u16, c.menu_text());
        }
        submenu_icon(file, backup, tr!(MenuBackup), UiIcon::Import);
        separator(file);
        let profiles = CreatePopupMenu();
        fill_profiles(profiles);
        submenu_icon(file, profiles, tr!(MenuProfiles), UiIcon::Peers);
        append(file, cmd::CONNECT_REMOTE, tr!(MenuConnectRemote));
        separator(file);
        append(file, cmd::LOCK, &shortcut(tr!(MenuLock), Hotkey::Ctrl('L')));
        append(file, cmd::EXIT, tr!(MenuExit));
        let options = CreatePopupMenu();
        append(options, cmd::PREFS, &shortcut(tr!(MenuPreferences), Hotkey::Ctrl('P')));
        append(options, cmd::SETUP_GUIDE, &shortcut(tr!(MenuSetupGuide), Hotkey::Ctrl('G')));
        append(options, cmd::RSS, tr!(MenuRss));
        separator(options);
        append(options, cmd::SHOW_TOOLBAR, tr!(MenuShowToolbar));
        append(options, cmd::SHOW_DETAILS, tr!(MenuShowDetails));
        append(options, cmd::SHOW_STATUS, tr!(MenuShowStatus));
        append(options, cmd::SHOW_TREE, tr!(MenuShowTree));
        // Options > Columns: the header's column menu, filled as it opens
        let columns = CreatePopupMenu();
        COLUMNS_MENU.with(|m| m.set(columns));
        submenu_icon(options, columns, tr!(MenuColumns), UiIcon::Files);
        separator(options);
        let auto = CreatePopupMenu();
        for (i, &m) in AutoMode::MENU.iter().enumerate() {
            let off = m.is_some_and(|m| !shutdown::available(m.action));
            append_flags(auto, grayed(off), cmd::AUTO_SHUTDOWN_BASE + i as u16, AutoMode::label(m));
            // Disabled | the client | the computer
            if i == 0 || i == 2 {
                separator(auto);
            }
        }
        AUTO_MENU.with(|m| m.set(auto));
        submenu_icon(options, auto, tr!(MenuAutoShutdown), UiIcon::Power);
        separator(options);
        append(options, cmd::CLOSE_TO_TRAY, tr!(MenuCloseToTray));
        append(options, cmd::MIN_TO_TRAY, tr!(MenuMinimizeToTray));
        let help = CreatePopupMenu();
        append(help, cmd::WEBSITE, tr!(MenuWebsite));
        if update::AVAILABLE || STORE {
            append(help, cmd::CHECK_UPDATES, tr!(MenuCheckUpdates));
        }
        append(help, cmd::STATISTICS, tr!(MenuStatistics));
        append(help, cmd::WHATS_NEW, tr!(MenuWhatsNew));
        if !STORE {
            append(help, cmd::DONATE, tr!(MenuDonate));
        }
        separator(help);
        append(help, cmd::ABOUT, tr!(MenuAbout));
        append(help, cmd::NOTICES, tr!(MenuNotices));
        submenu(bar, file, tr!(MenuFile));
        submenu(bar, options, tr!(MenuOptions));
        submenu(bar, help, tr!(MenuHelp));
        bar
    }
}

thread_local! {
    /// Options > Columns' submenu, filled by [`fill_column_menu`] each time it opens.
    static COLUMNS_MENU: std::cell::Cell<HMENU> = const { std::cell::Cell::new(null_mut()) };
    /// Options > Auto Shutdown, whose torrent item (D116) follows the choice as it opens.
    static AUTO_MENU: std::cell::Cell<HMENU> = const { std::cell::Cell::new(null_mut()) };
    /// File > Profiles' submenu and the profiles it lists, by [`cmd::PROFILE_BASE`] offset.
    static PROFILES: RefCell<(HMENU, Vec<Option<String>>)> = const { RefCell::new((null_mut(), Vec::new())) };
    /// The category list's row buttons' tooltip, and the button it is on now, moved by
    /// [`tree_proc`].
    static TREE_TIP: std::cell::Cell<(HWND, Option<TreeTipAt>)> = const { std::cell::Cell::new((null_mut(), None)) };
    /// The General tab's tooltip with the whole comment, and what it was last set to
    /// ([`sync_comment_tip`]).
    static COMMENT_TIP: RefCell<(HWND, Option<(RECT, String)>)> = const { RefCell::new((null_mut(), None)) };
    /// The General tab's fields as last painted, for its right-click menu ([`general_menu`]).
    static GENERAL_FIELDS: RefCell<Vec<crate::details::Field>> = const { RefCell::new(Vec::new()) };
    /// The category list's client width at its last `WM_SIZE` ([`tree_proc`]).
    static TREE_WIDTH: std::cell::Cell<i32> = const { std::cell::Cell::new(0) };
}

/// The button the category list's tooltip is on: its row, which, and where (a row moved under a
/// still pointer, by the keyboard, changes only that).
type TreeTipAt = (HTREEITEM, TreeButton, [i32; 4]);

/// Fills File > Profiles (D42): the default profile and the named ones in the application
/// root (this one checked and greyed), then New Profile, Create Shortcut and Open Profile
/// Folder. Filled again whenever it opens, so a profile made elsewhere shows.
unsafe fn fill_profiles(menu: HMENU) {
    unsafe {
        while GetMenuItemCount(menu) > 0 {
            DeleteMenu(menu, 0, MF_BYPOSITION);
        }
        let entries: Vec<_> = profile::menu(&app_root()).into_iter().take(256).collect();
        for (i, (name, me)) in entries.iter().enumerate() {
            let text = name.as_deref().unwrap_or(tr!(MenuProfileDefault));
            append_flags(menu, checked(*me) | grayed(*me), cmd::PROFILE_BASE + i as u16, text);
        }
        separator(menu);
        append(menu, cmd::PROFILE_NEW, tr!(MenuProfileNew));
        // An MSIX path includes its version. A shortcut to it breaks on update.
        if !STORE {
            append(menu, cmd::PROFILE_SHORTCUT, tr!(MenuProfileShortcut));
        }
        append(menu, cmd::PROFILE_FOLDER, tr!(MenuProfileFolder));
        PROFILES.with(|p| *p.borrow_mut() = (menu, entries.into_iter().map(|(n, _)| n).collect()));
    }
}

/// Starts another Rookparcel in profile `name` (`None`: the default one); a running one of that
/// profile comes to the front instead.
fn start_profile(hwnd: HWND, name: Option<&str>) {
    if let Err(e) = std::process::Command::new(exe_path()).args(profile::args_for(name)).spawn() {
        dialogs::error(hwnd, &tr!(ErrStartRookparcel, error = e));
    }
}

/// File > Profiles > New Profile: asks a name, makes its folder and starts it.
fn new_profile(hwnd: HWND) {
    let Some(text) = dialogs::input(hwnd, tr!(ProfileNewTitle), tr!(ProfileNewPrompt), "") else { return };
    let text = text.trim();
    if text.is_empty() {
        return;
    }
    match profile::validate(text) {
        Err(e) => dialogs::error(hwnd, &tr!(ProfileBadName, name = e.given())),
        Ok(n) if n == profile::DEFAULT_NAME => start_profile(hwnd, None),
        Ok(n) => {
            let dir = profile::within(&app_root(), Some(&n));
            match rookparcel_core::util::private_file::create_dir_all(&dir) {
                Ok(()) => start_profile(hwnd, Some(&n)),
                Err(e) => dialogs::error(hwnd, &format!("{}: {e}", dir.display())),
            }
        }
    }
}

/// File > Profiles > Create Shortcut: a desktop shortcut that starts this profile.
fn profile_shortcut(hwnd: HWND) {
    let p = profile::current();
    let Some(desktop) = crate::shortcut::desktop() else { return };
    let link = desktop.join(crate::shortcut::file_name(p.name.as_deref()));
    let args = profile::args_for(p.name.as_deref()).join(" ");
    match crate::shortcut::create(&link, &exe_path(), &args, &p.label()) {
        Ok(()) => dialogs::info(hwnd, &tr!(ProfileShortcutDesktop, path = link.display())),
        Err(e) => dialogs::error(hwnd, &format!("{}: {e}", link.display())),
    }
}

/// A keyboard shortcut as the menus write it, with the key names in the current language.
#[derive(Clone, Copy)]
enum Hotkey {
    Ctrl(char),
    CtrlShift(char),
    Del,
    ShiftDel,
    Enter,
}

impl Hotkey {
    fn label(self) -> String {
        match self {
            Hotkey::Ctrl(k) => format!("{}+{k}", tr!(KeyCtrl)),
            Hotkey::CtrlShift(k) => format!("{}+{}+{k}", tr!(KeyCtrl), tr!(KeyShift)),
            Hotkey::Del => tr!(KeyDel).to_owned(),
            Hotkey::ShiftDel => format!("{}+{}", tr!(KeyShift), tr!(KeyDel)),
            Hotkey::Enter => tr!(KeyEnter).to_owned(),
        }
    }
}

/// A menu item's text with its shortcut after a tab.
fn shortcut(text: &str, keys: Hotkey) -> String {
    format!("{text}\t{}", keys.label())
}

unsafe fn append(menu: HMENU, id: u16, text: &str) {
    unsafe { append_flags(menu, 0, id, text) }
}

unsafe fn append_flags(menu: HMENU, flags: u32, id: u16, text: &str) {
    let t = wide(text);
    unsafe { AppendMenuW(menu, MF_STRING | flags, id as usize, t.as_ptr()) };
}

unsafe fn separator(menu: HMENU) {
    unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) };
}

unsafe fn submenu(menu: HMENU, sub: HMENU, text: &str) {
    let t = wide(text);
    unsafe { AppendMenuW(menu, MF_POPUP, sub as usize, t.as_ptr()) };
}

/// [`submenu`] with an icon beside its text.
unsafe fn submenu_icon(menu: HMENU, sub: HMENU, text: &str, icon: UiIcon) {
    unsafe {
        submenu(menu, sub, text);
        icons::tag_item(menu, icon);
    }
}

fn checked(on: bool) -> u32 {
    if on { MF_CHECKED } else { 0 }
}

fn grayed(off: bool) -> u32 {
    if off { MF_GRAYED } else { 0 }
}

unsafe fn init(hwnd: HWND, session: Session, prefs: Prefs) {
    unsafe {
        let dpi = GetDpiForWindow(hwnd);
        let toolbar = child(
            hwnd,
            TOOLBARCLASSNAMEW,
            "",
            WS_CHILD
                | WS_CLIPSIBLINGS
                | TBSTYLE_FLAT
                | TBSTYLE_TOOLTIPS
                | CCS_NODIVIDER as u32
                | CCS_TOP as u32,
            0,
            IDC_TOOLBAR,
        );
        send(toolbar, TB_BUTTONSTRUCTSIZE, size_of::<TBBUTTON>(), 0);
        send(toolbar, TB_SETMAXTEXTROWS, 0, 0);
        let buttons: Vec<TBBUTTON> = TOOLBAR
            .iter()
            .map(|b| {
                let mut t: TBBUTTON = zeroed();
                match b {
                    Some((icon, id, text)) => {
                        t.iBitmap = Icon::ALL.iter().position(|i| i == icon).unwrap_or(0) as i32;
                        t.idCommand = *id as i32;
                        t.fsState = TBSTATE_ENABLED as u8;
                        t.fsStyle = BTNS_BUTTON as u8;
                        // The toolbar keeps the pointer: leak the few strings once.
                        t.iString = Box::leak(wide(lang::text(*text)).into_boxed_slice()).as_ptr() as isize;
                    }
                    None => t.fsStyle = BTNS_SEP as u8,
                }
                t
            })
            .collect();
        send(toolbar, TB_ADDBUTTONSW, buttons.len(), buttons.as_ptr() as LPARAM);
        // where 2.2.1 had its web search box: here it filters the list by name
        let search = child(
            hwnd,
            w!("EDIT"),
            "",
            WS_CHILD | WS_TABSTOP | ES_AUTOHSCROLL as u32,
            WS_EX_CLIENTEDGE,
            IDC_SEARCH,
        );
        // and 2.2.1's drop-down beside it: filter, or search a source (D41)
        let search_menu = child(
            hwnd,
            TOOLBARCLASSNAMEW,
            "",
            WS_CHILD
                | WS_CLIPSIBLINGS
                | TBSTYLE_FLAT
                | TBSTYLE_TOOLTIPS
                | CCS_NODIVIDER as u32
                | CCS_NORESIZE as u32
                | CCS_NOPARENTALIGN as u32,
            0,
            IDC_SEARCH_MENU,
        );
        send(search_menu, TB_BUTTONSTRUCTSIZE, size_of::<TBBUTTON>(), 0);
        send(search_menu, TB_SETEXTENDEDSTYLE, 0, TBSTYLE_EX_DRAWDDARROWS as LPARAM);
        send(search_menu, TB_SETMAXTEXTROWS, 0, 0);
        send(search_menu, TB_SETBITMAPSIZE, 0, 0);
        let mut arrow: TBBUTTON = zeroed();
        arrow.iBitmap = I_IMAGENONE;
        arrow.idCommand = IDC_SEARCH_MENU as i32;
        arrow.fsState = TBSTATE_ENABLED as u8;
        arrow.fsStyle = (BTNS_BUTTON | BTNS_WHOLEDROPDOWN) as u8;
        // the toolbar keeps the pointer (its tooltip): leaked once
        arrow.iString = Box::leak(wide(tr!(SearchModeTip)).into_boxed_slice()).as_ptr() as isize;
        send(search_menu, TB_ADDBUTTONSW, 1, &arrow as *const TBBUTTON as LPARAM);
        let search_mode = SearchMode::load(&prefs).resolve(&load_sources(&prefs));
        let cue = wide(&search_mode.cue(&load_sources(&prefs)));
        send(search, EM_SETCUEBANNER, 0, cue.as_ptr() as LPARAM);

        let tree = child(
            hwnd,
            WC_TREEVIEWW,
            "",
            WS_CHILD
                | WS_TABSTOP
                | WS_CLIPSIBLINGS
                | TVS_SHOWSELALWAYS
                | TVS_HASBUTTONS
                | TVS_LINESATROOT
                | TVS_FULLROWSELECT,
            WS_EX_CLIENTEDGE,
            IDC_TREE,
        );
        // the Tags group's buttons' tooltip, then the subclass that takes their clicks before
        // the tree does; installed after the tooltip's own, it runs first and moves the
        // tooltip's tool before the tooltip sees the pointer
        TREE_TIP.with(|t| t.set((crate::help::part_tip(hwnd, tree), None)));
        SetWindowSubclass(tree, Some(tree_proc), 1, 0);
        let lv = controls::create_report(hwnd, IDC_LIST, true);
        // the state icon goes in the Name column wherever it is
        send(lv, LVM_SETEXTENDEDLISTVIEWSTYLE, LVS_EX_SUBITEMIMAGES as usize, LVS_EX_SUBITEMIMAGES as isize);
        crate::theme::list(lv);
        // the headers say what a click and a right-click on them do
        crate::help::control_tip(hwnd, send(lv, LVM_GETHEADER, 0, 0) as HWND, tr!(HeaderTip));
        let tabs = child(hwnd, WC_TABCONTROLW, "", WS_CHILD | WS_CLIPSIBLINGS | WS_TABSTOP, 0, IDC_TABS);
        let mut pages = [null_mut(); 7];
        for page in Page::ALL {
            let i = page.index();
            let mut text = wide(lang::text(page.title()));
            let mut item: TCITEMW = zeroed();
            item.mask = TCIF_TEXT | TCIF_IMAGE;
            item.pszText = text.as_mut_ptr();
            item.iImage = tab_icon(page) as i32;
            send(tabs, TCM_INSERTITEMW, i, &item as *const _ as LPARAM);
            pages[i] = if page.is_list() {
                // the headers can be dragged into another order (issue #24); the Files tab's
                // also has a flagged file's reasons as its tip
                controls::create_report(hwnd, IDC_PAGE + i, true)
            } else {
                let p = child(
                    hwnd,
                    PANEL_CLASS,
                    "",
                    WS_CHILD
                        | WS_CLIPSIBLINGS
                        | WS_TABSTOP
                        | if page == Page::General { 0 } else { WS_CLIPCHILDREN },
                    0,
                    IDC_PAGE + i,
                );
                SetWindowLongPtrW(p, GWLP_USERDATA, i as isize);
                p
            };
        }
        let piece_list = controls::create_report(pages[Page::Pieces.index()], IDC_PIECE_LIST, true);
        ShowWindow(piece_list, SW_SHOW);
        // the Speed tab's graph drop-down (D108): placed by the panel's WM_SIZE
        let speed_combo = child(
            pages[Page::Speed.index()],
            w!("COMBOBOX"),
            "",
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32,
            0,
            IDC_SPEED_GRAPH,
        );
        for g in SpeedGraph::ALL {
            let text = wide(&lang::plain(g.label()));
            send(speed_combo, CB_ADDSTRING, 0, text.as_ptr() as LPARAM);
        }
        send(speed_combo, CB_SETCURSEL, 0, 0);
        // the Files tab's filter box and its count, over the top of the tab (D50); placed and
        // shown by `layout` while the Files tab is
        let files_filter = child(
            hwnd,
            w!("EDIT"),
            "",
            WS_CHILD | WS_TABSTOP | ES_AUTOHSCROLL as u32,
            WS_EX_CLIENTEDGE,
            IDC_FILES_FILTER,
        );
        let cue = wide(tr!(FilesFilterCue));
        send(files_filter, EM_SETCUEBANNER, 0, cue.as_ptr() as LPARAM);
        let files_clear =
            child(hwnd, w!("BUTTON"), "\u{00d7}", WS_CHILD | BS_PUSHBUTTON as u32, 0, IDC_FILES_CLEAR);
        crate::help::control_tip(hwnd, files_clear, tr!(FilesFilterClear));
        let files_count = child(hwnd, w!("STATIC"), "", WS_CHILD | FILES_COUNT_STYLE, 0, IDC_FILES_COUNT);
        // and View ▾ at the strip's left end, over the Files and Peers tabs: a visible way to
        // the options only their right-click menus had; Files' Tree View (D62) is there too,
        // in place of the check box it had beside the filter (1.2.21-1.2.103)
        let detail_view = child(
            hwnd,
            w!("BUTTON"),
            &detail_view_label(),
            WS_CHILD | WS_TABSTOP | BS_PUSHBUTTON as u32,
            0,
            IDC_DETAIL_VIEW,
        );
        crate::help::control_tip(hwnd, detail_view, tr!(DetailViewTip));
        let mut detail = Detail::default();
        detail.set_files_tree(prefs.get_bool(detail::FILES_TREE_KEY, true));
        detail.set_piece_bars(prefs.get_bool(detail::FILES_PIECE_BARS_KEY, false));
        // the Peers tab's Port column (issue #18), before the sorts: a sort by port is none
        // while it is off
        detail.set_peer_port_column(prefs.get_bool(detail::PEERS_PORT_KEY, true));
        detail.set_peer_dl_column(prefs.get_bool(detail::PEERS_DL_KEY, true));
        // the columns the other tabs hide (issue #24), before the sorts for the same reason
        for page in Page::ALL {
            if let Some(key) = detail::hidden_key(page) {
                detail.set_hidden_pref(page, prefs.get(key));
            }
        }
        // the Files, Trackers and Peers tabs' sorts, before their pages show rows (D78)
        for page in SORTED_PAGES {
            let sort = detail::sort_key(page)
                .and_then(|key| prefs.get(key))
                .and_then(|v| detail::sort_from_pref_of(page, v));
            detail.set_sort_of(page, sort);
        }
        let file_icons = crate::add::ShellIcons::load();
        let files_lv = pages[Page::Files.index()];
        file_icons.set_on(files_lv, detail.files_tree());
        let status =
            child(hwnd, STATUSCLASSNAMEW, "", WS_CHILD | SBARS_SIZEGRIP | SBARS_TOOLTIPS, 0, IDC_STATUS);
        crate::theme::status_bar(status);
        for (control, text) in [
            (toolbar, tr!(MenuShowToolbar)),
            (tabs, tr!(MenuShowDetails)),
            (search_menu, tr!(SearchSourcesTitle)),
        ] {
            SetWindowTextW(control, wide(&lang::plain(text)).as_ptr());
        }

        for (control, name) in [
            (search, tr!(SearchCue)),
            (tree, tr!(MenuShowTree)),
            (lv, tr!(CatTorrents)),
            (piece_list, tr!(TabPieces)),
            (speed_combo, tr!(TabSpeed)),
            (files_filter, tr!(FilesFilterCue)),
        ] {
            crate::uia::label(control, name);
        }
        for page in Page::ALL {
            if page.is_list() {
                crate::uia::label(pages[page.index()], lang::text(page.title()));
            }
        }

        let handle = session.handle();
        let target = hwnd as isize;
        // Runs on the engine thread: only post a message.
        handle.set_alert_notify(move || {
            PostMessageW(target as HWND, WM_APP_ALERTS, 0, 0);
        });
        // the engine host's adapters, for "Use only this network" (D54), local or remote
        handle.post_network_adapters();

        let save_path = prefs.get("dir.download").map(str::to_owned).unwrap_or_else(downloads_folder);
        let gui = GuiOptions::load(&prefs, &save_path);
        let move_completed = gui.move_completed();
        let seeding_goal = gui.seeding_goal();
        let schedule = Schedule::load(&prefs);
        let awaiting = add::AwaitingMetadata::load(&prefs);
        // kept over a restart (`torrent.<key>.exclude`)
        let excluded = exclude::Pending::load(&prefs);
        // and the fake download check's marks (`torrent.<key>.fake`, D93)
        let checks = fake_hold::Checks::load(&prefs);
        let update_seen = prefs.get("update.seen").and_then(Version::parse);
        let mut list = TorrentList::new();
        list.set_sort(prefs.sort());
        // the known tags (D76), before the torrents come with theirs
        tags::load_into(&mut list, &prefs);
        let page =
            Page::ALL.into_iter().find(|p| prefs.get("ui.tab") == Some(p.key())).unwrap_or(Page::General);
        // The worker's notify runs on a fetch's worker thread: only post a message.
        let rss = Arc::new(Mutex::new(Rss::new(
            RssDownloader::load(&rss_file()),
            Worker::new(move || {
                PostMessageW(target as HWND, WM_APP_RSS, 0, 0);
            }),
        )));
        let icon_big = icons::app_icon(scale(32, dpi) as usize);
        let icon_small = icons::app_icon(scale(16, dpi) as usize);
        SendMessageW(hwnd, WM_SETICON, ICON_BIG as usize, icon_big as LPARAM);
        SendMessageW(hwnd, WM_SETICON, ICON_SMALL as usize, icon_small as LPARAM);

        let app = App {
            hwnd,
            session: Some(session),
            handle,
            list,
            stats: SessionStats::default(),
            show_toolbar: prefs.get_bool("ui.toolbar", true),
            show_details: prefs.get_bool("ui.details", true),
            show_status: prefs.get_bool("ui.status", true),
            show_tree: prefs.get_bool("ui.tree", true),
            tree_w: prefs.get_i32("ui.tree_width").unwrap_or(150),
            detail_h: prefs.get_i32("ui.detail_height").unwrap_or(230),
            columns: prefs.columns(),
            prefs,
            save_path,
            dpi,
            font: null_mut(),
            bold: null_mut(),
            icon_big,
            icon_small,
            images: (0, 0),
            states: (0, 0),
            net_icons: [null_mut(); 2],
            nav_images: 0,
            net_shown: None,
            listen: status::ListenProblem::default(),
            toolbar,
            search,
            search_menu,
            search_mode,
            search_window: null_mut(),
            search_sources: null_mut(),
            tree,
            lv,
            tabs,
            status,
            pages,
            piece_list,
            speed_combo,
            speed_graph: SpeedGraph::default(),
            usage_asked: None,
            speed_hover: None,
            detail_cols: Default::default(),
            files_filter,
            files_clear,
            files_count,
            files_count_text: String::new(),
            detail_view,
            file_icons,
            split_tree: zeroed(),
            split_details: zeroed(),
            drag: None,
            shown: Vec::new(),
            page,
            detail,
            general_scroll: 0,
            files_requested: None,
            tree_items: Vec::new(),
            tree_texts: Vec::new(),
            tree_busy: false,
            tree_generation: None,
            menu_labels: Vec::new(),
            menu_tags: Vec::new(),
            known: HashSet::new(),
            downloading: HashSet::new(),
            alerts: Vec::new(),
            restoring: false,
            restoring_torrents: false,
            tray_tip: String::new(),
            title_speed: gui.title_speed,
            title: profile::name_build(),
            status_texts: Vec::new(),
            net_tip: String::new(),
            net_part_tip: crate::help::part_tip(hwnd, status),
            net_tip_at: None,
            limit_tips: [crate::help::part_tip(hwnd, status), crate::help::part_tip(hwnd, status)],
            limit_tips_at: [None; 2],
            tray_hidden: Vec::new(),
            update_held: None,
            whats_new_held: None,
            opening: Vec::new(),
            quitting: false,
            taskbar_created: RegisterWindowMessageW(w!("TaskbarCreated")),
            queue_top: HashSet::new(),
            awaiting,
            awaiting_dialog: false,
            move_completed,
            schedule,
            scheduler: Scheduler::new(),
            torrent_folders: gui.torrent_folders,
            torrent_files: TorrentFiles::new(),
            exports: export::Exports::new(),
            autoload: Watcher::new(),
            seeding_goal,
            scrapes: Scrapes::default(),
            trackers: None,
            ip_list: None,
            block_log: ip_filter_log::BlockLog::default(),
            geoip: None,
            languages: None,
            flags: 0,
            flags_table: 0,
            demo: false,
            excluded,
            checks,
            run_program: None,
            rss,
            rss_dialog: null_mut(),
            feed_tree: Vec::new(),
            feed_tree_busy: false,
            feed_view: None,
            feed_rows: Vec::new(),
            auto_shutdown: AutoShutdown::default(),
            suspend_pending: None,
            updates: Checker::new(gui.check_updates, std::time::Instant::now(), update_seen),
            update_beta: gui.update_beta,
            web: None,
            web_host: WindowHost::new(hwnd),
            web_status: WebStatus::Off,
            keys: HashMap::new(),
            lock: LockUi::default(),
        };
        APP.with(|a| *a.borrow_mut() = Some(app));

        apply_dpi(hwnd, dpi);
        with_app(|a| theme_controls(a));
        build_tree();
        for page in Page::ALL {
            if page.is_list() || page == Page::Pieces {
                rebuild_detail_columns(page);
            }
        }
        send(tabs, TCM_SETCURSEL, page.index(), 0);
        DragAcceptFiles(hwnd, 1);
        tray::add(hwnd, icon_small, WM_APP_TRAY, &profile::name_build());
        refuse_lower_integrity_copydata(hwnd);
        update_visibility(hwnd);
        update_menu(hwnd);
        update_toolbar();
        with_app(|a| {
            if WebSetup::load(&a.prefs).enabled && !crate::remote_ui::is_remote() {
                start_web(a);
            }
        });
        SetTimer(hwnd, TIMER_REFRESH, 1000, None);
        // Alerts queued before the notify callback was set never trigger it (it fires on
        // empty → non-empty only), so drain once now.
        PostMessageW(hwnd, WM_APP_ALERTS, 0, 0);
        on_timer();
        bench::start(hwnd);
    }
}

/// Preferences > General "Check association on startup": asks to make Rookparcel the program
/// for `.torrent` files and `magnet:` links when it is not.
fn check_association(hwnd: HWND) {
    let (keys, exe) = (Keys::user(), exe_path());
    let status = integration::read(&keys, &exe, profile::current().name.as_deref());
    if status.opens_torrents() && status.opens_magnets() {
        return;
    }
    if !dialogs::confirm(hwnd, tr!(AskAssociate)) {
        return;
    }
    let want = Integration { torrent: true, magnet: true, ..status.set };
    match integration::write(&keys, &exe, profile::current().name.as_deref(), &status.set, &want) {
        Ok(after) if !(after.opens_torrents() && after.opens_magnets()) => {
            if dialogs::confirm(hwnd, &tr!(AskDefaultApps, note = after.note())) {
                integration::open_default_apps(hwnd);
            }
        }
        Ok(_) => {}
        Err(e) => dialogs::error(hwnd, &tr!(ErrAssociate, error = e)),
    }
}

/// Places the window where it was; `hidden` leaves it in the tray.
unsafe fn restore_placement(hwnd: HWND, hidden: bool) {
    unsafe {
        let (rect, max) = with_app(|a| {
            let r = a
                .prefs
                .get("window.rect")
                .map(|s| s.split(',').filter_map(|v| v.trim().parse::<i32>().ok()).collect::<Vec<_>>());
            (r, a.prefs.get_bool("window.maximized", false))
        })
        .unwrap_or((None, false));
        let dpi = GetDpiForWindow(hwnd);
        let mut wp: WINDOWPLACEMENT = zeroed();
        wp.length = size_of::<WINDOWPLACEMENT>() as u32;
        GetWindowPlacement(hwnd, &mut wp);
        match rect.as_deref() {
            Some(&[l, t, r, b]) if r - l > 200 && b - t > 150 => {
                wp.rcNormalPosition = on_screen(RECT { left: l, top: t, right: r, bottom: b });
            }
            _ => {
                let r = &mut wp.rcNormalPosition;
                r.right = r.left + scale(900, dpi);
                r.bottom = r.top + scale(620, dpi);
            }
        }
        if hidden {
            wp.showCmd = SW_HIDE as u32;
            SetWindowPlacement(hwnd, &wp);
            return;
        }
        wp.showCmd = if max { SW_SHOWMAXIMIZED } else { SW_SHOWNORMAL } as u32;
        SetWindowPlacement(hwnd, &wp);
        ShowWindow(hwnd, if max { SW_SHOWMAXIMIZED } else { SW_SHOWNORMAL });
    }
}

/// The saved normal rectangle `r` (workspace coordinates, as `GetWindowPlacement` gave it),
/// moved onto a monitor when its title bar is on none, e.g. after the monitor it was on was
/// unplugged: then it is fitted into the work area of the nearest monitor (`fit_rect`).
unsafe fn on_screen(r: RECT) -> RECT {
    unsafe {
        // Workspace coordinates are screen coordinates less the primary work area's offset.
        let mut mi: MONITORINFO = zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        let primary = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let (dx, dy) = if GetMonitorInfoW(primary, &mut mi) != 0 {
            (mi.rcWork.left - mi.rcMonitor.left, mi.rcWork.top - mi.rcMonitor.top)
        } else {
            (0, 0)
        };
        let screen = RECT { left: r.left + dx, top: r.top + dy, right: r.right + dx, bottom: r.bottom + dy };
        if !MonitorFromPoint(title_point(&screen), MONITOR_DEFAULTTONULL).is_null() {
            return r;
        }
        let mut mi: MONITORINFO = zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(MonitorFromRect(&screen, MONITOR_DEFAULTTONEAREST), &mut mi) == 0 {
            return r;
        }
        let f = fit_rect(screen, mi.rcWork);
        RECT { left: f.left - dx, top: f.top - dy, right: f.right - dx, bottom: f.bottom - dy }
    }
}

/// A point on the title bar of a window with outer rectangle `r`: if no monitor holds it, the
/// window cannot be grabbed and moved back.
fn title_point(r: &RECT) -> POINT {
    POINT { x: r.left + (r.right - r.left) / 2, y: r.top + ((r.bottom - r.top) / 2).min(12) }
}

/// `r` moved, and shrunk where it is larger, to lie inside `work`.
fn fit_rect(r: RECT, work: RECT) -> RECT {
    let w = (r.right - r.left).min(work.right - work.left);
    let h = (r.bottom - r.top).min(work.bottom - work.top);
    let left = r.left.min(work.right - w).max(work.left);
    let top = r.top.min(work.bottom - h).max(work.top);
    RECT { left, top, right: left + w, bottom: top + h }
}

unsafe fn save_placement(app: &mut App) {
    unsafe {
        let mut wp: WINDOWPLACEMENT = zeroed();
        wp.length = size_of::<WINDOWPLACEMENT>() as u32;
        if GetWindowPlacement(app.hwnd, &mut wp) != 0 {
            let r = wp.rcNormalPosition;
            app.prefs.set("window.rect", format!("{},{},{},{}", r.left, r.top, r.right, r.bottom));
            app.prefs.set_bool("window.maximized", wp.showCmd == SW_SHOWMAXIMIZED as u32);
        }
    }
}

/// Fonts, toolbar images and column widths for `dpi`.
unsafe fn apply_dpi(hwnd: HWND, dpi: u32) {
    unsafe {
        let mut ncm: NONCLIENTMETRICSW = zeroed();
        ncm.cbSize = size_of::<NONCLIENTMETRICSW>() as u32;
        SystemParametersInfoForDpi(
            SPI_GETNONCLIENTMETRICS,
            ncm.cbSize,
            &mut ncm as *mut _ as *mut c_void,
            0,
            dpi,
        );
        let font = CreateFontIndirectW(&ncm.lfMessageFont);
        let mut lf = ncm.lfMessageFont;
        lf.lfWeight = FW_BOLD as i32;
        let bold = CreateFontIndirectW(&lf);
        // 24 scaled, down to the nearest size the artwork is exported at (24, 24, 32, 48 px
        // at 100, 125, 150, 200 %)
        let size = toolbar_size(scale(24, dpi).max(0) as u32) as usize;
        let images = icons::toolbar_images(size);
        let state_px = scale(16, dpi) as usize;
        let states = icons::state_images(state_px);
        let net_icons = [false, true].map(|on| icons::state_icon(network_icon(on), state_px));
        let nav_images = icons::ui_images(state_px);
        let flags = icons::flag_images(state_px);
        let Some((old, old_states, controls_list, toolbar, trackers)) = with_app(|a| {
            // Keep column widths in 96-DPI units across the change.
            sync_columns(a);
            a.dpi = dpi;
            let old = (
                std::mem::replace(&mut a.font, font),
                std::mem::replace(&mut a.bold, bold),
                std::mem::replace(&mut a.images, images),
            );
            let old_states = (
                std::mem::replace(&mut a.states, states).0,
                std::mem::replace(&mut a.net_icons, net_icons),
                std::mem::replace(&mut a.nav_images, nav_images),
                std::mem::replace(&mut a.flags, flags),
                (a.pages[Page::Peers.index()], a.flags_table != 0),
            );
            a.net_shown = None;
            let mut list = vec![
                a.tree,
                a.lv,
                a.tabs,
                a.status,
                a.search,
                a.files_filter,
                a.files_clear,
                a.files_count,
                a.detail_view,
                a.speed_combo,
            ];
            list.extend(a.pages);
            (old, old_states, list, a.toolbar, a.pages[Page::Trackers.index()])
        }) else {
            return;
        };
        for c in controls_list {
            send(c, WM_SETFONT, font as WPARAM, 0);
        }
        // the Speed tab's drop-down at the new size, whether or not its panel's size changes
        place_speed_combo();
        send(toolbar, TB_SETIMAGELIST, 0, images.0);
        send(toolbar, TB_SETDISABLEDIMAGELIST, 0, images.1);
        send(toolbar, TB_SETBITMAPSIZE, 0, ((size << 16) | size) as LPARAM);
        send(toolbar, TB_AUTOSIZE, 0, 0);
        let (old_font, old_bold, old_images) = old;
        for f in [old_font, old_bold] {
            if !f.is_null() {
                DeleteObject(f);
            }
        }
        if old_images.0 != 0 {
            ImageList_Destroy(old_images.0);
            ImageList_Destroy(old_images.1);
        }
        // the lists share the state icons (LVS_SHAREIMAGELISTS): the old ones go once replaced
        send(trackers, LVM_SETIMAGELIST, LVSIL_SMALL as usize, states.0);
        let (tree, tabs) = with_app(|a| (a.tree, a.tabs)).unwrap_or_default();
        icons::menu_icons(GetMenu(hwnd), dpi, &command_icon);
        controls::set_tree_images(tree, nav_images);
        send(tabs, TCM_SETIMAGELIST, 0, nav_images);
        rebuild_columns();
        update_status_bar();
        let (old_states, old_net, old_nav, old_flags, (peers, flags_shown)) = old_states;
        // the Peers tab's flags (D82) while it shows them
        if flags_shown {
            send(peers, LVM_SETIMAGELIST, LVSIL_SMALL as usize, flags);
        }
        for list in [old_states, old_nav, old_flags].into_iter().filter(|&l| l != 0) {
            ImageList_Destroy(list);
        }
        for icon in old_net.into_iter().filter(|i| !i.is_null()) {
            DestroyIcon(icon);
        }
        // Detail list columns scale too.
        for page in Page::ALL {
            let Some((lv, defs)) = with_app(|a| {
                let defs: Vec<i32> = a.detail_cols[page.index()]
                    .iter()
                    .filter_map(|&c| detail::column_defs(page, true).get(c).map(|d| d.1))
                    .collect();
                (detail_lv(a, page), defs)
            }) else {
                continue;
            };
            for (i, base) in defs.into_iter().enumerate() {
                send(lv, LVM_SETCOLUMNWIDTH, i, scale(base, dpi) as isize);
            }
        }
        layout(hwnd);
        // an icon pack's files are read as the lists above ask for them (D91)
        log_icon_notices();
    }
}

/// Reads column order and widths back from the list view into `app.columns`.
fn sync_columns(app: &mut App) {
    // while the list shows feed items its columns are those of the items
    if app.shown.is_empty() || app.feed_view.is_some() {
        return;
    }
    let layout = unsafe { controls::column_layout(app.lv, app.shown.len()) };
    let mut displayed = layout.into_iter().map(|(i, w)| (app.shown[i], unscale(w, app.dpi).max(16)));
    for slot in app.columns.iter_mut() {
        if slot.1 > 0 {
            if let Some(next) = displayed.next() {
                *slot = next;
            }
        }
    }
}

unsafe fn rebuild_columns() {
    // the feed items have no state icons
    if let Some((lv, images)) = with_app(|a| (a.lv, if a.feed_view.is_some() { 0 } else { a.states.0 })) {
        unsafe { send(lv, LVM_SETIMAGELIST, LVSIL_SMALL as usize, images) };
    }
    if with_app(|a| a.feed_view.is_some()) == Some(true) {
        return unsafe { set_feed_columns() };
    }
    let Some((lv, cols, sort, n)) = with_app(|a| {
        a.shown = a.columns.iter().filter(|(_, w)| *w > 0).map(|(c, _)| *c).collect();
        let cols: Vec<(&'static str, i32, bool)> = a
            .columns
            .iter()
            .filter(|(_, w)| *w > 0)
            .map(|&(c, w)| {
                (c.title(), scale(w, a.dpi), c.align() == rookparcel_frontend::columns::Align::Right)
            })
            .collect();
        let sort = a.list.sort().and_then(|(c, d)| Some((a.shown.iter().position(|&s| s == c)?, d)));
        (a.lv, cols, sort, a.list.view().len())
    }) else {
        return;
    };
    unsafe {
        controls::set_columns(lv, &cols);
        controls::set_sort_arrow(lv, cols.len(), sort.map(|s| s.0), sort.is_some_and(|s| s.1));
        controls::set_count(lv, n);
        InvalidateRect(lv, null(), 1);
    }
}

unsafe fn layout(hwnd: HWND) {
    unsafe {
        let Some(a) = with_app(|a| {
            (
                a.toolbar,
                a.tree,
                a.lv,
                a.tabs,
                a.status,
                a.pages,
                a.page,
                a.show_toolbar,
                a.show_details,
                a.show_status,
                a.show_tree,
                scale(a.tree_w, a.dpi),
                scale(a.detail_h, a.dpi),
                a.dpi,
                a.updates.notice().map(|v| tr!(UpdateNotice, version = v)),
                (
                    a.search,
                    a.search_menu,
                    a.files_filter,
                    a.files_count,
                    a.files_clear,
                    a.detail.file_filter.is_on(),
                    a.detail_view,
                ),
            )
        }) else {
            return;
        };
        let (
            toolbar,
            tree,
            lv,
            tabs,
            status,
            pages,
            page,
            show_tb,
            show_det,
            show_st,
            show_tree,
            tree_w,
            detail_h,
            dpi,
            notice,
            (search, search_menu, files_filter, files_count, files_clear, filtering, detail_view),
        ) = a;
        let mut files_bar = false;
        // the strip over the Files and Peers tabs, repainted whole below
        let mut strip: Option<RECT> = None;
        let mut rc: RECT = zeroed();
        GetClientRect(hwnd, &mut rc);
        let gap = scale(4, dpi);
        let mut top = rc.top;
        let mut bottom = rc.bottom;
        if show_tb {
            send(toolbar, TB_AUTOSIZE, 0, 0);
            let mut r: RECT = zeroed();
            GetWindowRect(toolbar, &mut r);
            let tb_h = r.bottom - r.top;
            // the search box over the toolbar's right end, centred in its height, with its
            // drop-down arrow on its right
            let (w, h) = (scale(200, dpi), scale(22, dpi).min(tb_h));
            let arrow_w = scale(16, dpi);
            send(search_menu, TB_SETBUTTONSIZE, 0, ((h as isize) << 16) | arrow_w as isize);
            let mut b: RECT = zeroed();
            send(search_menu, TB_GETITEMRECT, 0, &mut b as *mut RECT as LPARAM);
            let arrow_w = (b.right - b.left).max(arrow_w);
            let x = rc.right - gap - arrow_w;
            SetWindowPos(search_menu, HWND_TOP, x, top + (tb_h - h) / 2, arrow_w, h, 0);
            SetWindowPos(search, HWND_TOP, x - w, top + (tb_h - h) / 2, w, h, 0);
            crate::uia::position_label(search);
            top += tb_h;
        }
        if show_st {
            send(status, WM_SIZE, 0, 0);
            let mut r: RECT = zeroed();
            GetWindowRect(status, &mut r);
            bottom -= r.bottom - r.top;
            let w = rc.right;
            let mut parts = vec![w - scale(560, dpi), w - scale(400, dpi), w - scale(200, dpi), -1];
            if let Some(text) = notice {
                // the update notice first, as wide as its icon and text, out of the network
                // part's room: for its minute that part may shrink to its icon (a narrow
                // window shows the rest of the notice as its tooltip)
                let want = text_width(status, &text) + scale(36, dpi);
                parts.insert(0, want.min(parts[0] - scale(28, dpi)).max(0));
            }
            send(status, SB_SETPARTS, parts.len(), parts.as_ptr() as LPARAM);
        }
        top += gap / 2;
        let mut split_details: RECT = zeroed();
        if show_det {
            let h = detail_h.clamp(scale(60, dpi), ((bottom - top) - scale(80, dpi)).max(scale(60, dpi)));
            let dtop = bottom - h;
            MoveWindow(tabs, rc.left, dtop, rc.right - rc.left, h, 1);
            let mut area = RECT { left: rc.left, top: dtop, right: rc.right, bottom };
            send(tabs, TCM_ADJUSTRECT, 0, &mut area as *mut _ as LPARAM);
            if page == Page::Files || page == Page::Peers {
                // a strip at the tab's top: View ▾ at its left; on Files the filter box at its
                // right and the count on the box's left (D50); the list under it. The strip's
                // controls are placed without copying their old pixels and the strip is
                // repainted whole: copied bits left trails of the controls when a window was
                // dragged narrower or wider.
                let place = SWP_SHOWWINDOW | SWP_NOCOPYBITS;
                let h = scale(22, dpi);
                let vw = (text_width(detail_view, &detail_view_label()) + scale(16, dpi))
                    .min((area.right - area.left).max(0));
                SetWindowPos(detail_view, HWND_TOP, area.left, area.top, vw, h, place);
                let left = area.left + vw + gap;
                if page == Page::Files {
                    files_bar = true;
                    let w = scale(200, dpi).min(((area.right - left) / 2).max(0));
                    let x = area.right - w;
                    // the × on the box's right while it filters, the box narrower by its width
                    let cx = if filtering { h.min(w) } else { 0 };
                    SetWindowPos(files_filter, HWND_TOP, x, area.top, w - cx, h, place);
                    crate::uia::position_label(files_filter);
                    if filtering {
                        SetWindowPos(files_clear, HWND_TOP, x + w - cx, area.top, cx, h, place);
                    } else {
                        ShowWindow(files_clear, SW_HIDE);
                    }
                    let cw = scale(240, dpi).min((x - left - gap).max(0));
                    SetWindowPos(files_count, HWND_TOP, x - gap - cw, area.top, cw, h, place);
                }
                let bottom = (area.top + h + gap / 2).min(area.bottom);
                strip = Some(RECT { left: area.left, top: area.top, right: area.right, bottom });
                area.top = bottom;
            }
            for p in Page::ALL {
                let w = pages[p.index()];
                if p == page {
                    SetWindowPos(
                        w,
                        HWND_TOP,
                        area.left,
                        area.top,
                        area.right - area.left,
                        area.bottom - area.top,
                        SWP_SHOWWINDOW,
                    );
                    if p.is_list() {
                        crate::uia::position_label(w);
                    }
                } else {
                    ShowWindow(w, SW_HIDE);
                }
            }
            split_details = RECT { left: rc.left, top: dtop - gap, right: rc.right, bottom: dtop };
            bottom = dtop - gap;
        }
        if !files_bar {
            ShowWindow(files_filter, SW_HIDE);
            ShowWindow(files_clear, SW_HIDE);
            ShowWindow(files_count, SW_HIDE);
        }
        if strip.is_none() {
            ShowWindow(detail_view, SW_HIDE);
        }
        let mut split_tree: RECT = zeroed();
        let mut left = rc.left;
        if show_tree {
            let w = tree_w.clamp(scale(60, dpi), (rc.right / 2).max(scale(60, dpi)));
            MoveWindow(tree, rc.left, top, w, bottom - top, 1);
            split_tree = RECT { left: rc.left + w, top, right: rc.left + w + gap, bottom };
            left = rc.left + w + gap;
        }
        MoveWindow(lv, left, top, rc.right - left, bottom - top, 1);
        with_app(|a| {
            a.split_tree = split_tree;
            a.split_details = split_details;
        });
        InvalidateRect(hwnd, null(), 1);
        if let Some(r) = strip {
            // the tab control's body and every control on the strip
            RedrawWindow(hwnd, &r, null_mut(), RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN);
        }
    }
}

/// Finish the pending paints before another resize can copy the previous frame's
/// scrollbar or tab borders (#29). WM_PAINT can wait behind a stream of mouse
/// moves. Include the children even with WS_CLIPCHILDREN, without invalidating
/// the whole window and its lists on every step.
unsafe fn resize(hwnd: HWND) {
    unsafe {
        layout(hwnd);
        RedrawWindow(hwnd, null(), null_mut(), RDW_UPDATENOW | RDW_ALLCHILDREN);
    }
}

/// The View button's text: View and a ▾, a menu button's mark.
fn detail_view_label() -> String {
    format!("{} \u{25be}", tr!(DetailView))
}

/// The View ▾ button over the Files and Peers tabs: the tab's display options under it, the
/// same items as in its right-click menu (Tree View and Show Piece Bars; Resolve Countries).
unsafe fn detail_view_menu(hwnd: HWND) {
    unsafe {
        let Some((page, button, tree, bars, countries, port)) = with_app(|a| {
            (
                a.page,
                a.detail_view,
                a.detail.files_tree(),
                a.detail.piece_bars(),
                a.geoip.as_ref().is_some_and(GeoIp::enabled),
                peer_view(&a.detail),
            )
        }) else {
            return;
        };
        let menu = match page {
            Page::Files => {
                let menu = CreatePopupMenu();
                append_files_view_items(menu, tree, bars);
                menu
            }
            Page::Peers => build_peers_menu(countries, port),
            _ => return,
        };
        let mut r: RECT = zeroed();
        GetWindowRect(button, &mut r);
        // under the button, from its leading edge
        let x = if crate::util::rtl(1) != 0 { r.right } else { r.left };
        let id = popup(hwnd, menu, x, r.bottom);
        if matches!(
            id,
            cmd::FILES_TREE
                | cmd::FILES_PIECE_BARS
                | cmd::RESOLVE_COUNTRIES
                | cmd::PEERS_PORT_COLUMN
                | cmd::PEERS_DL_COLUMN
        ) {
            on_command(hwnd, id);
        }
    }
}

/// The Files tab's view toggles, in its right-click menu and under View ▾.
unsafe fn append_files_view_items(menu: HMENU, tree: bool, bars: bool) {
    unsafe {
        append_flags(menu, checked(tree), cmd::FILES_TREE, tr!(MenuFilesTree));
        append_flags(menu, checked(bars), cmd::FILES_PIECE_BARS, tr!(MenuFilesPieceBars));
    }
}

unsafe fn update_visibility(hwnd: HWND) {
    unsafe {
        let Some((items, pages, page)) = with_app(|a| {
            (
                [
                    (a.toolbar, a.show_toolbar),
                    (a.tree, a.show_tree),
                    (a.lv, true),
                    (a.tabs, a.show_details),
                    (a.status, a.show_status),
                    (a.search, a.show_toolbar),
                    (a.search_menu, a.show_toolbar),
                ],
                a.pages,
                a.page,
            )
        }) else {
            return;
        };
        for (w, on) in items {
            ShowWindow(w, if on { SW_SHOW } else { SW_HIDE });
        }
        if !items[3].1 {
            for p in pages {
                ShowWindow(p, SW_HIDE);
            }
        }
        let _ = page;
        layout(hwnd);
    }
}

unsafe fn update_menu(hwnd: HWND) {
    unsafe {
        let menu = GetMenu(hwnd);
        let Some(states) = with_app(|a| {
            [
                (cmd::SHOW_TOOLBAR, a.show_toolbar),
                (cmd::SHOW_DETAILS, a.show_details),
                (cmd::SHOW_STATUS, a.show_status),
                (cmd::SHOW_TREE, a.show_tree),
                (cmd::CLOSE_TO_TRAY, a.prefs.get_bool("ui.close_to_tray", true)),
                (cmd::MIN_TO_TRAY, a.prefs.get_bool("ui.minimize_to_tray", false)),
            ]
        }) else {
            return;
        };
        for (id, on) in states {
            CheckMenuItem(menu, id as u32, MF_BYCOMMAND | if on { MF_CHECKED } else { MF_UNCHECKED });
        }
        if let Some(mode) = with_app(|a| a.auto_shutdown.mode()) {
            check_auto_shutdown(menu, mode);
        }
        if let Some(on) = with_app(|a| ui_lock::enabled(&a.prefs)) {
            show_lock_item(menu, on, GetDpiForWindow(hwnd));
        }
    }
}

/// File > Lock Rookparcel is there, above Exit, only while the lock is on (D71).
unsafe fn show_lock_item(menu: HMENU, on: bool, dpi: u32) {
    unsafe {
        let file = GetSubMenu(menu, 0);
        if file.is_null() {
            return;
        }
        let there = GetMenuState(file, cmd::LOCK as u32, MF_BYCOMMAND) != u32::MAX;
        if on && !there {
            let t = wide(&shortcut(tr!(MenuLock), Hotkey::Ctrl('L')));
            InsertMenuW(file, cmd::EXIT as u32, MF_BYCOMMAND | MF_STRING, cmd::LOCK as usize, t.as_ptr());
            icons::menu_icons(file, dpi, &command_icon);
        } else if !on && there {
            DeleteMenu(file, cmd::LOCK as u32, MF_BYCOMMAND);
        }
    }
}

/// Options > Auto Shutdown's last item, after a separator: the torrent chosen in When This
/// Download Completes (D116), or neither.
unsafe fn show_torrent_shutdown(menu: HMENU, text: Option<&str>) {
    unsafe {
        if GetMenuState(menu, cmd::AUTO_SHUTDOWN_TORRENT as u32, MF_BYCOMMAND) != u32::MAX {
            let last = GetMenuItemCount(menu) as u32 - 1;
            DeleteMenu(menu, last, MF_BYPOSITION);
            DeleteMenu(menu, last - 1, MF_BYPOSITION);
        }
        if let Some(text) = text {
            separator(menu);
            append(menu, cmd::AUTO_SHUTDOWN_TORRENT, &tags::menu_text(text));
        }
    }
}

/// The radio mark on the Auto Shutdown item of `mode`; a torrent's has the last item.
unsafe fn check_auto_shutdown(menu: HMENU, mode: Option<AutoMode>) {
    let i = AutoMode::MENU.iter().position(|&m| m == mode).unwrap_or(AutoMode::MENU.len()) as u32;
    let first = cmd::AUTO_SHUTDOWN_BASE as u32;
    let last = cmd::AUTO_SHUTDOWN_TORRENT as u32;
    unsafe { CheckMenuRadioItem(menu, first, last, first + i, MF_BYCOMMAND) };
}

/// The category tree's fixed rows, by item parameter: Torrents (0) with its four categories,
/// Labels with No Label, and Tags with No Tag (D76); the label and tag rows follow
/// ([`group_rows`]).
const TREE_LABELS: usize = 5;
const TREE_TAGS: usize = 7;
const TREE_FIXED: usize = 9;

/// Category tree: Torrents with its four categories, then Labels and Tags (D76). The label and
/// tag rows come with the first [`update_tree`].
unsafe fn build_tree() {
    unsafe {
        let Some(tree) = with_app(|a| a.tree) else { return };
        send(tree, TVM_DELETEITEM, 0, TVI_ROOT);
        let mut items = Vec::new();
        let root = insert_tree(tree, TVI_ROOT, tr!(CatTorrents), 0, category_icon(Category::All));
        items.push((root, Filter::Category(Category::All)));
        for c in [Category::Downloading, Category::Completed, Category::Active, Category::Inactive] {
            let h = insert_tree(tree, root, c.label(), items.len(), category_icon(c));
            items.push((h, Filter::Category(c)));
        }
        let labels = insert_tree(tree, TVI_ROOT, tr!(CatLabels), items.len(), UiIcon::Labels);
        items.push((labels, Filter::Category(Category::All)));
        let none = insert_tree(tree, labels, tr!(CatNoLabel), items.len(), UiIcon::NoLabel);
        items.push((none, Filter::Label(String::new())));
        // no symbol of the set says tag: the labels' stand in
        let tags = insert_tree(tree, TVI_ROOT, tr!(CatTags), items.len(), UiIcon::Labels);
        items.push((tags, Filter::Category(Category::All)));
        let none = insert_tree(tree, tags, tr!(CatNoTag), items.len(), UiIcon::NoLabel);
        items.push((none, Filter::Tag(String::new())));
        debug_assert_eq!(items.len(), TREE_FIXED);
        for h in [root, labels, tags] {
            send(tree, TVM_EXPAND, TVE_EXPAND as usize, h);
        }
        send(tree, TVM_SELECTITEM, TVGN_CARET as usize, root);
        with_app(|a| {
            a.tree_texts = vec![String::new(); items.len()];
            a.tree_items = items;
            a.tree_generation = None;
            a.feed_tree.clear();
        });
        update_feed_tree();
    }
}

unsafe fn insert_tree(tree: HWND, parent: HTREEITEM, text: &str, param: usize, icon: UiIcon) -> HTREEITEM {
    let mut t = wide(text);
    unsafe {
        let mut ins: TVINSERTSTRUCTW = zeroed();
        ins.hParent = parent;
        ins.hInsertAfter = TVI_LAST;
        ins.Anonymous.item.mask = TVIF_TEXT | TVIF_PARAM | TVIF_IMAGE | TVIF_SELECTEDIMAGE;
        ins.Anonymous.item.pszText = t.as_mut_ptr();
        ins.Anonymous.item.lParam = param as isize;
        ins.Anonymous.item.iImage = icon as i32;
        ins.Anonymous.item.iSelectedImage = icon as i32;
        send(tree, TVM_INSERTITEMW, 0, &ins as *const _ as LPARAM)
    }
}

/// The tree's rows after the fixed ones: Suspicious (under Torrents) while the fake download
/// check held or marked any (D93), one per label (under Labels), then one per known tag, used
/// or not (under Tags, D76).
fn group_rows(list: &TorrentList) -> Vec<Filter> {
    let suspicious = (list.suspicious() > 0).then_some(Filter::Suspicious);
    let labels = list.labels().into_iter().map(|(l, _)| Filter::Label(l));
    suspicious.into_iter().chain(labels).chain(list.tags().iter().map(|t| Filter::Tag(t.clone()))).collect()
}

/// The torrent counts the tree shows beside the labels and the tags.
struct TreeCounts {
    labels: HashMap<String, usize>,
    tags: HashMap<String, usize>,
}

impl TreeCounts {
    fn of(list: &TorrentList) -> TreeCounts {
        TreeCounts {
            labels: list.labels().into_iter().collect(),
            tags: list.tag_counts().into_iter().collect(),
        }
    }
}

/// Tree row `i`'s text (its filter `f`): a group's name, else a category's, label's or tag's
/// name with its torrent count, as µTorrent showed them.
fn tree_text(list: &TorrentList, counts: &TreeCounts, i: usize, f: &Filter) -> String {
    match (i, f) {
        (TREE_LABELS, _) => tr!(CatLabels).to_owned(),
        (TREE_TAGS, _) => tr!(CatTags).to_owned(),
        (_, Filter::Category(c)) => format!("{} ({})", c.label(), list.count(*c)),
        (_, Filter::Label(l)) if l.is_empty() => format!("{} ({})", tr!(CatNoLabel), list.unlabeled()),
        (_, Filter::Label(l)) => format!("{l} ({})", counts.labels.get(l).copied().unwrap_or(0)),
        (_, Filter::Tag(t)) if t.is_empty() => format!("{} ({})", tr!(CatNoTag), list.untagged()),
        (_, Filter::Tag(t)) => format!("{t} ({})", counts.tags.get(t).copied().unwrap_or(0)),
        (_, Filter::Suspicious) => format!("{} ({})", tr!(CatSuspicious), list.suspicious()),
    }
}

/// The tree row to select for the list's filter `filter` after the label and tag rows changed:
/// the selected one `selected` while it still stands for it (Labels and Tags stand for every
/// torrent, as Torrents does), else the first that does; `None` when none does any more (a
/// label that went away), and the list shows every torrent.
fn tree_target(items: &[Filter], selected: Option<usize>, filter: &Filter) -> Option<usize> {
    selected
        .filter(|&i| i < TREE_FIXED && items.get(i) == Some(filter))
        .or_else(|| items.iter().position(|f| f == filter))
}

/// Updates the counts in the tree and adds or removes label and tag rows.
unsafe fn update_tree() {
    let _timing = bench::span("update_tree");
    unsafe {
        let Some((tree, rows)) = with_app(|a| {
            let generation = Some(a.list.generation());
            if a.tree_generation == generation || a.tree_items.len() < TREE_FIXED {
                return None;
            }
            a.tree_generation = generation;
            let rows = group_rows(&a.list);
            let same = a.tree_items[TREE_FIXED..].iter().map(|(_, f)| f).eq(rows.iter());
            Some((a.tree, (!same).then_some(rows)))
        })
        .flatten() else {
            return;
        };
        if let Some(rows) = rows {
            rebuild_group_rows(tree, rows);
        }
        let Some(updates) = with_app(|a| {
            let counts = TreeCounts::of(&a.list);
            let mut out = Vec::new();
            for (i, (h, f)) in a.tree_items.iter().enumerate() {
                let text = tree_text(&a.list, &counts, i, f);
                if a.tree_texts[i] != text {
                    a.tree_texts[i] = text.clone();
                    out.push((*h, text));
                }
            }
            out
        }) else {
            return;
        };
        for (h, text) in updates {
            let mut t = wide(&text);
            let mut item: TVITEMW = zeroed();
            item.mask = TVIF_TEXT;
            item.hItem = h;
            item.pszText = t.as_mut_ptr();
            send(tree, TVM_SETITEMW, 0, &item as *const _ as LPARAM);
        }
    }
}

/// Replaces the label and tag rows with `rows` ([`group_rows`]), then puts the selection back on
/// the row of the list's filter. A label or tag that went away leaves the list showing every
/// torrent (a deleted tag's filter is All already, `TorrentList::delete_tag`). While the list
/// shows feed items their node keeps the selection.
unsafe fn rebuild_group_rows(tree: HWND, rows: Vec<Filter>) {
    unsafe {
        let caret = send(tree, TVM_GETNEXTITEM, TVGN_CARET as usize, 0) as HTREEITEM;
        let Some((stale, parents, selected)) = with_app(|a| {
            a.tree_busy = true;
            let stale: Vec<HTREEITEM> = a.tree_items[TREE_FIXED..].iter().map(|(h, _)| *h).collect();
            let parents = (a.tree_items[TREE_LABELS].0, a.tree_items[TREE_TAGS].0, a.tree_items[0].0);
            let selected = a.tree_items.iter().position(|(h, _)| *h == caret);
            (stale, parents, selected)
        }) else {
            return;
        };
        for h in stale {
            send(tree, TVM_DELETEITEM, 0, h);
        }
        let mut new_items = Vec::with_capacity(rows.len());
        for f in rows {
            let (parent, name, icon) = match &f {
                Filter::Tag(t) => (parents.1, t.as_str(), UiIcon::Labels),
                Filter::Label(l) => (parents.0, l.as_str(), UiIcon::Labels),
                Filter::Suspicious => (parents.2, tr!(CatSuspicious), UiIcon::Suspicious),
                Filter::Category(_) => continue,
            };
            let h = insert_tree(tree, parent, name, TREE_FIXED + new_items.len(), icon);
            new_items.push((h, f));
        }
        let Some((target, filter_changed)) = with_app(|a| {
            a.tree_items.truncate(TREE_FIXED);
            a.tree_texts.truncate(TREE_FIXED);
            a.tree_texts.extend(std::iter::repeat_n(String::new(), new_items.len()));
            a.tree_items.extend(new_items);
            let filters: Vec<Filter> = a.tree_items.iter().map(|(_, f)| f.clone()).collect();
            let target = tree_target(&filters, selected, a.list.filter());
            let gone = target.is_none();
            if gone {
                a.list.set_filter(Filter::Category(Category::All));
            }
            // a feed's items keep the list and their node
            let target = if a.feed_view.is_some() { None } else { Some(a.tree_items[target.unwrap_or(0)].0) };
            (target, gone)
        }) else {
            return;
        };
        if let Some(h) = target {
            send(tree, TVM_SELECTITEM, TVGN_CARET as usize, h);
        }
        with_app(|a| a.tree_busy = false);
        if filter_changed {
            refresh_list();
            selection_changed();
        }
    }
}

/// Rebuilds the visible rows after an update, keeping the selection on the same torrents.
///
/// Runs on every status update (once a second): when only cell values changed (the model's
/// view kept its order) it just repaints the visible rows; the selection is carried over only
/// when rows moved, joined or left.
unsafe fn refresh_list() {
    let _timing = bench::span("refresh_list");
    unsafe {
        let Some(lv) = with_app(|a| a.feed_view.is_none().then_some(a.lv)).flatten() else { return };
        let Some((refreshed, rows_moved)) = with_app(|a| {
            let _timing = bench::span("model.refresh");
            let generation = a.list.view_generation();
            let refreshed = a.list.refresh();
            (refreshed, a.list.view_generation() != generation)
        }) else {
            return;
        };
        // Nothing changed: no repaint either.
        if !refreshed {
            return;
        }
        if rows_moved {
            carry_selection(lv);
        }
        InvalidateRect(lv, null(), 0);
    }
}

/// Where the selection goes after the view changed.
enum NewSelection {
    /// Every row (all were selected and no row joined).
    All,
    Rows(Vec<usize>),
}

/// After the view changed: the row count, then the selection and focus moved to the rows their
/// torrents went to (`TorrentList::previous_view` is what the list showed until now).
unsafe fn carry_selection(lv: HWND) {
    unsafe {
        let selected = controls::selected_count(lv);
        let all = selected > 0 && with_app(|a| a.list.previous_view().len() == selected) == Some(true);
        // Select All with 100,000 rows: no walk of the selection
        let sel = if all { Vec::new() } else { controls::selected(lv) };
        let focus = controls::focused(lv);
        let Some((count, new_sel, new_focus, moved)) = with_app(|a| {
            let (old, view) = (a.list.previous_view(), a.list.view());
            let focus_id = focus.and_then(|i| old.get(i).copied());
            let index = |id: TorrentId| view.iter().position(|&v| v == id);
            let new_sel = if all {
                let old: HashSet<TorrentId> = old.iter().copied().collect();
                if view.iter().all(|id| old.contains(id)) {
                    NewSelection::All
                } else {
                    NewSelection::Rows(
                        view.iter().enumerate().filter(|(_, id)| old.contains(id)).map(|(i, _)| i).collect(),
                    )
                }
            } else {
                let sel_ids = sel.iter().filter_map(|&i| old.get(i).copied());
                NewSelection::Rows(if sel.len() > 64 {
                    let map: std::collections::HashMap<TorrentId, usize> =
                        view.iter().enumerate().map(|(i, &id)| (id, i)).collect();
                    sel_ids.filter_map(|id| map.get(&id).copied()).collect()
                } else {
                    sel_ids.filter_map(index).collect()
                })
            };
            let new_focus = focus_id.and_then(index);
            let moved = new_focus != focus
                || match &new_sel {
                    NewSelection::All => view.len() != old.len(),
                    NewSelection::Rows(rows) => *rows != sel,
                };
            if moved {
                a.restoring = true;
            }
            (view.len(), new_sel, new_focus, moved)
        }) else {
            return;
        };
        controls::set_count(lv, count);
        if moved {
            match new_sel {
                NewSelection::All => controls::set_state(lv, None, true, false),
                NewSelection::Rows(rows) => {
                    controls::set_state(lv, None, false, false);
                    for i in rows {
                        controls::set_state(lv, Some(i), true, false);
                    }
                }
            }
            if let Some(f) = new_focus {
                let mut item: LVITEMW = zeroed();
                item.stateMask = LVIS_FOCUSED;
                item.state = LVIS_FOCUSED;
                send(lv, LVM_SETITEMSTATE, f, &item as *const _ as LPARAM);
            }
            with_app(|a| a.restoring = false);
            selection_changed();
        }
    }
}

fn selected_ids() -> Vec<TorrentId> {
    let Some(lv) = with_app(|a| a.feed_view.is_none().then_some(a.lv)).flatten() else { return Vec::new() };
    let rows = unsafe { controls::selected(lv) };
    with_app(|a| rows.iter().filter_map(|&i| a.list.view().get(i).copied()).collect()).unwrap_or_default()
}

/// The torrent the detail tabs show: the focused selected row, else the first selected.
unsafe fn selection_changed() {
    unsafe {
        let Some((lv, restoring)) = with_app(|a| (a.lv, a.restoring)) else { return };
        if restoring {
            return;
        }
        // the focused row and the first selected one, never a walk of a 100,000-row selection
        let focus = controls::focused(lv).filter(|&f| controls::is_selected(lv, f));
        let row = focus.or_else(|| controls::first_selected(lv));
        let changed = with_app(|a| {
            // feed items have no detail
            let id = row.filter(|_| a.feed_view.is_none()).and_then(|r| a.list.view().get(r).copied());
            let changed = a.detail.id != id;
            a.detail.select(id);
            if changed {
                a.files_requested = None;
                // another torrent's General tab starts at its top
                a.general_scroll = 0;
            }
            changed
        });
        update_toolbar();
        if changed == Some(true) {
            // Invalidate retained providers even when General is hidden. No
            // queued Copy command should see the previous torrent's values.
            if let Some(panel) = with_app(|a| a.pages[Page::General.index()]) {
                sync_fields(panel, Vec::new());
            }
            update_detail_lists();
            request_detail();
            invalidate_page();
        }
    }
}

unsafe fn update_toolbar() {
    unsafe {
        let Some((toolbar, lv, feeds)) = with_app(|a| (a.toolbar, a.lv, a.feed_view.is_some())) else {
            return;
        };
        // feed items are not torrents
        let any = !feeds && controls::selected_count(lv) > 0;
        for id in [cmd::REMOVE, cmd::START, cmd::PAUSE, cmd::STOP, cmd::UP, cmd::DOWN] {
            send(toolbar, TB_ENABLEBUTTON, id as usize, any as isize);
        }
    }
}

/// Asks the engine for what the visible detail tab needs.
fn request_detail() {
    with_app(|a| {
        if !a.show_details {
            return;
        }
        // the Speed tab's Transfer Cap and Transfer History (D108), whatever is selected
        let now = std::time::Instant::now();
        if usage_history_due(a.page == Page::Speed, a.speed_graph, a.usage_asked, now) {
            a.usage_asked = Some(now);
            a.handle.post_usage_history();
        }
        let Some(id) = a.detail.id else { return };
        let t = a.handle.torrent(id);
        match a.page {
            Page::General | Page::Pieces => t.post_piece_info(),
            Page::Trackers => t.post_trackers(),
            Page::Peers => t.post_peer_info(),
            Page::Files => {
                if a.files_requested != Some(id) {
                    a.files_requested = Some(id);
                    t.post_file_list();
                }
                t.post_file_progress();
                // D84: the pieces only while the bars are on
                let had = a.list.get(id).map(|s| s.num_pieces);
                if a.detail.piece_bars() && a.detail.piece_have_due(had) {
                    t.post_piece_have();
                }
            }
            Page::Speed | Page::Logger => {}
        }
    });
}

/// Which of the Peers tab's optional columns are on: the Port column, the Peer dl. column.
fn peer_view(d: &Detail) -> (bool, bool) {
    (d.peer_port_column(), d.peer_dl_column())
}

/// The list control that holds a detail tab's table; the Pieces tab's is under its map.
fn detail_lv(a: &App, page: Page) -> HWND {
    if page == Page::Pieces { a.piece_list } else { a.pages[page.index()] }
}

/// The detail model's column (`Detail::cell`, the sorts) that a detail list's column `sub`
/// shows (issue #24: a list has only the columns the tab shows, [`Detail::shown_columns`]).
/// `usize::MAX` for a column the list does not have.
fn model_col(a: &App, page: Page, sub: usize) -> usize {
    a.detail_cols[page.index()].get(sub).copied().unwrap_or(usize::MAX)
}

/// The detail list's column that shows the model's column `col` ([`model_col`]'s other way);
/// `None` while the list does not show it.
fn list_col(a: &App, page: Page, col: usize) -> Option<usize> {
    a.detail_cols[page.index()].iter().position(|&c| c == col)
}

/// Keeps the order a detail list's columns were dragged into, `ui.cols_order.*` (`ui.files_order`
/// for the Files tab): the columns the tab hides keep their place in it.
fn save_page_order(a: &mut App, page: Page) {
    let Some(key) = detail::order_key(page) else { return };
    let have = a.detail_cols[page.index()].clone();
    if have.is_empty() {
        return;
    }
    let lv = detail_lv(a, page);
    let shown: Vec<usize> = unsafe { controls::column_layout(lv, have.len()) }
        .into_iter()
        .filter_map(|(i, _)| have.get(i).copied())
        .collect();
    match detail::column_order_pref_of(page, &shown, a.prefs.get(key)) {
        Some(v) => a.prefs.set(key, v),
        None => a.prefs.remove(key),
    }
}

/// [`save_page_order`] for every detail list (at close).
fn save_files_order(a: &mut App) {
    for page in Page::ALL {
        if detail::configurable(page) {
            save_page_order(a, page);
        }
    }
}

/// Builds a detail list's columns from what the tab shows now ([`Detail::shown_columns`]):
/// the widths the list had are kept per column, the order they were dragged into is kept and
/// put back ([`save_page_order`]), and the sort arrow goes on the column's new place.
fn rebuild_detail_columns(page: Page) {
    let Some((lv, dpi, cols, kept, order, sort)) = with_app(|a| {
        // the order as dragged, before the list's columns go
        save_page_order(a, page);
        let lv = detail_lv(a, page);
        let old = a.detail_cols[page.index()].clone();
        let defs = detail::column_defs(page, true);
        let mut kept = vec![0; defs.len()];
        for (i, w) in unsafe { controls::column_layout(lv, old.len()) } {
            if let Some(&c) = old.get(i) {
                kept[c] = w;
            }
        }
        let cols = a.detail.shown_columns(page);
        a.detail_cols[page.index()] = cols.clone();
        let saved = detail::order_key(page).and_then(|k| a.prefs.get(k));
        let order: Vec<usize> = a
            .detail
            .shown_in_order(page, saved)
            .into_iter()
            .filter_map(|c| cols.iter().position(|&x| x == c))
            .collect();
        let sort = a.detail.sort_of(page).and_then(|(c, d)| Some((cols.iter().position(|&x| x == c)?, d)));
        (lv, a.dpi, cols, kept, order, sort)
    }) else {
        return;
    };
    unsafe {
        let defs = detail::column_defs(page, true);
        let items: Vec<(&str, i32, bool)> = cols
            .iter()
            .map(|&c| {
                let (t, w, r) = defs[c];
                (lang::text(t), Some(kept[c]).filter(|&w| w > 0).unwrap_or_else(|| scale(w, dpi)), r)
            })
            .collect();
        controls::set_columns(lv, &items);
        controls::set_column_order(lv, &order);
        controls::set_sort_arrow(lv, items.len(), sort.map(|s| s.0), sort.is_some_and(|s| s.1));
        InvalidateRect(lv, null(), 1);
    }
}

/// Shows or hides a column of a detail tab's table, from the header's menu, a tab's menu item or
/// View ▾ (issue #24; the Peers tab's Port column and Peer dl. column and the Files tab's piece
/// bars are the same columns). Kept as the tab's `ui.cols_hidden.*` or, for those three, their
/// own preferences. Hidden while the tab was sorted by it, the engine's or the torrent's order
/// comes back (the kept sort goes too) with the selection on the same rows.
fn set_detail_column(page: Page, col: usize, on: bool) {
    let Some((sel_files, sel_list, sort_changed)) = with_app(|a| {
        let sort_before = a.detail.sort_of(page);
        let sel_files = (page == Page::Files).then(|| files_selection(a));
        let sel_list = list_selection(a, page);
        if !a.detail.set_column_shown(page, col, on) {
            return None;
        }
        match Detail::column_uses_own_pref(page, col) {
            Some(key) => a.prefs.set_bool(key, on),
            None => {
                if let Some(key) = detail::hidden_key(page) {
                    match a.detail.hidden_pref(page) {
                        Some(v) => a.prefs.set(key, v),
                        None => a.prefs.remove(key),
                    }
                }
            }
        }
        let sort = a.detail.sort_of(page);
        if sort != sort_before {
            if let Some(key) = detail::sort_key(page) {
                match detail::file_sort_pref(sort) {
                    Some(v) => a.prefs.set(key, v),
                    None => a.prefs.remove(key),
                }
            }
        }
        Some((sel_files, sel_list, sort != sort_before))
    })
    .flatten() else {
        return;
    };
    rebuild_detail_columns(page);
    unsafe {
        // the piece bars ask the engine for the pieces only while on
        if page == Page::Files && col == detail::FILE_PIECE_BAR_COLUMN && on {
            request_detail();
        }
        update_detail_lists();
        if sort_changed {
            if let Some(sel) = sel_files {
                reselect_files(&sel, true);
            } else if let Some(sel) = sel_list {
                reselect_list(&sel, true);
            }
        }
    }
}

/// A detail table's header menu (issue #24): every column of the table, checked while shown;
/// the first column stays.
unsafe fn detail_column_menu(hwnd: HWND, page: Page, p: POINT) {
    unsafe {
        let Some(shown) = with_app(|a| {
            (0..detail::column_defs(page, true).len())
                .map(|c| a.detail.column_shown(page, c))
                .collect::<Vec<_>>()
        }) else {
            return;
        };
        let menu = CreatePopupMenu();
        for (c, &(title, _, _)) in detail::column_defs(page, true).iter().enumerate() {
            let flags = checked(shown[c]) | grayed(detail::column_is_required(page, c));
            append_flags(menu, flags, cmd::DETAIL_COLUMN_BASE + c as u16, lang::text(title));
        }
        let id = popup(hwnd, menu, p.x, p.y);
        let count = detail::column_defs(page, true).len() as u16;
        if (cmd::DETAIL_COLUMN_BASE..cmd::DETAIL_COLUMN_BASE + count).contains(&id) {
            let col = (id - cmd::DETAIL_COLUMN_BASE) as usize;
            set_detail_column(page, col, !shown[col]);
        }
    }
}

/// One of the Peers tab's optional columns, switched from its menu and View ▾.
#[derive(Clone, Copy)]
enum PeerColumn {
    /// Show Port Column (issue #18): each peer's port in a column of its own after the IP
    /// column, or after the address in the IP column; kept as `ui.peers_port`.
    Port,
    /// Show Peer Download Speed (issue #17, D96): each peer's own download rate, last; kept as
    /// `ui.peers_dl`.
    Dl,
}

/// Shows or hides one of the Peers tab's optional columns ([`set_detail_column`]).
fn set_peer_column(which: PeerColumn, on: bool) {
    let col = match which {
        PeerColumn::Port => detail::PEER_PORT_COLUMN,
        PeerColumn::Dl => detail::PEER_DL_COLUMN,
    };
    set_detail_column(Page::Peers, col, on);
}

unsafe fn update_detail_lists() {
    unsafe {
        let Some(items) = with_app(|a| {
            let mut items: Vec<_> = Page::ALL
                .iter()
                .filter(|p| p.is_list())
                .map(|&p| (a.pages[p.index()], a.detail.rows(p), p == Page::Logger))
                .collect();
            items.push((a.piece_list, a.detail.rows(Page::Pieces), false));
            // the Files filter's count follows the rows (D50)
            let count = a.detail.file_filter_count();
            let count = (count != a.files_count_text).then(|| {
                a.files_count_text = count.clone();
                (a.files_count, count)
            });
            (items, count)
        }) else {
            return;
        };
        let (items, count) = items;
        if let Some((w, text)) = count {
            let text = wide(&text);
            SetWindowTextW(w, text.as_ptr());
        }
        place_piece_list();
        for (lv, n, is_log) in items {
            let before = send(lv, LVM_GETITEMCOUNT, 0, 0) as usize;
            controls::set_count(lv, n);
            if is_log && n > before {
                send(lv, LVM_ENSUREVISIBLE, n.saturating_sub(1), 0);
            }
            InvalidateRect(lv, null(), 0);
        }
    }
}

/// Puts the pieces list under the Pieces panel's piece map, which takes the height
/// [`crate::details::piece_map_height`] gives it.
unsafe fn place_piece_list() {
    unsafe {
        let Some((panel, lv, top)) = with_app(|a| {
            let panel = a.pages[Page::Pieces.index()];
            let mut rc: RECT = zeroed();
            GetClientRect(panel, &mut rc);
            (panel, a.piece_list, crate::details::piece_map_height(&a.detail, rc.right, rc.bottom, a.dpi))
        }) else {
            return;
        };
        let mut rc: RECT = zeroed();
        GetClientRect(panel, &mut rc);
        let mut now: RECT = zeroed();
        GetWindowRect(lv, &mut now);
        let mut corner = POINT { x: now.left, y: now.top };
        ScreenToClient(panel, &mut corner);
        let (w, h) = (rc.right, (rc.bottom - top).max(0));
        if corner.x != 0 || corner.y != top || now.right - now.left != w || now.bottom - now.top != h {
            MoveWindow(lv, 0, top, w, h, 1);
            InvalidateRect(panel, null(), 0);
        }
    }
}

fn invalidate_page() {
    if let Some(w) = with_app(|a| a.pages[a.page.index()]) {
        unsafe { InvalidateRect(w, null(), 0) };
    }
}

fn on_timer() {
    let _timing = bench::span("timer");
    let step = with_app(|a| {
        a.handle.post_torrent_updates();
        a.handle.post_session_stats();
        run_scheduler(a, None);
        // no scrapes while the scheduler has the session turned off
        if a.scheduler.mode() != Mode::Off {
            let list = &a.list;
            a.scrapes.run(list.ids().filter_map(|id| list.get(id)), std::time::Instant::now(), &a.handle);
        }
        autoload(a);
        rss_timer(a);
        tracker_list_timer(a);
        ip_list_timer(a);
        geoip_timer(a);
        languages_timer(a);
        sync_web(a);
        let now = std::time::Instant::now();
        // issue #42: the blocked peers' summary when the period is over
        if let Some(line) = a.block_log.tick(now) {
            a.detail.push_log(format!("{} {line}", now_hms()));
        }
        let web_chose = take_web_shutdown(a);
        let list = &a.list;
        let step = a.auto_shutdown.check(list.ids().filter_map(|id| list.get(id)), now);
        if let Some(w) = &a.web {
            w.set_auto_shutdown(AutoShutdownState {
                can: AutoAction::ALL.into_iter().filter(|&x| shutdown::available(x)).collect(),
                text: a.auto_shutdown.text(),
                torrent: a.auto_shutdown.torrent(),
                // the Web UI has its own login: the windows' lock (D69) hides nothing there
                countdown: a
                    .auto_shutdown
                    .seconds_left(now)
                    .map(|s| a.auto_shutdown.countdown_text(s, false)),
            });
        }
        // the row Auto Shutdown waits for (D118): refresh_list below draws it
        a.list.set_shutdown_mark(a.auto_shutdown.mark(now, !crate::theme::animations()));
        (a.hwnd, step, a.updates.due(now), web_chose)
    });
    unsafe { refresh_list() };
    // Transfer Cap's "On metered connections" (D108); a remote window's server decides itself.
    // Asked outside the app's borrow, in case COM handles window messages meanwhile.
    if !crate::remote_ui::is_remote()
        && let Some(metered) = crate::metered::poll()
    {
        with_app(|a| a.handle.set_metered(metered));
    }
    // a database fetched meanwhile shows its flags (D82)
    sync_peer_flags();
    request_detail();
    // a pack file read since (a menu opened, a tracker's state first shown) says its problem
    log_icon_notices();
    if let Some((hwnd, step, check, web_chose)) = step {
        if web_chose {
            // a countdown for what was chosen before is over
            shutdown::close(Outcome::Aborted);
            unsafe {
                update_menu(hwnd);
                update_status_bar();
            }
        }
        if check {
            start_update_check(hwnd);
        }
        unsafe { auto_shutdown_step(hwnd, step) };
    }
}

/// What browsers asked of Auto Shutdown (D117): the window's own choice changes. True when it
/// did, so an open countdown has to close.
fn take_web_shutdown(a: &mut App) -> bool {
    let Some(asked) = a.web.as_ref().map(|w| w.take_auto_shutdown()) else { return false };
    let mut changed = false;
    for asked in asked {
        let line = match asked {
            AutoShutdownRequest::Choose(id, action) => {
                let Some(st) = a.list.get(id) else { continue };
                if !a.auto_shutdown.set_for_torrent(st, action) {
                    continue;
                }
                let what = a.auto_shutdown.text().unwrap_or_else(|| lang::plain(AutoMode::label(None)));
                tr!(LogShutdown, what)
            }
            AutoShutdownRequest::Cancel if a.auto_shutdown.counting_down() => {
                a.auto_shutdown.set_mode(None);
                tr!(LogShutdownCancelled).to_owned()
            }
            AutoShutdownRequest::Cancel => continue,
        };
        a.detail.push_log(format!("{} {line}", now_hms()));
        changed = true;
    }
    changed
}

/// Options > Auto Shutdown: the timer's step. The countdown opens from its own message, not
/// inside the timer; it closes when time is up (its opener then acts) or new work comes.
unsafe fn auto_shutdown_step(hwnd: HWND, step: Step) {
    match step {
        Step::Wait => {}
        Step::Start(secs) => unsafe {
            PostMessageW(hwnd, WM_APP_COUNTDOWN, secs as usize, 0);
        },
        Step::Tick(secs) => {
            let locked = is_locked();
            if let Some(text) = with_app(|a| a.auto_shutdown.countdown_text(secs, locked)) {
                shutdown::tick(&text);
            }
        }
        Step::Gone => {
            shutdown::close(Outcome::Aborted);
            if let Some(text) = with_app(|a| a.auto_shutdown.gone_text()) {
                log_line(&text);
            }
            unsafe { update_menu(hwnd) };
        }
        Step::Abort => {
            shutdown::close(Outcome::Aborted);
            log_line(tr!(LogShutdownNewWork));
        }
        Step::Act(_) if shutdown::is_open() => shutdown::close(Outcome::TimeUp),
        Step::Act(action) => unsafe { auto_shutdown_act(hwnd, action) },
    }
}

/// `WM_APP_COUNTDOWN`: the countdown dialog, then what it ended with.
unsafe fn auto_shutdown_countdown(hwnd: HWND, secs: u32) {
    let Some(Some(mode)) = with_app(|a| a.auto_shutdown.mode().filter(|_| a.auto_shutdown.counting_down()))
    else {
        return;
    };
    if shutdown::is_open() {
        return;
    }
    log_line(&tr!(LogShutdownDone, what = mode.action.doing(), secs));
    let locked = is_locked();
    let text = with_app(|a| a.auto_shutdown.countdown_text(secs, locked)).unwrap_or_default();
    match shutdown::countdown(hwnd, &text) {
        Outcome::Cancelled => {
            with_app(|a| a.auto_shutdown.set_mode(None));
            log_line(tr!(LogShutdownCancelled));
            unsafe { update_menu(hwnd) };
        }
        Outcome::Aborted => {}
        Outcome::TimeUp => unsafe { auto_shutdown_act(hwnd, mode.action) },
    }
}

/// Quit as File > Exit does (state saved on the way out); Shut Down after that; Standby and
/// Hibernate once the engine has written the resume data (`ResumeDataSaved` in `on_alerts`).
unsafe fn auto_shutdown_act(hwnd: HWND, action: auto_shutdown::Action) {
    log_line(&tr!(LogShutdown, what = action.doing()));
    unsafe { update_menu(hwnd) };
    match Power::of(action) {
        Some(p @ (Power::Standby | Power::Hibernate)) => {
            with_app(|a| {
                if let Err(e) = a.prefs.save() {
                    a.detail.push_log(format!("{} {}", now_hms(), tr!(LogPrefsNotSaved, error = e)));
                }
                a.suspend_pending = Some(p);
                a.handle.save_resume_data();
            });
        }
        p => {
            if let Some(p) = p {
                shutdown::after_exit(p);
            }
            with_app(|a| {
                a.quitting = true;
                // this run's Logger goes with it: the next start's says why it ended
                let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
                a.auto_shutdown.remember(&mut a.prefs, now.map_or(0, |d| d.as_secs() as i64));
                if let Err(e) = a.prefs.save() {
                    a.detail.push_log(format!("{} {}", now_hms(), tr!(LogPrefsNotSaved, error = e)));
                }
            });
            unsafe { DestroyWindow(hwnd) };
        }
    }
}

fn log_line(text: &str) {
    with_app(|a| a.detail.push_log(format!("{} {text}", now_hms())));
}

/// What went wrong with the icon pack (D91: a pack gone, a file refused), into the Logger: plain
/// English, as the pack reader words it. Kept for later while the window has no Logger yet.
fn log_icon_notices() {
    if with_app(|_| ()).is_none() {
        return;
    }
    for line in icon_pack::take_notices() {
        log_line(&line);
    }
}

/// The search box's keys the edit control has no use for: Escape clears it, Enter goes to the
/// list (or, with a source picked in its drop-down, searches), Alt+Down opens the drop-down,
/// Ctrl+A selects its text. Returns whether `msg` was one.
unsafe fn search_key(msg: &MSG) -> bool {
    unsafe {
        if msg.message != WM_KEYDOWN && msg.message != WM_SYSKEYDOWN {
            return false;
        }
        let Some((search, lv, hwnd, mode)) = with_app(|a| (a.search, a.lv, a.hwnd, a.search_mode.clone()))
        else {
            return false;
        };
        if msg.hwnd != search {
            return false;
        }
        if msg.message == WM_SYSKEYDOWN {
            if msg.wParam as u16 != VK_DOWN {
                return false;
            }
            search_menu(hwnd);
            return true;
        }
        let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
        match msg.wParam as u16 {
            VK_ESCAPE => {
                SetWindowTextW(search, w!(""));
                SetFocus(lv);
            }
            VK_RETURN if mode != SearchMode::Filter => {
                let text = crate::util::window_text(search);
                if !text.trim().is_empty() {
                    open_search(hwnd, text.trim(), search_ui::Pick::of(&mode));
                }
            }
            VK_RETURN => {
                SetFocus(lv);
            }
            k if ctrl && k == b'A' as u16 => {
                send(search, EM_SETSEL, 0, -1);
            }
            _ => return false,
        }
        true
    }
}

/// The search box changed: the list shows the names containing its text (unless its
/// drop-down picked a source: then Enter searches and the list stays whole).
fn on_search() {
    let Some((search, filter)) = with_app(|a| (a.search, a.search_mode == SearchMode::Filter)) else {
        return;
    };
    let text = if filter { unsafe { crate::util::window_text(search) } } else { String::new() };
    with_app(|a| a.list.set_search(&text));
    unsafe { refresh_list() };
}

// ---- The Files tab's filter (D50) --------------------------------------------------------

/// The Files filter's keys the edit control has no use for: Escape clears it and goes to the
/// list, Enter goes to the list, Ctrl+A and Ctrl+F select its text. Returns whether `msg` was
/// one.
unsafe fn files_filter_key(msg: &MSG) -> bool {
    unsafe {
        if msg.message != WM_KEYDOWN {
            return false;
        }
        let Some((filter, files_lv)) = with_app(|a| (a.files_filter, a.pages[Page::Files.index()])) else {
            return false;
        };
        if msg.hwnd != filter {
            return false;
        }
        let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
        match msg.wParam as u16 {
            VK_ESCAPE => {
                SetWindowTextW(filter, w!(""));
                SetFocus(files_lv);
            }
            VK_RETURN => {
                SetFocus(files_lv);
            }
            k if ctrl && (k == b'A' as u16 || k == b'F' as u16) => {
                send(filter, EM_SETSEL, 0, -1);
            }
            _ => return false,
        }
        true
    }
}

/// The Files filter changed: the Files tab lists the files whose paths have all its words.
/// The selection is by row, so it is dropped when the rows change.
fn on_files_filter() {
    let Some(filter) = with_app(|a| a.files_filter) else { return };
    let text = unsafe { crate::util::window_text(filter) };
    let Some((changed, files_lv, hwnd, was_on, on)) = with_app(|a| {
        let was_on = a.detail.file_filter.is_on();
        let changed = a.detail.set_file_filter(&text);
        (changed, a.pages[Page::Files.index()], a.hwnd, was_on, a.detail.file_filter.is_on())
    }) else {
        return;
    };
    if was_on != on {
        // the × comes or goes
        unsafe { layout(hwnd) };
    }
    if changed {
        unsafe {
            controls::set_state(files_lv, None, false, false);
            update_detail_lists();
        }
    }
}

// ---- The Files tab's sort ------------------------------------------------------------------

/// The Files tab's selected rows and focused row as what they show ([`Detail::file_marks`]),
/// to put the selection back once a sort moved the rows.
struct FilesSelection {
    selected: detail::FileMarks,
    focused: Option<detail::FileMarks>,
}

/// Reads the Files tab's selection. Only asks the list for its states, which sends no
/// notifications, so it may run inside `with_app`.
fn files_selection(a: &App) -> FilesSelection {
    let lv = a.pages[Page::Files.index()];
    let (rows, focused) = unsafe { (controls::selected(lv), controls::focused(lv)) };
    FilesSelection {
        selected: a.detail.file_marks(&rows),
        focused: focused.map(|f| a.detail.file_marks(&[f])),
    }
}

/// Selects the rows that now show what `sel` named, and focuses the one that had the focus;
/// with `show`, scrolls to it (a header click; a sort by progress leaves the scrolling alone).
unsafe fn reselect_files(sel: &FilesSelection, show: bool) {
    let Some((lv, rows, focused, count)) = with_app(|a| {
        let lv = a.pages[Page::Files.index()];
        let focused = sel.focused.as_ref().and_then(|f| a.detail.file_rows_of(f).first().copied());
        (lv, a.detail.file_rows_of(&sel.selected), focused, a.detail.rows(Page::Files))
    }) else {
        return;
    };
    unsafe {
        let before = controls::selected(lv);
        let mut sorted = rows.clone();
        sorted.sort_unstable();
        if sorted != before {
            if rows.len() == count && count > 0 {
                controls::set_state(lv, None, true, false);
            } else {
                controls::set_state(lv, None, false, false);
                for &r in &rows {
                    controls::set_state(lv, Some(r), true, false);
                }
            }
        }
        if let Some(f) = focused {
            if controls::focused(lv) != Some(f) {
                controls::set_state(lv, Some(f), sorted.binary_search(&f).is_ok(), true);
            }
            if show {
                send(lv, LVM_ENSUREVISIBLE, f, 0);
            }
        }
        InvalidateRect(lv, null(), 0);
    }
}

/// A click on the header of Files tab column `col`: [`Detail::toggle_file_sort`] (ascending or
/// the column's natural direction, reversed, then the torrent's order), kept as
/// `ui.files_sort`, with the header's arrow and the selection on the same files.
fn files_sort_click(col: usize) {
    let Some((lv, sel, sort)) = with_app(|a| {
        let sel = files_selection(a);
        let sort = a.detail.toggle_file_sort(model_col(a, Page::Files, col));
        match detail::file_sort_pref(sort) {
            Some(v) => a.prefs.set(detail::FILES_SORT_KEY, v),
            None => a.prefs.remove(detail::FILES_SORT_KEY),
        }
        let sort = sort.and_then(|(c, d)| Some((list_col(a, Page::Files, c)?, d)));
        (a.pages[Page::Files.index()], sel, sort)
    }) else {
        return;
    };
    unsafe {
        let n = with_app(|a| a.detail_cols[Page::Files.index()].len()).unwrap_or(0);
        controls::set_sort_arrow(lv, n, sort.map(|s| s.0), sort.is_some_and(|s| s.1));
        update_detail_lists();
        reselect_files(&sel, true);
    }
}

// ---- The Trackers and Peers tabs' sort -----------------------------------------------------

/// The detail tabs whose headers sort ([`detail::sort_key`]). Their lists have every column of
/// [`Page::columns`] in its own order (no header drag-and-drop), so a header's index is the
/// model's column.
const SORTED_PAGES: [Page; 3] = [Page::Files, Page::Trackers, Page::Peers];

/// The Trackers or Peers tab's selected rows and focused row as what they show
/// ([`Detail::row_keys`]: a tracker's URL, a peer's address), to put the selection back once
/// a sort or an update moved the rows.
struct ListSelection {
    page: Page,
    selected: Vec<String>,
    focused: Option<String>,
}

/// Reads the selection of the Trackers or Peers tab; `None` when no row is selected or
/// focused, so the Peers tab's update every second costs two messages when nothing is. Only
/// asks the list for its states, which sends no notifications, so it may run inside `with_app`.
fn list_selection(a: &App, page: Page) -> Option<ListSelection> {
    let lv = a.pages[page.index()];
    let (rows, focused) = unsafe { (controls::selected(lv), controls::focused(lv)) };
    if rows.is_empty() && focused.is_none() {
        return None;
    }
    Some(ListSelection {
        page,
        selected: a.detail.row_keys(page, &rows),
        focused: focused.and_then(|f| a.detail.row_keys(page, &[f]).pop()),
    })
}

/// Notes the selection of a sorted Trackers or Peers tab before an update re-sorts its rows,
/// once per batch of alerts (the first notes the rows the list still shows).
fn note_list_selection(a: &App, page: Page, noted: &mut Vec<ListSelection>) {
    if a.detail.sort_of(page).is_some() && !noted.iter().any(|s| s.page == page) {
        noted.extend(list_selection(a, page));
    }
}

/// Selects the rows that now show what `sel` named (a peer gone is left out) and focuses the
/// one that had the focus; with `show`, scrolls to it (a header click; an update leaves the
/// scrolling alone). Touches the list only when the rows differ, as they seldom do between
/// two of the Peers tab's updates.
unsafe fn reselect_list(sel: &ListSelection, show: bool) {
    let Some((lv, mut rows, focused, count)) = with_app(|a| {
        let focused =
            sel.focused.as_ref().and_then(|f| a.detail.rows_of_keys(sel.page, std::slice::from_ref(f)).pop());
        (
            a.pages[sel.page.index()],
            a.detail.rows_of_keys(sel.page, &sel.selected),
            focused,
            a.detail.rows(sel.page),
        )
    }) else {
        return;
    };
    rows.sort_unstable();
    unsafe {
        if rows != controls::selected(lv) {
            if rows.len() == count && count > 0 {
                controls::set_state(lv, None, true, false);
            } else {
                controls::set_state(lv, None, false, false);
                for &r in &rows {
                    controls::set_state(lv, Some(r), true, false);
                }
            }
        }
        if let Some(f) = focused {
            if controls::focused(lv) != Some(f) {
                controls::set_state(lv, Some(f), rows.binary_search(&f).is_ok(), true);
            }
            if show {
                send(lv, LVM_ENSUREVISIBLE, f, 0);
            }
        }
        InvalidateRect(lv, null(), 0);
    }
}

/// A click on the header of column `col` of the Trackers or Peers tab:
/// [`Detail::toggle_sort_of`] (the column's natural direction, reversed, then the engine's
/// order), kept under [`detail::sort_key`], with the header's arrow and the selection on the
/// same trackers or peers.
fn list_sort_click(page: Page, col: usize) {
    let Some((lv, sel, sort)) = with_app(|a| {
        let sel = list_selection(a, page);
        let sort = a.detail.toggle_sort_of(page, model_col(a, page, col));
        if let Some(key) = detail::sort_key(page) {
            match detail::file_sort_pref(sort) {
                Some(v) => a.prefs.set(key, v),
                None => a.prefs.remove(key),
            }
        }
        // the arrow goes on the list's column (D96: the Peers list skips columns that are off)
        let sort = sort.and_then(|(c, d)| Some((list_col(a, page, c)?, d)));
        (a.pages[page.index()], sel, sort)
    }) else {
        return;
    };
    unsafe {
        let n = with_app(|a| a.detail_cols[page.index()].len()).unwrap_or(0);
        controls::set_sort_arrow(lv, n, sort.map(|s| s.0), sort.is_some_and(|s| s.1));
        update_detail_lists();
        if let Some(sel) = sel {
            reselect_list(&sel, true);
        }
    }
}

// ---- The Files tab's folder tree (D62) ---------------------------------------------------

/// Tree View (under View ▾ and in the right-click menu): the Files tab shows the files in their
/// folders, every folder open, or 2.2.1's one list of paths; kept as `ui.files_tree`. The
/// selection is by row, so it is dropped.
fn set_files_tree(on: bool) {
    let Some((changed, lv)) = with_app(|a| {
        let changed = a.detail.set_files_tree(on);
        a.prefs.set_bool(detail::FILES_TREE_KEY, on);
        (changed, a.pages[Page::Files.index()])
    }) else {
        return;
    };
    unsafe {
        if !changed {
            return;
        }
        // the icons only in the tree: the plain list keeps 2.2.1's look
        with_app(|a| a.file_icons.set_on(lv, on));
        controls::set_state(lv, None, false, false);
        update_detail_lists();
        if send(lv, LVM_GETITEMCOUNT, 0, 0) > 0 {
            controls::set_state(lv, Some(0), false, true);
            send(lv, LVM_ENSUREVISIBLE, 0, 0);
        }
        InvalidateRect(lv, null(), 1);
    }
}

/// Show Piece Bars (the Files tab's menu, D84): each file's pieces in a column of their own,
/// kept as `ui.files_piece_bars`. Off, the column goes and the engine is asked for nothing.
fn set_piece_bars(on: bool) {
    set_detail_column(Page::Files, detail::FILE_PIECE_BAR_COLUMN, on);
}

/// Direction of the arrow beside a folder the user can fold.
fn files_arrow(row: usize) -> Option<bool> {
    with_app(|a| crate::add::folder_arrow(a.detail.file_tree()?, row)).flatten()
}

/// Expands (`Some(true)`), collapses (`Some(false)`) or toggles (`None`) the Files tab's folder
/// in row `row`; when the rows changed, the list takes their new count with that row selected
/// and focused. True when they changed.
fn files_folder(row: usize, to: Option<bool>) -> bool {
    let Some((changed, lv)) =
        with_app(|a| (a.detail.set_file_folder_expanded(row, to), a.pages[Page::Files.index()]))
    else {
        return false;
    };
    if changed {
        unsafe {
            update_detail_lists();
            controls::set_state(lv, None, false, false);
            controls::set_state(lv, Some(row), true, true);
            send(lv, LVM_ENSUREVISIBLE, row, 0);
        }
    }
    changed
}

/// The Files tab's keys in the tree, as in Add New Torrent's list: Right and + open the
/// focused folder, Left and - close it, Left on a file or a closed folder goes to the folder
/// holding it.
unsafe fn files_key(lv: HWND, key: u16) {
    let Some(row) = (unsafe { controls::focused(lv) }) else { return };
    if with_app(|a| a.detail.files_tree()) != Some(true) {
        return;
    }
    match key {
        k if k == VK_RIGHT || k == VK_ADD => {
            files_folder(row, Some(true));
        }
        k if k == VK_LEFT || k == VK_SUBTRACT => {
            if files_folder(row, Some(false)) || k != VK_LEFT {
                return;
            }
            if let Some(Some(parent)) = with_app(|a| a.detail.file_parent_row(row)) {
                unsafe {
                    controls::set_state(lv, None, false, false);
                    controls::set_state(lv, Some(parent), true, true);
                    send(lv, LVM_ENSUREVISIBLE, parent, 0);
                }
            }
        }
        _ => {}
    }
}

/// Whether the keyboard focus is in the Files tab (its list or its filter), where Ctrl+F
/// goes to the filter and Ctrl+A selects files.
fn focus_in_files() -> bool {
    let focus = unsafe { GetFocus() };
    !focus.is_null()
        && with_app(|a| {
            a.show_details
                && a.page == Page::Files
                && (focus == a.pages[Page::Files.index()] || focus == a.files_filter)
        })
        .unwrap_or(false)
}

// ---- Torrent search (D41) ---------------------------------------------------------------
// The search box's drop-down picks what Enter does (`search::SearchMode`); the Search Results
// window and the Search Sources dialog (`crate::search`) reach the window through
// [`WindowSearch`]. A remote window searches from this computer with its own sources and adds
// what it finds to the remote server, as Add Torrent from URL does.

/// The search box's drop-down under its arrow: Filter torrents, each enabled source, All
/// sources, Manage Sources.
unsafe fn search_menu(hwnd: HWND) {
    unsafe {
        // locked (D69): no menu (its picks reach `on_command`, which refuses them anyway)
        if is_locked() {
            return;
        }
        let Some((arrow, entries)) =
            with_app(|a| (a.search_menu, search_ui::mode_menu(&load_sources(&a.prefs), &a.search_mode)))
        else {
            return;
        };
        let menu = CreatePopupMenu();
        for (i, e) in entries.iter().enumerate() {
            let flags = checked(e.checked) | grayed(!e.enabled) | MFT_RADIOCHECK;
            append_flags(menu, flags, cmd::SEARCH_MODE_BASE + i as u16, &e.text.replace('&', "&&"));
        }
        separator(menu);
        append(menu, cmd::SEARCH_MANAGE, tr!(SearchManage));
        let mut r: RECT = zeroed();
        GetWindowRect(arrow, &mut r);
        // under the box and its arrow, right-aligned with them
        TrackPopupMenu(
            menu,
            TPM_RIGHTALIGN | TPM_LEFTBUTTON | rtl(TPM_LAYOUTRTL),
            r.right,
            r.bottom,
            0,
            hwnd,
            null(),
        );
        DestroyMenu(menu);
    }
}

/// The drop-down's entry `i` was picked.
unsafe fn search_mode_picked(i: usize) {
    let mode = with_app(|a| search_ui::mode_menu(&load_sources(&a.prefs), &a.search_mode))
        .and_then(|m| m.into_iter().nth(i))
        .filter(|e| e.enabled)
        .map(|e| e.mode);
    if let Some(mode) = mode {
        unsafe { set_search_mode(mode) };
    }
}

/// Puts `mode` into effect: remembered, the box's hint, and the list filtered by the box only
/// in Filter mode.
unsafe fn set_search_mode(mode: SearchMode) {
    let Some(search) = with_app(|a| {
        let changed = a.search_mode != mode;
        a.search_mode = mode;
        if changed {
            a.search_mode.store(&mut a.prefs);
            if let Err(e) = a.prefs.save() {
                a.detail.push_log(format!("{} {}", now_hms(), tr!(LogPrefsNotSaved, error = e)));
            }
        }
        let cue = wide(&a.search_mode.cue(&load_sources(&a.prefs)));
        unsafe { send(a.search, EM_SETCUEBANNER, 0, cue.as_ptr() as LPARAM) };
        a.search
    }) else {
        return;
    };
    unsafe { InvalidateRect(search, null(), 1) };
    on_search();
}

/// The search sources changed (here or in a browser): the drop-down's choice still has to be
/// there, and the open windows fill their lists again.
unsafe fn search_sources_changed() {
    let Some((mode, windows)) = with_app(|a| {
        (a.search_mode.clone().resolve(&load_sources(&a.prefs)), [a.search_window, a.search_sources])
    }) else {
        return;
    };
    unsafe {
        set_search_mode(mode);
        for w in windows {
            if !w.is_null() {
                PostMessageW(w, search_ui::WM_SEARCH_SOURCES, 0, 0);
            }
        }
    }
}

/// Searches for `query` in the Search Results window, opening it if it is not open.
unsafe fn open_search(hwnd: HWND, query: &str, pick: search_ui::Pick) {
    let open = with_app(|a| a.search_window).unwrap_or(null_mut());
    if open.is_null() {
        search_ui::open(hwnd, Box::new(WindowSearch { main: hwnd }), query, pick);
    } else {
        search_ui::start_in(open, query, pick);
    }
}

/// The search windows' way into this window ([`search_ui::Host`]).
struct WindowSearch {
    main: HWND,
}

impl search_ui::Host for WindowSearch {
    fn sources(&mut self) -> Vec<SearchSource> {
        with_app(|a| load_sources(&a.prefs)).unwrap_or_default()
    }

    /// Into `rookparcel.ini` (the keys sealed) and, through the preferences' journal, into the
    /// Web UI this window serves.
    fn store_sources(&mut self, sources: &[SearchSource]) {
        with_app(|a| {
            store_sources(&mut a.prefs, sources);
            if let Err(e) = a.prefs.save() {
                a.detail.push_log(format!("{} {}", now_hms(), tr!(LogPrefsNotSaved, error = e)));
            }
            sync_web(a);
        });
        unsafe { search_sources_changed() };
    }

    fn proxy(&mut self) -> Option<FetchProxy> {
        with_app(|a| rss_proxy(a)).flatten()
    }

    /// As File > Add Torrent from URL adds: the Add dialog unless Preferences turned it off.
    fn add(&mut self, owner: HWND, d: Download, _name: &str) {
        let owner = if owner.is_null() { self.main } else { owner };
        match d {
            Download::Torrent(bytes) => add_torrent_file(owner, bytes),
            Download::Magnet(uri) => add_magnet(owner, &uri),
        }
    }

    fn set_results_window(&mut self, dlg: HWND) {
        with_app(|a| a.search_window = dlg);
    }

    fn set_sources_dialog(&mut self, dlg: HWND) {
        with_app(|a| a.search_sources = dlg);
    }

    /// The profile's own folder (a remote window's searches run here too) and the session's
    /// proxy, which the search helper is given for its own fetches.
    fn helper(&mut self) -> Option<(PathBuf, Option<rookparcel_frontend::search::helper::HelperProxy>)> {
        let proxy = with_app(|a| {
            rookparcel_frontend::search::helper::HelperProxy::from_settings(
                &Options::load(&a.prefs, &a.save_path).settings,
            )
        })
        .flatten();
        Some((base_data_dir(), proxy))
    }
}

/// File > Import: the client's torrents with their data, statistics and labels.
unsafe fn import_from(hwnd: HWND, client: import::Client) {
    let mut picked: Option<PathBuf> = None;
    let found = loop {
        match import::begin(client, picked.as_deref()) {
            import::Begin::Refuse(e) => return dialogs::error(hwnd, &e),
            import::Begin::PickFolder(title) => match unsafe { crate::create::pick_folder(hwnd, &title) } {
                Some(dir) => picked = Some(PathBuf::from(dir)),
                None => return,
            },
            import::Begin::Confirm(question, found) => {
                if !dialogs::ask(hwnd, &question) {
                    return;
                }
                break found;
            }
        }
    };
    let Some((done, handle)) = with_app(|a| {
        let known = known_keys(a);
        let done = import::finish(client, found, &mut a.prefs, |k| known.contains(k));
        let _ = a.prefs.save();
        (done, a.handle.clone())
    }) else {
        return;
    };
    for line in &done.log {
        log_line(line);
    }
    for p in done.add {
        handle.add_torrent(p);
    }
    dialogs::info(hwnd, &done.summary);
}

/// The torrents in the list by `InfoHashes::key_hex`, which an import leaves out.
fn known_keys(a: &App) -> HashSet<String> {
    a.list.ids().filter_map(|id| a.list.get(id)).map(|st| st.info_hashes.key_hex()).collect()
}

/// File > Export/Import > Export Backup... (D109): the engine writes every torrent's state, the
/// window its settings, then the zip is made on a thread of its own.
fn export_backup(hwnd: HWND) {
    let now = unix_now();
    let Some((secrets, path)) = crate::backup::export_dialog(hwnd, now) else { return };
    let done = crate::backup::export_run(
        hwnd,
        this_layout(),
        secrets,
        path,
        now,
        || {
            with_app(|a| a.handle.save_resume_data());
        },
        || {
            with_app(|a| {
                save_window_state(a);
                a.prefs.clone()
            })
        },
    );
    match done {
        Ok(text) => dialogs::info(hwnd, &text),
        Err(e) => dialogs::error(hwnd, &e),
    }
}

/// File > Export/Import > Import Backup... (D109): the wizard, then its torrents added as File >
/// Import adds them, a new profile made and started, or this profile replaced at a restart.
fn import_backup(hwnd: HWND) {
    let Some(known) = with_app(|a| known_keys(a)) else { return };
    let Some(crate::backup::Import { backup, target }) = crate::backup::import_wizard(hwnd, &known) else {
        return;
    };
    match target {
        Target::Add => {
            let Some((done, handle)) = with_app(|a| {
                let done = wizard::add(&backup, &mut a.prefs, |k| known.contains(k));
                save_prefs_now(a);
                (done, a.handle.clone())
            }) else {
                return;
            };
            for line in &done.log {
                log_line(line);
            }
            for p in done.add {
                handle.add_torrent(p);
            }
            dialogs::info(hwnd, &done.summary);
        }
        Target::NewProfile(name) => {
            let dir = profile::within(&app_root(), Some(&name));
            let layout = Layout::win32(dir, profile::current().portable_root.clone(), Some(name.clone()));
            match wizard::new_profile(&backup, &layout) {
                Ok(text) => {
                    dialogs::info(hwnd, &text);
                    start_profile(hwnd, Some(&name));
                }
                Err(e) => dialogs::error(hwnd, &e),
            }
        }
        Target::Replace => match wizard::replace(&backup, &this_layout(), unix_now()) {
            Ok(()) => {
                // quit as File > Exit does; `run` starts the new process once all is saved
                RESTART_AFTER_RESTORE.set(true);
                dialogs::close_pin_prompt();
                with_app(|a| a.quitting = true);
                unsafe { DestroyWindow(hwnd) };
            }
            Err(e) => dialogs::error(hwnd, &e),
        },
    }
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
        let key = ti.info_hashes().key_hex();
        if a.list.ids().any(|id| a.list.get(id).is_some_and(|s| s.info_hashes.key_hex() == key)) {
            let line = torrent_folders::loaded(ti.name(), &source, a.torrent_folders.autoload_delete);
            a.detail.push_log(format!("{} {}", now_hms(), tr!(LogAlreadyInList, line)));
            continue;
        }
        a.torrent_files.loading(&ti, source);
        let mut p = AddTorrentParams::new(TorrentSource::TorrentFile(bytes), a.save_path.clone());
        p.flags = TorrentFlags::DEFAULT;
        GuiOptions::load(&a.prefs, &a.save_path).apply_to_new(&mut p);
        a.scheduler.apply_to_new(&mut p);
        add_without_dialog(a, p);
    }
}

/// A torrent added without the Add New Torrent dialog (its setting off, the auto-load folder,
/// RSS): the files Preferences leave out are not downloaded (D74), a magnet's once its metadata
/// has arrived. Not for the dialog's adds, restored torrents, imports or a new torrent seeded.
fn add_without_dialog(a: &mut App, mut p: AddTorrentParams) {
    let gui = GuiOptions::load(&a.prefs, &a.save_path);
    a.excluded.add(&mut p, &gui, |h| a.list.has(h));
    // then the fake download check (D93): a fake `.torrent` is added held, a magnet waits in
    // upload mode for its file list; not in a window connected to a server (BACKLOG)
    if !crate::remote_ui::is_remote() {
        a.checks.on_add(&mut p, &gui, |h| a.list.has(h));
    }
    if a.excluded.save(&mut a.prefs) | a.checks.save(&mut a.prefs) {
        save_prefs_now(a);
    }
    add_to_session(a, p);
}

/// The fake download check's decisions (D93): the list's marks and the Logger's lines (`added`:
/// the name a torrent-added alert gave). True when the detail pane shows one of the torrents.
fn on_fake_outcomes(a: &mut App, outcomes: Vec<fake_hold::Outcome>, added: Option<&str>) -> bool {
    use fake_hold::Outcome;
    let mut shown = false;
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
        shown |= a.detail.id == Some(id);
    }
    shown
}

/// Hands a torrent to the engine; a `.torrent`'s copy is stored once it is added.
fn add_to_session(a: &mut App, p: AddTorrentParams) {
    a.torrent_files.adding(&a.torrent_folders, &p);
    a.handle.add_torrent(p);
}

/// Puts the scheduler's mode for this hour into effect. `applied`: the options just applied
/// (their settings go to the engine through the scheduler, even if the mode stays).
fn run_scheduler(a: &mut App, applied: Option<&Options>) {
    let now = unix_now();
    let offset = local_utc_offset(now);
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
        a.status_texts.clear();
    }
}

unsafe fn on_alerts(hwnd: HWND) {
    let _timing = bench::span("on_alerts");
    let mut errors: Vec<String> = Vec::new();
    let mut balloons: Vec<String> = Vec::new();
    // the transfer cap's (D108): they name no torrent, so a lock does not hold them back
    let mut cap_balloons: Vec<String> = Vec::new();
    let mut suspend = None;
    let mut magnet_ready = false;
    let mut adapters = false;
    let mut prefs_changed = false;
    let Some((lists_changed, removed_any, repaint_page, files_moved, lists_moved)) = with_app(|a| {
        // the alerts a dialog saved while it waited (fetch_trackers) come first
        let mut alerts = properties::take_alerts(&a.handle, &mut a.alerts);
        if let Some(w) = &a.web {
            w.on_alerts(&alerts);
        }
        let mut lists_changed = false;
        let mut removed_any = false;
        let generation = a.list.generation();
        let mut repaint_page = false;
        // a sorted Files tab whose rows move keeps its selection on the same files
        let mut files_moved: Option<(u64, FilesSelection)> = None;
        // and sorted Trackers and Peers tabs keep theirs on the same trackers and peers
        let mut lists_moved: Vec<ListSelection> = Vec::new();
        for alert in alerts.drain(..) {
            let label_of = |id| Some(a.list.extra(id).label.to_owned());
            if let Some((id, dir)) =
                a.move_completed.as_mut().and_then(|m| m.on_alert(&alert, &a.handle, label_of))
            {
                let name = a.list.get(id).map(|st| st.name.clone()).unwrap_or_default();
                a.detail.push_log(format!("{} {}", now_hms(), tr!(LogMovingCompleted, name, dir)));
                a.handle.post_torrent_updates();
            }
            for line in a.torrent_files.on_alert(&alert, &a.torrent_folders, &a.handle) {
                a.detail.push_log(format!("{} {line}", now_hms()));
            }
            // Export .torrent: the files asked for; a chosen file that could not be written
            // also says so in a box
            if let Some(done) = a.exports.on_alert(&alert) {
                a.detail.push_log(format!("{} {}", now_hms(), done.log_line()));
                if let (Err(error), true) = (&done.result, done.to_file) {
                    errors.push(export_error(&done.name, error));
                }
            }
            // magnets added without the dialog: their files once known (D74); the file list it
            // asks for reaches the detail pane only when that shows the torrent, as any other
            a.excluded.on_alert(&alert, &a.handle);
            // and the fake download check's (D93), which counts only the files D74 leaves in
            let seed_only = a.scheduler.mode() == Mode::SeedOnly;
            let (prefs, save_path) = (&a.prefs, &a.save_path);
            let outcomes =
                a.checks.on_alert(&alert, &a.handle, || GuiOptions::load(prefs, save_path), seed_only);
            if !outcomes.is_empty() {
                let added = match &alert {
                    Alert::TorrentAdded { name, .. } => Some(name.as_str()),
                    _ => None,
                };
                repaint_page |= on_fake_outcomes(a, outcomes, added);
            }
            if a.excluded.save(&mut a.prefs) | a.checks.save(&mut a.prefs) {
                save_prefs_now(a);
            }
            // A torrent's first status: the label the Add dialog or an import stored for it,
            // before Run Program reads it for %L (the same update starts the "added" program).
            if let Alert::StateUpdate(v) = &alert {
                for st in v.iter().filter(|st| !a.known.contains(&st.id)) {
                    if let Some(l) = a.prefs.get(&format!("torrent.{}.label", st.info_hashes.key_hex())) {
                        let l = l.to_owned();
                        a.list.set_label(st.id, &l);
                    }
                }
            }
            // Run Program (D67): it starts the programs itself and says so in the Logger; a
            // magnet's "added" program waits for its Add dialog's OK, and a torrent's for the
            // fake download check to let it go (D93: never, while it is held)
            let run_lines = match a.run_program.as_mut() {
                Some(r) => r.on_alert_held(
                    &alert,
                    |id| Some(a.list.extra(id).label.to_owned()),
                    |id| a.awaiting.holds(id) || a.checks.keeps_upload_mode(id),
                ),
                None => Vec::new(),
            };
            for line in run_lines {
                a.detail.push_log(format!("{} {line}", now_hms()));
            }
            magnet_ready |= a.awaiting.on_alert(&alert, &a.handle, &mut a.prefs);
            a.listen.on_alert(&alert);
            if restore_ended(&alert) {
                a.restoring_torrents = false;
            }
            // the adapters and the network status for Preferences, the status bar and the
            // General tab (D54)
            rookparcel_frontend::network::on_alert(&alert);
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
                            // First sight: restore what only the frontend knows.
                            let key = st.info_hashes.key_hex();
                            a.keys.insert(key.clone(), st.id);
                            if let Some(l) = a.prefs.get(&format!("torrent.{key}.label")) {
                                let l = l.to_owned();
                                a.list.set_label(st.id, &l);
                            }
                            // its tags (D76); a new or untidy name is written back
                            prefs_changed |= tags::on_first_sight(&mut a.list, &mut a.prefs, st.id, &key);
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
                    // the open Statistics window's figures
                    crate::statistics::update(&s);
                    a.detail.push_speed(s.download_rate, s.upload_rate);
                    repaint_page |= a.page == Page::Speed;
                }
                Alert::ResumeDataSaved => {
                    suspend = a.suspend_pending.take();
                    // an Export Backup waiting for it (D109) goes on
                    crate::backup::resume_saved();
                }
                Alert::TorrentAdded { id, info_hashes, ref name } => {
                    a.detail.push_log(format!("{} {}", now_hms(), tr!(LogAdded, name)));
                    if a.queue_top.remove(&info_hashes.key_hex()) {
                        a.handle.torrent(id).queue_position(QueueMove::Top);
                    }
                    a.handle.post_torrent_updates();
                    lists_changed = true;
                }
                Alert::AddTorrentFailed { ref name, ref error, .. } => {
                    a.detail.push_log(format!("{} {}", now_hms(), alert.message()));
                    errors.push(tr!(ErrAddTorrent, name, error));
                    lists_changed = true;
                }
                Alert::TorrentRemoved { id, info_hashes } => {
                    a.list.remove(id);
                    a.known.remove(&id);
                    a.downloading.remove(&id);
                    let key = info_hashes.key_hex();
                    a.keys.remove(&key);
                    a.prefs.remove(&format!("torrent.{key}.label"));
                    tags::forget_torrent(&mut a.prefs, &key);
                    a.prefs.remove(&format!("torrent.{key}.paused"));
                    SeedGoal::forget(&mut a.prefs, &key);
                    SeedGoal::store_override(&mut a.prefs, &key, None);
                    removed_any = true;
                }
                Alert::RemoteDisconnected { ref message } => {
                    a.detail.push_log(format!("{} {}", now_hms(), alert.message()));
                    let label = crate::remote_ui::get().map_or("", |r| r.label.as_str());
                    let title = wide(&tr!(TitleDisconnected, version = profile::version(), label));
                    // SAFETY: the main window is live while the app state is.
                    unsafe { SetWindowTextW(a.hwnd, title.as_ptr()) };
                    errors.push(tr!(ErrRemoteLost, label, message));
                }
                Alert::TorrentFinished { id } => {
                    let name = a.list.get(id).map(|st| st.name.clone()).unwrap_or_default();
                    a.detail.push_log(format!("{} {}", now_hms(), tr!(LogFinished, name)));
                    if a.downloading.remove(&id) {
                        balloons.push(name);
                    }
                    lists_changed = true;
                }
                Alert::StorageMoved { id, .. } | Alert::StorageMovedFailed { id, .. } => {
                    let name = a.list.get(id).map(|st| st.name.clone()).unwrap_or_default();
                    a.detail.push_log(format!("{} {name}: {}", now_hms(), alert.message()));
                    if let Alert::StorageMovedFailed { ref error, ref file, .. } = alert {
                        let mut text = tr!(ErrMoveFiles, name, error);
                        if !file.is_empty() {
                            text.push('\n');
                            text.push_str(file);
                        }
                        errors.push(text);
                    }
                    // the new save path (or the old one, after a failure) and the end of "Moving"
                    a.handle.post_torrent_updates();
                    lists_changed = true;
                }
                Alert::FileRenamed { id, .. } | Alert::FileRenameFailed { id, .. } => {
                    let name = a.list.get(id).map(|st| st.name.clone()).unwrap_or_default();
                    a.detail.push_log(format!("{} {name}: {}", now_hms(), alert.message()));
                    if a.detail.id == Some(id) {
                        a.handle.torrent(id).post_file_list();
                    }
                    lists_changed = true;
                }
                Alert::PeerInfo { id, peers } if a.detail.id == Some(id) => {
                    note_list_selection(a, Page::Peers, &mut lists_moved);
                    a.detail.set_peers(peers);
                    lists_changed = true;
                }
                Alert::TrackerList { id, trackers, sources } if a.detail.id == Some(id) => {
                    note_list_selection(a, Page::Trackers, &mut lists_moved);
                    a.detail.set_trackers(trackers, sources);
                    lists_changed = true;
                }
                Alert::FileList { id, files } if a.detail.id == Some(id) => {
                    if a.detail.file_sort().is_some() && files_moved.is_none() {
                        files_moved = Some((a.detail.file_order(), files_selection(a)));
                    }
                    a.detail.set_files(files);
                    lists_changed = true;
                }
                Alert::FileProgress { id, done } if a.detail.id == Some(id) => {
                    // only a sort by Done or % moves rows as the download goes on
                    let by_progress = a.detail.file_sort().is_some_and(|(col, _)| col == 2 || col == 3);
                    if by_progress && files_moved.is_none() {
                        files_moved = Some((a.detail.file_order(), files_selection(a)));
                    }
                    a.detail.set_file_done(done);
                    lists_changed = true;
                }
                Alert::PieceInfo { id, have, availability, downloading } if a.detail.id == Some(id) => {
                    a.detail.have = Some(have);
                    a.detail.availability = availability;
                    a.detail.partial = downloading;
                    repaint_page = true;
                    lists_changed = true;
                }
                // D84: the Files tab's piece bars; pieces that stand still redraw nothing
                Alert::PieceHave { id, have } if a.detail.id == Some(id) => {
                    lists_changed |= a.detail.set_have(have);
                }
                Alert::PeerInfo { .. }
                | Alert::TrackerList { .. }
                | Alert::FileList { .. }
                | Alert::FileProgress { .. }
                | Alert::PieceInfo { .. }
                | Alert::PieceHave { .. }
                | Alert::TorrentFile { .. } => {}
                // the mappers' step-by-step chatter (SOAP bodies included) stays out of the
                // logger; the mapped ports, failures and the external address still show
                Alert::PortmapLog { .. } => {}
                // kept by `network::on_alert`; an open Preferences lists them
                Alert::NetworkAdapters(_) => adapters = true,
                // the transfer cap's history (D108), for Preferences and the Speed tab
                Alert::UsageHistory(_) => repaint_page |= a.page == Page::Speed,
                // the transfer cap's notices (D108) in the user's language; the warning and the
                // stop in a balloon too
                Alert::TransferCap { event, used, limit } => {
                    let text = rookparcel_frontend::transfer_cap::alert_text(event, used, limit);
                    a.detail.push_log(format!("{} {text}", now_hms()));
                    if matches!(event, CapEvent::Warning | CapEvent::Reached) {
                        cap_balloons.push(text);
                    }
                    lists_changed = true;
                }
                // Failed announces and scrapes are on the Trackers tab: public trackers that do
                // not answer are common, and the engine logs a line of its own when a private
                // torrent has no tracker left (`Torrent::trackers_went_silent`).
                Alert::TrackerError { .. } | Alert::ScrapeFailed { .. } => {}
                // "received N peers" after every announce, for every torrent and tracker: the
                // Trackers tab has the numbers
                Alert::TrackerReply { .. } | Alert::DhtReply { .. } => {}
                // issue #42: the IP filter's blocks, once per address per period
                other if ip_filter_log::blocked_ip(&other).is_some() => {
                    let ip = ip_filter_log::blocked_ip(&other).unwrap();
                    for line in a.block_log.on_blocked(ip, std::time::Instant::now()) {
                        a.detail.push_log(format!("{} {line}", now_hms()));
                        lists_changed = true;
                    }
                }
                other => {
                    let name = other.torrent().and_then(|id| a.list.get(id)).map(|st| st.name.clone());
                    let line = match name {
                        Some(n) => format!("{} {n}: {}", now_hms(), other.message()),
                        None => format!("{} {}", now_hms(), other.message()),
                    };
                    a.detail.push_log(line);
                    lists_changed = true;
                }
            }
        }
        a.alerts = alerts;
        sync_web(a);
        // The General tab shows the selected torrent's status.
        repaint_page |= a.list.generation() != generation;
        let files_moved =
            files_moved.filter(|(order, _)| a.detail.file_order() != *order).map(|(_, sel)| sel);
        (lists_changed, removed_any, repaint_page, files_moved, lists_moved)
    }) else {
        return;
    };
    unsafe {
        refresh_list();
        update_tree();
        update_status_bar();
        if adapters {
            crate::preferences::adapters_changed();
        }
        if lists_changed || removed_any {
            update_detail_lists();
        }
        if let Some(sel) = files_moved {
            reselect_files(&sel, false);
        }
        for sel in &lists_moved {
            reselect_list(sel, false);
        }
        if repaint_page {
            invalidate_page();
        }
        if removed_any {
            selection_changed();
        }
        if removed_any || prefs_changed {
            with_app(|a| {
                let _ = a.prefs.save();
            });
        }
        // locked (D69): no balloon names a torrent, and the error boxes wait for the PIN
        let locked = is_locked();
        let balloons_on = with_app(|a| a.prefs.get_bool("ui.balloons", true)) == Some(true);
        if locked || !balloons_on {
            balloons.clear();
        }
        for name in balloons {
            tray::balloon(hwnd, tr!(BalloonComplete), &name);
        }
        if balloons_on {
            for text in cap_balloons {
                tray::balloon(hwnd, tr!(PageTransferCap), &text);
            }
        }
        for e in errors {
            show_or_hold(hwnd, Popup::Error(e));
        }
        if magnet_ready {
            // posted: the dialog's message loop must not run inside this alert batch (and it
            // waits there while locked)
            PostMessageW(hwnd, WM_APP_MAGNET, 0, 0);
        }
        bench::after_alerts();
        // Auto Shutdown's Standby / Hibernate; returns once the computer is awake again
        if let Some(Err(e)) = suspend.map(shutdown::perform) {
            log_line(&tr!(LogShutdown, what = e.replace('\n', " ")));
            show_or_hold(hwnd, Popup::Error(e));
        }
    }
}

/// The main window's title: with "Show current speed in the title bar" µTorrent's
/// `D:… U:… - Rookparcel …`, else the name; set when it changes. A remote window's title names
/// its server (or says it is disconnected) and is left as it is.
fn sync_title(a: &mut App) {
    if crate::remote_ui::is_remote() {
        return;
    }
    let title = if a.title_speed {
        fmt::title_speed(a.stats.download_rate, a.stats.upload_rate, &profile::name_build())
    } else {
        profile::name_build()
    };
    if title != a.title {
        let w = wide(&title);
        // SAFETY: the main window is live while the app state is.
        unsafe { SetWindowTextW(a.hwnd, w.as_ptr()) };
        a.title = title;
    }
}

/// Whether `alert` ends the start's restore: the torrents are back, or the session store did not
/// open (the engine's `Log` for that, `engine::start`), when none come.
fn restore_ended(alert: &Alert) -> bool {
    match alert {
        Alert::TorrentsRestored { .. } => true,
        Alert::Log { id: None, message } => message.starts_with("cannot open the session store"),
        _ => false,
    }
}

unsafe fn update_status_bar() {
    let Some((status, hwnd, parts, tip, changed, net_icon, first, general_stale)) = with_app(|a| {
        let s = &a.stats;
        let has = s.has_incoming_connections;
        let net_icon = (a.net_shown != Some(has)).then(|| {
            a.net_shown = Some(has);
            a.net_icons[has as usize]
        });
        let net = match a.listen.text() {
            Some(t) => t,
            None if s.has_incoming_connections => tr!(NetOk).to_owned(),
            None => tr!(NetNoIncoming).to_owned(),
        };
        let shutdown = a.auto_shutdown.text();
        let net = status::net_part(net, [a.scheduler.status_text(), shutdown.as_deref()]);
        // "Waiting for the network" while "Use only this network" finds none (D54)
        let net = rookparcel_frontend::network::with_status(s, net);
        let net = if a.restoring_torrents { format!("{} | {net}", tr!(BarRestoring)) } else { net };
        let net_tip = status::net_tip(rookparcel_frontend::network::tooltip(s), shutdown.as_deref());
        // the General tab's last line shows the same address (D54): repaint it when it moves
        let general_stale = net_tip != a.net_tip && a.show_details && a.page == Page::General;
        a.net_tip = net_tip;
        let caps = [true, false]
            .map(|download| limits::in_force(&a.prefs, &a.schedule, a.scheduler.mode(), download));
        let [down, up] = status::bar_rates(s, caps);
        let parts = [net, tr!(BarDht, count = s.dht_nodes), down, up];
        let tip = tr!(
            TrayTip,
            version = profile::version(),
            down = fmt::speed_always(s.download_rate),
            up = fmt::speed_always(s.upload_rate)
        );
        let changed = tip != a.tray_tip;
        if changed {
            a.tray_tip = tip.clone();
        }
        sync_title(a);
        let parts: Vec<(usize, String)> =
            parts.into_iter().enumerate().filter(|(i, p)| a.status_texts.get(*i) != Some(p)).collect();
        for (i, p) in &parts {
            if a.status_texts.len() <= *i {
                a.status_texts.resize(*i + 1, String::new());
            }
            a.status_texts[*i] = p.clone();
        }
        // the update notice, when there is one, is the first part
        let first = usize::from(a.updates.notice().is_some());
        (a.status, a.hwnd, parts, tip, changed, net_icon, first, general_stale)
    }) else {
        return;
    };
    if general_stale {
        invalidate_page();
    }
    unsafe {
        if let Some(icon) = net_icon {
            send(status, SB_SETICON, first, icon as LPARAM);
        }
        for (i, text) in &parts {
            let w = wide(text);
            send(status, SB_SETTEXTW, first + *i, w.as_ptr() as LPARAM);
        }
        place_net_tip(status, first);
        place_limit_tips(status, first);
    }
    if changed {
        tray::set_tip(hwnd, &tip);
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_TIMER if wparam == TIMER_OPEN => {
                let pending = with_app(|a| {
                    if a.lock.asking_reset || (IsWindowEnabled(hwnd) == 0 && !ui_lock::is_locked(&a.prefs)) {
                        return None;
                    }
                    Some(std::mem::take(&mut a.opening))
                });
                if let Some(Some(sources)) = pending {
                    KillTimer(hwnd, TIMER_OPEN);
                    add_sources(hwnd, &sources);
                    if with_app(|a| a.whats_new_held.is_some()) == Some(true) {
                        PostMessageW(hwnd, WM_APP_WHATS_NEW, 0, 0);
                    }
                }
                0
            }
            WM_TIMER if wparam == TIMER_REFRESH => {
                on_timer();
                0
            }
            WM_TIMER if wparam == bench::TIMER_BENCH => {
                bench::on_timer(hwnd);
                0
            }
            WM_APP_ALERTS => {
                on_alerts(hwnd);
                0
            }
            WM_APP_TRAY => {
                match lparam as u32 {
                    WM_LBUTTONUP | WM_LBUTTONDBLCLK => toggle_window(hwnd),
                    WM_RBUTTONUP => tray_menu(hwnd),
                    _ => {}
                }
                0
            }
            WM_APP_URL => {
                // a number naming the result (anyone can post this message)
                if let Some(r) = crate::posted::take::<UrlResult>(msg, lparam) {
                    show_or_hold(hwnd, Popup::Url(r));
                }
                0
            }
            WM_APP_UNLOCK => {
                request_unlock(hwnd);
                0
            }
            WM_APP_RESET_LOCK => {
                if let Some(by) = ResetBy::from_code(wparam as u32) {
                    reset_lock(hwnd, by);
                }
                0
            }
            WM_APP_COUNTDOWN => {
                auto_shutdown_countdown(hwnd, wparam as u32);
                0
            }
            WM_APP_ARGS => {
                // a forwarded reset is being asked (D69): the arguments wait for its answer
                let wait = with_app(|a| {
                    a.lock.deferred_args |= a.lock.asking_reset;
                    a.lock.asking_reset
                });
                if wait == Some(true) {
                    return 0;
                }
                let args = take_forwarded_args();
                if args.is_empty() && is_locked() {
                    // a start without torrents shows the window: here, the PIN prompt
                    request_unlock(hwnd);
                } else {
                    external_sources(hwnd, &args, wparam);
                }
                0
            }
            WM_APP_RSS => {
                rss_collect();
                0
            }
            // Options > Columns opening: the columns as they are now
            WM_INITMENUPOPUP if AUTO_MENU.with(|m| m.get()) == wparam as HMENU => {
                if let Some((mode, text)) =
                    with_app(|a| (a.auto_shutdown.mode(), a.auto_shutdown.torrent_text()))
                {
                    show_torrent_shutdown(wparam as HMENU, text.as_deref());
                    check_auto_shutdown(wparam as HMENU, mode);
                }
                0
            }
            WM_INITMENUPOPUP if COLUMNS_MENU.with(|m| m.get()) == wparam as HMENU => {
                if let Some(cols) = with_app(|a| {
                    sync_columns(a);
                    a.columns.clone()
                }) {
                    fill_column_menu(wparam as HMENU, &cols);
                }
                0
            }
            // File > Profiles opening: the profiles as they are now
            WM_INITMENUPOPUP if PROFILES.with(|p| p.borrow().0) == wparam as HMENU => {
                fill_profiles(wparam as HMENU);
                icons::menu_icons(wparam as HMENU, GetDpiForWindow(hwnd), &command_icon);
                0
            }
            WM_APP_MAGNET => {
                show_or_hold(hwnd, Popup::Magnet);
                0
            }
            WM_APP_UPDATE => {
                if let Some(r) = crate::posted::take::<Result<Manifest, String>>(msg, lparam) {
                    update_done(hwnd, r);
                }
                0
            }
            WM_APP_WEBUI => {
                match wparam {
                    webui_host::POST_CHANGES => on_web_changes(),
                    webui_host::POST_RSS => on_web_rss(),
                    // a browser's shutdown request: as File > Exit; anything else (another
                    // program can post this message) does nothing
                    webui_host::POST_SHUTDOWN if with_app(|a| a.web_host.take_shutdown()) == Some(true) => {
                        with_app(|a| a.quitting = true);
                        DestroyWindow(hwnd);
                    }
                    _ => {}
                }
                0
            }
            WM_SETCURSOR if over_update_notice(wparam as HWND) => {
                SetCursor(LoadCursorW(null_mut(), IDC_HAND));
                1
            }
            WM_COMMAND if crate::util::loword(wparam) as usize == IDC_SEARCH => {
                if crate::util::hiword(wparam) as u32 == EN_CHANGE {
                    on_search();
                }
                0
            }
            // the Files filter's count sits on the tab's body: white with visual styles, the
            // dialog colour without (dark: the window colour, D64)
            WM_CTLCOLORSTATIC if with_app(|a| a.files_count == lparam as HWND) == Some(true) => {
                if crate::theme::is_dark() {
                    let s = crate::theme::sys();
                    SetBkColor(wparam as HDC, s.window);
                    SetTextColor(wparam as HDC, s.window_text);
                    return crate::theme::brush(crate::theme::Brush::Window) as LRESULT;
                }
                let color = if IsAppThemed() != 0 { COLOR_WINDOW } else { COLOR_BTNFACE };
                SetBkColor(wparam as HDC, GetSysColor(color));
                SetTextColor(wparam as HDC, GetSysColor(COLOR_WINDOWTEXT));
                GetSysColorBrush(color) as LRESULT
            }
            // the search box and the Files filter in dark (D64)
            WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC | WM_CTLCOLORBTN if crate::theme::is_dark() => {
                crate::theme::ctl_color(msg, wparam, lparam).unwrap_or(0)
            }
            // the splitter gaps and the client area behind the controls (D64; light keeps the
            // class brush)
            WM_ERASEBKGND if crate::theme::is_dark() => {
                let mut rc: RECT = zeroed();
                GetClientRect(hwnd, &mut rc);
                FillRect(wparam as HDC, &rc, crate::theme::brush(crate::theme::Brush::Face));
                1
            }
            WM_COMMAND if crate::util::loword(wparam) as usize == IDC_FILES_CLEAR => {
                // empties the box (its EN_CHANGE lists every file again) and leaves the
                // keyboard there
                if let Some(filter) = with_app(|a| a.files_filter) {
                    SetWindowTextW(filter, w!(""));
                    SetFocus(filter);
                }
                0
            }
            WM_COMMAND if crate::util::loword(wparam) as usize == IDC_DETAIL_VIEW => {
                if crate::util::hiword(wparam) as u32 == BN_CLICKED {
                    detail_view_menu(hwnd);
                }
                0
            }
            WM_COMMAND if crate::util::loword(wparam) as usize == IDC_FILES_FILTER => {
                if crate::util::hiword(wparam) as u32 == EN_CHANGE {
                    on_files_filter();
                }
                0
            }
            WM_COMMAND => {
                on_command(hwnd, crate::util::loword(wparam));
                0
            }
            WM_NOTIFY => on_notify(hwnd, lparam as *const NMHDR),
            // the highlighted menu item's help in the status bar (D55)
            WM_MENUSELECT => {
                if let Some(status) = with_app(|a| a.status) {
                    if global_limit_submenu(wparam, lparam as HMENU) {
                        // the tray's Set Download/Upload Limit: the help of the torrent menu's
                        // items of that name (each selected torrent's limit) would mislead
                        crate::help::menu_select_none(status);
                    } else {
                        crate::help::menu_select(status, wparam, lparam);
                    }
                }
                0
            }
            WM_CONTEXTMENU => {
                on_context_menu(hwnd, wparam as HWND, lparam);
                0
            }
            WM_SIZE => {
                if wparam as u32 == SIZE_MINIMIZED {
                    if with_app(|a| a.prefs.get_bool("ui.minimize_to_tray", false)) == Some(true) {
                        hide_to_tray(hwnd);
                    }
                } else {
                    resize(hwnd);
                    // restored from the taskbar
                    if IsWindowVisible(hwnd) != 0 {
                        post_held_update(hwnd);
                    }
                }
                0
            }
            WM_GETMINMAXINFO => {
                let mmi = &mut *(lparam as *mut MINMAXINFO);
                let dpi = GetDpiForWindow(hwnd);
                mmi.ptMinTrackSize = POINT { x: scale(420, dpi), y: scale(300, dpi) };
                0
            }
            crate::theme::WM_APP_THEME => {
                apply_theme(hwnd);
                0
            }
            WM_APP_ICONS => {
                apply_icons(hwnd);
                0
            }
            WM_APP_HELD_UPDATE => {
                if let Some(v) = with_app(|a| a.update_held.take()).flatten() {
                    show_or_hold(hwnd, Popup::Update(v));
                }
                0
            }
            // a modal window closed: What's New, held behind it, comes now
            windows_sys::Win32::UI::WindowsAndMessaging::WM_ENABLE if wparam != 0 => {
                if with_app(|a| a.whats_new_held.is_some()) == Some(true) {
                    PostMessageW(hwnd, WM_APP_WHATS_NEW, 0, 0);
                }
                0
            }
            WM_APP_WHATS_NEW => {
                // locked: kept until the PIN shows the window (`show_window`)
                // nor over a modal window (Add Torrent, Preferences): asked again once the window
                // is enabled (`WM_ENABLE`)
                let shown = IsWindowVisible(hwnd) != 0
                    && IsIconic(hwnd) == 0
                    && IsWindowEnabled(hwnd) != 0
                    && !is_locked();
                if shown {
                    // a local window reads its settings again: a browser of its Web UI may have
                    // answered meanwhile (`on_web_changes`)
                    let held = with_app(|a| {
                        if !a.opening.is_empty() {
                            return None;
                        }
                        let held = a.whats_new_held.take()?;
                        Some(if crate::remote_ui::is_remote() { held } else { whats_new::seen(&a.prefs) })
                    });
                    if let Some(seen) = held.flatten() {
                        show_whats_new(hwnd, Some(&seen));
                    }
                }
                0
            }
            // the menu bar in dark (D64): Windows asks the window to paint it
            crate::theme::WM_UAHDRAWMENU | crate::theme::WM_UAHDRAWMENUITEM if crate::theme::is_dark() => {
                match crate::theme::menu_bar_message(hwnd, msg, lparam) {
                    Some(r) => r,
                    None => DefWindowProcW(hwnd, msg, wparam, lparam),
                }
            }
            WM_NCPAINT | WM_NCACTIVATE if crate::theme::is_dark() => {
                let r = DefWindowProcW(hwnd, msg, wparam, lparam);
                crate::theme::menu_bar_line(hwnd);
                r
            }
            // Windows' "Choose your mode" or High Contrast may have changed (D64)
            WM_SETTINGCHANGE | WM_THEMECHANGED | WM_SYSCOLORCHANGE => {
                if crate::theme::system_changed() {
                    apply_theme(hwnd);
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_DPICHANGED => {
                let r = &*(lparam as *const RECT);
                apply_dpi(hwnd, crate::util::hiword(wparam) as u32);
                SetWindowPos(
                    hwnd,
                    null_mut(),
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                0
            }
            WM_SETCURSOR if wparam as HWND == hwnd && (lparam as u32 & 0xffff) == HTCLIENT => {
                let mut p: POINT = zeroed();
                GetCursorPos(&mut p);
                windows_sys::Win32::Graphics::Gdi::ScreenToClient(hwnd, &mut p);
                match split_at(p.x, p.y) {
                    Some(Split::Tree) => {
                        SetCursor(LoadCursorW(null_mut(), IDC_SIZEWE));
                        1
                    }
                    Some(Split::Details) => {
                        SetCursor(LoadCursorW(null_mut(), IDC_SIZENS));
                        1
                    }
                    None => DefWindowProcW(hwnd, msg, wparam, lparam),
                }
            }
            WM_LBUTTONDOWN => {
                let (x, y) = point_from_lparam(lparam);
                if let Some(s) = split_at(x, y) {
                    with_app(|a| a.drag = Some(s));
                    SetCapture(hwnd);
                }
                0
            }
            WM_MOUSEMOVE => {
                let (x, y) = point_from_lparam(lparam);
                let moved = with_app(|a| {
                    let Some(drag) = a.drag else { return false };
                    let mut rc: RECT = zeroed();
                    GetClientRect(hwnd, &mut rc);
                    match drag {
                        Split::Tree => a.tree_w = unscale(x, a.dpi).max(40),
                        Split::Details => {
                            let mut st: RECT = zeroed();
                            if a.show_status {
                                GetWindowRect(a.status, &mut st);
                            }
                            let bottom = rc.bottom - (st.bottom - st.top);
                            a.detail_h = unscale(bottom - y, a.dpi).max(40);
                        }
                    }
                    true
                });
                if moved == Some(true) {
                    resize(hwnd);
                }
                0
            }
            WM_LBUTTONUP => {
                if with_app(|a| a.drag.take().is_some()) == Some(true) {
                    ReleaseCapture();
                }
                0
            }
            WM_DROPFILES => {
                let drop = wparam as HDROP;
                let n = DragQueryFileW(drop, u32::MAX, null_mut(), 0);
                let mut files = Vec::new();
                for i in 0..n {
                    let len = DragQueryFileW(drop, i, null_mut(), 0);
                    let mut buf = vec![0u16; len as usize + 1];
                    DragQueryFileW(drop, i, buf.as_mut_ptr(), buf.len() as u32);
                    files.push(crate::util::from_wide(&buf));
                }
                DragFinish(drop);
                add_sources(hwnd, &files);
                0
            }
            WM_COPYDATA => {
                if lparam == 0 {
                    return 0;
                }
                let cds = &*(lparam as *const COPYDATASTRUCT);
                // a second start's reset of the lock PIN, before its arguments (D69): asked
                // once this message has returned
                if let Some(by) = lock::copydata_reset(cds) {
                    PostMessageW(hwnd, WM_APP_RESET_LOCK, by.code() as usize, 0);
                    return 1;
                }
                let Some(args) = copydata_args(cds) else { return 0 };
                // µTorrent's "Activate the program window"; without it only the Add New
                // Torrent dialog comes up. A start without torrents always shows the window.
                // Locked, the PIN prompt comes with `WM_APP_ARGS` instead.
                let activate = args.is_empty()
                    || with_app(|a| GuiOptions::load(&a.prefs, &a.save_path).activate_on_add).unwrap_or(true);
                // The sender waits for this message to return: the Add New Torrent dialog must
                // not run inside it. A closing window does not take them.
                let taken = take_forwarded(hwnd, args);
                if taken != 0 && activate && !is_locked() {
                    show_window(hwnd);
                }
                taken
            }
            WM_CLOSE => {
                let to_tray = with_app(|a| !a.quitting && a.prefs.get_bool("ui.close_to_tray", true));
                if to_tray == Some(true) {
                    hide_to_tray(hwnd);
                } else {
                    DestroyWindow(hwnd);
                }
                0
            }
            WM_QUERYENDSESSION => {
                // Windows may end the session: name what the wait at WM_ENDSESSION is for.
                // Windows waits only for a visible window, so that wait shows the closing one.
                if with_app(|_| ()).is_some() {
                    ShutdownBlockReasonCreate(hwnd, wide(tr!(EndSessionSaving)).as_ptr());
                }
                1
            }
            WM_ENDSESSION => {
                if wparam != 0 {
                    // The process may be ended as soon as this returns: save everything now,
                    // behind the closing window, which holds Windows up while it is shown.
                    close_session(hwnd, true);
                    ShutdownBlockReasonDestroy(hwnd);
                    DestroyWindow(hwnd);
                } else {
                    ShutdownBlockReasonDestroy(hwnd);
                }
                0
            }
            WM_DESTROY => {
                on_destroy(hwnd);
                0
            }
            m if m != 0 && Some(m) == with_app(|a| a.taskbar_created) => {
                // Explorer restarted: the tray icon is gone.
                if let Some((icon, tip)) = with_app(|a| (a.icon_small, a.tray_tip.clone())) {
                    let tip = if tip.is_empty() { profile::name_build() } else { tip };
                    tray::add(hwnd, icon, WM_APP_TRAY, &tip);
                }
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

fn split_at(x: i32, y: i32) -> Option<Split> {
    with_app(|a| {
        let inside = |r: &RECT| x >= r.left && x < r.right && y >= r.top && y < r.bottom;
        if a.show_tree && inside(&a.split_tree) {
            Some(Split::Tree)
        } else if a.show_details && inside(&a.split_details) {
            Some(Split::Details)
        } else {
            None
        }
    })
    .flatten()
}

unsafe fn on_destroy(hwnd: HWND) {
    unsafe {
        ShowWindow(hwnd, SW_HIDE);
        tray::remove(hwnd);
        // the search helper (D51) never outlives the window
        rookparcel_frontend::search::helper::shutdown();
        close_session(hwnd, false);
        RemovePropW(hwnd, EXITING_PROP);
        PostQuitMessage(0);
    }
}

/// The window's settings (its layout, columns, panes) into the preferences, saved with the RSS
/// feeds: at exit, and before Export Backup reads them (D109).
fn save_window_state(a: &mut App) {
    sync_columns(a);
    save_files_order(a);
    // SAFETY: the main window of this thread, as at exit
    unsafe { save_placement(a) };
    let cols = a.columns.clone();
    a.prefs.set_columns(&cols);
    a.prefs.set_sort(a.list.sort());
    a.prefs.set("ui.tree_width", a.tree_w);
    a.prefs.set("ui.detail_height", a.detail_h);
    a.prefs.set_bool("ui.toolbar", a.show_toolbar);
    a.prefs.set_bool("ui.details", a.show_details);
    a.prefs.set_bool("ui.status", a.show_status);
    a.prefs.set_bool("ui.tree", a.show_tree);
    a.prefs.set("ui.tab", a.page.key());
    if let Err(e) = a.prefs.save() {
        eprintln!("cannot save preferences: {e}");
    }
    if let Err(e) = rss_lock(&a.rss).d.save(&rss_file()) {
        eprintln!("cannot save {}: {e}", rss_file().display());
    }
}

/// Saves the window's settings and stops the engine, which saves the resume data; returns when
/// it is done, or once Quit Now has got it past saving (D47, the closing window: once a step
/// takes a second, or at once for a Windows sign-out, `end_session`). Once: later calls find no app.
unsafe fn close_session(hwnd: HWND, end_session: bool) {
    unsafe {
        SetPropW(hwnd, EXITING_PROP, std::ptr::without_provenance_mut(1));
        KillTimer(hwnd, TIMER_OPEN);
        KillTimer(hwnd, TIMER_REFRESH);
        with_app(save_window_state);
        // Stopping the session saves resume data; take it out of the RefCell first so nothing
        // is borrowed while the closing window runs its message loop.
        let app = APP.with(|a| a.borrow_mut().take());
        if let Some(mut app) = app {
            // the Web UI first: its threads hold a handle of the session
            if let Some(w) = app.web.take() {
                w.stop();
            }
            app.handle.clear_alert_notify();
            if let Some(s) = app.session.take() {
                closing::wait(s.begin_shutdown(), end_session);
            }
            DeleteObject(app.font);
            DeleteObject(app.bold);
            ImageList_Destroy(app.images.0);
            ImageList_Destroy(app.images.1);
            ImageList_Destroy(app.states.0);
            ImageList_Destroy(app.nav_images);
            ImageList_Destroy(app.flags);
            for icon in [app.icon_big, app.icon_small].into_iter().chain(app.net_icons) {
                DestroyIcon(icon);
            }
        }
    }
}

/// Shows the main window; while locked, asks for the PIN first (posted, as this may run inside
/// a message another program waits for).
unsafe fn show_window(hwnd: HWND) {
    unsafe {
        if is_locked() {
            PostMessageW(hwnd, WM_APP_UNLOCK, 0, 0);
            return;
        }
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        } else {
            ShowWindow(hwnd, SW_SHOW);
        }
        let others = with_app(|a| std::mem::take(&mut a.tray_hidden)).unwrap_or_default();
        crate::lock::restore_windows(&others);
        SetForegroundWindow(hwnd);
        post_held_update(hwnd);
    }
}

/// The box about a newer version held while the window was away comes once it is shown, and
/// What's New (D105) too.
unsafe fn post_held_update(hwnd: HWND) {
    if with_app(|a| a.update_held.is_some()) == Some(true) {
        unsafe { PostMessageW(hwnd, WM_APP_HELD_UPDATE, 0, 0) };
    }
    if with_app(|a| a.whats_new_held.is_some()) == Some(true) {
        unsafe { PostMessageW(hwnd, WM_APP_WHATS_NEW, 0, 0) };
    }
}

/// The main window goes to the tray, and our other windows shown beside it (Statistics,
/// Search Results: a hidden window's own windows stay on the screen) go too, to come back with
/// it ([`show_window`]). Minimized to the tray, those it owns are already hidden by Windows,
/// which shows them again when it is restored.
unsafe fn hide_to_tray(hwnd: HWND) {
    unsafe {
        let others = crate::lock::hide_windows(&[hwnd]);
        ShowWindow(hwnd, SW_HIDE);
        with_app(|a| a.tray_hidden.extend(others));
    }
}

unsafe fn toggle_window(hwnd: HWND) {
    unsafe {
        if is_locked() {
            // hidden by the lock (or a prompt to bring forward)
            show_window(hwnd);
        } else if IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 {
            hide_to_tray(hwnd);
        } else {
            show_window(hwnd);
        }
    }
}

// ---- The windows' lock (D69): `lock.rs` has the state, `ui_lock` the PIN, `dialogs::pin`
// the dialog

/// Saves the preferences at once (a lock or a PIN must survive a crash); a failure goes to the
/// Logger.
fn save_prefs_now(a: &mut App) {
    if let Err(e) = a.prefs.save() {
        a.detail.push_log(format!("{} {}", now_hms(), tr!(LogPrefsNotSaved, error = e)));
    }
}

/// The PIN dialog for `form`, modal on `owner` (the main window, or Preferences for the UI Lock
/// page's buttons and switch): Set, Change or Remove PIN, Set before the first lock, or turning
/// the lock off (D71). True when its OK went through (saved). The menu follows on `hwnd`.
unsafe fn pin_dialog(hwnd: HWND, owner: HWND, form: Form) -> bool {
    let mut submit = |current: &str, new: &str, repeat: &str| {
        with_app(|a| {
            let now = std::time::Instant::now();
            let r = ui_lock::submit(form, &mut a.prefs, &mut a.lock.guard, current, new, repeat, now);
            if r.is_ok() {
                save_prefs_now(a);
            }
            r
        })
    };
    // modal; nothing is borrowed across it
    let done = dialogs::pin(owner, form, &mut submit);
    unsafe { update_menu(hwnd) };
    done
}

/// Preferences > Advanced > UI Lock (D71): `None` reads the lock's state, `Some` does one of the
/// page's actions (a PIN dialog modal on the Preferences dialog `owner`, or the switch), saved
/// at once; either way the state afterwards.
unsafe fn ui_lock_page(hwnd: HWND, owner: HWND, act: Option<crate::preferences::LockAct>) -> ui_lock::State {
    use crate::preferences::LockAct;
    let state = || with_app(|a| ui_lock::State::of(&a.prefs)).unwrap_or(ui_lock::State::Off);
    match act {
        None => {}
        // the page greys what its state does not allow; a stray click does nothing
        Some(LockAct::Pin(form)) => {
            if state().allows(form) {
                unsafe { pin_dialog(hwnd, owner, form) };
            }
        }
        // off with a PIN asks for it first; without one, or on, at once
        Some(LockAct::Enable(on)) => {
            if !on && state() == ui_lock::State::Pin {
                unsafe { pin_dialog(hwnd, owner, Form::Off) };
            } else {
                with_app(|a| {
                    ui_lock::set_enabled(&mut a.prefs, on);
                    save_prefs_now(a);
                });
                unsafe { update_menu(hwnd) };
            }
        }
    }
    state()
}

/// File > Lock Rookparcel, Ctrl+L, the tray's Lock: without a PIN, Set PIN first; nothing while
/// the lock is off (D71: the shortcut, a posted command).
unsafe fn lock_command(hwnd: HWND) {
    let Some((on, has_pin)) = with_app(|a| (ui_lock::enabled(&a.prefs), ui_lock::has_pin(&a.prefs))) else {
        return;
    };
    if !on {
        return;
    }
    if !has_pin && !unsafe { pin_dialog(hwnd, hwnd, Form::Set) } {
        return;
    }
    unsafe { lock_now() };
}

/// Locks: `ui.locked` saved at once, every visible window of the GUI hidden and remembered (the
/// Auto Shutdown countdown, which names no torrent, stays).
unsafe fn lock_now() {
    let locked = with_app(|a| {
        let locked = ui_lock::lock(&mut a.prefs);
        if locked {
            save_prefs_now(a);
        }
        locked
    });
    if locked != Some(true) {
        return;
    }
    unsafe {
        // an open menu (the menu bar's, a context menu) closes
        EndMenu();
        let hidden = lock::hide_windows(&[crate::shutdown::window()]);
        with_app(|a| a.lock.hidden = hidden);
    }
}

/// Asks for the PIN to show Rookparcel again: the prompt, without an owner (a hidden dialog
/// may have disabled the main window) and in front; an open prompt only comes forward. OK
/// with the PIN unlocks; Cancel leaves Rookparcel locked in the tray and drops the sources
/// that were waiting. Exit chosen from the tray meanwhile closes the prompt and the app.
unsafe fn request_unlock(hwnd: HWND) {
    unsafe {
        let open = dialogs::pin_prompt();
        if !open.is_null() {
            SetForegroundWindow(open);
            return;
        }
        if !is_locked() {
            return;
        }
        let mut submit = |current: &str, new: &str, repeat: &str| {
            with_app(|a| {
                let now = std::time::Instant::now();
                let r =
                    ui_lock::submit(Form::Unlock, &mut a.prefs, &mut a.lock.guard, current, new, repeat, now);
                if r.is_ok() {
                    save_prefs_now(a);
                }
                r
            })
        };
        // modal; nothing is borrowed across it
        if dialogs::pin(null_mut(), Form::Unlock, &mut submit) {
            unlocked(hwnd);
        } else {
            with_app(|a| {
                if ui_lock::is_locked(&a.prefs) {
                    a.lock.held.take_sources();
                }
            });
        }
    }
}

/// After the PIN (or a reset): the windows the lock hid come back as they were, else the main
/// window shows; then what waited for the PIN.
unsafe fn unlocked(hwnd: HWND) {
    let Some(hidden) = with_app(|a| std::mem::take(&mut a.lock.hidden)) else { return };
    unsafe {
        match lock::restore_windows(&hidden) {
            Some(top) => {
                SetForegroundWindow(top);
            }
            None if IsWindowVisible(hwnd) == 0 => show_window(hwnd),
            None => {}
        }
        release_held(hwnd);
        // a newer version found while locked (the window hidden) is asked about now, when the
        // main window came back; one that was in the tray before the lock keeps it held
        if IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 {
            post_held_update(hwnd);
        }
    }
}

/// What waited for the PIN: the sources first (what the user just did), then the popups in
/// their order, each only while still unlocked (one of them may be where the user locks again).
unsafe fn release_held(hwnd: HWND) {
    let sources = with_app(|a| a.lock.held.take_sources()).unwrap_or_default();
    unsafe {
        add_sources(hwnd, &sources);
        while let Some(Some(p)) =
            with_app(|a| if ui_lock::is_locked(&a.prefs) { None } else { a.lock.held.pop() })
        {
            show_popup(hwnd, p);
        }
    }
}

/// Shows `p` now, or holds it while locked.
unsafe fn show_or_hold(hwnd: HWND, p: Popup<UrlResult>) {
    let mut p = Some(p);
    with_app(|a| {
        if ui_lock::is_locked(&a.prefs) {
            a.lock.held.push(p.take().expect("not taken yet"));
        }
    });
    if let Some(p) = p {
        unsafe { show_popup(hwnd, p) };
    }
}

unsafe fn show_popup(hwnd: HWND, p: Popup<UrlResult>) {
    unsafe {
        match p {
            Popup::Error(text) => dialogs::error(hwnd, &text),
            Popup::Info(text) => dialogs::info(hwnd, &text),
            Popup::Magnet => magnet_dialogs(hwnd),
            Popup::Url(r) => url_done(hwnd, r),
            Popup::Update(v) => offer_update(hwnd, &v),
        }
    }
}

/// `--reset-lock` or Ctrl held at start (D69), before any window: with a PIN, asks and removes
/// it (true: removed, saved); without one, the switch says so and the key does nothing.
fn reset_at_start(prefs: &mut Prefs, by: ResetBy) -> bool {
    if !ui_lock::has_pin(prefs) {
        if by == ResetBy::Switch {
            dialogs::info_front(tr!(LockResetNone));
        }
        return false;
    }
    if !dialogs::ask_front(tr!(LockResetAsk)) {
        return false;
    }
    ui_lock::remove(prefs);
    if let Err(e) = prefs.save() {
        dialogs::error(null_mut(), &tr!(LogPrefsNotSaved, error = e));
    }
    true
}

/// `WM_APP_RESET_LOCK`: a second start asked to remove the PIN; asked here as at start, before
/// its arguments are handled (`WM_APP_ARGS` waits). Yes unlocks, closing an open prompt; No
/// leaves it to the arguments (a start asks for the PIN).
unsafe fn reset_lock(hwnd: HWND, by: ResetBy) {
    let Some(has_pin) = with_app(|a| {
        a.lock.asking_reset = true;
        ui_lock::has_pin(&a.prefs)
    }) else {
        return;
    };
    let yes = if has_pin {
        dialogs::ask_front(tr!(LockResetAsk))
    } else {
        if by == ResetBy::Switch {
            dialogs::info_front(tr!(LockResetNone));
        }
        false
    };
    let deferred = with_app(|a| {
        a.lock.asking_reset = false;
        std::mem::take(&mut a.lock.deferred_args)
    });
    if deferred == Some(true) {
        unsafe { PostMessageW(hwnd, WM_APP_ARGS, 0, 0) };
    }
    if !yes {
        return;
    }
    let Some(was_locked) = with_app(|a| {
        let was = ui_lock::is_locked(&a.prefs);
        ui_lock::remove(&mut a.prefs);
        save_prefs_now(a);
        was
    }) else {
        return;
    };
    log_line(tr!(LogLockPinRemoved));
    unsafe {
        update_menu(hwnd);
        dialogs::close_pin_prompt();
        if was_locked {
            unlocked(hwnd);
        }
    }
}

/// A menu command's icon. Check-marked commands (the Show and tray options, Initial Seeding,
/// the download order, labels, tags, limits, columns, Auto Shutdown modes) and Exit stay bare.
/// Disable / Enable Feed is tagged where its menu is built ([`icons::tag_item`]).
fn command_icon(id: u16) -> Option<UiIcon> {
    Some(match id {
        cmd::ADD => UiIcon::AddTorrent,
        cmd::LOCK => UiIcon::Lock,
        cmd::SETUP_GUIDE => UiIcon::Connection,
        cmd::STATISTICS => UiIcon::Speed,
        cmd::WHATS_NEW => UiIcon::Notices,
        cmd::DONATE => UiIcon::Website,
        cmd::PROFILE_NEW => UiIcon::NewLabel,
        cmd::PROFILE_SHORTCUT => UiIcon::Window,
        cmd::PROFILE_FOLDER => UiIcon::OpenFolder,
        cmd::EXPORT_BACKUP | cmd::EXPORT_TORRENT => UiIcon::DiskCache,
        cmd::GENERAL_COPY | cmd::GENERAL_COPY_ALL | cmd::COPY_MAGNET => UiIcon::Files,
        cmd::FILE_OPEN => UiIcon::Files,
        cmd::FILE_BY_ORDER => UiIcon::Queueing,
        cmd::FILE_RELOCATE => UiIcon::SetLocation,
        cmd::LIMIT_CUSTOM | cmd::SEARCH_MANAGE => UiIcon::Edit,
        cmd::WHY_SUSPICIOUS => UiIcon::Suspicious,
        cmd::WEBSITE => UiIcon::Website,
        cmd::CHECK_UPDATES => UiIcon::CheckUpdates,
        cmd::NOTICES => UiIcon::Notices,
        cmd::TRAY_TOGGLE => UiIcon::Window,
        cmd::FEED_EDIT => UiIcon::Edit,
        cmd::ADD_URL => UiIcon::AddUrl,
        cmd::CREATE => UiIcon::CreateTorrent,
        cmd::CONNECT_REMOTE => UiIcon::Remote,
        cmd::PREFS => UiIcon::Preferences,
        cmd::RSS => UiIcon::Feeds,
        cmd::ABOUT => UiIcon::About,
        cmd::OPEN_FOLDER | cmd::FILE_OPEN_FOLDER => UiIcon::OpenFolder,
        cmd::FORCE_START => UiIcon::ForceStart,
        cmd::START | cmd::START_ALL => UiIcon::Start,
        cmd::PAUSE => UiIcon::Pause,
        cmd::STOP | cmd::STOP_ALL => UiIcon::Stop,
        cmd::UP => UiIcon::QueueUp,
        cmd::DOWN => UiIcon::QueueDown,
        cmd::QUEUE_TOP => UiIcon::QueueTop,
        cmd::QUEUE_BOTTOM => UiIcon::QueueBottom,
        cmd::REMOVE | cmd::FEED_REMOVE => UiIcon::Remove,
        cmd::REMOVE_DATA => UiIcon::DeleteData,
        cmd::RECHECK => UiIcon::Recheck,
        cmd::REANNOUNCE => UiIcon::Reannounce,
        cmd::SET_LOCATION => UiIcon::SetLocation,
        cmd::LABEL_NEW => UiIcon::NewLabel,
        cmd::LABEL_NONE => UiIcon::RemoveLabel,
        // no symbol of the set says tag: the labels' stand in (D76)
        cmd::TAG_NEW => UiIcon::NewLabel,
        cmd::TAG_CLEAR => UiIcon::RemoveLabel,
        cmd::TAG_DELETE => UiIcon::Remove,
        cmd::PROPERTIES => UiIcon::Properties,
        cmd::FEED_ADD => UiIcon::AddFeed,
        cmd::FEED_UPDATE => UiIcon::Refresh,
        cmd::ITEM_DOWNLOAD => UiIcon::Download,
        cmd::IMPORT_BACKUP => UiIcon::Import,
        _ if (cmd::IMPORT_BASE..cmd::IMPORT_BASE + import::Client::ALL.len() as u16).contains(&id) => {
            UiIcon::Import
        }
        _ => {
            let prio = id.checked_sub(cmd::FILE_PRIO_BASE)? as usize;
            return PRIORITY_ICONS.get(prio).copied();
        }
    })
}

/// Shows a context menu and returns the command picked (0: none). Locked (D69), no menu opens
/// and nothing picked counts, also when the lock came while it was open: menus whose commands
/// are carried out here rather than through `on_command`'s gate (the Tags group's, the feeds',
/// the Files tab's) must not run then, and a process posting `WM_CONTEXTMENU` to the hidden
/// window gets nothing. The tray's own locked menu goes through [`popup_always`].
unsafe fn popup(hwnd: HWND, menu: HMENU, x: i32, y: i32) -> u16 {
    unsafe { gated_popup(hwnd, menu, x, y, &is_locked) }
}

/// [`popup`], told by `locked` whether the windows are locked.
unsafe fn gated_popup(hwnd: HWND, menu: HMENU, x: i32, y: i32, locked: &dyn Fn() -> bool) -> u16 {
    unsafe {
        if locked() {
            DestroyMenu(menu);
            return 0;
        }
        let id = popup_always(hwnd, menu, x, y);
        if locked() { 0 } else { id }
    }
}

/// [`popup`] without the lock's gate: the tray menu, whose locked form offers Show (which asks
/// for the PIN) and Exit only, both let through by `on_command`.
unsafe fn popup_always(hwnd: HWND, menu: HMENU, x: i32, y: i32) -> u16 {
    unsafe {
        icons::menu_icons(menu, GetDpiForWindow(hwnd), &command_icon);
        let id =
            TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON | rtl(TPM_LAYOUTRTL), x, y, 0, hwnd, null());
        DestroyMenu(menu);
        id as u16
    }
}

/// The tray menu's items (`None`: a separator). Locked (D69), only Show (which asks for the
/// PIN) and Exit; Lock Rookparcel once there is a PIN to unlock with.
fn tray_items(shown: bool, locked: bool, has_pin: bool) -> Vec<Option<(u16, &'static str)>> {
    if locked {
        return vec![Some((cmd::TRAY_TOGGLE, tr!(MenuShow))), None, Some((cmd::EXIT, tr!(MenuExit)))];
    }
    let mut items = vec![
        Some((cmd::TRAY_TOGGLE, if shown { tr!(MenuHide) } else { tr!(MenuShow) })),
        None,
        Some((cmd::ADD, tr!(MenuAddTorrent))),
        Some((cmd::ADD_URL, tr!(MenuAddUrl))),
        None,
        Some((cmd::START_ALL, tr!(MenuStartAll))),
        Some((cmd::STOP_ALL, tr!(MenuStopAll))),
        None,
    ];
    if has_pin {
        items.push(Some((cmd::LOCK, tr!(MenuLock))));
    }
    items.push(Some((cmd::EXIT, tr!(MenuExit))));
    items
}

unsafe fn tray_menu(hwnd: HWND) {
    unsafe {
        let menu = CreatePopupMenu();
        // as `toggle_window` acts: a minimized window is shown, not hidden
        let shown = IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0;
        // Lock only while the lock is on (D71) and has a PIN
        let (locked, has_pin) = with_app(|a| {
            (ui_lock::is_locked(&a.prefs), ui_lock::enabled(&a.prefs) && ui_lock::has_pin(&a.prefs))
        })
        .unwrap_or_default();
        for item in tray_items(shown, locked, has_pin) {
            match item {
                Some((id, text)) => append(menu, id, text),
                None => separator(menu),
            }
            // the global limits after Start All and Stop All (never while locked: not offered)
            if item.map(|(id, _)| id) == Some(cmd::STOP_ALL) {
                tray_limit_menus(menu);
            }
        }
        let mut p: POINT = zeroed();
        GetCursorPos(&mut p);
        // Without this the menu does not close when clicking elsewhere.
        SetForegroundWindow(hwnd);
        let id = popup_always(hwnd, menu, p.x, p.y);
        if id != 0 {
            on_command(hwnd, id);
        }
    }
}

/// The tray menu's Set Download Limit and Set Upload Limit: the status bar's limit menus
/// ([`build_limit_menu`]) as submenus.
unsafe fn tray_limit_menus(menu: HMENU) {
    let Some(menus) = with_app(|a| [true, false].map(|d| limits::menu(&a.prefs, a.scheduler.mode(), d)))
    else {
        return;
    };
    let [down, up] = &menus;
    unsafe {
        separator(menu);
        submenu_icon(menu, build_limit_menu(down), tr!(MenuSetDownLimit), UiIcon::DownloadLimit);
        submenu_icon(menu, build_limit_menu(up), tr!(MenuSetUpLimit), UiIcon::UploadLimit);
    }
}

/// Whether a `WM_MENUSELECT` (`wparam`, `menu`) highlights a submenu of global limits
/// ([`build_limit_menu`], told by its Custom...), as the tray's Set Download Limit opens.
unsafe fn global_limit_submenu(wparam: WPARAM, menu: HMENU) -> bool {
    let (item, flags) = (crate::util::loword(wparam) as i32, crate::util::hiword(wparam) as u32);
    if flags == 0xffff || flags & MF_POPUP == 0 || menu.is_null() {
        return false;
    }
    unsafe {
        let sub = GetSubMenu(menu, item);
        !sub.is_null() && GetMenuState(sub, cmd::LIMIT_CUSTOM as u32, MF_BYCOMMAND) != u32::MAX
    }
}

/// Menu position for `WM_CONTEXTMENU`: the mouse, or under the focused row for Shift+F10.
unsafe fn menu_point(target: HWND, lparam: LPARAM) -> POINT {
    unsafe {
        if lparam != -1 {
            let (x, y) = point_from_lparam(lparam);
            return POINT { x, y };
        }
        let mut r: RECT = zeroed();
        GetWindowRect(target, &mut r);
        POINT { x: r.left + 20, y: r.top + 20 }
    }
}

/// Whether a `WM_CONTEXTMENU` for the list view `lv` is a right-click on its column header.
/// The list view passes its header's right-click on with its own handle as the target (issue
/// #4: the header's menu never opened; the torrent menu did when a row was selected), so a
/// mouse point inside the header's screen rectangle decides; the keyboard's (`-1`) never does.
fn context_on_header(
    target: HWND,
    lv: HWND,
    header: HWND,
    header_rect: Option<RECT>,
    lparam: LPARAM,
) -> bool {
    if !header.is_null() && target == header {
        return true;
    }
    let Some(r) = header_rect else {
        return false;
    };
    if target != lv || lparam == -1 {
        return false;
    }
    let (x, y) = point_from_lparam(lparam);
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

/// The detail tab whose table's header the right-click at `lparam` is on (issue #24); the list
/// view is the target, as for the torrent list's header.
unsafe fn detail_header_at(target: HWND, lparam: LPARAM) -> Option<Page> {
    unsafe {
        if lparam == -1 {
            return None;
        }
        let page = with_app(|a| {
            [Page::Files, Page::Peers, Page::Trackers, Page::Pieces]
                .into_iter()
                .find(|&p| detail_lv(a, p) == target)
        })
        .flatten()?;
        let header = controls::header(target);
        let mut r: RECT = zeroed();
        if header.is_null() || IsWindowVisible(header) == 0 || GetWindowRect(header, &mut r) == 0 {
            return None;
        }
        let (x, y) = point_from_lparam(lparam);
        (x >= r.left && x < r.right && y >= r.top && y < r.bottom).then_some(page)
    }
}

unsafe fn on_context_menu(hwnd: HWND, target: HWND, lparam: LPARAM) {
    unsafe {
        // locked (D69): no menu of the hidden window (`popup` refuses them all the same)
        if is_locked() {
            return;
        }
        let Some((lv, files_lv, peers_lv, tree, feeds)) = with_app(|a| {
            (a.lv, a.pages[Page::Files.index()], a.pages[Page::Peers.index()], a.tree, a.feed_view.is_some())
        }) else {
            return;
        };
        let p = menu_point(target, lparam);
        let header = controls::header(lv);
        let mut header_rect: RECT = zeroed();
        let header_shown = IsWindowVisible(header) != 0 && GetWindowRect(header, &mut header_rect) != 0;
        let on_header = context_on_header(target, lv, header, header_shown.then_some(header_rect), lparam);
        if on_header && !feeds {
            column_menu(hwnd, p);
        } else if on_header {
            // the feeds view's header has no menu, and its items' menu is not for the header
        } else if target == lv && feeds {
            feed_item_menu(hwnd, p);
        } else if target == lv {
            torrent_menu(hwnd, p);
        } else if target == tree {
            tree_menu(hwnd, tree, p, lparam == -1);
        } else if let Some(page) = detail_header_at(target, lparam) {
            detail_column_menu(hwnd, page, p);
        } else if target == files_lv {
            files_menu(hwnd, files_lv, p);
        } else if target == peers_lv {
            peers_menu(hwnd, p);
        } else if is_general_panel(target) {
            general_menu(hwnd, target, p, lparam == -1);
        }
    }
}

/// The General tab's menu (issue #34): Copy puts the value of the field under the pointer on
/// the clipboard (the focused field from the keyboard), Copy All every field as
/// `Label: value` lines (greyed while no torrent is selected).
unsafe fn general_menu(hwnd: HWND, panel: HWND, p: POINT, keyboard: bool) {
    unsafe {
        let mut at = p;
        ScreenToClient(panel, &mut at);
        let (value, all) = GENERAL_FIELDS.with(|f| {
            let f = f.borrow();
            let value = if keyboard {
                focused_field(panel).and_then(|i| f.get(i))
            } else {
                crate::details::field_at(&f, at)
            }
            .map(|f| f.value.clone());
            (value.filter(|v| !v.is_empty()), crate::details::copy_all(&f))
        });
        let menu = CreatePopupMenu();
        append_flags(
            menu,
            grayed(value.is_none()),
            cmd::GENERAL_COPY,
            &shortcut(tr!(GenCopy), Hotkey::Ctrl('C')),
        );
        append_flags(
            menu,
            grayed(all.is_empty()),
            cmd::GENERAL_COPY_ALL,
            &shortcut(tr!(GenCopyAll), Hotkey::CtrlShift('C')),
        );
        let text = match popup(hwnd, menu, p.x, p.y) {
            cmd::GENERAL_COPY => value,
            cmd::GENERAL_COPY_ALL => Some(all),
            _ => None,
        };
        if let Some(text) = text {
            crate::dialogs::set_clipboard_text(hwnd, &text);
        }
    }
}

/// The Peers tab's menu (D82): Resolve Countries, checked while peer countries are on, where
/// µTorrent 2.2.1 had Resolve IPs, Show Port Column (issue #18), checked while the ports have a
/// column of their own, and Show Peer Download Speed (issue #17). Rows selected or not: they
/// are the view's switches.
unsafe fn peers_menu(hwnd: HWND, p: POINT) {
    unsafe {
        let (on, peers) = with_app(|a| (a.geoip.as_ref().is_some_and(GeoIp::enabled), peer_view(&a.detail)))
            .unwrap_or((false, (true, true)));
        let id = popup(hwnd, build_peers_menu(on, peers), p.x, p.y);
        if matches!(id, cmd::RESOLVE_COUNTRIES | cmd::PEERS_PORT_COLUMN | cmd::PEERS_DL_COLUMN) {
            on_command(hwnd, id);
        }
    }
}

unsafe fn build_peers_menu(resolve_countries: bool, (port, dl): (bool, bool)) -> HMENU {
    unsafe {
        let menu = CreatePopupMenu();
        append_flags(menu, checked(resolve_countries), cmd::RESOLVE_COUNTRIES, tr!(PeersResolveCountries));
        append_flags(menu, checked(port), cmd::PEERS_PORT_COLUMN, tr!(PeersPortColumn));
        append_flags(menu, checked(dl), cmd::PEERS_DL_COLUMN, tr!(PeersDlColumn));
        menu
    }
}

unsafe fn column_menu(hwnd: HWND, p: POINT) {
    unsafe {
        let Some(cols) = with_app(|a| {
            sync_columns(a);
            a.columns.clone()
        }) else {
            return;
        };
        let menu = build_column_menu(&cols);
        let id = popup(hwnd, menu, p.x, p.y);
        if (cmd::COLUMN_BASE..cmd::COLUMN_BASE + Column::ALL.len() as u16).contains(&id) {
            toggle_column(id);
        }
    }
}

/// A column item of the header's menu or Options > Columns ([`cmd::COLUMN_BASE`] + its
/// index): shows the column or hides it.
unsafe fn toggle_column(id: u16) {
    unsafe {
        let Some(&col) = Column::ALL.get((id - cmd::COLUMN_BASE) as usize) else { return };
        with_app(|a| {
            sync_columns(a);
            if let Some(slot) = a.columns.iter_mut().find(|(c, _)| *c == col) {
                slot.1 = -slot.1;
            }
        });
        rebuild_columns();
    }
}

/// The column header's menu: every column (Tags last, D76), checked when shown; Name stays.
unsafe fn build_column_menu(cols: &[(Column, i32)]) -> HMENU {
    unsafe {
        let menu = CreatePopupMenu();
        fill_column_menu(menu, cols);
        menu
    }
}

/// [`build_column_menu`]'s items, put into `menu` in place of what it held (also Options >
/// Columns, as it opens).
unsafe fn fill_column_menu(menu: HMENU, cols: &[(Column, i32)]) {
    unsafe {
        while GetMenuItemCount(menu) > 0 {
            DeleteMenu(menu, 0, MF_BYPOSITION);
        }
        for (idx, c) in Column::ALL.into_iter().enumerate() {
            let shown = cols.iter().any(|&(d, w)| d == c && w > 0);
            let flags = checked(shown) | grayed(c == Column::Name);
            append_flags(menu, flags, cmd::COLUMN_BASE + idx as u16, c.title());
        }
    }
}

/// What the torrent menu shows for a selection.
#[derive(Default)]
struct TorrentMenu {
    labels: Vec<String>,
    /// The selection's label when they all have the same one ("" for none).
    current_label: Option<String>,
    /// The first torrent's limits, checked in Bandwidth.
    dl: u32,
    ul: u32,
    /// One finished torrent: Open Containing Folder rather than Open Folder.
    single_done: bool,
    /// Every torrent is a seed, every one super seeds (Initial Seeding).
    seeds: bool,
    super_seeding: bool,
    /// Some torrent's files are moving: no Set Download Location.
    moving: bool,
    /// Some torrent is not finished: the download order items are enabled.
    unfinished: bool,
    /// Every torrent downloads in sequential order, first and last pieces first.
    sequential: bool,
    first_last: bool,
    /// Some torrent has its metadata: Export .torrent is enabled.
    has_metadata: bool,
    /// Connected to a remote server: no Open Folder.
    remote: bool,
    /// Tags ▸'s items (D76): every known tag with its state across the selection.
    tags: Vec<(String, TagState)>,
    /// Some torrent has a tag: Remove All Tags is enabled.
    can_clear_tags: bool,
    /// One torrent, held or marked by the fake download check: Why Suspicious? (D93).
    suspicious: bool,
    /// When This Download Completes is offered (one torrent, unfinished or chosen there), and
    /// what is chosen for it (D116).
    can_shutdown: bool,
    shutdown: Option<AutoAction>,
}

impl TorrentMenu {
    fn new(a: &mut App, ids: &[TorrentId]) -> TorrentMenu {
        let mut labels: Vec<String> = a.list.labels().into_iter().map(|(l, _)| l).collect();
        labels.truncate(cmd::LABEL_COUNT as usize);
        let mut tag_states = tags::states(&a.list, ids);
        tag_states.truncate(cmd::TAG_COUNT as usize);
        a.menu_tags = tag_states.iter().map(|(t, _)| t.clone()).collect();
        let first = ids.first().and_then(|&id| a.list.get(id));
        let current_label = ids.first().and_then(|&id0| {
            let v = a.list.extra(id0).label.to_owned();
            ids.iter().all(|&id| a.list.extra(id).label == v).then_some(v)
        });
        a.menu_labels = labels.clone();
        let (seeds, super_seeding) = super_seed_state(a, ids);
        let selected: Vec<_> = ids.iter().filter_map(|&id| a.list.get(id)).collect();
        TorrentMenu {
            can_shutdown: selected.len() == ids.len() && a.auto_shutdown.offered(&selected),
            shutdown: ids.first().and_then(|&id| a.auto_shutdown.action_for(id)),
            labels,
            current_label,
            dl: first.map_or(0, |s| s.download_limit),
            ul: first.map_or(0, |s| s.upload_limit),
            single_done: ids.len() == 1 && first.is_some_and(|s| s.is_finished),
            seeds,
            super_seeding,
            moving: ids.iter().any(|&id| a.list.get(id).is_some_and(|s| s.moving_storage)),
            unfinished: actions::any_unfinished(&a.list, ids),
            sequential: actions::all_flagged(&a.list, ids, TorrentFlags::SEQUENTIAL_DOWNLOAD),
            first_last: actions::all_flagged(&a.list, ids, TorrentFlags::FIRST_LAST_PIECES),
            has_metadata: actions::any_has_metadata(&a.list, ids),
            remote: crate::remote_ui::is_remote(),
            tags: tag_states,
            can_clear_tags: tags::any_tagged(&a.list, ids),
            suspicious: matches!(ids, [id] if a.checks.level(*id).is_some()),
        }
    }
}

unsafe fn torrent_menu(hwnd: HWND, p: POINT) {
    unsafe {
        let ids = selected_ids();
        if ids.is_empty() {
            return;
        }
        let Some(m) = with_app(|a| TorrentMenu::new(a, &ids)) else {
            return;
        };
        let menu = build_torrent_menu(&m);
        let id = popup(hwnd, menu, p.x, p.y);
        if id != 0 {
            on_command(hwnd, id);
        }
    }
}

/// The torrent menu, as µTorrent 2.2.1's, with Copy Magnet Link and Export .torrent beside
/// Open Folder and the download order items in Advanced (D73).
unsafe fn build_torrent_menu(m: &TorrentMenu) -> HMENU {
    unsafe {
        let TorrentMenu { labels, current_label, .. } = m;
        let (dl, ul) = (m.dl, m.ul);
        let menu = CreatePopupMenu();
        if m.suspicious {
            append(menu, cmd::WHY_SUSPICIOUS, tr!(MenuWhySuspicious));
            SetMenuDefaultItem(menu, cmd::WHY_SUSPICIOUS as u32, 0);
            separator(menu);
        }
        append_flags(
            menu,
            grayed(m.remote),
            cmd::OPEN_FOLDER,
            if m.single_done { tr!(MenuOpenFolder) } else { tr!(MenuOpenFolderMany) },
        );
        if !m.single_done {
            crate::help::mark_many_folders(menu, cmd::OPEN_FOLDER);
        }
        append(menu, cmd::COPY_MAGNET, tr!(MenuCopyMagnet));
        append_flags(menu, grayed(!m.has_metadata), cmd::EXPORT_TORRENT, tr!(MenuExportTorrent));
        separator(menu);
        append(menu, cmd::FORCE_START, tr!(MenuForceStart));
        append(menu, cmd::START, &shortcut(tr!(MenuStart), Hotkey::Ctrl('S')));
        append(menu, cmd::PAUSE, &shortcut(tr!(MenuPause), Hotkey::CtrlShift('P')));
        append(menu, cmd::STOP, &shortcut(tr!(MenuStop), Hotkey::Ctrl('T')));
        separator(menu);
        append(menu, cmd::UP, tr!(MenuQueueUp));
        append(menu, cmd::DOWN, tr!(MenuQueueDown));
        append(menu, cmd::QUEUE_TOP, tr!(MenuQueueTop));
        append(menu, cmd::QUEUE_BOTTOM, tr!(MenuQueueBottom));
        separator(menu);
        append(menu, cmd::REMOVE, &shortcut(tr!(MenuRemove), Hotkey::Del));
        let remove_and = CreatePopupMenu();
        append(remove_and, cmd::REMOVE_DATA, &shortcut(tr!(MenuDeleteData), Hotkey::ShiftDel));
        submenu_icon(menu, remove_and, tr!(MenuRemoveAnd), UiIcon::Remove);
        separator(menu);
        append(menu, cmd::RECHECK, tr!(MenuRecheck));
        append(menu, cmd::REANNOUNCE, tr!(MenuUpdateTracker));
        separator(menu);
        let adv = CreatePopupMenu();
        append_flags(adv, grayed(m.moving), cmd::SET_LOCATION, tr!(MenuSetLocation));
        append_flags(
            adv,
            checked(m.super_seeding) | grayed(!m.seeds),
            cmd::SUPER_SEED,
            tr!(MenuInitialSeeding),
        );
        separator(adv);
        let order = grayed(!m.unfinished);
        append_flags(adv, checked(m.sequential) | order, cmd::SEQUENTIAL, tr!(MenuSequential));
        append_flags(adv, checked(m.first_last) | order, cmd::FIRST_LAST, tr!(MenuFirstLast));
        separator(adv);
        let done = CreatePopupMenu();
        let off = grayed(!m.can_shutdown);
        append_flags(done, off, cmd::WHEN_DONE_BASE, tr!(ShutdownDisabled));
        separator(done);
        for (i, &action) in AutoAction::ALL.iter().enumerate() {
            let off = off | grayed(!shutdown::available(action));
            append_flags(done, off, cmd::WHEN_DONE_BASE + 1 + i as u16, action.label());
        }
        let chosen = AutoAction::ALL.iter().position(|&a| m.shutdown == Some(a)).map_or(0, |i| i + 1);
        let first = cmd::WHEN_DONE_BASE as u32;
        let last = first + cmd::WHEN_DONE_COUNT as u32 - 1;
        CheckMenuRadioItem(done, first, last, first + chosen as u32, MF_BYCOMMAND);
        submenu_icon(adv, done, tr!(MenuWhenDone), UiIcon::Power);
        submenu_icon(menu, adv, tr!(MenuAdvanced), UiIcon::Advanced);
        let bw = CreatePopupMenu();
        let dl_menu = CreatePopupMenu();
        let ul_menu = CreatePopupMenu();
        for (i, &kb) in LIMITS.iter().enumerate() {
            let text = actions::limit_text(kb);
            append_flags(dl_menu, checked(dl == kb * 1024), cmd::DL_LIMIT_BASE + i as u16, &text);
            append_flags(ul_menu, checked(ul == kb * 1024), cmd::UL_LIMIT_BASE + i as u16, &text);
        }
        submenu_icon(bw, dl_menu, tr!(MenuSetDownLimit), UiIcon::DownloadLimit);
        submenu_icon(bw, ul_menu, tr!(MenuSetUpLimit), UiIcon::UploadLimit);
        submenu_icon(menu, bw, tr!(MenuBandwidth), UiIcon::Bandwidth);
        let lm = CreatePopupMenu();
        append(lm, cmd::LABEL_NEW, tr!(MenuNewLabel));
        append_flags(lm, grayed(current_label.as_deref() == Some("")), cmd::LABEL_NONE, tr!(MenuRemoveLabel));
        if !labels.is_empty() {
            separator(lm);
        }
        for (i, l) in labels.iter().enumerate() {
            append_flags(
                lm,
                checked(current_label.as_deref() == Some(l.as_str())),
                cmd::LABEL_BASE + i as u16,
                l,
            );
        }
        submenu_icon(menu, lm, tr!(MenuLabel), UiIcon::Labels);
        // Tags (D76): a tag is checked when every torrent has it; a menu has no mixed mark, so
        // one only some have shows none (picking it gives it to all); New Tag... and Remove All
        // Tags come first, as Label's New Label... and Remove Label do
        let tm = CreatePopupMenu();
        append(tm, cmd::TAG_NEW, tr!(MenuNewTag));
        append_flags(tm, grayed(!m.can_clear_tags), cmd::TAG_CLEAR, tr!(MenuRemoveAllTags));
        if !m.tags.is_empty() {
            separator(tm);
        }
        for (i, (t, state)) in m.tags.iter().take(cmd::TAG_COUNT as usize).enumerate() {
            append_flags(tm, checked(*state == TagState::On), cmd::TAG_BASE + i as u16, &tags::menu_text(t));
        }
        submenu_icon(menu, tm, tr!(MenuTags), UiIcon::Labels);
        separator(menu);
        append(menu, cmd::PROPERTIES, &shortcut(tr!(MenuProperties), Hotkey::Enter));
        menu
    }
}

unsafe fn files_menu(hwnd: HWND, files_lv: HWND, p: POINT) {
    unsafe {
        let rows = controls::selected(files_lv);
        let Some((tree, bars, relocatable)) = with_app(|a| {
            // Relocate moves one file: not a folder of the tree
            let one_file = rows.len() == 1 && a.detail.file_index(rows[0]).is_some();
            (a.detail.files_tree(), a.detail.piece_bars(), one_file)
        }) else {
            return;
        };
        let menu = CreatePopupMenu();
        if rows.is_empty() {
            // nothing to act on: only the view's toggles
            append_files_view_items(menu, tree, bars);
            let id = popup(hwnd, menu, p.x, p.y);
            if id == cmd::FILES_TREE || id == cmd::FILES_PIECE_BARS {
                on_command(hwnd, id);
            }
            return;
        }
        // as µTorrent 2.2.1's (but for Scan for Viruses: there is no scanner to run); a remote
        // window's files are on the other machine
        let local = !crate::remote_ui::is_remote();
        if local {
            append(menu, cmd::FILE_OPEN, tr!(MenuOpenFile));
            append(menu, cmd::FILE_OPEN_FOLDER, tr!(MenuOpenFolder));
            separator(menu);
        }
        append(menu, cmd::FILE_BY_ORDER, tr!(MenuPrioritizeByOrder));
        let (levels, skip) = PRIORITIES.split_at(PRIORITIES.len() - 1);
        let sub = CreatePopupMenu();
        for (i, &(_, prio)) in levels.iter().enumerate() {
            append(sub, cmd::FILE_PRIO_BASE + i as u16, detail::priority_text(prio));
        }
        submenu_icon(menu, sub, tr!(ColPriority), UiIcon::PriorityHigh);
        separator(menu);
        append(menu, cmd::FILE_PRIO_BASE + levels.len() as u16, detail::priority_text(skip[0].1));
        if local {
            separator(menu);
            append_flags(menu, grayed(!relocatable), cmd::FILE_RELOCATE, tr!(MenuRelocate));
        }
        separator(menu);
        append_files_view_items(menu, tree, bars);
        let id = popup(hwnd, menu, p.x, p.y);
        let prio = match id {
            cmd::FILE_OPEN | cmd::FILE_OPEN_FOLDER => {
                return open_file(hwnd, rows[0], id == cmd::FILE_OPEN_FOLDER);
            }
            cmd::FILE_RELOCATE => return relocate_file(hwnd, rows[0]),
            cmd::FILES_TREE | cmd::FILES_PIECE_BARS => return on_command(hwnd, id),
            cmd::FILE_BY_ORDER => None,
            _ => match PRIORITIES.get(id.wrapping_sub(cmd::FILE_PRIO_BASE) as usize) {
                Some(&(_, prio)) => Some(prio),
                None => return,
            },
        };
        with_app(|a| {
            let Some(tid) = a.detail.id else { return };
            let t = a.handle.torrent(tid);
            // a folder row stands for its files (those the filter shows)
            let files = a.detail.file_indexes(&rows);
            let set = match prio {
                Some(prio) => files.into_iter().map(|f| (f, prio)).collect(),
                // a torrent-wide order: the filter does not narrow it (D50)
                None if a.detail.file_filter.is_on() => detail::by_file_order(&a.detail.all_files()),
                None => detail::by_file_order(&files),
            };
            for (f, prio) in set {
                t.set_file_priority(f, prio);
            }
            // Read the list back to show the new priorities.
            a.files_requested = None;
        });
        request_detail();
    }
}

/// The Files tab's Relocate for its row `row`: the file moves where the user picks, or, when
/// it is not on disk, the torrent looks for it there (a Force Re-check counts what is there).
unsafe fn relocate_file(hwnd: HWND, row: usize) {
    if crate::remote_ui::is_remote() {
        return;
    }
    let Some((tid, file, path)) = with_app(|a| {
        let tid = a.detail.id?;
        let st = a.list.get(tid)?;
        Some((tid, a.detail.file_index(row)?, a.detail.file_path(row, &st.save_path)?))
    })
    .flatten() else {
        return;
    };
    // modal; nothing is borrowed across it
    let Some(to) = dialogs::relocate_file(hwnd, &path) else { return };
    if to != path {
        with_app(|a| {
            a.handle.torrent(tid).rename_file(file, to.to_string_lossy().into_owned());
            a.files_requested = None;
        });
        request_detail();
    }
}

/// The Files tab's Open (a double click, Enter, the menu) and Open Containing Folder for its
/// row `row`. Open hands the file (or a tree's folder) to the shell as Explorer's double click
/// does (its default program); a file not on disk yet does nothing. The folder is the nearest one inside the save
/// path that exists, with the file selected once it does.
unsafe fn open_file(hwnd: HWND, row: usize, folder: bool) {
    if crate::remote_ui::is_remote() {
        return;
    }
    let Some((save, path)) = with_app(|a| {
        let st = a.list.get(a.detail.id?)?;
        Some((PathBuf::from(&st.save_path), a.detail.file_path(row, &st.save_path)?))
    })
    .flatten() else {
        return;
    };
    // the file as it is on disk: `x.!ut` while unfinished (D77), or `x.!qB`
    let path = detail::on_disk_path(&path);
    unsafe {
        if folder {
            let shown = path.ancestors().skip(1).take_while(|p| p.starts_with(&save)).find(|p| p.is_dir());
            show_in_explorer(&path, shown.unwrap_or(&save));
        } else if path.is_file() || path.is_dir() {
            // a folder of the tree (D62) opens in Explorer
            use windows_sys::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
            let com = CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) >= 0;
            let dir = path.parent().map(|d| wide(&d.to_string_lossy()));
            let file = wide(&path.to_string_lossy());
            // no verb: the default one, which is what Explorer runs
            ShellExecuteW(
                hwnd,
                null(),
                file.as_ptr(),
                null(),
                dir.as_ref().map_or(null(), |d| d.as_ptr()),
                SW_SHOWNORMAL,
            );
            if com {
                CoUninitialize();
            }
        }
    }
}

unsafe fn on_command(hwnd: HWND, id: u16) {
    unsafe {
        // locked (D69): only what the locked tray menu offers; a posted command or a stray
        // shortcut does nothing
        if !matches!(id, cmd::TRAY_TOGGLE | cmd::EXIT) && is_locked() {
            return;
        }
        match id {
            cmd::LOCK => lock_command(hwnd),
            cmd::ADD => {
                let files = dialogs::open_torrents(hwnd);
                add_sources(hwnd, &files);
            }
            cmd::ADD_URL => {
                let clip = dialogs::clipboard_text(hwnd)
                    .map(|s| s.trim().to_owned())
                    .filter(|s| {
                        s.starts_with("magnet:") || s.starts_with("http://") || s.starts_with("https://")
                    })
                    .unwrap_or_default();
                if let Some(url) = dialogs::input(hwnd, tr!(AddUrlTitle), tr!(AddUrlPrompt), &clip) {
                    if !url.is_empty() {
                        add_sources(hwnd, &[url]);
                    }
                }
            }
            cmd::CREATE => create_torrent(hwnd),
            cmd::FIND if focus_in_files() => {
                if let Some(filter) = with_app(|a| a.files_filter) {
                    SetFocus(filter);
                    send(filter, EM_SETSEL, 0, -1);
                }
            }
            cmd::FIND => {
                if let Some(search) = with_app(|a| a.show_toolbar.then_some(a.search)).flatten() {
                    SetFocus(search);
                    send(search, EM_SETSEL, 0, -1);
                }
            }
            cmd::SEARCH_MANAGE => {
                // modal; nothing is borrowed across it
                search_ui::manage(hwnd, &mut WindowSearch { main: hwnd });
            }
            id if (cmd::SEARCH_MODE_BASE..cmd::SEARCH_MODE_BASE + 2 + search_ui::MAX_SOURCES as u16)
                .contains(&id) =>
            {
                search_mode_picked((id - cmd::SEARCH_MODE_BASE) as usize);
            }
            cmd::EXPORT_BACKUP if !crate::remote_ui::is_remote() => export_backup(hwnd),
            cmd::IMPORT_BACKUP if !crate::remote_ui::is_remote() => import_backup(hwnd),
            id if (cmd::IMPORT_BASE..cmd::IMPORT_BASE + import::Client::ALL.len() as u16).contains(&id) => {
                import_from(hwnd, import::Client::ALL[(id - cmd::IMPORT_BASE) as usize]);
            }
            // Options > Columns
            id if (cmd::COLUMN_BASE..cmd::COLUMN_BASE + Column::ALL.len() as u16).contains(&id) => {
                toggle_column(id);
            }
            id if (cmd::AUTO_SHUTDOWN_BASE..cmd::AUTO_SHUTDOWN_BASE + AutoMode::MENU.len() as u16)
                .contains(&id) =>
            {
                let mode = AutoMode::MENU[(id - cmd::AUTO_SHUTDOWN_BASE) as usize];
                with_app(|a| a.auto_shutdown.set_mode(mode));
                log_line(&tr!(LogShutdown, what = lang::plain(AutoMode::label(mode))));
                update_menu(hwnd);
            }
            // the torrent chosen in the torrent menu: it only shows the choice
            cmd::AUTO_SHUTDOWN_TORRENT => {}
            id if (cmd::WHEN_DONE_BASE..cmd::WHEN_DONE_BASE + cmd::WHEN_DONE_COUNT).contains(&id) => {
                let action =
                    (id - cmd::WHEN_DONE_BASE).checked_sub(1).map(|i| AutoAction::ALL[usize::from(i)]);
                let [torrent] = selected_ids()[..] else { return };
                let chosen = with_app(|a| {
                    let st = a.list.get(torrent)?;
                    a.auto_shutdown
                        .set_for_torrent(st, action)
                        .then(|| a.auto_shutdown.text().unwrap_or_else(|| lang::plain(AutoMode::label(None))))
                });
                if let Some(Some(what)) = chosen {
                    log_line(&tr!(LogShutdown, what));
                    update_menu(hwnd);
                    update_status_bar();
                }
            }
            cmd::PREFS => show_preferences(hwnd),
            cmd::SETUP_GUIDE => show_setup_guide(hwnd),
            cmd::RSS => {
                let feed = with_app(|a| a.feed_view.flatten()).flatten();
                show_rss(hwnd, feed);
            }
            cmd::EXIT => {
                // from the tray while the PIN prompt is open: the prompt goes first
                dialogs::close_pin_prompt();
                with_app(|a| a.quitting = true);
                DestroyWindow(hwnd);
            }
            cmd::CONNECT_REMOTE => crate::remote_ui::start_remote_window(hwnd),
            cmd::PROFILE_NEW => new_profile(hwnd),
            cmd::PROFILE_SHORTCUT if !STORE => profile_shortcut(hwnd),
            cmd::PROFILE_FOLDER => {
                open_url(hwnd, &crate::backup::real_folder(&base_data_dir()).to_string_lossy())
            }
            id if (cmd::PROFILE_BASE..cmd::PROFILE_BASE + 256).contains(&id) => {
                let name = PROFILES.with(|p| p.borrow().1.get((id - cmd::PROFILE_BASE) as usize).cloned());
                if let Some(name) = name {
                    start_profile(hwnd, name.as_deref());
                }
            }
            cmd::ABOUT => dialogs::about(
                hwnd,
                &tr!(
                    AboutText,
                    version = profile::version(),
                    path = with_app(|a| a
                        .prefs
                        .path()
                        .map(|p| crate::backup::real_folder(p).display().to_string()))
                    .flatten()
                    .unwrap_or_default()
                ),
            ),
            cmd::NOTICES => crate::notices::show(hwnd),
            cmd::WEBSITE => open_url(hwnd, update::WEBSITE_URL),
            cmd::DONATE if !STORE => crate::donate::show(hwnd),
            cmd::WHATS_NEW => show_whats_new(hwnd, None),
            cmd::STATISTICS => {
                // modeless; it follows the session through `Alert::SessionStats`
                let stats = with_app(|a| a.stats).unwrap_or_default();
                crate::statistics::show(hwnd, &stats);
            }
            cmd::CHECK_UPDATES if STORE => match option_env!("ROOKPARCEL_STORE_ID") {
                Some(id) => open_url(hwnd, &format!("ms-windows-store://pdp/?ProductId={id}")),
                None => open_url(hwnd, "ms-windows-store://downloadsandupdates"),
            },
            cmd::CHECK_UPDATES => {
                if with_app(|a| a.updates.start_manual()) == Some(true) {
                    start_update_check(hwnd);
                }
            }
            cmd::SHOW_TOOLBAR | cmd::SHOW_DETAILS | cmd::SHOW_STATUS | cmd::SHOW_TREE => {
                with_app(|a| {
                    let v = match id {
                        cmd::SHOW_TOOLBAR => &mut a.show_toolbar,
                        cmd::SHOW_DETAILS => &mut a.show_details,
                        cmd::SHOW_STATUS => &mut a.show_status,
                        _ => &mut a.show_tree,
                    };
                    *v = !*v;
                });
                update_visibility(hwnd);
                update_menu(hwnd);
                request_detail();
            }
            cmd::CLOSE_TO_TRAY | cmd::MIN_TO_TRAY => {
                with_app(|a| {
                    let (key, default) = if id == cmd::CLOSE_TO_TRAY {
                        ("ui.close_to_tray", true)
                    } else {
                        ("ui.minimize_to_tray", false)
                    };
                    let v = !a.prefs.get_bool(key, default);
                    a.prefs.set_bool(key, v);
                });
                update_menu(hwnd);
            }
            cmd::TRAY_TOGGLE => toggle_window(hwnd),
            cmd::FILES_TREE => set_files_tree(with_app(|a| !a.detail.files_tree()).unwrap_or(true)),
            cmd::FILES_PIECE_BARS => set_piece_bars(with_app(|a| !a.detail.piece_bars()).unwrap_or(false)),
            cmd::RESOLVE_COUNTRIES => {
                if let Some(on) = with_app(|a| a.geoip.as_ref().is_some_and(GeoIp::enabled)) {
                    set_resolve_country(!on);
                }
            }
            cmd::PEERS_PORT_COLUMN => {
                set_peer_column(PeerColumn::Port, with_app(|a| !a.detail.peer_port_column()).unwrap_or(true))
            }
            cmd::PEERS_DL_COLUMN => {
                set_peer_column(PeerColumn::Dl, with_app(|a| !a.detail.peer_dl_column()).unwrap_or(true))
            }
            cmd::SELECT_ALL => {
                // in the Files tab: its rows, only those the filter shows (D50); the actions
                // take a folder's files once each (`Detail::file_indexes`)
                let files = focus_in_files();
                if let Some(lv) = with_app(|a| if files { a.pages[Page::Files.index()] } else { a.lv }) {
                    controls::set_state(lv, None, true, false);
                }
            }
            cmd::START_ALL | cmd::STOP_ALL => {
                with_app(|a| {
                    let ids: Vec<TorrentId> = a.list.ids().collect();
                    for tid in ids {
                        let t = a.handle.torrent(tid);
                        // a torrent the fake download check holds stays held (D93)
                        if id == cmd::START_ALL && a.checks.is_held(tid) {
                            continue;
                        }
                        if id == cmd::START_ALL {
                            actions::start(&t);
                        } else {
                            actions::stop(&t);
                        }
                        set_paused(a, tid, false);
                    }
                    a.handle.post_torrent_updates();
                });
            }
            cmd::REMOVE | cmd::REMOVE_DATA => remove_selected(hwnd, id == cmd::REMOVE_DATA),
            cmd::WHY_SUSPICIOUS => {
                if let [tid] = selected_ids()[..] {
                    review_suspicious(hwnd, tid);
                }
            }
            cmd::LABEL_NEW => {
                if let Some(l) = dialogs::input(hwnd, tr!(NewLabelTitle), tr!(NewLabelPrompt), "") {
                    if !l.is_empty() {
                        set_label(&l);
                    }
                }
            }
            cmd::LABEL_NONE => set_label(""),
            id if (cmd::LABEL_BASE..cmd::LABEL_BASE + cmd::LABEL_COUNT).contains(&id) => {
                let l = with_app(|a| a.menu_labels.get((id - cmd::LABEL_BASE) as usize).cloned()).flatten();
                if let Some(l) = l {
                    set_label(&l);
                }
            }
            cmd::TAG_NEW => new_tag(hwnd, &selected_ids()),
            cmd::TREE_TAG_NEW => new_tag(hwnd, &[]),
            cmd::TREE_TAG_DELETE => {
                if let Some(tag) = selected_tree_tag() {
                    delete_tag(hwnd, &tag);
                }
            }
            cmd::TAG_CLEAR => {
                let ids = selected_ids();
                change_tags(|a| tags::clear(&mut a.list, &mut a.prefs, &ids));
            }
            id if (cmd::TAG_BASE..cmd::TAG_BASE + cmd::TAG_COUNT).contains(&id) => {
                let t = with_app(|a| a.menu_tags.get((id - cmd::TAG_BASE) as usize).cloned()).flatten();
                if let Some(t) = t {
                    let ids = selected_ids();
                    change_tags(|a| tags::toggle(&mut a.list, &mut a.prefs, &ids, &t));
                }
            }
            // from the tray while a modal window (Preferences, the guides) is up: that window
            // comes forward instead, as its OK would write its own copy of the limits back
            id if is_limit_command(id) && IsWindowEnabled(hwnd) == 0 => {
                let front = windows_sys::Win32::UI::WindowsAndMessaging::GetLastActivePopup(hwnd);
                if !front.is_null() {
                    SetForegroundWindow(front);
                }
            }
            id if (cmd::GLOBAL_DL_BASE..cmd::GLOBAL_DL_BASE + cmd::GLOBAL_LIMIT_COUNT).contains(&id) => {
                set_global_limit(hwnd, true, (id - cmd::GLOBAL_DL_BASE) as usize);
            }
            id if (cmd::GLOBAL_UL_BASE..cmd::GLOBAL_UL_BASE + cmd::GLOBAL_LIMIT_COUNT).contains(&id) => {
                set_global_limit(hwnd, false, (id - cmd::GLOBAL_UL_BASE) as usize);
            }
            cmd::LIMIT_CUSTOM => {
                // from the tray: the window comes first, as Preferences belongs to it
                if IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 {
                    show_window(hwnd);
                }
                show_preferences_at(hwnd, crate::preferences::PAGE_BANDWIDTH);
            }
            id if (cmd::DL_LIMIT_BASE..cmd::DL_LIMIT_BASE + LIMITS.len() as u16).contains(&id)
                || (cmd::UL_LIMIT_BASE..cmd::UL_LIMIT_BASE + LIMITS.len() as u16).contains(&id) =>
            {
                let download = id < cmd::UL_LIMIT_BASE;
                let base = if download { cmd::DL_LIMIT_BASE } else { cmd::UL_LIMIT_BASE };
                let bytes = LIMITS[(id - base) as usize] * 1024;
                let ids = selected_ids();
                with_app(|a| {
                    for tid in ids {
                        let t = a.handle.torrent(tid);
                        if download {
                            t.set_download_limit(bytes);
                        } else {
                            t.set_upload_limit(bytes);
                        }
                    }
                    a.handle.post_torrent_updates();
                });
            }
            cmd::SET_LOCATION => set_download_location(hwnd),
            // Enter on a feed item downloads it, as its double-click does
            cmd::PROPERTIES if with_app(|a| a.feed_view.is_some()) == Some(true) => download_feed_items(),
            cmd::PROPERTIES => show_properties(hwnd),
            cmd::SUPER_SEED => {
                let ids = selected_ids();
                with_app(|a| {
                    // µTorrent toggles: on for all unless every selected torrent has it.
                    let (_, on) = super_seed_state(a, &ids);
                    for tid in ids {
                        let t = a.handle.torrent(tid);
                        if on {
                            t.unset_flags(TorrentFlags::SUPER_SEEDING);
                        } else {
                            t.set_flags(TorrentFlags::SUPER_SEEDING);
                        }
                    }
                    a.handle.post_torrent_updates();
                });
            }
            cmd::SEQUENTIAL | cmd::FIRST_LAST => {
                let flag = if id == cmd::SEQUENTIAL {
                    TorrentFlags::SEQUENTIAL_DOWNLOAD
                } else {
                    TorrentFlags::FIRST_LAST_PIECES
                };
                let ids = selected_ids();
                with_app(|a| actions::toggle_flag(&a.handle, &a.list, &ids, flag));
            }
            cmd::COPY_MAGNET => copy_magnets(hwnd),
            cmd::EXPORT_TORRENT => export_torrents(hwnd),
            cmd::START
            | cmd::FORCE_START
            | cmd::PAUSE
            | cmd::STOP
            | cmd::RECHECK
            | cmd::REANNOUNCE
            | cmd::UP
            | cmd::DOWN
            | cmd::QUEUE_TOP
            | cmd::QUEUE_BOTTOM
            | cmd::OPEN_FOLDER => torrent_action(id),
            _ => {}
        }
    }
}

/// A queued seed that reached its seeding goal (its own, else Preferences > Queueing's) is
/// stopped or held to the goal's upload rate.
fn seeding_goal(a: &mut App, st: &rookparcel_core::TorrentStatus) {
    let goal = a.seeding_goal;
    if let Some(line) = goal.run(&mut a.prefs, st, &a.handle.torrent(st.id)) {
        a.detail.push_log(format!("{} {line}", now_hms()));
    }
}

/// The context menu's Properties (and a double-click on a torrent that is not finished): the
/// Torrent Properties dialog for the selected torrents; OK applies what changed to each one.
unsafe fn show_properties(hwnd: HWND) {
    let ids = selected_ids();
    let Some(Some((title, props))) = with_app(|a| {
        let ids: Vec<TorrentId> = ids.iter().copied().filter(|&id| a.list.get(id).is_some()).collect();
        if ids.is_empty() {
            return None;
        }
        let trackers =
            properties::fetch_trackers(&a.handle, &ids, &mut a.alerts, std::time::Duration::from_secs(2));
        let items: Vec<TorrentProps> = ids
            .iter()
            .map(|id| {
                let st = a.list.get(*id).expect("filtered");
                let mut t = TorrentProps::new(st, trackers.get(id).map(Vec::as_slice), &a.prefs);
                t.private = a.handle.torrent(*id).metadata().is_some_and(|m| m.private);
                t
            })
            .collect();
        let names: Vec<String> =
            ids.iter().map(|id| a.list.get(*id).expect("filtered").name.clone()).collect();
        let defaults = GuiOptions::load(&a.prefs, &a.save_path).property_defaults();
        Some((crate::properties::title(&names), Properties::load(&items, defaults)))
    }) else {
        return;
    };
    // the alerts popped while waiting for the tracker lists
    unsafe { PostMessageW(hwnd, WM_APP_ALERTS, 0, 0) };
    let Some(changes) = crate::properties::show(hwnd, &title, props) else { return };
    if changes.is_empty() {
        return;
    }
    with_app(|a| {
        let defaults = GuiOptions::load(&a.prefs, &a.save_path).property_defaults();
        for &id in &ids {
            let Some(st) = a.list.get(id) else { continue };
            let key = st.info_hashes.key_hex();
            changes.apply(&a.handle.torrent(id));
            changes.store(&mut a.prefs, &key, &defaults);
        }
        if let Err(e) = a.prefs.save() {
            a.detail.push_log(format!("{} {}", now_hms(), tr!(LogPrefsNotSaved, error = e)));
        }
        a.handle.post_torrent_updates();
    });
    request_detail();
}

/// Advanced > Set Download Location: a folder, then the selected torrents' files move there
/// (µTorrent 2.2.1 moves them; files already there are replaced, libtorrent's default).
unsafe fn set_download_location(hwnd: HWND) {
    let ids = selected_ids();
    let Some(start) = with_app(|a| ids.first().and_then(|&id| a.list.get(id)).map(|st| st.save_path.clone()))
    else {
        return;
    };
    let dir = if crate::remote_ui::is_remote() {
        // a folder on the server, typed (the Web UI's question)
        let text = tr!(WebSetLocation);
        let (title, prompt) = text.split_once("\n\n").unwrap_or((text, text));
        match dialogs::input(hwnd, title, prompt, start.as_deref().unwrap_or_default()) {
            Some(d) if !d.trim().is_empty() => d.trim().to_owned(),
            _ => return,
        }
    } else {
        let title = tr!(PickLocation);
        let Some(dir) = (unsafe { crate::create::pick_folder_at(hwnd, title, start.as_deref()) }) else {
            return;
        };
        dir
    };
    with_app(|a| {
        for id in ids {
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
    unsafe { update_detail_lists() };
}

/// Copy Magnet Link (D73): the selected torrents' links on the clipboard, one per line. Their
/// tracker lists are waited for as Properties waits for them.
unsafe fn copy_magnets(hwnd: HWND) {
    let ids = selected_ids();
    let Some(text) = with_app(|a| {
        export::magnet_links(&a.handle, &a.list, &ids, &mut a.alerts, std::time::Duration::from_secs(2))
    }) else {
        return;
    };
    // the alerts popped while waiting for the tracker lists
    unsafe { PostMessageW(hwnd, WM_APP_ALERTS, 0, 0) };
    if !text.is_empty() {
        dialogs::set_clipboard_text(hwnd, &clipboard_lines(&text));
    }
}

/// Text with Windows line ends, as the clipboard's text is.
fn clipboard_lines(text: &str) -> String {
    text.replace('\n', "\r\n")
}

/// Export .torrent (D73): one torrent to the file a Save As dialog chooses, several to a chosen
/// folder; only those with their metadata. The files are written when the engine hands them
/// out (`Alert::TorrentFile`, in `on_alerts`).
unsafe fn export_torrents(hwnd: HWND) {
    let ids = selected_ids();
    let Some(torrents) = with_app(|a| {
        ids.iter()
            .filter_map(|&id| a.list.get(id).filter(|s| s.has_metadata).map(|s| (id, s.name.clone())))
            .collect::<Vec<_>>()
    }) else {
        return;
    };
    let target = match torrents.as_slice() {
        [] => return,
        [(_, name)] => match dialogs::save_torrent(hwnd, tr!(ExportTitle), &export::export_file_name(name)) {
            Some(path) => export::ExportTarget::File(path),
            None => return,
        },
        _ => match unsafe { crate::create::pick_folder(hwnd, tr!(ExportFolderTitle)) } {
            Some(dir) => export::ExportTarget::Folder(PathBuf::from(dir)),
            None => return,
        },
    };
    with_app(|a| a.exports.request(&a.handle, &torrents, &target));
}

/// The message box for an export to a chosen file that failed: the heading, then the error.
fn export_error(name: &str, error: &str) -> String {
    format!("{}\n\n{error}", tr!(CannotExport, name))
}

/// (every torrent is a seed, every torrent is super seeding), for "Initial Seeding".
fn super_seed_state(a: &App, ids: &[TorrentId]) -> (bool, bool) {
    let all = |f: &dyn Fn(&rookparcel_core::TorrentStatus) -> bool| {
        ids.iter().all(|&id| a.list.get(id).is_some_and(f))
    };
    (all(&|s| s.is_seeding), all(&|s| s.super_seeding))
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

fn set_label(label: &str) {
    let ids = selected_ids();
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
        let _ = a.prefs.save();
    });
    unsafe {
        refresh_list();
        update_tree();
    }
}

/// A change to the tags (D76) made by `f`, which changes the list and the preferences: the
/// preferences are saved and the list and the tree follow.
fn change_tags(f: impl FnOnce(&mut App)) {
    with_app(|a| {
        f(a);
        if let Err(e) = a.prefs.save() {
            a.detail.push_log(format!("{} {}", now_hms(), tr!(LogPrefsNotSaved, error = e)));
        }
    });
    unsafe {
        refresh_list();
        update_tree();
    }
}

/// New Tag... (D76): asks for a name (the New Label prompt's box); from the torrent menu `ids`
/// get the tag, from the sidebar (no `ids`) it is only made known. A name that is refused says
/// why.
unsafe fn new_tag(hwnd: HWND, ids: &[TorrentId]) {
    let Some(name) = dialogs::input(hwnd, tr!(NewTagTitle), tr!(NewTagPrompt), "") else { return };
    // OK on an empty box is Cancel, as New Label takes it
    if name.is_empty() {
        return;
    }
    let mut result = Ok(());
    change_tags(|a| {
        result = if ids.is_empty() {
            tags::create(&mut a.list, &mut a.prefs, &name).map(|_| ())
        } else {
            tags::add(&mut a.list, &mut a.prefs, ids, &name)
        };
    });
    if let Err(e) = result {
        dialogs::error(hwnd, &e.text());
    }
}

/// The sidebar's Delete Tag (D76), after a question: every torrent loses the tag; a list
/// showing it shows every torrent again (the tree's selection follows, [`rebuild_group_rows`]).
unsafe fn delete_tag(hwnd: HWND, name: &str) {
    if !dialogs::confirm(hwnd, &tr!(AskDeleteTag, name)) {
        return;
    }
    change_tags(|a| {
        tags::delete(&mut a.list, &mut a.prefs, name);
    });
    unsafe { selection_changed() };
}

unsafe fn torrent_action(id: u16) {
    let mut ids = selected_ids();
    if ids.is_empty() {
        return;
    }
    // Start on a torrent the fake download check holds opens its reasons instead (one), or
    // leaves it held (several, D93)
    if matches!(id, cmd::START | cmd::FORCE_START) {
        let Some((hwnd, held)) =
            with_app(|a| (a.hwnd, ids.iter().copied().filter(|&t| a.checks.is_held(t)).collect::<Vec<_>>()))
        else {
            return;
        };
        if let ([one], [_]) = (&held[..], &ids[..]) {
            unsafe { review_suspicious(hwnd, *one) };
            return;
        }
        ids.retain(|t| !held.contains(t));
    }
    let folder = with_app(|a| {
        // Queue moves go in an order that keeps the selection's relative order.
        let mut ids = ids.clone();
        let qpos =
            |a: &App, id: &TorrentId| a.list.get(*id).and_then(|s| s.queue_position).unwrap_or(u32::MAX);
        match id {
            cmd::UP | cmd::QUEUE_BOTTOM => ids.sort_by_key(|i| qpos(a, i)),
            cmd::DOWN | cmd::QUEUE_TOP => ids.sort_by_key(|i| std::cmp::Reverse(qpos(a, i))),
            _ => {}
        }
        let mut folder = None;
        for tid in ids {
            let t = a.handle.torrent(tid);
            match id {
                cmd::START => {
                    actions::start(&t);
                    set_paused(a, tid, false);
                }
                cmd::FORCE_START => {
                    actions::force_start(&t);
                    set_paused(a, tid, false);
                }
                cmd::PAUSE => {
                    actions::stop(&t);
                    set_paused(a, tid, true);
                }
                cmd::STOP => {
                    actions::stop(&t);
                    set_paused(a, tid, false);
                }
                cmd::RECHECK => {
                    // a held torrent is not started (D93): its check runs once the review lets it go
                    let stopped = a.list.get(tid).is_some_and(|s| s.flags.contains(TorrentFlags::PAUSED));
                    actions::recheck(&t, stopped && !a.checks.is_held(tid));
                    if stopped {
                        set_paused(a, tid, false);
                    }
                }
                cmd::REANNOUNCE => t.force_reannounce(),
                cmd::UP => t.queue_position(QueueMove::Up),
                cmd::DOWN => t.queue_position(QueueMove::Down),
                cmd::QUEUE_TOP => t.queue_position(QueueMove::Top),
                cmd::QUEUE_BOTTOM => t.queue_position(QueueMove::Bottom),
                cmd::OPEN_FOLDER if folder.is_none() && !crate::remote_ui::is_remote() => {
                    // a single file's name on disk while unfinished: `x.!ut` (D77)
                    folder = a
                        .list
                        .get(tid)
                        .and_then(|st| open_folder_target(&st.save_path, &st.name))
                        .map(|(save, target)| (save, detail::on_disk_path(&target)));
                }
                _ => {}
            }
        }
        a.handle.post_torrent_updates();
        let _ = a.prefs.save();
        folder
    })
    .flatten();
    if let Some((save_path, target)) = folder {
        unsafe { show_in_explorer(&target, &save_path) };
    }
}

/// What Open Folder selects: `<save path>\<name>`, or None when the name is more than one plain
/// path component (a magnet's `dn=` is the name until the metadata arrives; SEC-18), so the target
/// can never be a UNC share, another drive or a parent folder. Returns (save path, target).
fn open_folder_target(save_path: &str, name: &str) -> Option<(PathBuf, PathBuf)> {
    use std::path::Component;
    let save = PathBuf::from(save_path);
    if !save.is_absolute() {
        return None;
    }
    let mut parts = Path::new(name).components();
    let target = match (parts.next(), parts.next()) {
        (Some(Component::Normal(n)), None) => save.join(n),
        (None, _) => save.clone(),
        _ => return None,
    };
    Some((save, target))
}

/// Opens Explorer on `target`'s folder with it selected, or inside the save folder while the
/// target does not exist yet (selecting the save folder would show its parent). The shell takes
/// an item or a folder, not a command line, so nothing in the path is parsed as arguments.
unsafe fn show_in_explorer(target: &Path, save_path: &Path) {
    use windows_sys::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
    use windows_sys::Win32::UI::Shell::{
        ILCreateFromPathW, ILFree, SHOpenFolderAndSelectItems, ShellExecuteW,
    };
    unsafe {
        let com = CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) >= 0;
        let pidl = ILCreateFromPathW(wide(&target.to_string_lossy()).as_ptr());
        if !pidl.is_null() {
            SHOpenFolderAndSelectItems(pidl, 0, null(), 0);
            ILFree(pidl);
        } else {
            let (verb, folder) = (wide("explore"), wide(&save_path.to_string_lossy()));
            ShellExecuteW(null_mut(), verb.as_ptr(), folder.as_ptr(), null(), null(), SW_SHOWNORMAL);
        }
        if com {
            CoUninitialize();
        }
    }
}

/// The Files tab's row `row`: a file the fake download check's reasons name (D93), with them.
fn file_mark_at(a: &App, row: usize) -> Option<(Level, String)> {
    let file = a.detail.file_index(row)?;
    a.checks.file_mark(a.detail.id?, file as usize)
}

/// Why Suspicious? (D93): the reasons the fake download check gave for `id` and what to do. A
/// held torrent can skip the flagged files (when that leaves something it passes), download
/// anyway (asked again) or be removed; a marked one can lose its warning or be removed.
unsafe fn review_suspicious(hwnd: HWND, id: TorrentId) {
    use fake_hold::Choice;
    let Some(r) =
        with_app(|a| a.checks.review(id, a.list.get(id).map_or("", |st| st.name.as_str()))).flatten()
    else {
        return;
    };
    let labels: Vec<&str> = r.choices.iter().map(|(_, l)| *l).collect();
    // the files, those the reasons name first, under Show the Files
    let (files_label, files) = (r.files_label(), r.files_text());
    let more = (!r.files.is_empty()).then_some((files_label.as_str(), files.as_str()));
    let i =
        dialogs::warn_choose(hwnd, tr!(FcTitle), &r.heading, &r.reasons_text(), tr!(FcNote), &labels, more);
    let choice = r.choices[i].0;
    if choice == Choice::Anyway && !dialogs::confirm_risk(hwnd, &r.confirm_anyway()) {
        return;
    }
    with_app(|a| {
        match choice {
            // the files stay: nothing of a held torrent was downloaded, and a marked one's are
            // the user's to judge
            Choice::Remove => a.handle.remove_torrent(id, RemoveFlags::DELETE_PARTFILE),
            Choice::Close => return,
            _ => {
                let seed_only = a.scheduler.mode() == Mode::SeedOnly;
                if a.checks.choose(id, choice, &a.handle, seed_only) && choice != Choice::Clear {
                    set_paused(a, id, false);
                }
            }
        }
        let level = a.checks.level(id);
        a.list.set_fake_mark(id, level);
        if a.checks.save(&mut a.prefs) {
            save_prefs_now(a);
        }
        a.handle.post_torrent_updates();
    });
    unsafe { refresh_list() };
}

unsafe fn remove_selected(hwnd: HWND, delete_data: bool) {
    let ids = selected_ids();
    if ids.is_empty() {
        return;
    }
    let names =
        with_app(|a| ids.iter().filter_map(|id| a.list.get(*id).map(|s| s.name.clone())).collect::<Vec<_>>())
            .unwrap_or_default();
    let question = match (names.as_slice(), delete_data) {
        ([name], false) => tr!(AskRemove, name),
        ([name], true) => tr!(AskRemoveData, name),
        (_, false) => tr!(AskRemoveMany, count = names.len()),
        (_, true) => tr!(AskRemoveDataMany, count = names.len()),
    };
    let detail = if delete_data { tr!(RemoveDeletesData) } else { tr!(RemoveKeepsData) };
    let question = format!("{question}\n{detail}");
    let ask = with_app(|a| a.prefs.get_bool("ui.confirm_delete", true)).unwrap_or(true);
    if ask && !dialogs::confirm(hwnd, &question) {
        return;
    }
    // the part file only holds pieces of skipped files, useless without the torrent (as
    // qBittorrent and nox's Remove do)
    let flags = if delete_data { RemoveFlags::DELETE_FILES } else { RemoveFlags::DELETE_PARTFILE };
    with_app(|a| {
        for id in ids {
            a.handle.remove_torrent(id, flags);
        }
    });
}

fn torrent_path(s: &str) -> bool {
    let path = s.trim().trim_matches('"');
    !path.starts_with("magnet:")
        && !path.starts_with("http://")
        && !path.starts_with("https://")
        && Path::new(path).extension().is_some_and(|ext| ext.eq_ignore_ascii_case("torrent"))
}

/// Only separate shell opens need collecting. Explicit groups, picker selections
/// and drops already have a boundary, and links keep their own handling.
unsafe fn external_sources(hwnd: HWND, sources: &[String], first_count: usize) {
    if !sources.is_empty()
        && (sources.len() == 1 || sources.len() > first_count)
        && sources.iter().all(|s| torrent_path(s))
    {
        let queued = with_app(|a| {
            if unsafe { SetTimer(hwnd, TIMER_OPEN, rookparcel_frontend::batch::COLLECT_MS, None) } == 0 {
                return false;
            }
            a.opening.extend_from_slice(sources);
            true
        });
        if queued == Some(true) {
            return;
        }
    }
    unsafe { add_sources(hwnd, sources) };
}

fn known_hashes(list: &TorrentList) -> HashSet<String> {
    list.ids().filter_map(|id| list.get(id).map(|s| s.info_hashes.key_hex())).collect()
}

fn add_batch(hwnd: HWND, paths: Vec<PathBuf>) {
    let remote = crate::remote_ui::is_remote();
    let Some((show, setup, known, handle)) = with_app(|a| {
        let gui = GuiOptions::load(&a.prefs, &a.save_path);
        let setup = add::Setup::new(&gui, &a.prefs, a.list.labels().into_iter().map(|(l, _)| l).collect());
        (gui.show_batch_dialog, setup, known_hashes(&a.list), a.handle.clone())
    }) else {
        return;
    };
    let mut batch =
        rookparcel_frontend::batch::Batch::load(paths, setup, |key| known.contains(key), &handle, remote);
    drop(known);
    if show && !crate::add::batch::show(hwnd, &mut batch) {
        return;
    }
    let errors = with_app(|a| {
        if ui_lock::is_locked(&a.prefs) {
            return Vec::new();
        }
        let known = known_hashes(&a.list);
        let gui = GuiOptions::load(&a.prefs, &a.save_path);
        let (pending, mut errors) =
            batch.submit(&gui, &mut a.prefs, &mut a.checks, |key| known.contains(key));
        if !show {
            errors.extend(batch.skipped_errors());
        }
        for mut p in pending {
            if p.top {
                a.queue_top.insert(p.key);
            }
            a.scheduler.apply_to_new(&mut p.params);
            add_to_session(a, p.params);
        }
        save_prefs_now(a);
        errors
    });
    if let Some(errors) = errors.filter(|e| !e.is_empty()) {
        unsafe { show_or_hold(hwnd, Popup::Error(errors.join("\n"))) };
    }
}

/// Adds `.torrent` paths, `magnet:` links and `http(s)://` URLs. Locked (D69), they wait for the
/// PIN, which is asked for; one locked meanwhile (from the tray, during an Add dialog) holds
/// the rest without asking.
unsafe fn add_sources(hwnd: HWND, sources: &[String]) {
    let mut batched = false;
    for (i, s) in sources.iter().enumerate() {
        if batched && torrent_path(s) {
            continue;
        }
        let held = with_app(|a| {
            let locked = ui_lock::is_locked(&a.prefs);
            if locked {
                a.lock
                    .held
                    .hold_sources(sources[i..].iter().filter(|s| !batched || !torrent_path(s)).cloned());
            }
            locked
        });
        if held == Some(true) {
            if i == 0 {
                unsafe { PostMessageW(hwnd, WM_APP_UNLOCK, 0, 0) };
            }
            return;
        }
        if torrent_path(s) && sources[i + 1..].iter().any(|s| torrent_path(s)) {
            let paths = sources[i..]
                .iter()
                .filter(|s| torrent_path(s))
                .map(|s| PathBuf::from(s.trim().trim_matches('"')))
                .collect();
            add_batch(hwnd, paths);
            batched = true;
            continue;
        }
        let s = s.trim().trim_matches('"');
        if s.is_empty() {
            continue;
        }
        if s.starts_with("magnet:") {
            add_magnet(hwnd, s);
        } else if s.starts_with("http://") || s.starts_with("https://") {
            download_url(hwnd, s.to_owned());
        } else {
            match std::fs::read(s) {
                Ok(bytes) => add_torrent_file(hwnd, bytes),
                Err(e) => dialogs::error(hwnd, &tr!(ErrOpenFile, path = s, error = e)),
            }
        }
    }
}

fn add_params(_hwnd: HWND, source: TorrentSource, name: Option<String>) {
    with_app(|a| {
        let mut p = AddTorrentParams::new(source, a.save_path.clone());
        p.name = name;
        // Queued and auto-managed: µTorrent's Start (unless Preferences says otherwise).
        p.flags = TorrentFlags::DEFAULT;
        GuiOptions::load(&a.prefs, &a.save_path).apply_to_new(&mut p);
        a.scheduler.apply_to_new(&mut p);
        add_without_dialog(a, p);
    });
}

/// A magnet link. With the Add New Torrent dialog on, the magnet joins the session in upload
/// mode to fetch its metadata, and the dialog opens once the file list is known
/// ([`add::AwaitingMetadata`], `WM_APP_MAGNET`); otherwise it is added directly.
fn add_magnet(hwnd: HWND, uri: &str) {
    let show = with_app(|a| GuiOptions::load(&a.prefs, &a.save_path).show_add_dialog).unwrap_or(false);
    let key = match rookparcel_core::metainfo::parse_magnet_uri(uri) {
        Ok(m) if show => m.info_hashes.key_hex(),
        // the engine reports a broken link
        _ => return add_params(hwnd, TorrentSource::Magnet(uri.to_owned()), None),
    };
    let known = with_app(|a| {
        let st = a.list.ids().find_map(|id| a.list.get(id).filter(|s| s.info_hashes.key_hex() == key));
        st.map(|s| s.name.clone())
    })
    .flatten();
    if let Some(name) = known {
        dialogs::info(hwnd, &tr!(InfoAlreadyInList, name));
        return;
    }
    with_app(|a| {
        let save_path = a.save_path.clone();
        let mut p = AddTorrentParams::new(TorrentSource::Magnet(uri.to_owned()), save_path.clone());
        p.flags = TorrentFlags::DEFAULT;
        GuiOptions::load(&a.prefs, &a.save_path).apply_to_new(&mut p);
        a.scheduler.apply_to_new(&mut p);
        add::AwaitingMetadata::prepare(&mut p);
        a.awaiting.insert(&mut a.prefs, &key, &save_path);
        if let Err(e) = a.prefs.save() {
            a.detail.push_log(format!("{} {}", now_hms(), tr!(LogPrefsNotSaved, error = e)));
        }
        add_to_session(a, p);
    });
}

/// `WM_APP_MAGNET`: the Add New Torrent dialog for each magnet whose metadata arrived, one at a
/// time. OK gives the torrent the choices and starts it (or leaves it stopped); Cancel removes
/// it with its part file (nothing else was written).
unsafe fn magnet_dialogs(hwnd: HWND) {
    loop {
        let next = with_app(|a| {
            if a.awaiting_dialog {
                return None;
            }
            // locked during the last dialog (D69): the next ones wait for the PIN
            if ui_lock::is_locked(&a.prefs) {
                a.lock.held.push(Popup::Magnet);
                return None;
            }
            let key = a.awaiting.ready().into_iter().next()?;
            let w = a.awaiting.get(&key)?.clone();
            let gui = GuiOptions::load(&a.prefs, &a.save_path);
            let labels = a.list.labels().into_iter().map(|(l, _)| l).collect();
            let setup = add::Setup::for_magnet(&gui, &a.prefs, labels, &w.save_path);
            a.awaiting_dialog = true;
            Some((key, w, setup))
        })
        .flatten();
        let Some((key, w, setup)) = next else { return };
        let (Some(id), Some(ti)) = (w.id, w.ti.clone()) else { return };
        let fake_check = setup.fake_check;
        // the dialog runs its own message loop; nothing is borrowed across it
        let shown = crate::add::show(hwnd, &ti, setup);
        with_app(|a| {
            a.awaiting_dialog = false;
            a.awaiting.finish(&mut a.prefs, &key);
            crate::add::remember(&mut a.prefs, &shown);
            match shown.choice {
                Some(c) => {
                    add::remember_dir(&mut a.prefs, &c.save_path);
                    if !c.label.is_empty() {
                        a.prefs.set(&format!("torrent.{key}.label"), &c.label);
                        a.list.set_label(id, &c.label);
                    }
                    let seed_only = a.scheduler.mode() == Mode::SeedOnly;
                    c.apply_to_torrent(&a.handle.torrent(id), &ti, &w.save_path, seed_only);
                    // what the fake download check finds in the files chosen only marks it (D93)
                    if fake_check && !crate::remote_ui::is_remote() {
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
            if let Err(e) = a.prefs.save() {
                a.detail.push_log(format!("{} {}", now_hms(), tr!(LogPrefsNotSaved, error = e)));
            }
        });
    }
}

/// A `.torrent`'s contents, through the Add New Torrent dialog unless Preferences turned it off
/// (files the engine cannot read are handed to it anyway, so it reports why).
fn add_torrent_file(hwnd: HWND, bytes: Vec<u8>) {
    let Some((show, setup)) = with_app(|a| {
        let gui = GuiOptions::load(&a.prefs, &a.save_path);
        let setup = add::Setup::new(&gui, &a.prefs, a.list.labels().into_iter().map(|(l, _)| l).collect());
        (gui.show_add_dialog, setup)
    }) else {
        return;
    };
    let ti = match TorrentInfo::from_bytes(&bytes) {
        Ok(ti) if show => ti,
        _ => return add_params(hwnd, TorrentSource::TorrentFile(bytes), None),
    };
    let key = ti.info_hashes().key_hex();
    let known =
        with_app(|a| a.list.ids().any(|id| a.list.get(id).is_some_and(|s| s.info_hashes.key_hex() == key)));
    if known == Some(true) {
        dialogs::info(hwnd, &tr!(InfoAlreadyInList, name = ti.name()));
        return;
    }
    let setup_check = setup.fake_check;
    // the dialog runs its own message loop; nothing is borrowed across it
    let shown = crate::add::show(hwnd, &ti, setup);
    with_app(|a| {
        crate::add::remember(&mut a.prefs, &shown);
        let Some(choice) = shown.choice else {
            if let Err(e) = a.prefs.save() {
                a.detail.push_log(format!("{} {}", now_hms(), tr!(LogPrefsNotSaved, error = e)));
            }
            return;
        };
        add::remember_dir(&mut a.prefs, &choice.save_path);
        // what the fake download check finds in the files chosen only marks it (D93), once the
        // engine has it
        if setup_check && !crate::remote_ui::is_remote() {
            let v = fake_hold::verdict_of(&ti, &choice.file_priorities);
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
        if let Err(e) = a.prefs.save() {
            a.detail.push_log(format!("{} {}", now_hms(), tr!(LogPrefsNotSaved, error = e)));
        }
        let mut p = AddTorrentParams::new(TorrentSource::TorrentFile(bytes), a.save_path.clone());
        p.flags = TorrentFlags::DEFAULT;
        GuiOptions::load(&a.prefs, &a.save_path).apply_to_new(&mut p);
        a.scheduler.apply_to_new(&mut p);
        choice.apply_to(&ti, &mut p);
        add_to_session(a, p);
    });
}

/// Options → Preferences. OK and Apply store the options and apply them without a restart.
unsafe fn show_preferences(hwnd: HWND) {
    unsafe { show_preferences_at(hwnd, 0) }
}

/// Preferences at `page` (`preferences::PAGES` index).
unsafe fn show_preferences_at(hwnd: HWND, page: usize) {
    let Some(mut opts) = with_app(|a| {
        // the drop-down lists the adapters known now; the answer refills it (D54)
        a.handle.post_network_adapters();
        Options::load(&a.prefs, &a.save_path)
    }) else {
        return;
    };
    opts.gui.language = language_choice();
    let dir = data_dir();
    // the dialog runs its own message loop; the hooks borrow the app only while they run
    let hooks = crate::preferences::Hooks {
        apply: Box::new(|o: &Options| {
            with_app(|a| {
                apply_options(a, o);
                confirm_settings(a);
            });
            sync_peer_flags();
        }),
        reload_ip_filter: Box::new(|path: &Path| {
            with_app(|a| {
                let r = a.handle.load_ip_filter(path).map_err(|e| e.to_string());
                log_ip_filter(a, path, &r);
                r.map(|c| c.rules)
            })
            .unwrap_or_else(|| Err(tr!(ErrNotRunning).to_owned()))
        }),
        integration: Box::new(|change| {
            if STORE {
                return Ok(integration::Status::default());
            }
            let (keys, exe) = (Keys::user(), exe_path());
            match change {
                None => Ok(integration::read(&keys, &exe, profile::current().name.as_deref())),
                Some((old, new)) => {
                    integration::write(&keys, &exe, profile::current().name.as_deref(), old, new)
                        .map_err(|e| e.to_string())
                }
            }
        }),
        webui: Box::new(|edit: Option<&Edit>| {
            with_app(|a| match edit {
                None => web_view(a),
                Some(e) => apply_web(a, e),
            })
            .unwrap_or_default()
        }),
        // Update Now fetches with the page's fields as they stand; the timer takes the answer
        tracker_list: Box::new(|c: &tracker_list::Config, update: bool| {
            with_app(|a| {
                let Some(t) = a.trackers.as_mut() else { return String::new() };
                if update {
                    t.configure(c.clone());
                    t.refresh_now();
                }
                t.status_for(c.from_url, &c.url)
            })
            .unwrap_or_default()
        }),
        // Update Now fetches with the page's IP filter fields as they stand, as the Trackers
        // page's; the timer takes the answer (D75). Fields not applied yet are a trial: its
        // list is shown on the page but neither reaches the engine nor replaces the kept copy
        // until OK or Apply stores them, so Cancel leaves both as they were (F2)
        ip_list: Box::new(|ask: crate::preferences::IpListAsk<'_>| {
            with_app(|a| {
                let demo = a.demo;
                let Some(l) = a.ip_list.as_mut() else { return String::new() };
                ip_list_ask(l, &ask, demo)
            })
            .unwrap_or_default()
        }),
        // the UI Lock page (D71): saved at once, never on OK
        ui_lock: Box::new(move |owner, act| unsafe { ui_lock_page(hwnd, owner, act) }),
        // the Transfer Cap page (D108): the engine's at once, never on OK
        transfer_cap: Box::new(|act| {
            use crate::preferences::CapAct;
            with_app(|a| match act {
                CapAct::History => a.handle.post_usage_history(),
                CapAct::Reset => a.handle.reset_usage(),
                CapAct::Resume => a.handle.ignore_transfer_cap(),
            });
        }),
    };
    if crate::preferences::show_at(hwnd, opts, &dir, hooks, page) {
        unsafe { update_menu(hwnd) };
    }
    // what Update Now tried without OK or Apply ends with the dialog: the stored fields again
    // (an IP filter trial is dropped; its rules never reached the engine, F2)
    with_app(|a| {
        let gui = GuiOptions::load(&a.prefs, &a.save_path);
        configure_tracker_list(a, &gui);
        configure_ip_list(a, &gui);
    });
}

/// The BitTorrent page's IP filter line, and its Update Now (`ask.update`) with the page's
/// fields as they stand: a trial of fields not stored yet, a plain refresh of the stored ones
/// (`IpFilterList::try_config`). A demo's list is never fetched from the web.
fn ip_list_ask(l: &mut IpFilterList, ask: &crate::preferences::IpListAsk<'_>, demo: bool) -> String {
    if ask.update {
        l.try_config(ip_filter_list::Config {
            enabled: ask.enabled,
            from_url: ask.from_url && !demo,
            url: ask.url.trim().to_owned(),
        });
    }
    l.status_for(ask.from_url, ask.url)
}

/// The Setup Guide's options (D53): as stored, with the associations and autostart as the
/// registry has them.
fn guide_options(prefs: &Prefs, download_dir: &str) -> (Options, Integration) {
    let mut opts = Options::load(prefs, download_dir);
    let set = if STORE {
        Integration::default()
    } else {
        integration::read(&Keys::user(), &exe_path(), profile::current().name.as_deref()).set
    };
    opts.integration = set;
    (opts, set)
}

/// Writes the guide's associations and autostart where they changed; a failure is told.
fn write_guide_integration(owner: HWND, old: &Integration, new: &Integration) {
    if STORE || old.normalized() == new.normalized() {
        return;
    }
    let r = integration::write(&Keys::user(), &exe_path(), profile::current().name.as_deref(), old, new);
    if let Err(e) = r {
        dialogs::error(owner, &tr!(ErrIntegration, error = e));
    }
}

/// What's New (D105): after an update the features newer than `seen` worth a look, held until
/// the window shows; Help > What's New (`None`) every one. Finish stores and applies the answers
/// as Preferences' OK does; either way this version's features are seen from now on, here or,
/// in a remote window, on the server (where the Web UI and other windows ask no more).
unsafe fn show_whats_new(hwnd: HWND, seen: Option<&str>) {
    let Some((opts, _)) = with_app(|a| guide_options(&a.prefs, &a.save_path)) else {
        return;
    };
    let entries = match seen {
        Some(seen) => whats_new::pending(seen, &opts),
        None => whats_new::all(),
    };
    if !entries.is_empty() {
        let guide = rookparcel_frontend::setup_guide::Guide::whats_new(&entries);
        let pages = rookparcel_frontend::setup_guide::Guide::whats_new(&entries).pages;
        if let Some(new) = crate::setup_guide::show_guide(hwnd, opts.clone(), guide) {
            // what changed meanwhile (a limit from the tray, a browser) stays
            with_app(|a| {
                let now = Options::load(&a.prefs, &a.save_path);
                apply_options(a, &rookparcel_frontend::setup_guide::rebase(&pages, &opts, &new, &now));
            });
            unsafe { update_menu(hwnd) };
        }
    }
    with_app(mark_whats_new_seen);
}

/// This version's features as seen (D105): in a remote window the server keeps it, else the
/// window's own settings.
fn mark_whats_new_seen(a: &mut App) {
    if crate::remote_ui::is_remote() {
        let server = crate::remote_ui::get().map(|r| r.hello.whats_new_seen.as_str()).unwrap_or("");
        a.handle.whats_new_seen(&whats_new::seen_now(server));
    } else if whats_new::mark_seen(&mut a.prefs) {
        if let Err(e) = a.prefs.save() {
            a.detail.push_log(format!("{} {}", now_hms(), tr!(LogPrefsNotSaved, error = e)));
        }
    }
}

/// Options → Setup Guide (D53): Finish stores and applies the answers as Preferences' OK does.
unsafe fn show_setup_guide(hwnd: HWND) {
    let Some((opts, old)) = with_app(|a| guide_options(&a.prefs, &a.save_path)) else {
        return;
    };
    let features = Features { desktop: !STORE && !crate::remote_ui::is_remote(), ..Features::default() };
    if let Some(new) = crate::setup_guide::show(hwnd, opts.clone(), features) {
        write_guide_integration(hwnd, &old, &new.integration);
        // what changed meanwhile (a limit from the tray, a browser) stays
        let pages = rookparcel_frontend::setup_guide::pages(features);
        with_app(|a| {
            let now = Options::load(&a.prefs, &a.save_path);
            apply_options(a, &rookparcel_frontend::setup_guide::rebase(&pages, &opts, &new, &now));
        });
        unsafe { update_menu(hwnd) };
    }
}

/// The window follows a flipped theme (D64): the caption, the popups, the controls, the drawn
/// panels (they ask `theme::draw()` at each paint) and, through [`apply_dpi`], every icon set and
/// menu bitmap (they come in a light and a dark palette); the dialogs come with their own slice.
unsafe fn apply_theme(hwnd: HWND) {
    unsafe {
        crate::theme::theme_window(hwnd);
        with_app(|a| theme_controls(a));
        if let Some(dpi) = with_app(|a| a.dpi) {
            apply_dpi(hwnd, dpi);
        }
        RedrawWindow(hwnd, null(), null_mut(), RDW_INVALIDATE | RDW_ERASE | RDW_FRAME | RDW_ALLCHILDREN);
        DrawMenuBar(hwnd);
        // the open dialogs follow
        crate::theme::broadcast(hwnd);
    }
}

/// Another icon pack (D91): every image list and menu bitmap again, from the pack, through
/// [`apply_dpi`] as a theme switch does. The menu bitmaps of the old pack go once the menu bar
/// has new ones; the popup menus are built anew each time they open.
unsafe fn apply_icons(hwnd: HWND) {
    unsafe {
        let Some(dpi) = with_app(|a| a.dpi) else { return };
        let old = icons::take_menu_bitmaps();
        apply_dpi(hwnd, dpi);
        for b in old {
            DeleteObject(b);
        }
        RedrawWindow(hwnd, null(), null_mut(), RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN);
        DrawMenuBar(hwnd);
    }
}

/// The main window's controls follow the mode (D64): the torrent list and its header, the
/// category tree, the Files tab's filter, button and check box, the status bar.
fn theme_controls(a: &App) {
    use crate::theme::{Kind, theme_control, tooltip};
    unsafe {
        crate::theme::list(a.lv);
        crate::theme::tree(a.tree);
        theme_control(a.search, Kind::Cfd);
        theme_control(a.files_filter, Kind::Cfd);
        theme_control(a.files_clear, Kind::Explorer);
        theme_control(a.detail_view, Kind::Explorer);
        crate::theme::status_bar(a.status);
        crate::theme::tab_control(a.tabs);
        for page in Page::ALL.into_iter().filter(|p| p.is_list()) {
            crate::theme::list(a.pages[page.index()]);
        }
        crate::theme::list(a.piece_list);
        // the Speed tab's drop-down and its list, as the dialogs' combo boxes
        crate::theme::theme_by_class(a.speed_combo);
        let search_menu = GetDlgItem(a.hwnd, IDC_SEARCH_MENU as i32);
        tooltip(a.toolbar, TB_GETTOOLTIPS);
        tooltip(search_menu, TB_GETTOOLTIPS);
        tooltip(a.lv, LVM_GETTOOLTIPS);
        tooltip(a.tree, TVM_GETTOOLTIPS);
        // the tooltips of the header, the tree's buttons, the Files filter's × and View ▾
        crate::help::theme_control_tips();
    }
}

/// Preferences' OK or Apply (D70): the user saw the settings and confirmed them. After
/// [`apply_options`], so the engine has the new settings and IP filter before a held start goes
/// on; never the Setup Guide or the hosted Web UI's changes.
fn confirm_settings(a: &mut App) {
    rookparcel_frontend::guard::confirm(&mut a.prefs);
    if let Err(e) = a.prefs.save() {
        a.detail.push_log(format!("{} {}", now_hms(), tr!(LogPrefsNotSaved, error = e)));
    }
    a.handle.hold_transfers(false);
}

/// Stores `o` and hands it to the engine and the window.
fn apply_options(a: &mut App, o: &Options) {
    let old = Options::load(&a.prefs, &a.save_path);
    apply_options_from(a, &old, o);
}

/// [`apply_options`] with `old` as the options in force before it: what differs changes.
fn apply_options_from(a: &mut App, old: &Options, o: &Options) {
    // issue #42: a new period length ends the one under way
    if let Some(line) = a.block_log.set_minutes(o.settings.ip_filter_log_minutes, std::time::Instant::now()) {
        a.detail.push_log(format!("{} {line}", now_hms()));
    }
    a.listen.set_configured(settings::listen_port(&o.settings));
    o.store(&mut a.prefs);
    if let Err(e) = a.prefs.save() {
        a.detail.push_log(format!("{} {}", now_hms(), tr!(LogPrefsNotSaved, error = e)));
    }
    if crate::remote_ui::is_remote() && o.gui.language != language_choice() {
        let mut base = Prefs::load(base_data_dir().join("rookparcel.ini"));
        match o.gui.language.trim() {
            "" => base.remove("ui.language"),
            code => base.set("ui.language", code),
        }
        if let Err(e) = base.save() {
            a.detail.push_log(format!("{} {}", now_hms(), tr!(LogPrefsNotSaved, error = e)));
        }
    }
    a.save_path = o.gui.download_dir.clone();
    // the title gains or loses the speeds now, not at the next second
    a.title_speed = o.gui.title_speed;
    sync_title(a);
    if o.gui.alternate_rows != old.gui.alternate_rows {
        // every list repaints with the new shading (deferred: the state is borrowed here)
        controls::set_alternate_rows(o.gui.alternate_rows);
        unsafe { RedrawWindow(a.hwnd, null(), null_mut(), RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN) };
    }
    if o.gui.theme != old.gui.theme
        && crate::theme::set_preference(crate::theme::Mode::from_key(&o.gui.theme))
    {
        // the window re-themes itself once the state is released (D64)
        unsafe { PostMessageW(a.hwnd, crate::theme::WM_APP_THEME, 0, 0) };
    }
    if o.gui.icon_pack != old.gui.icon_pack {
        // the new pack's icons at once (D91), drawn once the state is released
        if icon_pack::select(&o.gui.icon_pack) {
            unsafe { PostMessageW(a.hwnd, WM_APP_ICONS, 0, 0) };
        }
        for line in icon_pack::take_notices() {
            a.detail.push_log(format!("{} {line}", now_hms()));
        }
    }
    a.schedule = o.gui.schedule.clone();
    run_scheduler(a, Some(o));
    configure_tracker_list(a, &o.gui);
    if let Some(r) = a.run_program.as_mut() {
        // programs already waiting still run; the next torrent gets the new lines (D67)
        let (added, finished) = o.gui.run_commands();
        r.set(added, finished);
    }
    o.gui.update_move_completed(&mut a.move_completed);
    a.seeding_goal = o.gui.seeding_goal();
    a.torrent_folders = o.gui.torrent_folders.clone();
    a.updates.set_automatic(o.gui.check_updates, std::time::Instant::now());
    a.update_beta = o.gui.update_beta;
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
    // the list from the web follows the new fields (D75; an applied Update Now trial becomes
    // the kept copy), before the filter is loaded
    configure_ip_list(a, &o.gui);
    // peer countries (D82); the flags follow outside the borrow, or at the next tick
    configure_geoip(a, &o.gui);
    // D111: a downloaded language is fetched now, for the next start
    if let Some(d) = a.languages.as_mut() {
        d.configure(&o.gui.language, &lang::system_languages());
    }
    let dir = data_dir();
    if ip_filter_source(&o.gui, &dir) != ip_filter_source(&old.gui, &dir) {
        if o.gui.ip_filter {
            load_ip_filter(a, &o.gui);
        } else {
            a.handle.set_ip_filter(IpFilter::new());
            a.detail.push_log(format!("{} {}", now_hms(), tr!(LogIpFilterOff)));
        }
    }
}

/// Preferences > Web UI as the page shows it: the stored setup, whether a login is stored and
/// where the server stands. A remote window serves nothing.
fn web_view(a: &App) -> WebView {
    if crate::remote_ui::is_remote() {
        return WebView { status: WebStatus::Unavailable, ..WebView::default() };
    }
    WebView {
        setup: WebSetup::load(&a.prefs),
        has_password: webui_host::has_password(&a.prefs),
        has_api_key: webui_host::has_api_key(&a.prefs),
        status: a.web_status.clone(),
    }
}

/// Preferences > Web UI's Apply: stores the setup (a new password and API key hashed), then
/// restarts the server as asked (the hosted server reads the key's hash from its options).
fn apply_web(a: &mut App, e: &Edit) -> WebView {
    if crate::remote_ui::is_remote() {
        return web_view(a);
    }
    e.setup.store(&mut a.prefs, e.password.as_deref(), e.api_key.as_deref());
    if let Err(err) = a.prefs.save() {
        a.detail.push_log(format!("{} {}", now_hms(), tr!(LogPrefsNotSaved, error = err)));
    }
    stop_web(a);
    if e.setup.enabled {
        start_web(a);
    }
    web_view(a)
}

/// Starts the Web UI over this window's engine from the stored setup; from now on the
/// preferences are mirrored into it ([`sync_web`]) and what a browser changes comes back
/// through `WM_APP_WEBUI`.
fn start_web(a: &mut App) {
    stop_web(a);
    let setup = WebSetup::load(&a.prefs);
    let settings = Options::load(&a.prefs, &a.save_path).settings;
    a.prefs.track_changes();
    let started = webui_host::start(
        &setup,
        &a.prefs,
        settings,
        &a.save_path,
        &data_dir(),
        a.handle.clone(),
        a.web_host.clone(),
        a.rss.clone(),
    );
    a.web_status = match started {
        Ok(w) => {
            let url = w.url();
            a.web = Some(w);
            WebStatus::Running(url)
        }
        Err(e) => {
            a.prefs.stop_tracking();
            WebStatus::Failed(e)
        }
    };
    a.detail.push_log(format!("{} {}", now_hms(), a.web_status.text()));
}

/// Stops the Web UI; nothing is mirrored any more.
fn stop_web(a: &mut App) {
    if let Some(w) = a.web.take() {
        w.stop();
        a.prefs.stop_tracking();
        a.web_status = WebStatus::Off;
        a.detail.push_log(format!("{} {}", now_hms(), a.web_status.text()));
    }
}

/// Hands the Web UI what changed in the preferences since the last time (a label, a pause
/// mark, a seeding goal, Preferences > OK): its mirror follows. Once a second and after every
/// alert batch.
fn sync_web(a: &mut App) {
    let Some(w) = &a.web else { return };
    // the lock's keys are the window's own (D69): the Web UI has its own login
    let changes = ui_lock::without_lock_keys(a.prefs.take_changes());
    if !changes.is_empty() {
        w.options_changed(&changes);
    }
}

/// `WM_APP_WEBUI`: what a browser changed through the Web UI (its host's queue). The keys go
/// into the preferences without being mirrored back, a label, a pause mark or tags (D76) into
/// the list as well ([`apply_web_change`]), and anything the Preferences dialog edits is applied
/// as its OK would. A label for a
/// torrent not seen yet (one the browser is adding) waits in the preferences for its first
/// sight.
fn on_web_changes() {
    let Some(changes) = with_app(|a| a.web_host.take()) else { return };
    // a browser never sets or removes the windows' PIN (D69)
    let changes = ui_lock::without_lock_keys(changes);
    if changes.is_empty() {
        return;
    }
    let sources = changes.iter().any(|(k, _)| k.starts_with("search."));
    with_app(|a| {
        let before = Options::load(&a.prefs, &a.save_path);
        a.prefs.apply_changes(&changes);
        for (k, v) in &changes {
            apply_web_change(&mut a.list, &a.keys, k, v.as_deref());
        }
        // Why Suspicious? answered in the browser (D93): carried out here, the mark written
        // back (saved below with the rest)
        for (k, v) in &changes {
            // a torrent the browser added, checked there and held or waiting in upload mode:
            // followed here from now on as one of ours
            let fake_key = k.strip_prefix("torrent.").and_then(|r| r.strip_suffix(".fake"));
            if fake_key.is_some() {
                // whatever the browser wrote, the marks are written back as they stand here
                a.checks.rewrite();
            }
            if let (Some(key), Some(value)) = (fake_key, v.as_deref()) {
                let id = a.keys.get(key).copied();
                if a.checks.adopt(key, value, id) {
                    if let Some(id) = id {
                        a.list.set_fake_mark(id, a.checks.level(id));
                    }
                    continue;
                }
            }
            let Some((key, choice)) = fake_hold::web_choice(k, v.as_deref()) else { continue };
            let seed_only = a.scheduler.mode() == Mode::SeedOnly;
            if let Some((id, changed)) = a.checks.choose_from_web(key, choice, &a.handle, seed_only) {
                if changed && choice != fake_hold::Choice::Clear {
                    set_paused(a, id, false);
                }
                let level = a.checks.level(id);
                a.list.set_fake_mark(id, level);
                a.handle.post_torrent_updates();
            }
        }
        a.checks.save(&mut a.prefs);
        let after = Options::load(&a.prefs, &a.save_path);
        if after != before {
            apply_options_from(a, &before, &after);
        } else if let Err(e) = a.prefs.save() {
            a.detail.push_log(format!("{} {}", now_hms(), tr!(LogPrefsNotSaved, error = e)));
        }
    });
    unsafe {
        refresh_list();
        update_tree();
        if sources {
            // a browser changed the search sources: the drop-down and the search windows
            search_sources_changed();
        }
    }
}

/// A preference the Web UI changed (`key` to `value`, `None`: removed), into the list when it
/// is a torrent's label, pause mark or tags, or the known tags (D76); `keys` finds a torrent by
/// its `InfoHashes::key_hex` (one not seen yet takes its values at its first sight).
fn apply_web_change(
    list: &mut TorrentList,
    keys: &HashMap<String, TorrentId>,
    key: &str,
    value: Option<&str>,
) {
    if key == tags::KNOWN_KEY || tags::key_of(key).is_some() {
        tags::apply_change(list, key, value, |k| keys.get(k).copied());
        return;
    }
    let Some(rest) = key.strip_prefix("torrent.") else { return };
    if let Some(&id) = rest.strip_suffix(".label").and_then(|k| keys.get(k)) {
        list.set_label(id, value.unwrap_or(""));
    } else if let Some(&id) = rest.strip_suffix(".paused").and_then(|k| keys.get(k)) {
        list.set_user_paused(id, value == Some("1"));
    }
}

/// Loads the configured block list (`ipfilter.dat` in the settings folder by default), or the
/// copy kept of the list from the web (D75). With nothing fetched from that address yet (a
/// copy of another address is not its list) the rules in force stay, none at start: the fetch
/// brings the new ones, and the Logger says so.
fn load_ip_filter(a: &mut App, gui: &GuiOptions) {
    let Some(path) = ip_filter_list::list_file(gui, &data_dir()) else {
        if let Some(line) = ip_filter_list::not_loaded_line(gui) {
            a.detail.push_log(format!("{} {line}", now_hms()));
        }
        return;
    };
    let r = a.handle.load_ip_filter(&path).map_err(|e| e.to_string());
    log_ip_filter(a, &path, &r);
}

/// What tells whether the IP filter's rules come from elsewhere now: the switch, the file and
/// the list from the web with its address.
fn ip_filter_source(gui: &GuiOptions, dir: &Path) -> (bool, PathBuf, bool, String) {
    (gui.ip_filter, gui.ip_filter_file(dir), gui.ip_filter_from_url, gui.ip_filter_url.trim().to_owned())
}

/// The IP filter list's preferences (D75). A demo's list is never fetched from the web.
fn ip_list_config(gui: &GuiOptions, demo: bool) -> ip_filter_list::Config {
    let c = ip_filter_list::Config::of(gui);
    ip_filter_list::Config { from_url: c.from_url && !demo, ..c }
}

/// The IP filter's list from the web follows the preferences (D75): a new address is fetched by
/// the timer; the copy kept of another stays, unused, until a list of the new one is saved.
fn configure_ip_list(a: &mut App, gui: &GuiOptions) {
    let demo = a.demo;
    if let Some(l) = a.ip_list.as_mut() {
        l.configure(ip_list_config(gui, demo));
    }
}

/// Once a second: takes a finished fetch of the IP filter's list and starts one that is due (on
/// the list's own thread, through the proxy the feeds use); the engine gets each new list.
fn ip_list_timer(a: &mut App) {
    let Some(l) = a.ip_list.as_mut() else { return };
    let (prefs, save_path) = (&a.prefs, &a.save_path);
    let lines = l.tick(|| FetchProxy::from_settings(&Options::load(prefs, save_path).settings));
    if let Some(f) = l.take_filter() {
        a.handle.set_ip_filter(f);
    }
    for line in lines {
        a.detail.push_log(format!("{} {line}", now_hms()));
    }
}

/// Peer countries follow `peers.resolve_country` (D82): on, the kept database is loaded and a
/// fetch may be due; off, the table goes. [`sync_peer_flags`] then shows or hides the flags.
fn configure_geoip(a: &mut App, gui: &GuiOptions) {
    if let Some(g) = a.geoip.as_mut() {
        g.configure(gui.resolve_country);
    }
}

/// Once a second: takes a finished download of the country database and starts one that is
/// due (on its own thread, through the proxy the feeds use), as [`ip_list_timer`] does.
fn geoip_timer(a: &mut App) {
    let Some(g) = a.geoip.as_mut() else { return };
    let (prefs, save_path) = (&a.prefs, &a.save_path);
    let lines = g.tick(|| FetchProxy::from_settings(&Options::load(prefs, save_path).settings));
    for line in lines {
        a.detail.push_log(format!("{} {line}", now_hms()));
    }
}

/// Once a second: a downloaded language that is due (D111), through the feeds' proxy.
fn languages_timer(a: &mut App) {
    let Some(d) = a.languages.as_mut() else { return };
    let (prefs, save_path) = (&a.prefs, &a.save_path);
    let lines = d.tick(|| FetchProxy::from_settings(&Options::load(prefs, save_path).settings));
    for line in lines {
        a.detail.push_log(format!("{} {line}", now_hms()));
    }
}

/// The Peers tab's flags follow the country table (D82): the flags are given to the list when
/// a table appears and taken away when it goes (so an address has no empty room before it),
/// and the rows are drawn again whenever the table changes. Outside any `with_app`.
fn sync_peer_flags() {
    let Some((lv, list, now, changed)) = with_app(|a| {
        let now = a.geoip.as_ref().and_then(|g| g.table()).map_or(0, |t| Arc::as_ptr(t) as usize);
        let was = std::mem::replace(&mut a.flags_table, now);
        (a.pages[Page::Peers.index()], a.flags, now, was != now)
    }) else {
        return;
    };
    if !changed || lv.is_null() {
        return;
    }
    unsafe {
        controls::set_small_images(lv, if now != 0 { list } else { 0 });
        InvalidateRect(lv, null(), 1);
    }
}

/// A Peers row's image in the IP column: its country's flag (`Country::index()` in
/// [`icons::flag_images`]), or none.
fn peer_flag_image(country: Option<Country>) -> i32 {
    country.map_or(I_IMAGENONE, |c| c.index() as i32)
}

/// Turns peer countries on or off from the Peers tab's menu (D82): stored, and the database
/// and the flags follow at once.
fn set_resolve_country(on: bool) {
    with_app(|a| {
        a.prefs.set_bool("peers.resolve_country", on);
        save_prefs_now(a);
        if let Some(g) = a.geoip.as_mut() {
            g.configure(on);
        }
    });
    sync_peer_flags();
}

fn log_ip_filter(a: &mut App, path: &Path, r: &Result<rookparcel_core::IpFilterCounts, String>) {
    for line in ip_filter_log::load_lines(path.display(), r) {
        a.detail.push_log(format!("{} {line}", now_hms()));
    }
}

/// File → Create New Torrent; with "Start seeding" the new torrent is added with the source's
/// folder as its save path (the files are checked, then it seeds).
unsafe fn create_torrent(hwnd: HWND) {
    let Some(mut r) = with_app(|a| create::Remembered::load(&a.prefs)) else { return };
    // the dialog runs its own message loop; nothing is borrowed across it
    let done = crate::create::show(hwnd, &mut r);
    with_app(|a| r.store(&mut a.prefs));
    let Some(done) = done else { return };
    if let Some(save) = done.seed_from {
        with_app(|a| add_to_session(a, create::seed_params(done.created.bytes, &save)));
    }
}

/// Fetches a `.torrent` over HTTP(S) on a worker thread with the engine's HTTP client
/// (`fetch::http_get`: our User-Agent, redirects followed, through the session's proxy when it
/// carries tracker connections, as the RSS Downloader's fetches do), then posts the result back
/// to the window (`WM_APP_URL`).
fn download_url(hwnd: HWND, url: String) {
    let target = hwnd as isize;
    let proxy = with_app(|a| rss_proxy(a)).flatten();
    std::thread::spawn(move || {
        let data = fetch_torrent(&url, proxy);
        crate::posted::post::<UrlResult>(target as HWND, WM_APP_URL, 0, UrlResult { url, data });
    });
}

/// `GET url`: the body, or the `magnet:` link an indexer redirected to.
fn fetch_torrent(url: &str, proxy: Option<FetchProxy>) -> Result<UrlBody, String> {
    let opts = rookparcel_core::fetch::FetchOptions { proxy, ..Default::default() };
    let r = rookparcel_core::fetch::http_get(url, &opts).map_err(|e| e.to_string())?;
    match r.redirect() {
        Some(to) if to.trim_start().starts_with("magnet:") => Ok(UrlBody::Magnet(to.trim().to_owned())),
        // a redirect `fetch` does not follow, to something that is neither http(s) nor magnet
        Some(to) => Err(format!("HTTP {} -> {to}", r.status)),
        None => Ok(UrlBody::Torrent(r.body)),
    }
}

/// `WM_APP_URL`: adds what the download gave, or says why it failed.
fn url_done(hwnd: HWND, r: UrlResult) {
    match r.data {
        Ok(UrlBody::Torrent(bytes)) => add_torrent_file(hwnd, bytes),
        Ok(UrlBody::Magnet(uri)) => add_magnet(hwnd, &uri),
        Err(e) => url_error(hwnd, &tr!(ErrDownloadUrl, url = r.url, error = e)),
    }
}

#[cfg(not(test))]
fn url_error(hwnd: HWND, text: &str) {
    dialogs::error(hwnd, text);
}

#[cfg(test)]
thread_local! {
    /// The errors `url_error` would have shown (no message box in a test).
    static URL_ERRORS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

#[cfg(test)]
fn url_error(_: HWND, text: &str) {
    URL_ERRORS.with(|e| e.borrow_mut().push(text.to_owned()));
}

/// File > Add Torrent from URL end to end, in a hidden main window over the simulated engine:
/// a `.torrent` behind a redirect on a loopback server lands in the list, an unreachable URL
/// reaches the error path.
#[cfg(test)]
mod url_tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::time::{Duration, Instant};

    use super::*;
    use crate::util::TestWindow;

    /// A one-file v1 torrent named `url-test.bin`.
    fn torrent() -> Vec<u8> {
        let mut t = b"d4:infod6:lengthi16384e4:name12:url-test.bin12:piece lengthi16384e6:pieces20:".to_vec();
        t.extend_from_slice(&[7; 20]);
        t.extend_from_slice(b"ee");
        t
    }

    /// Serves `/t` as a redirect to `/file.torrent`, which is the torrent; returns the port and
    /// the request heads it saw.
    fn serve() -> (u16, std::sync::mpsc::Receiver<String>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for mut c in l.incoming().flatten() {
                let mut head = Vec::new();
                let mut buf = [0u8; 1024];
                while !head.ends_with(b"\r\n\r\n") {
                    match c.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => head.extend_from_slice(&buf[..n]),
                    }
                }
                let head = String::from_utf8_lossy(&head).into_owned();
                let reply = if head.starts_with("GET /t ") {
                    b"HTTP/1.1 302 Found\r\nLocation: /file.torrent\r\nContent-Length: 0\r\n\r\n".to_vec()
                } else {
                    let body = torrent();
                    let mut r = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/x-bittorrent\r\nContent-Length: {}\r\n\r\n",
                        body.len()
                    )
                    .into_bytes();
                    r.extend_from_slice(&body);
                    r
                };
                let _ = c.write_all(&reply);
                let _ = tx.send(head);
            }
        });
        (port, rx)
    }

    /// Pumps this thread's messages until `done` or 15 s.
    fn pump_until(mut done: impl FnMut() -> bool) -> bool {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(15) {
            unsafe {
                let mut msg: MSG = zeroed();
                while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
            if done() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        false
    }

    #[test]
    fn add_torrent_from_url_through_fetch() {
        // keep rss.dat and the rest out of the real %APPDATA%\Rookparcel
        let dir = std::env::temp_dir().join(format!("rookparcel-url-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        // SAFETY: no other test of this crate reads APPDATA.
        unsafe { std::env::set_var("APPDATA", &dir) };
        let (port, heads) = serve();
        unsafe {
            let icc = INITCOMMONCONTROLSEX {
                dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
                dwICC: ICC_WIN95_CLASSES
                    | ICC_BAR_CLASSES
                    | ICC_TAB_CLASSES
                    | ICC_LISTVIEW_CLASSES
                    | ICC_TREEVIEW_CLASSES,
            };
            InitCommonControlsEx(&icc);
            let instance = GetModuleHandleW(null());
            register_main_classes(instance, w!("RookparcelUrlTestWnd"));
            let hwnd = CreateWindowExW(
                0,
                w!("RookparcelUrlTestWnd"),
                w!("Rookparcel URL test"),
                WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
                0,
                0,
                800,
                600,
                null_mut(),
                null_mut(),
                instance,
                null(),
            );
            assert!(!hwnd.is_null());
            let window = TestWindow(hwnd);
            let session = Session::start_mock(
                Settings::default(),
                MockConfig { initial_torrents: 0, active_fraction: 0.0, ..MockConfig::default() },
            );
            let mut prefs = Prefs::default();
            prefs.set_bool("ui.show_add_dialog", false);
            prefs.set("dir.download", dir.to_string_lossy());
            init(hwnd, session, prefs);

            // the toolbar's command with a URL typed in is `add_sources`
            add_sources(hwnd, &[format!("http://127.0.0.1:{port}/t")]);
            let names = || {
                with_app(|a| a.list.ids().filter_map(|id| a.list.get(id)).map(|s| s.name.clone()).collect())
                    .unwrap_or_else(Vec::new)
            };
            assert!(pump_until(|| names().iter().any(|n| n == "url-test.bin")), "{:?}", names());
            let first = heads.recv_timeout(Duration::from_secs(5)).unwrap();
            let second = heads.recv_timeout(Duration::from_secs(5)).unwrap();
            assert!(first.starts_with("GET /t "), "{first}");
            assert!(second.starts_with("GET /file.torrent "), "the redirect was followed: {second}");
            let ua = format!("\r\nUser-Agent: {}\r\n", rookparcel_core::USER_AGENT);
            assert!(first.contains(&ua), "{first}");
            URL_ERRORS.with(|e| assert!(e.borrow().is_empty(), "{:?}", e.borrow()));

            // nothing listens on port 1: the error path, the list unchanged
            add_sources(hwnd, &["http://127.0.0.1:1/x.torrent".to_owned()]);
            assert!(pump_until(|| URL_ERRORS.with(|e| !e.borrow().is_empty())));
            let err = URL_ERRORS.with(|e| e.borrow()[0].clone());
            assert!(err.contains("http://127.0.0.1:1/x.torrent"), "{err}");
            assert_eq!(names().len(), 1);

            // Explorer may launch one process per file. Neither is opened before
            // the timer, then both go through the silent batch path together.
            let paths = ["file-one", "file-two"].map(|name| {
                let path = dir.join(format!("{name}.torrent"));
                let mut bytes = torrent();
                let at = bytes.windows(8).position(|w| w == b"url-test").unwrap();
                bytes[at..at + 8].copy_from_slice(name.as_bytes());
                std::fs::write(&path, bytes).unwrap();
                path.to_string_lossy().into_owned()
            });
            for path in &paths {
                external_sources(hwnd, std::slice::from_ref(path), 1);
            }
            assert_eq!(with_app(|a| a.opening.clone()).unwrap(), paths);
            assert_eq!(names().len(), 1);
            SendMessageW(hwnd, WM_TIMER, TIMER_OPEN, 0);
            assert!(with_app(|a| a.opening.is_empty()).unwrap());
            assert!(pump_until(|| names().len() == 3), "{:?}", names());

            // Show current speed in the title bar: the title follows the option, both ways
            let title = || crate::util::window_text(hwnd);
            with_app(|a| {
                a.title_speed = true;
                sync_title(a);
            });
            assert!(
                title().starts_with("D:") && title().ends_with(&format!(" - {}", profile::name_build())),
                "{}",
                title()
            );
            with_app(|a| {
                a.title_speed = false;
                sync_title(a);
            });
            assert_eq!(title(), profile::name_build());

            // another program posting the window's own messages: a result number never
            // given, an unknown Web UI code and a shutdown no browser asked for do nothing
            for (msg, wp, lp) in [
                (WM_APP_URL, 0, 0x1234_5678),
                (WM_APP_UPDATE, 0, 0x1234_5678),
                (WM_APP_WEBUI, 7, 0),
                (WM_APP_WEBUI, webui_host::POST_SHUTDOWN, 0),
            ] {
                assert_ne!(PostMessageW(hwnd, msg, wp, lp), 0);
            }
            let until = Instant::now() + Duration::from_millis(300);
            pump_until(|| Instant::now() >= until);
            assert_ne!(IsWindow(hwnd), 0, "the window is still there");
            assert!(with_app(|a| !a.quitting).unwrap_or(false));
            URL_ERRORS.with(|e| assert_eq!(e.borrow().len(), 1, "{:?}", e.borrow()));
            // a browser's shutdown request is told by the host before the message
            assert!(!with_app(|a| a.web_host.take_shutdown()).unwrap());

            // a second start's arguments while the window closes: declined, not parked
            // (the second start then runs them once this process has ended)
            let payload: Vec<u16> = "magnet:?xt=urn:btih:00\0\0".encode_utf16().collect();
            let cds = COPYDATASTRUCT {
                dwData: COPYDATA_ARGS,
                cbData: (payload.len() * 2) as u32,
                lpData: payload.as_ptr() as *mut _,
            };
            SetPropW(hwnd, EXITING_PROP, std::ptr::without_provenance_mut(1));
            assert_eq!(SendMessageW(hwnd, WM_COPYDATA, 0, &cds as *const _ as LPARAM), 0);
            assert!(take_forwarded_args().is_empty());
            RemovePropW(hwnd, EXITING_PROP);

            drop(window);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// The search box's drop-down end to end, in a hidden main window over the simulated engine
/// and a fake indexer: picking a source changes the hint and is remembered, Enter opens Search
/// Results, and Add puts the result into the list through the window's add path.
#[cfg(test)]
mod search_tests {
    use std::time::{Duration, Instant};

    use rookparcel_frontend::search::worker::Fetcher;
    use rookparcel_frontend::search::{Query, SearchError, SearchResult};

    use super::*;
    use crate::util::TestWindow;

    const HASH: &str = "0123456789abcdef0123456789abcdef01234567";

    struct Fake;

    impl Fetcher for Fake {
        fn search(
            &self,
            _: &SearchSource,
            query: &Query,
            _: Option<&FetchProxy>,
        ) -> Result<Vec<SearchResult>, SearchError> {
            Ok(vec![SearchResult {
                name: format!("{} found", query.text),
                seeders: Some(3),
                info_hash: HASH.into(),
                magnet: format!("magnet:?xt=urn:btih:{HASH}&dn=found"),
                ..SearchResult::default()
            }])
        }
    }

    fn pump_until(mut done: impl FnMut() -> bool) -> bool {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(15) {
            unsafe {
                let mut msg: MSG = zeroed();
                while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
            if done() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        false
    }

    fn cue(edit: HWND) -> String {
        let mut buf = [0u16; 128];
        unsafe { send(edit, EM_GETCUEBANNER, buf.as_mut_ptr() as WPARAM, buf.len() as LPARAM) };
        crate::util::from_wide(&buf)
    }

    #[test]
    fn the_drop_down_picks_a_source_and_enter_searches_and_adds() {
        // its search points the process-wide search helper at the profile folder
        let _helper = search_ui::helper_test_lock();
        unsafe {
            let icc = INITCOMMONCONTROLSEX {
                dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
                dwICC: ICC_WIN95_CLASSES
                    | ICC_BAR_CLASSES
                    | ICC_TAB_CLASSES
                    | ICC_LISTVIEW_CLASSES
                    | ICC_TREEVIEW_CLASSES,
            };
            InitCommonControlsEx(&icc);
            let instance = GetModuleHandleW(null());
            register_main_classes(instance, w!("RookparcelSearchTestWnd"));
            let hwnd = CreateWindowExW(
                0,
                w!("RookparcelSearchTestWnd"),
                w!("Rookparcel search test"),
                WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
                0,
                0,
                900,
                600,
                null_mut(),
                null_mut(),
                instance,
                null(),
            );
            assert!(!hwnd.is_null());
            let window = TestWindow(hwnd);
            let session = Session::start_mock(
                Settings::default(),
                MockConfig { initial_torrents: 0, active_fraction: 0.0, ..MockConfig::default() },
            );
            let mut prefs = Prefs::default();
            prefs.set_bool("ui.show_add_dialog", false);
            prefs.set("dir.download", std::env::temp_dir().to_string_lossy());
            let source = SearchSource {
                name: "Indexer".into(),
                url: "http://127.0.0.1:9/1/api".into(),
                api_key: "k3y".into(),
                enabled: true,
            };
            store_sources(&mut prefs, std::slice::from_ref(&source));
            init(hwnd, session, prefs);
            search_ui::TEST_FETCHER.with(|f| *f.borrow_mut() = Some(Arc::new(Fake)));
            let search = with_app(|a| a.search).unwrap();
            assert_eq!(cue(search), "Search torrent names");

            // the drop-down: Filter torrents, Indexer, All sources; pick Indexer
            on_command(hwnd, cmd::SEARCH_MODE_BASE + 1);
            let id = search_ui::source_id(&source);
            assert_eq!(with_app(|a| a.search_mode.clone()), Some(SearchMode::Source(id.clone())));
            assert_eq!(
                with_app(|a| a.prefs.get(search_ui::MODE_PREF).map(str::to_owned)).flatten(),
                Some(id)
            );
            assert_eq!(cue(search), "Search Indexer");

            // typing no longer filters; Enter searches
            SetWindowTextW(search, w!("ubuntu"));
            let enter = MSG { hwnd: search, message: WM_KEYDOWN, wParam: VK_RETURN as WPARAM, ..zeroed() };
            assert!(search_key(&enter));
            let dlg = with_app(|a| a.search_window).unwrap();
            assert!(!dlg.is_null(), "Search Results opened");
            let results = GetDlgItem(dlg, search_ui::ID_LIST as i32);
            assert!(pump_until(|| send(results, LVM_GETITEMCOUNT, 0, 0) == 1));

            // Add: the magnet goes into the session as Add Torrent from URL would add it
            controls::set_state(results, Some(0), true, true);
            let add = GetDlgItem(dlg, search_ui::ID_ADD as i32);
            SendMessageW(dlg, WM_COMMAND, search_ui::ID_ADD as usize, add as LPARAM);
            let hashes = || {
                with_app(|a| {
                    a.list.ids().filter_map(|id| a.list.get(id)).map(|s| s.info_hashes.key_hex()).collect()
                })
                .unwrap_or_else(Vec::new)
            };
            assert!(pump_until(|| hashes().iter().any(|h| h == HASH)), "{:?}", hashes());

            // back to Filter torrents: forgotten, the box filters again
            on_command(hwnd, cmd::SEARCH_MODE_BASE);
            assert_eq!(with_app(|a| a.prefs.get(search_ui::MODE_PREF).is_none()), Some(true));
            assert_eq!(cue(search), "Search torrent names");
            DestroyWindow(dlg);
            assert!(with_app(|a| a.search_window.is_null()).unwrap());

            // Help > Statistics: one modeless window, which follows the session's figures and
            // goes with the main window
            use windows_sys::Win32::UI::WindowsAndMessaging::{GW_CHILD, GW_HWNDNEXT, GW_OWNER, GetWindow};
            on_command(hwnd, cmd::STATISTICS);
            let statistics = crate::statistics::window();
            assert!(!statistics.is_null(), "Statistics opened");
            assert_eq!(GetWindow(statistics, GW_OWNER), hwnd);
            on_command(hwnd, cmd::STATISTICS);
            assert_eq!(crate::statistics::window(), statistics, "the open one again");
            let shown = || {
                let mut all = String::new();
                let mut child = GetWindow(statistics, GW_CHILD);
                while !child.is_null() {
                    all.push_str(&crate::util::window_text(child));
                    all.push('\n');
                    child = GetWindow(child, GW_HWNDNEXT);
                }
                all
            };
            let peers = fmt::count(4321);
            assert!(!shown().contains(&peers));
            let stats = SessionStats { num_peers_connected: 4321, ..SessionStats::default() };
            // the session's own figures (the mock answers the window's timer) are taken behind
            // the posted ones and may replace them in the same batch: post again until the
            // posted figures were the last
            for _ in 0..20 {
                with_app(|a| a.alerts.push(Alert::SessionStats(stats)));
                on_alerts(hwnd);
                if with_app(|a| a.stats.num_peers_connected) == Some(4321) {
                    break;
                }
            }
            assert_eq!(with_app(|a| a.stats.num_peers_connected), Some(4321));
            assert!(shown().contains(&peers), "{}", shown());

            // an automatic check finds a newer version while the window is hidden (in the
            // tray, a `--minimized` start): the notice shows, the box waits for the window
            assert_eq!(IsWindowVisible(hwnd), 0);
            update_done(hwnd, Ok(Manifest::parse("stable=999.0.0\n")));
            let held = with_app(|a| a.update_held.clone()).unwrap();
            assert_eq!(held.map(|v| v.to_string()).as_deref(), Some("999.0.0"));
            assert!(dialogs::take_told().is_empty());
            with_app(|a| a.update_held = None);

            // the network part has a tooltip of its own on the part (the status bar's own
            // shows only a text that is cut off), moved with it behind the update notice
            let net_tool = || {
                use windows_sys::Win32::UI::Controls::{TTM_GETTOOLINFOW, TTTOOLINFOW};
                let status = with_app(|a| a.status).unwrap();
                let mut text = [0u16; 256];
                let mut ti: TTTOOLINFOW = zeroed();
                ti.cbSize = size_of::<TTTOOLINFOW>() as u32;
                ti.hwnd = status;
                ti.uId = 1;
                ti.lpszText = text.as_mut_ptr();
                SendMessageW(
                    with_app(|a| a.net_part_tip).unwrap(),
                    TTM_GETTOOLINFOW,
                    0,
                    &mut ti as *mut _ as LPARAM,
                );
                let n = text.iter().position(|&c| c == 0).unwrap_or(0);
                (String::from_utf16_lossy(&text[..n]), ti.rect)
            };
            let part_rect = |i: usize| {
                let mut r: RECT = zeroed();
                send(with_app(|a| a.status).unwrap(), SB_GETRECT, i, &mut r as *mut RECT as LPARAM);
                r
            };
            update_status_bar();
            let want = with_app(|a| rookparcel_frontend::network::tooltip(&a.stats)).unwrap();
            let (text, rect) = net_tool();
            assert_eq!(text, want);
            // after the update notice above: the second part
            let first = usize::from(with_app(|a| a.updates.notice().is_some()).unwrap());
            let r = part_rect(first);
            assert_eq!((rect.left, rect.right), (r.left, r.right));

            // the download part's own tooltip sits on it, behind the update notice too
            let limit_tool = |k: usize| {
                use windows_sys::Win32::UI::Controls::{TTM_GETTOOLINFOW, TTTOOLINFOW};
                let mut text = [0u16; 256];
                let mut ti: TTTOOLINFOW = zeroed();
                ti.cbSize = size_of::<TTTOOLINFOW>() as u32;
                ti.hwnd = with_app(|a| a.status).unwrap();
                ti.uId = 1;
                ti.lpszText = text.as_mut_ptr();
                SendMessageW(
                    with_app(|a| a.limit_tips[k]).unwrap(),
                    TTM_GETTOOLINFOW,
                    0,
                    &mut ti as *mut _ as LPARAM,
                );
                let n = text.iter().position(|&c| c == 0).unwrap_or(0);
                (String::from_utf16_lossy(&text[..n]), ti.rect)
            };
            for (k, download) in [true, false].into_iter().enumerate() {
                let (text, rect) = limit_tool(k);
                assert_eq!(text, limits::tooltip(download));
                let r = part_rect(first + 2 + k);
                assert_eq!((rect.left, rect.right), (r.left, r.right));
            }
            // a pick in the download part's menu: the global limit, stored, in the bar
            let pick = |base: u16, bytes: u32, download: bool| {
                let m = with_app(|a| limits::menu(&a.prefs, a.scheduler.mode(), download)).unwrap();
                let at = m.choices.iter().position(|c| c.bytes == bytes).unwrap();
                on_command(hwnd, base + at as u16);
            };
            pick(cmd::GLOBAL_DL_BASE, 500 * 1024, true);
            assert_eq!(with_app(|a| limits::configured(&a.prefs, true)), Some(500 * 1024));
            assert_eq!(with_app(|a| limits::configured(&a.prefs, false)), Some(0));
            let bar = with_app(|a| a.status_texts.clone()).unwrap();
            assert!(bar[2].contains(&fmt::limit(500 * 1024)), "{bar:?}");
            assert!(!bar[3].contains('('), "{bar:?}");
            let m = with_app(|a| limits::menu(&a.prefs, a.scheduler.mode(), true)).unwrap();
            assert!(m.choices.iter().any(|c| c.checked && c.bytes == 500 * 1024));
            // and back to none
            pick(cmd::GLOBAL_DL_BASE, 0, true);
            assert_eq!(with_app(|a| limits::configured(&a.prefs, true)), Some(0));
            assert!(!with_app(|a| a.status_texts[2].clone()).unwrap().contains('('));

            // Run Program (D67): a window started as the tests start it has none, as a remote
            // window and a demo have none, and applying options gives it none
            let run_lines =
                || with_app(|a| a.detail.log.iter().filter(|l| l.contains("Run Program")).count()).unwrap();
            let finished = |raw: u64| {
                let id = TorrentId::from_raw(raw);
                let st = rookparcel_core::TorrentStatus {
                    id,
                    name: format!("Done {raw}"),
                    all_time_download: 1,
                    ..Default::default()
                };
                with_app(|a| {
                    a.alerts.push(Alert::TorrentFinished { id });
                    a.alerts.push(Alert::StateUpdate(vec![st]));
                });
                on_alerts(hwnd);
            };
            // a program that does not exist: nothing can start even if a line were taken
            let line = r#""Z:\no such folder\rookparcel-test-none.exe" "%F" %N"#;
            let options = |on: bool| {
                with_app(|a| {
                    let mut o = Options::load(&a.prefs, &a.save_path);
                    o.gui.run_finished_on = on;
                    o.gui.run_finished = line.to_owned();
                    apply_options(a, &o);
                })
                .unwrap()
            };
            options(true);
            assert!(with_app(|a| a.run_program.is_none()).unwrap());
            finished(9001);
            assert_eq!(run_lines(), 0);
            // the local window's helper with both lines off: a finished torrent starts nothing
            options(false);
            with_app(|a| a.run_program = Some(RunProgram::new("", "")));
            finished(9002);
            assert_eq!(run_lines(), 0);
            assert_eq!(with_app(|a| a.run_program.as_ref().map(RunProgram::enabled)).unwrap(), Some(false));
            // the box on: the options applied hand it the line, and the next finished torrent
            // is its to run (the Logger says the program could not be started)
            options(true);
            assert_eq!(with_app(|a| a.run_program.as_ref().map(RunProgram::enabled)).unwrap(), Some(true));
            finished(9003);
            let said =
                with_app(|a| a.detail.log.iter().filter(|l| l.contains("Run Program")).cloned().collect())
                    .unwrap_or_else(Vec::new);
            assert_eq!(said.len(), 1, "{said:?}");
            assert!(
                said[0].contains("cannot start") && said[0].contains("rookparcel-test-none.exe"),
                "{said:?}"
            );
            // and off again with the box
            options(false);
            assert_eq!(with_app(|a| a.run_program.as_ref().map(RunProgram::enabled)).unwrap(), Some(false));
            finished(9004);
            assert_eq!(run_lines(), 1);
            drop(window);
            assert!(crate::statistics::window().is_null());
        }
    }

    /// Letters typed in the torrent list select the next torrent whose name starts with them,
    /// in the order the list shows (sorted), as in Explorer.
    #[test]
    fn letters_typed_in_the_torrent_list_go_to_the_torrent() {
        unsafe {
            let icc = INITCOMMONCONTROLSEX {
                dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
                dwICC: ICC_WIN95_CLASSES
                    | ICC_BAR_CLASSES
                    | ICC_TAB_CLASSES
                    | ICC_LISTVIEW_CLASSES
                    | ICC_TREEVIEW_CLASSES,
            };
            InitCommonControlsEx(&icc);
            let instance = GetModuleHandleW(null());
            register_main_classes(instance, w!("RookparcelTypeAheadTestWnd"));
            let hwnd = CreateWindowExW(
                0,
                w!("RookparcelTypeAheadTestWnd"),
                w!("Rookparcel type-ahead test"),
                WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
                0,
                0,
                900,
                600,
                null_mut(),
                null_mut(),
                instance,
                null(),
            );
            assert!(!hwnd.is_null());
            let window = TestWindow(hwnd);
            let session = Session::start_mock(
                Settings::default(),
                MockConfig { initial_torrents: 0, active_fraction: 0.0, ..MockConfig::default() },
            );
            let mut prefs = Prefs::default();
            prefs.set_bool("ui.show_add_dialog", false);
            init(hwnd, session, prefs);
            let names = ["Gamma", "alpha", "golf", "Beta"];
            let statuses = names.iter().enumerate().map(|(i, n)| rookparcel_core::TorrentStatus {
                id: TorrentId::from_raw(i as u64 + 1),
                name: (*n).to_owned(),
                ..Default::default()
            });
            with_app(|a| {
                a.list.update(statuses);
                a.list.toggle_sort(Column::Name);
            });
            refresh_list();
            let lv = with_app(|a| a.lv).unwrap();
            assert_eq!(send(lv, LVM_GETITEMCOUNT, 0, 0), 4);
            let name_at = |row: usize| {
                with_app(|a| a.list.view().get(row).and_then(|&id| a.list.get(id)).map(|s| s.name.clone()))
                    .flatten()
            };
            assert_eq!(name_at(0).as_deref(), Some("alpha"), "sorted by name");
            // "g" again and again: Gamma, golf, and round to Gamma
            let mut seen = Vec::new();
            for c in ['g', 'g', 'g'] {
                SendMessageW(lv, WM_CHAR, c as WPARAM, 0);
                seen.push(controls::focused(lv).and_then(name_at));
            }
            drop(window);
            let seen: Vec<_> = seen.iter().map(|s| s.as_deref()).collect();
            assert_eq!(seen, [Some("Gamma"), Some("golf"), Some("Gamma")]);
        }
    }

    fn file(path: &str, pad_file: bool) -> rookparcel_core::FileEntry {
        rookparcel_core::FileEntry {
            path: path.into(),
            size: 1,
            offset: 0,
            first_piece: 0,
            last_piece: 0,
            pad_file,
            priority: rookparcel_core::DownloadPriority::NORMAL,
        }
    }

    /// The Files tab's filter (D50): the list's rows map to the files it shows, the count
    /// follows, Ctrl+A selects the shown rows, Ctrl+F from the tab goes to the box, Escape
    /// clears it.
    #[test]
    fn the_files_filter_narrows_the_files_tab() {
        unsafe {
            let icc = INITCOMMONCONTROLSEX {
                dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
                dwICC: ICC_WIN95_CLASSES
                    | ICC_BAR_CLASSES
                    | ICC_TAB_CLASSES
                    | ICC_LISTVIEW_CLASSES
                    | ICC_TREEVIEW_CLASSES,
            };
            InitCommonControlsEx(&icc);
            let instance = GetModuleHandleW(null());
            register_main_classes(instance, w!("RookparcelFilesFilterTestWnd"));
            let hwnd = CreateWindowExW(
                0,
                w!("RookparcelFilesFilterTestWnd"),
                w!("Rookparcel files filter test"),
                WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
                0,
                0,
                900,
                600,
                null_mut(),
                null_mut(),
                instance,
                null(),
            );
            assert!(!hwnd.is_null());
            let window = TestWindow(hwnd);
            let session = Session::start_mock(
                Settings::default(),
                MockConfig { initial_torrents: 0, active_fraction: 0.0, ..MockConfig::default() },
            );
            let mut prefs = Prefs::default();
            prefs.set_bool("ui.show_add_dialog", false);
            prefs.set("dir.download", std::env::temp_dir().to_string_lossy());
            // the plain list of paths (the tree has its own test)
            prefs.set_bool(detail::FILES_TREE_KEY, false);
            init(hwnd, session, prefs);
            select_page(Page::Files);
            let (filter, count, lv) =
                with_app(|a| (a.files_filter, a.files_count, a.pages[Page::Files.index()])).unwrap();
            assert_eq!(with_app(|a| a.detail.files_tree()), Some(false), "the pref is read");
            assert_eq!(cue(filter), "Filter files");
            assert!(IsWindowVisible(filter) == 0 || with_app(|a| a.show_details) == Some(true));
            let files: Arc<[rookparcel_core::FileEntry]> = Arc::from(vec![
                file("Show/S01E01.mkv", false),
                file("Show/.pad/0", true),
                file("Show/Subs/S01E01.srt", false),
                file("Show/S01E02.mkv", false),
            ]);
            with_app(|a| a.detail.set_files(files));
            update_detail_lists();
            assert_eq!(send(lv, LVM_GETITEMCOUNT, 0, 0), 3);
            assert_eq!(crate::util::window_text(count), "");
            // type-ahead finds a file by its own name as well as by its path
            for c in "s01e02".chars() {
                SendMessageW(lv, WM_CHAR, c as WPARAM, 0);
            }
            assert_eq!(controls::focused(lv), Some(2));
            controls::set_state(lv, None, false, false);

            // typing filters the rows; they map to the files shown
            SetWindowTextW(filter, w!("e01 SUBS"));
            assert_eq!(send(lv, LVM_GETITEMCOUNT, 0, 0), 1);
            assert_eq!(with_app(|a| a.detail.file_index(0)), Some(Some(2)));
            assert_eq!(crate::util::window_text(count), "Files: 1 of 3");
            SetWindowTextW(filter, w!("mkv"));
            assert_eq!(
                with_app(|a| (a.detail.file_index(0), a.detail.file_index(1))),
                Some((Some(0), Some(3)))
            );

            // the × shows while the box filters and empties it (the window itself is hidden,
            // so the style tells)
            let clear = with_app(|a| a.files_clear).unwrap();
            let shown = |h: HWND| GetWindowLongW(h, GWL_STYLE) as u32 & WS_VISIBLE != 0;
            assert!(shown(clear));
            SendMessageW(hwnd, WM_COMMAND, IDC_FILES_CLEAR, clear as LPARAM);
            assert_eq!(crate::util::window_text(filter), "");
            assert_eq!(send(lv, LVM_GETITEMCOUNT, 0, 0), 3);
            assert!(!shown(clear));
            SetWindowTextW(filter, w!("mkv"));

            // Ctrl+A in the list selects the two rows shown; Ctrl+F there goes to the box
            SetFocus(lv);
            if GetFocus() == lv {
                on_command(hwnd, cmd::SELECT_ALL);
                assert_eq!(controls::selected(lv), [0, 1]);
                on_command(hwnd, cmd::FIND);
                assert_eq!(GetFocus(), filter);
                // Escape clears the box and goes back to the list
                let esc = MSG { hwnd: filter, message: WM_KEYDOWN, wParam: VK_ESCAPE as WPARAM, ..zeroed() };
                assert!(files_filter_key(&esc));
                assert_eq!(GetFocus(), lv);
            } else {
                SetWindowTextW(filter, w!(""));
            }
            assert_eq!(crate::util::window_text(filter), "");
            assert_eq!(send(lv, LVM_GETITEMCOUNT, 0, 0), 3);
            assert_eq!(crate::util::window_text(count), "");

            // the text stays with another torrent
            SetWindowTextW(filter, w!("srt"));
            with_app(|a| a.detail.select(Some(TorrentId::from_raw(99))));
            assert_eq!(with_app(|a| a.detail.file_filter.text().to_owned()).as_deref(), Some("srt"));
            drop(window);
        }
    }

    /// Show Piece Bars (D84): off at first, no column and no pieces asked for; the menu's item
    /// adds the column, asks for the pieces and keeps the choice; off again, the column goes.
    #[test]
    fn the_files_tabs_piece_bars_come_only_when_asked() {
        use windows_sys::Win32::UI::Controls::{HDM_GETITEMCOUNT, LVM_GETCOLUMNWIDTH, LVM_SETCOLUMNWIDTH};
        unsafe {
            let icc = INITCOMMONCONTROLSEX {
                dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
                dwICC: ICC_WIN95_CLASSES
                    | ICC_BAR_CLASSES
                    | ICC_TAB_CLASSES
                    | ICC_LISTVIEW_CLASSES
                    | ICC_TREEVIEW_CLASSES,
            };
            InitCommonControlsEx(&icc);
            let instance = GetModuleHandleW(null());
            register_main_classes(instance, w!("RookparcelPieceBarsTestWnd"));
            let hwnd = CreateWindowExW(
                0,
                w!("RookparcelPieceBarsTestWnd"),
                w!("Rookparcel piece bars test"),
                WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
                0,
                0,
                900,
                600,
                null_mut(),
                null_mut(),
                instance,
                null(),
            );
            assert!(!hwnd.is_null());
            let window = TestWindow(hwnd);
            let session = Session::start_mock(
                Settings::default(),
                MockConfig { initial_torrents: 1, active_fraction: 1.0, ..MockConfig::default() },
            );
            let mut prefs = Prefs::default();
            prefs.set_bool("ui.show_add_dialog", false);
            prefs.set("dir.download", std::env::temp_dir().to_string_lossy());
            // the columns were dragged into another order before: Priority first
            prefs.set(detail::FILES_ORDER_KEY, "6,0");
            init(hwnd, session, prefs);
            select_page(Page::Files);
            let lv = with_app(|a| a.pages[Page::Files.index()]).unwrap();
            let columns = || send(controls::header(lv), HDM_GETITEMCOUNT, 0, 0);
            let order =
                |n: usize| controls::column_layout(lv, n).into_iter().map(|(c, _)| c).collect::<Vec<_>>();
            assert_eq!(order(7), [6, 0, 1, 2, 3, 4, 5], "the saved order at start");
            let pump = |done: &dyn Fn() -> bool| {
                let until = Instant::now() + Duration::from_secs(10);
                while !done() && Instant::now() < until {
                    with_app(|a| a.handle.post_torrent_updates());
                    std::thread::sleep(Duration::from_millis(20));
                    on_alerts(hwnd);
                }
                done()
            };
            assert!(pump(&|| with_app(|a| a.list.len()) == Some(1)), "the mock's torrent");
            let id = with_app(|a| a.list.ids().next()).flatten().unwrap();
            with_app(|a| a.detail.select(Some(id)));
            assert_eq!(with_app(|a| a.detail.piece_bars()), Some(false));
            assert_eq!(columns(), detail::FILE_COLUMNS.len() as isize);
            for _ in 0..3 {
                request_detail();
                assert!(pump(&|| with_app(|a| a.detail.files.is_some() && !a.detail.file_done().is_empty())
                    == Some(true)));
            }
            assert!(with_app(|a| a.detail.have.is_none()).unwrap(), "no pieces asked for while off");
            // a width the user dragged survives the bars coming and going
            send(lv, LVM_SETCOLUMNWIDTH, 0, 123);
            let width0 = || send(lv, LVM_GETCOLUMNWIDTH, 0, 0);

            on_command(hwnd, cmd::FILES_PIECE_BARS);
            assert_eq!(columns(), detail::FILE_COLUMNS_WITH_BARS.len() as isize);
            assert_eq!(width0(), 123);
            assert!(pump(&|| with_app(|a| a.detail.have.is_some()) == Some(true)), "asked for at once");
            assert_eq!(with_app(|a| a.prefs.get_bool(detail::FILES_PIECE_BARS_KEY, false)), Some(true));
            // a click on the bars' header sorts nothing
            files_sort_click(detail::FILE_PIECE_BAR_COLUMN);
            assert_eq!(with_app(|a| a.detail.sort_of(Page::Files)), Some(None));

            // the bars' column came last; dragged second, it keeps that place while it is off
            assert_eq!(order(8), [6, 0, 1, 2, 3, 4, 5, 7]);
            controls::set_column_order(lv, &[6, 7, 0, 1, 2, 3, 4, 5]);

            on_command(hwnd, cmd::FILES_PIECE_BARS);
            assert_eq!(columns(), detail::FILE_COLUMNS.len() as isize);
            assert_eq!(width0(), 123);
            assert_eq!(with_app(|a| a.prefs.get_bool(detail::FILES_PIECE_BARS_KEY, true)), Some(false));
            assert_eq!(order(7), [6, 0, 1, 2, 3, 4, 5]);
            on_command(hwnd, cmd::FILES_PIECE_BARS);
            assert_eq!(order(8), [6, 7, 0, 1, 2, 3, 4, 5]);
            on_command(hwnd, cmd::FILES_PIECE_BARS);
            // the table's own order again removes the key
            controls::set_column_order(lv, &[0, 1, 2, 3, 4, 5, 6]);
            with_app(save_files_order);
            assert_eq!(with_app(|a| a.prefs.get(detail::FILES_ORDER_KEY).map(str::to_owned)), Some(None));
            drop(window);
        }
    }

    /// Issue #24: every detail table hides and reorders its columns. What was kept at the last
    /// run is built at start; the header menu's switch (`set_detail_column`) takes a column away
    /// and brings it back, keeps the choice, never takes the first column and drops a sort by a
    /// column that goes; the order dragged is kept with the hidden columns' places.
    #[test]
    fn the_detail_tables_hide_and_reorder_their_columns() {
        use windows_sys::Win32::UI::Controls::HDM_GETITEMCOUNT;
        unsafe {
            let icc = INITCOMMONCONTROLSEX {
                dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
                dwICC: ICC_WIN95_CLASSES
                    | ICC_BAR_CLASSES
                    | ICC_TAB_CLASSES
                    | ICC_LISTVIEW_CLASSES
                    | ICC_TREEVIEW_CLASSES,
            };
            InitCommonControlsEx(&icc);
            let instance = GetModuleHandleW(null());
            register_main_classes(instance, w!("RookparcelDetailColumnsTestWnd"));
            let hwnd = CreateWindowExW(
                0,
                w!("RookparcelDetailColumnsTestWnd"),
                w!("Rookparcel detail columns test"),
                WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
                0,
                0,
                900,
                600,
                null_mut(),
                null_mut(),
                instance,
                null(),
            );
            assert!(!hwnd.is_null());
            let window = TestWindow(hwnd);
            let session = Session::start_mock(
                Settings::default(),
                MockConfig { initial_torrents: 0, ..MockConfig::default() },
            );
            let mut prefs = Prefs::default();
            prefs.set("ui.cols_hidden.trackers", "3");
            prefs.set("ui.cols_order.trackers", "0,2,1,3,4,5");
            prefs.set("ui.cols_hidden.pieces", "3");
            prefs.set(detail::TRACKERS_SORT_KEY, "4:desc");
            init(hwnd, session, prefs);
            select_page(Page::Trackers);
            let lv = with_app(|a| a.pages[Page::Trackers.index()]).unwrap();
            let pieces = with_app(|a| a.piece_list).unwrap();
            let columns = |lv: HWND| send(controls::header(lv), HDM_GETITEMCOUNT, 0, 0);
            let order = |lv: HWND, n: usize| {
                controls::column_layout(lv, n).into_iter().map(|(c, _)| c).collect::<Vec<_>>()
            };
            let sort = || with_app(|a| a.detail.sort_of(Page::Trackers)).flatten();
            let pref = |key: &str| with_app(|a| a.prefs.get(key).map(str::to_owned)).flatten();

            // at start: the hidden column is not built, the dragged order is, the sort is kept
            assert_eq!(columns(lv), 5);
            assert_eq!(order(lv, 5), [0, 2, 1, 3, 4], "the list's columns for model 0, 2, 1, 4, 5");
            assert_eq!(
                with_app(|a| a.detail_cols[Page::Trackers.index()].clone()),
                Some(vec![0, 1, 2, 4, 5])
            );
            assert_eq!(with_app(|a| model_col(a, Page::Trackers, 3)), Some(4));
            assert_eq!(sort(), Some((4, true)));
            assert_eq!(columns(pieces), 4, "the Pieces list too");
            assert_eq!(with_app(|a| model_col(a, Page::Pieces, 3)), Some(4));

            // the hidden column back: the order has its place, the list has the column
            set_detail_column(Page::Trackers, 3, true);
            assert_eq!(columns(lv), 6);
            assert_eq!(order(lv, 6), [0, 2, 1, 3, 4, 5]);
            assert_eq!(pref("ui.cols_hidden.trackers"), None);
            assert_eq!(pref("ui.cols_order.trackers").as_deref(), Some("0,2,1,3,4,5"));
            assert_eq!(sort(), Some((4, true)));

            // the first column stays
            set_detail_column(Page::Trackers, 0, false);
            assert_eq!(columns(lv), 6);

            // a sort by a column that goes is dropped, with its key
            set_detail_column(Page::Trackers, 4, false);
            assert_eq!(columns(lv), 5);
            assert_eq!(sort(), None);
            assert_eq!(pref(detail::TRACKERS_SORT_KEY), None);
            assert_eq!(pref("ui.cols_hidden.trackers").as_deref(), Some("4"));
            // the header's click on the list's column 3 is now model column 5
            assert_eq!(with_app(|a| model_col(a, Page::Trackers, 4)), Some(5));

            // the Peers and Files switches are the same columns
            set_detail_column(Page::Peers, detail::PEER_PORT_COLUMN, false);
            assert_eq!(with_app(|a| a.prefs.get_bool(detail::PEERS_PORT_KEY, true)), Some(false));
            assert_eq!(pref("ui.cols_hidden.peers"), None);
            set_detail_column(Page::Peers, 4, false);
            let peers = with_app(|a| a.pages[Page::Peers.index()]).unwrap();
            assert_eq!(columns(peers), 9);
            assert_eq!(pref("ui.cols_hidden.peers").as_deref(), Some("4"));

            // dragged in the list, kept (the hidden column 4 keeps its place)
            controls::set_column_order(lv, &[4, 0, 1, 2, 3]);
            with_app(save_files_order);
            assert_eq!(pref("ui.cols_order.trackers").as_deref(), Some("5,0,1,2,3,4"));
            drop(window);
        }
    }

    /// The Files tab's folder tree (D62), through the window's own messages: the default view,
    /// indents and icons, Left / Right, a click on an arrow or icon and an activation (double
    /// click, Enter) folding folders, Left on a file going to its folder, type-ahead by name,
    /// Tree View's box and menu item switching to the plain list and back. Everything is
    /// noted first and checked once the window is gone (a failed check must not leave it).
    #[test]
    fn the_files_tab_folds_its_folder_tree() {
        unsafe {
            let icc = INITCOMMONCONTROLSEX {
                dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
                dwICC: ICC_WIN95_CLASSES
                    | ICC_BAR_CLASSES
                    | ICC_TAB_CLASSES
                    | ICC_LISTVIEW_CLASSES
                    | ICC_TREEVIEW_CLASSES,
            };
            InitCommonControlsEx(&icc);
            let instance = GetModuleHandleW(null());
            register_main_classes(instance, w!("RookparcelFilesTreeTestWnd"));
            let hwnd = CreateWindowExW(
                0,
                w!("RookparcelFilesTreeTestWnd"),
                w!("Rookparcel files tree test"),
                WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
                0,
                0,
                900,
                600,
                null_mut(),
                null_mut(),
                instance,
                null(),
            );
            assert!(!hwnd.is_null());
            let window = TestWindow(hwnd);
            let session = Session::start_mock(
                Settings::default(),
                MockConfig { initial_torrents: 0, active_fraction: 0.0, ..MockConfig::default() },
            );
            let mut prefs = Prefs::default();
            prefs.set_bool("ui.show_add_dialog", false);
            init(hwnd, session, prefs);
            select_page(Page::Files);
            let lv = with_app(|a| a.pages[Page::Files.index()]).unwrap();
            let files: Arc<[rookparcel_core::FileEntry]> = Arc::from(vec![
                file("Show/Season 1/e01.mkv", false),
                file("Show/Season 1/e02.mkv", false),
                file("Show/.pad/0", true),
                file("Show/info.nfo", false),
            ]);
            with_app(|a| a.detail.set_files(files));
            update_detail_lists();

            let count = || send(lv, LVM_GETITEMCOUNT, 0, 0);
            let checked = || with_app(|a| a.detail.files_tree()) == Some(true);
            let indent = |row: usize| {
                let mut it: LVITEMW = zeroed();
                it.mask = LVIF_INDENT | LVIF_IMAGE;
                it.iItem = row as i32;
                send(lv, LVM_GETITEMW, 0, &mut it as *mut _ as LPARAM);
                (it.iIndent, it.iImage >= 0)
            };
            let key = |vk: u16| {
                SendMessageW(lv, WM_KEYDOWN, vk as WPARAM, 0);
            };
            let focus = |row: usize| {
                controls::set_state(lv, None, false, false);
                controls::set_state(lv, Some(row), true, true);
            };
            // where row 0's text starts: after its icon in the tree, at the edge in the list
            let label_left = || {
                let mut r: RECT = zeroed();
                r.left = LVIR_LABEL as i32;
                send(lv, LVM_GETITEMRECT, 0, &mut r as *mut _ as LPARAM);
                r.left
            };
            let notify = |code: u32, row: usize, pt: POINT| {
                let mut ia: NMITEMACTIVATE = zeroed();
                ia.hdr = NMHDR { hwndFrom: lv, idFrom: IDC_PAGE + Page::Files.index(), code };
                ia.iItem = row as i32;
                ia.ptAction = pt;
                SendMessageW(hwnd, WM_NOTIFY, ia.hdr.idFrom, &ia as *const _ as LPARAM);
            };
            // the tree by default, every folder open; the torrent's folder is left out
            let start = (count(), checked(), indent(0), indent(1), indent(3));
            let tree_label = label_left();
            // Left closes the focused folder, Right opens it
            focus(0);
            key(VK_LEFT);
            let closed = count();
            key(VK_RIGHT);
            let opened = count();
            // a click on the folder's icon closes it, another opens it
            let mut icon: RECT = zeroed();
            icon.left = LVIR_ICON as i32;
            send(lv, LVM_GETITEMRECT, 0, &mut icon as *mut _ as LPARAM);
            let on_icon = POINT { x: (icon.left + icon.right) / 2, y: (icon.top + icon.bottom) / 2 };
            notify(NM_CLICK, 0, on_icon);
            let clicked = count();
            notify(NM_CLICK, 0, on_icon);
            let clicked_again = count();
            let arrow = controls::tree_arrow_rect(lv, 0).unwrap();
            let on_arrow = POINT { x: (arrow.left + arrow.right) / 2, y: on_icon.y };
            notify(NM_CLICK, 0, on_arrow);
            let folded = count();
            notify(NM_CLICK, 0, on_arrow);
            let unfolded = count();
            // Left on a file goes to its folder
            focus(2);
            key(VK_LEFT);
            let parent = controls::focused(lv);
            // a double click (or Enter) on a folder folds it rather than opening anything
            notify(LVN_ITEMACTIVATE, 0, POINT { x: 0, y: 0 });
            let activated = (count(), with_app(|a| a.detail.cell(Page::Files, 1, 0)));
            // type-ahead by the names the rows show
            controls::set_state(lv, None, false, false);
            for c in "inf".chars() {
                SendMessageW(lv, WM_CHAR, c as WPARAM, 0);
            }
            let typed = controls::focused(lv);
            // a folder row stands for its files in the actions
            controls::set_state(lv, None, true, false);
            let acted = with_app(|a| a.detail.file_indexes(&controls::selected(lv)));
            let relocatable = with_app(|a| a.detail.file_index(0));

            // Tree View (View ▾ or the menu) off: the plain list, without icons, the choice kept
            SendMessageW(hwnd, WM_COMMAND, cmd::FILES_TREE as WPARAM, 0);
            let flat = (
                count(),
                with_app(|a| (a.detail.files_tree(), a.prefs.get_bool(detail::FILES_TREE_KEY, true))),
                send(lv, LVM_GETIMAGELIST, LVSIL_SMALL as usize, 0) == 0,
                with_app(|a| a.detail.cell(Page::Files, 0, 0)),
                controls::selected_count(lv),
            );
            let flat_label = label_left();
            // and on again: back to the tree, every folder open again
            SendMessageW(hwnd, WM_COMMAND, cmd::FILES_TREE as WPARAM, 0);
            let tree = (
                count(),
                checked(),
                with_app(|a| a.prefs.get_bool(detail::FILES_TREE_KEY, false)),
                send(lv, LVM_GETIMAGELIST, LVSIL_SMALL as usize, 0) != 0,
            );
            drop(window);

            assert_eq!(start, (4, true, (1, true), (2, true), (1, true)));
            assert_eq!((closed, opened), (2, 4));
            assert_eq!((clicked, clicked_again), (2, 4));
            assert_eq!((folded, unfolded), (2, 4));
            assert_eq!(parent, Some(0));
            assert_eq!(activated, (2, Some("info.nfo".to_owned())));
            assert_eq!(typed, Some(1));
            assert_eq!(acted, Some(vec![0, 1, 3]));
            assert_eq!(relocatable, Some(None), "a folder is not one file");
            assert_eq!(flat, (3, Some((false, false)), true, Some("Show/Season 1/e01.mkv".to_owned()), 0));
            assert_eq!(tree, (4, true, Some(true), true));
            // the plain list gives back the icon's room (2.2.1's look)
            assert!(flat_label + 10 < tree_label, "flat {flat_label}, tree {tree_label}");
        }
    }

    /// A click on a Files tab column's header sorts by it (the arrow shows how), a second
    /// reverses it, a third goes back to the torrent's order; the choice is kept and the
    /// selection stays on the same file. Noted first, checked once the window is gone.
    #[test]
    fn the_files_tab_sorts_by_a_header_click() {
        use windows_sys::Win32::UI::Controls::{HDF_SORTDOWN, HDF_SORTUP, HDI_FORMAT, HDITEMW, HDM_GETITEMW};
        unsafe {
            let icc = INITCOMMONCONTROLSEX {
                dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
                dwICC: ICC_WIN95_CLASSES
                    | ICC_BAR_CLASSES
                    | ICC_TAB_CLASSES
                    | ICC_LISTVIEW_CLASSES
                    | ICC_TREEVIEW_CLASSES,
            };
            InitCommonControlsEx(&icc);
            let instance = GetModuleHandleW(null());
            register_main_classes(instance, w!("RookparcelFilesSortTestWnd"));
            let hwnd = CreateWindowExW(
                0,
                w!("RookparcelFilesSortTestWnd"),
                w!("Rookparcel files sort test"),
                WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
                0,
                0,
                900,
                600,
                null_mut(),
                null_mut(),
                instance,
                null(),
            );
            assert!(!hwnd.is_null());
            let window = TestWindow(hwnd);
            let session = Session::start_mock(
                Settings::default(),
                MockConfig { initial_torrents: 0, active_fraction: 0.0, ..MockConfig::default() },
            );
            let mut prefs = Prefs::default();
            prefs.set_bool("ui.show_add_dialog", false);
            prefs.set_bool(detail::FILES_TREE_KEY, false);
            init(hwnd, session, prefs);
            select_page(Page::Files);
            let lv = with_app(|a| a.pages[Page::Files.index()]).unwrap();
            let sized = |path: &str, size: u64| rookparcel_core::FileEntry { size, ..file(path, false) };
            let files: Arc<[rookparcel_core::FileEntry]> =
                Arc::from(vec![sized("Show/b.mkv", 30), sized("Show/a.mkv", 10), sized("Show/c.mkv", 20)]);
            with_app(|a| a.detail.set_files(files));
            update_detail_lists();
            controls::set_state(lv, Some(0), true, true);

            let click = |col: i32| {
                let mut nm: NMLISTVIEW = zeroed();
                nm.hdr =
                    NMHDR { hwndFrom: lv, idFrom: IDC_PAGE + Page::Files.index(), code: LVN_COLUMNCLICK };
                nm.iItem = -1;
                nm.iSubItem = col;
                SendMessageW(hwnd, WM_NOTIFY, nm.hdr.idFrom, &nm as *const _ as LPARAM);
            };
            let arrows = || {
                let header = send(lv, LVM_GETHEADER, 0, 0) as HWND;
                (0..detail::FILE_COLUMNS.len())
                    .map(|i| {
                        let mut it: HDITEMW = zeroed();
                        it.mask = HDI_FORMAT;
                        send(header, HDM_GETITEMW, i, &mut it as *mut _ as LPARAM);
                        match it.fmt & (HDF_SORTUP | HDF_SORTDOWN) {
                            f if f == HDF_SORTUP => '^',
                            f if f == HDF_SORTDOWN => 'v',
                            _ => '-',
                        }
                    })
                    .collect::<String>()
            };
            let state = || {
                let names: Vec<String> =
                    (0..3).filter_map(|r| with_app(|a| a.detail.cell(Page::Files, r, 0))).collect();
                (
                    names.join(" "),
                    controls::selected(lv),
                    controls::focused(lv),
                    arrows(),
                    with_app(|a| a.prefs.get(detail::FILES_SORT_KEY).map(str::to_owned)).flatten(),
                )
            };
            let start = state();
            click(0);
            let by_name = state();
            click(0);
            let by_name_desc = state();
            click(0);
            let unsorted = state();
            click(1);
            let by_size = state();
            drop(window);

            let s = |v: &str| Some(v.to_owned());
            assert_eq!(
                start,
                ("Show/b.mkv Show/a.mkv Show/c.mkv".into(), vec![0], Some(0), "-------".into(), None)
            );
            assert_eq!(
                by_name,
                ("Show/a.mkv Show/b.mkv Show/c.mkv".into(), vec![1], Some(1), "^------".into(), s("0:asc"))
            );
            assert_eq!(
                by_name_desc,
                ("Show/c.mkv Show/b.mkv Show/a.mkv".into(), vec![1], Some(1), "v------".into(), s("0:desc"))
            );
            assert_eq!(
                unsorted,
                ("Show/b.mkv Show/a.mkv Show/c.mkv".into(), vec![0], Some(0), "-------".into(), None)
            );
            assert_eq!(
                by_size,
                ("Show/a.mkv Show/c.mkv Show/b.mkv".into(), vec![2], Some(2), "-^-----".into(), s("1:asc"))
            );
        }
    }

    /// A click on a Peers or Trackers column's header sorts by it in the column's natural
    /// direction (the arrow shows which), a second reverses it, a third goes back to the
    /// engine's order; the choice is kept, and the selection stays on the same peer when a
    /// click or the engine's next update moves it (and goes when the peer does). Noted first,
    /// checked once the window is gone.
    #[test]
    fn the_peers_and_trackers_tabs_sort_by_a_header_click() {
        use rookparcel_core::{AnnounceEntry, PeerFlags, PeerInfo, PeerSource};
        use windows_sys::Win32::UI::Controls::{HDF_SORTDOWN, HDF_SORTUP, HDI_FORMAT, HDITEMW, HDM_GETITEMW};
        unsafe {
            let icc = INITCOMMONCONTROLSEX {
                dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
                dwICC: ICC_WIN95_CLASSES
                    | ICC_BAR_CLASSES
                    | ICC_TAB_CLASSES
                    | ICC_LISTVIEW_CLASSES
                    | ICC_TREEVIEW_CLASSES,
            };
            InitCommonControlsEx(&icc);
            let instance = GetModuleHandleW(null());
            register_main_classes(instance, w!("RookparcelListSortTestWnd"));
            let hwnd = CreateWindowExW(
                0,
                w!("RookparcelListSortTestWnd"),
                w!("Rookparcel list sort test"),
                WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
                0,
                0,
                900,
                600,
                null_mut(),
                null_mut(),
                instance,
                null(),
            );
            assert!(!hwnd.is_null());
            let window = TestWindow(hwnd);
            let session = Session::start_mock(
                Settings::default(),
                MockConfig { initial_torrents: 0, active_fraction: 0.0, ..MockConfig::default() },
            );
            let mut prefs = Prefs::default();
            prefs.set_bool("ui.show_add_dialog", false);
            // a stored sort shows from the start, its arrow included
            prefs.set(detail::TRACKERS_SORT_KEY, "3:desc".to_owned());
            init(hwnd, session, prefs);
            select_page(Page::Peers);
            let id = TorrentId::from_raw(7);
            with_app(|a| a.detail.select(Some(id)));
            let (peers_lv, trackers_lv) =
                with_app(|a| (a.pages[Page::Peers.index()], a.pages[Page::Trackers.index()])).unwrap();
            let peer = |ip: &str, down: u32| PeerInfo {
                ip: ip.parse().unwrap(),
                client: "libtorrent".into(),
                flags: PeerFlags::INTERESTING,
                source: PeerSource::TRACKER,
                progress_ppm: 0,
                down_speed: down,
                up_speed: 0,
                remote_dl_rate: 0,
                total_download: 0,
                total_upload: 0,
                download_queue_length: 0,
                upload_queue_length: 0,
                num_hashfails: 0,
                is_web_seed: false,
                url: None,
            };
            let update = |peers: Vec<PeerInfo>| {
                with_app(|a| a.alerts.push(Alert::PeerInfo { id, peers }));
                on_alerts(hwnd);
            };
            update(vec![peer("10.0.0.9:1", 500), peer("10.0.0.10:1", 0), peer("10.0.0.2:1", 9000)]);
            // 10.0.0.9, the engine's first
            controls::set_state(peers_lv, Some(0), true, true);

            let click = |page: Page, col: i32| {
                let lv = with_app(|a| a.pages[page.index()]).unwrap();
                let mut nm: NMLISTVIEW = zeroed();
                nm.hdr = NMHDR { hwndFrom: lv, idFrom: IDC_PAGE + page.index(), code: LVN_COLUMNCLICK };
                nm.iItem = -1;
                nm.iSubItem = col;
                SendMessageW(hwnd, WM_NOTIFY, nm.hdr.idFrom, &nm as *const _ as LPARAM);
            };
            let arrows = |lv: HWND, n: usize| {
                let header = send(lv, LVM_GETHEADER, 0, 0) as HWND;
                (0..n)
                    .map(|i| {
                        let mut it: HDITEMW = zeroed();
                        it.mask = HDI_FORMAT;
                        send(header, HDM_GETITEMW, i, &mut it as *mut _ as LPARAM);
                        match it.fmt & (HDF_SORTUP | HDF_SORTDOWN) {
                            f if f == HDF_SORTUP => '^',
                            f if f == HDF_SORTDOWN => 'v',
                            _ => '-',
                        }
                    })
                    .collect::<String>()
            };
            let state = |page: Page| {
                let lv = with_app(|a| a.pages[page.index()]).unwrap();
                let rows = with_app(|a| a.detail.rows(page)).unwrap();
                let names: Vec<String> =
                    (0..rows).filter_map(|r| with_app(|a| a.detail.cell(page, r, 0))).collect();
                let key = detail::sort_key(page).unwrap();
                (
                    names.join(" "),
                    controls::selected(lv),
                    controls::focused(lv),
                    arrows(lv, page.columns().len()),
                    with_app(|a| a.prefs.get(key).map(str::to_owned)).flatten(),
                )
            };
            let start = state(Page::Peers);
            let trackers_start = arrows(trackers_lv, detail::TRACKER_COLUMNS.len());
            click(Page::Peers, 4);
            let by_speed = state(Page::Peers);
            // the engine's next update re-sorts: 10.0.0.9 is now the fastest
            update(vec![peer("10.0.0.9:1", 9000), peer("10.0.0.10:1", 100), peer("10.0.0.2:1", 0)]);
            let updated = state(Page::Peers);
            // and 10.0.0.9 leaves: the selection goes with it
            update(vec![peer("10.0.0.10:1", 100), peer("10.0.0.2:1", 0)]);
            let left = state(Page::Peers);
            controls::set_state(peers_lv, None, false, false);
            controls::set_state(peers_lv, Some(1), true, true);
            click(Page::Peers, 4);
            let reversed = state(Page::Peers);
            click(Page::Peers, 4);
            let unsorted = state(Page::Peers);

            // the stored tracker sort (seeds, most first); a click on the name starts anew; the
            // DHT, LSD and PeX rows stay on top (issue #16)
            let tracker = |url: &str, seeds: u32| AnnounceEntry {
                url: url.into(),
                scrape_complete: Some(seeds),
                ..Default::default()
            };
            let source = |kind, state| rookparcel_core::PeerSourceEntry { kind, state, seeds: 0, peers: 0 };
            with_app(|a| {
                a.alerts.push(Alert::TrackerList {
                    id,
                    trackers: vec![tracker("udp://a", 5), tracker("udp://c", 1), tracker("udp://b", 40)],
                    sources: vec![
                        source(
                            rookparcel_core::PeerSourceKind::Dht,
                            rookparcel_core::PeerSourceState::Working,
                        ),
                        source(
                            rookparcel_core::PeerSourceKind::Lsd,
                            rookparcel_core::PeerSourceState::Disabled,
                        ),
                        source(
                            rookparcel_core::PeerSourceKind::Pex,
                            rookparcel_core::PeerSourceState::Waiting,
                        ),
                    ],
                })
            });
            on_alerts(hwnd);
            let icon = |row: usize| {
                let mut it: LVITEMW = zeroed();
                it.mask = LVIF_IMAGE;
                it.iItem = row as i32;
                send(trackers_lv, LVM_GETITEMW, 0, &mut it as *mut _ as LPARAM);
                it.iImage
            };
            let icons: Vec<i32> = (0..4).map(icon).collect();
            // udp://b, the most seeds, under the three
            controls::set_state(trackers_lv, Some(3), true, true);
            let trackers_stored = state(Page::Trackers);
            click(Page::Trackers, 0);
            let trackers_by_name = state(Page::Trackers);
            drop(window);

            let s = |v: &str| Some(v.to_owned());
            assert_eq!(
                start,
                ("10.0.0.9 10.0.0.10 10.0.0.2".into(), vec![0], Some(0), "-----------".into(), None)
            );
            assert_eq!(trackers_start, "---v--", "the stored sort's arrow from the start");
            assert_eq!(
                by_speed,
                ("10.0.0.2 10.0.0.9 10.0.0.10".into(), vec![1], Some(1), "----v------".into(), s("4:desc"))
            );
            assert_eq!(
                updated,
                ("10.0.0.9 10.0.0.10 10.0.0.2".into(), vec![0], Some(0), "----v------".into(), s("4:desc"))
            );
            assert_eq!((left.0.as_str(), left.1.as_slice()), ("10.0.0.10 10.0.0.2", &[][..]));
            assert_eq!(
                reversed,
                ("10.0.0.2 10.0.0.10".into(), vec![0], Some(0), "----^------".into(), s("4:asc"))
            );
            assert_eq!(unsorted, ("10.0.0.10 10.0.0.2".into(), vec![1], Some(1), "-----------".into(), None));
            let sources = "[DHT] [Local Peer Discovery] [Peer Exchange]";
            assert_eq!(
                trackers_stored,
                (
                    format!("{sources} udp://b udp://a udp://c"),
                    vec![3],
                    Some(3),
                    "---v--".into(),
                    s("3:desc")
                )
            );
            assert_eq!(
                trackers_by_name,
                (format!("{sources} udp://a udp://b udp://c"), vec![4], Some(4), "^-----".into(), s("0:asc"))
            );
            use rookparcel_frontend::icons::StateIcon as I;
            let states = [I::TrackerWorking, I::TrackerNotContacted, I::TrackerUpdating];
            assert_eq!(icons[..3], states.map(|i| i as i32), "the sources' icons");
        }
    }

    #[test]
    fn only_torrent_paths_join_a_batch() {
        assert!(torrent_path(r#""C:\With spaces\a.TORRENT""#));
        assert!(torrent_path("b.torrent"));
        assert!(!torrent_path("b.torrent.loaded"));
        assert!(!torrent_path("https://example.invalid/a.torrent"));
        assert!(!torrent_path("magnet:?xt=urn:btih:00&dn=a.torrent"));
    }

    #[test]
    fn the_waiting_window_keeps_a_second_starts_torrents() {
        unsafe {
            let waiting = waiting_window();
            assert!(!waiting.is_null());
            let _window = TestWindow(waiting);
            assert_eq!(FindWindowW(waiting_class(), null()), waiting);
            // what `instance::forward` sends: NUL-separated, ended by an empty string
            let mut payload: Vec<u16> = Vec::new();
            for s in ["C:\\a.torrent", "magnet:?xt=urn:btih:00"] {
                payload.extend(s.encode_utf16());
                payload.push(0);
            }
            payload.push(0);
            let cds = COPYDATASTRUCT {
                dwData: COPYDATA_ARGS,
                cbData: (payload.len() * 2) as u32,
                lpData: payload.as_ptr() as *mut _,
            };
            assert_eq!(SendMessageW(waiting, WM_COPYDATA, 0, &cds as *const _ as LPARAM), 1);
            assert_eq!(close_waiting_window(waiting), ["C:\\a.torrent", "magnet:?xt=urn:btih:00"]);
            assert!(FindWindowW(waiting_class(), null()).is_null());
            assert!(close_waiting_window(null_mut()).is_empty());
        }
    }
}

// ---- RSS ------------------------------------------------------------------------------------
// The RSS Downloader (`rookparcel_frontend::rss`): the timer starts the refreshes that are due,
// the fetches run on the worker's threads and post `WM_APP_RSS`, and `rss_collect` takes their
// results here and adds what the filters chose. The tree's Feeds branch lists the feeds;
// picking one shows its items in the torrent list (µTorrent's way), where a double-click
// downloads one.

/// Locks the RSS Downloader, which the Web UI's request threads lock too (`Hosted::rss`).
/// Hold it briefly and never across a dialog, a message loop or a call that locks it again
/// (`rss_update`, `rss_download`); the lock order is this lock before the Web UI's own
/// ([`web_rss_changed`] may run under it), and the Web UI's threads never wait on this one.
fn rss_lock(rss: &Mutex<Rss>) -> MutexGuard<'_, Rss> {
    rss.lock().unwrap_or_else(|e| e.into_inner())
}

/// The window changed the RSS Downloader: a browser's page reloads it after the next tick.
fn web_rss_changed(a: &App) {
    if let Some(w) = &a.web {
        w.rss_changed();
    }
}

/// `WM_APP_WEBUI` (`POST_RSS`): a browser changed the RSS Downloader. Its downloads go
/// through this window's own RSS add path ([`rss_download`]); the Feeds branch, the feed items
/// and an open RSS Downloader dialog are redrawn; `rss.dat` is saved by the timer
/// (`Rss::dirty`).
unsafe fn on_web_rss() {
    let Some(dialog) = with_app(|a| {
        let reqs = a.web_host.take_rss_downloads();
        rss_download(a, reqs);
        a.rss_dialog
    }) else {
        return;
    };
    unsafe {
        update_feed_tree();
        refresh_feed_rows();
        update_detail_lists();
        if !dialog.is_null() {
            PostMessageW(dialog, crate::rss::WM_RSS_CHANGED, 0, 0);
        }
    }
}

/// `rss.dat`, beside `rookparcel.ini`.
fn rss_file() -> PathBuf {
    data_dir().join(rookparcel_frontend::rss::store::FILE_NAME)
}

/// The proxy feeds and their downloads go through: the engine's, when it carries HTTP
/// tracker connections.
fn rss_proxy(a: &App) -> Option<FetchProxy> {
    FetchProxy::from_settings(&Options::load(&a.prefs, &a.save_path).settings)
}

/// Asks the website for the releases on a worker thread (`update::fetch`, through the proxy
/// the RSS feeds use), which posts the result back (`WM_APP_UPDATE`).
fn start_update_check(hwnd: HWND) {
    let target = hwnd as isize;
    let proxy = with_app(|a| rss_proxy(a)).flatten();
    std::thread::spawn(move || {
        let result: Result<Manifest, String> = update::fetch(proxy);
        crate::posted::post(target as HWND, WM_APP_UPDATE, 0, result);
    });
}

/// `WM_APP_UPDATE`: an automatic check's newer version goes to the status bar (until clicked)
/// and to the Logger, and once per version into the message box (D44); its failure goes to
/// the Logger only. Help > Check for Updates answers in a message box. The newest version a
/// box was shown for is kept as `update.seen`.
unsafe fn update_done(hwnd: HWND, result: Result<Manifest, String>) {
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
    // the boxes wait for the PIN while locked (D69)
    unsafe {
        match (f.kind, f.answer) {
            (Kind::Automatic, Ok(Some(v))) => {
                show_update_notice(hwnd);
                // not over the desktop of a window in the tray or minimized (a `--minimized`
                // start at login): the box waits for the window (`WM_APP_HELD_UPDATE`)
                if f.announce && (IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0) {
                    with_app(|a| a.update_held = Some(v));
                } else if f.announce {
                    show_or_hold(hwnd, Popup::Update(v));
                }
            }
            (Kind::Automatic, Ok(None)) => show_update_notice(hwnd),
            (Kind::Automatic, Err(_)) => {}
            (Kind::Manual, Ok(Some(v))) => show_or_hold(hwnd, Popup::Update(v)),
            (Kind::Manual, Ok(None)) => show_or_hold(hwnd, Popup::Info(tr!(UpdateNewest, version = current))),
            (Kind::Manual, Err(e)) => show_or_hold(hwnd, Popup::Error(tr!(UpdateFailed, error = e))),
        }
    }
}

/// The box for a newer version `v`: a Rookparcel the setup installed offers to download and
/// install it (D45, `updater`), a portable one to open its download page.
unsafe fn offer_update(hwnd: HWND, v: &Version) {
    let current = Version::current();
    let Some(mode) = updater::installed() else {
        if dialogs::ask(hwnd, &tr!(UpdateNewer, version = v, current)) {
            open_url(hwnd, &v.release_url());
        }
        return;
    };
    let text = tr!(UpdateInstallAsk, version = v, current);
    match dialogs::choose(hwnd, &text, &[tr!(UpdateInstallBtn), tr!(UpdateOpenPageBtn)]) {
        Some(0) => unsafe { install_update(hwnd, v, mode) },
        Some(_) => open_url(hwnd, &v.release_url()),
        None => {}
    }
}

/// Downloads `v`'s setup (a progress dialog), asks to close, starts the setup and exits: the
/// setup waits for this process, installs and starts the new version.
unsafe fn install_update(hwnd: HWND, v: &Version, mode: updater::InstallMode) {
    let proxy = with_app(|a| rss_proxy(a)).flatten();
    let Some(setup) = updater::download(hwnd, v, proxy) else { return };
    if !dialogs::ask(hwnd, &tr!(UpdateInstallNow, version = v)) {
        return;
    }
    match updater::run_setup(&setup, mode) {
        Ok(()) => {
            with_app(|a| a.quitting = true);
            unsafe { DestroyWindow(hwnd) };
        }
        Err(e) => {
            let error = format!("{}: {e}", setup.path.display());
            dialogs::error(hwnd, &tr!(UpdateDownloadFailed, version = v, error));
        }
    }
}

/// Shows or hides the status bar's update notice (`App::updates`): its own first part, with the
/// application icon, before the network part; the other parts move along.
unsafe fn show_update_notice(hwnd: HWND) {
    let Some((status, notice, icon)) = with_app(|a| {
        // every part's text and the network icon are sent again at their new places
        a.status_texts.clear();
        a.net_shown = None;
        a.net_tip.clear();
        (a.status, a.updates.notice().map(|v| tr!(UpdateNotice, version = v)), a.icon_small)
    }) else {
        return;
    };
    unsafe {
        layout(hwnd);
        // the tooltip shows a part's text when it does not fit
        let w = wide(notice.as_deref().unwrap_or_default());
        send(status, SB_SETTIPTEXTW, 0, w.as_ptr() as LPARAM);
        // the network part's tooltip moves with it (`update_status_bar` sets it again)
        let none = wide("");
        send(status, SB_SETTIPTEXTW, 1, none.as_ptr() as LPARAM);
        if notice.is_some() {
            send(status, SB_SETTEXTW, 0, w.as_ptr() as LPARAM);
            send(status, SB_SETICON, 0, icon as LPARAM);
        }
        update_status_bar();
    }
}

/// The network part's tooltip ("Your address as trackers see it", D54) on the part where it is
/// now (`first`: after the update notice, when there is one). A status bar's own tooltip shows
/// only for a part whose text is cut off, so the part has a tooltip of its own
/// ([`crate::help::part_tip`]); it is moved only when its place or text changed, as moving it
/// takes a showing tip away.
unsafe fn place_net_tip(status: HWND, first: usize) {
    unsafe {
        let mut r: RECT = zeroed();
        if send(status, SB_GETRECT, first, &mut r as *mut RECT as LPARAM) == 0 {
            return;
        }
        let Some((tip, text)) = with_app(|a| {
            let now = (r.left, r.top, r.right, r.bottom, a.net_tip.clone());
            (a.net_tip_at.as_ref() != Some(&now)).then(|| {
                a.net_tip_at = Some(now);
                (a.net_part_tip, a.net_tip.clone())
            })
        })
        .flatten() else {
            return;
        };
        let part = (!text.is_empty()).then_some((r, text.as_str()));
        // without a width the tooltip shows its lines as one
        let width = scale(360, GetDpiForWindow(status).max(96));
        SendMessageW(tip, TTM_SETMAXTIPWIDTH, 0, width as LPARAM);
        crate::help::place_part_tip(tip, status, part);
    }
}

/// The download and upload parts' tooltips ("Click to set the download limit") on the parts
/// where they are now (`first`: after the update notice, when there is one), each a tooltip of
/// its own as the network part's ([`place_net_tip`]), moved only when its part moved.
unsafe fn place_limit_tips(status: HWND, first: usize) {
    unsafe {
        for (k, download) in [true, false].into_iter().enumerate() {
            let mut r: RECT = zeroed();
            if send(status, SB_GETRECT, first + 2 + k, &mut r as *mut RECT as LPARAM) == 0 {
                continue;
            }
            let Some(Some(tip)) = with_app(|a| {
                let now = Some((r.left, r.top, r.right, r.bottom));
                (a.limit_tips_at[k] != now).then(|| {
                    a.limit_tips_at[k] = now;
                    a.limit_tips[k]
                })
            }) else {
                continue;
            };
            crate::help::place_part_tip(tip, status, Some((r, limits::tooltip(download))));
        }
    }
}

/// Which limit the status bar's part `spec` sets: the download part's (`true`) or the upload
/// part's, the third and fourth after the update notice when there is one.
fn limit_part(spec: usize) -> Option<bool> {
    let first = with_app(|a| usize::from(a.updates.notice().is_some()))?;
    match spec.checked_sub(first)? {
        2 => Some(true),
        3 => Some(false),
        _ => None,
    }
}

/// The status bar's download or upload part was clicked: its global limit menu at the
/// pointer, its pick carried out as the tray's is ([`on_command`]).
unsafe fn limit_menu(hwnd: HWND, download: bool) {
    unsafe {
        let Some(m) = with_app(|a| limits::menu(&a.prefs, a.scheduler.mode(), download)) else {
            return;
        };
        let mut p: POINT = zeroed();
        GetCursorPos(&mut p);
        let id = popup(hwnd, build_limit_menu(&m), p.x, p.y);
        if id != 0 {
            on_command(hwnd, id);
        }
    }
}

thread_local! {
    /// The limits (bytes) of the global limit menus last built, download and upload, by item:
    /// a pick is the limit it showed, even when the configured one changed meanwhile (a
    /// browser, the other menu) and the choices moved.
    static LIMIT_CHOICES: RefCell<[Vec<u32>; 2]> = const { RefCell::new([Vec::new(), Vec::new()]) };
}

/// The global download or upload limit menu (`limits::menu`): the scheduler's note greyed on
/// top while it holds the speed down, the choices with the configured one checked (greyed
/// then), a separator and Custom..., which opens Preferences > Bandwidth.
unsafe fn build_limit_menu(m: &limits::Menu) -> HMENU {
    LIMIT_CHOICES
        .with(|c| c.borrow_mut()[usize::from(!m.download)] = m.choices.iter().map(|c| c.bytes).collect());
    unsafe {
        let menu = CreatePopupMenu();
        if let Some(note) = m.note {
            append_flags(menu, MF_GRAYED, 0, note);
            separator(menu);
        }
        let base = if m.download { cmd::GLOBAL_DL_BASE } else { cmd::GLOBAL_UL_BASE };
        for (i, c) in m.choices.iter().enumerate() {
            append_flags(menu, checked(c.checked) | grayed(!m.enabled), base + i as u16, &c.text);
        }
        separator(menu);
        append(menu, cmd::LIMIT_CUSTOM, m.custom);
        menu
    }
}

/// A global limit menu's item: a limit or Custom....
fn is_limit_command(id: u16) -> bool {
    id == cmd::LIMIT_CUSTOM
        || (cmd::GLOBAL_DL_BASE..cmd::GLOBAL_DL_BASE + cmd::GLOBAL_LIMIT_COUNT).contains(&id)
        || (cmd::GLOBAL_UL_BASE..cmd::GLOBAL_UL_BASE + cmd::GLOBAL_LIMIT_COUNT).contains(&id)
}

/// A pick in a global limit menu ([`build_limit_menu`], `i` its `limits::Menu::choices`
/// index): the limit stored and applied as Preferences' OK does, and the bar shows it now.
/// Nothing while the scheduler holds the speed down (the choices are greyed then).
unsafe fn set_global_limit(hwnd: HWND, download: bool, i: usize) {
    let language = language_choice();
    let shown = LIMIT_CHOICES.with(|c| c.borrow()[usize::from(!download)].get(i).copied());
    let applied = with_app(|a| {
        let m = limits::menu(&a.prefs, a.scheduler.mode(), download);
        let Some(bytes) = shown.or_else(|| m.choices.get(i).map(|c| c.bytes)).filter(|_| m.enabled) else {
            return false;
        };
        let mut o = Options::load(&a.prefs, &a.save_path);
        o.gui.language = language;
        limits::set(&mut o, download, bytes);
        apply_options(a, &o);
        true
    });
    if applied == Some(true) {
        unsafe {
            update_menu(hwnd);
            update_status_bar();
        }
    }
}

/// Whether the mouse is over the status bar's update notice (`child` is the window under it).
unsafe fn over_update_notice(child: HWND) -> bool {
    let Some(Some(status)) = with_app(|a| a.updates.notice().is_some().then_some(a.status)) else {
        return false;
    };
    if child != status {
        return false;
    }
    unsafe {
        let mut r: RECT = zeroed();
        send(status, SB_GETRECT, 0, &mut r as *mut RECT as LPARAM);
        let mut p: POINT = zeroed();
        GetCursorPos(&mut p);
        ScreenToClient(status, &mut p);
        PtInRect(&r, p) != 0
    }
}

/// How wide `text` is in `hwnd`'s font.
pub(crate) unsafe fn text_width(hwnd: HWND, text: &str) -> i32 {
    unsafe {
        let dc = GetDC(hwnd);
        let old = SelectObject(dc, send(hwnd, WM_GETFONT, 0, 0) as HGDIOBJ);
        let w: Vec<u16> = text.encode_utf16().collect();
        let mut size: SIZE = zeroed();
        GetTextExtentPoint32W(dc, w.as_ptr(), w.len() as i32, &mut size);
        SelectObject(dc, old);
        ReleaseDC(hwnd, dc);
        size.cx
    }
}

/// Opens `url` in the default browser.
pub(crate) fn open_url(hwnd: HWND, url: &str) {
    let u = wide(url);
    unsafe { ShellExecuteW(hwnd, w!("open"), u.as_ptr(), null(), null(), SW_SHOWNORMAL) };
}

/// The trackers for new downloads follow the preferences (D66); the engine has the new list at
/// once, a changed address is fetched by the timer.
fn configure_tracker_list(a: &mut App, gui: &GuiOptions) {
    if let Some(t) = a.trackers.as_mut() {
        t.configure(tracker_list::Config::of(gui));
        tracker_list_timer(a);
    }
}

/// Once a second: takes a finished fetch of the tracker list and starts one that is due (on
/// the list's own thread, through the proxy the feeds use), and hands the engine the list when
/// it changed. Nothing in a remote window or a demo (`App::trackers`).
fn tracker_list_timer(a: &mut App) {
    let Some(t) = a.trackers.as_mut() else { return };
    let (prefs, save_path) = (&a.prefs, &a.save_path);
    let lines = t.tick(|| FetchProxy::from_settings(&Options::load(prefs, save_path).settings));
    if let Some(tiers) = t.take_tiers() {
        a.handle.set_extra_trackers(tiers);
    }
    for line in lines {
        a.detail.push_log(format!("{} {line}", now_hms()));
    }
}

/// Once a second: the refreshes that are due, and `rss.dat` when it changed.
fn rss_timer(a: &mut App) {
    let now = unix_now();
    let mut guard = rss_lock(&a.rss);
    let r = &mut *guard;
    if r.d.next_due().is_some_and(|t| t <= now) && r.d.due_feeds(now).iter().any(|&id| !r.worker.is_busy(id))
    {
        let proxy = rss_proxy(a);
        r.worker.refresh_due(&r.d, now, proxy.as_ref());
    }
    let error = if r.dirty {
        r.dirty = false;
        r.d.save(&rss_file()).err()
    } else {
        None
    };
    drop(guard);
    if let Some(e) = error {
        let line = tr!(LogNotSaved, file = rss_file().display(), error = e);
        a.detail.push_log(format!("{} {line}", now_hms()));
    }
}

/// Starts refreshing feed `feed` now (`None`: every enabled feed).
fn rss_update(a: &mut App, feed: Option<FeedId>) {
    let proxy = rss_proxy(a);
    let mut guard = rss_lock(&a.rss);
    let r = &mut *guard;
    let ids: Vec<FeedId> = match feed {
        Some(id) => vec![id],
        None => r.d.feeds.iter().filter(|f| f.enabled).map(|f| f.id).collect(),
    };
    for id in ids {
        r.worker.refresh(&r.d, id, proxy.as_ref());
    }
    drop(guard);
    web_rss_changed(a);
}

/// `WM_APP_RSS`: the finished fetches into the downloader, and their torrents into the session.
unsafe fn rss_collect() {
    let Some((changed, logged, dialog)) = with_app(|a| {
        let proxy = rss_proxy(a);
        let c = {
            let mut guard = rss_lock(&a.rss);
            let r = &mut *guard;
            let c = r.worker.collect(&mut r.d, unix_now(), proxy.as_ref());
            r.dirty |= c.changed;
            c
        };
        let (changed, logged) = (c.changed, !c.log.is_empty());
        for line in c.log {
            a.detail.push_log(format!("{} {line}", now_hms()));
        }
        for (req, d) in c.adds {
            rss_add(a, req, d);
        }
        if changed {
            web_rss_changed(a);
        }
        (changed, logged, a.rss_dialog)
    }) else {
        return;
    };
    unsafe {
        if changed {
            update_feed_tree();
            refresh_feed_rows();
            if !dialog.is_null() {
                PostMessageW(dialog, crate::rss::WM_RSS_CHANGED, 0, 0);
            }
        }
        if logged {
            update_detail_lists();
        }
    }
}

/// Adds a torrent the downloader asked for: its label, "highest priority" (the top of the
/// queue once added) and "paused state" (µTorrent's Pause) as the Add dialog's would be.
fn rss_add(a: &mut App, req: AddRequest, d: Download) {
    if let Some(key) = d.info_hashes().map(|h| h.key_hex()) {
        if a.list.ids().any(|id| a.list.get(id).is_some_and(|s| s.info_hashes.key_hex() == key)) {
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
    p.flags = TorrentFlags::DEFAULT;
    GuiOptions::load(&a.prefs, &a.save_path).apply_to_new(&mut p);
    a.scheduler.apply_to_new(&mut p);
    req.apply_to(&mut p);
    if magnet {
        // the item's title until the metadata names it
        p.name = Some(req.title.clone());
    }
    add_without_dialog(a, p);
    if let Err(e) = a.prefs.save() {
        a.detail.push_log(format!("{} {}", now_hms(), tr!(LogPrefsNotSaved, error = e)));
    }
}

/// Starts the downloads `reqs` ask for (the magnet links are added at once): the window's own
/// (a filter, a double-click on an item) and a browser's (`on_web_rss`) alike.
fn rss_download(a: &mut App, reqs: Vec<AddRequest>) {
    if reqs.is_empty() {
        return;
    }
    let proxy = rss_proxy(a);
    let (lines, now) = {
        let mut r = rss_lock(&a.rss);
        let lines: Vec<String> = reqs
            .iter()
            .map(|q| {
                let feed = r.d.feed(q.feed).map(|f| f.name().to_owned()).unwrap_or_default();
                tr!(RssLogDownloading, name = feed, title = q.title)
            })
            .collect();
        let now = r.worker.download(reqs, proxy.as_ref());
        r.dirty = true;
        (lines, now)
    };
    for line in lines {
        a.detail.push_log(format!("{} {line}", now_hms()));
    }
    for (req, d) in now {
        rss_add(a, req, d);
    }
    web_rss_changed(a);
}

/// Shows feed items in the list (`Some(None)`: every feed's) or, with `None`, the torrents.
unsafe fn show_feed_items(view: Option<Option<FeedId>>) {
    unsafe {
        let Some((lv, was)) = with_app(|a| {
            let was = a.feed_view;
            if was.is_none() && view.is_some() {
                // keep the torrent columns' widths and order for the way back
                sync_columns(a);
            }
            a.feed_view = view;
            a.feed_rows = view.map(|f| rss_view::item_rows(&rss_lock(&a.rss).d, f)).unwrap_or_default();
            (a.lv, was)
        }) else {
            return;
        };
        if was.is_some() == view.is_some() {
            if view.is_some() {
                controls::set_state(lv, None, false, false);
                let n = with_app(|a| a.feed_rows.len()).unwrap_or(0);
                controls::set_count(lv, n);
                InvalidateRect(lv, null(), 1);
            }
            return;
        }
        controls::set_state(lv, None, false, false);
        rebuild_columns();
        if view.is_none() {
            refresh_list();
        }
        selection_changed();
        update_toolbar();
    }
}

/// The feed item columns at the window's DPI.
unsafe fn set_feed_columns() {
    let Some((lv, cols, n)) = with_app(|a| {
        let cols: Vec<(&'static str, i32, bool)> = rss_view::ITEM_COLUMNS
            .iter()
            .map(|&(t, w, right)| (lang::text(t), scale(w, a.dpi), right))
            .collect();
        (a.lv, cols, a.feed_rows.len())
    }) else {
        return;
    };
    unsafe {
        controls::set_columns(lv, &cols);
        controls::set_sort_arrow(lv, cols.len(), None, false);
        controls::set_count(lv, n);
        InvalidateRect(lv, null(), 1);
    }
}

/// The feed items again after a fetch (when the list shows them).
unsafe fn refresh_feed_rows() {
    let Some((lv, n)) = with_app(|a| {
        let view = a.feed_view?;
        a.feed_rows = rss_view::item_rows(&rss_lock(&a.rss).d, view);
        Some((a.lv, a.feed_rows.len()))
    })
    .flatten() else {
        return;
    };
    unsafe {
        controls::set_count(lv, n);
        InvalidateRect(lv, null(), 0);
    }
}

/// The tree's Feeds branch: the feeds' names, rebuilt when feeds came or went. A feed shown in
/// the list that went away gives the list back to the torrents.
unsafe fn update_feed_tree() {
    unsafe {
        let Some((tree, feeds, current, view)) = with_app(|a| {
            let feeds: Vec<(FeedId, String)> =
                rss_lock(&a.rss).d.feeds.iter().map(|f| (f.id, f.name().to_owned())).collect();
            (a.tree, feeds, a.feed_tree.clone(), a.feed_view)
        }) else {
            return;
        };
        let set_text = |h: HTREEITEM, text: &str| {
            let mut t = wide(text);
            let mut item: TVITEMW = zeroed();
            item.mask = TVIF_TEXT;
            item.hItem = h;
            item.pszText = t.as_mut_ptr();
            send(tree, TVM_SETITEMW, 0, &item as *const _ as LPARAM);
        };
        let same = current.len() == feeds.len() + 1
            && current.iter().skip(1).zip(&feeds).all(|((_, id), (fid, _))| *id == Some(*fid));
        if same {
            for ((h, _), (_, name)) in current.iter().skip(1).zip(&feeds) {
                set_text(*h, name);
            }
            return;
        }
        with_app(|a| a.feed_tree_busy = true);
        if let Some(&(root, _)) = current.first() {
            send(tree, TVM_DELETEITEM, 0, root);
        }
        let root = insert_tree(tree, TVI_ROOT, tr!(CatFeeds), FEED_PARAM, UiIcon::Feeds);
        let mut items = vec![(root, None)];
        for (i, (id, name)) in feeds.iter().enumerate() {
            items.push((insert_tree(tree, root, name, FEED_PARAM + i + 1, UiIcon::Feeds), Some(*id)));
        }
        send(tree, TVM_EXPAND, TVE_EXPAND as usize, root);
        let torrents = with_app(|a| {
            a.feed_tree = items.clone();
            a.feed_tree_busy = false;
            a.tree_items.first().map(|t| t.0)
        })
        .flatten();
        if let Some(shown) = view {
            // select the shown feed's new node, or the torrents when it went away
            match items.iter().find(|(_, f)| *f == shown).map(|x| x.0).or(torrents) {
                Some(h) => {
                    send(tree, TVM_SELECTITEM, TVGN_CARET as usize, h);
                }
                None => show_feed_items(None),
            }
        }
    }
}

/// The right-click menu of the feed item list.
unsafe fn feed_item_menu(hwnd: HWND, p: POINT) {
    unsafe {
        let Some(lv) = with_app(|a| a.lv) else { return };
        let any = !controls::selected(lv).is_empty();
        let menu = CreatePopupMenu();
        append_flags(menu, grayed(!any), cmd::ITEM_DOWNLOAD, tr!(MenuDownload));
        separator(menu);
        append(menu, cmd::RSS, tr!(MenuRss));
        match popup(hwnd, menu, p.x, p.y) {
            cmd::ITEM_DOWNLOAD => download_feed_items(),
            0 => {}
            id => on_command(hwnd, id),
        }
    }
}

/// Downloads the selected feed items (a double-click, or the menu's Download).
unsafe fn download_feed_items() {
    let Some(lv) = with_app(|a| a.lv) else { return };
    let rows = unsafe { controls::selected(lv) };
    with_app(|a| {
        let now = unix_now();
        let picked: Vec<(FeedId, String)> =
            rows.iter().filter_map(|&r| a.feed_rows.get(r)).map(|r| (r.feed, r.id.clone())).collect();
        let reqs: Vec<AddRequest> = {
            let mut r = rss_lock(&a.rss);
            picked.into_iter().filter_map(|(feed, id)| r.d.request_item(feed, &id, now)).collect()
        };
        rss_download(a, reqs);
    });
    unsafe {
        refresh_feed_rows();
        update_detail_lists();
    }
}

/// The right-click menu of the tree's Feeds branch (µTorrent's: Add RSS Feed, Edit Feed,
/// Disable Feed, Update Feed, Delete Feed).
unsafe fn tree_menu(hwnd: HWND, tree: HWND, p: POINT, keyboard: bool) {
    unsafe {
        let h = if keyboard {
            send(tree, TVM_GETNEXTITEM, TVGN_CARET as usize, 0) as HTREEITEM
        } else {
            let mut ht: TVHITTESTINFO = zeroed();
            ht.pt = p;
            windows_sys::Win32::Graphics::Gdi::ScreenToClient(tree, &mut ht.pt);
            send(tree, TVM_HITTEST, 0, &mut ht as *mut _ as LPARAM) as HTREEITEM
        };
        // the Tags group (D76): its root, No Tag, or a tag (`Some(name)`)
        let tag_row = with_app(|a| {
            let i = a.tree_items.iter().position(|(x, _)| *x == h)?;
            match &a.tree_items[i].1 {
                _ if i == TREE_TAGS => Some(None),
                Filter::Tag(t) if t.is_empty() => Some(None),
                Filter::Tag(t) => Some(Some(t.clone())),
                _ => None,
            }
        })
        .flatten();
        if let Some(tag) = tag_row {
            return tag_menu(hwnd, p, tag);
        }
        let Some((feed, enabled)) = with_app(|a| {
            let feed = a.feed_tree.iter().find(|(x, _)| *x == h)?.1;
            let enabled = feed.and_then(|id| rss_lock(&a.rss).d.feed(id).map(|f| f.enabled)).unwrap_or(true);
            Some((feed, enabled))
        })
        .flatten() else {
            return;
        };
        let menu = CreatePopupMenu();
        append(menu, cmd::FEED_ADD, tr!(MenuAddFeed));
        append_flags(menu, grayed(feed.is_none()), cmd::FEED_EDIT, tr!(MenuEditFeed));
        let toggle = if enabled { tr!(MenuDisableFeed) } else { tr!(MenuEnableFeed) };
        append_flags(menu, grayed(feed.is_none()), cmd::FEED_TOGGLE, toggle);
        icons::tag_item(menu, if enabled { UiIcon::FeedDisabled } else { UiIcon::Feeds });
        append(menu, cmd::FEED_UPDATE, tr!(MenuUpdateFeed));
        append_flags(menu, grayed(feed.is_none()), cmd::FEED_REMOVE, tr!(MenuDeleteFeed));
        separator(menu);
        append(menu, cmd::RSS, tr!(MenuRss));
        let id = popup(hwnd, menu, p.x, p.y);
        feed_command(hwnd, id, feed);
    }
}

/// The tree's Tags group's right-click menu (D76): New Tag... (made known, on no torrent) and,
/// on a tag's row (`tag`), Delete Tag.
unsafe fn tag_menu(hwnd: HWND, p: POINT, tag: Option<String>) {
    unsafe {
        let menu = build_tag_menu(tag.is_some());
        match (popup(hwnd, menu, p.x, p.y), tag) {
            (cmd::TAG_NEW, _) => new_tag(hwnd, &[]),
            (cmd::TAG_DELETE, Some(t)) => delete_tag(hwnd, &t),
            _ => {}
        }
    }
}

/// [`tag_menu`]'s items: Delete Tag greyed but on a tag's row.
unsafe fn build_tag_menu(on_tag: bool) -> HMENU {
    unsafe {
        let menu = CreatePopupMenu();
        append(menu, cmd::TAG_NEW, tr!(MenuNewTag));
        append_flags(menu, grayed(!on_tag), cmd::TAG_DELETE, tr!(MenuDeleteTag));
        menu
    }
}

/// A button the category list draws at the end of a row: New Tag on the Tags group's row, and
/// Delete Tag on the selected tag's.
#[derive(Clone, Copy, Debug, PartialEq)]
enum TreeButton {
    NewTag,
    DeleteTag,
}

impl TreeButton {
    fn icon(self) -> UiIcon {
        match self {
            TreeButton::NewTag => UiIcon::NewLabel,
            TreeButton::DeleteTag => UiIcon::Remove,
        }
    }

    fn command(self) -> u16 {
        match self {
            TreeButton::NewTag => cmd::TREE_TAG_NEW,
            TreeButton::DeleteTag => cmd::TREE_TAG_DELETE,
        }
    }

    /// Its tooltip: the right-click menu's text for the same command.
    fn tip(self) -> String {
        lang::plain(match self {
            TreeButton::NewTag => tr!(MenuNewTag),
            TreeButton::DeleteTag => tr!(MenuDeleteTag),
        })
    }
}

/// The category list's button under `pt` (client coordinates): its row, which, and where.
unsafe fn tree_button_at(tree: HWND, pt: POINT) -> Option<(HTREEITEM, TreeButton, RECT)> {
    unsafe {
        let mut hit: TVHITTESTINFO = zeroed();
        hit.pt = pt;
        let item = send(tree, TVM_HITTEST, 0, &mut hit as *mut TVHITTESTINFO as LPARAM) as HTREEITEM;
        if item == 0 {
            return None;
        }
        let button = tree_button(tree, item)?;
        let r = tree_button_rect(tree, item).filter(|r| PtInRect(r, pt) != 0)?;
        Some((item, button, r))
    }
}

/// Puts the row buttons' tooltip on the button under `pt`, or on nothing, when that changed.
/// While it is on a button, the tree's own tooltip (a clipped row's whole text) is off: popped
/// only, it came back on its own timer, the pointer still on the same row.
unsafe fn place_tree_tip(tree: HWND, pt: POINT) {
    unsafe {
        let at = tree_button_at(tree, pt);
        let (tip, was) = TREE_TIP.with(|t| t.get());
        let now = at.map(|(item, button, r)| (item, button, [r.left, r.top, r.right, r.bottom]));
        if now == was {
            return;
        }
        if now.is_some() != was.is_some() {
            let own = send(tree, TVM_GETTOOLTIPS, 0, 0) as HWND;
            if !own.is_null() {
                send(own, TTM_ACTIVATE, now.is_none() as WPARAM, 0);
            }
        }
        TREE_TIP.with(|t| t.set((tip, now)));
        let text = at.map(|(_, button, r)| (r, button.tip()));
        crate::help::place_part_tip(tip, tree, text.as_ref().map(|(r, s)| (*r, s.as_str())));
    }
}

/// The button `item` of the category list `tree` shows, if any.
unsafe fn tree_button(tree: HWND, item: HTREEITEM) -> Option<TreeButton> {
    unsafe {
        let caret = send(tree, TVM_GETNEXTITEM, TVGN_CARET as usize, 0) as HTREEITEM;
        with_app(|a| {
            let i = a.tree_items.iter().position(|(h, _)| *h == item)?;
            match &a.tree_items[i].1 {
                _ if i == TREE_TAGS => Some(TreeButton::NewTag),
                Filter::Tag(t) if !t.is_empty() && item == caret => Some(TreeButton::DeleteTag),
                _ => None,
            }
        })
        .flatten()
    }
}

/// The tag of the category list's selected row (not No Tag), for Delete Tag.
unsafe fn selected_tree_tag() -> Option<String> {
    unsafe {
        let tree = with_app(|a| a.tree)?;
        let caret = send(tree, TVM_GETNEXTITEM, TVGN_CARET as usize, 0) as HTREEITEM;
        with_app(|a| match a.tree_items.iter().find(|(h, _)| *h == caret) {
            Some((_, Filter::Tag(t))) if !t.is_empty() => Some(t.clone()),
            _ => None,
        })
        .flatten()
    }
}

/// TVM_GETITEMRECT reads an HTREEITEM and writes the whole row's RECT in the same buffer.
/// A RECT alone only guarantees 4-byte alignment, but a 64-bit item needs 8.
unsafe fn tree_row_rect(tree: HWND, item: HTREEITEM) -> Option<RECT> {
    #[repr(C)]
    union Row {
        item: HTREEITEM,
        rect: RECT,
    }
    unsafe {
        let mut row = Row { item };
        if send(tree, TVM_GETITEMRECT, 0, &mut row as *mut Row as LPARAM) == 0 {
            return None;
        }
        Some(row.rect)
    }
}

/// Where `item`'s button goes: an icon at the end of its row, inside the visible width.
unsafe fn tree_button_rect(tree: HWND, item: HTREEITEM) -> Option<RECT> {
    unsafe {
        let row = tree_row_rect(tree, item)?;
        let images = send(tree, TVM_GETIMAGELIST, TVSIL_NORMAL as usize, 0) as HIMAGELIST;
        let (mut w, mut h) = (0, 0);
        if images == 0 || ImageList_GetIconSize(images, &mut w, &mut h) == 0 {
            return None;
        }
        let mut client: RECT = zeroed();
        GetClientRect(tree, &mut client);
        let gap = ((row.bottom - row.top) - h).max(0) / 2;
        let right = client.right - gap.max(2);
        let top = row.top + gap;
        Some(RECT { left: right - w, top, right, bottom: top + h })
    }
}

/// What the category list paints again when its client width goes from `old` to `new`: the
/// column of its row buttons at both widths, `row` (a row's height) wide on each side. The
/// list keeps its pixels and paints only the strip it uncovers, so the buttons drawn at the old
/// right edge stayed: a trail of + icons along the Tags row when the panel was widened (issue
/// #15), and no button when it was narrowed.
fn tree_button_column(old: i32, new: i32, row: i32, height: i32) -> RECT {
    RECT { left: (old.min(new) - 2 * row).max(0), top: 0, right: old.max(new), bottom: height }
}

/// Repaints `item`'s whole row (its button comes and goes with the selection).
unsafe fn redraw_tree_row(tree: HWND, item: HTREEITEM) {
    unsafe {
        if item == 0 {
            return;
        }
        if let Some(row) = tree_row_rect(tree, item) {
            InvalidateRect(tree, &row, 1);
        }
    }
}

/// The category list's custom draw: the buttons ([`tree_button`]) over the finished rows.
unsafe fn tree_custom_draw(cd: &NMTVCUSTOMDRAW) -> LRESULT {
    unsafe {
        match cd.nmcd.dwDrawStage {
            CDDS_PREPAINT => CDRF_NOTIFYITEMDRAW as LRESULT,
            CDDS_ITEMPREPAINT => CDRF_NOTIFYPOSTPAINT as LRESULT,
            CDDS_ITEMPOSTPAINT => {
                let tree = cd.nmcd.hdr.hwndFrom;
                let item = cd.nmcd.dwItemSpec as HTREEITEM;
                if let Some(button) = tree_button(tree, item)
                    && let Some(r) = tree_button_rect(tree, item)
                {
                    let images = send(tree, TVM_GETIMAGELIST, TVSIL_NORMAL as usize, 0) as HIMAGELIST;
                    ImageList_Draw(images, button.icon() as i32, cd.nmcd.hdc, r.left, r.top, ILD_TRANSPARENT);
                }
                CDRF_DODEFAULT as LRESULT
            }
            _ => CDRF_DODEFAULT as LRESULT,
        }
    }
}

/// The category list's subclass: a left click on a row's button ([`tree_button`]) runs it
/// (posted to the main window) and neither selects nor drags.
unsafe extern "system" fn tree_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    unsafe {
        match msg {
            WM_MOUSEMOVE => {
                let (x, y) = point_from_lparam(lparam);
                place_tree_tip(hwnd, POINT { x, y });
            }
            // the buttons' tip under the pointer as it is drawn now (`help::place_below_pointer`)
            WM_NOTIFY => {
                let nm = &*(lparam as *const NMHDR);
                let (tip, _) = TREE_TIP.with(|t| t.get());
                if nm.code == windows_sys::Win32::UI::Controls::TTN_SHOW
                    && nm.hwndFrom == tip
                    && !tip.is_null()
                {
                    crate::help::place_below_pointer(tip, GetDpiForWindow(hwnd).max(96));
                    return 1;
                }
            }
            // the buttons move with the rows: the next move places the tooltip again
            WM_MOUSEWHEEL | WM_VSCROLL | WM_HSCROLL => {
                place_tree_tip(hwnd, POINT { x: -1, y: -1 });
            }
            // and with the right edge ([`tree_button_column`])
            WM_SIZE => {
                place_tree_tip(hwnd, POINT { x: -1, y: -1 });
                let (width, height) = ((lparam & 0xffff) as i32, ((lparam >> 16) & 0xffff) as i32);
                let old = TREE_WIDTH.with(|w| w.replace(width));
                let r = DefSubclassProc(hwnd, msg, wparam, lparam);
                if old != width {
                    let row = send(hwnd, TVM_GETITEMHEIGHT, 0, 0) as i32;
                    let strip = tree_button_column(old, width, row.max(1), height);
                    InvalidateRect(hwnd, &strip, 1);
                }
                return r;
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                let (x, y) = point_from_lparam(lparam);
                if let Some((_, button, _)) = tree_button_at(hwnd, POINT { x, y }) {
                    // the click never reaches the tooltip, which would go on its own
                    let (tip, _) = TREE_TIP.with(|t| t.get());
                    if !tip.is_null() {
                        send(tip, TTM_POP, 0, 0);
                    }
                    PostMessageW(GetParent(hwnd), WM_COMMAND, button.command() as WPARAM, 0);
                    return 0;
                }
            }
            _ => {}
        }
        DefSubclassProc(hwnd, msg, wparam, lparam)
    }
}

/// A Feeds branch command on feed `feed` (`None`: the Feeds node).
unsafe fn feed_command(hwnd: HWND, id: u16, feed: Option<FeedId>) {
    unsafe {
        match id {
            cmd::FEED_ADD => {
                let form =
                    crate::rss::FeedForm { url: crate::rss::url_from_clipboard(hwnd), ..Default::default() };
                let Some(form) = crate::rss::feed_dialog(hwnd, tr!(RssAddFeed), form) else { return };
                with_app(|a| {
                    let id = {
                        let mut r = rss_lock(&a.rss);
                        r.dirty = true;
                        form.add_to(&mut r.d)
                    };
                    rss_update(a, Some(id));
                });
            }
            cmd::FEED_EDIT => {
                let Some(id) = feed else { return };
                let Some(form) =
                    with_app(|a| rss_lock(&a.rss).d.feed(id).map(crate::rss::FeedForm::of)).flatten()
                else {
                    return;
                };
                let Some(form) = crate::rss::feed_dialog(hwnd, tr!(RssEditFeed), form) else { return };
                with_app(|a| {
                    let moved = {
                        let mut r = rss_lock(&a.rss);
                        r.dirty = true;
                        form.store(&mut r.d, id)
                    };
                    if moved {
                        rss_update(a, Some(id));
                    }
                });
            }
            cmd::FEED_TOGGLE => {
                with_app(|a| {
                    let mut r = rss_lock(&a.rss);
                    if let Some(f) = feed.and_then(|id| r.d.feed_mut(id)) {
                        f.enabled = !f.enabled;
                        r.dirty = true;
                    }
                });
            }
            cmd::FEED_UPDATE => {
                with_app(|a| rss_update(a, feed));
            }
            cmd::FEED_REMOVE => {
                let Some(id) = feed else { return };
                let name = with_app(|a| rss_lock(&a.rss).d.feed(id).map(|f| f.name().to_owned()))
                    .flatten()
                    .unwrap_or_default();
                if !dialogs::confirm(hwnd, &tr!(AskDeleteFeed, name)) {
                    return;
                }
                with_app(|a| {
                    let mut r = rss_lock(&a.rss);
                    r.d.remove_feed(id);
                    r.dirty = true;
                });
            }
            cmd::RSS => return show_rss(hwnd, feed),
            _ => return,
        }
        with_app(|a| web_rss_changed(a));
        update_feed_tree();
        refresh_feed_rows();
    }
}

/// Options > RSS Downloader. The dialog edits the live downloader; when it closes the filters
/// run over the feeds' current items (they may have changed).
unsafe fn show_rss(hwnd: HWND, feed: Option<FeedId>) {
    // the dialog runs its own message loop; the host borrows the app only while it runs
    crate::rss::show(hwnd, &mut AppHost, feed);
    with_app(|a| {
        let now = unix_now();
        let reqs: Vec<AddRequest> = {
            let mut r = rss_lock(&a.rss);
            r.dirty = true;
            let ids: Vec<FeedId> = r.d.feeds.iter().map(|f| f.id).collect();
            ids.into_iter().flat_map(|id| r.d.process(id, now)).collect()
        };
        rss_download(a, reqs);
        web_rss_changed(a);
    });
    unsafe {
        update_feed_tree();
        refresh_feed_rows();
        update_detail_lists();
    }
}

/// What the RSS Downloader dialog asks of the window.
struct AppHost;

impl crate::rss::Host for AppHost {
    fn view(&mut self, f: &mut dyn FnMut(&RssDownloader)) {
        with_app(|a| f(&rss_lock(&a.rss).d));
    }

    fn edit(&mut self, f: &mut dyn FnMut(&mut RssDownloader)) {
        with_app(|a| {
            {
                let mut r = rss_lock(&a.rss);
                f(&mut r.d);
                r.dirty = true;
            }
            web_rss_changed(a);
        });
    }

    fn updating(&mut self, id: FeedId) -> bool {
        with_app(|a| rss_lock(&a.rss).worker.is_busy(id)).unwrap_or(false)
    }

    fn update(&mut self, id: Option<FeedId>) {
        with_app(|a| rss_update(a, id));
    }

    fn labels(&mut self) -> Vec<String> {
        with_app(|a| a.list.labels().into_iter().map(|(l, _)| l).collect()).unwrap_or_default()
    }

    fn set_dialog(&mut self, dlg: HWND) {
        with_app(|a| a.rss_dialog = dlg);
    }
}

unsafe fn on_notify(hwnd: HWND, nm: *const NMHDR) -> LRESULT {
    unsafe {
        let id = (*nm).idFrom;
        let code = (*nm).code;
        match (id, code) {
            (IDC_LIST, LVN_GETDISPINFOW) => {
                let di = &mut *(nm as *mut NMLVDISPINFOW);
                if di.item.mask & LVIF_IMAGE != 0 {
                    // Outside the Name column the answer is -1, not I_IMAGENONE: with
                    // LVS_EX_SUBITEMIMAGES the list keeps an icon's room in a cell that says
                    // I_IMAGENONE. That room indented the left-aligned cells and, once a
                    // visual-style class had been set (dark, or light after a switch), cut the
                    // right-aligned ones ("1.51 ..." in Size, nothing in #).
                    di.item.iImage = with_app(|a| {
                        if a.shown.get(di.item.iSubItem as usize) != Some(&Column::Name) {
                            return Some(-1);
                        }
                        if a.feed_view.is_some() {
                            return None;
                        }
                        let tid = *a.list.view().get(di.item.iItem as usize)?;
                        let st = a.list.get(tid)?;
                        Some(row_icon(st, a.list.extra(tid)) as i32)
                    })
                    .flatten()
                    .unwrap_or(I_IMAGENONE);
                }
                if di.item.mask & LVIF_TEXT != 0 {
                    let text = with_app(|a| {
                        if a.feed_view.is_some() {
                            let row = a.feed_rows.get(di.item.iItem as usize)?;
                            return row.cells.get(di.item.iSubItem as usize).cloned();
                        }
                        let tid = *a.list.view().get(di.item.iItem as usize)?;
                        let col = *a.shown.get(di.item.iSubItem as usize)?;
                        // The Done cell is painted as a bar (see `list_custom_draw`).
                        if col == Column::Done {
                            return Some(String::new());
                        }
                        Some(col.text(a.list.get(tid)?, a.list.extra(tid)))
                    });
                    // The state is borrowed: a paint that a call made while `App` was held
                    // (a message box, a control updated) asks for cells now. They come out
                    // blank, and a double-buffered list keeps them so until the row's next
                    // repaint, which an idle row may never get. Paint it again once the
                    // borrow is gone (InvalidateRect only marks: the paint is deferred).
                    if text.is_none() {
                        InvalidateRect((*nm).hwndFrom, null(), 0);
                    }
                    let text = text.flatten().unwrap_or_default();
                    copy_to(di.item.pszText, di.item.cchTextMax, &text);
                }
                0
            }
            // type-ahead: the row whose name starts with the typed letters
            (IDC_LIST, LVN_ODFINDITEMW) => with_app(|a| {
                if a.feed_view.is_some() {
                    let rows = &a.feed_rows;
                    return controls::answer_find_item(nm as LPARAM, rows.len(), |i| {
                        rows[i].cells.first().map_or("", String::as_str)
                    });
                }
                let (view, list) = (a.list.view(), &a.list);
                controls::answer_find_item(nm as LPARAM, view.len(), |i| {
                    list.get(view[i]).map_or("", |s| s.name.as_str())
                })
            })
            .unwrap_or(-1),
            (IDC_LIST, NM_CUSTOMDRAW) => list_custom_draw(&mut *(nm as *mut NMLVCUSTOMDRAW)),
            (IDC_LIST, LVN_COLUMNCLICK) if with_app(|a| a.feed_view.is_some()) == Some(true) => 0,
            (IDC_LIST, LVN_COLUMNCLICK) => {
                let lv = &*(nm as *const NMLISTVIEW);
                with_app(|a| {
                    if let Some(&col) = a.shown.get(lv.iSubItem as usize) {
                        a.list.toggle_sort(col);
                    }
                });
                if let Some((lvh, n, sort)) = with_app(|a| {
                    let sort =
                        a.list.sort().and_then(|(c, d)| Some((a.shown.iter().position(|&s| s == c)?, d)));
                    (a.lv, a.shown.len(), sort)
                }) {
                    controls::set_sort_arrow(lvh, n, sort.map(|s| s.0), sort.is_some_and(|s| s.1));
                }
                refresh_list();
                0
            }
            (IDC_LIST, LVN_ITEMCHANGED) => {
                let lv = &*(nm as *const NMLISTVIEW);
                if lv.uChanged & LVIF_STATE != 0
                    && (lv.uNewState ^ lv.uOldState) & (LVIS_SELECTED | LVIS_FOCUSED) != 0
                {
                    selection_changed();
                }
                0
            }
            (IDC_LIST, LVN_ODSTATECHANGED) => {
                selection_changed();
                0
            }
            // the download and upload parts: the global limits' menu, on either button
            (IDC_STATUS, NM_CLICK | NM_RCLICK)
                if limit_part((*(nm as *const NMMOUSE)).dwItemSpec).is_some() =>
            {
                let download = limit_part((*(nm as *const NMMOUSE)).dwItemSpec) == Some(true);
                limit_menu(hwnd, download);
                0
            }
            // the network part, while it says "Stopped by transfer cap": the cap's page, as
            // µTorrent's status bar led there (D108)
            (IDC_STATUS, NM_CLICK)
                if with_app(|a| {
                    a.stats.transfer_cap.stopped
                        && (*(nm as *const NMMOUSE)).dwItemSpec == usize::from(a.updates.notice().is_some())
                })
                .unwrap_or(false) =>
            {
                show_preferences_at(hwnd, crate::preferences::PAGE_TRANSFER_CAP);
                0
            }
            // the network part, while it says the listen port is in use
            (IDC_STATUS, NM_CLICK)
                if with_app(|a| {
                    a.listen.port().is_some()
                        && (*(nm as *const NMMOUSE)).dwItemSpec == usize::from(a.updates.notice().is_some())
                })
                .unwrap_or(false) =>
            {
                show_preferences_at(hwnd, crate::preferences::PAGE_CONNECTION);
                0
            }
            (IDC_STATUS, NM_CLICK) if (*(nm as *const NMMOUSE)).dwItemSpec == 0 => {
                // the notice has done its job; an installed Rookparcel gets the update offer
                let version = with_app(|a| {
                    let v = a.updates.notice().cloned();
                    a.updates.dismiss();
                    v
                });
                if let Some(v) = version.flatten() {
                    show_update_notice(hwnd);
                    if updater::installed().is_some() {
                        offer_update(hwnd, &v);
                    } else {
                        open_url(hwnd, &v.release_url());
                    }
                }
                0
            }
            (IDC_LIST, NM_DBLCLK) if with_app(|a| a.feed_view.is_some()) == Some(true) => {
                download_feed_items();
                0
            }
            (IDC_LIST, NM_DBLCLK) => {
                let ids = selected_ids();
                let done =
                    with_app(|a| ids.first().and_then(|id| a.list.get(*id)).is_some_and(|s| s.is_finished));
                if done == Some(true) {
                    torrent_action(cmd::OPEN_FOLDER);
                } else if !ids.is_empty() {
                    show_properties(hwnd);
                }
                0
            }
            (IDC_TREE, NM_CUSTOMDRAW) => tree_custom_draw(&*(nm as *const NMTVCUSTOMDRAW)),
            (IDC_TREE, TVN_SELCHANGEDW) => {
                let tv = &*(nm as *const NMTREEVIEWW);
                // the delete button moves with the selection
                for item in [tv.itemOld.hItem, tv.itemNew.hItem] {
                    redraw_tree_row((*nm).hwndFrom, item);
                }
                place_tree_tip((*nm).hwndFrom, POINT { x: -1, y: -1 });
                let idx = tv.itemNew.lParam as usize;
                if with_app(|a| a.feed_tree_busy || a.tree_busy) != Some(false) {
                    return 0;
                }
                if idx >= FEED_PARAM {
                    let feed = with_app(|a| a.feed_tree.get(idx - FEED_PARAM).map(|f| f.1)).flatten();
                    show_feed_items(Some(feed.flatten()));
                    return 0;
                }
                show_feed_items(None);
                with_app(|a| {
                    if let Some((_, f)) = a.tree_items.get(idx) {
                        let f = f.clone();
                        a.list.set_filter(f);
                    }
                });
                refresh_list();
                selection_changed();
                0
            }
            (IDC_TABS, TCN_SELCHANGE) => {
                let Some(tabs) = with_app(|a| a.tabs) else { return 0 };
                let i = send(tabs, TCM_GETCURSEL, 0, 0);
                if let Some(&p) = Page::ALL.get(i as usize) {
                    select_page(p);
                }
                0
            }
            (IDC_PIECE_LIST, LVN_GETDISPINFOW) => {
                let di = &mut *(nm as *mut NMLVDISPINFOW);
                if di.item.mask & LVIF_TEXT != 0 {
                    let text = with_app(|a| {
                        let col = model_col(a, Page::Pieces, di.item.iSubItem.max(0) as usize);
                        a.detail.cell(Page::Pieces, di.item.iItem as usize, col)
                    })
                    .unwrap_or_default();
                    copy_to(di.item.pszText, di.item.cchTextMax, &text);
                }
                0
            }
            (IDC_PIECE_LIST, NM_CUSTOMDRAW) => pieces_custom_draw(&mut *(nm as *mut NMLVCUSTOMDRAW)),
            // a double click or Enter on a file opens it, as in µTorrent and Explorer; on a
            // folder of the tree it opens or closes the folder, as in Add New Torrent (D62)
            (i, LVN_ITEMACTIVATE) if i == IDC_PAGE + Page::Files.index() => {
                let row = (*(nm as *const NMITEMACTIVATE)).iItem;
                if row >= 0 {
                    let row = row as usize;
                    let folder =
                        with_app(|a| a.detail.file_tree_row(row).is_some_and(|r| r.folder.is_some()));
                    if folder == Some(true) {
                        files_folder(row, None);
                    } else {
                        open_file(hwnd, row, false);
                    }
                }
                0
            }
            // a click on a column's header sorts the files by it
            (i, LVN_COLUMNCLICK) if i == IDC_PAGE + Page::Files.index() => {
                files_sort_click((*(nm as *const NMLISTVIEW)).iSubItem.max(0) as usize);
                0
            }
            // and the trackers or the peers
            (i, LVN_COLUMNCLICK)
                if i == IDC_PAGE + Page::Trackers.index() || i == IDC_PAGE + Page::Peers.index() =>
            {
                let page = if i == IDC_PAGE + Page::Trackers.index() { Page::Trackers } else { Page::Peers };
                list_sort_click(page, (*(nm as *const NMLISTVIEW)).iSubItem.max(0) as usize);
                0
            }
            // A click on a folder's arrow or icon opens or closes it.
            (i, NM_CLICK) if i == IDC_PAGE + Page::Files.index() => {
                if let Some((row, crate::add::TreePart::Expander)) =
                    crate::add::tree_hit(&*(nm as *const NMITEMACTIVATE))
                {
                    if files_arrow(row).is_some() {
                        files_folder(row, None);
                    }
                }
                0
            }
            (i, LVN_KEYDOWN) if i == IDC_PAGE + Page::Files.index() => {
                files_key((*nm).hwndFrom, (*(nm as *const NMLVKEYDOWN)).wVKey);
                0
            }
            // type-ahead in the Files tab's tree: the names as the rows show them (D62)
            (i, LVN_ODFINDITEMW)
                if i == IDC_PAGE + Page::Files.index()
                    && with_app(|a| a.detail.files_tree()) == Some(true) =>
            {
                with_app(|a| {
                    let d = &a.detail;
                    controls::answer_find_item_by(nm as LPARAM, d.rows(Page::Files), |row, text, whole| {
                        d.file_tree_row(row).is_some_and(|r| controls::name_matches(r.name, text, whole))
                    })
                })
                .unwrap_or(-1)
            }
            // and in the plain list, over the rows the filter lets through (D50): the path as
            // the row shows it, or the file's own name (the paths of a torrent with a folder
            // all start with it)
            (i, LVN_ODFINDITEMW) if i == IDC_PAGE + Page::Files.index() => with_app(|a| {
                let d = &a.detail;
                let files = d.files.as_deref().unwrap_or(&[]);
                controls::answer_find_item_by(nm as LPARAM, d.file_rows.len(), |row, text, whole| {
                    let Some(f) = files.get(d.file_rows[row] as usize) else { return false };
                    let name = f.path.rsplit(['/', '\\']).next().unwrap_or("");
                    controls::name_matches(&f.path, text, whole) || controls::name_matches(name, text, whole)
                })
            })
            .unwrap_or(-1),
            // and in the other lists, their first column
            (i, LVN_ODFINDITEMW) if (IDC_PAGE..IDC_PAGE + Page::ALL.len()).contains(&i) => {
                let page = Page::ALL[i - IDC_PAGE];
                with_app(|a| {
                    let rows = a.detail.rows(page);
                    controls::answer_find_item(nm as LPARAM, rows, |row| a.detail.cell(page, row, 0))
                })
                .unwrap_or(-1)
            }
            (i, NM_CUSTOMDRAW) if i == IDC_PAGE + Page::Files.index() => {
                let cd = &mut *(nm as *mut NMLVCUSTOMDRAW);
                let result = if with_app(|a| a.detail.piece_bars()) == Some(true) {
                    files_custom_draw(cd)
                } else {
                    controls::selection_custom_draw(cd)
                };
                result | controls::tree_arrow(cd, files_arrow)
            }
            (i, NM_CUSTOMDRAW) if (IDC_PAGE..IDC_PAGE + Page::ALL.len()).contains(&i) => {
                controls::selection_custom_draw(&mut *(nm as *mut NMLVCUSTOMDRAW))
            }
            (i, LVN_GETDISPINFOW) if (IDC_PAGE..IDC_PAGE + Page::ALL.len()).contains(&i) => {
                let page = Page::ALL[i - IDC_PAGE];
                let di = &mut *(nm as *mut NMLVDISPINFOW);
                if page == Page::Trackers && di.item.mask & LVIF_IMAGE != 0 && di.item.iSubItem == 0 {
                    di.item.iImage =
                        with_app(|a| a.detail.tracker_row_icon(di.item.iItem as usize).map(|i| i as i32))
                            .flatten()
                            .unwrap_or(I_IMAGENONE);
                }
                // the peer's country flag before its address (D82), as µTorrent drew it; the
                // list has the flags only while there is a table (`sync_peer_flags`)
                if page == Page::Peers && di.item.mask & LVIF_IMAGE != 0 && di.item.iSubItem == 0 {
                    let country =
                        with_app(|a| a.detail.peer_country(di.item.iItem.max(0) as usize)).flatten();
                    di.item.iImage = peer_flag_image(country);
                }
                // the tree's rows: indented by depth, with the shell's folder and file icons
                // (D62), as Add New Torrent draws them
                if page == Page::Files
                    && di.item.iSubItem == 0
                    && di.item.mask & (LVIF_INDENT | LVIF_IMAGE) != 0
                {
                    with_app(|a| {
                        let Some(r) = a.detail.file_tree_row(di.item.iItem.max(0) as usize) else { return };
                        if di.item.mask & LVIF_INDENT != 0 {
                            di.item.iIndent = r.depth as i32 + 1; // leave a slot for the arrow
                        }
                        if di.item.mask & LVIF_IMAGE != 0 {
                            di.item.iImage = a.file_icons.row(r.folder, r.name);
                        }
                    });
                }
                if di.item.mask & LVIF_TEXT != 0 {
                    let (row, col) = (di.item.iItem.max(0) as usize, di.item.iSubItem.max(0) as usize);
                    let text = with_app(|a| {
                        let text = a.detail.cell(page, row, model_col(a, page, col));
                        // a file the fake download check's reasons name (D93)
                        if page == Page::Files && col == 0 && file_mark_at(a, row).is_some() {
                            format!("{}{text}", fake_hold::FILE_MARK)
                        } else {
                            text
                        }
                    })
                    .unwrap_or_default();
                    copy_to(di.item.pszText, di.item.cchTextMax, &text);
                }
                0
            }
            // a flagged file's tip: its name and the reasons naming it (D93)
            (i, LVN_GETINFOTIPW) if i == IDC_PAGE + Page::Files.index() => {
                let tip = &mut *(nm as *mut NMLVGETINFOTIPW);
                let row = tip.iItem.max(0) as usize;
                let text = with_app(|a| {
                    let (_, reasons) = file_mark_at(a, row)?;
                    Some(fake_hold::file_tip(&a.detail.cell(Page::Files, row, 0), &reasons))
                })
                .flatten();
                if let (Some(text), 0) = (text, tip.iSubItem) {
                    copy_to(tip.pszText, tip.cchTextMax, &text);
                }
                0
            }
            // the button under the pointer described in the status bar, as a menu item is (D55)
            // dark (D64): the hot and pressed buttons' fills and the search drop-down's chevron
            (IDC_TOOLBAR, NM_CUSTOMDRAW) => {
                crate::theme::toolbar_custom_draw(&mut *(nm as *mut NMTBCUSTOMDRAW), false)
            }
            (IDC_SEARCH_MENU, NM_CUSTOMDRAW) => {
                crate::theme::toolbar_custom_draw(&mut *(nm as *mut NMTBCUSTOMDRAW), true)
            }
            (IDC_TOOLBAR, TBN_HOTITEMCHANGE) => {
                let hot = &*(nm as *const NMTBHOTITEM);
                let button = (hot.dwFlags & HICF_LEAVING == 0)
                    .then(|| TOOLBAR.iter().flatten().find(|b| b.1 as i32 == hot.idNew).map(|b| b.2))
                    .flatten();
                if let Some(status) = with_app(|a| a.status) {
                    crate::help::toolbar_hot(status, button);
                }
                0
            }
            (IDC_SEARCH_MENU, TBN_DROPDOWN) => {
                search_menu(hwnd);
                TBDDRET_DEFAULT as LRESULT
            }
            _ => 0,
        }
    }
}

unsafe fn select_page(page: Page) {
    unsafe {
        let Some(tabs) = with_app(|a| {
            a.page = page;
            a.tabs
        }) else {
            return;
        };
        send(tabs, TCM_SETCURSEL, page.index(), 0);
        let hwnd = with_app(|a| a.hwnd).unwrap_or(null_mut());
        layout(hwnd);
        request_detail();
        update_detail_lists();
        invalidate_page();
    }
}

/// Paints the selection bar (`controls::selection_pre_paint`) and the Done column as a progress
/// bar with the percentage on it.
unsafe fn list_custom_draw(cd: &mut NMLVCUSTOMDRAW) -> LRESULT {
    const ITEM_SUB_PRE: u32 = CDDS_ITEMPREPAINT | CDDS_SUBITEM;
    const ITEM_SUB_POST: u32 = CDDS_ITEMPOSTPAINT | CDDS_SUBITEM;
    unsafe {
        match cd.nmcd.dwDrawStage {
            CDDS_PREPAINT => CDRF_NOTIFYITEMDRAW as LRESULT,
            CDDS_ITEMPREPAINT => controls::selection_pre_paint(cd) | CDRF_NOTIFYSUBITEMDRAW as LRESULT,
            CDDS_ITEMPOSTPAINT => {
                controls::selection_post_paint(cd);
                CDRF_DODEFAULT as LRESULT
            }
            ITEM_SUB_PRE => {
                controls::selection_cell_colours(cd);
                let is_done = with_app(|a| {
                    a.feed_view.is_none() && a.shown.get(cd.iSubItem as usize) == Some(&Column::Done)
                });
                // the Done bar is painted only in a real paint (`controls::is_paint`)
                if is_done == Some(true) && controls::is_paint(cd) {
                    CDRF_NOTIFYPOSTPAINT as LRESULT
                } else {
                    controls::dark_cell_text(cd).unwrap_or(CDRF_DODEFAULT as LRESULT)
                }
            }
            ITEM_SUB_POST => {
                let row = cd.nmcd.dwItemSpec;
                let sub = cd.iSubItem as usize;
                let Some((lv, ppm, state, dpi, font)) = with_app(|a| {
                    let id = *a.list.view().get(row)?;
                    let st = a.list.get(id)?;
                    let state = rookparcel_frontend::status::done_bar(st, a.list.extra(id).user_paused);
                    Some((a.lv, st.progress_ppm, state, a.dpi, a.font))
                })
                .flatten() else {
                    return CDRF_DODEFAULT as LRESULT;
                };
                let hdc = cd.nmcd.hdc;
                let cell = controls::cell_rect(lv, row, sub);
                let m = scale(2, dpi).max(1);
                let bar = RECT {
                    left: cell.left + m,
                    top: cell.top + m,
                    right: cell.right - m,
                    bottom: cell.bottom - m,
                };
                if bar.right <= bar.left {
                    return CDRF_DODEFAULT as LRESULT;
                }
                let frame = CreateSolidBrush(details::rgb(crate::theme::draw().bar_frame));
                let back = CreateSolidBrush(details::rgb(crate::theme::draw().bar_bg));
                // µTorrent: blue while downloading, green once complete; seeding, stopped,
                // checking and errors in their own colours, as on every GUI (issue #21)
                let fill = CreateSolidBrush(details::rgb(crate::theme::draw().done_bar(state)));
                FillRect(hdc, &bar, back);
                let w = ((bar.right - bar.left - 2) as i64 * ppm as i64 / 1_000_000) as i32;
                let done = RECT {
                    left: bar.left + 1,
                    top: bar.top + 1,
                    right: bar.left + 1 + w,
                    bottom: bar.bottom - 1,
                };
                FillRect(hdc, &done, fill);
                FrameRect(hdc, &bar, frame);
                for b in [frame, back, fill] {
                    DeleteObject(b);
                }
                let text = wide(&fmt::percent(ppm));
                let mut r = bar;
                let old = SelectObject(hdc, font);
                SetBkMode(hdc, TRANSPARENT as i32);
                SetTextColor(hdc, details::rgb(crate::theme::draw().bar_fg));
                DrawTextW(
                    hdc,
                    text.as_ptr(),
                    -1,
                    &mut r,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                );
                SelectObject(hdc, old);
                CDRF_DODEFAULT as LRESULT
            }
            _ => CDRF_DODEFAULT as LRESULT,
        }
    }
}

/// Draws the Files tab's piece bars column (D84, see [`crate::details::file_piece_bar`]);
/// the rest as [`controls::selection_custom_draw`] does.
unsafe fn files_custom_draw(cd: &mut NMLVCUSTOMDRAW) -> LRESULT {
    const ITEM_SUB_PRE: u32 = CDDS_ITEMPREPAINT | CDDS_SUBITEM;
    const ITEM_SUB_POST: u32 = CDDS_ITEMPOSTPAINT | CDDS_SUBITEM;
    unsafe {
        match cd.nmcd.dwDrawStage {
            CDDS_PREPAINT => CDRF_NOTIFYITEMDRAW as LRESULT,
            CDDS_ITEMPREPAINT => controls::selection_pre_paint(cd) | CDRF_NOTIFYSUBITEMDRAW as LRESULT,
            CDDS_ITEMPOSTPAINT => {
                controls::selection_post_paint(cd);
                CDRF_DODEFAULT as LRESULT
            }
            ITEM_SUB_PRE => {
                controls::selection_cell_colours(cd);
                let bars = with_app(|a| model_col(a, Page::Files, cd.iSubItem.max(0) as usize))
                    == Some(detail::FILE_PIECE_BAR_COLUMN);
                if bars && controls::is_paint(cd) {
                    CDRF_NOTIFYPOSTPAINT as LRESULT
                } else {
                    controls::dark_cell_text(cd).unwrap_or(CDRF_DODEFAULT as LRESULT)
                }
            }
            ITEM_SUB_POST => {
                let _timing = bench::span("files_piece_bar");
                let row = cd.nmcd.dwItemSpec;
                with_app(|a| {
                    let lv = a.pages[Page::Files.index()];
                    let Some(sub) = list_col(a, Page::Files, detail::FILE_PIECE_BAR_COLUMN) else { return };
                    let cell = controls::cell_rect(lv, row, sub);
                    let m = scale(3, a.dpi).max(1);
                    let bar = RECT {
                        left: cell.left + m,
                        top: cell.top + m,
                        right: cell.right - m,
                        bottom: cell.bottom - m,
                    };
                    if bar.right <= bar.left + 2 || bar.bottom <= bar.top + 2 {
                        return;
                    }
                    let inner = (bar.right - bar.left - 2) as usize;
                    // a folder of the tree has no bar
                    if let Some(runs) = a.detail.file_piece_runs(row, inner) {
                        crate::details::file_piece_bar(cd.nmcd.hdc, &bar, &runs);
                    }
                });
                CDRF_DODEFAULT as LRESULT
            }
            _ => CDRF_DODEFAULT as LRESULT,
        }
    }
}

/// Draws the pieces list's Blocks column (see [`crate::details::block_bar`]).
unsafe fn pieces_custom_draw(cd: &mut NMLVCUSTOMDRAW) -> LRESULT {
    const ITEM_SUB_PRE: u32 = CDDS_ITEMPREPAINT | CDDS_SUBITEM;
    const ITEM_SUB_POST: u32 = CDDS_ITEMPOSTPAINT | CDDS_SUBITEM;
    unsafe {
        match cd.nmcd.dwDrawStage {
            CDDS_PREPAINT => CDRF_NOTIFYITEMDRAW as LRESULT,
            CDDS_ITEMPREPAINT => controls::selection_pre_paint(cd) | CDRF_NOTIFYSUBITEMDRAW as LRESULT,
            CDDS_ITEMPOSTPAINT => {
                controls::selection_post_paint(cd);
                CDRF_DODEFAULT as LRESULT
            }
            ITEM_SUB_PRE => {
                controls::selection_cell_colours(cd);
                let blocks = with_app(|a| model_col(a, Page::Pieces, cd.iSubItem.max(0) as usize))
                    == Some(detail::PIECE_BLOCKS_COLUMN);
                if blocks && controls::is_paint(cd) {
                    CDRF_NOTIFYPOSTPAINT as LRESULT
                } else {
                    controls::dark_cell_text(cd).unwrap_or(CDRF_DODEFAULT as LRESULT)
                }
            }
            ITEM_SUB_POST => {
                let row = cd.nmcd.dwItemSpec;
                with_app(|a| {
                    let Some(p) = a.detail.partial.get(row) else { return };
                    let Some(sub) = list_col(a, Page::Pieces, detail::PIECE_BLOCKS_COLUMN) else { return };
                    let cell = controls::cell_rect(a.piece_list, row, sub);
                    let m = scale(3, a.dpi).max(1);
                    let bar = RECT {
                        left: cell.left + m,
                        top: cell.top + m,
                        right: cell.right - m,
                        bottom: cell.bottom - m,
                    };
                    if bar.right > bar.left + 2 && bar.bottom > bar.top + 2 {
                        crate::details::block_bar(cd.nmcd.hdc, &bar, p);
                    }
                });
                CDRF_DODEFAULT as LRESULT
            }
            _ => CDRF_DODEFAULT as LRESULT,
        }
    }
}

/// Whether `hwnd` is the General tab's panel.
fn is_general_panel(hwnd: HWND) -> bool {
    with_app(|a| a.pages[Page::General.index()] == hwnd) == Some(true)
}

/// Fits the General tab's scroll bar to its content ([`crate::details::general_height`]) and
/// the panel's height: shown only where the content is taller, the offset kept in range.
/// Called outside any borrow of the state: showing or hiding the bar sends `WM_SIZE` at once.
unsafe fn sync_general_scroll(hwnd: HWND) {
    unsafe {
        let mut rc: RECT = zeroed();
        GetClientRect(hwnd, &mut rc);
        let view = rc.bottom - rc.top;
        let Some((content, pos)) = with_app(|a| {
            let content = match a.detail.id.filter(|&id| a.list.get(id).is_some()) {
                None => 0,
                Some(id) => {
                    let suspicious = a.checks.verdict(id).is_some_and(|v| !v.summary().is_empty());
                    let comment = a.detail.comment(&a.handle).is_some();
                    crate::details::general_height(a.dpi, suspicious, comment)
                }
            };
            a.general_scroll = a.general_scroll.clamp(0, (content - view).max(0));
            (content, a.general_scroll)
        }) else {
            return;
        };
        let mut old: SCROLLINFO = zeroed();
        old.cbSize = size_of::<SCROLLINFO>() as u32;
        old.fMask = SIF_ALL;
        let had = GetScrollInfo(hwnd, SB_VERT, &mut old) != 0;
        let (max, page) = (content.max(1) - 1, view.max(0) as u32);
        if had && old.nMax == max && old.nPage == page && old.nPos == pos {
            return;
        }
        let si = SCROLLINFO {
            cbSize: size_of::<SCROLLINFO>() as u32,
            fMask: SIF_RANGE | SIF_PAGE | SIF_POS,
            nMin: 0,
            nMax: max,
            nPage: page,
            nPos: pos,
            nTrackPos: 0,
        };
        SetScrollInfo(hwnd, SB_VERT, &si, 1);
    }
}

/// Scrolls the General tab to `pos` (clamped by [`sync_general_scroll`]) and repaints it.
unsafe fn scroll_general(hwnd: HWND, pos: impl FnOnce(i32, i32) -> i32) {
    unsafe {
        let mut si: SCROLLINFO = zeroed();
        si.cbSize = size_of::<SCROLLINFO>() as u32;
        si.fMask = SIF_ALL;
        // no scroll bar: everything is in view
        if GetScrollInfo(hwnd, SB_VERT, &mut si) == 0 || si.nMax < si.nPage as i32 {
            return;
        }
        let line = with_app(|a| scale(18, a.dpi)).unwrap_or(18);
        let to = pos(si.nPos, line).clamp(0, (si.nMax + 1 - si.nPage as i32).max(0));
        if with_app(|a| std::mem::replace(&mut a.general_scroll, to)) != Some(to) {
            sync_general_scroll(hwnd);
            InvalidateRect(hwnd, std::ptr::null(), 0);
        }
    }
}

/// Gives the General tab's panel a tooltip with the whole comment over the Comment line while
/// it shows "..." (`cut`: its rectangle and text), or none. The tooltip is touched only when
/// that changes, as a repaint would close it under the pointer.
unsafe fn sync_comment_tip(panel: HWND, cut: Option<(RECT, String)>) {
    unsafe {
        let tip = COMMENT_TIP.with(|t| {
            let mut t = t.borrow_mut();
            if t.0.is_null() && cut.is_some() {
                t.0 = crate::help::part_tip(panel, panel);
            }
            t.0
        });
        let same = COMMENT_TIP.with(|t| {
            let t = t.borrow();
            match (&t.1, &cut) {
                (None, None) => true,
                (Some((a, x)), Some((b, y))) => {
                    x == y && (a.left, a.top, a.right, a.bottom) == (b.left, b.top, b.right, b.bottom)
                }
                _ => false,
            }
        });
        if same || tip.is_null() {
            return;
        }
        // a long comment wraps rather than running off the screen, at the panel's scale now
        let width = scale(360, GetDpiForWindow(panel).max(96));
        SendMessageW(tip, TTM_SETMAXTIPWIDTH, 0, width as LPARAM);
        crate::help::place_part_tip(tip, panel, cut.as_ref().map(|(r, t)| (*r, t.as_str())));
        COMMENT_TIP.with(|t| t.borrow_mut().1 = cut);
    }
}

/// Whether the Speed tab wants the engine's daily history again (D108): it is `shown`, `g` is
/// a chart (Transfer Cap or Transfer History) and it was not `asked` in the last
/// [`USAGE_HISTORY_EVERY`].
fn usage_history_due(
    shown: bool,
    g: SpeedGraph,
    asked: Option<std::time::Instant>,
    now: std::time::Instant,
) -> bool {
    shown
        && g != SpeedGraph::Rates
        && asked.is_none_or(|t| now.saturating_duration_since(t) >= USAGE_HISTORY_EVERY)
}

/// The Speed tab's chart for what its drop-down shows, from what the engine last reported
/// (`None` for the rates, and for Transfer Cap while the cap is off).
fn speed_chart(a: &App) -> Option<Chart> {
    let kind = a
        .prefs
        .get_i32(&settings::pref_key("transfer_cap_type"))
        .unwrap_or_else(|| rookparcel_core::Settings::default().transfer_cap_type);
    transfer_cap::speed_chart(
        a.speed_graph,
        &transfer_cap::history(),
        &transfer_cap::status(),
        kind.clamp(0, 2),
        transfer_cap::today(),
    )
}

fn is_speed_panel(hwnd: HWND) -> bool {
    with_app(|a| a.pages[Page::Speed.index()] == hwnd) == Some(true)
}

/// The Speed tab's drop-down's rectangle in its panel.
unsafe fn speed_combo_rect(a: &App) -> Option<RECT> {
    unsafe {
        let mut r: RECT = zeroed();
        if a.speed_combo.is_null() || GetWindowRect(a.speed_combo, &mut r) == 0 {
            return None;
        }
        MapWindowPoints(null_mut(), a.pages[Page::Speed.index()], &mut r as *mut RECT as *mut POINT, 2);
        Some(r)
    }
}

/// Puts the Speed tab's drop-down at the panel's top left ([`details::speed_combo_place`]).
unsafe fn place_speed_combo() {
    unsafe {
        let Some((combo, dpi)) = with_app(|a| (a.speed_combo, a.dpi)) else { return };
        let (x, y, w) = details::speed_combo_place(dpi);
        // a drop list's height is its list's: the box itself is as high as its font
        MoveWindow(combo, x, y, w, scale(200, dpi), 1);
    }
}

/// The drop-down's choice (D108): the history asked for at once, the graph drawn again.
fn on_speed_graph() {
    let Some(combo) = with_app(|a| a.speed_combo) else { return };
    let i = unsafe { send(combo, CB_GETCURSEL, 0, 0) };
    let Some(&g) = usize::try_from(i).ok().and_then(|i| SpeedGraph::ALL.get(i)) else { return };
    with_app(|a| {
        a.speed_graph = g;
        a.usage_asked = None;
        a.speed_hover = None;
    });
    request_detail();
    invalidate_page();
}

/// The chart's day under the pointer at `at` (panel coordinates; `None` when it left).
unsafe fn speed_hover(panel: HWND, at: Option<(i32, i32)>) {
    unsafe {
        let day = at.and_then(|(x, y)| {
            with_app(|a| {
                let chart = speed_chart(a)?;
                let mut rc: RECT = zeroed();
                GetClientRect(panel, &mut rc);
                let (_, area) = details::speed_rows(&rc, speed_combo_rect(a), a.dpi);
                let dc = GetDC(panel);
                let old = SelectObject(dc, a.font);
                let day = crate::cap_chart::hit_in(dc, &area, &chart, x, y);
                SelectObject(dc, old);
                ReleaseDC(panel, dc);
                day
            })
            .flatten()
        });
        if at.is_some() {
            // told when the pointer leaves, so the day's line goes with it
            use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
                TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
            };
            let mut t = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: panel,
                dwHoverTime: 0,
            };
            TrackMouseEvent(&mut t);
        }
        if with_app(|a| std::mem::replace(&mut a.speed_hover, day) != day) == Some(true) {
            InvalidateRect(panel, null(), 0);
        }
    }
}

const FIELD_BASE: i32 = 6100;

// The main window has no dialog manager. General is one Tab stop, with arrows
// between its fields. The Pieces list and Speed combo are nested in their panels.
unsafe fn main_tab(current: HWND) -> bool {
    unsafe {
        let Some((main, general, mut order)) = with_app(|a| {
            (
                a.hwnd,
                a.pages[Page::General.index()],
                [
                    a.search,
                    a.tree,
                    a.lv,
                    a.tabs,
                    a.detail_view,
                    a.files_filter,
                    a.files_clear,
                    a.pages[a.page.index()],
                    a.piece_list,
                    a.speed_combo,
                ],
            )
        }) else {
            return false;
        };
        if current != main && IsChild(main, current) == 0 {
            return false;
        }
        if GetKeyState(VK_SHIFT as i32) < 0 {
            order.reverse();
        }
        let current = if GetParent(current) == general { general } else { current };
        let start = order.iter().position(|&w| w == current).map_or(0, |i| i + 1);
        for &w in order.iter().cycle().skip(start).take(order.len()) {
            if IsWindowVisible(w) != 0 && IsWindowEnabled(w) != 0 {
                if w == general {
                    UpdateWindow(w);
                    let first = GetDlgItem(w, FIELD_BASE);
                    if !first.is_null() {
                        SetFocus(first);
                        return true;
                    }
                }
                SetFocus(w);
                return true;
            }
        }
        false
    }
}

unsafe fn focused_field(panel: HWND) -> Option<usize> {
    unsafe {
        let focus = GetFocus();
        if focus.is_null() || GetParent(focus) != panel {
            return None;
        }
        (GetDlgCtrlID(focus) as usize).checked_sub(FIELD_BASE as usize)
    }
}

/// Transparent HWNDs give each painted field its own UIA element. No child
/// paints or intercepts the panel's pointer events. Reuse them across ticks.
unsafe fn sync_fields(panel: HWND, fields: Vec<details::Field>) {
    unsafe {
        let old = GENERAL_FIELDS.take();
        let focus = focused_field(panel);
        // Downloaded and Remaining each occur twice. Keep the same occurrence
        // when an optional warning or Comment row appears or disappears.
        let target = focus
            .and_then(|i| {
                let f = old.get(i)?;
                let occurrence = old[..i].iter().filter(|v| v.label == f.label).count();
                fields.iter().enumerate().filter(|(_, v)| v.label == f.label).nth(occurrence).map(|(i, _)| i)
            })
            .unwrap_or(0);
        for (i, f) in fields.iter().enumerate() {
            let id = i + FIELD_BASE as usize;
            let mut w = GetDlgItem(panel, id as i32);
            let new = w.is_null();
            if new {
                w = child(panel, FIELD_CLASS, "", WS_CHILD | WS_TABSTOP, WS_EX_TRANSPARENT, id);
                if w.is_null() {
                    continue;
                }
            }
            crate::uia::update(
                w,
                windows_sys::Win32::UI::Accessibility::UIA_TextControlTypeId,
                &f.label,
                &f.value,
            );
            let r = f.rect;
            if new || old.get(i).is_none_or(|o| EqualRect(&o.rect, &r) == 0) {
                SetWindowPos(
                    w,
                    null_mut(),
                    r.left,
                    r.top,
                    (r.right - r.left).max(1),
                    r.bottom - r.top,
                    SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOREDRAW,
                );
            }
        }
        let count = fields.len();
        GENERAL_FIELDS.set(fields);
        if (count > 0 && GetFocus() == panel) || focus.is_some_and(|i| i != target || count == 0) {
            SetFocus(if count == 0 { panel } else { GetDlgItem(panel, target as i32 + FIELD_BASE) });
        }
        for i in count..old.len() {
            DestroyWindow(GetDlgItem(panel, i as i32 + FIELD_BASE));
        }
    }
}

/// Keep the key handling independent of the system clipboard so tests can
/// check exactly what would be copied without touching the user's clipboard.
fn field_copy(fields: &[details::Field], index: usize, key: u16, ctrl: bool, shift: bool) -> Option<String> {
    if !ctrl || key != b'C' as u16 {
        return None;
    }
    let text = if shift { details::copy_all(fields) } else { fields.get(index)?.value.clone() };
    (!text.is_empty()).then_some(text)
}

unsafe extern "system" fn field_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let panel = GetParent(hwnd);
        let index = (GetDlgCtrlID(hwnd) as usize).saturating_sub(FIELD_BASE as usize);
        match msg {
            WM_GETOBJECT => {
                crate::uia::object(hwnd, wp, lp).unwrap_or_else(|| DefWindowProcW(hwnd, msg, wp, lp))
            }
            WM_NCDESTROY => {
                crate::uia::remove(hwnd);
                DefWindowProcW(hwnd, msg, wp, lp)
            }
            WM_NCHITTEST => HTTRANSPARENT as LRESULT,
            WM_SETFOCUS | WM_KILLFOCUS => {
                if msg == WM_SETFOCUS {
                    let mut view: RECT = zeroed();
                    GetClientRect(panel, &mut view);
                    let rect = GENERAL_FIELDS.with_borrow(|f| f.get(index).map(|f| f.rect));
                    if let Some(r) = rect {
                        scroll_general(panel, |pos, _| pos + r.top.min(0) + (r.bottom - view.bottom).max(0));
                    }
                }
                InvalidateRect(panel, std::ptr::null(), 0);
                0
            }
            WM_CONTEXTMENU => {
                if !is_locked() {
                    general_menu(GetParent(panel), panel, menu_point(hwnd, lp), lp == -1);
                }
                0
            }
            WM_KEYDOWN if !is_locked() => {
                let last = GENERAL_FIELDS.with_borrow(|f| f.len().saturating_sub(1));
                let next = match wp as u16 {
                    VK_HOME => 0,
                    VK_END => last,
                    VK_UP | VK_LEFT => index.saturating_sub(1),
                    VK_DOWN | VK_RIGHT => (index + 1).min(last),
                    key => {
                        let text = GENERAL_FIELDS.with_borrow(|f| {
                            field_copy(
                                f,
                                index,
                                key,
                                GetKeyState(VK_CONTROL as i32) < 0,
                                GetKeyState(VK_SHIFT as i32) < 0,
                            )
                        });
                        if let Some(text) = text {
                            dialogs::set_clipboard_text(GetParent(panel), &text);
                            return 0;
                        }
                        return DefWindowProcW(hwnd, msg, wp, lp);
                    }
                };
                SetFocus(GetDlgItem(panel, next as i32 + FIELD_BASE));
                0
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

unsafe extern "system" fn panel_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_GETOBJECT => crate::uia::object(hwnd, wparam, lparam)
                .unwrap_or_else(|| DefWindowProcW(hwnd, msg, wparam, lparam)),
            WM_NCDESTROY => {
                crate::uia::remove(hwnd);
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_SETFOCUS | WM_KILLFOCUS => {
                InvalidateRect(hwnd, std::ptr::null(), 0);
                0
            }
            WM_ERASEBKGND => 1,
            // the Pieces panel's list: placed under the map, its notifications handled with the
            // main window's; the General tab's scroll bar fitted to the new height
            WM_SIZE => {
                if with_app(|a| a.pages[Page::Pieces.index()] == hwnd) == Some(true) {
                    place_piece_list();
                } else if is_speed_panel(hwnd) {
                    place_speed_combo();
                } else if is_general_panel(hwnd) {
                    sync_general_scroll(hwnd);
                }
                0
            }
            WM_VSCROLL if is_general_panel(hwnd) => {
                let code = (wparam & 0xffff) as i32;
                scroll_general(hwnd, |pos, line| {
                    let mut si: SCROLLINFO = zeroed();
                    si.cbSize = size_of::<SCROLLINFO>() as u32;
                    si.fMask = SIF_ALL;
                    GetScrollInfo(hwnd, SB_VERT, &mut si);
                    match code {
                        SB_LINEUP => pos - line,
                        SB_LINEDOWN => pos + line,
                        SB_PAGEUP => pos - si.nPage as i32,
                        SB_PAGEDOWN => pos + si.nPage as i32,
                        SB_THUMBTRACK | SB_THUMBPOSITION => si.nTrackPos,
                        SB_TOP => 0,
                        SB_BOTTOM => i32::MAX,
                        _ => pos,
                    }
                });
                0
            }
            WM_MOUSEWHEEL if is_general_panel(hwnd) => {
                let delta = ((wparam >> 16) & 0xffff) as u16 as i16 as i32;
                scroll_general(hwnd, |pos, line| pos - delta * 3 * line / WHEEL_DELTA as i32);
                0
            }
            WM_NOTIFY => match with_app(|a| a.hwnd) {
                Some(main) => on_notify(main, lparam as *const NMHDR),
                None => 0,
            },
            // the Speed tab's drop-down (D108)
            WM_COMMAND if crate::util::loword(wparam) as usize == IDC_SPEED_GRAPH => {
                if crate::util::hiword(wparam) as u32 == CBN_SELCHANGE {
                    on_speed_graph();
                }
                0
            }
            WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC | WM_CTLCOLORLISTBOX if crate::theme::is_dark() => {
                crate::theme::ctl_color(msg, wparam, lparam).unwrap_or(0)
            }
            WM_MOUSEMOVE if is_speed_panel(hwnd) => {
                speed_hover(hwnd, Some(point_from_lparam(lparam)));
                0
            }
            WM_MOUSELEAVE if is_speed_panel(hwnd) => {
                speed_hover(hwnd, None);
                0
            }
            WM_PAINT => {
                let mut ps: PAINTSTRUCT = zeroed();
                let hdc = BeginPaint(hwnd, &mut ps);
                let mut rc: RECT = zeroed();
                GetClientRect(hwnd, &mut rc);
                // Double-buffered: paint into a bitmap, then copy.
                let mem = CreateCompatibleDC(hdc);
                let bmp = CreateCompatibleBitmap(hdc, rc.right.max(1), rc.bottom.max(1));
                let old = SelectObject(mem, bmp);
                let page = Page::ALL.get(GetWindowLongPtrW(hwnd, GWLP_USERDATA) as usize).copied();
                if page == Some(Page::General) {
                    // the content may have grown or shrunk (another torrent, a Comment line)
                    sync_general_scroll(hwnd);
                }
                let mut cut = None;
                let mut fields = None;
                with_app(|a| {
                    // read from the engine once per selection (`Detail::comment`)
                    let comment =
                        if page == Some(Page::General) { a.detail.comment(&a.handle) } else { None };
                    let status = a.detail.id.and_then(|id| a.list.get(id).map(|st| (st, a.list.extra(id))));
                    let ctx = PaintCtx {
                        hdc: mem,
                        rc,
                        dpi: a.dpi,
                        font: a.font,
                        bold: a.bold,
                        status,
                        detail: &a.detail,
                        suspicious: a.detail.id.and_then(|id| a.checks.verdict(id)).map(|v| v.summary()),
                        comment,
                        scroll: if page == Some(Page::General) { a.general_scroll } else { 0 },
                        comment_cut: Default::default(),
                        fields: Default::default(),
                        speed: if page == Some(Page::Speed) {
                            details::SpeedView {
                                graph: a.speed_graph,
                                chart: speed_chart(a),
                                combo: speed_combo_rect(a),
                                hover: a.speed_hover,
                            }
                        } else {
                            Default::default()
                        },
                    };
                    if let Some(p) = page {
                        crate::details::paint(p, &ctx);
                    }
                    if page == Some(Page::General) {
                        crate::uia::update(
                            hwnd,
                            windows_sys::Win32::UI::Accessibility::UIA_GroupControlTypeId,
                            tr!(GenGeneral),
                            if ctx.status.is_some() { "" } else { tr!(GenSelectTorrent) },
                        );
                        cut = ctx.comment_cut.get().zip(ctx.comment.as_ref().map(|(_, t)| t.clone()));
                        fields = Some(ctx.fields.take());
                    } else if let Some(page) = page {
                        details::describe(hwnd, page, &ctx);
                    }
                });
                if page == Some(Page::General) {
                    sync_comment_tip(hwnd, cut);
                }
                if let Some(fields) = fields {
                    sync_fields(hwnd, fields);
                    if let Some(i) = focused_field(hwnd) {
                        GENERAL_FIELDS.with_borrow(|f| {
                            if let Some(field) = f.get(i) {
                                DrawFocusRect(mem, &field.rect);
                            }
                        });
                    }
                }
                if GetFocus() == hwnd {
                    DrawFocusRect(mem, &rc);
                }
                BitBlt(hdc, 0, 0, rc.right, rc.bottom, mem, 0, 0, SRCCOPY);
                SelectObject(mem, old);
                DeleteObject(bmp);
                DeleteDC(mem);
                EndPaint(hwnd, &ps);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

#[cfg(test)]
mod tests {
    use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ACCESS_DENIED, GetLastError, WAIT_OBJECT_0};

    use super::*;
    use crate::util::TestWindow;

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT { left, top, right, bottom }
    }

    fn tuple(r: RECT) -> (i32, i32, i32, i32) {
        (r.left, r.top, r.right, r.bottom)
    }

    /// The two clocks are read one after the other, so the difference is a little off.
    #[test]
    fn the_utc_offset_is_whole_minutes_on_both_sides_of_utc() {
        const S: i64 = 10_000_000;
        for hours in [-8, -3, 0, 1, 13] {
            for off in [-S, -1, 0, 1, S] {
                assert_eq!(i64::from(whole_minutes(hours * 3600 * S + off)), hours * 3600, "{hours} h {off}");
            }
        }
        assert_eq!(whole_minutes(-(3 * 3600 + 1800) * S), -12_600);
    }

    /// D108: the Speed tab asks for the daily history while it shows a chart, at once and then
    /// every 30 s; never for the rates, nor while another tab is shown.
    #[test]
    fn the_speed_tab_asks_for_the_history_while_it_shows_a_chart() {
        let t0 = std::time::Instant::now();
        let later = |s| t0 + std::time::Duration::from_secs(s);
        for g in [SpeedGraph::Cap, SpeedGraph::History] {
            assert!(usage_history_due(true, g, None, t0), "{g:?} chosen: asked at once");
            assert!(!usage_history_due(true, g, Some(t0), later(29)));
            assert!(usage_history_due(true, g, Some(t0), later(30)));
            assert!(!usage_history_due(false, g, None, t0), "another tab shown");
        }
        assert!(!usage_history_due(true, SpeedGraph::Rates, None, t0));
        assert!(!usage_history_due(true, SpeedGraph::Rates, Some(t0), later(60)));
        // a clock that went back asks no sooner than one that stood still
        assert!(!usage_history_due(true, SpeedGraph::Cap, Some(later(5)), t0));
    }

    /// F2: the BitTorrent page's Update Now with an address typed and not applied, then Cancel
    /// (the stored fields again): the list kept of the stored address and its info are what they
    /// were, and no list reached the engine. The trial's fetch goes to a loopback port nothing
    /// answers on.
    #[test]
    fn update_now_then_cancel_leaves_the_ip_filter_as_it_was() {
        let dir = std::env::temp_dir().join(format!("rp-win32-ipcancel-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let stored = "https://lists.example/level1.dat";
        let list = "1.2.3.0 - 1.2.3.255 , 000 , Bad Corp\n";
        let now = rookparcel_core::util::time::unix_now();
        let info = format!("url={stored}\nfetched={now}\nrules=1\n");
        std::fs::write(dir.join(ip_filter_list::CACHE_FILE), list).unwrap();
        std::fs::write(dir.join(ip_filter_list::INFO_FILE), &info).unwrap();
        let config = |url: &str| ip_filter_list::Config { enabled: true, from_url: true, url: url.into() };
        let mut l = IpFilterList::new(Some(dir.clone()), config(stored));
        let typo = "https://127.0.0.1:9/typo.dat";
        let ask = |update| crate::preferences::IpListAsk { enabled: true, from_url: true, url: typo, update };
        // Update Now on the page's address
        let shown = ip_list_ask(&mut l, &ask(true), false);
        assert_eq!(shown, tr!(TrackersStatusNone), "not fetched yet");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        while ip_list_ask(&mut l, &ask(false), false) == tr!(TrackersStatusNone) {
            assert!(l.tick(|| None).is_empty(), "a trial logs nothing");
            assert!(std::time::Instant::now() < deadline, "the trial's fetch never ended");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let before = |text: String| text.split('\u{0}').next().unwrap_or_default().to_owned();
        let failed = before(tr!(TrackersStatusFailed, error = "\u{0}"));
        assert!(ip_list_ask(&mut l, &ask(false), false).starts_with(&failed));
        assert!(l.take_filter().is_none());
        // Cancel: the stored fields again
        l.configure(config(stored));
        assert!(l.take_filter().is_none(), "no list reached the engine");
        assert_eq!(std::fs::read_to_string(dir.join(ip_filter_list::CACHE_FILE)).unwrap(), list);
        assert_eq!(std::fs::read_to_string(dir.join(ip_filter_list::INFO_FILE)).unwrap(), info);
        assert!(!dir.join(ip_filter_list::TRIAL_FILE).exists());
        let mut gui = Options::load(&Prefs::default(), r"C:\Downloads").gui;
        (gui.ip_filter, gui.ip_filter_from_url, gui.ip_filter_url) = (true, true, stored.into());
        assert_eq!(ip_filter_list::list_file(&gui, &dir), Some(dir.join(ip_filter_list::CACHE_FILE)));
        let kept = before(tr!(IpFilterStatusOk, count = 1, time = "\u{0}"));
        assert!(l.status().starts_with(&kept), "{}", l.status());
        // the stored list is fresh: nothing is fetched after Cancel
        assert!(l.tick(|| None).is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Preferences' Apply loads the IP filter again when any of its source's fields changed
    /// (D75): the switch, the file, the box for the list from the web and its address (trimmed);
    /// a demo's list is never fetched.
    #[test]
    fn the_ip_filter_source_changes_with_any_of_its_fields() {
        let dir = Path::new(r"C:\settings");
        let old = Options::load(&Prefs::default(), r"C:\Downloads").gui;
        let same = |g: &GuiOptions| ip_filter_source(g, dir) == ip_filter_source(&old, dir);
        let mut g = old.clone();
        g.ip_filter_url = "  ".into();
        assert!(same(&g), "an address of spaces is none");
        g.seed_ratio += 1;
        assert!(same(&g), "other options do not count");
        let changes: [fn(&mut GuiOptions); 4] = [
            |g| g.ip_filter = !g.ip_filter,
            |g| g.ip_filter_path = r"D:\level1.dat".into(),
            |g| g.ip_filter_from_url = !g.ip_filter_from_url,
            |g| g.ip_filter_url = "https://lists.example/level1.gz".into(),
        ];
        for (i, change) in changes.iter().enumerate() {
            let mut g = old.clone();
            change(&mut g);
            assert!(!same(&g), "change {i}");
        }
        // the default file named outright is the same file
        let mut g = old.clone();
        g.ip_filter_path = dir.join("ipfilter.dat").to_string_lossy().into_owned();
        assert!(same(&g));

        let mut g = old.clone();
        g.ip_filter = true;
        g.ip_filter_from_url = true;
        g.ip_filter_url = " https://lists.example/level1.gz ".into();
        let c = ip_list_config(&g, false);
        assert!(c.enabled && c.from_url && c.url == "https://lists.example/level1.gz");
        assert!(!ip_list_config(&g, true).from_url);
    }

    /// "Restoring torrents..." ends when the torrents are back or the store does not open.
    #[test]
    fn the_restore_ends_with_its_alert_or_the_store_failing() {
        assert!(restore_ended(&Alert::TorrentsRestored { count: 0, dir: "state".into() }));
        let failed = Alert::Log { id: None, message: "cannot open the session store: denied".into() };
        assert!(restore_ended(&failed));
        assert!(!restore_ended(&Alert::Log { id: None, message: "poll failed: x".into() }));
        assert!(!restore_ended(&Alert::DhtBootstrap));
    }

    /// A saved window rectangle that lay on an unplugged monitor is moved, and shrunk where it
    /// is larger, into the work area of the monitor left; one already inside stays put.
    #[test]
    fn saved_rect_fits_into_work_area() {
        let work = rect(0, 0, 1920, 1040);
        // Inside: unchanged.
        assert_eq!(tuple(fit_rect(rect(100, 50, 1000, 700), work)), (100, 50, 1000, 700));
        // Right of the screen (a second monitor gone): pulled in against the right edge.
        assert_eq!(tuple(fit_rect(rect(2500, 100, 3400, 720), work)), (1020, 100, 1920, 720));
        // Above and left of it: pulled to the top left.
        assert_eq!(tuple(fit_rect(rect(-3000, -900, -2100, -280), work)), (0, 0, 900, 620));
        // Larger than the work area: shrunk to it.
        assert_eq!(tuple(fit_rect(rect(-10, -10, 2600, 1500), work)), (0, 0, 1920, 1040));
        // A work area that does not start at 0 (a taskbar at the top or left).
        let work = rect(-1280, 40, 0, 1024);
        assert_eq!(tuple(fit_rect(rect(100, 0, 900, 600), work)), (-800, 40, 0, 640));
        // The title point is near the top middle, inside even a flat window.
        let p = title_point(&rect(100, 200, 900, 800));
        assert_eq!((p.x, p.y), (500, 212));
        let p = title_point(&rect(0, 0, 400, 10));
        assert_eq!((p.x, p.y), (200, 5));
    }

    #[test]
    fn general_copy_shortcuts_follow_the_focused_field() {
        let fields = [("Name:", "Alpha"), ("Comment:", ""), ("Hash:", "1234")].map(|(label, value)| {
            details::Field { rect: RECT::default(), label: label.to_owned(), value: value.to_owned() }
        });
        let copy = |i, ctrl, shift| field_copy(&fields, i, b'C' as u16, ctrl, shift);
        assert_eq!(copy(2, true, false).as_deref(), Some("1234"));
        assert_eq!(copy(1, true, false), None);
        assert_eq!(copy(0, false, true), None);
        assert_eq!(copy(1, true, true).as_deref(), Some("Name: Alpha\r\nHash: 1234"));
        assert_eq!(field_copy(&[], 2, b'C' as u16, true, true), None);
    }

    #[test]
    fn accelerators_are_unique() {
        let mut keys = std::collections::HashSet::new();
        for a in accelerators() {
            assert!(keys.insert((a.fVirt, a.key)), "duplicate shortcut for {}", a.cmd);
        }
    }

    #[test]
    fn menu_commands_have_icons_except_exit_and_check_marks() {
        unsafe fn walk(menu: HMENU, bar: bool, px: i32) {
            unsafe {
                for i in 0..GetMenuItemCount(menu) {
                    let mut m: MENUITEMINFOW = zeroed();
                    m.cbSize = size_of::<MENUITEMINFOW>() as u32;
                    m.fMask = MIIM_FTYPE | MIIM_SUBMENU | MIIM_ID | MIIM_BITMAP;
                    assert_ne!(GetMenuItemInfoW(menu, i as u32, 1, &mut m), 0);
                    if m.fType & MFT_SEPARATOR != 0 {
                        continue;
                    }
                    if !m.hbmpItem.is_null() {
                        let mut bmp: BITMAP = zeroed();
                        assert_ne!(
                            GetObjectW(m.hbmpItem, size_of::<BITMAP>() as i32, (&raw mut bmp).cast()),
                            0
                        );
                        assert_eq!((bmp.bmWidth, bmp.bmHeight), (px, px));
                    }
                    if !m.hSubMenu.is_null() {
                        assert_eq!(m.hbmpItem.is_null(), bar, "submenu at {i}");
                        walk(m.hSubMenu, false, px);
                        continue;
                    }
                    let id = m.wID as u16;
                    let bare = matches!(
                        id,
                        cmd::EXIT
                            | cmd::SHOW_TOOLBAR
                            | cmd::SHOW_DETAILS
                            | cmd::SHOW_STATUS
                            | cmd::SHOW_TREE
                            | cmd::CLOSE_TO_TRAY
                            | cmd::MIN_TO_TRAY
                            | cmd::SUPER_SEED
                            | cmd::SEQUENTIAL
                            | cmd::FIRST_LAST
                    ) || (cmd::PROFILE_BASE..cmd::PROFILE_BASE + 256).contains(&id)
                        || (cmd::AUTO_SHUTDOWN_BASE..cmd::AUTO_SHUTDOWN_BASE + AutoMode::MENU.len() as u16)
                            .contains(&id)
                        || (cmd::WHEN_DONE_BASE..cmd::WHEN_DONE_BASE + cmd::WHEN_DONE_COUNT).contains(&id)
                        || [cmd::DL_LIMIT_BASE, cmd::UL_LIMIT_BASE]
                            .iter()
                            .any(|&b| (b..b + LIMITS.len() as u16).contains(&id));
                    assert_eq!(m.hbmpItem.is_null(), bare, "command {id}");
                }
            }
        }
        unsafe {
            for code in ["en", "ar"] {
                lang::for_this_thread(code);
                assert_eq!(lang::right_to_left(), code == "ar");
                let bar = main_menu();
                for m in [
                    bar,
                    build_torrent_menu(&TorrentMenu { suspicious: true, ..Default::default() }),
                    build_tag_menu(false),
                ] {
                    for dark in [false, true] {
                        for (dpi, px) in [(96, 16), (120, 20), (144, 24), (192, 32)] {
                            icons::menu_icons_for_theme(m, dpi, &command_icon, dark);
                            walk(m, m == bar, px);
                        }
                    }
                    DestroyMenu(m);
                }
            }
            lang::for_this_thread("en");
            for bmp in icons::take_menu_bitmaps() {
                DeleteObject(bmp);
            }
        }
        for id in [
            cmd::PROFILE_SHORTCUT,
            cmd::DONATE,
            cmd::FILE_OPEN,
            cmd::FILE_OPEN_FOLDER,
            cmd::FILE_RELOCATE,
            cmd::FILE_BY_ORDER,
            cmd::GENERAL_COPY,
            cmd::GENERAL_COPY_ALL,
            cmd::FEED_ADD,
            cmd::FEED_REMOVE,
            cmd::FEED_UPDATE,
            cmd::FEED_EDIT,
            cmd::ITEM_DOWNLOAD,
            cmd::LIMIT_CUSTOM,
            cmd::SEARCH_MANAGE,
        ] {
            assert!(command_icon(id).is_some(), "command {id}");
        }
        for (id, _) in tray_items(true, false, true).into_iter().flatten() {
            assert_eq!(command_icon(id).is_none(), id == cmd::EXIT, "tray command {id}");
        }
    }

    /// Every item of the menu bar, its submenus included, and every toolbar button has a help
    /// text for the status bar (D55), but the profiles File > Profiles lists by name.
    #[test]
    fn every_menu_item_has_help() {
        unsafe fn walk(menu: HMENU, missing: &mut Vec<String>, seen: &mut usize) {
            unsafe {
                for i in 0..GetMenuItemCount(menu).max(0) {
                    let mut buf = [0u16; 260];
                    let n = GetMenuStringW(menu, i as u32, buf.as_mut_ptr(), buf.len() as i32, MF_BYPOSITION);
                    let text = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
                    let id = GetMenuItemID(menu, i);
                    let profile = (cmd::PROFILE_BASE as u32..cmd::PROFILE_BASE as u32 + 256).contains(&id);
                    if !text.is_empty() && !profile {
                        *seen += 1;
                        if crate::help::for_menu_text(&text).is_none() {
                            missing.push(text);
                        }
                    }
                    let sub = GetSubMenu(menu, i);
                    if !sub.is_null() {
                        walk(sub, missing, seen);
                    }
                }
            }
        }
        let (mut missing, mut seen) = (Vec::new(), 0);
        unsafe {
            let bar = main_menu();
            let help = GetSubMenu(bar, GetMenuItemCount(bar) - 1);
            assert_eq!(GetMenuState(help, cmd::DONATE as u32, MF_BYCOMMAND) != u32::MAX, !STORE);
            walk(bar, &mut missing, &mut seen);
            DestroyMenu(bar);
        }
        assert!(missing.is_empty(), "no help for {missing:?}");
        assert!(seen > 30, "{seen}");
        for (_, _, s) in TOOLBAR.iter().flatten() {
            assert!(rookparcel_frontend::lang::H::for_label(*s).is_some(), "{s:?} has no help");
        }
    }

    /// The installed copy keeps the name the installer looks for; every other folder has its
    /// own, the same whatever the case of its path (D42).
    #[test]
    fn main_class_keyed_by_folder() {
        let appdata = Path::new(r"C:\Users\u\AppData\Roaming\Rookparcel");
        assert_eq!(main_class_name(appdata, true), "RookparcelMainWnd");
        let a = main_class_name(Path::new(r"D:\Portable\Rookparcel"), false);
        assert!(a.starts_with("RookparcelMainWnd.") && a.len() == "RookparcelMainWnd.".len() + 16, "{a}");
        assert_eq!(a, main_class_name(Path::new(r"d:\portable\rookparcel"), false));
        assert_ne!(a, main_class_name(Path::new(r"E:\Portable\Rookparcel"), false));
        // FNV-1a 64 of "a"
        assert_eq!(main_class_name(Path::new("A"), false), "RookparcelMainWnd.af63dc4c8601ec8c");
    }

    /// Open Folder stays inside the save path whatever the torrent's name is (SEC-18).
    #[test]
    fn open_folder_target_stays_in_the_save_path() {
        let save = r"C:\Downloads";
        let (s, t) = open_folder_target(save, "Some Show").unwrap();
        assert_eq!((s.as_path(), t.as_path()), (Path::new(save), Path::new(r"C:\Downloads\Some Show")));
        assert_eq!(open_folder_target(save, "").unwrap().1, Path::new(save));
        for name in [r"\\attacker\share\x", r"C:\Windows", r"D:x", r"\x", "..", r"..\x", r"a\b", "a/b", "/x"]
        {
            assert_eq!(open_folder_target(save, name), None, "{name}");
        }
        assert_eq!(open_folder_target("relative", "x"), None);
    }

    /// Open Folder as the menu runs it, for a hand check (opens Explorer windows; run with
    /// `--ignored`): an existing item is selected in its folder, a missing one opens the save
    /// folder, and a UNC name opens nothing (SEC-18).
    #[test]
    #[ignore]
    fn open_folder_shows_the_item_in_explorer() {
        let save = std::env::temp_dir().join(format!("rookparcel-open-folder-{}", std::process::id()));
        std::fs::create_dir_all(save.join("Some Show")).unwrap();
        let save_s = save.to_string_lossy().into_owned();
        for name in ["Some Show", "Not Yet There"] {
            let (s, t) = open_folder_target(&save_s, name).unwrap();
            unsafe { show_in_explorer(&t, &s) };
        }
        assert_eq!(open_folder_target(&save_s, r"\\attacker.invalid\share\x"), None);
        println!("opened {}", save.display());
    }

    /// A forwarded payload is read only when it is ours and has data (SEC-25).
    #[test]
    fn copydata_args_checks_its_data() {
        let words: Vec<u16> = "magnet:?xt=urn:btih:x\0C:\\a.torrent\0\0".encode_utf16().collect();
        let cds = |data: usize, bytes: u32, ptr: *const u16| COPYDATASTRUCT {
            dwData: data,
            cbData: bytes,
            lpData: ptr as *mut c_void,
        };
        let all = (words.len() * 2) as u32;
        assert_eq!(
            copydata_args(&cds(COPYDATA_ARGS, all, words.as_ptr())),
            Some(vec!["magnet:?xt=urn:btih:x".to_owned(), r"C:\a.torrent".to_owned()])
        );
        assert_eq!(copydata_args(&cds(COPYDATA_ARGS, 0, null())), None, "no data, a null pointer");
        assert_eq!(copydata_args(&cds(COPYDATA_ARGS, all, null())), None, "a size with a null pointer");
        assert_eq!(copydata_args(&cds(COPYDATA_ARGS, 1, words.as_ptr())), None, "less than one character");
        assert_eq!(copydata_args(&cds(7, all, words.as_ptr())), None, "another sender's message");
        let odd = (words.as_ptr() as *const u8).wrapping_add(1) as *const u16;
        assert_eq!(copydata_args(&cds(COPYDATA_ARGS, 4, odd)), None, "misaligned");
    }

    /// A second start's arguments wait outside the window's state (none here: tests have no
    /// `App`) for `WM_APP_ARGS`; a closing window answers 0 and keeps none.
    #[test]
    fn forwarded_arguments_wait_outside_the_window_state() {
        let window = TestWindow(copy_window());
        let hwnd = window.0;
        let magnet = || vec!["magnet:?xt=urn:btih:x".to_owned()];
        unsafe {
            take_forwarded_args();
            SetPropW(hwnd, EXITING_PROP, std::ptr::without_provenance_mut(1));
            assert_eq!(take_forwarded(hwnd, magnet()), 0);
            assert!(take_forwarded_args().is_empty());
            RemovePropW(hwnd, EXITING_PROP);
            assert!(with_app(|_| ()).is_none());
            assert_eq!(take_forwarded(hwnd, magnet()), 1);
            assert_eq!(take_forwarded_args(), magnet());
            let mut m: MSG = std::mem::zeroed();
            assert_ne!(
                PeekMessageW(&mut m, hwnd, WM_APP_ARGS, WM_APP_ARGS, PM_REMOVE),
                0,
                "WM_APP_ARGS posted"
            );
        }
    }

    /// `WM_COPYDATA` messages a test window took.
    static COPIED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

    unsafe extern "system" fn copy_target(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        if msg == WM_COPYDATA {
            COPIED.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            return 1;
        }
        unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
    }

    /// A hidden top-level window that counts the `WM_COPYDATA` it gets.
    fn copy_window() -> HWND {
        static CLASS: std::sync::Once = std::sync::Once::new();
        let class = w!("RookparcelCopyDataTest");
        unsafe {
            CLASS.call_once(|| {
                let wc = WNDCLASSW {
                    lpfnWndProc: Some(copy_target),
                    hInstance: GetModuleHandleW(null()),
                    lpszClassName: class,
                    ..std::mem::zeroed()
                };
                assert_ne!(RegisterClassW(&wc), 0);
            });
            let hwnd = CreateWindowExW(
                0,
                class,
                w!(""),
                WS_OVERLAPPEDWINDOW,
                0,
                0,
                10,
                10,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            assert!(!hwnd.is_null());
            hwnd
        }
    }

    /// Runs [`copydata_sender`] at low integrity against `hwnd`, pumping this thread's messages
    /// meanwhile; its exit code: 1 delivered, 2 refused by Windows (access denied).
    fn send_from_low_integrity(hwnd: HWND) -> u32 {
        use windows_sys::Win32::Security::{
            DuplicateTokenEx, SID_AND_ATTRIBUTES, SecurityImpersonation, SetTokenInformation,
            TOKEN_ADJUST_DEFAULT, TOKEN_ASSIGN_PRIMARY, TOKEN_DUPLICATE, TOKEN_MANDATORY_LABEL, TOKEN_QUERY,
            TokenIntegrityLevel, TokenPrimary,
        };
        use windows_sys::Win32::System::Threading::{
            CREATE_NO_WINDOW, CreateProcessAsUserW, GetCurrentProcess, GetExitCodeProcess, OpenProcessToken,
            PROCESS_INFORMATION, STARTUPINFOW, WaitForSingleObject,
        };
        // S-1-16-4096, the low mandatory level
        let mut low_sid: [u8; 12] = [1, 1, 0, 0, 0, 0, 0, 16, 0x00, 0x10, 0, 0];
        unsafe {
            let (mut own, mut low) = (null_mut(), null_mut());
            let access = TOKEN_DUPLICATE | TOKEN_ADJUST_DEFAULT | TOKEN_QUERY | TOKEN_ASSIGN_PRIMARY;
            assert_ne!(OpenProcessToken(GetCurrentProcess(), access, &mut own), 0);
            assert_ne!(DuplicateTokenEx(own, 0, null(), SecurityImpersonation, TokenPrimary, &mut low), 0);
            CloseHandle(own);
            let label = TOKEN_MANDATORY_LABEL {
                Label: SID_AND_ATTRIBUTES { Sid: low_sid.as_mut_ptr().cast(), Attributes: 0x20 }, // SE_GROUP_INTEGRITY
            };
            let size = (size_of::<TOKEN_MANDATORY_LABEL>() + low_sid.len()) as u32;
            assert_ne!(SetTokenInformation(low, TokenIntegrityLevel, (&raw const label).cast(), size), 0);
            let exe = std::env::current_exe().unwrap();
            let mut cmd = wide(&format!(
                "\"{}\" app::tests::copydata_sender --exact --ignored --test-threads=1 hwnd={}",
                exe.display(),
                hwnd as usize
            ));
            let si = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, ..std::mem::zeroed() };
            let mut pi: PROCESS_INFORMATION = std::mem::zeroed();
            let ok = CreateProcessAsUserW(
                low,
                null(),
                cmd.as_mut_ptr(),
                null(),
                null(),
                0,
                CREATE_NO_WINDOW,
                null(),
                null(),
                &si,
                &mut pi,
            );
            assert_ne!(ok, 0, "CreateProcessAsUserW: {}", std::io::Error::last_os_error());
            CloseHandle(low);
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
            while WaitForSingleObject(pi.hProcess, 20) != WAIT_OBJECT_0 {
                assert!(std::time::Instant::now() < deadline, "the sender did not finish");
                let mut msg: MSG = std::mem::zeroed();
                while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                    DispatchMessageW(&msg);
                }
            }
            let mut code = 0;
            GetExitCodeProcess(pi.hProcess, &mut code);
            CloseHandle(pi.hProcess);
            CloseHandle(pi.hThread);
            code
        }
    }

    /// The low integrity half of [`lower_integrity_processes_cannot_forward`]: sends forwarded
    /// arguments to the window named on the command line and exits with the outcome.
    #[test]
    #[ignore = "started by lower_integrity_processes_cannot_forward"]
    fn copydata_sender() {
        let Some(hwnd) =
            std::env::args().find_map(|a| a.strip_prefix("hwnd=").and_then(|n| n.parse::<usize>().ok()))
        else {
            return;
        };
        let payload: Vec<u16> = "magnet:?xt=urn:btih:x\0\0".encode_utf16().collect();
        let cds = COPYDATASTRUCT {
            dwData: COPYDATA_ARGS,
            cbData: (payload.len() * 2) as u32,
            lpData: payload.as_ptr() as *mut c_void,
        };
        let mut result = 0;
        let sent = unsafe {
            SendMessageTimeoutW(
                hwnd as HWND,
                WM_COPYDATA,
                0,
                &raw const cds as LPARAM,
                SMTO_ABORTIFHUNG,
                10_000,
                &mut result,
            )
        };
        let denied = unsafe { GetLastError() } == ERROR_ACCESS_DENIED;
        std::process::exit(if sent != 0 {
            1
        } else if denied {
            2
        } else {
            3
        });
    }

    /// A low integrity process (a sandboxed browser, say) cannot hand the main window sources to
    /// add (SEC-25). The control window, which lifts the filter as the window used to, shows
    /// that the sender does reach a window that lets it.
    #[test]
    fn lower_integrity_processes_cannot_forward() {
        let open = TestWindow(copy_window());
        unsafe { ChangeWindowMessageFilterEx(open.0, WM_COPYDATA, MSGFLT_ALLOW, null_mut()) };
        let before = COPIED.load(std::sync::atomic::Ordering::SeqCst);
        assert_eq!(send_from_low_integrity(open.0), 1, "the control window takes it");
        assert_eq!(COPIED.load(std::sync::atomic::Ordering::SeqCst), before + 1);

        let guarded = TestWindow(copy_window());
        unsafe { refuse_lower_integrity_copydata(guarded.0) };
        assert_eq!(send_from_low_integrity(guarded.0), 2, "Windows refuses it");
        assert_eq!(COPIED.load(std::sync::atomic::Ordering::SeqCst), before + 1);
    }

    #[test]
    fn the_command_line_takes_sources_and_switches() {
        let args: Vec<String> =
            ["--MINIMIZED", r"C:\a.torrent", "magnet:?xt=urn:btih:x", "--unknown"].map(String::from).to_vec();
        let a = parse_args(&args);
        assert!(a.minimized && a.demo.is_none());
        assert_eq!(a.sources, [r"C:\a.torrent", "magnet:?xt=urn:btih:x"]);
        // the association's command line: "<exe>" --shell "%1"
        let a = parse_args(&["--shell", "magnet:?xt=urn:btih:y"].map(String::from));
        assert!(!a.minimized);
        assert_eq!(a.sources, ["magnet:?xt=urn:btih:y"]);
        // a link with raw quotes, `magnet:?xt=urn:btih:y" --minimized "\\host\x.torrent`, split
        // by Windows into more arguments: only the first is taken (SEC-18)
        let a = parse_args(
            &["--shell", "magnet:?xt=urn:btih:y", "--minimized", "--remote", r"\\host\x.torrent"]
                .map(String::from),
        );
        assert!(!a.minimized && !a.remote);
        assert_eq!(a.sources, ["magnet:?xt=urn:btih:y"]);
        assert_eq!(a.reset, None);
    }

    /// `--reset-lock` (any case) asks to remove the PIN (D69); after `--shell` it is part of a
    /// link, not a switch (SEC-18).
    #[test]
    fn the_command_line_takes_the_lock_reset() {
        let a = parse_args(&["--minimized", "--Reset-Lock", r"C:\a.torrent"].map(String::from));
        assert_eq!(a.reset, Some(ResetBy::Switch));
        assert!(a.minimized);
        assert_eq!(a.sources, [r"C:\a.torrent"]);
        assert_eq!(parse_args(&["--reset-lock".to_owned()]).reset, Some(ResetBy::Switch));
        assert_eq!(parse_args(&["--reset".to_owned(), "--lock".to_owned()]).reset, None);
        let a = parse_args(&["--shell", "magnet:?xt=urn:btih:y", "--reset-lock"].map(String::from));
        assert_eq!(a.reset, None);
        // Ctrl held (`main`) joins the switch
        assert_eq!(lock::reset_by(true, parse_args(&[]).reset.is_some()), Some(ResetBy::Key));
        assert_eq!(lock::reset_by(true, a.reset.is_some()), Some(ResetBy::Key));
    }

    /// The tray menu while locked offers only Show (which asks for the PIN) and Exit; unlocked,
    /// Lock comes above Exit once there is a PIN (D69).
    #[test]
    fn the_locked_tray_menu_offers_show_and_exit() {
        let ids = |items: Vec<Option<(u16, &str)>>| {
            items.into_iter().map(|i| i.map(|(id, _)| id)).collect::<Vec<_>>()
        };
        let locked = tray_items(false, true, true);
        assert_eq!(ids(locked.clone()), [Some(cmd::TRAY_TOGGLE), None, Some(cmd::EXIT)]);
        assert_eq!(locked[0].unwrap().1, tr!(MenuShow));
        assert_eq!(ids(tray_items(true, true, true)), ids(locked), "Show even if the window was shown");
        let open = tray_items(true, false, false);
        assert_eq!(open[0].unwrap().1, tr!(MenuHide));
        assert!(!ids(open.clone()).contains(&Some(cmd::LOCK)), "no Lock without a PIN");
        let with_pin = ids(tray_items(false, false, true));
        assert_eq!(with_pin[with_pin.len() - 2..], [Some(cmd::LOCK), Some(cmd::EXIT)]);
        assert_eq!(with_pin.len(), ids(open).len() + 1);
        for id in [cmd::ADD, cmd::ADD_URL, cmd::START_ALL, cmd::STOP_ALL] {
            assert!(with_pin.contains(&Some(id)));
        }
    }

    /// W1: while locked (D69) no context menu opens, and nothing picked in one counts (the
    /// Tags group's New Tag and Delete Tag, the feeds' and the Files tab's items are carried
    /// out where the menu returns, not through `on_command`'s gate). Every menu the main window
    /// shows goes through that gate: `TrackPopupMenu` is called only in `popup_always` and the
    /// search box's drop-down (which checks the lock itself and whose picks reach
    /// `on_command`), and `popup_always` only from the gate and the tray's menu (whose locked
    /// form is Show and Exit).
    #[test]
    fn no_context_menu_opens_while_locked() {
        unsafe {
            let asked = std::cell::Cell::new(0);
            let locked = || {
                asked.set(asked.get() + 1);
                true
            };
            let menu = build_tag_menu(true);
            assert_eq!(gated_popup(null_mut(), menu, 0, 0, &locked), 0);
            assert_eq!(asked.get(), 1, "nothing is shown after the answer");
            assert_eq!(windows_sys::Win32::UI::WindowsAndMessaging::IsMenu(menu), 0, "the menu is gone");
        }
        // a checkout with CRLF line ends (Windows CI) reads the same
        let src = &include_str!("app.rs").replace("\r\n", "\n");
        let fn_at = |at: usize| {
            let head = &src[..at];
            let start = head.rfind("\nunsafe fn ").max(head.rfind("\nfn ")).expect("a function");
            let name = src[start..].split('(').next().unwrap_or_default();
            name.rsplit(' ').next().unwrap_or_default().to_owned()
        };
        let callers =
            |needle: &str| -> Vec<String> { src.match_indices(needle).map(|(at, _)| fn_at(at)).collect() };
        assert_eq!(callers(concat!("TrackPopup", "Menu(")), ["search_menu", "popup_always"]);
        let mut via = callers(concat!("popup_", "always("));
        via.sort();
        assert_eq!(via, ["gated_popup", "popup_always", "tray_menu"]);
        // and `search_menu` opens nothing while locked
        let search = &src[src.find("\nunsafe fn search_menu(").unwrap()..];
        let body = &search[..search.find("\n}\n").unwrap()];
        assert!(body.find("is_locked()").unwrap() < body.find("CreatePopupMenu").unwrap());
    }

    /// File > Export/Import (D109) after Create: Export Backup..., Import Backup..., a separator
    /// and the other clients' imports, which File itself no longer lists.
    #[test]
    fn the_export_import_submenu() {
        unsafe fn text(menu: HMENU, i: i32) -> String {
            let mut buf = [0u16; 128];
            let n =
                unsafe { GetMenuStringW(menu, i as u32, buf.as_mut_ptr(), buf.len() as i32, MF_BYPOSITION) };
            String::from_utf16_lossy(&buf[..n.max(0) as usize])
        }
        unsafe {
            let bar = main_menu();
            let file = GetSubMenu(bar, 0);
            let count = GetMenuItemCount(file);
            let at = (0..count).find(|&i| text(file, i) == tr!(MenuBackup)).expect("File > Export/Import");
            assert_eq!(GetMenuItemID(file, at - 2), cmd::CREATE as u32, "Create, a separator, then it");
            assert_eq!(GetMenuItemID(file, at + 1), 0, "a separator under it");
            let first_import = (cmd::IMPORT_BASE) as u32;
            assert!((0..count).all(|i| GetMenuItemID(file, i) != first_import), "the imports moved");
            let sub = GetSubMenu(file, at);
            assert!(!sub.is_null());
            let ids: Vec<u32> = (0..GetMenuItemCount(sub)).map(|i| GetMenuItemID(sub, i)).collect();
            let mut want = vec![cmd::EXPORT_BACKUP as u32, cmd::IMPORT_BACKUP as u32, 0];
            want.extend((0..import::Client::ALL.len()).map(|i| (cmd::IMPORT_BASE + i as u16) as u32));
            assert_eq!(ids, want);
            assert_eq!(text(sub, 0), tr!(MenuExportBackup));
            assert_eq!(text(sub, 1), tr!(MenuImportBackup));
            for (i, c) in import::Client::ALL.iter().enumerate() {
                assert_eq!(text(sub, 3 + i as i32), c.menu_text());
            }
            // a local window may use them all (a remote one has them greyed)
            for i in [0, 1, 3] {
                assert_eq!(GetMenuState(sub, i, MF_BYPOSITION) & MF_GRAYED, 0, "{i}");
            }
            DestroyMenu(bar);
        }
    }

    /// File > Lock Rookparcel with its shortcut above Exit (D69), gone while the lock is off and
    /// back above Exit when it is on again (D71); no Lock PIN submenu in Options any more.
    #[test]
    fn the_lock_menu_items() {
        unsafe {
            let bar = main_menu();
            let file = GetSubMenu(bar, 0);
            let n = GetMenuItemCount(file);
            assert_eq!(GetMenuItemID(file, n - 1), cmd::EXIT as u32);
            assert_eq!(GetMenuItemID(file, n - 2), cmd::LOCK as u32);
            let mut buf = [0u16; 128];
            let len =
                GetMenuStringW(file, cmd::LOCK as u32, buf.as_mut_ptr(), buf.len() as i32, MF_BYCOMMAND);
            assert_eq!(
                String::from_utf16_lossy(&buf[..len as usize]),
                shortcut(tr!(MenuLock), Hotkey::Ctrl('L'))
            );
            show_lock_item(bar, true, 96);
            assert_eq!(GetMenuItemCount(file), n, "already there");
            show_lock_item(bar, false, 96);
            assert_eq!(GetMenuState(bar, cmd::LOCK as u32, MF_BYCOMMAND), u32::MAX);
            assert_eq!(GetMenuItemCount(file), n - 1);
            assert_eq!(GetMenuItemID(file, n - 2), cmd::EXIT as u32);
            show_lock_item(bar, false, 96);
            assert_eq!(GetMenuItemCount(file), n - 1);
            show_lock_item(bar, true, 96);
            assert_eq!(GetMenuItemID(file, n - 2), cmd::LOCK as u32);
            assert_eq!(GetMenuItemID(file, n - 1), cmd::EXIT as u32);
            let len =
                GetMenuStringW(file, cmd::LOCK as u32, buf.as_mut_ptr(), buf.len() as i32, MF_BYCOMMAND);
            assert_eq!(
                String::from_utf16_lossy(&buf[..len as usize]),
                shortcut(tr!(MenuLock), Hotkey::Ctrl('L'))
            );
            let mut info: MENUITEMINFOW = zeroed();
            info.cbSize = size_of::<MENUITEMINFOW>() as u32;
            info.fMask = MIIM_BITMAP;
            assert_ne!(GetMenuItemInfoW(file, cmd::LOCK as u32, 0, &mut info), 0);
            assert!(!info.hbmpItem.is_null(), "restored Lock command has its icon");
            // Options ends with the tray items: no Lock PIN submenu
            let options = GetSubMenu(bar, 1);
            let last = GetMenuItemCount(options) - 1;
            assert_eq!(GetMenuItemID(options, last), cmd::MIN_TO_TRAY as u32);
            DestroyMenu(bar);
        }
    }

    /// The torrent menu (D73): Copy Magnet Link and Export .torrent right after Open Folder,
    /// Export greyed when no torrent has its metadata; Advanced ends with the download order
    /// items, checked when every torrent has the flag and greyed once all are finished.
    #[test]
    fn the_torrent_menu_download_order_and_export_items() {
        unsafe {
            let state =
                |menu: HMENU, id: u16| GetMenuState(menu, id as u32, MF_BYCOMMAND) & (MF_CHECKED | MF_GRAYED);
            let m = TorrentMenu {
                unfinished: true,
                sequential: true,
                has_metadata: true,
                ..TorrentMenu::default()
            };
            let menu = build_torrent_menu(&m);
            let ids: Vec<u32> = (0..4).map(|i| GetMenuItemID(menu, i)).collect();
            let top = [cmd::OPEN_FOLDER, cmd::COPY_MAGNET, cmd::EXPORT_TORRENT].map(u32::from);
            assert_eq!(ids[..3], top);
            assert_ne!(GetMenuState(menu, 3, MF_BYPOSITION) & MF_SEPARATOR, 0, "then a separator");
            let adv = (0..GetMenuItemCount(menu))
                .map(|i| GetSubMenu(menu, i))
                .find(|&s| !s.is_null() && GetMenuItemID(s, 0) == cmd::SET_LOCATION as u32)
                .expect("the Advanced submenu");
            let adv_ids: Vec<u32> = (0..GetMenuItemCount(adv)).map(|i| GetMenuItemID(adv, i)).collect();
            assert_eq!(adv_ids.len(), 7, "then a separator and When This Download Completes");
            assert_eq!(adv_ids[..2], [cmd::SET_LOCATION as u32, cmd::SUPER_SEED as u32]);
            assert_ne!(GetMenuState(adv, 2, MF_BYPOSITION) & MF_SEPARATOR, 0);
            assert_eq!(adv_ids[3..5], [cmd::SEQUENTIAL as u32, cmd::FIRST_LAST as u32]);
            assert_eq!(state(menu, cmd::SEQUENTIAL), MF_CHECKED);
            assert_eq!(state(menu, cmd::FIRST_LAST), 0);
            assert_eq!((state(menu, cmd::COPY_MAGNET), state(menu, cmd::EXPORT_TORRENT)), (0, 0));
            // each with its status bar help
            for id in [cmd::COPY_MAGNET, cmd::EXPORT_TORRENT, cmd::SEQUENTIAL, cmd::FIRST_LAST] {
                let mut buf = [0u16; 128];
                let n = GetMenuStringW(menu, id as u32, buf.as_mut_ptr(), buf.len() as i32, MF_BYCOMMAND);
                let text = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
                assert!(crate::help::for_menu_text(&text).is_some(), "no help for {text:?}");
            }
            DestroyMenu(menu);

            // every torrent finished, none with its metadata
            let m = TorrentMenu { first_last: true, ..TorrentMenu::default() };
            let menu = build_torrent_menu(&m);
            assert_eq!(state(menu, cmd::SEQUENTIAL), MF_GRAYED);
            assert_eq!(state(menu, cmd::FIRST_LAST), MF_CHECKED | MF_GRAYED);
            assert_eq!(state(menu, cmd::EXPORT_TORRENT), MF_GRAYED);
            assert_eq!(state(menu, cmd::COPY_MAGNET), 0, "a magnet link needs only the hash");
            DestroyMenu(menu);
        }
    }

    /// The Peers tab's menu (D82): Resolve Countries, checked while peer countries are on, and
    /// Show Port Column (issue #18), checked while the ports have a column of their own.
    #[test]
    fn the_peers_menu_resolves_countries() {
        unsafe {
            for (on, port, dl) in [(false, true, false), (true, false, true)] {
                let menu = build_peers_menu(on, (port, dl));
                assert_eq!(GetMenuItemCount(menu), 3);
                let state = GetMenuState(menu, cmd::RESOLVE_COUNTRIES as u32, MF_BYCOMMAND);
                assert_eq!(state & MF_CHECKED != 0, on);
                assert_eq!(state & MF_GRAYED, 0);
                assert_eq!(item_text(menu, cmd::RESOLVE_COUNTRIES), tr!(PeersResolveCountries));
                let state = GetMenuState(menu, cmd::PEERS_PORT_COLUMN as u32, MF_BYCOMMAND);
                assert_eq!(state & MF_CHECKED != 0, port);
                assert_eq!(state & MF_GRAYED, 0);
                assert_eq!(item_text(menu, cmd::PEERS_PORT_COLUMN), tr!(PeersPortColumn));
                let state = GetMenuState(menu, cmd::PEERS_DL_COLUMN as u32, MF_BYCOMMAND);
                assert_eq!(state & MF_CHECKED != 0, dl);
                assert_eq!(item_text(menu, cmd::PEERS_DL_COLUMN), tr!(PeersDlColumn));
                DestroyMenu(menu);
            }
        }
    }

    /// The status bar's and tray's global limit menus: the choices with the configured limit
    /// checked, a separator and Custom...; while the scheduler limits, its note greyed on top
    /// and the choices greyed, Custom... still there.
    #[test]
    fn the_global_limit_menu_checks_the_configured_limit() {
        unsafe {
            let mut prefs = Prefs::default();
            prefs.set("lt.upload_rate_limit", (500 * 1024).to_string());
            let state =
                |menu: HMENU, id: u16| GetMenuState(menu, id as u32, MF_BYCOMMAND) & (MF_CHECKED | MF_GRAYED);
            let m = limits::menu(&prefs, Mode::Full, false);
            let at = m.choices.iter().position(|c| c.bytes == 500 * 1024).unwrap();
            let menu = build_limit_menu(&m);
            assert_eq!(GetMenuItemCount(menu) as usize, m.choices.len() + 2);
            assert_eq!(state(menu, cmd::GLOBAL_UL_BASE + at as u16), MF_CHECKED);
            assert_eq!(item_text(menu, cmd::GLOBAL_UL_BASE + at as u16), "500 kB/s");
            assert_eq!(state(menu, cmd::GLOBAL_UL_BASE), 0, "Unlimited is not");
            let n = m.choices.len() as i32;
            assert_ne!(GetMenuState(menu, n as u32, MF_BYPOSITION) & MF_SEPARATOR, 0);
            assert_eq!(item_text(menu, cmd::LIMIT_CUSTOM), tr!(MenuLimitCustom));
            DestroyMenu(menu);

            let m = limits::menu(&prefs, Mode::Limited, true);
            let menu = build_limit_menu(&m);
            assert_eq!(GetMenuItemCount(menu) as usize, m.choices.len() + 4, "the note and its separator");
            assert_ne!(GetMenuState(menu, 0, MF_BYPOSITION) & MF_GRAYED, 0, "the scheduler's note");
            assert_eq!(state(menu, cmd::GLOBAL_DL_BASE), MF_CHECKED | MF_GRAYED);
            assert_eq!(state(menu, cmd::LIMIT_CUSTOM), 0);
            DestroyMenu(menu);

            // as the tray's submenu it is told apart from the torrent menu's Bandwidth ones,
            // whose help (each selected torrent's limit) is not its own
            let tray = CreatePopupMenu();
            submenu(tray, build_limit_menu(&m), tr!(MenuSetDownLimit));
            let torrent = CreatePopupMenu();
            submenu(torrent, CreatePopupMenu(), tr!(MenuSetDownLimit));
            let popup_item = (MF_POPUP as usize) << 16;
            assert!(global_limit_submenu(popup_item, tray));
            assert!(!global_limit_submenu(popup_item, torrent));
            assert!(!global_limit_submenu(cmd::LIMIT_CUSTOM as usize, tray), "an item, not a submenu");
            DestroyMenu(tray);
            DestroyMenu(torrent);
        }
    }

    /// Show Port Column (issue #18): on at first, the Port column after the IP column; off, it
    /// goes, the IP column shows the ports and a sort by port goes back to the engine's order;
    /// on again, it comes back after the IP column. The choice and the sort are kept.
    #[test]
    fn the_peers_tabs_port_column_comes_and_goes() {
        use windows_sys::Win32::UI::Controls::{HDM_GETITEMCOUNT, LVM_GETCOLUMNWIDTH, LVM_SETCOLUMNWIDTH};
        unsafe {
            let icc = INITCOMMONCONTROLSEX {
                dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
                dwICC: ICC_WIN95_CLASSES
                    | ICC_BAR_CLASSES
                    | ICC_TAB_CLASSES
                    | ICC_LISTVIEW_CLASSES
                    | ICC_TREEVIEW_CLASSES,
            };
            InitCommonControlsEx(&icc);
            let instance = GetModuleHandleW(null());
            register_main_classes(instance, w!("RookparcelPortColumnTestWnd"));
            let hwnd = CreateWindowExW(
                0,
                w!("RookparcelPortColumnTestWnd"),
                w!("Rookparcel port column test"),
                WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
                0,
                0,
                900,
                600,
                null_mut(),
                null_mut(),
                instance,
                null(),
            );
            assert!(!hwnd.is_null());
            let window = TestWindow(hwnd);
            let session = Session::start_mock(
                Settings::default(),
                MockConfig { initial_torrents: 0, ..MockConfig::default() },
            );
            let mut prefs = Prefs::default();
            // kept from before: a sort by port
            prefs.set(detail::PEERS_SORT_KEY, "9:asc");
            init(hwnd, session, prefs);
            select_page(Page::Peers);
            let lv = with_app(|a| a.pages[Page::Peers.index()]).unwrap();
            let columns = || send(controls::header(lv), HDM_GETITEMCOUNT, 0, 0);
            let order =
                |n: usize| controls::column_layout(lv, n).into_iter().map(|(c, _)| c).collect::<Vec<_>>();
            let sort = || with_app(|a| a.detail.sort_of(Page::Peers)).flatten();
            assert_eq!(columns(), detail::PEER_COLUMNS.len() as isize);
            assert_eq!(order(11), [0, 9, 1, 2, 3, 4, 5, 6, 7, 8, 10], "Port after IP, Peer dl. last");
            assert_eq!(sort(), Some((detail::PEER_PORT_COLUMN, false)));
            // a width the user dragged survives the column coming and going
            send(lv, LVM_SETCOLUMNWIDTH, 0, 123);
            send(lv, LVM_SETCOLUMNWIDTH, 10, 88);
            let width = |c: usize| send(lv, LVM_GETCOLUMNWIDTH, c, 0);

            on_command(hwnd, cmd::PEERS_PORT_COLUMN);
            assert_eq!(columns(), 10);
            // the list's column 9 is now Peer dl. (D96), still last
            assert_eq!(order(10), [0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
            assert_eq!((width(0), width(9)), (123, 88));
            assert_eq!(with_app(|a| model_col(a, Page::Peers, 9)), Some(detail::PEER_DL_COLUMN));
            assert_eq!(sort(), None, "no sort by a column not shown");
            assert_eq!(with_app(|a| a.prefs.get(detail::PEERS_SORT_KEY).map(str::to_owned)), Some(None));
            assert_eq!(with_app(|a| a.prefs.get_bool(detail::PEERS_PORT_KEY, true)), Some(false));
            // a click on the list's column 9 sorts by Peer dl., fastest first, its arrow there
            list_sort_click(Page::Peers, 9);
            assert_eq!(sort(), Some((detail::PEER_DL_COLUMN, true)));

            list_sort_click(Page::Peers, 4);
            on_command(hwnd, cmd::PEERS_PORT_COLUMN);
            assert_eq!(columns(), detail::PEER_COLUMNS.len() as isize);
            assert_eq!(order(11), [0, 9, 1, 2, 3, 4, 5, 6, 7, 8, 10]);
            assert_eq!((width(0), width(10)), (123, 88));
            assert_eq!(sort(), Some((4, true)), "another sort stays");
            assert_eq!(with_app(|a| a.prefs.get_bool(detail::PEERS_PORT_KEY, false)), Some(true));

            // Show Peer Download Speed (issue #17): off, the column goes and a sort by it too
            list_sort_click(Page::Peers, 10);
            assert_eq!(sort(), Some((detail::PEER_DL_COLUMN, true)));
            on_command(hwnd, cmd::PEERS_DL_COLUMN);
            assert_eq!(columns(), 10);
            assert_eq!(order(10), [0, 9, 1, 2, 3, 4, 5, 6, 7, 8]);
            assert_eq!(sort(), None);
            assert_eq!(with_app(|a| a.prefs.get_bool(detail::PEERS_DL_KEY, true)), Some(false));
            on_command(hwnd, cmd::PEERS_DL_COLUMN);
            assert_eq!(columns(), 11);
            // back at its own width, as the Port column comes back; the others kept theirs
            assert_eq!(width(10) as i32, with_app(|a| crate::util::scale(75, a.dpi)).unwrap());
            assert_eq!(width(0), 123);
            drop(window);
        }
    }

    /// A peer's image in the IP column is its country's flag, by `Country::index()` (the flag
    /// list's order); without a country, none.
    #[test]
    fn a_peer_shows_its_country_s_flag() {
        use rookparcel_frontend::geoip::COUNTRIES;
        assert_eq!(peer_flag_image(None), I_IMAGENONE);
        for code in ["DE", "JP", "BR"] {
            let c = Country::from_code(code).unwrap();
            assert_eq!(peer_flag_image(Some(c)), c.index() as i32);
        }
        let last = Country::from_code(COUNTRIES[COUNTRIES.len() - 1].0).unwrap();
        assert_eq!(peer_flag_image(Some(last)), COUNTRIES.len() as i32 - 1);
    }

    /// Copy Magnet Link's lines end as Windows text does; an export to a chosen file that
    /// failed is told with its heading and the error.
    #[test]
    fn magnet_lines_and_the_export_error() {
        assert_eq!(clipboard_lines("magnet:?a\nmagnet:?b"), "magnet:?a\r\nmagnet:?b");
        assert_eq!(clipboard_lines("magnet:?a"), "magnet:?a");
        assert_eq!(export_error("Show", "access denied"), "Could not export Show\n\naccess denied");
    }

    /// The text a menu item shows, by command.
    unsafe fn item_text(menu: HMENU, id: u16) -> String {
        let mut buf = [0u16; 260];
        let n = unsafe { GetMenuStringW(menu, id as u32, buf.as_mut_ptr(), buf.len() as i32, MF_BYCOMMAND) };
        String::from_utf16_lossy(&buf[..n.max(0) as usize])
    }

    /// A list of three torrents for the tags' tests: 1 and 2 have the label "linux"; 1 has the
    /// tags Movies and tv, 2 has tv, 3 none, and "unused" is known with no torrent (D76).
    fn tagged_list() -> TorrentList {
        let st = |raw: u64| rookparcel_core::TorrentStatus {
            id: TorrentId::from_raw(raw),
            info_hashes: rookparcel_core::InfoHashes::v1(rookparcel_core::Sha1Hash([raw as u8; 20])),
            name: format!("t{raw}"),
            ..rookparcel_core::TorrentStatus::default()
        };
        let mut l = TorrentList::new();
        l.update([st(1), st(2), st(3)]);
        let id = TorrentId::from_raw;
        l.set_label(id(1), "linux");
        l.set_label(id(2), "linux");
        l.set_known_tags(vec!["unused".into()]);
        l.set_tags(id(1), &["tv".into(), "Movies".into()]);
        l.set_tags(id(2), &["tv".into()]);
        l
    }

    /// The command ranges of the menus never overlap, and the Tags list has room for every tag
    /// that can be known (D76).
    #[test]
    fn the_menu_command_ranges_are_apart() {
        let mut ranges = [
            (cmd::LABEL_BASE, cmd::LABEL_COUNT),
            (cmd::DL_LIMIT_BASE, LIMITS.len() as u16),
            (cmd::UL_LIMIT_BASE, LIMITS.len() as u16),
            (cmd::GLOBAL_DL_BASE, cmd::GLOBAL_LIMIT_COUNT),
            (cmd::GLOBAL_UL_BASE, cmd::GLOBAL_LIMIT_COUNT),
            (cmd::COLUMN_BASE, Column::ALL.len() as u16),
            (cmd::FILE_PRIO_BASE, PRIORITIES.len() as u16),
            (cmd::AUTO_SHUTDOWN_BASE, AutoMode::MENU.len() as u16 + 1),
            (cmd::WHEN_DONE_BASE, cmd::WHEN_DONE_COUNT),
            (cmd::IMPORT_BASE, import::Client::ALL.len() as u16),
            (cmd::SEARCH_MODE_BASE, 2 + search_ui::MAX_SOURCES as u16),
            (cmd::PROFILE_BASE, 256),
            (cmd::TAG_BASE, cmd::TAG_COUNT),
            // the detail tables' header menus: the widest table's columns
            (
                cmd::DETAIL_COLUMN_BASE,
                detail::Tab::ALL.iter().map(|&t| detail::column_defs(t, true).len()).max().unwrap() as u16,
            ),
        ];
        ranges.sort();
        assert!(ranges[0].0 > cmd::WHATS_NEW, "the single commands come first");
        for w in ranges.windows(2) {
            assert!(w[0].0 + w[0].1 <= w[1].0, "{w:?}");
        }
        assert_eq!(cmd::TAG_COUNT as usize, tags::MAX_TAGS);
        assert!((cmd::TAG_BASE as u32 + cmd::TAG_COUNT as u32) < u16::MAX as u32);
    }

    /// The torrent menu's Tags submenu (D76) right after Label and in its order: New Tag... and
    /// Remove All Tags (greyed when no selected torrent has a tag), a separator, then every
    /// known tag, checked when every selected torrent has it (a mixed one unchecked), its `&`
    /// doubled.
    #[test]
    fn the_torrent_menu_tags_submenu() {
        unsafe {
            let state =
                |menu: HMENU, id: u16| GetMenuState(menu, id as u32, MF_BYCOMMAND) & (MF_CHECKED | MF_GRAYED);
            let m = TorrentMenu {
                tags: vec![
                    ("Movies".into(), TagState::On),
                    ("R&B".into(), TagState::Mixed),
                    ("tv".into(), TagState::Off),
                ],
                can_clear_tags: true,
                ..TorrentMenu::default()
            };
            let menu = build_torrent_menu(&m);
            let n = GetMenuItemCount(menu);
            let texts: Vec<String> = (0..n)
                .map(|i| {
                    let mut buf = [0u16; 128];
                    let len =
                        GetMenuStringW(menu, i as u32, buf.as_mut_ptr(), buf.len() as i32, MF_BYPOSITION);
                    String::from_utf16_lossy(&buf[..len.max(0) as usize])
                })
                .collect();
            let label = texts.iter().position(|t| t == tr!(MenuLabel)).expect("the Label submenu");
            assert_eq!(texts[label + 1], tr!(MenuTags), "Tags right after Label");
            let sub = GetSubMenu(menu, label as i32 + 1);
            assert!(!sub.is_null());
            let ids: Vec<u32> = (0..GetMenuItemCount(sub)).map(|i| GetMenuItemID(sub, i)).collect();
            assert_eq!(
                ids[..2],
                [cmd::TAG_NEW as u32, cmd::TAG_CLEAR as u32],
                "as Label: the commands first"
            );
            assert_ne!(GetMenuState(sub, 2, MF_BYPOSITION) & MF_SEPARATOR, 0, "then a separator");
            let want = [cmd::TAG_BASE, cmd::TAG_BASE + 1, cmd::TAG_BASE + 2].map(u32::from);
            assert_eq!(ids[3..], want);
            assert_eq!(state(menu, cmd::TAG_BASE), MF_CHECKED);
            assert_eq!(state(menu, cmd::TAG_BASE + 1), 0, "mixed: no mark");
            assert_eq!(state(menu, cmd::TAG_BASE + 2), 0);
            assert_eq!(item_text(menu, cmd::TAG_BASE + 1), "R&&B");
            assert_eq!(state(menu, cmd::TAG_CLEAR), 0);
            for id in [cmd::TAG_NEW, cmd::TAG_CLEAR] {
                let text = item_text(menu, id);
                assert!(crate::help::for_menu_text(&text).is_some(), "no help for {text:?}");
            }
            assert!(crate::help::for_menu_text(tr!(MenuTags)).is_some());
            DestroyMenu(menu);

            // no tag known, none on the selection
            let menu = build_torrent_menu(&TorrentMenu::default());
            let n = GetMenuItemCount(menu);
            let sub = (0..n)
                .map(|i| GetSubMenu(menu, i))
                .find(|&s| !s.is_null() && GetMenuItemID(s, 0) == cmd::TAG_NEW as u32)
                .expect("the Tags submenu");
            assert_eq!(GetMenuItemCount(sub), 2);
            assert_eq!(state(menu, cmd::TAG_CLEAR), MF_GRAYED);
            DestroyMenu(menu);

            // the sidebar's menu: Delete Tag only on a tag's row
            for on_tag in [true, false] {
                let menu = build_tag_menu(on_tag);
                assert_eq!(GetMenuItemID(menu, 0), cmd::TAG_NEW as u32);
                assert_eq!(GetMenuItemID(menu, 1), cmd::TAG_DELETE as u32);
                assert_eq!(state(menu, cmd::TAG_DELETE), grayed(!on_tag));
                let text = item_text(menu, cmd::TAG_DELETE);
                assert!(crate::help::for_menu_text(&text).is_some(), "no help for {text:?}");
                DestroyMenu(menu);
            }
        }
    }

    /// The menu's state for a selection: each tag's state, Remove All Tags while one has a tag;
    /// what the menu offered is kept for the command (D76).
    #[test]
    fn the_torrent_menu_reads_the_selections_tags() {
        let l = tagged_list();
        let id = TorrentId::from_raw;
        let states = tags::states(&l, &[id(1), id(2)]);
        assert_eq!(
            states,
            [
                ("Movies".to_owned(), TagState::Mixed),
                ("tv".to_owned(), TagState::On),
                ("unused".to_owned(), TagState::Off)
            ]
        );
        assert!(tags::any_tagged(&l, &[id(3), id(2)]));
        assert!(!tags::any_tagged(&l, &[id(3)]));
    }

    /// The tree's Tags group (D76): under Labels' rows one row per known tag, used or not, with
    /// its count (a torrent with two tags counts under each), and No Tag; the group's own row is
    /// its name alone, as Labels'.
    #[test]
    fn the_tree_shows_the_tags_with_their_counts() {
        let l = tagged_list();
        let rows = group_rows(&l);
        assert_eq!(
            rows,
            [
                Filter::Label("linux".into()),
                Filter::Tag("Movies".into()),
                Filter::Tag("tv".into()),
                Filter::Tag("unused".into())
            ]
        );
        let counts = TreeCounts::of(&l);
        let all = Filter::Category(Category::All);
        let text = |i: usize, f: &Filter| tree_text(&l, &counts, i, f);
        assert_eq!(text(0, &all), format!("{} (3)", Category::All.label()));
        assert_eq!(text(TREE_LABELS, &all), tr!(CatLabels));
        assert_eq!(text(TREE_LABELS + 1, &Filter::Label(String::new())), format!("{} (1)", tr!(CatNoLabel)));
        assert_eq!(text(TREE_TAGS, &all), tr!(CatTags));
        assert_eq!(text(TREE_TAGS + 1, &Filter::Tag(String::new())), format!("{} (1)", tr!(CatNoTag)));
        let texts: Vec<String> = rows.iter().enumerate().map(|(k, f)| text(TREE_FIXED + k, f)).collect();
        assert_eq!(texts, ["linux (2)", "Movies (1)", "tv (2)", "unused (0)"]);

        // the selection after the rows changed
        let mut items: Vec<Filter> = vec![all.clone(); TREE_FIXED];
        items[TREE_LABELS + 1] = Filter::Label(String::new());
        items[TREE_TAGS + 1] = Filter::Tag(String::new());
        items.extend(rows);
        let tv = Filter::Tag("tv".into());
        assert_eq!(tree_target(&items, Some(TREE_TAGS), &all), Some(TREE_TAGS), "Tags stays");
        assert_eq!(tree_target(&items, Some(TREE_FIXED + 1), &all), Some(0), "a deleted tag's row");
        assert_eq!(tree_target(&items, Some(TREE_FIXED + 3), &tv), Some(TREE_FIXED + 2), "moved down");
        assert_eq!(tree_target(&items, None, &Filter::Tag(String::new())), Some(TREE_TAGS + 1));
        assert_eq!(tree_target(&items, Some(TREE_FIXED), &Filter::Tag("gone".into())), None);
    }

    fn resize_window() -> TestWindow {
        unsafe {
            let icc = INITCOMMONCONTROLSEX {
                dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
                dwICC: ICC_WIN95_CLASSES
                    | ICC_BAR_CLASSES
                    | ICC_TAB_CLASSES
                    | ICC_LISTVIEW_CLASSES
                    | ICC_TREEVIEW_CLASSES,
            };
            InitCommonControlsEx(&icc);
            let instance = GetModuleHandleW(null());
            register_main_classes(instance, w!("RookparcelResizeTestWnd"));
            let hwnd = CreateWindowExW(
                WS_EX_NOACTIVATE,
                w!("RookparcelResizeTestWnd"),
                w!("Rookparcel resize test"),
                WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
                0,
                0,
                900,
                600,
                null_mut(),
                null_mut(),
                instance,
                null(),
            );
            assert!(!hwnd.is_null());
            let window = TestWindow(hwnd);
            let session = Session::start_mock(
                Settings::default(),
                MockConfig { initial_torrents: 2, active_fraction: 0.0, ..MockConfig::default() },
            );
            let mut prefs = Prefs::default();
            prefs.set_bool("ui.show_add_dialog", false);
            init(hwnd, session, prefs);
            // Windows keeps an update region only for a visible window.
            ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            layout(hwnd);
            window
        }
    }

    /// Read the window's client surface including its children (DCX_CACHE without
    /// DCX_CLIPCHILDREN), independent of where other tests have their windows.
    unsafe fn client_pixels(hwnd: HWND) -> (usize, Vec<u32>) {
        unsafe {
            let mut r: RECT = zeroed();
            GetClientRect(hwnd, &mut r);
            let (w, h) = (r.right, r.bottom);
            assert!(w > 0 && h > 0);
            let mut pixels = vec![0u32; (w * h) as usize];
            let dc = GetDCEx(hwnd, null_mut(), DCX_CACHE);
            assert!(!dc.is_null());
            let mem = CreateCompatibleDC(dc);
            let bmp = CreateCompatibleBitmap(dc, w, h);
            let old = SelectObject(mem, bmp);
            let copied = BitBlt(mem, 0, 0, w, h, dc, 0, 0, SRCCOPY);
            SelectObject(mem, old);
            let mut info: BITMAPINFO = zeroed();
            info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = w;
            info.bmiHeader.biHeight = -h;
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            let rows = GetDIBits(dc, bmp, 0, h as u32, pixels.as_mut_ptr().cast(), &mut info, DIB_RGB_COLORS);
            DeleteObject(bmp);
            DeleteDC(mem);
            ReleaseDC(hwnd, dc);
            assert_ne!(copied, 0);
            assert_eq!(rows, h);
            assert!(pixels.iter().any(|&p| p != pixels[0]), "blank capture");
            (w as usize, pixels)
        }
    }

    /// #29: a busy mouse queue can postpone WM_PAINT until the drag ends. Before
    /// pumping any messages, each step should already look like a full repaint at
    /// that size. This also catches pixels never invalidated at all (#15).
    #[test]
    fn resize_paints_each_step_before_the_next_mouse_move() {
        unsafe {
            let window = resize_window();
            let hwnd = window.0;
            let check = |page: Page, action: &str, step: i32| {
                let (w, before) = client_pixels(hwnd);
                let full = RDW_INVALIDATE | RDW_FRAME | RDW_ERASE | RDW_ALLCHILDREN | RDW_UPDATENOW;
                assert_ne!(RedrawWindow(hwnd, null(), null_mut(), full), 0);
                let (_, after) = client_pixels(hwnd);
                // The fourth byte of a 32-bit BI_RGB pixel is unused.
                if let Some(i) = before.iter().zip(after).position(|(a, b)| (a ^ b) & 0xffffff != 0) {
                    panic!("{page:?} {action} {step}: stale pixel at ({}, {})", i % w, i / w);
                }
            };
            let point = |x: i32, y: i32| ((y << 16) | x) as LPARAM;
            let dpi = GetDpiForWindow(hwnd);
            let lv = with_app(|a| a.lv).unwrap();
            // The report showed Pieces, the side panel hidden and a horizontal
            // scrollbar on the torrent list. Include long drags in a large window.
            let cases = Page::ALL.map(|page| (page, false));
            for (page, large) in cases.into_iter().chain([(Page::Files, true), (Page::Pieces, true)]) {
                let show_tree = !(large && page == Page::Pieces);
                let (w, h) = if large { (1600, 1000) } else { (900, 600) };
                let (w, h) = (scale(w, dpi), scale(h, dpi));
                let size = |step: i32| {
                    assert_ne!(
                        SetWindowPos(
                            hwnd,
                            null_mut(),
                            0,
                            0,
                            w + step,
                            h + step,
                            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE
                        ),
                        0
                    );
                };
                size(0);
                assert_ne!(send(lv, LVM_SETCOLUMNWIDTH, 0, (w + 200) as LPARAM), 0);
                with_app(|a| a.show_tree = show_tree);
                update_visibility(hwnd);
                select_page(page);
                RedrawWindow(hwnd, null(), null_mut(), RDW_UPDATENOW | RDW_ALLCHILDREN);
                for split in [Split::Details, Split::Tree] {
                    if split == Split::Tree && !show_tree {
                        continue;
                    }
                    let vertical = split == Split::Details;
                    let action = if vertical { "details" } else { "tree" };
                    let edge =
                        || with_app(|a| if vertical { a.split_details } else { a.split_tree }).unwrap();
                    let r = edge();
                    let (x, y) = (r.left + 1, r.top + 1);
                    send(hwnd, WM_LBUTTONDOWN, 0, point(x, y));
                    assert!(with_app(|a| a.drag == Some(split)).unwrap());
                    let steps = if large { [96, -72, 4, 0] } else { [4, 8, -8, 0] };
                    for step in steps {
                        let pos = if vertical { point(x, r.bottom + step) } else { point(r.left + step, y) };
                        send(hwnd, WM_MOUSEMOVE, 0, pos);
                        let moved = edge();
                        let delta = if vertical { moved.bottom - r.bottom } else { moved.left - r.left };
                        assert!(
                            (delta - step).abs() <= 2,
                            "{page:?} {action} moved by {delta}, expected {step}"
                        );
                        check(page, action, step);
                    }
                    send(hwnd, WM_LBUTTONUP, 0, point(x, y));
                }
                let delta = if large { 120 } else { 12 };
                for step in [delta, -delta, 0] {
                    size(step);
                    check(page, "window", step);
                }
            }
        }
    }

    /// Issue #15: the Tags row's + and a selected tag's delete button sit at the category list's
    /// right edge, painted by us; when the list gets wider or narrower, their column is painted
    /// again at the old edge and the new, so no copy of a button stays behind.
    #[test]
    fn the_tree_buttons_leave_no_trail_when_the_panel_is_resized() {
        use windows_sys::Win32::Graphics::Gdi::{
            CreateRectRgn, DeleteObject, GetUpdateRgn, PtInRegion, ValidateRect,
        };
        let covers = |rgn, r: RECT| unsafe {
            PtInRegion(rgn, r.left, r.top) != 0 && PtInRegion(rgn, r.right - 1, r.bottom - 1) != 0
        };
        let column = tree_button_column(300, 420, 20, 500);
        assert_eq!((column.left, column.right, column.bottom), (260, 420, 500), "both edges, a button wide");
        assert_eq!(tree_button_column(420, 300, 20, 500).left, 260, "narrower: the same column");
        assert_eq!(tree_button_column(10, 200, 20, 500).left, 0, "not left of the list");
        unsafe {
            let window = resize_window();
            change_tags(|a| {
                tags::create(&mut a.list, &mut a.prefs, "tv").unwrap();
            });
            let tree = with_app(|a| a.tree).unwrap();
            ShowWindow(tree, SW_SHOWNA);
            let root = with_app(|a| a.tree_items[TREE_TAGS].0).unwrap();
            let tv = with_app(|a| {
                a.tree_items.iter().find(|(_, f)| *f == Filter::Tag("tv".into())).map(|(h, _)| *h)
            })
            .flatten()
            .unwrap();
            send(tree, TVM_SELECTITEM, TVGN_CARET as usize, tv);
            // the buttons' places before and after the width changes by `dw`, and which of them
            // the next paint covers
            let resize = |dw: i32| {
                let mut wr: RECT = zeroed();
                GetWindowRect(tree, &mut wr);
                ValidateRect(tree, null());
                let before = [tree_button_rect(tree, root).unwrap(), tree_button_rect(tree, tv).unwrap()];
                SetWindowPos(
                    tree,
                    null_mut(),
                    0,
                    0,
                    wr.right - wr.left + dw,
                    wr.bottom - wr.top,
                    SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
                let after = [tree_button_rect(tree, root).unwrap(), tree_button_rect(tree, tv).unwrap()];
                let rgn = CreateRectRgn(0, 0, 0, 0);
                GetUpdateRgn(tree, rgn, 0);
                let covered = (before.map(|r| covers(rgn, r)), after.map(|r| covers(rgn, r)));
                DeleteObject(rgn);
                (before, after, covered)
            };
            let wider = resize(120);
            let narrower = resize(-120);
            drop(window);

            assert_eq!(wider.1[0].left - wider.0[0].left, 120, "the + moved with the edge");
            assert_eq!(wider.2, ([true, true], [true, true]), "wider: the old buttons and the new painted");
            assert_eq!(narrower.2.1, [true, true], "narrower: the buttons at the new edge painted");
        }
    }

    /// What the header's and the tree's right-click menus held, without a right-click: Options >
    /// Columns (the header's column menu, filled as it opens; its items show and hide columns),
    /// the Tags group's New Tag button and the selected tag's Delete Tag button, whose click is
    /// posted to the window and neither selects nor drags.
    #[test]
    fn columns_and_tags_need_no_right_click() {
        unsafe {
            let icc = INITCOMMONCONTROLSEX {
                dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
                dwICC: ICC_WIN95_CLASSES
                    | ICC_BAR_CLASSES
                    | ICC_TAB_CLASSES
                    | ICC_LISTVIEW_CLASSES
                    | ICC_TREEVIEW_CLASSES,
            };
            InitCommonControlsEx(&icc);
            let instance = GetModuleHandleW(null());
            register_main_classes(instance, w!("RookparcelNoRightClickTestWnd"));
            let hwnd = CreateWindowExW(
                0,
                w!("RookparcelNoRightClickTestWnd"),
                w!("Rookparcel no right-click test"),
                WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
                0,
                0,
                900,
                600,
                null_mut(),
                null_mut(),
                instance,
                null(),
            );
            assert!(!hwnd.is_null());
            let window = TestWindow(hwnd);
            SetMenu(hwnd, main_menu());
            let session = Session::start_mock(
                Settings::default(),
                MockConfig { initial_torrents: 2, active_fraction: 0.0, ..MockConfig::default() },
            );
            let mut prefs = Prefs::default();
            prefs.set_bool("ui.show_add_dialog", false);
            init(hwnd, session, prefs);
            layout(hwnd);

            // Options > Columns
            let options = GetSubMenu(GetMenu(hwnd), 1);
            let columns = COLUMNS_MENU.with(|m| m.get());
            let position = (0..GetMenuItemCount(options)).find(|&i| GetSubMenu(options, i) == columns);
            let mut title = [0u16; 64];
            let n = GetMenuStringW(options, position.unwrap() as u32, title.as_mut_ptr(), 64, MF_BYPOSITION);
            let title = String::from_utf16_lossy(&title[..n as usize]);
            SendMessageW(hwnd, WM_INITMENUPOPUP, columns as WPARAM, 0);
            let count = GetMenuItemCount(columns);
            let state =
                |idx: usize| GetMenuState(columns, cmd::COLUMN_BASE as u32 + idx as u32, MF_BYCOMMAND);
            let name = Column::ALL.iter().position(|&c| c == Column::Name).unwrap();
            let name_state = state(name);
            let size = Column::ALL.iter().position(|&c| c == Column::Size).unwrap();
            let shown = |c: Column| with_app(|a| a.columns.iter().any(|&(d, w)| d == c && w > 0)).unwrap();
            let size_before = (shown(Column::Size), state(size) & MF_CHECKED != 0);
            on_command(hwnd, cmd::COLUMN_BASE + size as u16);
            let size_toggled = shown(Column::Size);
            SendMessageW(hwnd, WM_INITMENUPOPUP, columns as WPARAM, 0);
            let size_checked_after = state(size) & MF_CHECKED != 0;
            on_command(hwnd, cmd::COLUMN_BASE + size as u16);
            let size_back = shown(Column::Size);

            // the Tags group's buttons
            change_tags(|a| {
                tags::create(&mut a.list, &mut a.prefs, "tv").unwrap();
            });
            let tree = with_app(|a| a.tree).unwrap();
            ShowWindow(tree, SW_SHOWNA);
            let item = |f: &Filter| {
                with_app(|a| a.tree_items.iter().find(|(_, g)| g == f).map(|(h, _)| *h)).flatten()
            };
            let root = with_app(|a| a.tree_items[TREE_TAGS].0).unwrap();
            let tv = item(&Filter::Tag("tv".into())).unwrap();
            let no_tag = item(&Filter::Tag(String::new())).unwrap();
            let root_button = tree_button(tree, root);
            let unselected = tree_button(tree, tv);
            send(tree, TVM_SELECTITEM, TVGN_CARET as usize, tv);
            let selected = (tree_button(tree, tv), selected_tree_tag());
            // the buttons' tooltip goes onto the delete button under the pointer, and off it
            let lparam_of = |x: i32, y: i32| ((y as u16 as usize) << 16 | x as u16 as usize) as LPARAM;
            let tool = || {
                use windows_sys::Win32::UI::Controls::{TTM_GETTOOLINFOW, TTTOOLINFOW};
                let mut text = [0u16; 128];
                let mut ti: TTTOOLINFOW = zeroed();
                ti.cbSize = size_of::<TTTOOLINFOW>() as u32;
                ti.hwnd = tree;
                ti.uId = 1;
                ti.lpszText = text.as_mut_ptr();
                SendMessageW(TREE_TIP.with(|t| t.get().0), TTM_GETTOOLINFOW, 0, &mut ti as *mut _ as LPARAM);
                let n = text.iter().position(|&c| c == 0).unwrap_or(0);
                (String::from_utf16_lossy(&text[..n]), ti.rect)
            };
            let delete_rect = tree_button_rect(tree, tv).unwrap();
            let (cx, cy) =
                ((delete_rect.left + delete_rect.right) / 2, (delete_rect.top + delete_rect.bottom) / 2);
            SendMessageW(tree, WM_MOUSEMOVE, 0, lparam_of(cx, cy));
            let on_delete = tool();
            SendMessageW(
                tree,
                WM_MOUSEMOVE,
                0,
                lparam_of(cx - 3 * (delete_rect.right - delete_rect.left), cy),
            );
            let off_delete = tool();
            send(tree, TVM_SELECTITEM, TVGN_CARET as usize, no_tag);
            let on_no_tag = (tree_button(tree, no_tag), selected_tree_tag());
            // a click on the + posts New Tag and leaves the selection where it was
            let mut msg: MSG = zeroed();
            while PeekMessageW(&mut msg, hwnd, WM_COMMAND, WM_COMMAND, PM_REMOVE) != 0 {}
            let r = tree_button_rect(tree, root);
            if let Some(r) = r {
                let at = ((((r.top + r.bottom) / 2) as u16 as usize) << 16
                    | ((r.left + r.right) / 2) as u16 as usize) as LPARAM;
                SendMessageW(tree, WM_LBUTTONDOWN, 0x0001, at);
                SendMessageW(tree, WM_LBUTTONUP, 0, at);
            }
            let posted = PeekMessageW(&mut msg, hwnd, WM_COMMAND, WM_COMMAND, PM_REMOVE) != 0;
            let posted_cmd = msg.wParam as u16;
            let caret = send(tree, TVM_GETNEXTITEM, TVGN_CARET as usize, 0) as HTREEITEM;
            // the list's headers have their tooltip: a tool on the header window, in one of
            // this thread's tooltip windows
            let header = send(with_app(|a| a.lv).unwrap(), LVM_GETHEADER, 0, 0) as HWND;
            let header_tip = {
                use windows_sys::Win32::UI::Controls::{TTF_IDISHWND, TTM_GETTOOLINFOW, TTTOOLINFOW};
                use windows_sys::Win32::UI::WindowsAndMessaging::{EnumThreadWindows, GetClassNameW};
                let mut tips: Vec<HWND> = Vec::new();
                unsafe extern "system" fn each(h: HWND, out: LPARAM) -> i32 {
                    let mut class = [0u16; 32];
                    let n = unsafe { GetClassNameW(h, class.as_mut_ptr(), 32) };
                    if String::from_utf16_lossy(&class[..n as usize]).eq_ignore_ascii_case("tooltips_class32")
                    {
                        unsafe { (*(out as *mut Vec<HWND>)).push(h) };
                    }
                    1
                }
                EnumThreadWindows(
                    windows_sys::Win32::System::Threading::GetCurrentThreadId(),
                    Some(each),
                    &mut tips as *mut Vec<HWND> as LPARAM,
                );
                tips.iter().find_map(|&t| {
                    let mut text = [0u16; 128];
                    let mut ti: TTTOOLINFOW = zeroed();
                    ti.cbSize = size_of::<TTTOOLINFOW>() as u32;
                    ti.uFlags = TTF_IDISHWND;
                    ti.hwnd = hwnd;
                    ti.uId = header as usize;
                    ti.lpszText = text.as_mut_ptr();
                    (SendMessageW(t, TTM_GETTOOLINFOW, 0, &mut ti as *mut _ as LPARAM) != 0).then(|| {
                        let n = text.iter().position(|&c| c == 0).unwrap_or(0);
                        String::from_utf16_lossy(&text[..n])
                    })
                })
            };
            drop(window);

            assert_eq!(title, tr!(MenuColumns));
            assert_eq!(count, Column::ALL.len() as i32);
            assert_ne!(name_state & MF_GRAYED, 0, "Name stays");
            assert_eq!(size_before, (true, true));
            assert!(!size_toggled, "hidden");
            assert!(!size_checked_after);
            assert!(size_back, "shown again");
            assert_eq!(root_button, Some(TreeButton::NewTag));
            assert_eq!(unselected, None, "a tag's button only on the selected row");
            assert_eq!(selected, (Some(TreeButton::DeleteTag), Some("tv".to_owned())));
            assert_eq!(on_no_tag, (None, None));
            assert_eq!(on_delete.0, lang::plain(tr!(MenuDeleteTag)), "the menu's text, no mnemonic");
            let r1 = on_delete.1;
            assert_eq!(
                (r1.left, r1.top, r1.right, r1.bottom),
                (delete_rect.left, delete_rect.top, delete_rect.right, delete_rect.bottom)
            );
            let r0 = off_delete.1;
            assert!(r0.right <= r0.left || r0.bottom <= r0.top, "off a button, the tool covers nothing");
            assert!(r.is_some(), "the button has a place");
            assert!(posted && posted_cmd == cmd::TREE_TAG_NEW, "New Tag posted");
            assert_eq!(caret, no_tag, "the click selected nothing");
            assert_eq!(header_tip.as_deref(), Some(tr!(HeaderTip)), "the headers' tooltip");
        }
    }

    /// The Tags column (D76): its cell the torrent's tags in order, in the header's menu as the
    /// last column, off until picked.
    /// Issue #4: a right-click on the torrent list's header arrives with the list view as its
    /// target; the point decides between the column menu and the torrent menu.
    #[test]
    fn a_right_click_on_the_header_is_the_header_s() {
        let (lv, header, other) = (10usize as HWND, 11usize as HWND, 12usize as HWND);
        let r = RECT { left: 100, top: 200, right: 900, bottom: 224 };
        let at = |x: i32, y: i32| ((y as u16 as usize) << 16 | x as u16 as usize) as LPARAM;
        assert!(context_on_header(lv, lv, header, Some(r), at(150, 210)), "list view, point on the header");
        assert!(context_on_header(lv, lv, header, Some(r), at(100, 200)), "its top left corner");
        assert!(!context_on_header(lv, lv, header, Some(r), at(150, 224)), "the first row, just below");
        assert!(!context_on_header(lv, lv, header, Some(r), at(900, 210)), "right of it");
        assert!(!context_on_header(lv, lv, header, Some(r), -1), "Shift+F10 is the torrent menu");
        assert!(context_on_header(header, lv, header, Some(r), -1), "the header itself");
        assert!(!context_on_header(other, lv, header, Some(r), at(150, 210)), "another window");
        assert!(!context_on_header(lv, lv, header, None, at(150, 210)), "no header shown");
        let left = RECT { left: -1900, top: -50, right: -1000, bottom: -26 };
        assert!(
            context_on_header(lv, lv, header, Some(left), at(-1500, -40)),
            "a monitor left of the main one"
        );
    }

    #[test]
    fn the_tags_column() {
        let l = tagged_list();
        let id = TorrentId::from_raw;
        let cell = |raw| Column::Tags.text(l.get(id(raw)).unwrap(), l.extra(id(raw)));
        assert_eq!((cell(1), cell(2), cell(3)), ("Movies, tv".to_owned(), "tv".to_owned(), String::new()));
        unsafe {
            let cols = Prefs::default().columns();
            let menu = build_column_menu(&cols);
            let pos = |c| Column::ALL.iter().position(|&x| x == c).unwrap();
            let tags = cmd::COLUMN_BASE + pos(Column::Tags) as u16;
            let seeding = cmd::COLUMN_BASE + pos(Column::SeedingTime) as u16;
            assert_eq!(GetMenuItemCount(menu) as usize, Column::ALL.len());
            assert_eq!(GetMenuItemID(menu, pos(Column::Tags) as i32), tags as u32);
            assert_eq!(item_text(menu, tags), tr!(ColTags));
            assert_eq!(GetMenuItemID(menu, pos(Column::SeedingTime) as i32), seeding as u32);
            let selected = cmd::COLUMN_BASE + pos(Column::SelectedSize) as u16;
            assert_eq!(GetMenuItemID(menu, pos(Column::SelectedSize) as i32), selected as u32);
            assert_eq!(item_text(menu, selected), tr!(ColSelectedSize));
            assert_eq!(item_text(menu, seeding), tr!(ColSeedingTime));
            for id in [tags, seeding, selected] {
                assert_eq!(GetMenuState(menu, id as u32, MF_BYCOMMAND) & MF_CHECKED, 0, "off by default");
            }
            DestroyMenu(menu);
            let shown: Vec<(Column, i32)> = cols
                .iter()
                .map(|&(c, w)| {
                    if matches!(c, Column::Tags | Column::SeedingTime | Column::SelectedSize) {
                        (c, w.abs())
                    } else {
                        (c, w)
                    }
                })
                .collect();
            let menu = build_column_menu(&shown);
            for id in [tags, seeding, selected] {
                assert_eq!(GetMenuState(menu, id as u32, MF_BYCOMMAND) & MF_CHECKED, MF_CHECKED);
            }
            DestroyMenu(menu);
        }
    }

    /// What a browser changed through the hosted Web UI reaches the list: a torrent's tags and
    /// the known tags (D76) beside its label and pause mark; a torrent not seen yet waits for its
    /// first sight.
    #[test]
    fn the_hosted_web_ui_changes_tags() {
        let mut l = tagged_list();
        let id = TorrentId::from_raw;
        let key =
            |raw: u64| rookparcel_core::InfoHashes::v1(rookparcel_core::Sha1Hash([raw as u8; 20])).key_hex();
        let keys: HashMap<String, TorrentId> = (1..=3).map(|raw| (key(raw), id(raw))).collect();
        apply_web_change(&mut l, &keys, &tags::torrent_key(&key(3)), Some("new,tv"));
        assert_eq!(l.tags_of(id(3)), ["new", "tv"]);
        assert!(l.tags().iter().any(|t| t == "new"), "made known");
        apply_web_change(&mut l, &keys, &tags::torrent_key(&key(1)), None);
        assert!(l.tags_of(id(1)).is_empty());
        apply_web_change(&mut l, &keys, tags::KNOWN_KEY, Some("a,new,tv"));
        assert_eq!(l.tags(), ["a", "new", "tv"]);
        apply_web_change(&mut l, &keys, &tags::torrent_key("ffff"), Some("later"));
        assert!(!l.tags().iter().any(|t| t == "later"), "not seen yet");
        apply_web_change(&mut l, &keys, &format!("torrent.{}.label", key(3)), Some("films"));
        apply_web_change(&mut l, &keys, &format!("torrent.{}.paused", key(3)), Some("1"));
        assert_eq!(l.extra(id(3)).label, "films");
        assert!(l.extra(id(3)).user_paused);
        apply_web_change(&mut l, &keys, "ui.something", Some("x"));
    }

    /// D116: When This Download Completes in Advanced, marked and greyed as the selection says.
    #[test]
    fn the_torrent_menu_when_done_submenu() {
        unsafe {
            let state = |menu: HMENU, i: u16| {
                GetMenuState(menu, (cmd::WHEN_DONE_BASE + i) as u32, MF_BYCOMMAND) & (MF_CHECKED | MF_GRAYED)
            };
            let marks = |menu: HMENU| -> Vec<u16> {
                (0..cmd::WHEN_DONE_COUNT).filter(|&i| state(menu, i) & MF_CHECKED != 0).collect()
            };
            let m = TorrentMenu { can_shutdown: true, ..TorrentMenu::default() };
            let menu = build_torrent_menu(&m);
            assert_eq!(marks(menu), [0], "Disabled");
            assert_eq!((state(menu, 0), state(menu, 1), state(menu, 4)), (MF_CHECKED, 0, 0));
            DestroyMenu(menu);
            let m = TorrentMenu { shutdown: Some(AutoAction::ShutDown), ..m };
            let menu = build_torrent_menu(&m);
            assert_eq!(marks(menu), [4]);
            DestroyMenu(menu);
            let menu = build_torrent_menu(&TorrentMenu::default());
            assert!((0..cmd::WHEN_DONE_COUNT).all(|i| state(menu, i) & MF_GRAYED != 0));
            DestroyMenu(menu);
        }
    }

    /// D116: the chosen torrent's item joins Options > Auto Shutdown with the radio mark, once,
    /// and goes with its separator.
    #[test]
    fn the_auto_shutdown_submenu_shows_the_chosen_torrent() {
        unsafe {
            let bar = main_menu();
            let auto = AUTO_MENU.with(|m| m.get());
            let before = GetMenuItemCount(auto);
            let there = || GetMenuState(auto, cmd::AUTO_SHUTDOWN_TORRENT as u32, MF_BYCOMMAND);
            let mode = AutoMode::new(AutoAction::Quit, auto_shutdown::When::Torrent(TorrentId::from_raw(1)));
            for _ in 0..2 {
                show_torrent_shutdown(auto, Some("Quit when done: R&B"));
                check_auto_shutdown(auto, Some(mode));
                assert_eq!(GetMenuItemCount(auto), before + 2);
                assert_ne!(there() & MF_CHECKED, 0);
                let disabled = GetMenuState(auto, cmd::AUTO_SHUTDOWN_BASE as u32, MF_BYCOMMAND);
                assert_eq!(disabled & MF_CHECKED, 0);
            }
            show_torrent_shutdown(auto, None);
            assert_eq!((GetMenuItemCount(auto), there()), (before, u32::MAX));
            DestroyMenu(bar);
        }
    }

    #[test]
    fn the_auto_shutdown_submenu_carries_one_radio_mark() {
        unsafe {
            let bar = main_menu();
            let id = |i: usize| (cmd::AUTO_SHUTDOWN_BASE + i as u16) as u32;
            let checked = |i: usize| GetMenuState(bar, id(i), MF_BYCOMMAND) & MF_CHECKED != 0;
            for i in 0..AutoMode::MENU.len() {
                assert_ne!(GetMenuState(bar, id(i), MF_BYCOMMAND), u32::MAX, "item {i} is in the menu");
            }
            for pick in [7, 1, 0] {
                check_auto_shutdown(bar, AutoMode::MENU[pick]);
                let marks: Vec<usize> = (0..AutoMode::MENU.len()).filter(|&i| checked(i)).collect();
                assert_eq!(marks, [pick]);
                let mut mii: MENUITEMINFOW = zeroed();
                mii.cbSize = size_of::<MENUITEMINFOW>() as u32;
                mii.fMask = MIIM_FTYPE;
                GetMenuItemInfoW(bar, id(pick), 0, &mut mii);
                assert_ne!(mii.fType & MFT_RADIOCHECK, 0, "a radio mark, not a check mark");
            }
            DestroyMenu(bar);
        }
    }
}
