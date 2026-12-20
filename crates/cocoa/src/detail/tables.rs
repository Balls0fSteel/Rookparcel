//! The Trackers, Peers and Logger tabs, and the table under the piece map and in the Files
//! tab: virtual tables (`table.rs`) over `Detail::rows` and `Detail::cell` with the tab's
//! columns (`Tab::columns`). Trackers shows each tracker's status icon before its URL; Peers,
//! while peer countries are on (D82), each peer's flag before its address, and DB-IP's
//! attribution under the table, the View pull-down over it ([`PeersPage`]); the Logger is one
//! column, scrolled to its newest line while it was at the end.
//!
//! Every table but the Logger's has the header's menu (issue #24): each column of the tab ticked
//! on or off (the first checked and disabled) and the columns dragged into another order; both
//! are kept (`detail::hidden_key`, `order_key`; [`prepare`], [`on_layout`]).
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
    ColumnDef, FileSort, PEER_DL_COLUMN, PEER_PORT_COLUMN, Tab, column_defs, column_is_required,
    column_order_pref_of, configurable, file_sort_pref, full_column_order, order_key, sort_key,
};
use rookparcel_frontend::{lang, tr};

use rookparcel_frontend::app::Core;

use crate::app::{apply, peek, with_core};
use crate::commands::Command;
use crate::images;
use crate::menu;
use crate::table::{
    self, Align, CellKind, CellValue, ColumnSpec, ColumnState, Hooks, RPTableSource, RPTableView, TableKind,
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
    pub fn new(tab: Tab, mut specs: Vec<ColumnSpec>, mut hooks: Hooks, mtm: MainThreadMarker) -> Table {
        let ready = configurable(tab).then(|| prepare(tab, &mut specs, &mut hooks));
        let (scroll, view, source) =
            table::table(TableKind(tab.key(), lang::text(tab.title())), specs, hooks, None, mtm);
        if let Some(ready) = ready {
            ready.finish(&source);
        }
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
        // the Port and Peer dl. columns are in the header's menu as the others; it and Show
        // Port Column and Show Peer Download Speed switch the same ([`on_layout`])
        Table::sortable(Tab::Peers, specs, hooks, mtm)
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
        self.sorted(sort);
        // the rest of what the change asks for; this tab's refresh finds nothing moved
        apply(with_core(|c| c.events()));
    }

    /// The tab's sort is now `sort` (a header click, or the sorted column went): the header
    /// shows it, every row reloads with the selection on the same trackers or peers, its first
    /// row scrolled into view.
    fn sorted(&self, sort: Option<FileSort>) {
        let tab = self.tab;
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

// ---- the column menu and the column order (issue #24) ----

/// Whether tab `tab`'s table shows model column `col` now: the Peers tab's Port and Peer dl.
/// columns and the Files tab's piece bars by their own switches (`Detail::column_shown`), the
/// others unless the tab's list of hidden columns (`hidden_key`) names them.
pub fn column_shown(c: &Core, tab: Tab, col: usize) -> bool {
    c.detail().column_shown(tab, col)
}

/// Whether the kept sort `sort` of `tab` is by a column the tab hides: it is not restored.
pub fn sort_is_hidden(c: &Core, tab: Tab, sort: Option<FileSort>) -> bool {
    sort.is_some_and(|(col, _)| configurable(tab) && !column_shown(c, tab, col))
}

/// What a change of a table's layout (a column shown, hidden or dragged) changes in what is kept.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct LayoutChange {
    /// The same for the columns' order.
    pub order: Option<Option<String>>,
    /// The columns the header's menu turned on or off (`Core::set_column_shown` keeps them).
    pub toggles: Vec<(usize, bool)>,
}

/// What `layout` (the table's columns left to right with their visibility) changes against the
/// kept `order_saved`; `shown_now(col)` says whether the model shows a column now.
pub fn layout_change(
    tab: Tab,
    layout: &[ColumnState],
    order_saved: Option<&str>,
    shown_now: &dyn Fn(usize) -> bool,
) -> LayoutChange {
    let n = column_defs(tab, true).len();
    let mut out = LayoutChange::default();
    for &(i, _, visible) in layout.iter().filter(|&&(i, _, _)| i < n && !column_is_required(tab, i)) {
        if visible != shown_now(i) {
            out.toggles.push((i, visible));
        }
    }
    let shown: Vec<usize> = layout.iter().filter(|&&(i, _, v)| v && i < n).map(|&(i, _, _)| i).collect();
    let order = column_order_pref_of(tab, &shown, order_saved);
    if order.as_deref() != order_saved {
        out.order = Some(order);
    }
    out
}

/// A detail table being built: its layout hook ignores what the building does until
/// [`Ready::finish`] has put the columns in their kept order.
pub struct Ready {
    tab: Tab,
    done: Rc<Cell<bool>>,
}

impl Ready {
    /// Puts the table's columns in the order kept for the tab and lets its layout hook work.
    pub fn finish(self, source: &RPTableSource) {
        let tab = self.tab;
        let order = peek(|c| full_column_order(tab, true, order_key(tab).and_then(|k| c.prefs().get(k))))
            .unwrap_or_default();
        source.set_column_order(&order);
        self.done.set(true);
    }
}

/// Makes `specs` the tab's configurable columns: each shown or hidden as kept, all but the first
/// in the header's menu (the first listed, checked and disabled), and `hooks.layout` keeping
/// what the menu and dragging change. [`Ready::finish`] follows once the table exists.
pub fn prepare(tab: Tab, specs: &mut [ColumnSpec], hooks: &mut Hooks) -> Ready {
    let shown: Vec<bool> =
        (0..specs.len()).map(|i| peek(|c| column_shown(c, tab, i)).unwrap_or(true)).collect();
    for (i, s) in specs.iter_mut().enumerate() {
        s.visible = shown[i];
        s.hideable = !column_is_required(tab, i);
        s.pinned = column_is_required(tab, i);
    }
    let done = Rc::new(Cell::new(false));
    let d = done.clone();
    hooks.layout = Some(Box::new(move |layout| {
        if d.get() {
            on_layout(tab, &layout);
        }
    }));
    Ready { tab, done }
}

/// A column of tab `tab`'s table was shown, hidden or moved (or resized: nothing changes then):
/// the new lists are kept, the switches of the columns that have their own are turned, and a sort
/// by a column that went is dropped (the header and the rows show it).
fn on_layout(tab: Tab, layout: &[ColumnState]) {
    let Some(change) = peek(|c| {
        layout_change(tab, layout, order_key(tab).and_then(|k| c.prefs().get(k)), &|i| {
            c.detail().column_shown(tab, i)
        })
    }) else {
        return;
    };
    if change == LayoutChange::default() {
        return;
    }
    let sort_before = peek(|c| c.detail().sort_of(tab)).flatten();
    let sort_dropped = with_core(|c| {
        let set = |key: Option<&str>, v: Option<String>, c: &mut Core| {
            let Some(key) = key else { return };
            match v {
                Some(v) => c.prefs_mut().set(key, v),
                None => c.prefs_mut().remove(key),
            }
        };
        if let Some(v) = change.order {
            set(order_key(tab), v, c);
        }
        for &(col, on) in &change.toggles {
            c.set_column_shown(tab, col, on);
        }
        // a sort by a column that is hidden now goes back to the rows' own order
        let mut dropped = false;
        if let (Some(key), Some(sort)) = (sort_key(tab), c.detail().sort_of(tab)) {
            if !column_shown(c, tab, sort.0) {
                c.set_sort_of(tab, None);
                c.prefs_mut().remove(key);
                dropped = true;
            }
        }
        c.save_prefs();
        dropped || c.detail().sort_of(tab) != sort_before
    })
    .unwrap_or(false);
    if let Some(t) = super::tabs() {
        let sort = peek(|c| c.detail().sort_of(tab)).flatten();
        match tab {
            Tab::Trackers if sort_dropped => t.trackers.sorted(sort),
            Tab::Peers => {
                if sort_dropped {
                    t.peers.sorted(sort);
                }
                // the IP column shows the ports while the Port column is off
                t.peers.source.reload_visible();
            }
            Tab::Files if sort_dropped => t.files.show_sort(sort),
            _ => {}
        }
    }
    apply(with_core(|c| c.events()));
}

#[cfg(test)]
mod tests {
    use super::*;
    use rookparcel_frontend::detail::FILE_PIECE_BAR_COLUMN;

    fn layout(order: &[usize], hidden: &[usize]) -> Vec<ColumnState> {
        order.iter().map(|&i| (i, 80.0, !hidden.contains(&i))).collect()
    }

    /// The change for `layout`, the model showing every column but `model_hidden`.
    fn change(
        tab: Tab,
        order: &[usize],
        hidden: &[usize],
        order_saved: Option<&str>,
        model_hidden: &[usize],
    ) -> LayoutChange {
        layout_change(tab, &layout(order, hidden), order_saved, &|i| !model_hidden.contains(&i))
    }

    #[test]
    fn nothing_changed_keeps_nothing() {
        // the Trackers tab as it starts, and a resize of it
        let all = [0, 1, 2, 3, 4, 5];
        assert_eq!(change(Tab::Trackers, &all, &[], None, &[]), LayoutChange::default());
        // the Peers tab starts with its Port column after the IP column and Peer dl. last
        let peers = [0, 9, 1, 2, 3, 4, 5, 6, 7, 8, 10];
        assert_eq!(change(Tab::Peers, &peers, &[], None, &[]), LayoutChange::default());
    }

    #[test]
    fn the_menu_toggles_a_column_and_the_drag_orders_the_rest() {
        let c = change(Tab::Trackers, &[0, 1, 2, 3, 4, 5], &[3], None, &[]);
        assert_eq!(c.toggles, [(3, false)]);
        assert_eq!(c.order, None, "the shown ones are in the default order");
        // back on
        let c = change(Tab::Trackers, &[0, 1, 2, 3, 4, 5], &[], None, &[3]);
        assert_eq!(c.toggles, [(3, true)]);
        // a drag while column 3 is hidden: it keeps its place after the column it followed
        let c = change(Tab::Trackers, &[0, 2, 1, 3, 4, 5], &[3], None, &[3]);
        assert!(c.toggles.is_empty());
        assert_eq!(c.order.as_ref().and_then(|o| o.as_deref()), Some("0,2,3,1,4,5"));
        // dragged back into the default order: the key goes
        let c = change(Tab::Trackers, &[0, 1, 2, 3, 4, 5], &[], Some("0,2,1,3,4,5"), &[]);
        assert_eq!(c.order, Some(None));
    }

    #[test]
    fn the_first_column_cannot_go_and_the_switches_are_toggles_too() {
        // a layout that says the first column is hidden changes nothing
        assert_eq!(change(Tab::Pieces, &[0, 1, 2, 3, 4], &[0], None, &[]), LayoutChange::default());
        // the Peers tab's Port column off in the menu
        let peers = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10];
        assert_eq!(
            change(Tab::Peers, &peers, &[PEER_PORT_COLUMN], None, &[]).toggles,
            [(PEER_PORT_COLUMN, false)]
        );
        // the piece bars on in the Files tab's menu
        let files = [0, 1, 2, 3, 4, 5, 6, 7];
        let c = change(Tab::Files, &files, &[], None, &[FILE_PIECE_BAR_COLUMN]);
        assert_eq!(c.toggles, [(FILE_PIECE_BAR_COLUMN, true)]);
        // and nothing when the model already says so
        let c = change(Tab::Files, &files, &[7], None, &[FILE_PIECE_BAR_COLUMN]);
        assert!(c.toggles.is_empty());
    }

    #[test]
    fn a_saved_list_is_normalised_by_the_first_change() {
        // an order naming a stray column or the default order written out is rewritten
        let c = change(Tab::Trackers, &[0, 1, 2, 3, 4, 5], &[], Some("0,1,2,3,4,5"), &[]);
        assert_eq!(c.order, Some(None));
    }
}
