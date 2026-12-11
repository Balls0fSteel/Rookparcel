//! The tray icon: the application icon where the desktop keeps such icons, the rates as its
//! tooltip, a left click that shows or hides the window, and the Win32 tray's menu: Show /
//! Hide, Add Torrent, Add Torrent from URL, Start All, Stop All, Set Download Limit and Set
//! Upload Limit (submenus of [`rookparcel_frontend::limits::menu`]), Lock Rookparcel (with a
//! lock PIN set, D69), Exit; while the windows are locked only Show (which asks for the PIN) and
//! Exit ([`visible`]). [`Tray`] is a StatusNotifierItem (the native Mac GUI, `rookparcel-mac`, has
//! its own status item).
//!
//! The StatusNotifierItem is the freedesktop.org / KDE tray protocol that KDE
//! Plasma, Xfce, LXQt, Cinnamon, MATE, waybar and GNOME with the AppIndicator extension show,
//! over GDBus, with its menu as `com.canonical.dbusmenu`: no library beyond GIO.
//!
//! The item lives at `/StatusNotifierItem` under the bus name
//! `org.kde.StatusNotifierItem-<pid>-1` and registers with `org.kde.StatusNotifierWatcher`
//! whenever a watcher is on the bus; while none is, there is no tray ([`Tray::shown`] is false)
//! and the window does not hide into it. Inside a Flatpak (`FLATPAK_ID` set), or when the bus
//! will not let it own that name, it registers the connection's unique name (`:1.42`) instead,
//! as Qt, KDE Frameworks and Electron do: the sandbox refuses owning `org.kde.*` names unless
//! the manifest grants a wildcard Flathub rejects (`item_name`). The icon is the application icon: by name
//! (`IconName`, with `IconThemePath` the folder `icons::setup` wrote it to) and as pixmaps for
//! hosts that draw those (`icons::app_pixmaps`).

use rookparcel_frontend::limits;
use rookparcel_frontend::tr;

pub use sni::Tray;

/// A menu entry the owner acts on, or a submenu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// Show the window, or hide it into the tray.
    Toggle,
    AddTorrent,
    AddUrl,
    StartAll,
    StopAll,
    /// Set Download Limit (`true`) or Set Upload Limit: a submenu of the global limit's
    /// choices ([`LimitEntry`]); its choices go to [`Hooks::set_limit`], not to
    /// [`Hooks::command`].
    Limit(bool),
    /// Hide every window behind the lock PIN (D69).
    Lock,
    Exit,
}

/// The menu: item ids from 1 (0 is the root), `None` a separator. Which entries show depends
/// on the [`State`] ([`visible`]).
pub const MENU: [Option<Command>; 13] = [
    Some(Command::Toggle),
    None,
    Some(Command::AddTorrent),
    Some(Command::AddUrl),
    None,
    Some(Command::StartAll),
    Some(Command::StopAll),
    None,
    Some(Command::Limit(true)),
    Some(Command::Limit(false)),
    None,
    Some(Command::Lock),
    Some(Command::Exit),
];

/// What the menu follows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct State {
    /// The main window is on screen: the first entry says Hide.
    pub window_visible: bool,
    /// The windows are locked (D69): only Show, which asks for the PIN, and Exit.
    pub locked: bool,
    /// A lock PIN is set and the lock is on (D71): Lock Rookparcel is offered.
    pub has_pin: bool,
}

/// An entry of a Set Download/Upload Limit submenu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LimitEntry {
    /// The scheduler's note ([`limits::Menu::note`]), greyed.
    Note,
    /// The choice at a lasting place ([`limit_slot`]): a preset's id stays the same when a
    /// configured limit that is no preset comes first or goes, so a click on a layout the host
    /// still shows from before sets what it showed.
    Choice(usize),
    Separator,
    /// Custom...: Preferences > Bandwidth.
    Custom,
}

/// The first id of the download submenu's entries; the upload one's start at twice this. Above
/// every [`MENU`] id, and room for every choice ([`limits::Menu::choices`] has at most
/// `LIMITS.len() + 1`).
const LIMIT_IDS: i32 = 100;

/// The id of entry `e` of the download (`true`) or upload submenu.
pub fn limit_id(download: bool, e: LimitEntry) -> i32 {
    let base = if download { LIMIT_IDS } else { 2 * LIMIT_IDS };
    base + match e {
        LimitEntry::Note => 0,
        LimitEntry::Choice(i) => 1 + i as i32,
        LimitEntry::Separator => LIMIT_IDS - 2,
        LimitEntry::Custom => LIMIT_IDS - 1,
    }
}

/// Which submenu (download: `true`) and entry `id` is; `None` for the main menu's ids.
pub fn limit_entry(id: i32) -> Option<(bool, LimitEntry)> {
    let download = match id / LIMIT_IDS {
        1 => true,
        2 => false,
        _ => return None,
    };
    let e = match id % LIMIT_IDS {
        0 => LimitEntry::Note,
        n if n == LIMIT_IDS - 2 => LimitEntry::Separator,
        n if n == LIMIT_IDS - 1 => LimitEntry::Custom,
        n => LimitEntry::Choice(n as usize - 1),
    };
    Some((download, e))
}

/// A choice's lasting place: 1 + its preset's index ([`rookparcel_frontend::actions::LIMITS`]),
/// 0 for a configured limit that is no preset.
pub fn limit_slot(c: &limits::Choice) -> usize {
    rookparcel_frontend::actions::LIMITS.iter().position(|&kb| kb * 1024 == c.bytes).map_or(0, |i| i + 1)
}

/// The choice of `m` at lasting place `slot`.
fn choice_at(m: &limits::Menu, slot: usize) -> Option<&limits::Choice> {
    m.choices.iter().find(|c| limit_slot(c) == slot)
}

/// The entries of the submenu for `m`, in order: the note while the scheduler limits, the
/// choices, a separator, Custom....
pub fn limit_entries(m: &limits::Menu) -> Vec<LimitEntry> {
    let note = m.note.map(|_| LimitEntry::Note);
    let choices = m.choices.iter().map(|c| LimitEntry::Choice(limit_slot(c)));
    note.into_iter().chain(choices).chain([LimitEntry::Separator, LimitEntry::Custom]).collect()
}

/// What the tray asks of its owner.
pub struct Hooks {
    /// A left click on the icon.
    pub activate: Box<dyn Fn()>,
    pub command: Box<dyn Fn(Command)>,
    /// The download (`true`) or upload limit's menu, as the status bar's; `None` while the
    /// owner cannot say (its state is in use): the menu laid out stays.
    pub limits: Box<dyn Fn(bool) -> Option<limits::Menu>>,
    /// A choice of that menu: the global download (`true`) or upload limit, bytes per second;
    /// `None` for Custom....
    pub set_limit: Box<dyn Fn(bool, Option<u32>)>,
    /// The window's and the lock's state, which the menu follows.
    pub state: Box<dyn Fn() -> State>,
    /// The tray came (true) or went (false): a StatusNotifierWatcher took the item or left the
    /// bus.
    pub shown: Box<dyn Fn(bool)>,
}

/// Entry `c`'s text with its `&` mnemonic: Show or Hide following the window.
pub fn entry_text(c: Command, window_visible: bool) -> &'static str {
    match c {
        Command::Toggle if window_visible => tr!(MenuHide),
        Command::Toggle => tr!(MenuShow),
        Command::AddTorrent => tr!(MenuAddTorrent),
        Command::AddUrl => tr!(MenuAddUrl),
        Command::StartAll => tr!(MenuStartAll),
        Command::StopAll => tr!(MenuStopAll),
        Command::Limit(true) => tr!(MenuSetDownLimit),
        Command::Limit(false) => tr!(MenuSetUpLimit),
        Command::Lock => tr!(MenuLock),
        Command::Exit => tr!(MenuExit),
    }
}

/// Whether command `c` is in the menu in state `s`.
fn offered(c: Command, s: State) -> bool {
    match c {
        Command::Toggle | Command::Exit => true,
        Command::Lock => s.has_pin && !s.locked,
        Command::AddTorrent | Command::AddUrl | Command::StartAll | Command::StopAll | Command::Limit(_) => {
            !s.locked
        }
    }
}

/// Whether `MENU[index]` is in the menu in state `s`. A separator is, when the group after it
/// (up to the next separator) has an entry in the menu and so does something before it: never
/// first, last or twice in a row.
pub fn visible(index: usize, s: State) -> bool {
    match MENU.get(index) {
        None => false,
        Some(Some(c)) => offered(*c, s),
        Some(None) => {
            let shown = |e: &Option<Command>| e.is_some_and(|c| offered(c, s));
            let after = MENU[index + 1..].iter().take_while(|e| e.is_some()).any(shown);
            after && MENU[..index].iter().any(shown)
        }
    }
}

/// The StatusNotifierItem.
mod sni {
    use std::cell::{Cell, RefCell};
    use std::collections::HashMap;
    use std::rc::Rc;

    use gtk::prelude::*;
    use gtk::{gio, glib};
    use rookparcel_frontend::lang::{self, gtk_mnemonic};
    use rookparcel_frontend::limits;

    use super::{
        Command, Hooks, LimitEntry, MENU, State, choice_at, entry_text, limit_entries, limit_entry, limit_id,
        visible,
    };

    use crate::app::APP_ID;

    const ITEM_PATH: &str = "/StatusNotifierItem";
    const MENU_PATH: &str = "/MenuBar";
    const ITEM_IFACE: &str = "org.kde.StatusNotifierItem";
    const MENU_IFACE: &str = "com.canonical.dbusmenu";
    const WATCHER: &str = "org.kde.StatusNotifierWatcher";

    /// How owning the well-known item name went.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Owning {
        /// Asked for, no answer yet.
        Pending,
        Owned,
        /// Refused (a Flatpak without `--own-name`, the name taken) or lost.
        Refused,
    }

    /// The bus name to register with the watcher: the unique name in a Flatpak or once the
    /// well-known name was refused, the well-known one while owned, nothing while that is pending.
    fn item_name<'a>(
        flatpak: bool,
        owning: Owning,
        well_known: &'a str,
        unique: Option<&'a str>,
    ) -> Option<&'a str> {
        match (flatpak, owning) {
            (true, _) | (false, Owning::Refused) => unique,
            (false, Owning::Owned) => Some(well_known),
            (false, Owning::Pending) => None,
        }
    }

    const XML: &str = r#"<node>
     <interface name="org.kde.StatusNotifierItem">
      <property name="Category" type="s" access="read"/>
      <property name="Id" type="s" access="read"/>
      <property name="Title" type="s" access="read"/>
      <property name="Status" type="s" access="read"/>
      <property name="WindowId" type="i" access="read"/>
      <property name="IconThemePath" type="s" access="read"/>
      <property name="IconName" type="s" access="read"/>
      <property name="IconPixmap" type="a(iiay)" access="read"/>
      <property name="OverlayIconName" type="s" access="read"/>
      <property name="OverlayIconPixmap" type="a(iiay)" access="read"/>
      <property name="AttentionIconName" type="s" access="read"/>
      <property name="AttentionIconPixmap" type="a(iiay)" access="read"/>
      <property name="AttentionMovieName" type="s" access="read"/>
      <property name="ToolTip" type="(sa(iiay)ss)" access="read"/>
      <property name="ItemIsMenu" type="b" access="read"/>
      <property name="Menu" type="o" access="read"/>
      <method name="ContextMenu"><arg name="x" type="i" direction="in"/><arg name="y" type="i" direction="in"/></method>
      <method name="Activate"><arg name="x" type="i" direction="in"/><arg name="y" type="i" direction="in"/></method>
      <method name="SecondaryActivate"><arg name="x" type="i" direction="in"/><arg name="y" type="i" direction="in"/></method>
      <method name="Scroll"><arg name="delta" type="i" direction="in"/><arg name="orientation" type="s" direction="in"/></method>
      <signal name="NewTitle"/>
      <signal name="NewIcon"/>
      <signal name="NewAttentionIcon"/>
      <signal name="NewOverlayIcon"/>
      <signal name="NewToolTip"/>
      <signal name="NewStatus"><arg name="status" type="s"/></signal>
     </interface>
     <interface name="com.canonical.dbusmenu">
      <property name="Version" type="u" access="read"/>
      <property name="TextDirection" type="s" access="read"/>
      <property name="Status" type="s" access="read"/>
      <property name="IconThemePath" type="as" access="read"/>
      <method name="GetLayout">
       <arg name="parentId" type="i" direction="in"/>
       <arg name="recursionDepth" type="i" direction="in"/>
       <arg name="propertyNames" type="as" direction="in"/>
       <arg name="revision" type="u" direction="out"/>
       <arg name="layout" type="(ia{sv}av)" direction="out"/>
      </method>
      <method name="GetGroupProperties">
       <arg name="ids" type="ai" direction="in"/>
       <arg name="propertyNames" type="as" direction="in"/>
       <arg name="properties" type="a(ia{sv})" direction="out"/>
      </method>
      <method name="GetProperty">
       <arg name="id" type="i" direction="in"/>
       <arg name="name" type="s" direction="in"/>
       <arg name="value" type="v" direction="out"/>
      </method>
      <method name="Event">
       <arg name="id" type="i" direction="in"/>
       <arg name="eventId" type="s" direction="in"/>
       <arg name="data" type="v" direction="in"/>
       <arg name="timestamp" type="u" direction="in"/>
      </method>
      <method name="EventGroup">
       <arg name="events" type="a(isvu)" direction="in"/>
       <arg name="idErrors" type="ai" direction="out"/>
      </method>
      <method name="AboutToShow">
       <arg name="id" type="i" direction="in"/>
       <arg name="needUpdate" type="b" direction="out"/>
      </method>
      <method name="AboutToShowGroup">
       <arg name="ids" type="ai" direction="in"/>
       <arg name="updatesNeeded" type="ai" direction="out"/>
       <arg name="idErrors" type="ai" direction="out"/>
      </method>
      <signal name="ItemsPropertiesUpdated">
       <arg name="updatedProps" type="a(ia{sv})"/>
       <arg name="removedProps" type="a(ias)"/>
      </signal>
      <signal name="LayoutUpdated"><arg name="revision" type="u"/><arg name="parent" type="i"/></signal>
      <signal name="ItemActivationRequested"><arg name="id" type="i"/><arg name="timestamp" type="u"/></signal>
     </interface>
    </node>"#;

    pub struct Tray {
        connection: gio::DBusConnection,
        /// The well-known name, `org.kde.StatusNotifierItem-<pid>-1`.
        name: String,
        /// In a Flatpak: the well-known name is not asked for at all.
        flatpak: bool,
        hooks: Hooks,
        tooltip: RefCell<(String, String)>,
        pixmaps: Vec<(i32, i32, Vec<u8>)>,
        revision: Cell<u32>,
        /// The download and upload limit menus as last laid out: a click resolves against what
        /// the host shows, and [`Tray::sync_limits`] sees them change.
        limits: RefCell<[Option<limits::Menu>; 2]>,
        owning: Cell<Owning>,
        watcher: Cell<bool>,
        shown: Cell<bool>,
    }

    impl Tray {
        /// Puts the item on the session bus; `None` without one.
        pub fn start(hooks: Hooks) -> Option<Rc<Tray>> {
            let connection = gio::bus_get_sync(gio::BusType::Session, None::<&gio::Cancellable>).ok()?;
            let node = gio::DBusNodeInfo::for_xml(XML).ok()?;
            let (item, menu) = (node.lookup_interface(ITEM_IFACE)?, node.lookup_interface(MENU_IFACE)?);
            let tray = Rc::new(Tray {
                name: format!("org.kde.StatusNotifierItem-{}-1", std::process::id()),
                connection: connection.clone(),
                flatpak: std::env::var_os("FLATPAK_ID").is_some(),
                hooks,
                tooltip: RefCell::new((rookparcel_frontend::profile::name_build(), String::new())),
                pixmaps: crate::icons::app_pixmaps(),
                revision: Cell::new(1),
                limits: RefCell::new([None, None]),
                owning: Cell::new(Owning::Pending),
                watcher: Cell::new(false),
                shown: Cell::new(false),
            });
            for (path, info) in [(ITEM_PATH, &item), (MENU_PATH, &menu)] {
                let (calls, props) = (Rc::downgrade(&tray), Rc::downgrade(&tray));
                let registered = connection
                    .register_object(path, info)
                    .method_call(move |_, _, _, iface, method, params, invocation| match calls.upgrade() {
                        Some(t) => t.call(iface.unwrap_or_default(), method, &params, invocation),
                        None => invocation.return_value(None),
                    })
                    .property(move |_, _, _, iface, name| {
                        props.upgrade().map_or_else(|| "".to_variant(), |t| t.property(iface, name))
                    })
                    .build();
                if let Err(e) = registered {
                    eprintln!("tray: cannot export {path}: {e}");
                    return None;
                }
            }
            if !tray.flatpak {
                let (got, lost) = (Rc::downgrade(&tray), Rc::downgrade(&tray));
                // not queued: a refusal falls back to the unique name for good, so the item is
                // never registered under two names
                gio::bus_own_name_on_connection(
                    &connection,
                    &tray.name,
                    gio::BusNameOwnerFlags::DO_NOT_QUEUE,
                    move |_, _| {
                        if let Some(t) = got.upgrade() {
                            if t.owning.get() == Owning::Pending {
                                t.owning.set(Owning::Owned);
                                t.register();
                            }
                        }
                    },
                    move |_, _| {
                        if let Some(t) = lost.upgrade() {
                            if t.owning.replace(Owning::Refused) != Owning::Refused {
                                eprintln!("tray: cannot own {}; registering the unique bus name", t.name);
                                t.set_shown(false);
                                t.register();
                            }
                        }
                    },
                );
            }
            let (came, went) = (Rc::downgrade(&tray), Rc::downgrade(&tray));
            gio::bus_watch_name_on_connection(
                &connection,
                WATCHER,
                gio::BusNameWatcherFlags::NONE,
                move |_, _, _| {
                    if let Some(t) = came.upgrade() {
                        t.watcher.set(true);
                        t.register();
                    }
                },
                move |_, _| {
                    if let Some(t) = went.upgrade() {
                        t.watcher.set(false);
                        t.set_shown(false);
                    }
                },
            );
            Some(tray)
        }

        /// A watcher has the item: the tray is on screen (as far as the desktop shows one).
        pub fn shown(&self) -> bool {
            self.shown.get()
        }

        fn set_shown(&self, on: bool) {
            if self.shown.replace(on) != on {
                (self.hooks.shown)(on);
            }
        }

        fn register(self: &Rc<Self>) {
            if !self.watcher.get() {
                return;
            }
            let unique = self.connection.unique_name();
            let Some(name) = item_name(self.flatpak, self.owning.get(), &self.name, unique.as_deref()) else {
                return;
            };
            let me = Rc::downgrade(self);
            self.connection.call(
                Some(WATCHER),
                "/StatusNotifierWatcher",
                WATCHER,
                "RegisterStatusNotifierItem",
                Some(&(name,).to_variant()),
                None,
                gio::DBusCallFlags::NONE,
                -1,
                None::<&gio::Cancellable>,
                move |r| {
                    if let Some(t) = me.upgrade() {
                        if let Err(e) = &r {
                            eprintln!("tray: the watcher refused the item: {e}");
                        }
                        t.set_shown(r.is_ok());
                    }
                },
            );
        }

        /// The tooltip: its first line is the title, the rest the text under it.
        pub fn set_tooltip(&self, text: &str) {
            let (title, body) = text.split_once('\n').unwrap_or((text, ""));
            let new = (title.to_owned(), body.to_owned());
            if *self.tooltip.borrow() != new {
                *self.tooltip.borrow_mut() = new;
                self.emit(ITEM_PATH, ITEM_IFACE, "NewToolTip", None);
            }
        }

        /// The window was shown or hidden, the windows were locked or unlocked, or the lock PIN
        /// was set or removed: the menu follows (a new revision of its layout).
        pub fn menu_changed(&self) {
            let rev = self.revision.get() + 1;
            self.revision.set(rev);
            self.emit(MENU_PATH, MENU_IFACE, "LayoutUpdated", Some(&(rev, 0i32).to_variant()));
        }

        /// The global limits, or the scheduler's hold on them, changed: a host showing the
        /// limit submenus gets a new layout (their check marks and greying follow).
        pub fn sync_limits(&self) {
            let changed = [true, false].into_iter().fold(false, |changed, download| {
                let Some(now) = (self.hooks.limits)(download) else { return changed };
                let slot = &mut self.limits.borrow_mut()[usize::from(!download)];
                let differs = slot.as_ref().is_some_and(|m| *m != now);
                *slot = Some(now);
                changed || differs
            });
            if changed {
                self.menu_changed();
            }
        }

        /// The download (`true`) or upload limit menu now, kept as the one laid out.
        fn limit_menu(&self, download: bool) -> limits::Menu {
            let kept = self.limits.borrow()[usize::from(!download)].clone();
            let m = match (self.hooks.limits)(download) {
                Some(m) => m,
                // (the owner busy: what was laid out, else the defaults' menu)
                None => kept.unwrap_or_else(|| {
                    limits::menu(
                        &rookparcel_frontend::prefs::Prefs::default(),
                        rookparcel_frontend::scheduler::Mode::Full,
                        download,
                    )
                }),
            };
            self.limits.borrow_mut()[usize::from(!download)] = Some(m.clone());
            m
        }

        /// The limit menu the host was last given (else the one now).
        fn shown_limit_menu(&self, download: bool) -> limits::Menu {
            let kept = self.limits.borrow()[usize::from(!download)].clone();
            kept.unwrap_or_else(|| self.limit_menu(download))
        }

        fn emit(&self, path: &str, iface: &str, signal: &str, args: Option<&glib::Variant>) {
            if let Err(e) = self.connection.emit_signal(None, path, iface, signal, args) {
                eprintln!("tray: {signal}: {e}");
            }
        }

        fn property(&self, iface: &str, name: &str) -> glib::Variant {
            if iface == MENU_IFACE {
                return match name {
                    "Version" => 3u32.to_variant(),
                    "TextDirection" => if lang::right_to_left() { "rtl" } else { "ltr" }.to_variant(),
                    "Status" => "normal".to_variant(),
                    _ => Vec::<String>::new().to_variant(),
                };
            }
            let none: Vec<(i32, i32, Vec<u8>)> = Vec::new();
            match name {
                "Category" => "ApplicationStatus".to_variant(),
                "Id" => APP_ID.to_variant(),
                "Title" => "Rookparcel".to_variant(),
                "Status" => "Active".to_variant(),
                "WindowId" => 0i32.to_variant(),
                "IconPixmap" => self.pixmaps.to_variant(),
                "OverlayIconPixmap" | "AttentionIconPixmap" => none.to_variant(),
                "ToolTip" => {
                    let (title, body) = self.tooltip.borrow().clone();
                    ("", none, title, body).to_variant()
                }
                "ItemIsMenu" => false.to_variant(),
                "Menu" => glib::variant::ObjectPath::try_from(MENU_PATH).expect("a valid path").to_variant(),
                "IconName" if crate::icons::theme_dir().is_some() => APP_ID.to_variant(),
                "IconThemePath" => crate::icons::theme_dir()
                    .map(|d| d.to_string_lossy().into_owned())
                    .unwrap_or_default()
                    .to_variant(),
                // the overlay and attention names: none
                _ => "".to_variant(),
            }
        }

        fn call(
            &self,
            iface: &str,
            method: &str,
            params: &glib::Variant,
            invocation: gio::DBusMethodInvocation,
        ) {
            // the reply goes first; what the owner does with a click comes after it
            if iface == ITEM_IFACE {
                invocation.return_value(None);
                if matches!(method, "Activate" | "SecondaryActivate") {
                    (self.hooks.activate)();
                }
                return;
            }
            let mut clicked = Vec::new();
            let state = (self.hooks.state)();
            let reply = match method {
                "GetLayout" => {
                    let (parent, depth, _names) =
                        params.get::<(i32, i32, Vec<String>)>().unwrap_or((0, -1, Vec::new()));
                    let layout = self.node(parent, state, depth);
                    Some(glib::Variant::tuple_from_iter([self.revision.get().to_variant(), layout]))
                }
                "GetGroupProperties" => {
                    let (ids, _names) = params.get::<(Vec<i32>, Vec<String>)>().unwrap_or_default();
                    let ids: Vec<i32> = if ids.is_empty() { (1..=MENU.len() as i32).collect() } else { ids };
                    let known = |id: i32| id >= 0 && (id as usize <= MENU.len() || limit_entry(id).is_some());
                    let items = ids.into_iter().filter(|&id| known(id)).map(|id| {
                        glib::Variant::tuple_from_iter([id.to_variant(), self.props(id, state).to_variant()])
                    });
                    let ty = glib::VariantTy::new("(ia{sv})").expect("a valid type");
                    Some(glib::Variant::tuple_from_iter([glib::Variant::array_from_iter_with_type(
                        ty, items,
                    )]))
                }
                "GetProperty" => {
                    let (id, name) = params.get::<(i32, String)>().unwrap_or_default();
                    let value = self.props(id, state).remove(&name).unwrap_or_else(|| "".to_variant());
                    Some(glib::Variant::tuple_from_iter([glib::Variant::from_variant(&value)]))
                }
                "Event" => {
                    if let Some((id, event, _, _)) = params.get::<(i32, String, glib::Variant, u32)>() {
                        clicked.push((id, event));
                    }
                    None
                }
                "EventGroup" => {
                    let events = params.get::<(Vec<(i32, String, glib::Variant, u32)>,)>().map(|e| e.0);
                    clicked
                        .extend(events.unwrap_or_default().into_iter().map(|(id, event, _, _)| (id, event)));
                    Some((Vec::<i32>::new(),).to_variant())
                }
                "AboutToShow" => Some((false,).to_variant()),
                "AboutToShowGroup" => Some((Vec::<i32>::new(), Vec::<i32>::new()).to_variant()),
                _ => None,
            };
            invocation.return_value(reply.as_ref());
            for (id, event) in clicked {
                self.event(id, &event, state);
            }
        }

        /// A clicked entry's command; one the menu no longer has (a host showing an older
        /// layout, the windows locked since) does nothing.
        fn event(&self, id: i32, event: &str, state: State) {
            if event != "clicked" {
                return;
            }
            if let Some((download, e)) = limit_entry(id) {
                return self.limit_event(download, e, state);
            }
            let Some(i) = usize::try_from(id - 1).ok().filter(|&i| visible(i, state)) else { return };
            let Some(Some(command)) = MENU.get(i).copied() else { return };
            if !matches!(command, Command::Limit(_)) {
                (self.hooks.command)(command);
            }
        }

        /// A click on entry `e` of a limit submenu, resolved against the menu the host shows;
        /// nothing while the submenu is not in the menu (locked) or its choices are greyed.
        fn limit_event(&self, download: bool, e: LimitEntry, state: State) {
            let shown = MENU.iter().position(|&c| c == Some(Command::Limit(download)));
            if !shown.is_some_and(|i| visible(i, state)) {
                return;
            }
            let m = self.shown_limit_menu(download);
            match e {
                LimitEntry::Choice(slot) if m.enabled => {
                    // a preset is its own limit, whatever the menu shows now
                    let bytes = match slot {
                        0 => choice_at(&m, 0).map(|c| c.bytes),
                        n => rookparcel_frontend::actions::LIMITS.get(n - 1).map(|kb| kb * 1024),
                    };
                    if let Some(b) = bytes {
                        (self.hooks.set_limit)(download, Some(b));
                    }
                }
                LimitEntry::Custom => (self.hooks.set_limit)(download, None),
                _ => {}
            }
        }

        /// The properties of entry `e` of the limit submenu `m`.
        fn limit_props(m: &limits::Menu, e: LimitEntry) -> HashMap<String, glib::Variant> {
            let mut p = HashMap::new();
            let mut label = |text: &str, enabled: bool| {
                p.insert("label".to_owned(), text.to_variant());
                p.insert("enabled".to_owned(), enabled.to_variant());
            };
            match e {
                LimitEntry::Note => label(m.note.unwrap_or_default(), false),
                LimitEntry::Choice(slot) => {
                    let Some(c) = choice_at(m, slot) else { return p };
                    label(&c.text, m.enabled);
                    p.insert("toggle-type".to_owned(), "radio".to_variant());
                    p.insert("toggle-state".to_owned(), i32::from(c.checked).to_variant());
                }
                LimitEntry::Separator => {
                    p.insert("type".to_owned(), "separator".to_variant());
                }
                LimitEntry::Custom => label(&gtk_mnemonic(m.custom), true),
            }
            p
        }

        /// The properties of entry `id` (0: the root).
        fn props(&self, id: i32, state: State) -> HashMap<String, glib::Variant> {
            let mut p = HashMap::new();
            if id == 0 {
                p.insert("children-display".to_owned(), "submenu".to_variant());
                return p;
            }
            if let Some((download, e)) = limit_entry(id) {
                return Self::limit_props(&self.shown_limit_menu(download), e);
            }
            let Some(i) = usize::try_from(id - 1).ok().filter(|&i| i < MENU.len()) else { return p };
            let on = visible(i, state);
            match MENU[i] {
                None => {
                    p.insert("type".to_owned(), "separator".to_variant());
                }
                Some(c) => {
                    // locked, the first entry is Show: it asks for the PIN
                    let window = state.window_visible && !state.locked;
                    p.insert("label".to_owned(), gtk_mnemonic(entry_text(c, window)).to_variant());
                    p.insert("enabled".to_owned(), on.to_variant());
                    if matches!(c, Command::Limit(_)) {
                        p.insert("children-display".to_owned(), "submenu".to_variant());
                    }
                }
            }
            p.insert("visible".to_owned(), on.to_variant());
            p
        }

        /// `(ia{sv}av)` for entry `id` (0: the root) with `depth` levels of children (-1: all).
        /// Only the entries `state` shows are in it: the others are left out of the layout as
        /// well as marked invisible, for hosts that ignore the property.
        fn node(&self, id: i32, state: State, depth: i32) -> glib::Variant {
            let ids: Vec<i32> = match depth {
                0 => Vec::new(),
                _ => self.children(id, state),
            };
            let children =
                ids.into_iter().map(|c| glib::Variant::from_variant(&self.node(c, state, depth - 1)));
            let children = glib::Variant::array_from_iter_with_type(glib::VariantTy::VARIANT, children);
            glib::Variant::tuple_from_iter([id.to_variant(), self.props(id, state).to_variant(), children])
        }

        /// The ids of entry `id`'s children: the menu's under the root, a limit submenu's
        /// entries (laid out afresh: the host gets the limit now) under Set Download/Upload Limit.
        fn children(&self, id: i32, state: State) -> Vec<i32> {
            if id == 0 {
                return (1..=MENU.len() as i32).filter(|&id| visible(id as usize - 1, state)).collect();
            }
            match usize::try_from(id - 1).ok().and_then(|i| MENU.get(i)) {
                Some(Some(Command::Limit(download))) => {
                    let m = self.limit_menu(*download);
                    limit_entries(&m).into_iter().map(|e| limit_id(*download, e)).collect()
                }
                _ => Vec::new(),
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn the_registered_name() {
            let (wk, unique) = ("org.kde.StatusNotifierItem-7-1", Some(":1.42"));
            // in a Flatpak the unique name, whatever owning did (it is never asked for)
            for owning in [Owning::Pending, Owning::Owned, Owning::Refused] {
                assert_eq!(item_name(true, owning, wk, unique), Some(":1.42"));
            }
            assert_eq!(item_name(false, Owning::Pending, wk, unique), None);
            assert_eq!(item_name(false, Owning::Owned, wk, unique), Some(wk));
            assert_eq!(item_name(false, Owning::Refused, wk, unique), Some(":1.42"));
            // a connection without a unique name (not a message bus): nothing to register
            assert_eq!(item_name(true, Owning::Pending, wk, None), None);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn only_the_first_entry_follows_the_window() {
        assert_eq!(entry_text(Command::Toggle, true), tr!(MenuHide));
        assert_eq!(entry_text(Command::Toggle, false), tr!(MenuShow));
        for c in MENU.into_iter().flatten().filter(|&c| c != Command::Toggle) {
            assert_eq!(entry_text(c, true), entry_text(c, false), "{c:?}");
        }
    }

    #[test]
    fn the_menu_has_every_command_once_between_separators() {
        let commands: Vec<Command> = MENU.into_iter().flatten().collect();
        let all = [
            Command::Toggle,
            Command::AddTorrent,
            Command::AddUrl,
            Command::StartAll,
            Command::StopAll,
            Command::Limit(true),
            Command::Limit(false),
            Command::Lock,
            Command::Exit,
        ];
        assert_eq!(commands, all);
        // no separator first, last or twice in a row
        assert!(MENU.first().is_some_and(Option::is_some) && MENU.last().is_some_and(Option::is_some));
        assert!(MENU.windows(2).all(|w| w[0].is_some() || w[1].is_some()));
    }

    /// The menu as shown in state `s`: its commands, `None` for a separator.
    fn shown(s: State) -> Vec<Option<Command>> {
        (0..MENU.len()).filter(|&i| visible(i, s)).map(|i| MENU[i]).collect()
    }

    #[test]
    fn lock_is_offered_with_a_pin_and_locked_leaves_show_and_exit() {
        use Command::*;
        let open = State { window_visible: true, locked: false, has_pin: false };
        assert_eq!(
            shown(open),
            [
                Some(Toggle),
                None,
                Some(AddTorrent),
                Some(AddUrl),
                None,
                Some(StartAll),
                Some(StopAll),
                None,
                Some(Limit(true)),
                Some(Limit(false)),
                None,
                Some(Exit)
            ]
        );
        let pin = State { has_pin: true, ..open };
        assert_eq!(shown(pin)[10..], [None, Some(Lock), Some(Exit)]);
        // locked: no separator left over between the two
        let locked = State { window_visible: false, locked: true, has_pin: true };
        assert_eq!(shown(locked), [Some(Toggle), None, Some(Exit)]);
        // past the end: nothing
        assert!(!visible(MENU.len(), pin));
        // every state: no separator first, last or twice in a row
        for window_visible in [false, true] {
            for locked in [false, true] {
                for has_pin in [false, true] {
                    let s = shown(State { window_visible, locked, has_pin });
                    assert!(s.first().is_some_and(Option::is_some) && s.last().is_some_and(Option::is_some));
                    assert!(s.windows(2).all(|w| w[0].is_some() || w[1].is_some()), "{s:?}");
                    assert_eq!(s.contains(&Some(Lock)), has_pin && !locked);
                    assert_eq!(s.contains(&Some(Limit(true))), !locked);
                }
            }
        }
    }

    /// The presets, after a configured limit that is no preset when `custom`.
    fn limit_menu(note: bool, custom: bool) -> limits::Menu {
        let choice = |bytes| limits::Choice { text: String::new(), bytes, checked: false };
        let presets = rookparcel_frontend::actions::LIMITS.iter().map(|kb| choice(kb * 1024));
        limits::Menu {
            download: true,
            choices: custom.then(|| choice(7 * 1024 + 3)).into_iter().chain(presets).collect(),
            enabled: !note,
            note: note.then_some("Scheduler: limited"),
            custom: "&Custom...",
        }
    }

    #[test]
    fn limit_ids_are_apart_from_the_menu_and_read_back() {
        let most = rookparcel_frontend::actions::LIMITS.len() + 1;
        for download in [true, false] {
            let m = limit_menu(true, true);
            let ids: Vec<i32> = limit_entries(&m).into_iter().map(|e| limit_id(download, e)).collect();
            assert_eq!(ids.len(), most + 3);
            for (e, id) in limit_entries(&m).into_iter().zip(&ids) {
                assert!(*id as usize > MENU.len());
                assert_eq!(limit_entry(*id), Some((download, e)));
            }
            // no two the same, nor shared with the other submenu
            let other: Vec<i32> = limit_entries(&m).into_iter().map(|e| limit_id(!download, e)).collect();
            assert!(ids.iter().all(|id| !other.contains(id)));
            assert_eq!(ids.iter().collect::<HashSet<_>>().len(), ids.len());
        }
        for id in 0..=MENU.len() as i32 {
            assert_eq!(limit_entry(id), None);
        }
    }

    #[test]
    fn the_limit_submenu_has_the_note_only_while_the_scheduler_limits() {
        use LimitEntry::*;
        let n = rookparcel_frontend::actions::LIMITS.len();
        let presets: Vec<LimitEntry> = (1..=n).map(Choice).collect();
        let e = limit_entries(&limit_menu(false, false));
        assert_eq!(e, [presets.clone(), vec![Separator, Custom]].concat());
        let e = limit_entries(&limit_menu(true, false));
        assert_eq!(e, [vec![Note], presets.clone(), vec![Separator, Custom]].concat());
        // a limit that is no preset comes first, and the presets keep their ids
        let e = limit_entries(&limit_menu(false, true));
        assert_eq!(e, [vec![Choice(0)], presets, vec![Separator, Custom]].concat());
    }
}
