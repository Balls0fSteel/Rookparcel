//! The Trackers, Peers and Logger tabs, and the table under the piece map and in the Files
//! tab: virtual tables (`table.rs`) over `Detail::rows` and `Detail::cell` with the tab's
//! columns (`Tab::columns`). Trackers shows each tracker's status icon before its URL; Peers,
//! while peer countries are on (D82), each peer's flag before its address, and DB-IP's
//! attribution under the table, the View pull-down over it ([`PeersPage`]); the Logger is one
//! column, scrolled to its newest line while it was at the end.
//!
//! A click on a Trackers or Peers column's header sorts by it (D78, `Core::toggle_sort_of`):
//! the column's natural direction, reversed, then the engine's order (no indicator); the sort
//! is kept (`detail::sort_key`) and the header's indicator is always the model's. The
//! selection stays on the same trackers and peers when their rows move (a header click, an
//! update of a sorted list, a peer coming or going): `Detail::row_keys` taken at each
//! selection change, found again with `Detail::rows_of_keys` at each refresh.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSColor, NSFont, NSLayoutConstraint, NSScrollView, NSStackView, NSTableViewColumnAutoresizingStyle,
    NSView,
};
use rookparcel_core::TorrentId;
use rookparcel_frontend::detail::{
    ColumnDef, FileSort, PEER_DL_COLUMN, PEER_PORT_COLUMN, Tab, file_sort_pref, peer_columns_shown, sort_key,
};
use rookparcel_frontend::{lang, tr};

use crate::app::{apply, peek, with_core};
use crate::commands::Command;
use crate::images;
use crate::menu;
use crate::table::{
    self, Align, CellKind, CellValue, ColumnSpec, Hooks, RPTableSource, RPTableView, TableKind,
};
use crate::ui::{self, layout};

/// One detail table and what it showed last.
pub struct Table {
    pub scroll: Retained<NSScrollView>,
    pub view: Retained<RPTableView>,
    pub source: Retained<RPTableSource>,
    tab: Tab,
    /// The rows at the last refresh.
    rows: Cell<usize>,
    /// The torrent at the last refresh.
    shown: Cell<Option<TorrentId>>,
    /// A sortable tab's selection by what its rows show (`Detail::row_keys`), as of its last
    /// change; `None` for a tab that does not sort.
    keys: Option<Rc<RefCell<Vec<String>>>>,
}

/// The column specs of a tab's columns (titles from the string table, widths, alignment).
pub fn specs(defs: &[ColumnDef]) -> Vec<ColumnSpec> {
    defs.iter()
        .enumerate()
        .map(|(i, &(title, width, right))| {
            let mut s = ColumnSpec::text(&format!("c{i}"), &ui::text(lang::text(title)), f64::from(width));
            s.align = if right { Align::Right } else { Align::Left };
            // the first column (name, address, message) stays
            s.hideable = i > 0;
            s
        })
        .collect()
}

/// The hooks of a plain detail table: its rows and text cells from `Detail`.
pub fn hooks(tab: Tab) -> Hooks {
    Hooks::flat(
        move || peek(|c| c.detail().rows(tab)).unwrap_or(0),
        move |row, col, _dark| {
            peek(|c| CellValue::Text(c.detail().cell(tab, row as usize, col))).unwrap_or(CellValue::Empty)
        },
    )
}

impl Table {
    pub fn new(tab: Tab, specs: Vec<ColumnSpec>, hooks: Hooks, mtm: MainThreadMarker) -> Table {
        let (scroll, view, source) = table::table(TableKind(tab.key()), specs, hooks, None, mtm);
        Table { scroll, view, source, tab, rows: Cell::new(0), shown: Cell::new(None), keys: None }
    }

    /// A Trackers or Peers table: its columns sort by a header click ([`Table::sort_clicked`]),
    /// its header shows the model's sort, and its selection is kept by what the rows show.
    fn sortable(tab: Tab, mut specs: Vec<ColumnSpec>, mut hooks: Hooks, mtm: MainThreadMarker) -> Table {
        for s in &mut specs {
            s.sortable = true;
        }
        hooks.sort_click = Some(Box::new(move |col| sort_clicked(tab, col)));
        let keys = Rc::new(RefCell::new(Vec::new()));
        let k = keys.clone();
        hooks.selection = Some(Box::new(move |ids| {
            let rows: Vec<usize> = ids.iter().map(|&r| r as usize).collect();
            *k.borrow_mut() = peek(|c| c.detail().row_keys(tab, &rows)).unwrap_or_default();
        }));
        let mut t = Table::new(tab, specs, hooks, mtm);
        t.keys = Some(keys);
        t.show_sort(peek(|c| c.detail().sort_of(tab)).flatten());
        t
    }

    /// The Trackers tab: the status icon before each URL.
    pub fn trackers(mtm: MainThreadMarker) -> Table {
        let mut specs = specs(Tab::Trackers.columns());
        specs[0].kind = CellKind::IconText;
        let mut hooks = hooks(Tab::Trackers);
        hooks.cell = Box::new(|row, col, dark| {
            peek(|c| {
                let d = c.detail();
                // the DHT, LSD and PeX rows first (issue #16), then the trackers
                let Some(icon) = d.tracker_row_icon(row as usize) else { return CellValue::Empty };
                let text = d.cell(Tab::Trackers, row as usize, col);
                if col == 0 {
                    CellValue::IconText(Some(images::state(icon, dark)), text)
                } else {
                    CellValue::Text(text)
                }
            })
            .unwrap_or(CellValue::Empty)
        });
        Table::sortable(Tab::Trackers, specs, hooks, mtm)
    }

    /// The Peers tab: while peer countries are on (D82), each address has its country's flag
    /// before it (room left empty for an address of no country, or until the list is there);
    /// off, the addresses start at the edge as before. Its context menu has Resolve Countries
    /// and Show Port Column. The Port column (issue #18) and Peer dl. (issue #17) are the last
    /// specs, the one shown after the IP column, the other last, while they are on, hidden while
    /// they are off ([`Table::show_port_column`], [`Table::show_dl_column`]).
    pub fn peers(mtm: MainThreadMarker) -> Table {
        let mut specs = specs(Tab::Peers.columns());
        specs[0].kind = CellKind::OptionalIcon;
        // Show Port Column turns it on and off, not the header's menu: off, the IP column
        // shows the ports
        specs[PEER_PORT_COLUMN].hideable = false;
        // and Show Peer Download Speed this one, so the menus and the column agree
        specs[PEER_DL_COLUMN].hideable = false;
        let mut hooks = hooks(Tab::Peers);
        hooks.cell = Box::new(|row, col, _dark| {
            peek(|c| {
                let d = c.detail();
                let text = d.cell(Tab::Peers, row as usize, col);
                if col == 0 && c.resolve_countries() {
                    CellValue::IconText(d.peer_country(row as usize).map(images::flag), text)
                } else {
                    CellValue::Text(text)
                }
            })
            .unwrap_or(CellValue::Empty)
        });
        hooks.menu =
            Some(Box::new(|_rows| Some(menu::build("", &menu::peer_items(), MainThreadMarker::new()?))));
        let t = Table::sortable(Tab::Peers, specs, hooks, mtm);
        t.source.set_column_order(&peer_columns_shown(true, true));
        t.show_port_column(peek(|c| c.detail().peer_port_column()).unwrap_or(true));
        t.show_dl_column(peek(|c| c.detail().peer_dl_column()).unwrap_or(true));
        t
    }

    /// Shows or hides the Peers tab's Peer dl. column (issue #17); the header's indicator shows
    /// the sort that is left.
    pub fn show_dl_column(&self, on: bool) {
        self.source.set_column_visible(PEER_DL_COLUMN, on);
        self.show_sort(peek(|c| c.detail().sort_of(self.tab)).flatten());
    }

    /// Shows or hides the Peers tab's Port column (issue #18) and redraws the IP column, which
    /// shows the ports while it is hidden; the header's indicator shows the sort that is left.
    pub fn show_port_column(&self, on: bool) {
        self.source.set_column_visible(PEER_PORT_COLUMN, on);
        self.show_sort(peek(|c| c.detail().sort_of(self.tab)).flatten());
        self.source.reload_visible();
    }

    /// The Logger: one column across the width, no header.
    pub fn logger(mtm: MainThreadMarker) -> Table {
        let t = Table::new(Tab::Logger, specs(Tab::Logger.columns()), hooks(Tab::Logger), mtm);
        t.view.setHeaderView(None);
        t.view.setUsesAlternatingRowBackgroundColors(false);
        t.view
            .setColumnAutoresizingStyle(NSTableViewColumnAutoresizingStyle::LastColumnOnlyAutoresizingStyle);
        t.scroll.setHasHorizontalScroller(false);
        t.view.sizeLastColumnToFit();
        t
    }

    /// The selected rows.
    pub fn selected(&self) -> Vec<usize> {
        self.source.selected().into_iter().map(|r| r as usize).collect()
    }

    /// Drops the selection (the rows mean other files now).
    pub fn deselect(&self) {
        self.source.select(&[]);
    }

    /// Shows the rows `Detail` has now: another torrent starts at the top with nothing
    /// selected, a changed count reloads every row, else the rows on screen are redrawn. A
    /// sortable tab's selection follows its trackers or peers to the rows they show now (one
    /// gone leaves it), without scrolling.
    pub fn refresh(&self) {
        let Some((n, id)) = peek(|c| (c.detail().rows(self.tab), c.detail().id)) else { return };
        let before = self.rows.replace(n);
        let kept = self.keys.as_ref().map(|k| k.borrow().clone()).filter(|k| !k.is_empty());
        if self.shown.replace(id) != id {
            self.source.select(&[]);
            self.source.reload_keep_selection();
            if n > 0 {
                self.view.scrollRowToVisible(0);
            }
        } else if let Some(keys) = kept {
            let mut rows = peek(|c| c.detail().rows_of_keys(self.tab, &keys)).unwrap_or_default();
            rows.sort_unstable();
            let ids: Vec<u64> = rows.iter().map(|&r| r as u64).collect();
            if n != before {
                self.source.reload_select(&ids);
            } else {
                self.source.reload_visible();
                if table::rows_of_set(&self.view.selectedRowIndexes()) != rows {
                    self.source.select(&ids);
                }
            }
        } else if n != before {
            // the Logger follows its newest line while it was at the end
            let range = self.view.rowsInRect(self.view.visibleRect());
            let at_end = range.location + range.length >= before;
            self.source.reload_keep_selection();
            if self.tab == Tab::Logger && at_end && n > 0 {
                self.view.scrollRowToVisible(n as isize - 1);
            }
        } else {
            self.source.reload_visible();
        }
    }

    /// The header's sort indicator for `sort` (`None`: none, the engine's order).
    fn show_sort(&self, sort: Option<FileSort>) {
        self.source.set_sort(sort.map(|(col, desc)| (col, !desc)));
    }

    /// A click on the header of column `col`: the next sort of the column's cycle, kept in the
    /// preferences and shown by the header's indicator; every row reloads with the selection on
    /// the same trackers or peers, its first row scrolled into view.
    fn sort_clicked(&self, col: usize) {
        let tab = self.tab;
        let Some(key) = sort_key(tab) else { return };
        let sort = with_core(|c| {
            let sort = c.toggle_sort_of(tab, col);
            match file_sort_pref(sort) {
                Some(v) => c.prefs_mut().set(key, v),
                None => c.prefs_mut().remove(key),
            }
            sort
        });
        let Some(sort) = sort else { return };
        // AppKit's own change of the descriptors (the clicked column reversed, or put first)
        // gives way to the model's
        self.show_sort(sort);
        let keys = self.keys.as_ref().map(|k| k.borrow().clone()).unwrap_or_default();
        let Some((mut rows, n)) = peek(|c| (c.detail().rows_of_keys(tab, &keys), c.detail().rows(tab)))
        else {
            return;
        };
        rows.sort_unstable();
        let ids: Vec<u64> = rows.iter().map(|&r| r as u64).collect();
        self.rows.set(n);
        self.source.reload_select(&ids);
        if let Some(&first) = rows.first() {
            self.view.scrollRowToVisible(first as isize);
        }
        // the rest of what the change asks for; this tab's refresh finds nothing moved
        apply(with_core(|c| c.events()));
    }
}

/// DB-IP's site, which the attribution links to.
const DB_IP_URL: &str = "https://db-ip.com";

/// The Peers tab's page: a strip over its table with the View pull-down (Resolve Countries, as in
/// the table's menu), the table, and under it while peer countries are on the line the country
/// data's licence (CC BY 4.0) asks for, "IP Geolocation by DB-IP", a link to DB-IP.
pub struct PeersPage {
    pub view: Retained<NSView>,
    /// The attribution line under the table.
    bar: Retained<NSStackView>,
    /// The table's bottom on the page's (no line) or on the line's top.
    to_bottom: Retained<NSLayoutConstraint>,
    to_bar: Retained<NSLayoutConstraint>,
}

impl PeersPage {
    pub fn new(table: &Table, mtm: MainThreadMarker) -> PeersPage {
        let view = NSView::new(mtm);
        // the strip at the top, as the Files tab's: View ▾ at its left
        let view_button = super::view_button(&menu::peer_items(), mtm);
        let strip_spacer = layout::spacer(mtm);
        let strip = layout::hstack(&[&view_button, &strip_spacer], mtm);
        layout::insets(&strip, 4.0, 8.0, 4.0, 6.0);
        view.addSubview(&strip);
        let scroll = &table.scroll;
        scroll.setTranslatesAutoresizingMaskIntoConstraints(false);
        view.addSubview(scroll);
        // a link: borderless, small, in the link colour, as the status bar's update notice
        let link = ui::button(&ui::text(tr!(GeoipAttribution)), Command::GeoipLink, mtm);
        link.setBordered(false);
        link.setFont(Some(&NSFont::systemFontOfSize(NSFont::smallSystemFontSize())));
        link.setContentTintColor(Some(&NSColor::linkColor()));
        ui::tooltip(&link, DB_IP_URL);
        let spacer = layout::spacer(mtm);
        let bar = layout::hstack(&[&spacer, &link], mtm);
        layout::insets(&bar, 2.0, 8.0, 2.0, 8.0);
        view.addSubview(&bar);
        layout::activate(&[
            strip.topAnchor().constraintEqualToAnchor(&view.topAnchor()),
            strip.leadingAnchor().constraintEqualToAnchor(&view.leadingAnchor()),
            strip.trailingAnchor().constraintEqualToAnchor(&view.trailingAnchor()),
            scroll.topAnchor().constraintEqualToAnchor(&strip.bottomAnchor()),
            scroll.leadingAnchor().constraintEqualToAnchor(&view.leadingAnchor()),
            scroll.trailingAnchor().constraintEqualToAnchor(&view.trailingAnchor()),
            bar.leadingAnchor().constraintEqualToAnchor(&view.leadingAnchor()),
            bar.trailingAnchor().constraintEqualToAnchor(&view.trailingAnchor()),
            bar.bottomAnchor().constraintEqualToAnchor(&view.bottomAnchor()),
        ]);
        let to_bottom = scroll.bottomAnchor().constraintEqualToAnchor(&view.bottomAnchor());
        let to_bar = scroll.bottomAnchor().constraintEqualToAnchor(&bar.topAnchor());
        let page = PeersPage { view, bar, to_bottom, to_bar };
        // off by default: no line
        page.bar.setHidden(true);
        page.to_bottom.setActive(true);
        page.show_attribution(peek(|c| c.resolve_countries()).unwrap_or(false));
        page
    }

    /// Shows the attribution line under the table while peer countries are on.
    pub fn show_attribution(&self, on: bool) {
        if self.bar.isHidden() != on {
            return;
        }
        // the one going away first: both at once would contradict each other
        if on {
            self.to_bottom.setActive(false);
            self.to_bar.setActive(true);
        } else {
            self.to_bar.setActive(false);
            self.to_bottom.setActive(true);
        }
        self.bar.setHidden(!on);
    }
}

/// The Peers tab's commands (D82): its menu's Resolve Countries switches peer countries on or
/// off (stored, put into effect, the tab redrawn; an open Preferences window shows it too), its
/// link opens DB-IP's site.
pub fn run_peers(cmd: Command) {
    match cmd {
        Command::ResolveCountries => {
            apply(with_core(|c| {
                let on = !c.resolve_countries();
                c.set_resolve_countries(on)
            }));
            crate::prefs::options_changed();
        }
        Command::GeoipLink => crate::mac::about::open_url(DB_IP_URL),
        // issue #18: kept by the core (with the sort it leaves), the column shown or hidden
        Command::PeersPortColumn => {
            let on = !peek(|c| c.detail().peer_port_column()).unwrap_or(true);
            if with_core(|c| c.set_peer_port_column(on)) != Some(true) {
                return;
            }
            if let Some(t) = super::tabs() {
                t.peers.show_port_column(on);
            }
            apply(with_core(|c| c.events()));
        }
        // issue #17: the same for the Peer dl. column
        Command::PeersDlColumn => {
            let on = !peek(|c| c.detail().peer_dl_column()).unwrap_or(true);
            if with_core(|c| c.set_peer_dl_column(on)) != Some(true) {
                return;
            }
            if let Some(t) = super::tabs() {
                t.peers.show_dl_column(on);
            }
            apply(with_core(|c| c.events()));
        }
        _ => {}
    }
}

/// A click on the header of column `col` of the Trackers or the Peers tab.
fn sort_clicked(tab: Tab, col: usize) {
    let Some(t) = super::tabs() else { return };
    match tab {
        Tab::Trackers => t.trackers.sort_clicked(col),
        Tab::Peers => t.peers.sort_clicked(col),
        _ => {}
    }
}
