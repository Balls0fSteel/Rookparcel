//! The menus (docs/MACOS_GUI.md "Menus and shortcuts"): the main menu bar, the Dock menu, the
//! status item's menu and the Torrent menu, which is also the list's context menu.
//!
//! The trees are plain data ([`tree`], [`dock`], [`status_item`], [`torrent`], and
//! [`locked_tree`], the menu bar while the windows are locked, D69), built and tested on every
//! system; [`build_main`] and [`build`] turn them into `NSMenu`s on macOS. Our items run
//! a [`Command`] through `RPTarget`; AppKit's own (Hide, Minimize, Cut, Full Screen, ...) send
//! their standard action to the first responder (nil target), so they work wherever the focus
//! is: Edit's items in the search field, Minimize on any window. The lists that change (File >
//! Profiles, Torrent > Label, Torrent > Tags, View > Columns) are rebuilt each time they open
//! ([`needs_update`]).

use std::ffi::CStr;

use rookparcel_frontend::actions::{LIMITS, limit_text};
use rookparcel_frontend::auto_shutdown::{Action, Mode};
use rookparcel_frontend::tr;

use crate::commands::{CURRENT_LIMIT, Command};
use crate::ui::text;

/// A key equivalent: the key (lower case, or a special character) and its modifiers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Key {
    pub key: &'static str,
    pub shift: bool,
    pub option: bool,
    pub control: bool,
}

/// ⌘ and a key.
const fn cmd(key: &'static str) -> Option<Key> {
    Some(Key { key, shift: false, option: false, control: false })
}

const fn shift_cmd(key: &'static str) -> Option<Key> {
    Some(Key { key, shift: true, option: false, control: false })
}

const fn option_cmd(key: &'static str) -> Option<Key> {
    Some(Key { key, shift: false, option: true, control: false })
}

const fn control_cmd(key: &'static str) -> Option<Key> {
    Some(Key { key, shift: false, option: false, control: true })
}

/// The ⌫ key as a key equivalent (`NSBackspaceCharacter`).
pub const BACKSPACE: &str = "\u{8}";

/// What a submenu is to AppKit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Plain,
    Backup,
    AutoShutdown,
    Advanced,
    Bandwidth,
    Download,
    Upload,
    Priority,
    /// The application menu (its title is the bundle's name, whatever is set).
    App,
    /// Services ▸: AppKit fills it.
    Services,
    /// Window: AppKit lists the windows in it.
    Window,
    /// Help: AppKit adds its search field.
    Help,
    /// File > Profiles: rebuilt when it opens.
    Profiles,
    /// Torrent > Label: rebuilt when it opens.
    Labels,
    /// Torrent > Tags (D76): rebuilt when it opens.
    Tags,
    /// View > Columns: filled when it opens with the torrent list header's own menu items
    /// (`RPTableSource::fill_column_menu`), so both offer the same columns, checked alike.
    Columns,
    /// The sidebar's context menu, filled for the row clicked: the Feeds rows' (slice H, `rss`)
    /// and the Tags rows' (D76, `sidebar`).
    Sidebar,
}

impl Role {
    fn symbol(self) -> Option<&'static str> {
        Some(match self {
            Self::Backup => "arrow.up.arrow.down",
            Self::AutoShutdown => "power",
            Self::Advanced => "slider.horizontal.3",
            Self::Bandwidth => "speedometer",
            Self::Download => "arrow.down",
            Self::Upload => "arrow.up",
            Self::Priority => "flag",
            Self::Profiles => "person.2",
            Self::Labels => "tag",
            Self::Tags => "tag.fill",
            Self::Columns => "tablecells",
            Self::Plain | Self::App | Self::Services | Self::Window | Self::Help | Self::Sidebar => {
                return None;
            }
        })
    }
}

/// A menu item.
#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    /// Runs a command.
    Cmd {
        cmd: Command,
        title: String,
        key: Option<Key>,
    },
    /// AppKit's standard action, sent to the first responder.
    Sys {
        action: &'static CStr,
        title: String,
        key: Option<Key>,
    },
    Sub {
        title: String,
        items: Vec<Item>,
        role: Role,
    },
    Sep,
}

fn c(cmd: Command, title: &str, key: Option<Key>) -> Item {
    Item::Cmd { cmd, title: text(title), key }
}

fn sys(action: &'static CStr, title: &str, key: Option<Key>) -> Item {
    Item::Sys { action, title: text(title), key }
}

fn sub(title: &str, items: Vec<Item>, role: Role) -> Item {
    Item::Sub { title: text(title), items, role }
}

/// The main menu bar: the application menu, File, Edit, View, Torrent, Options, Window, Help.
pub fn tree() -> Vec<Item> {
    use Command::*;
    let app = vec![
        c(About, tr!(MenuAbout), None),
        c(CheckUpdates, tr!(MenuCheckUpdates), None),
        Item::Sep,
        c(Preferences, tr!(MenuPreferences), cmd(",")),
        c(SetupGuide, tr!(MenuSetupGuide), cmd("g")),
        Item::Sep,
        sub(tr!(MacServices), Vec::new(), Role::Services),
        Item::Sep,
        sys(c"hide:", tr!(MenuHide), cmd("h")),
        sys(c"hideOtherApplications:", tr!(MacHideOthers), option_cmd("h")),
        sys(c"unhideAllApplications:", tr!(MacShowAll), None),
        Item::Sep,
        c(Quit, tr!(MacQuit), cmd("q")),
    ];
    let file = vec![
        c(AddTorrent, tr!(MenuAddTorrent), cmd("o")),
        c(AddUrl, tr!(MenuAddUrl), cmd("u")),
        c(CreateTorrent, tr!(MenuCreate), cmd("n")),
        Item::Sep,
        // D109: the backups, then the two client imports
        sub(tr!(MenuBackup), backup_items(), Role::Backup),
        Item::Sep,
        sub(tr!(MenuProfiles), profiles(&[]), Role::Profiles),
        c(ConnectRemote, tr!(MenuConnectRemote), None),
        Item::Sep,
        // D69: just above Close Window
        c(Lock, tr!(MenuLock), cmd("l")),
        sys(c"performClose:", tr!(MacCloseWindow), cmd("w")),
    ];
    let mut edit = edit_items();
    edit.extend([Item::Sep, c(Find, tr!(MacFind), cmd("f"))]);
    let view = vec![
        c(ToggleToolbar, tr!(MenuShowToolbar), option_cmd("t")),
        sys(c"runToolbarCustomizationPalette:", tr!(MacCustomizeToolbar), None),
        Item::Sep,
        c(ToggleSidebar, tr!(MacShowSidebar), control_cmd("s")),
        c(ToggleDetails, tr!(MenuShowDetails), None),
        c(ToggleStatusBar, tr!(MenuShowStatus), None),
        Item::Sep,
        sub(tr!(MenuColumns), Vec::new(), Role::Columns),
        Item::Sep,
        sys(c"toggleFullScreen:", tr!(MacEnterFullScreen), control_cmd("f")),
    ];
    // (D71: the lock's PIN is in Preferences > Advanced > UI Lock, no Lock PIN submenu here)
    let options = vec![
        c(Rss, tr!(MenuRss), None),
        Item::Sep,
        sub(tr!(MenuAutoShutdown), auto_shutdown(), Role::AutoShutdown),
    ];
    let window = vec![
        sys(c"performMiniaturize:", tr!(MacMinimize), cmd("m")),
        sys(c"performZoom:", tr!(MacZoom), None),
        Item::Sep,
        sys(c"arrangeInFront:", tr!(MacBringAllToFront), None),
    ];
    let help = vec![
        c(Website, tr!(MenuWebsite), None),
        c(Statistics, tr!(MenuStatistics), None),
        c(WhatsNew, tr!(MenuWhatsNew), None),
        c(Donate, tr!(MenuDonate), None),
        Item::Sep,
        c(Notices, tr!(MenuNotices), None),
    ];
    vec![
        sub("Rookparcel", app, Role::App),
        sub(tr!(MenuFile), file, Role::Plain),
        sub(tr!(MacMenuEdit), edit, Role::Plain),
        sub(tr!(MacMenuView), view, Role::Plain),
        sub(tr!(MacMenuTorrent), torrent(&[], &[], true, true), Role::Plain),
        sub(tr!(MenuOptions), options, Role::Plain),
        sub(tr!(MacMenuWindow), window, Role::Window),
        sub(tr!(MenuHelp), help, Role::Help),
    ]
}

/// File > Export/Import (D109): Export Backup, Import Backup, then the imports from other clients.
fn backup_items() -> Vec<Item> {
    use Command::*;
    vec![
        c(ExportBackup, tr!(MenuExportBackup), None),
        c(ImportBackup, tr!(MenuImportBackup), None),
        Item::Sep,
        c(ImportQbt, tr!(MenuImportQbt), None),
        c(ImportUt, tr!(MenuImportUt), None),
    ]
}

/// The Edit menu's standard items (AppKit's own actions), without Find.
fn edit_items() -> Vec<Item> {
    vec![
        sys(c"undo:", tr!(MacUndo), cmd("z")),
        sys(c"redo:", tr!(MacRedo), shift_cmd("z")),
        Item::Sep,
        sys(c"cut:", tr!(MacCut), cmd("x")),
        sys(c"copy:", tr!(MacCopy), cmd("c")),
        sys(c"paste:", tr!(MacPaste), cmd("v")),
        sys(c"delete:", tr!(MacDelete), None),
        sys(c"selectAll:", tr!(MenuSelectAll), cmd("a")),
    ]
}

/// The menu bar while the windows are locked (D69): the application menu with only Show
/// Rookparcel (which asks for the PIN), Hide and Quit, and Edit, so ⌘V and ⌘A work in the PIN
/// box.
pub fn locked_tree() -> Vec<Item> {
    let app = vec![
        c(Command::ToggleWindow, tr!(MenuShow), None),
        Item::Sep,
        sys(c"hide:", tr!(MenuHide), cmd("h")),
        Item::Sep,
        c(Command::Quit, tr!(MacQuit), cmd("q")),
    ];
    vec![sub("Rookparcel", app, Role::App), sub(tr!(MacMenuEdit), edit_items(), Role::Plain)]
}

/// The Torrent menu, and the list's context menu (`shortcuts` off: a context menu shows none).
/// `labels` are the label submenu's names, `tags` the tags submenu's. `why`: Why Suspicious?
/// (D93) at the top, in its own group (the menu bar's always, greyed but for one held or marked
/// torrent; the context menu's only for one).
pub fn torrent(labels: &[String], tags: &[String], shortcuts: bool, why: bool) -> Vec<Item> {
    use Command::*;
    let k = |key: Option<Key>| if shortcuts { key } else { None };
    let limits = |make: fn(u16) -> Command| -> Vec<Item> {
        LIMITS.iter().enumerate().map(|(i, &kib)| c(make(i as u16), &limit_text(kib), None)).collect()
    };
    let mut items = Vec::new();
    if why {
        items.extend([c(WhySuspicious, tr!(MenuWhySuspicious), None), Item::Sep]);
    }
    items.extend([
        c(OpenFolder, tr!(MenuOpenFolder), None),
        Item::Sep,
        c(ForceStart, tr!(MenuForceStart), None),
        c(Start, tr!(MenuStart), k(cmd("s"))),
        c(Pause, tr!(MenuPause), k(shift_cmd("p"))),
        c(Stop, tr!(MenuStop), k(cmd("t"))),
        Item::Sep,
        c(QueueUp, tr!(MenuQueueUp), None),
        c(QueueDown, tr!(MenuQueueDown), None),
        c(QueueTop, tr!(MenuQueueTop), None),
        c(QueueBottom, tr!(MenuQueueBottom), None),
        Item::Sep,
        c(Remove, tr!(MenuRemove), k(cmd(BACKSPACE))),
        c(RemoveAndDelete, tr!(MenuRemoveAndDelete), k(option_cmd(BACKSPACE))),
        Item::Sep,
        c(Recheck, tr!(MenuRecheck), None),
        c(UpdateTracker, tr!(MenuUpdateTracker), None),
        Item::Sep,
        c(CopyMagnet, tr!(MenuCopyMagnet), None),
        c(ExportTorrent, tr!(MenuExportTorrent), None),
        Item::Sep,
        sub(
            tr!(MenuAdvanced),
            vec![
                c(SetLocation, tr!(MenuSetLocation), None),
                c(InitialSeeding, tr!(MenuInitialSeeding), None),
                c(Sequential, tr!(MenuSequential), None),
                c(FirstLast, tr!(MenuFirstLast), None),
                sub(tr!(MenuWhenDone), when_done(), Role::AutoShutdown),
            ],
            Role::Advanced,
        ),
        sub(
            tr!(MenuBandwidth),
            vec![
                sub(tr!(MenuSetDownLimit), limits(DownLimit), Role::Download),
                sub(tr!(MenuSetUpLimit), limits(UpLimit), Role::Upload),
            ],
            Role::Bandwidth,
        ),
        sub(tr!(MenuLabel), label_items(labels), Role::Labels),
        sub(tr!(MenuTags), tag_items(tags), Role::Tags),
        Item::Sep,
        c(Properties, tr!(MenuProperties), k(cmd("i"))),
    ]);
    items
}

thread_local! {
    /// The labels and the tags the Label and Tags items were last built from ([`label_items`],
    /// [`tag_items`]): `Command::Label(i)` and `Command::Tag(i)` name the `i`-th of these, not
    /// of the lists as they are when the item is validated or picked, which a tag or label
    /// learned while the menu is open would shift onto a neighbour (M1; Win32's `menu_tags`).
    static BUILT: std::cell::RefCell<(Vec<String>, Vec<String>)> = std::cell::RefCell::default();
}

/// The label `Command::Label(i)` stands for in the menu last built.
pub fn built_label(i: u16) -> Option<String> {
    BUILT.with(|b| b.borrow().0.get(usize::from(i)).cloned())
}

/// The tag `Command::Tag(i)` stands for in the menu last built.
pub fn built_tag(i: u16) -> Option<String> {
    BUILT.with(|b| b.borrow().1.get(usize::from(i)).cloned())
}

/// Torrent > Label's items: New Label, Remove Label, then the labels.
pub fn label_items(labels: &[String]) -> Vec<Item> {
    BUILT.with(|b| b.borrow_mut().0 = labels.to_vec());
    let mut items = vec![
        c(Command::NewLabel, tr!(MenuNewLabel), None),
        c(Command::RemoveLabel, tr!(MenuRemoveLabel), None),
    ];
    if !labels.is_empty() {
        items.push(Item::Sep);
    }
    // a label is the user's text, shown as it is (no `&` handling)
    items.extend(labels.iter().enumerate().map(|(i, l)| Item::Cmd {
        cmd: Command::Label(i as u16),
        title: l.clone(),
        key: None,
    }));
    items
}

/// Torrent > Tags' items (D76), in Label's order: New Tag and Remove All Tags, then a check
/// item per known tag (`app::state` checks it, or marks it mixed).
pub fn tag_items(tags: &[String]) -> Vec<Item> {
    BUILT.with(|b| b.borrow_mut().1 = tags.to_vec());
    let mut items =
        vec![c(Command::NewTag, tr!(MenuNewTag), None), c(Command::ClearTags, tr!(MenuRemoveAllTags), None)];
    if !tags.is_empty() {
        items.push(Item::Sep);
    }
    // a tag is the user's text, shown as it is (no `&` handling)
    items.extend(tags.iter().enumerate().map(|(i, t)| Item::Cmd {
        cmd: Command::Tag(i as u16),
        title: t.clone(),
        key: None,
    }));
    items
}

/// The sidebar's Tags rows' context menu (D76): New Tag and Delete Tag; validation greys Delete
/// Tag on the Tags heading and No Tag (`sidebar::menu_on_tag`), as on Win32, GTK and the Web page.
pub fn sidebar_tag_items() -> Vec<Item> {
    vec![c(Command::SidebarNewTag, tr!(MenuNewTag), None), c(Command::DeleteTag, tr!(MenuDeleteTag), None)]
}

/// The Peers tab's context menu and View pull-down (D82): Resolve Countries, checked while on
/// (`app::state`), as µTorrent's Resolve IPs sat there; Show Port Column (issue #18), checked
/// while each peer's port has a column of its own; Show Peer Download Speed (issue #17).
pub fn peer_items() -> Vec<Item> {
    vec![
        c(Command::ResolveCountries, tr!(PeersResolveCountries), None),
        c(Command::PeersPortColumn, tr!(PeersPortColumn), None),
        c(Command::PeersDlColumn, tr!(PeersDlColumn), None),
    ]
}

/// The Files tab's display options, at the end of its context menu and under its View pull-down
/// (`detail::view_button`): Tree View (D62), checked while the tab shows the folder tree, and
/// Show Piece Bars (D84), checked while the bars are on (`detail::state`).
pub fn files_view_items() -> Vec<Item> {
    vec![
        c(Command::FilesTree, tr!(MenuFilesTree), None),
        c(Command::FilesPieceBars, tr!(MenuFilesPieceBars), None),
    ]
}

/// File > Profiles' items: each profile (`None`: the default one), then New Profile and Open
/// Profile Folder.
pub fn profiles(names: &[Option<String>]) -> Vec<Item> {
    let mut items: Vec<Item> = names
        .iter()
        .enumerate()
        .map(|(i, n)| match n {
            Some(n) => Item::Cmd { cmd: Command::Profile(i as u16), title: n.clone(), key: None },
            None => c(Command::Profile(i as u16), tr!(MenuProfileDefault), None),
        })
        .collect();
    if !items.is_empty() {
        items.push(Item::Sep);
    }
    items.push(c(Command::NewProfile, tr!(MenuProfileNew), None));
    items.push(c(Command::ProfileFolder, tr!(MenuProfileFolder), None));
    items
}

/// Options > Auto Shutdown's last item: the torrent chosen in [`when_done`], hidden without one.
pub const TORRENT_SHUTDOWN: u16 = Mode::MENU.len() as u16;

/// Advanced > When This Download Completes (D116): Disabled, then the actions.
fn when_done() -> Vec<Item> {
    let mut items = vec![c(Command::WhenDone(0), tr!(ShutdownDisabled), None), Item::Sep];
    items.extend(
        Action::ALL.iter().enumerate().map(|(i, a)| c(Command::WhenDone(i as u16 + 1), a.label(), None)),
    );
    items
}

/// Options > Auto Shutdown's items, in `Mode::MENU` order, then the torrent's.
fn auto_shutdown() -> Vec<Item> {
    let mut items = Vec::new();
    for (i, m) in Mode::MENU.iter().enumerate() {
        items.push(c(Command::AutoShutdown(i as u16), Mode::label(*m), None));
        // Disabled stands apart from the modes
        if i == 0 {
            items.push(Item::Sep);
        }
    }
    // its title and whether it shows follow the choice (`app::title`, `app::hidden`)
    items.push(c(Command::AutoShutdown(TORRENT_SHUTDOWN), "", None));
    items
}

/// The Dock menu (AppKit adds the windows, Options and Quit). While the windows are `locked`
/// (D69) only Show Rookparcel, which asks for the PIN; when `can_lock` (the lock is switched on,
/// D71, and a PIN is set), Lock Rookparcel follows Show / Hide.
pub fn dock(window_visible: bool, locked: bool, can_lock: bool) -> Vec<Item> {
    use Command::*;
    if locked {
        return vec![c(ToggleWindow, tr!(MenuShow), None)];
    }
    let mut items = vec![c(ToggleWindow, if window_visible { tr!(MenuHide) } else { tr!(MenuShow) }, None)];
    if can_lock {
        items.push(c(Lock, tr!(MenuLock), None));
    }
    items.extend([
        Item::Sep,
        c(AddTorrent, tr!(MenuAddTorrent), None),
        c(AddUrl, tr!(MenuAddUrl), None),
        Item::Sep,
        c(StartAll, tr!(MenuStartAll), None),
        c(StopAll, tr!(MenuStopAll), None),
        Item::Sep,
        sub(tr!(MenuSetDownLimit), global_limits(true), Role::Download),
        sub(tr!(MenuSetUpLimit), global_limits(false), Role::Upload),
    ]);
    items
}

/// The global download or upload limit menu (the status bar's speed parts, and the Dock's and
/// status item's submenus): the scheduler's note, the configured limit when it is no preset,
/// Unlimited and the presets, Custom.... `app::state` checks and greys them, `app::hidden`
/// shows the note and the configured limit only when there are such, `app::title` names that
/// limit ([`rookparcel_frontend::limits::menu`]).
pub fn global_limits(download: bool) -> Vec<Item> {
    use Command::*;
    let limit = |i: u16| if download { GlobalDownLimit(i) } else { GlobalUpLimit(i) };
    let mut items = vec![c(LimitNote, tr!(SchedStatusLimited), None), c(limit(CURRENT_LIMIT), "", None)];
    items.extend(LIMITS.iter().enumerate().map(|(i, &kib)| c(limit(i as u16), &limit_text(kib), None)));
    items.extend([Item::Sep, c(LimitCustom, tr!(MenuLimitCustom), None)]);
    items
}

/// The status item's menu: the Dock menu's, and Quit (locked: Show Rookparcel and Quit).
pub fn status_item(window_visible: bool, locked: bool, can_lock: bool) -> Vec<Item> {
    let mut items = dock(window_visible, locked, can_lock);
    items.push(Item::Sep);
    items.push(c(Command::Quit, tr!(MacQuit), None));
    items
}

/// Every command a tree's items run, with their keys.
pub fn commands(items: &[Item], out: &mut Vec<(Command, Option<Key>)>) {
    for i in items {
        match i {
            Item::Cmd { cmd, key, .. } => out.push((*cmd, *key)),
            Item::Sub { items, .. } => commands(items, out),
            Item::Sys { .. } | Item::Sep => {}
        }
    }
}

#[cfg(target_os = "macos")]
pub use sys::*;

#[cfg(target_os = "macos")]
mod sys {
    use std::cell::RefCell;

    use objc2::rc::Retained;
    use objc2::runtime::{ProtocolObject, Sel};
    use objc2::{MainThreadMarker, MainThreadOnly};
    use objc2_app_kit::{NSApplication, NSEventModifierFlags, NSMenu, NSMenuItem};
    use objc2_foundation::NSString;

    use super::{Item, Key, Role};
    use crate::ui::target::{target, wire};

    thread_local! {
        /// The menus rebuilt when they open, with what they are.
        static LIVE: RefCell<Vec<(Retained<NSMenu>, Role)>> = const { RefCell::new(Vec::new()) };
        /// The full menu bar while the locked one is shown ([`locked_bar`]).
        static FULL: RefCell<Option<Retained<NSMenu>>> = const { RefCell::new(None) };
    }

    fn mask(k: &Key) -> NSEventModifierFlags {
        let mut m = NSEventModifierFlags::Command;
        if k.shift {
            m |= NSEventModifierFlags::Shift;
        }
        if k.option {
            m |= NSEventModifierFlags::Option;
        }
        if k.control {
            m |= NSEventModifierFlags::Control;
        }
        m
    }

    fn new_item(
        title: &str,
        action: Option<Sel>,
        key: Option<&Key>,
        mtm: MainThreadMarker,
    ) -> Retained<NSMenuItem> {
        let k = NSString::from_str(key.map_or("", |k| k.key));
        // SAFETY: `action` is a valid selector (ours or AppKit's standard one) or none.
        let item = unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(mtm),
                &NSString::from_str(title),
                action,
                &k,
            )
        };
        if let Some(k) = key {
            item.setKeyEquivalentModifierMask(mask(k));
        }
        item
    }

    /// A menu of `items`.
    pub fn build(title: &str, items: &[Item], mtm: MainThreadMarker) -> Retained<NSMenu> {
        let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str(title));
        fill(&menu, items, mtm);
        menu
    }

    /// Replaces `menu`'s items with `items`.
    pub fn fill(menu: &NSMenu, items: &[Item], mtm: MainThreadMarker) {
        menu.removeAllItems();
        for i in items {
            menu.addItem(&make(i, mtm));
        }
    }

    /// Dialog commands encode a window-local action, so the caller supplies the symbol.
    pub fn dialog_item(
        cmd: crate::commands::Command,
        title: &str,
        symbol: &str,
        mtm: MainThreadMarker,
    ) -> Retained<NSMenuItem> {
        let title = crate::ui::text(title);
        let item = new_item(&title, None, None, mtm);
        wire(&item, cmd, mtm);
        if objc2::available!(macos = 26.0) {
            item.setImage(crate::images::symbol(symbol, &title).as_deref());
        }
        item
    }

    fn make(item: &Item, mtm: MainThreadMarker) -> Retained<NSMenuItem> {
        match item {
            Item::Sep => NSMenuItem::separatorItem(mtm),
            Item::Cmd { cmd, title, key } => {
                let i = new_item(title, None, key.as_ref(), mtm);
                wire(&i, *cmd, mtm);
                if objc2::available!(macos = 26.0) {
                    i.setImage(crate::images::menu_command(*cmd, title, mtm).as_deref());
                }
                i
            }
            Item::Sys { action, title, key } => {
                new_item(title, Some(Sel::register(action)), key.as_ref(), mtm)
            }
            Item::Sub { title, items, role } => {
                let i = new_item(title, None, None, mtm);
                if objc2::available!(macos = 26.0) {
                    if let Some(name) = role.symbol() {
                        i.setImage(crate::images::symbol(name, title).as_deref());
                    }
                }
                let sub = build(title, items, mtm);
                if matches!(role, Role::Profiles | Role::Labels | Role::Tags | Role::Columns) {
                    sub.setDelegate(Some(ProtocolObject::from_ref(&*target(mtm))));
                    LIVE.with(|l| l.borrow_mut().push((sub.clone(), *role)));
                }
                let app = NSApplication::sharedApplication(mtm);
                match role {
                    Role::Services => app.setServicesMenu(Some(&sub)),
                    Role::Window => app.setWindowsMenu(Some(&sub)),
                    Role::Help => app.setHelpMenu(Some(&sub)),
                    _ => {}
                }
                i.setSubmenu(Some(&sub));
                i
            }
        }
    }

    /// An empty menu filled each time it opens (`menuNeedsUpdate:`) for `role`.
    pub fn live(role: Role, mtm: MainThreadMarker) -> Retained<NSMenu> {
        let menu = build("", &[], mtm);
        menu.setDelegate(Some(ProtocolObject::from_ref(&*target(mtm))));
        LIVE.with(|l| l.borrow_mut().push((menu.clone(), role)));
        menu
    }

    /// Sets the application's main menu from [`super::tree`].
    pub fn build_main(mtm: MainThreadMarker) {
        let bar = build("", &super::tree(), mtm);
        NSApplication::sharedApplication(mtm).setMainMenu(Some(&bar));
    }

    /// The windows were locked (D69): the menu bar becomes [`super::locked_tree`], the full
    /// one is kept for [`unlocked_bar`].
    pub fn locked_bar(mtm: MainThreadMarker) {
        let app = NSApplication::sharedApplication(mtm);
        FULL.with(|f| {
            let mut f = f.borrow_mut();
            if f.is_none() {
                *f = app.mainMenu();
            }
        });
        app.setMainMenu(Some(&build("", &super::locked_tree(), mtm)));
    }

    /// The windows were unlocked: the full menu bar comes back (the same menus, so the live
    /// lists are not registered again and AppKit's own additions stay).
    pub fn unlocked_bar(mtm: MainThreadMarker) {
        match FULL.with(|f| f.borrow_mut().take()) {
            Some(bar) => NSApplication::sharedApplication(mtm).setMainMenu(Some(&bar)),
            None => build_main(mtm),
        }
    }

    /// File > Lock Rookparcel is shown only while the lock is switched on (D71), in the menu bar
    /// and in the full one kept while the locked one is up. (`app::hidden` does it again when a
    /// menu is validated; its ⌘L is refused while off, as a hidden item's key may still work.)
    pub fn show_lock_item(on: bool, mtm: MainThreadMarker) {
        fn walk(menu: &NSMenu, tag: isize, on: bool) {
            for item in menu.itemArray().iter() {
                if item.tag() == tag {
                    item.setHidden(!on);
                }
                if let Some(sub) = item.submenu() {
                    walk(&sub, tag, on);
                }
            }
        }
        let tag = crate::commands::Command::Lock.tag();
        if let Some(bar) = NSApplication::sharedApplication(mtm).mainMenu() {
            walk(&bar, tag, on);
        }
        let full = FULL.with(|f| f.borrow().clone());
        if let Some(bar) = full {
            walk(&bar, tag, on);
        }
    }

    /// `menuNeedsUpdate:` from `RPTarget`: rebuilds a live list (profiles, labels, tags, the
    /// columns, the sidebar's menu).
    pub fn needs_update(menu: &NSMenu) {
        let Some(role) =
            LIVE.with(|l| l.borrow().iter().find(|(m, _)| std::ptr::eq(&**m, menu)).map(|(_, r)| *r))
        else {
            return;
        };
        let mtm = MainThreadMarker::from(menu);
        let items = match role {
            Role::Profiles => super::profiles(&crate::app::profile_names()),
            Role::Labels => super::label_items(&crate::app::labels()),
            Role::Tags => super::tag_items(&crate::app::tags()),
            Role::Sidebar => crate::sidebar::menu_items(),
            Role::Columns => {
                // the list header's menu items, not commands: the same toggles and check marks
                if let Some(u) = crate::app::ui() {
                    u.list.fill_column_menu(menu);
                }
                return;
            }
            _ => return,
        };
        fill(menu, &items, mtm);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_symbols_cover_commands_and_submenus() {
        use Command::*;
        fn check(name: &str) {
            assert!(!name.is_empty());
            #[cfg(target_os = "macos")]
            assert!(crate::images::symbol(name, "").is_some(), "missing SF Symbol {name}");
        }
        for &cmd in crate::commands::ALL.iter().chain(&crate::commands::FILES) {
            let bare = matches!(
                cmd,
                Quit | LimitNote
                    | Profile(_)
                    | Label(_)
                    | Tag(_)
                    | AutoShutdown(_)
                    | WhenDone(_)
                    | InitialSeeding
                    | Sequential
                    | FirstLast
                    | DownLimit(_)
                    | UpLimit(_)
                    | GlobalDownLimit(_)
                    | GlobalUpLimit(_)
                    | SearchNames
                    | SearchSource(_)
                    | SearchAllSources
                    | FilesTree
                    | FilesPieceBars
                    | ResolveCountries
                    | PeersPortColumn
                    | PeersDlColumn
                    | Dialog(_)
                    | Pref(_)
                    | Search
                    | FileFilter
                    | SpeedGraph
                    | StatusItem
                    | QuitNow
                    | CancelShutdown
            );
            let name = crate::symbols::command(cmd);
            assert_eq!(name.is_none(), bare, "{cmd:?}");
            if let Some(name) = name {
                check(name);
            }
        }
        fn walk(items: &[Item], bar: bool) {
            for item in items {
                if let Item::Sub { title, role, items } = item {
                    if !bar && *role != Role::Services {
                        check(role.symbol().unwrap_or_else(|| panic!("missing symbol for {title}")));
                    }
                    walk(items, false);
                }
            }
        }
        walk(&tree(), true);
        walk(&status_item(true, false, true), false);
        check(Role::Priority.symbol().unwrap());
        for i in 0..rookparcel_frontend::detail::PRIORITIES.len() {
            check(crate::symbols::priority(i));
        }
    }

    #[test]
    fn every_command_is_somewhere_and_keys_are_unique() {
        let mut all = Vec::new();
        commands(&tree(), &mut all);
        commands(&status_item(true, false, true), &mut all);
        commands(&peer_items(), &mut all);
        let have: std::collections::HashSet<Command> = all.iter().map(|(c, _)| *c).collect();
        // the search field's own, and the lists filled at run time
        let elsewhere = |c: Command| {
            matches!(
                c,
                Command::Search
                    | Command::SearchNames
                    | Command::SearchSource(_)
                    | Command::SearchAllSources
                    | Command::ManageSources
                    | Command::Label(_)
                    | Command::Tag(_)
                    | Command::Profile(_)
                    // a torrent dialog's controls (slice F)
                    | Command::Dialog(_)
                    // the Preferences window's controls (slice E)
                    | Command::Pref(_)
                    // slice G: the status item's button, the closing window's and the countdown's
                    | Command::StatusItem
                    | Command::QuitNow
                    | Command::CancelShutdown
                    // slice H: the Feeds rows' and the feed items' context menus
                    | Command::FeedAdd
                    | Command::FeedEdit
                    | Command::FeedToggle
                    | Command::FeedUpdate
                    | Command::FeedDelete
                    | Command::FeedRss
                    | Command::FeedDownload
                    // D76: the sidebar's Tags rows' context menu
                    | Command::SidebarNewTag
                    | Command::DeleteTag
                    // D82: the Peers tab's attribution link (a button)
                    | Command::GeoipLink
                    // the status bar's speed parts (buttons that open `global_limits`)
                    | Command::BarDownLimit
                    | Command::BarUpLimit
                    // D108: the Speed tab's graph pop-up
                    | Command::SpeedGraph
            )
        };
        for c in crate::commands::ALL {
            assert!(have.contains(&c) || elsewhere(c), "{c:?} is in no menu");
        }
        let mut keys = Vec::new();
        commands(&tree(), &mut keys);
        let mut seen = std::collections::HashSet::new();
        for (c, k) in keys.into_iter().filter_map(|(c, k)| k.map(|k| (c, k))) {
            assert!(seen.insert(k), "{c:?}: {k:?} is taken twice");
        }
        // the context menu shows no shortcuts
        let mut ctx = Vec::new();
        commands(&torrent(&["a".into()], &["t".into()], false, true), &mut ctx);
        assert!(ctx.iter().all(|(_, k)| k.is_none()));
        assert!(ctx.contains(&(Command::Label(0), None)));
        assert!(ctx.contains(&(Command::Tag(0), None)));
    }

    #[test]
    fn file_holds_export_import() {
        let t = tree();
        let Item::Sub { items: file, .. } = &t[1] else { panic!("File is the second menu") };
        let sub = file.iter().find_map(|i| match i {
            Item::Sub { title, items, .. } if *title == text(tr!(MenuBackup)) => Some(items),
            _ => None,
        });
        let sub = sub.expect("File > Export/Import");
        let cmds: Vec<Option<Command>> = sub
            .iter()
            .map(|i| match i {
                Item::Cmd { cmd, .. } => Some(*cmd),
                _ => None,
            })
            .collect();
        use Command::*;
        assert_eq!(cmds, [Some(ExportBackup), Some(ImportBackup), None, Some(ImportQbt), Some(ImportUt)]);
        assert!(matches!(sub[2], Item::Sep));
        // the client imports are only in the submenu now
        assert!(!file.iter().any(|i| matches!(i, Item::Cmd { cmd: ImportQbt | ImportUt, .. })));
    }

    #[test]
    fn no_mnemonics_in_titles() {
        fn walk(items: &[Item]) {
            for i in items {
                match i {
                    Item::Cmd { title, .. } | Item::Sys { title, .. } => {
                        assert!(!title.contains('&') && !title.ends_with("..."), "{title}")
                    }
                    Item::Sub { title, items, .. } => {
                        assert!(!title.contains('&'), "{title}");
                        walk(items);
                    }
                    Item::Sep => {}
                }
            }
        }
        walk(&tree());
        walk(&dock(false, false, true));
        walk(&global_limits(true));
        walk(&locked_tree());
        walk(&tag_items(&["tv".into()]));
        walk(&sidebar_tag_items());
        walk(&peer_items());
        walk(&files_view_items());
        // the Files tab's menu is built next to its macOS-only table
        #[cfg(target_os = "macos")]
        walk(&crate::detail::files::menu_items(true));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_files_menu_ends_with_its_views() {
        for local in [true, false] {
            let items = crate::detail::files::menu_items(local);
            let c = cmds(&items);
            // D62's Tree View, then D84's Show Piece Bars
            assert_eq!(c[c.len() - 2..], [Command::FilesTree, Command::FilesPieceBars], "{local}");
            let Some(Item::Cmd { title, key, .. }) = items.last() else { panic!() };
            assert_eq!(title, &text(tr!(MenuFilesPieceBars)));
            assert!(!title.contains('&') && key.is_none());
            // the same items as under the tab's View pull-down
            assert_eq!(items[items.len() - 2..], files_view_items()[..], "{local}");
        }
    }

    /// The View pull-downs over the Files and Peers tabs offer what their context menus end
    /// with: Tree View and Show Piece Bars; Resolve Countries. No shortcuts, as in a context
    /// menu.
    #[test]
    fn the_view_pull_downs_hold_the_tabs_display_options() {
        assert_eq!(cmds(&files_view_items()), [Command::FilesTree, Command::FilesPieceBars]);
        let titles: Vec<String> = files_view_items()
            .into_iter()
            .map(|i| match i {
                Item::Cmd { title, key: None, .. } => title,
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(titles, [text(tr!(MenuFilesTree)), text(tr!(MenuFilesPieceBars))]);
        assert_eq!(
            cmds(&peer_items()),
            [Command::ResolveCountries, Command::PeersPortColumn, Command::PeersDlColumn]
        );
    }

    /// View > Columns ▸, a group of its own after Show Status Bar, before Full Screen: a live
    /// list, empty until it opens and takes the list header's column items.
    #[test]
    fn the_view_menu_holds_the_columns() {
        let t = tree();
        let Item::Sub { title, items: view, .. } = &t[3] else { panic!("View is the fourth menu") };
        assert_eq!(title, &text(tr!(MacMenuView)));
        let at = view
            .iter()
            .position(|i| matches!(i, Item::Cmd { cmd: Command::ToggleStatusBar, .. }))
            .expect("Show Status Bar");
        assert!(matches!(&view[at + 1], Item::Sep));
        let Item::Sub { title, items, role } = &view[at + 2] else { panic!("Columns follows") };
        assert_eq!((title.as_str(), *role), (text(tr!(MenuColumns)).as_str(), Role::Columns));
        assert!(items.is_empty(), "filled as it opens");
        assert!(matches!(&view[at + 3], Item::Sep));
        assert!(matches!(&view[at + 4], Item::Sys { action, .. } if *action == c"toggleFullScreen:"));
        // once in the menu bar, not in the locked one
        fn columns(items: &[Item]) -> usize {
            items
                .iter()
                .map(|i| match i {
                    Item::Sub { role: Role::Columns, .. } => 1,
                    Item::Sub { items, .. } => columns(items),
                    _ => 0,
                })
                .sum()
        }
        assert_eq!(columns(&t), 1);
        assert_eq!(columns(&locked_tree()), 0);
    }

    #[test]
    fn the_peers_menu_resolves_countries() {
        assert_eq!(
            cmds(&peer_items()),
            [Command::ResolveCountries, Command::PeersPortColumn, Command::PeersDlColumn]
        );
        let Item::Cmd { title, key, .. } = &peer_items()[0] else { panic!() };
        assert_eq!(title, &text(tr!(PeersResolveCountries)));
        assert!(key.is_none(), "a context menu shows no shortcuts");
        let Item::Cmd { title, key, .. } = &peer_items()[1] else { panic!() };
        assert_eq!(title, &text(tr!(PeersPortColumn)));
        assert!(key.is_none());
        let Item::Cmd { title, .. } = &peer_items()[2] else { panic!() };
        assert_eq!(title, &text(tr!(PeersDlColumn)));
    }

    fn cmds(items: &[Item]) -> Vec<Command> {
        let mut out = Vec::new();
        commands(items, &mut out);
        out.into_iter().map(|(c, _)| c).collect()
    }

    /// Every standard action's key in a tree.
    fn sys_keys(items: &[Item], out: &mut Vec<(&'static CStr, Option<Key>)>) {
        for i in items {
            match i {
                Item::Sys { action, key, .. } => out.push((*action, *key)),
                Item::Sub { items, .. } => sys_keys(items, out),
                Item::Cmd { .. } | Item::Sep => {}
            }
        }
    }

    #[test]
    fn the_lock_is_in_file_and_the_pin_in_preferences() {
        let t = tree();
        let mut keys = Vec::new();
        commands(&t, &mut keys);
        assert!(keys.contains(&(Command::Lock, cmd("l"))));
        // just above Close Window, at the File menu's end
        let Item::Sub { items: file, .. } = &t[1] else { panic!("File is the second menu") };
        assert!(matches!(&file[file.len() - 2], Item::Cmd { cmd: Command::Lock, .. }));
        assert!(matches!(&file[file.len() - 1], Item::Sys { action, .. } if *action == c"performClose:"));
        // D71: no Lock PIN submenu in Options, Auto Shutdown is its last item
        let Item::Sub { items: options, .. } = &t[5] else { panic!("Options is the sixth menu") };
        let Some(Item::Sub { title, .. }) = options.last() else { panic!("Auto Shutdown is last") };
        assert_eq!(title, &text(tr!(MenuAutoShutdown)));
        assert_eq!(cmds(options).iter().filter(|c| **c == Command::Lock).count(), 0);
        assert_eq!(cmds(&t).iter().filter(|c| **c == Command::Lock).count(), 1, "only in File");
    }

    #[test]
    fn the_locked_menus_offer_show_and_quit() {
        let locked = locked_tree();
        assert_eq!(locked.len(), 2, "the application menu and Edit");
        let mut keys = Vec::new();
        commands(&locked, &mut keys);
        assert_eq!(keys, [(Command::ToggleWindow, None), (Command::Quit, cmd("q"))]);
        let mut standard = Vec::new();
        sys_keys(&locked, &mut standard);
        for (action, key) in [(c"hide:", "h"), (c"paste:", "v"), (c"selectAll:", "a"), (c"copy:", "c")] {
            assert!(standard.contains(&(action, cmd(key))), "{action:?}");
        }
        assert!(!standard.iter().any(|(a, _)| *a == c"performClose:" || *a == c"hideOtherApplications:"));
        for visible in [false, true] {
            for pin in [false, true] {
                assert_eq!(cmds(&dock(visible, true, pin)), [Command::ToggleWindow]);
                assert_eq!(cmds(&status_item(visible, true, pin)), [Command::ToggleWindow, Command::Quit]);
            }
        }
        for c in cmds(&locked).into_iter().chain(cmds(&status_item(false, true, true))) {
            assert!(c.works_locked(), "{c:?} is in a locked menu but refused");
        }
        // Show Rookparcel, whatever the window was
        let Item::Cmd { title, .. } = &dock(true, true, true)[0] else { panic!() };
        assert_eq!(title, &text(tr!(MenuShow)));
    }

    #[test]
    fn the_limit_menus_offer_every_preset_and_custom() {
        for download in [true, false] {
            let items = cmds(&global_limits(download));
            let limit =
                |i: u16| if download { Command::GlobalDownLimit(i) } else { Command::GlobalUpLimit(i) };
            assert_eq!(items[..2], [Command::LimitNote, limit(CURRENT_LIMIT)]);
            assert_eq!(items.len(), 2 + LIMITS.len() + 1);
            assert_eq!(items[2], limit(0));
            assert_eq!(items.last(), Some(&Command::LimitCustom));
            assert!(items.iter().all(|c| !c.needs_selection() && !c.works_locked()));
        }
        let dock = dock(true, false, false);
        let subs: Vec<_> = dock
            .iter()
            .filter_map(|i| if let Item::Sub { title, .. } = i { Some(title.clone()) } else { None })
            .collect();
        assert_eq!(subs, [text(tr!(MenuSetDownLimit)), text(tr!(MenuSetUpLimit))]);
    }

    #[test]
    /// `can_lock`: the lock is switched on (D71) and a PIN is set.
    fn lock_rookparcel_is_in_the_unlocked_menus_with_a_pin() {
        for visible in [false, true] {
            assert!(!cmds(&dock(visible, false, false)).contains(&Command::Lock));
            assert!(!cmds(&status_item(visible, false, false)).contains(&Command::Lock));
            assert_eq!(cmds(&dock(visible, false, true))[..2], [Command::ToggleWindow, Command::Lock]);
            let s = cmds(&status_item(visible, false, true));
            assert_eq!(s[..2], [Command::ToggleWindow, Command::Lock]);
            assert_eq!(s.last(), Some(&Command::Quit));
        }
    }

    #[test]
    fn wave_1_items_sit_in_the_torrent_menu() {
        for (shortcuts, why) in [(true, true), (false, false), (false, true)] {
            let t = torrent(&[], &[], shortcuts, why);
            // Copy Magnet Link and Export .torrent: a group of their own just before Advanced
            let at = t
                .iter()
                .position(|i| matches!(i, Item::Cmd { cmd: Command::CopyMagnet, .. }))
                .expect("Copy Magnet Link");
            assert!(matches!(&t[at - 1], Item::Sep));
            assert!(matches!(&t[at + 1], Item::Cmd { cmd: Command::ExportTorrent, key: None, .. }));
            assert!(matches!(&t[at + 2], Item::Sep));
            let Item::Sub { title, items, .. } = &t[at + 3] else { panic!("Advanced follows") };
            assert_eq!(title, &text(tr!(MenuAdvanced)));
            // the two toggles after Initial Seeding
            let mut expected =
                vec![Command::SetLocation, Command::InitialSeeding, Command::Sequential, Command::FirstLast];
            // then When This Download Completes ▸ (D116)
            expected.extend((0..=4).map(Command::WhenDone));
            assert_eq!(cmds(items), expected);
            assert!(cmds(&t).iter().all(|c| c.needs_selection()), "the menu acts on the selection");
        }
        // in the menu bar's Torrent menu, once each
        let all = cmds(&tree());
        for c in [Command::Sequential, Command::FirstLast, Command::CopyMagnet, Command::ExportTorrent] {
            assert_eq!(all.iter().filter(|x| **x == c).count(), 1, "{c:?}");
        }
    }

    /// D93: Why Suspicious? heads the Torrent menu in a group of its own (the menu bar's always,
    /// the context menu's only when asked), once in the menu bar.
    #[test]
    fn why_suspicious_heads_the_torrent_menu() {
        let t = torrent(&[], &[], false, true);
        assert!(matches!(&t[0], Item::Cmd { cmd: Command::WhySuspicious, key: None, .. }));
        assert!(matches!(&t[1], Item::Sep));
        assert!(matches!(&t[2], Item::Cmd { cmd: Command::OpenFolder, .. }));
        let Item::Cmd { title, .. } = &t[0] else { unreachable!() };
        assert_eq!(title, &text(tr!(MenuWhySuspicious)));
        let without = torrent(&[], &[], false, false);
        assert!(matches!(&without[0], Item::Cmd { cmd: Command::OpenFolder, .. }));
        assert!(!cmds(&without).contains(&Command::WhySuspicious));
        let all = cmds(&tree());
        assert_eq!(all.iter().filter(|x| **x == Command::WhySuspicious).count(), 1);
    }

    /// D76: Tags ▸ right after Label ▸, in the menu bar and the context menu, and its items.
    #[test]
    fn the_tags_submenu_follows_label() {
        for shortcuts in [true, false] {
            let t = torrent(&["l".into()], &["Movies".into(), "R&B".into()], shortcuts, shortcuts);
            let at = t.iter().position(|i| matches!(i, Item::Sub { role: Role::Labels, .. })).expect("Label");
            let Item::Sub { title, items, role } = &t[at + 1] else { panic!("Tags follows Label") };
            assert_eq!((title.as_str(), *role), (text(tr!(MenuTags)).as_str(), Role::Tags));
            // Label's order: the commands, a separator, the names
            assert_eq!(cmds(items), [Command::NewTag, Command::ClearTags, Command::Tag(0), Command::Tag(1)]);
            assert!(matches!(&items[2], Item::Sep));
            // the user's names as they are
            assert!(matches!(&items[3], Item::Cmd { cmd: Command::Tag(0), title, .. } if title == "Movies"));
            assert!(matches!(&items[4], Item::Cmd { cmd: Command::Tag(1), title, .. } if title == "R&B"));
            assert!(cmds(&t).iter().all(|c| c.needs_selection()));
        }
        // no tags yet: only New Tag and Remove All Tags, no separator
        assert_eq!(cmds(&tag_items(&[])), [Command::NewTag, Command::ClearTags]);
        assert_eq!(tag_items(&[]).len(), 2);
        let Item::Cmd { title, .. } = &tag_items(&[])[0] else { panic!() };
        assert_eq!(title, &text(tr!(MenuNewTag)));
        assert!(title.ends_with('\u{2026}'));
        // the sidebar's menu: Delete Tag always there (validation greys it off a tag's row)
        assert_eq!(cmds(&sidebar_tag_items()), [Command::SidebarNewTag, Command::DeleteTag]);
        // once in the menu bar
        let all = cmds(&tree());
        for c in [Command::NewTag, Command::ClearTags] {
            assert_eq!(all.iter().filter(|x| **x == c).count(), 1, "{c:?}");
        }
    }

    /// M1: Tags ▸'s and Label ▸'s items name the tags and labels the menu was built from: a
    /// tag learned while it is open (sorting before the one picked) shifts nothing.
    #[test]
    fn the_items_name_what_the_menu_was_built_from() {
        let built = torrent(&["films".into(), "tv".into()], &["Movies".into(), "TV".into()], false, false);
        let tags = built.iter().find_map(|i| match i {
            Item::Sub { role: Role::Tags, items, .. } => Some(items),
            _ => None,
        });
        let tags = tags.expect("Tags");
        let title_of = |cmd: Command| {
            tags.iter().find_map(|i| match i {
                Item::Cmd { cmd: c, title, .. } if *c == cmd => Some(title.clone()),
                _ => None,
            })
        };
        // "Music" became known while the menu was open (the live list is now Movies, Music,
        // TV): the second item still shows and means TV
        let live = ["Movies", "Music", "TV"];
        assert_eq!(title_of(Command::Tag(1)).as_deref(), Some("TV"));
        assert_eq!(built_tag(1).as_deref(), Some("TV"));
        assert_eq!(built_tag(0).as_deref(), Some("Movies"));
        assert_eq!(built_tag(2), None, "past the menu's tags");
        assert_eq!(
            (built_label(0).as_deref(), built_label(1).as_deref(), built_label(2)),
            (Some("films"), Some("tv"), None)
        );
        // the next build (the menu opened again) takes the list as it is then
        let _ = tag_items(&live.map(String::from));
        assert_eq!(built_tag(1).as_deref(), Some("Music"));
        let _ = label_items(&[]);
        assert_eq!(built_label(0), None);
    }
}
