//! The detail tabs (General, Trackers, Peers, Pieces, Files, Speed, Logger) in the main
//! window's `NSTabView` (docs/MACOS_GUI.md, slice D), drawn from `Core::detail` for the first
//! selected torrent.
//!
//! - [`install`] puts each tab's view into the window's tab view and selects the tab kept in
//!   the preferences (`ui.tab`).
//! - [`show_tab`] (the tab view's delegate) tells `Core`, which then asks the engine for that
//!   tab's data only, and keeps the choice.
//! - [`refresh`] redraws the tab on screen (`app::apply` after `Events::detail`, and after a
//!   selection change).
//! - [`find`]: Edit > Find in the Files tab goes to its filter.
//! - [`run`] and [`state`]: the Files tab's commands (its filter, its menu and its View
//!   pull-down's Tree View and Show Piece Bars).
//! - [`run_peers`]: the Peers tab's (D82: Resolve Countries in its menu and under its View
//!   pull-down, the DB-IP link under it while countries are shown).
//! - `view_button`: the View pull-down at the left of the strip over the Files and Peers tabs.
//!
//! Every read of `Core` is a shared borrow ([`crate::app::peek`]) dropped before AppKit is
//! called; changes go through `with_core` and `app::apply`.

pub mod files;
pub mod general;
pub mod pieces;
pub mod speed;
pub mod tables;

use std::cell::RefCell;
use std::rc::Rc;

use objc2::MainThreadMarker;
use objc2::MainThreadOnly;
use objc2::rc::Retained;
use objc2_app_kit::{NSMenuItem, NSPopUpButton, NSView, NSWindow};
use objc2_foundation::NSRect;
use rookparcel_frontend::detail::Tab;
use rookparcel_frontend::tr;

use crate::app::{apply, peek, with_core};
use crate::canvas::RPCanvas;
use crate::commands::Command;
use crate::menu::{self, Item};
use crate::ui::{self, layout};
use crate::window::Ui;

/// The tabs' views.
struct Tabs {
    general: general::General,
    trackers: tables::Table,
    peers: tables::Table,
    /// The Peers table with the DB-IP attribution under it (D82).
    peers_page: tables::PeersPage,
    pieces: pieces::Pieces,
    files: files::Files,
    speed: Retained<RPCanvas>,
    logger: tables::Table,
}

thread_local! {
    static TABS: RefCell<Option<Rc<Tabs>>> = const { RefCell::new(None) };
}

fn tabs() -> Option<Rc<Tabs>> {
    TABS.with(|t| t.borrow().clone())
}

/// A tab item's view: a plain view the tab view sizes (by its frame), holding `content` pinned
/// to its edges.
fn page(content: &NSView, mtm: MainThreadMarker) -> Retained<NSView> {
    let page = NSView::new(mtm);
    content.setTranslatesAutoresizingMaskIntoConstraints(false);
    page.addSubview(content);
    layout::pin(content, &page, 0.0);
    page
}

/// The View pull-down at the left of the strip over the Files and Peers tabs: the tab's display
/// options (`items`, the same as at the end of its context menu), as Finder's view options sit in
/// a pull-down. The items run their commands through `RPTarget`, whose `validateMenuItem:` puts
/// their check marks as in the context menus; the button keeps its title, View.
fn view_button(items: &[Item], mtm: MainThreadMarker) -> Retained<NSPopUpButton> {
    let button = NSPopUpButton::initWithFrame_pullsDown(NSPopUpButton::alloc(mtm), NSRect::ZERO, true);
    let menu = menu::build("", items, mtm);
    // a pull-down's first item is its title, not shown in the menu
    let title = NSMenuItem::new(mtm);
    title.setTitle(&ui::ns(&ui::text(tr!(DetailView))));
    menu.insertItem_atIndex(&title, 0);
    button.setMenu(Some(&menu));
    // the check marks are the validation's, not the last item picked
    button.setAltersStateOfSelectedItem(false);
    ui::tooltip(&button, &ui::text(tr!(DetailViewTip)));
    ui::auto(&button);
    button
}

/// Builds the tabs into the window's tab view (after the window is built, before it shows
/// data) and selects the kept tab.
pub fn install(ui: &Ui) {
    let mtm = MainThreadMarker::from(&*ui.window);
    general::register();
    pieces::register();
    speed::register();
    let peers = tables::Table::peers(mtm);
    let peers_page = tables::PeersPage::new(&peers, mtm);
    let t = Tabs {
        general: general::General::new(mtm),
        trackers: tables::Table::trackers(mtm),
        peers,
        peers_page,
        pieces: pieces::Pieces::new(mtm),
        files: files::Files::new(mtm),
        speed: speed::new(mtm),
        logger: tables::Table::logger(mtm),
    };
    for tab in Tab::ALL {
        let content: Retained<NSView> = match tab {
            Tab::General => t.general.view.clone(),
            Tab::Trackers => Retained::into_super(t.trackers.scroll.clone()),
            Tab::Peers => t.peers_page.view.clone(),
            Tab::Pieces => t.pieces.view.clone(),
            Tab::Files => t.files.view.clone(),
            Tab::Speed => Retained::into_super(t.speed.clone()),
            Tab::Logger => Retained::into_super(t.logger.scroll.clone()),
        };
        let item = ui.tabs.tabViewItemAtIndex(tab.index() as isize);
        item.setView(Some(&page(&content, mtm)));
    }
    TABS.with(|s| *s.borrow_mut() = Some(Rc::new(t)));
    let tab = peek(|c| c.tab()).unwrap_or(Tab::General);
    let current = ui.tabs.selectedTabViewItem().map(|i| ui.tabs.indexOfTabViewItem(&i));
    if current != Some(tab.index() as isize) {
        // the delegate's `show_tab` follows
        ui.tabs.selectTabViewItemAtIndex(tab.index() as isize);
    }
    refresh();
}

/// The tab view shows `tab`: `Core` asks for its data (only the shown tab's), the choice is kept
/// (`ui.tab`), and the tab is drawn.
pub fn show_tab(tab: Tab) {
    apply(with_core(|c| {
        c.show_tab(tab);
        c.prefs_mut().set("ui.tab", tab.key());
        c.events()
    }));
}

/// Redraws the tab on screen from `Core::detail`.
pub fn refresh() {
    let (Some(t), Some(tab)) = (tabs(), peek(|c| c.tab())) else { return };
    match tab {
        Tab::General => t.general.refresh(),
        Tab::Trackers => t.trackers.refresh(),
        Tab::Peers => {
            t.peers_page.show_attribution(peek(|c| c.resolve_countries()).unwrap_or(false));
            t.peers.refresh();
        }
        Tab::Pieces => t.pieces.refresh(),
        Tab::Files => t.files.refresh(),
        Tab::Speed => speed::refresh(&t.speed),
        Tab::Logger => t.logger.refresh(),
    }
}

/// Edit > Find while the keyboard is in the Files tab (its list or its filter): the filter
/// takes it (`true`); otherwise the toolbar search does (`false`).
pub fn find() -> bool {
    let (Some(t), Some(ui)) = (tabs(), crate::app::ui()) else { return false };
    if peek(|c| c.tab()) != Some(Tab::Files) || !focus_in(&ui.window, &t.files.view) {
        return false;
    }
    ui.window.makeFirstResponder(Some(&t.files.filter));
    true
}

/// Whether the window's first responder is `view` or inside it (a field being edited answers
/// through its field editor, a subview of the field).
fn focus_in(window: &NSWindow, view: &NSView) -> bool {
    window.firstResponder().and_then(|r| r.downcast::<NSView>().ok()).is_some_and(|v| v.isDescendantOf(view))
}

/// The Peers tab's commands (D82): Resolve Countries, the DB-IP link.
pub fn run_peers(cmd: Command) {
    tables::run_peers(cmd);
}

/// The Files tab's commands (slice D).
pub fn run(cmd: Command) {
    if let Some(t) = tabs() {
        t.files.run(cmd);
    }
}

/// Whether one of the Files tab's commands is enabled now; `None` for the other commands.
pub fn state(cmd: Command) -> Option<(bool, Option<bool>)> {
    if !crate::commands::FILES.iter().any(|c| std::mem::discriminant(c) == std::mem::discriminant(&cmd)) {
        return None;
    }
    // Tree View carries a check mark while the tab shows the folder tree, Show Piece Bars
    // while the bars are on (D84)
    let checked = match cmd {
        Command::FilesTree => Some(peek(|c| c.detail().files_tree()).unwrap_or(true)),
        Command::FilesPieceBars => Some(peek(|c| c.detail().piece_bars()).unwrap_or(false)),
        _ => None,
    };
    Some((tabs().is_some_and(|t| t.files.state(cmd)), checked))
}
