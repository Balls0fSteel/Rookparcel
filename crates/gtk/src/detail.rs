//! The detail tabs under the torrent list, as in the Win32 client: General, Trackers, Peers,
//! Pieces, Files, Speed and Logger, drawn from the frontend's [`Detail`] for the selected
//! torrent. Trackers, Peers, Files and Logger are [`Table`]s; General is a grid of labels
//! under two drawn bars; Pieces is the piece map over the list of pieces being downloaded;
//! Speed is the 600-second graph. Files shows the torrent's folder tree (D62) or, with Tree
//! View off, 2.2.1's plain list of paths. While peer countries are on (D82), Peers draws each
//! peer's flag before its address, as µTorrent did, over DB-IP's credit. A strip over the Files
//! and the Peers list holds View ▾ at its left: the tab's display options, as in its right-click
//! menu.
//!
//! The widgets read the data through a [`Peek`] at the application state when they draw, so
//! only the tab on screen costs anything.

use std::ops::Range;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib};
use rookparcel_core::TorrentStatus;
use rookparcel_frontend::detail::{
    self, BlockKind, Detail, FILE_COLUMNS_WITH_BARS, FILE_PIECE_BAR_COLUMN, FileSort, PEER_DL_COLUMN,
    PEER_PORT_COLUMN, PIECE_BLOCKS_COLUMN, PIECE_COLUMNS, PRIORITIES, PieceShade, SPEED_SAMPLES, Tab,
    peer_columns_shown,
};
use rookparcel_frontend::fmt;
use rookparcel_frontend::geoip::{self, Country};
use rookparcel_frontend::icons::tab_icon;
use rookparcel_frontend::lang::{self, gtk_mnemonic};
use rookparcel_frontend::palette::DrawPalette;
use rookparcel_frontend::tr;
use rookparcel_frontend::transfer_cap::{self, Chart, SpeedGraph};

use crate::canvas::{self, Canvas, faded, fill, frame, rgb};
use crate::icons;
use crate::table::{CellImage, ContextMenu, Table};

/// DB-IP's page, which the credit under the Peers tab links to: its free country data is
/// CC BY 4.0, whose attribution goes where the results are shown (D82).
pub const DBIP_URL: &str = "https://db-ip.com";

/// Runs the callback on the detail data and the selected torrent's status (with whether the
/// user paused it), unless the application state is busy.
pub type Peek = fn(&mut Visit<'_>);

/// What a [`Peek`] runs: the data and the selected torrent's status with its Pause flag.
pub type Visit<'a> = dyn FnMut(&Detail, Option<(&TorrentStatus, bool)>) + 'a;

/// The selected torrent's Status text and the fake download check's reasons, while the check
/// held or marked it (D93): the General tab shows them, unless the application state is busy.
pub type Suspicion = fn() -> Option<(String, String)>;

/// The General tab's Comment line for the selected torrent (issue #21,
/// `frontend::detail::Detail::comment`), unless the application state is busy.
pub type Comment = fn() -> Option<(&'static str, String)>;

/// The reasons naming the file in a Files tab row, while the fake download check held or
/// marked the selected torrent (D93): the row's name gets ⚠ and they are its tooltip.
pub type FileMark = fn(usize) -> Option<String>;

fn with<R>(peek: Peek, f: impl FnOnce(&Detail, Option<(&TorrentStatus, bool)>) -> R) -> Option<R> {
    let mut f = Some(f);
    let mut out = None;
    peek(&mut |d, st| {
        if let Some(f) = f.take() {
            out = Some(f(d, st));
        }
    });
    out
}

/// The piece map's squares: padding, side, gap.
const MAP_PAD: i32 = 4;
const MAP_CELL: i32 = 9;
const MAP_GAP: i32 = 1;
/// Rows of squares drawn beyond the visible ones, above and below.
const MAP_MARGIN_ROWS: usize = 2;

pub struct Details {
    pub notebook: gtk::Notebook,
    peek: Peek,
    general: General,
    trackers: Table,
    peers: Table,
    /// "IP Geolocation by DB-IP" under the Peers list, shown while it shows countries.
    peers_credit: gtk::LinkButton,
    files: Table,
    /// The Files tab's quick filter box (D50) at its top right; the window wires its signals.
    pub files_filter: gtk::SearchEntry,
    /// "12 of 3,400 files" beside the filter box while a filter is on.
    files_count: gtk::Label,
    /// The Files tab's page: the filter bar over the list.
    files_page: gtk::Box,
    logger: Table,
    logger_scroll: gtk::ScrolledWindow,
    pieces_summary: gtk::Label,
    piece_map: Canvas,
    piece_list: Table,
    /// Pieces the map was last sized for.
    map_pieces: std::cell::Cell<usize>,
    speed: Canvas,
    /// What the Speed tab shows (D108); not saved, so it starts on the rates.
    speed_mode: Rc<std::cell::Cell<SpeedGraph>>,
    /// The daily chart for Cap and History, from the last refresh.
    speed_chart: Rc<std::cell::RefCell<Option<Chart>>>,
    /// Asks the engine for the usage history, and reads the cap's type from the settings.
    cap_hooks: std::cell::RefCell<Option<CapHooks>>,
    /// When the history was last asked for.
    history_asked: std::cell::Cell<Option<std::time::Instant>>,
}

/// What the Speed tab's Cap and History graphs need from the application.
pub struct CapHooks {
    pub post_usage_history: Box<dyn Fn()>,
    /// The setting `transfer_cap_type`.
    pub cap_type: Box<dyn Fn() -> i32>,
}

/// How often the Speed tab asks for the usage history while a daily chart is shown.
const HISTORY_EVERY: std::time::Duration = std::time::Duration::from_secs(30);

/// The General tab: a hint while nothing is selected, else the bars and the label grid.
struct General {
    stack: gtk::Stack,
    bars: [(gtk::Label, Canvas, gtk::Label); 2],
    transfer_title: gtk::Label,
    general_title: gtk::Label,
    /// (label, value) pairs in [`detail::General`]'s order: transfer, status, general, hash.
    pairs: Vec<(gtk::Label, gtk::Label)>,
    /// "Suspicious:" and the fake download check's reasons under Status, shown while it held or
    /// marked the torrent (D93).
    suspicious: (gtk::Label, gtk::Label),
    suspicion: Suspicion,
    /// "Comment:" and the `.torrent`'s comment under the hash, hidden for a torrent without one.
    comment: (gtk::Label, gtk::Label),
    comment_line: Comment,
}

/// Opens (`Some(true)`), closes (`Some(false)`) or toggles (`None`) the folder in a Files tab
/// row; true when the rows changed (the window splices them with [`Details::files_spliced`]).
pub type ExpandFolder = Rc<dyn Fn(usize, Option<bool>) -> bool>;

impl Details {
    /// `on_switch` gets the tab the user picks; `peers_menu` and `files_menu` open the Peers
    /// and the Files tab's menus; `expand` opens and closes the Files tab's folders (their
    /// arrows, Right and Left); `suspicion` gives the General tab's fake download check line,
    /// `comment` its Comment line, `file_mark` the Files tab's marks.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        peek: Peek,
        suspicion: Suspicion,
        comment: Comment,
        file_mark: FileMark,
        tab: Tab,
        on_switch: impl Fn(Tab) + 'static,
        peers_menu: ContextMenu,
        files_menu: ContextMenu,
        expand: ExpandFolder,
    ) -> Rc<Details> {
        let notebook = gtk::Notebook::new();
        notebook.set_scrollable(true);

        let general = General::new(peek, suspicion, comment);
        let text = |tab: Tab| -> crate::table::CellText {
            Rc::new(move |row, col| with(peek, |d, _| d.cell(tab, row, col)).unwrap_or_default())
        };
        // the status icon before the tracker's URL, as the Win32 tab shows it
        let status_icon: crate::table::CellIcon = Rc::new(move |row| {
            with(peek, |d, _| d.tracker_row_icon(row).map(CellImage::State))
                .flatten()
                .unwrap_or(CellImage::Blank)
        });
        let trackers = Table::with_icon(
            Tab::Trackers.columns(),
            text(Tab::Trackers),
            None,
            None,
            Some((0, status_icon)),
        );
        // the peer's flag before its address (D82)
        let flag: crate::table::CellIcon = Rc::new(move |row| {
            peer_image(with(peek, |d, _| d.peer_country(row)).flatten(), countries_shown())
        });
        let peers =
            Table::with_icon(Tab::Peers.columns(), text(Tab::Peers), None, Some(peers_menu), Some((0, flag)));
        // the Port column (issue #18) and Peer dl. (issue #17), the last by index, the one
        // after the IP column, the other last; shown or hidden by their check items
        // ([`Details::peers_port_changed`], [`Details::peers_dl_changed`])
        peers.set_column_order(&peer_columns_shown(true, true));
        let peers_credit = gtk::LinkButton::with_label(DBIP_URL, tr!(GeoipAttribution));
        peers_credit.set_halign(gtk::Align::End);
        peers_credit.set_margin_end(4);
        peers_credit.set_visible(false);
        // a strip over the list with View ▾ (Resolve Countries)
        let peers_bar = strip();
        peers_bar.append(&view_button(&self::peers_menu()));
        let peers_page = gtk::Box::new(gtk::Orientation::Vertical, 0);
        peers_page.append(&peers_bar);
        peers_page.append(&scrolled(&peers.view));
        peers_page.append(&peers_credit);
        // the folder tree (D62): indents, arrows and icons in the Name column
        let tree_row: crate::table::CellTree = Rc::new(move |row| {
            with(peek, |d, _| d.file_tree_row(row).map(|r| (r.depth, r.folder))).flatten()
        });
        let arrow: crate::table::Expand = {
            let expand = expand.clone();
            Rc::new(move |row| {
                expand(row, None);
            })
        };
        // each file's pieces in the last column while Show Piece Bars is on (D84); the column is
        // hidden while it is off, so its cells are not drawn
        let piece_bars: crate::table::CellPaint = Rc::new(move |w, s, width, height, row| {
            with(peek, |d, _| {
                if !d.piece_bars() {
                    return;
                }
                let rect = (1.0, 2.0, width - 2.0, height - 4.0);
                let inner = (rect.2 - 2.0).max(0.0) as usize;
                if inner == 0 || rect.3 <= 2.0 {
                    return;
                }
                // none for a folder row
                if let Some(runs) = d.file_piece_runs(row, inner) {
                    let pal = DrawPalette::for_dark(icons::dark());
                    canvas::piece_runs_bar(w, s, rect, &runs, pal, pal.bar_blue);
                }
            });
        });
        let files = Table::with_tree(
            &FILE_COLUMNS_WITH_BARS,
            text(Tab::Files),
            Some((FILE_PIECE_BAR_COLUMN, piece_bars)),
            Some(files_menu),
            tree_row,
            arrow,
            Rc::new(file_mark),
        );
        files.set_column_visible(FILE_PIECE_BAR_COLUMN, false);
        files.view.add_controller(folder_keys(peek, &files, expand));
        let logger = Table::new(Tab::Logger.columns(), text(Tab::Logger), None, None);
        logger.view.set_show_column_separators(false);
        let blocks: crate::table::CellPaint = Rc::new(move |w, s, width, height, row| {
            with(peek, |d, _| {
                if let Some(p) = d.partial.get(row) {
                    block_bar(w, s, (1.0, 2.0, width - 2.0, height - 4.0), p);
                }
            });
        });
        let piece_list =
            Table::new(&PIECE_COLUMNS, text(Tab::Pieces), Some((PIECE_BLOCKS_COLUMN, blocks)), None);

        let piece_map = Canvas::new(move |w, s, width, _| {
            // the scrolled window's view of the map (it sits in a viewport at y = 0), so only
            // the rows on screen get render nodes; no window yet, the whole map
            let view = w
                .ancestor(gtk::ScrolledWindow::static_type())
                .and_downcast::<gtk::ScrolledWindow>()
                .map_or((0.0, 0.0), |sw| {
                    let adj = sw.vadjustment();
                    (adj.value(), adj.page_size())
                });
            with(peek, |d, _| piece_map(w, s, width, view, d));
        });
        piece_map.set_height_for_width(move |width| {
            let n = with(peek, |d, _| d.have.as_ref().map_or(0, |h| h.len())).unwrap_or(0);
            map_height(n, width)
        });
        let pieces_summary = gtk::Label::new(None);
        pieces_summary.set_xalign(0.0);
        pieces_summary.set_ellipsize(gtk::pango::EllipsizeMode::End);
        pieces_summary.set_margin_start(8);
        pieces_summary.set_margin_top(4);
        pieces_summary.set_margin_bottom(4);
        let map_scroll = gtk::ScrolledWindow::builder()
            .child(&piece_map)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .max_content_height(160)
            .build();
        // a scroll moves the map inside its viewport without redrawing it: redraw, so the rows
        // that come into view get their squares (and when the page grows with the split)
        let adj = map_scroll.vadjustment();
        let map = piece_map.downgrade();
        adj.connect_value_changed(move |_| {
            if let Some(map) = map.upgrade() {
                map.queue_draw();
            }
        });
        let map = piece_map.downgrade();
        adj.connect_changed(move |_| {
            if let Some(map) = map.upgrade() {
                map.queue_draw();
            }
        });
        let pieces_split = gtk::Paned::new(gtk::Orientation::Vertical);
        pieces_split.set_start_child(Some(&map_scroll));
        pieces_split.set_end_child(Some(&scrolled(&piece_list.view)));
        pieces_split.set_shrink_start_child(true);
        pieces_split.set_resize_start_child(false);
        pieces_split.set_vexpand(true);
        let pieces_page = gtk::Box::new(gtk::Orientation::Vertical, 0);
        pieces_page.append(&pieces_summary);
        pieces_page.append(&pieces_split);

        let speed_mode = Rc::new(std::cell::Cell::new(SpeedGraph::Rates));
        let speed_chart: Rc<std::cell::RefCell<Option<Chart>>> = Rc::default();
        let (mode, shown) = (speed_mode.clone(), speed_chart.clone());
        let speed = Canvas::new(move |w, s, width, height| match mode.get() {
            SpeedGraph::Rates => {
                with(peek, |d, _| speed_graph(w, s, width, height, d));
            }
            _ => match &*shown.borrow() {
                Some(chart) => crate::cap_chart::paint(w, s, width, height, chart),
                None => {
                    // the cap is off: its text in the graph's place
                    let text = tr!(CapOff);
                    let line = (w.create_pango_layout(Some(text)).pixel_size().1 as f32 + 2.0).max(12.0);
                    let tw = w.create_pango_layout(Some(text)).pixel_size().0 as f32;
                    canvas::text(
                        w,
                        s,
                        text,
                        ((width - tw) / 2.0, (height - line) / 2.0, line),
                        false,
                        &w.color(),
                    );
                }
            },
        });
        speed.set_hexpand(true);
        speed.set_vexpand(true);
        // the graph's drop-down (µTorrent 2.2.1's) over the graph
        let labels: Vec<String> =
            SpeedGraph::ALL.iter().map(|g| lang::gtk_mnemonic(g.label()).replace('_', "")).collect();
        let label_refs: Vec<&str> = labels.iter().map(String::as_str).collect();
        let speed_dd = gtk::DropDown::from_strings(&label_refs);
        speed_dd.update_property(&[gtk::accessible::Property::Label(lang::text(Tab::Speed.title()))]);
        let speed_bar = strip();
        speed_bar.append(&speed_dd);
        let speed_page = gtk::Box::new(gtk::Orientation::Vertical, 0);
        speed_page.append(&speed_bar);
        speed_page.append(&speed);

        // the Files tab: a strip over the list, View ▾ (Tree View, Show Piece Bars) at its left,
        // the filter box and its count at its right
        let files_filter = gtk::SearchEntry::new();
        crate::app::fit_cue(&files_filter, tr!(FilesFilterCue));
        // every keystroke filters, as the torrent filter does (no debounce)
        files_filter.set_search_delay(0);
        let files_count = gtk::Label::new(None);
        files_count.add_css_class("dim-label");
        files_count.set_visible(false);
        // the count and the box at the strip's far end, whatever room View leaves
        let files_find = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        files_find.set_hexpand(true);
        files_find.set_halign(gtk::Align::End);
        files_find.append(&files_count);
        files_find.append(&files_filter);
        let files_bar = strip();
        files_bar.append(&view_button(&files_view_menu()));
        files_bar.append(&files_find);
        let files_page = gtk::Box::new(gtk::Orientation::Vertical, 0);
        files_page.append(&files_bar);
        files_page.append(&scrolled(&files.view));

        let logger_scroll = scrolled(&logger.view);
        for t in Tab::ALL {
            let page: gtk::Widget = match t {
                Tab::General => general.stack.clone().upcast(),
                Tab::Trackers => scrolled(&trackers.view).upcast(),
                Tab::Peers => peers_page.clone().upcast(),
                Tab::Pieces => pieces_page.clone().upcast(),
                Tab::Files => files_page.clone().upcast(),
                Tab::Speed => speed_page.clone().upcast(),
                Tab::Logger => logger_scroll.clone().upcast(),
            };
            let label = gtk::Label::with_mnemonic(&gtk_mnemonic(lang::text(t.title())));
            // the notebook switches on its tab label's mnemonic, which is now the box's
            let nb = notebook.downgrade();
            label.connect_mnemonic_activate(move |_, _| {
                if let Some(nb) = nb.upgrade() {
                    nb.set_current_page(Some(t.index() as u32));
                }
                glib::Propagation::Stop
            });
            notebook.append_page(&page, Some(&crate::icons::with_icon(tab_icon(t), &label)));
        }
        notebook.set_current_page(Some(tab.index() as u32));
        // after the switch (`switch-page` runs before it)
        notebook.connect_page_notify(move |nb| {
            if let Some(&t) = nb.current_page().and_then(|n| Tab::ALL.get(n as usize)) {
                on_switch(t);
            }
        });

        let details = Rc::new(Details {
            notebook,
            peek,
            general,
            trackers,
            peers,
            peers_credit,
            files,
            files_filter,
            files_count,
            files_page,
            logger,
            logger_scroll,
            pieces_summary,
            piece_map,
            piece_list,
            map_pieces: std::cell::Cell::new(0),
            speed,
            speed_mode,
            speed_chart,
            cap_hooks: std::cell::RefCell::new(None),
            history_asked: std::cell::Cell::new(None),
        });
        let d = Rc::downgrade(&details);
        speed_dd.connect_selected_notify(move |dd| {
            let Some(d) = d.upgrade() else { return };
            let g = SpeedGraph::ALL.get(dd.selected() as usize).copied().unwrap_or_default();
            d.speed_mode.set(g);
            // the history is asked for at once when a daily chart is chosen
            d.history_asked.set(None);
            d.refresh();
        });
        details
    }

    /// Connects the Speed tab's Cap and History graphs to the engine and the settings.
    pub fn set_cap_hooks(&self, hooks: CapHooks) {
        *self.cap_hooks.borrow_mut() = Some(hooks);
    }

    pub fn tab(&self) -> Tab {
        self.notebook.current_page().and_then(|n| Tab::ALL.get(n as usize).copied()).unwrap_or(Tab::General)
    }

    /// Another torrent is shown: the tables' selections and scroll positions start over.
    pub fn torrent_changed(&self) {
        for t in [&self.trackers, &self.peers, &self.files, &self.piece_list] {
            t.unselect_all();
            t.model.set_len(0);
        }
    }

    /// The Files tab's selected rows.
    pub fn selected_files(&self) -> Vec<usize> {
        self.files.selected()
    }

    /// The Files tab's filter let other rows through: the selection (by row) starts over and
    /// the list and the count show the new rows.
    pub fn files_filter_changed(&self) {
        self.files.unselect_all();
        self.refresh_files();
    }

    /// Whether the keyboard is in the Files tab (its list or its filter box).
    pub fn focus_in_files(&self) -> bool {
        let page = self.files_page.upcast_ref::<gtk::Widget>();
        self.files_page.root().and_then(|r| r.focus()).is_some_and(|f| &f == page || f.is_ancestor(page))
    }

    /// A folder in Files tab row `row` opened or closed, the rows going from `old` to `new`.
    pub fn files_spliced(&self, row: usize, old: usize, new: usize) {
        self.files.spliced(row, old, new);
        self.refresh_files();
    }

    /// The Files tab turned into the folder tree or the plain list: the rows start over (the
    /// check mark under View ▾ and in the right-click menu is `win.files-tree`'s state).
    pub fn files_view_changed(&self) {
        let n = rows(self.peek, Tab::Files);
        self.files.replace_all(n);
        self.refresh_files();
    }

    /// The Peers tab's Port column (issue #18) turned on or off: it shows or hides, and the IP
    /// column's cells (with or without the ports) are drawn again.
    pub fn peers_port_changed(&self, on: bool) {
        self.peers.set_column_visible(PEER_PORT_COLUMN, on);
        self.peers.redraw();
    }

    /// The Peers tab's Peer dl. column (issue #17) turned on or off: it shows or hides.
    pub fn peers_dl_changed(&self, on: bool) {
        self.peers.set_column_visible(PEER_DL_COLUMN, on);
    }

    /// The Files tab's piece bars (D84) turned on or off: their column shows or hides.
    pub fn files_piece_bars_changed(&self, on: bool) {
        self.files.set_column_visible(FILE_PIECE_BAR_COLUMN, on);
        if on {
            self.refresh_files();
        }
    }

    /// The Trackers, Peers, Pieces or Files tab's table (the tabs with a column menu, issue #24).
    fn table(&self, tab: Tab) -> Option<&Table> {
        match tab {
            Tab::Trackers => Some(&self.trackers),
            Tab::Peers => Some(&self.peers),
            Tab::Pieces => Some(&self.piece_list),
            Tab::Files => Some(&self.files),
            _ => None,
        }
    }

    /// The right-click menu of a tab's headers (issue #24): `menu`'s check items are the window's
    /// actions.
    pub fn set_column_menu(&self, tab: Tab, menu: &gio::MenuModel) {
        if let Some(t) = self.table(tab) {
            t.set_header_menu(menu);
        }
    }

    /// Shows or hides model column `col` of a tab's table (issue #24).
    pub fn column_shown_changed(&self, tab: Tab, col: usize, on: bool) {
        if let Some(t) = self.table(tab) {
            t.set_column_visible(col, on);
        }
    }

    /// Lets a tab's headers be dragged into another order, starting from `order` (every model
    /// column, left to right, as [`rookparcel_frontend::detail::full_column_order`] gives it);
    /// `changed` gets the order of all the columns, the hidden ones too, after each drag.
    pub fn connect_column_order(&self, tab: Tab, order: &[usize], changed: impl Fn(Vec<usize>) + 'static) {
        if let Some(t) = self.table(tab) {
            t.set_reorderable(order, changed);
        }
    }

    /// Lets the Files tab's headers sort; `changed` gets their sort each time it changed (a
    /// click, or [`Details::show_files_sort`]): see [`files_header_changed`]. Before the first
    /// [`Details::show_files_sort`], which needs the headers' sorters.
    pub fn connect_files_sort(&self, changed: impl Fn(Option<FileSort>) + 'static) {
        self.files.set_sortable(changed);
    }

    /// Shows the Files tab's sort (`None`: the torrent's order) on its headers.
    pub fn show_files_sort(&self, sort: Option<FileSort>) {
        self.files.show_sort(sort);
    }

    /// The Files tab's row with the keyboard focus, while its list has it.
    pub fn focused_file(&self) -> Option<usize> {
        self.files.focused_row()
    }

    /// The Files tab's rows were put in a new order: the list shows it with `rows` selected
    /// (the same files as before); `show` scrolls to a row, giving it the focus with its flag.
    pub fn files_reordered(&self, rows: &[usize], show: Option<(usize, bool)>) {
        self.refresh_files();
        self.files.select_rows(rows);
        if let Some((row, focus)) = show {
            self.files.show_row(row, focus);
        }
    }

    /// The Trackers or the Peers tab's table (the lists that sort as Files does, D78).
    fn list(&self, tab: Tab) -> Option<&Table> {
        match tab {
            Tab::Trackers => Some(&self.trackers),
            Tab::Peers => Some(&self.peers),
            _ => None,
        }
    }

    /// Lets the Trackers or the Peers tab's headers sort, as [`Details::connect_files_sort`]:
    /// `changed` gets their sort each time it changed ([`header_changed`]).
    pub fn connect_list_sort(&self, tab: Tab, changed: impl Fn(Option<FileSort>) + 'static) {
        if let Some(t) = self.list(tab) {
            t.set_sortable(changed);
        }
    }

    /// Shows the Trackers or the Peers tab's sort (`None`: the engine's order) on its headers.
    pub fn show_list_sort(&self, tab: Tab, sort: Option<FileSort>) {
        if let Some(t) = self.list(tab) {
            t.show_sort(sort);
        }
    }

    /// The Trackers or the Peers tab's selected rows.
    pub fn selected_list_rows(&self, tab: Tab) -> Vec<usize> {
        self.list(tab).map(Table::selected).unwrap_or_default()
    }

    /// The Trackers or the Peers tab's row with the keyboard focus, while its list has it.
    pub fn focused_list_row(&self, tab: Tab) -> Option<usize> {
        self.list(tab).and_then(Table::focused_row)
    }

    /// The Trackers or the Peers tab's rows were put in a new order: the list shows it (even
    /// while another tab is shown) with `rows` selected (the same trackers or peers as before);
    /// `show` scrolls to a row, giving it the focus with its flag.
    pub fn list_reordered(&self, tab: Tab, rows: &[usize], show: Option<(usize, bool)>) {
        let Some(t) = self.list(tab) else { return };
        t.update(self::rows(self.peek, tab));
        t.select_rows(rows);
        if let Some((row, focus)) = show {
            t.show_row(row, focus);
        }
    }

    /// Ctrl+A in the Files list: the rows the filter shows.
    pub fn select_all_files(&self) {
        self.files.selection.select_all();
    }

    /// Gives the Files list the keyboard.
    pub fn focus_files(&self) {
        self.files.view.grab_focus();
    }

    fn refresh_files(&self) {
        let (n, count) =
            with(self.peek, |d, _| (d.rows(Tab::Files), d.file_filter_count())).unwrap_or_default();
        self.files.update(n);
        set_text(&self.files_count, &count);
        self.files_count.set_visible(!count.is_empty());
    }

    /// `f` gets the Files tab row the user double-clicked or pressed Enter on.
    pub fn connect_file_activate(&self, f: impl Fn(usize) + 'static) {
        self.files.view.connect_activate(move |_, position| f(position as usize));
    }

    /// The Cap or History chart from what the engine last reported; asks for the history now and
    /// then, which arrives as `Alert::UsageHistory`.
    fn refresh_speed_chart(&self, g: SpeedGraph) {
        let hooks = self.cap_hooks.borrow();
        let Some(h) = hooks.as_ref() else { return };
        if self.history_asked.get().is_none_or(|t| t.elapsed() >= HISTORY_EVERY) {
            self.history_asked.set(Some(std::time::Instant::now()));
            (h.post_usage_history)();
        }
        let chart = transfer_cap::speed_chart(
            g,
            &transfer_cap::history(),
            &transfer_cap::status(),
            (h.cap_type)(),
            transfer_cap::today(),
        );
        *self.speed_chart.borrow_mut() = chart;
    }

    /// Redraws the tab on screen from the data.
    pub fn refresh(&self) {
        let peek = self.peek;
        match self.tab() {
            Tab::General => self.general.refresh(peek),
            Tab::Trackers => self.trackers.update(rows(peek, Tab::Trackers)),
            Tab::Peers => {
                self.peers.update(rows(peek, Tab::Peers));
                let shown = countries_shown();
                if self.peers_credit.is_visible() != shown {
                    self.peers_credit.set_visible(shown);
                }
            }
            Tab::Files => self.refresh_files(),
            Tab::Pieces => {
                let (summary, n) = with(peek, |d, st| {
                    let summary = match (&d.have, st) {
                        (Some(_), _) => d.pieces_summary(),
                        (None, Some(_)) => tr!(PiecesWaiting).to_owned(),
                        (None, None) => tr!(PiecesSelectTorrent).to_owned(),
                    };
                    (summary, d.have.as_ref().map_or(0, |h| h.len()))
                })
                .unwrap_or_default();
                set_text(&self.pieces_summary, &summary);
                self.piece_map.describe(lang::text(Tab::Pieces.title()), &summary);
                if self.map_pieces.replace(n) != n {
                    self.piece_map.queue_resize();
                }
                self.piece_map.queue_draw();
                self.piece_list.update(rows(peek, Tab::Pieces));
            }
            Tab::Speed => {
                let g = self.speed_mode.get();
                let summary = if g == SpeedGraph::Rates {
                    let (down, up) = with(peek, |d, _| d.speed.back().copied()).flatten().unwrap_or_default();
                    format!(
                        "{}, {}",
                        tr!(SpeedDownload, rate = fmt::speed_always(down)),
                        tr!(SpeedUpload, rate = fmt::speed_always(up))
                    )
                } else {
                    self.refresh_speed_chart(g);
                    match self.speed_chart.borrow().as_ref() {
                        None => tr!(CapOff).to_owned(),
                        Some(_) if g == SpeedGraph::Cap => transfer_cap::used_text(&transfer_cap::status()),
                        Some(chart) => chart.summary(),
                    }
                };
                self.speed.describe(&lang::plain(g.label()), &summary);
                self.speed.queue_draw();
            }
            Tab::Logger => {
                let adj = self.logger_scroll.vadjustment();
                let at_end = adj.value() + adj.page_size() >= adj.upper() - 4.0;
                let before = self.logger.model.n_items() as usize;
                let n = rows(peek, Tab::Logger);
                self.logger.update(n);
                if at_end && n > before {
                    self.logger.scroll_to_end();
                }
            }
        }
    }
}

/// The Files list's keys in the folder tree: Right opens the selected folder, Left closes it
/// or, on a file or a closed folder, selects the folder holding it.
fn folder_keys(peek: Peek, files: &Table, expand: ExpandFolder) -> gtk::EventControllerKey {
    let key = gtk::EventControllerKey::new();
    key.set_propagation_phase(gtk::PropagationPhase::Capture);
    let (view, selection) = (files.view.downgrade(), files.selection.downgrade());
    key.connect_key_pressed(move |_, key, _, state| {
        use gtk::gdk::{Key, ModifierType};
        let proceed = glib::Propagation::Proceed;
        if !matches!(key, Key::Left | Key::Right | Key::KP_Left | Key::KP_Right)
            || state
                .intersects(ModifierType::CONTROL_MASK | ModifierType::ALT_MASK | ModifierType::SHIFT_MASK)
            || with(peek, |d, _| d.files_tree()) != Some(true)
        {
            return proceed;
        }
        let (Some(view), Some(selection)) = (view.upgrade(), selection.upgrade()) else { return proceed };
        let set = selection.selection();
        if set.is_empty() {
            return proceed;
        }
        let row = set.nth(0) as usize;
        let open = matches!(key, Key::Right | Key::KP_Right);
        if !expand(row, Some(open)) && !open {
            if let Some(parent) = with(peek, |d, _| d.file_parent_row(row)).flatten() {
                view.scroll_to(
                    parent as u32,
                    None,
                    gtk::ListScrollFlags::FOCUS | gtk::ListScrollFlags::SELECT,
                    None,
                );
            }
        }
        glib::Propagation::Stop
    });
    key
}

/// The Files tab's headers show `header` now, the rows `d`'s sort. GTK's header click flips
/// the direction of the column it shows or shows another column ascending; here a change is a
/// click on the column it shows, which goes through [`Detail::toggle_file_sort`] as on Win32:
/// the column's natural direction (descending for Done, % and Priority), reversed, then the
/// torrent's order. Returns the new sort, which the headers must show, or `None` when they show
/// the rows' sort already (the window's own change of the headers, which signals too).
pub fn files_header_changed(d: &mut Detail, header: Option<FileSort>) -> Option<Option<FileSort>> {
    header_changed(d, Tab::Files, header)
}

/// [`files_header_changed`] for any tab that sorts (Files, Trackers, Peers; D78): a change of
/// `tab`'s headers to `header` is a click on the column they show, which goes through
/// [`Detail::toggle_sort_of`] (the column's natural direction, reversed, then the rows' own
/// order). Returns the new sort, which the headers must show, or `None` when they show the
/// rows' sort already.
pub fn header_changed(d: &mut Detail, tab: Tab, header: Option<FileSort>) -> Option<Option<FileSort>> {
    if header == d.sort_of(tab) {
        return None;
    }
    match header {
        Some((col, _)) => {
            d.toggle_sort_of(tab, col);
        }
        // a click never clears the headers; back to the rows' own order all the same
        None => {
            d.set_sort_of(tab, None);
        }
    }
    Some(d.sort_of(tab))
}

fn rows(peek: Peek, tab: Tab) -> usize {
    with(peek, |d, _| d.rows(tab)).unwrap_or(0)
}

fn scrolled(child: &impl IsA<gtk::Widget>) -> gtk::ScrolledWindow {
    gtk::ScrolledWindow::builder().child(child).hexpand(true).vexpand(true).build()
}

fn set_text(label: &gtk::Label, text: &str) {
    if label.text() != text {
        label.set_text(text);
    }
}

fn bold(label: &gtk::Label) {
    let attrs = gtk::pango::AttrList::new();
    attrs.insert(gtk::pango::AttrInt::new_weight(gtk::pango::Weight::Bold));
    label.set_attributes(Some(&attrs));
}

fn label(bold_text: bool) -> gtk::Label {
    let l = gtk::Label::new(None);
    l.set_xalign(0.0);
    l.set_ellipsize(gtk::pango::EllipsizeMode::End);
    l.set_single_line_mode(true);
    if bold_text {
        bold(&l);
    }
    l
}

/// A value's bold caption: wrapped onto a second line rather than cut where a translation is
/// longer than its column ("Η διεύθυνσή σας όπως τη βλέπουν οι trackers:"), so the columns need
/// not grow with the longest caption.
fn caption() -> gtk::Label {
    let l = label(true);
    l.set_ellipsize(gtk::pango::EllipsizeMode::None);
    l.set_single_line_mode(false);
    l.set_wrap(true);
    l.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    l.set_yalign(0.0);
    l
}

/// A section heading: its bold title and a line to the right.
fn section(title: &gtk::Label) -> gtk::Box {
    title.set_ellipsize(gtk::pango::EllipsizeMode::None);
    let line = gtk::Separator::new(gtk::Orientation::Horizontal);
    line.set_hexpand(true);
    line.set_valign(gtk::Align::Center);
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    b.append(title);
    b.append(&line);
    b.set_margin_top(8);
    b
}

impl General {
    fn new(peek: Peek, suspicion: Suspicion, comment_line: Comment) -> General {
        let hint = gtk::Label::new(Some(tr!(GenSelectTorrent)));
        hint.set_xalign(0.0);
        hint.set_yalign(0.0);
        hint.set_margin_start(8);
        hint.set_margin_top(8);
        hint.add_css_class("dim-label");

        let grid = gtk::Grid::new();
        grid.set_column_spacing(8);
        grid.set_row_spacing(2);
        grid.set_margin_start(8);
        grid.set_margin_end(8);
        grid.set_margin_top(8);
        grid.set_margin_bottom(8);
        // six columns: three pairs of a bold label and its value
        let bars: [(gtk::Label, Canvas, gtk::Label); 2] = std::array::from_fn(|i| {
            let canvas = Canvas::new(move |w, s, width, height| {
                with(peek, |d, st| {
                    if let Some((st, _)) = st {
                        general_bar(w, s, (0.0, 0.0, width, height), i, d, st);
                    }
                });
            });
            canvas.set_size_request(-1, 12);
            canvas.set_hexpand(true);
            canvas.set_valign(gtk::Align::Center);
            let value = label(false);
            value.set_xalign(1.0);
            value.set_width_chars(8);
            (label(false), canvas, value)
        });
        for (i, (l, c, v)) in bars.iter().enumerate() {
            let row = i as i32;
            grid.attach(l, 0, row, 1, 1);
            grid.attach(c, 1, row, 4, 1);
            grid.attach(v, 5, row, 1, 1);
        }
        let mut pairs = Vec::new();
        let mut pair = |grid: &gtk::Grid, col: i32, row: i32, span: i32| {
            let (l, v) = (caption(), label(false));
            v.set_hexpand(true);
            v.set_selectable(true);
            v.set_can_focus(false);
            grid.attach(&l, col, row, 1, 1);
            grid.attach(&v, col + 1, row, span, 1);
            pairs.push((l, v));
        };
        let transfer_title = label(true);
        grid.attach(&section(&transfer_title), 0, 2, 6, 1);
        for row in 0..4 {
            for col in 0..3 {
                pair(&grid, col * 2, 3 + row, 1);
            }
        }
        pair(&grid, 0, 7, 5);
        // under Status, the fake download check's reasons (D93), hidden until it has some
        let suspicious = (caption(), label(false));
        suspicious.1.set_hexpand(true);
        suspicious.1.set_selectable(true);
        suspicious.1.set_can_focus(false);
        grid.attach(&suspicious.0, 0, 8, 1, 1);
        grid.attach(&suspicious.1, 1, 8, 5, 1);
        suspicious.0.set_visible(false);
        suspicious.1.set_visible(false);
        let general_title = label(true);
        grid.attach(&section(&general_title), 0, 9, 6, 1);
        for row in 0..3 {
            pair(&grid, 0, 10 + row, 3);
            pair(&grid, 4, 10 + row, 1);
        }
        pair(&grid, 0, 13, 5);
        // the `.torrent`'s comment (issue #21): not one of `pairs`, hidden for none
        let comment = (caption(), label(false));
        comment.1.set_hexpand(true);
        comment.1.set_selectable(true);
        comment.1.set_can_focus(false);
        grid.attach(&comment.0, 0, 14, 1, 1);
        grid.attach(&comment.1, 1, 14, 5, 1);
        comment.0.set_visible(false);
        comment.1.set_visible(false);
        // "Your address as trackers see it" (D54)
        pair(&grid, 0, 15, 5);
        // the fields in the order shown: the bars, Transfer (twelve and Status), Suspicious,
        // General (six and Hash), Comment and the address, for the menu's Copy All (issue #34)
        let mut fields: Vec<_> = bars.iter().map(|(l, _, v)| (l.clone(), v.clone())).collect();
        fields.extend(pairs[..13].iter().cloned());
        fields.push(suspicious.clone());
        fields.extend(pairs[13..20].iter().cloned());
        fields.push(comment.clone());
        fields.extend(pairs[20..].iter().cloned());
        copy_menu(&grid, fields);

        let info =
            gtk::ScrolledWindow::builder().child(&grid).hscrollbar_policy(gtk::PolicyType::Never).build();
        let stack = gtk::Stack::new();
        stack.add_named(&hint, Some("hint"));
        stack.add_named(&info, Some("info"));
        stack.set_visible_child_name("hint");
        General {
            stack,
            bars,
            transfer_title,
            general_title,
            pairs,
            suspicious,
            suspicion,
            comment,
            comment_line,
        }
    }

    fn refresh(&self, peek: Peek) {
        let g = with(peek, |_, st| st.map(|(st, paused)| detail::general(st, paused))).flatten();
        let Some(g) = g else {
            self.stack.set_visible_child_name("hint");
            return;
        };
        self.stack.set_visible_child_name("info");
        set_text(&self.transfer_title, tr!(GenTransfer));
        set_text(&self.general_title, tr!(GenGeneral));
        for ((l, c, v), (label, value)) in self.bars.iter().zip(&g.bars) {
            set_text(l, label);
            set_text(v, value);
            c.describe(label, value);
            c.queue_draw();
        }
        // held or marked by the fake download check: the Status column's text, and why (D93)
        let (status, why) = match (self.suspicion)() {
            Some((status, why)) => ((g.status.0, status), Some(why).filter(|w| !w.is_empty())),
            None => (g.status.clone(), None),
        };
        let texts =
            g.transfer.iter().flatten().chain([&status]).chain(g.general.iter().flatten()).chain([&g.hash]);
        let external = rookparcel_frontend::network::general_row();
        let external = (external.0, external.1);
        let texts = texts.map(|(l, v)| (*l, v.clone())).chain([external]);
        for ((l, v), (label, value)) in self.pairs.iter().zip(texts) {
            set_text(l, label);
            set_text(v, &value);
        }
        let (l, v) = &self.suspicious;
        l.set_visible(why.is_some());
        v.set_visible(why.is_some());
        if let Some(why) = why {
            set_text(l, tr!(GenSuspicious));
            set_text(v, &why);
        }
        let comment = (self.comment_line)();
        let (l, v) = &self.comment;
        l.set_visible(comment.is_some());
        v.set_visible(comment.is_some());
        if let Some((label, text)) = comment {
            set_text(l, label);
            set_text(v, &text);
            v.set_tooltip_text(Some(&text));
        }
    }
}

/// The General tab's right-click menu (issue #34), as the Win32 client's: Copy puts the field
/// under the pointer on the clipboard (the part of its value selected, if any; greyed between
/// fields), Copy All every field shown as `Label: value` lines. It takes the place of the
/// labels' own menu, whose Copy needed a selection first.
fn copy_menu(grid: &gtk::Grid, fields: Vec<(gtk::Label, gtk::Label)>) {
    // what Copy and Copy All put on the clipboard, set as the menu opens
    let texts = Rc::new(std::cell::RefCell::new((None::<String>, String::new())));
    let group = gio::SimpleActionGroup::new();
    let copy = gio::SimpleAction::new("copy", None);
    let copy_all = gio::SimpleAction::new("copy-all", None);
    for (action, all) in [(&copy, false), (&copy_all, true)] {
        let (texts, grid) = (texts.clone(), grid.downgrade());
        action.connect_activate(move |_, _| {
            let Some(grid) = grid.upgrade() else { return };
            let t = texts.borrow();
            let text = if all { Some(t.1.as_str()) } else { t.0.as_deref() };
            if let Some(text) = text.filter(|t| !t.is_empty()) {
                grid.clipboard().set_text(text);
            }
        });
        group.add_action(action);
    }
    grid.insert_action_group("general", Some(&group));
    let click = gtk::GestureClick::new();
    click.set_button(3);
    // before the labels, whose own menu would open otherwise
    click.set_propagation_phase(gtk::PropagationPhase::Capture);
    click.connect_pressed(move |g, _, x, y| {
        let Some(w) = g.widget() else { return };
        g.set_state(gtk::EventSequenceState::Claimed);
        let shown: Vec<_> = fields.iter().filter(|(l, v)| l.is_visible() && v.is_visible()).collect();
        let picked = w.pick(x, y, gtk::PickFlags::DEFAULT);
        let inside = |p: &gtk::Widget, l: &gtk::Label| p == l.upcast_ref::<gtk::Widget>() || p.is_ancestor(l);
        let value = picked
            .and_then(|p| shown.iter().find(|(l, v)| inside(&p, l) || inside(&p, v)))
            .map(|(_, v)| selected_or_all(v))
            .filter(|v| !v.is_empty());
        let pairs: Vec<_> = shown.iter().map(|(l, v)| (l.text(), v.text())).collect();
        let all = detail::general_copy_all(pairs.iter().map(|(l, v)| (l.as_str(), v.as_str())));
        copy.set_enabled(value.is_some());
        copy_all.set_enabled(!all.is_empty());
        *texts.borrow_mut() = (value, all);
        let menu = gio::Menu::new();
        menu.append(Some(&gtk_mnemonic(tr!(GenCopy))), Some("general.copy"));
        menu.append(Some(&gtk_mnemonic(tr!(GenCopyAll))), Some("general.copy-all"));
        crate::app::popup_menu(&menu, &w, &w, x, y);
    });
    grid.add_controller(click);
}

/// The part of `label`'s text selected, or all of it with nothing selected.
fn selected_or_all(label: &gtk::Label) -> String {
    let text = label.text();
    match label.selection_bounds() {
        Some((a, b)) if a != b => {
            let (a, b) = (a.min(b).max(0) as usize, a.max(b).max(0) as usize);
            text.chars().skip(a).take(b - a).collect()
        }
        _ => text.to_string(),
    }
}

/// The General tab's Downloaded (`which` 0: the pieces we have) or Availability bar (1: how many
/// peers have each piece, ours full).
fn general_bar(
    w: &gtk::Widget,
    s: &gtk::Snapshot,
    rect: (f32, f32, f32, f32),
    which: usize,
    d: &Detail,
    st: &TorrentStatus,
) {
    let pal = DrawPalette::for_dark(icons::dark());
    if which == 0 {
        match &d.have {
            Some(h) => {
                canvas::piece_bar(
                    w,
                    s,
                    rect,
                    h.len(),
                    pal,
                    pal.bar_blue,
                    |p| if h.get(p) { 1.0 } else { 0.0 },
                )
            }
            None => {
                // before the first piece reply: the progress alone
                let done = st.progress_ppm as usize;
                canvas::piece_bar(w, s, rect, 1000, pal, pal.bar_blue, |p| {
                    if p * 1000 < done { 1.0 } else { 0.0 }
                })
            }
        }
    } else {
        let (av, have) = (&d.availability, d.have.as_ref());
        canvas::piece_bar(w, s, rect, av.len(), pal, pal.bar_green, |p| {
            if have.is_some_and(|h| h.get(p)) { 1.0 } else { (av[p] as f32 / 3.0).min(1.0) }
        });
    }
}

/// Columns of squares in a map `width` wide.
fn map_columns(width: i32) -> usize {
    ((width - 2 * MAP_PAD) / (MAP_CELL + MAP_GAP)).max(1) as usize
}

/// The map's height for `pieces` at `width`.
fn map_height(pieces: usize, width: i32) -> i32 {
    if pieces == 0 {
        return 0;
    }
    let rows = pieces.div_ceil(map_columns(width)) as i32;
    2 * MAP_PAD + rows * (MAP_CELL + MAP_GAP)
}

/// The rows of a map of `pieces` squares in `cols` columns (row `r` at `pad + r * step`) that
/// meet the span `value..value + page` its scrolled window shows (the vertical adjustment's
/// value and page size), with [`MAP_MARGIN_ROWS`] more above and below. Without a page (not
/// laid out yet), every row.
fn visible_rows(value: f64, page: f64, pad: f64, step: f64, cols: usize, pieces: usize) -> Range<usize> {
    let rows = pieces.div_ceil(cols.max(1));
    if page.is_nan() || page <= 0.0 || step.is_nan() || step <= 0.0 {
        return 0..rows;
    }
    let first = ((value - pad) / step).floor().max(0.0) as usize;
    let end = ((value + page - pad) / step).ceil().max(0.0) as usize;
    first.saturating_sub(MAP_MARGIN_ROWS).min(rows)..end.saturating_add(MAP_MARGIN_ROWS).min(rows)
}

/// One square per piece: blue on disk, orange being downloaded, else green by availability.
/// Only the rows `view` (the vertical adjustment's value and page size) shows are drawn; the
/// canvas still asks for the whole map's height, so the scrollbar's range is the same.
fn piece_map(w: &gtk::Widget, s: &gtk::Snapshot, width: f32, (value, page): (f64, f64), d: &Detail) {
    let Some(have) = &d.have else { return };
    let cols = map_columns(width as i32);
    let border = faded(w, 0.45);
    let (cell, step) = (MAP_CELL as f32, (MAP_CELL + MAP_GAP) as f32);
    let pal = DrawPalette::for_dark(icons::dark());
    let shades = pal.availability.map(rgb);
    let (blue, orange) = (rgb(pal.bar_blue), rgb(pal.block_requested));
    let rows = visible_rows(value, page, MAP_PAD as f64, step as f64, cols, have.len());
    for i in rows.start * cols..(rows.end * cols).min(have.len()) {
        let x = MAP_PAD as f32 + (i % cols) as f32 * step;
        let y = MAP_PAD as f32 + (i / cols) as f32 * step;
        let color = match d.piece_shade(i) {
            PieceShade::Have => &blue,
            PieceShade::Downloading => &orange,
            PieceShade::Available(0) => &shades[0],
            PieceShade::Available(1) => &shades[1],
            PieceShade::Available(2 | 3) => &shades[2],
            PieceShade::Available(_) => &shades[3],
        };
        // the frame is the square's background: two nodes per piece, not five
        fill(s, x, y, cell, cell, &border);
        fill(s, x + 1.0, y + 1.0, cell - 2.0, cell - 2.0, color);
    }
}

/// The Blocks cell: the blocks left to right, blue on disk, green being written, orange
/// requested, white free, in a frame.
fn block_bar(
    w: &gtk::Widget,
    s: &gtk::Snapshot,
    (x, y, width, height): (f32, f32, f32, f32),
    p: &rookparcel_core::PartialPiece,
) {
    let n = p.blocks.len();
    let inner = width - 2.0;
    if n == 0 || inner <= 0.0 || height <= 2.0 {
        return;
    }
    let pal = DrawPalette::for_dark(icons::dark());
    fill(s, x, y, width, height, &rgb(pal.bar_bg));
    for (kind, start, len) in detail::block_runs(p) {
        let color = match kind {
            BlockKind::Free => continue,
            BlockKind::Requested => pal.block_requested,
            BlockKind::Writing => pal.bar_green,
            BlockKind::Finished => pal.bar_blue,
        };
        let x0 = x + 1.0 + (start as f32 * inner / n as f32).floor();
        // at least a pixel, so one requested block among a thousand still shows
        let x1 = (x + 1.0 + ((start + len) as f32 * inner / n as f32).floor()).max(x0 + 1.0);
        fill(s, x0, y + 1.0, x1 - x0, height - 2.0, &rgb(color));
    }
    frame(s, x, y, width, height, &faded(w, 0.45));
}

/// The session's download and upload rates over the last ten minutes, newest at the right.
fn speed_graph(w: &gtk::Widget, s: &gtk::Snapshot, width: f32, height: f32, d: &Detail) {
    let (pad, legend, axis, line) = (8.0, 22.0, 76.0, 16.0);
    let (left, top) = (pad + axis, pad + legend);
    let (pw, ph) = (width - left - pad, height - top - pad);
    if pw < 20.0 || ph < 20.0 {
        return;
    }
    let fg = w.color();
    let scale = detail::speed_scale(&d.speed);
    let pal = DrawPalette::for_dark(icons::dark());

    // legend
    let (down, up) = d.speed.back().copied().unwrap_or((0, 0));
    let mut x = left;
    for (text, color) in [
        (tr!(SpeedDownload, rate = fmt::speed_always(down)), pal.graph_down),
        (tr!(SpeedUpload, rate = fmt::speed_always(up)), pal.graph_up),
    ] {
        fill(s, x, pad + 3.0, 10.0, 10.0, &rgb(color));
        let tw = canvas::text(w, s, &text, (x + 14.0, pad, line), false, &fg);
        x += (14.0 + tw + 24.0).max(200.0);
    }

    // grid and scale
    let grid = faded(w, 0.15);
    for i in 0..=4 {
        let y = top + ph * i as f32 / 4.0;
        if i > 0 && i < 4 {
            fill(s, left + 1.0, y.floor(), pw - 2.0, 1.0, &grid);
        }
        if i < 4 {
            let v = scale * (4 - i) as u64 / 4;
            canvas::text(w, s, &fmt::speed_always(v as u32), (left - 4.0, y - line / 2.0, line), true, &fg);
        }
    }
    frame(s, left, top, pw, ph, &faded(w, 0.45));

    // the two rates
    let n = d.speed.len();
    if n < 2 {
        return;
    }
    let cr = s.append_cairo(&gtk::graphene::Rect::new(left, top, pw, ph));
    cr.set_line_width(2.0);
    let step = ((pw - 2.0) / (SPEED_SAMPLES - 1) as f32).max(1.0) as f64;
    for (series, color) in [(0, pal.graph_down), (1, pal.graph_up)] {
        let c = rgb(color);
        cr.set_source_rgb(c.red().into(), c.green().into(), c.blue().into());
        for (i, &(a, b)) in d.speed.iter().enumerate() {
            let v = if series == 0 { a } else { b } as f64;
            let x = ((left + pw - 1.0) as f64 - (n - 1 - i) as f64 * step).max((left + 1.0) as f64);
            let y = (top + ph - 1.0) as f64 - v / scale as f64 * (ph - 2.0) as f64;
            if i == 0 {
                cr.move_to(x, y);
            } else {
                cr.line_to(x, y);
            }
        }
        let _ = cr.stroke();
    }
}

/// Whether the Peers tab shows countries: peer countries are on and their table is loaded
/// (none is published while they are off, nor before the first download came).
fn countries_shown() -> bool {
    geoip::current().is_some()
}

/// The image before a peer's address: its flag; while countries are shown, an empty room for
/// a peer of no known country (a web seed, a local address), so the addresses line up; and
/// nothing at all while they are not, so the address starts at the cell's edge as before.
pub fn peer_image(country: Option<Country>, shown: bool) -> CellImage {
    match country {
        Some(c) => CellImage::Flag(c),
        None if shown => CellImage::Blank,
        None => CellImage::Hidden,
    }
}

/// The strip at the top of the Files and the Peers tab, over the list: View ▾ at its leading
/// end (the left, the right in a right-to-left language).
fn strip() -> gtk::Box {
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    bar.set_margin_top(4);
    bar.set_margin_bottom(4);
    bar.set_margin_start(4);
    bar.set_margin_end(4);
    bar
}

/// View ▾: the tab's display options under it, the same check items as in its right-click
/// menu, on the same window actions, so their marks and effects are one.
fn view_button(menu: &gio::Menu) -> gtk::MenuButton {
    let button = gtk::MenuButton::new();
    button.set_label(tr!(DetailView));
    button.set_always_show_arrow(true);
    button.set_tooltip_text(Some(tr!(DetailViewTip)));
    button.set_halign(gtk::Align::Start);
    button.set_valign(gtk::Align::Center);
    button.set_menu_model(Some(menu));
    button
}

/// The Files tab's view options: Tree View (`win.files-tree`, D62) and Show Piece Bars
/// (`win.files-piece-bars`, D84), check items whose actions' states are the options; under
/// View ▾ and in the right-click menu's last section.
pub fn files_view_menu() -> gio::Menu {
    let view = gio::Menu::new();
    view.append(Some(&gtk_mnemonic(tr!(MenuFilesTree))), Some("win.files-tree"));
    view.append(Some(&gtk_mnemonic(tr!(MenuFilesPieceBars))), Some("win.files-piece-bars"));
    view
}

/// The Peers tab's menu: Resolve Countries (`win.resolve-countries`, a check item; D82), in
/// µTorrent's Resolve IPs spot, Show Port Column (`win.peers-port`, a check item; issue #18)
/// and Show Peer Download Speed (`win.peers-dl`; issue #17). Check items: the actions' states
/// are the options. Also the menu under the tab's View ▾.
pub fn peers_menu() -> gio::Menu {
    let menu = gio::Menu::new();
    let countries = gio::Menu::new();
    countries.append(Some(&gtk_mnemonic(tr!(PeersResolveCountries))), Some("win.resolve-countries"));
    countries.append(Some(&gtk_mnemonic(tr!(PeersPortColumn))), Some("win.peers-port"));
    countries.append(Some(&gtk_mnemonic(tr!(PeersDlColumn))), Some("win.peers-dl"));
    menu.append_section(None, &countries);
    menu
}

/// The Files tab's menu, as µTorrent 2.2.1's (but for Scan for Viruses: there is no scanner to
/// run): Open and Open Containing Folder (`win.file-open`, `win.file-open-folder`) when the
/// files are on this machine; Prioritize by File Order (`win.file-by-order`); the Priority
/// submenu and Don't Download (`win.file-prio-N`, N into [`PRIORITIES`]); Relocate
/// (`win.file-relocate`) when local; then Tree View (`win.files-tree`, D62) and Show Piece Bars
/// (`win.files-piece-bars`, D84).
pub fn files_menu(local: bool) -> gio::Menu {
    let menu = gio::Menu::new();
    let item = |section: &gio::Menu, text: &str, action: &str| {
        section.append(Some(&gtk_mnemonic(text)), Some(action));
    };
    if local {
        let open = gio::Menu::new();
        item(&open, tr!(MenuOpenFile), "win.file-open");
        item(&open, tr!(MenuOpenFolder), "win.file-open-folder");
        menu.append_section(None, &open);
    }
    let order = gio::Menu::new();
    item(&order, tr!(MenuPrioritizeByOrder), "win.file-by-order");
    let levels = gio::Menu::new();
    let last = PRIORITIES.len() - 1;
    for (i, &(_, prio)) in PRIORITIES[..last].iter().enumerate() {
        item(&levels, detail::priority_text(prio), &format!("win.file-prio-{i}"));
    }
    order.append_submenu(Some(&gtk_mnemonic(tr!(ColPriority))), &levels);
    menu.append_section(None, &order);
    let skip = gio::Menu::new();
    item(&skip, detail::priority_text(PRIORITIES[last].1), &format!("win.file-prio-{last}"));
    menu.append_section(None, &skip);
    if local {
        let relocate = gio::Menu::new();
        item(&relocate, tr!(MenuRelocate), "win.file-relocate");
        menu.append_section(None, &relocate);
    }
    // the view's check items, as under View ▾
    menu.append_section(None, &files_view_menu());
    menu
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A click on header `col` as GTK's `ColumnViewSorter` takes it: the column it shows flips,
    /// another column shows ascending.
    fn gtk_click(header: Option<FileSort>, col: usize) -> Option<FileSort> {
        match header {
            Some((c, desc)) if c == col => Some((c, !desc)),
            _ => Some((col, false)),
        }
    }

    /// Clicks `col` and returns what the headers show once the window put them right.
    fn click(d: &mut Detail, header: &mut Option<FileSort>, col: usize) -> Option<FileSort> {
        *header = gtk_click(*header, col);
        if let Some(sort) = files_header_changed(d, *header) {
            *header = sort;
        }
        // the window's own change of the headers signals too, and changes nothing
        assert_eq!(files_header_changed(d, *header), None);
        assert_eq!(*header, d.file_sort(), "the arrow shows the rows' sort");
        *header
    }

    #[test]
    fn a_files_header_cycles_as_on_win32() {
        let mut d = Detail::default();
        let mut h = None;
        // Name: ascending, descending, the torrent's order
        assert_eq!(click(&mut d, &mut h, 0), Some((0, false)));
        assert_eq!(click(&mut d, &mut h, 0), Some((0, true)));
        assert_eq!(click(&mut d, &mut h, 0), None);
        // Done, % and Priority start descending
        for col in [2, 3, 6] {
            assert_eq!(click(&mut d, &mut h, col), Some((col, true)));
            assert_eq!(click(&mut d, &mut h, col), Some((col, false)));
            assert_eq!(click(&mut d, &mut h, col), None);
        }
        // another column starts over in its own direction
        assert_eq!(click(&mut d, &mut h, 1), Some((1, false)));
        assert_eq!(click(&mut d, &mut h, 6), Some((6, true)));
        assert_eq!(click(&mut d, &mut h, 2), Some((2, true)));
        assert_eq!(click(&mut d, &mut h, 2), Some((2, false)));
        assert_eq!(click(&mut d, &mut h, 5), Some((5, false)));
        assert_eq!(click(&mut d, &mut h, 5), Some((5, true)));
        assert_eq!(click(&mut d, &mut h, 4), Some((4, false)));
        // a stored sort shown at the start is no click
        let mut d = Detail::default();
        d.set_file_sort(Some((3, false)));
        assert_eq!(files_header_changed(&mut d, Some((3, false))), None);
        let mut h = Some((3, false));
        assert_eq!(click(&mut d, &mut h, 3), None, "% ascending was its second click");
        // headers cleared by other means: the torrent's order
        d.set_file_sort(Some((1, true)));
        assert_eq!(files_header_changed(&mut d, None), Some(None));
        assert_eq!(d.file_sort(), None);
    }

    /// [`click`] on `tab`'s headers.
    fn click_on(d: &mut Detail, tab: Tab, header: &mut Option<FileSort>, col: usize) -> Option<FileSort> {
        *header = gtk_click(*header, col);
        if let Some(sort) = header_changed(d, tab, *header) {
            *header = sort;
        }
        assert_eq!(header_changed(d, tab, *header), None);
        assert_eq!(*header, d.sort_of(tab), "the arrow shows the rows' sort");
        *header
    }

    #[test]
    fn the_trackers_and_peers_headers_cycle_as_on_win32() {
        let mut d = Detail::default();
        let (mut ht, mut hp) = (None, None);
        // Trackers: Name, Status and Update In start ascending; Seeds, Peers, Downloaded descending
        for col in 0..3 {
            assert_eq!(click_on(&mut d, Tab::Trackers, &mut ht, col), Some((col, false)));
            assert_eq!(click_on(&mut d, Tab::Trackers, &mut ht, col), Some((col, true)));
            assert_eq!(click_on(&mut d, Tab::Trackers, &mut ht, col), None);
        }
        for col in 3..6 {
            assert_eq!(click_on(&mut d, Tab::Trackers, &mut ht, col), Some((col, true)));
            assert_eq!(click_on(&mut d, Tab::Trackers, &mut ht, col), Some((col, false)));
            assert_eq!(click_on(&mut d, Tab::Trackers, &mut ht, col), None);
        }
        // Peers: IP, Client, Flags and Port (issue #18) ascending; the counts and speeds
        // descending
        for col in [0, 1, 2, PEER_PORT_COLUMN] {
            assert_eq!(click_on(&mut d, Tab::Peers, &mut hp, col), Some((col, false)));
            assert_eq!(click_on(&mut d, Tab::Peers, &mut hp, col), Some((col, true)));
            assert_eq!(click_on(&mut d, Tab::Peers, &mut hp, col), None);
        }
        for col in (3..9).chain([PEER_DL_COLUMN]) {
            assert_eq!(click_on(&mut d, Tab::Peers, &mut hp, col), Some((col, true)));
            assert_eq!(click_on(&mut d, Tab::Peers, &mut hp, col), Some((col, false)));
            assert_eq!(click_on(&mut d, Tab::Peers, &mut hp, col), None);
        }
        // the tabs keep their own sorts; another column starts over
        assert_eq!(click_on(&mut d, Tab::Peers, &mut hp, 4), Some((4, true)));
        assert_eq!(click_on(&mut d, Tab::Trackers, &mut ht, 0), Some((0, false)));
        assert_eq!(click_on(&mut d, Tab::Peers, &mut hp, 1), Some((1, false)));
        assert_eq!(d.sort_of(Tab::Trackers), Some((0, false)));
        assert_eq!(d.sort_of(Tab::Files), None);
        // a stored second click (Down Speed ascending) shown at the start is no click; the next
        // one goes back to the engine's order
        let mut d = Detail::default();
        d.set_sort_of(Tab::Peers, Some((4, false)));
        assert_eq!(header_changed(&mut d, Tab::Peers, Some((4, false))), None);
        let mut hp = Some((4, false));
        assert_eq!(click_on(&mut d, Tab::Peers, &mut hp, 4), None);
        // headers cleared by other means: the engine's order
        d.set_sort_of(Tab::Trackers, Some((3, true)));
        assert_eq!(header_changed(&mut d, Tab::Trackers, None), Some(None));
        assert_eq!(d.sort_of(Tab::Trackers), None);
    }

    #[test]
    fn the_piece_map_grows_a_row_at_a_time() {
        assert_eq!(map_height(0, 500), 0);
        // (500 - 8) / 10 = 49 squares a row
        assert_eq!(map_columns(500), 49);
        assert_eq!(map_height(49, 500), 8 + 10);
        assert_eq!(map_height(50, 500), 8 + 20);
        // never fewer than one column
        assert_eq!(map_columns(5), 1);
        assert_eq!(map_height(3, 5), 8 + 30);
    }

    #[test]
    fn the_piece_map_draws_only_the_rows_in_view() {
        let (pad, step) = (MAP_PAD as f64, (MAP_CELL + MAP_GAP) as f64);
        // 50,000 pieces at 500 pixels: 49 columns, 1,021 rows
        let (cols, pieces) = (map_columns(500), 50_000_usize);
        assert_eq!(pieces.div_ceil(cols), 1021);
        // unscrolled, 160 pixels in view: rows 0 to 15 (row 15 is 154..163), and two more
        assert_eq!(visible_rows(0.0, 160.0, pad, step, cols, pieces), 0..18);
        // scrolled to 1,000: rows 99 (994..1003) to 115 (1154..1163), two more either side
        assert_eq!(visible_rows(1000.0, 160.0, pad, step, cols, pieces), 97..118);
        // at the bottom (the map is 8 + 10,210 high): clamped to the last row
        let bottom = map_height(pieces, 500) as f64 - 160.0;
        assert_eq!(visible_rows(bottom, 160.0, pad, step, cols, pieces), 1003..1021);
        // a page taller than the map: every row
        assert_eq!(visible_rows(0.0, 400.0, pad, step, 10, 95), 0..10);
        // not laid out yet (no page): every row
        assert_eq!(visible_rows(0.0, 0.0, pad, step, cols, pieces), 0..1021);
        assert_eq!(visible_rows(0.0, 160.0, pad, step, cols, 0), 0..0);
        // the node count: two per square, 100,000 for the whole map, about 2,000 in view
        let drawn = visible_rows(1000.0, 160.0, pad, step, cols, pieces).len() * cols * 2;
        assert_eq!(drawn, 21 * 49 * 2);
        assert!(drawn * 45 < pieces * 2);
    }

    #[test]
    fn a_peer_shows_its_flag_or_keeps_its_room() {
        let de = Country::from_code("DE").unwrap();
        assert_eq!(peer_image(Some(de), true), CellImage::Flag(de));
        // a web seed or a local address: room kept while the others show flags
        assert_eq!(peer_image(None, true), CellImage::Blank);
        // countries off: no gap before the address
        assert_eq!(peer_image(None, false), CellImage::Hidden);
    }

    #[test]
    fn the_peers_menu_toggles_resolve_countries() {
        let menu = peers_menu();
        let section = menu.item_link(0, gio::MENU_LINK_SECTION).and_downcast::<gio::MenuModel>().unwrap();
        assert_eq!(section.n_items(), 3);
        let action = |i| {
            section.item_attribute_value(i, gio::MENU_ATTRIBUTE_ACTION, None).and_then(|v| v.get::<String>())
        };
        assert_eq!(action(0).as_deref(), Some("win.resolve-countries"));
        assert_eq!(action(1).as_deref(), Some("win.peers-port"));
        assert_eq!(action(2).as_deref(), Some("win.peers-dl"));
    }

    /// The actions of a menu's items, in order.
    fn actions(menu: &gio::MenuModel) -> Vec<String> {
        (0..menu.n_items())
            .filter_map(|i| {
                menu.item_attribute_value(i, gio::MENU_ATTRIBUTE_ACTION, None).and_then(|v| v.get::<String>())
            })
            .collect()
    }

    #[test]
    fn view_holds_tree_view_and_piece_bars_as_the_files_menu_does() {
        // Tree View lives under View ▾ (its button beside the filter is gone) and still in the
        // right-click menu, both on the window's stateful actions
        let view = files_view_menu();
        assert_eq!(actions(view.upcast_ref()), ["win.files-tree", "win.files-piece-bars"]);
        for local in [true, false] {
            let menu = files_menu(local);
            let last = menu
                .item_link(menu.n_items() - 1, gio::MENU_LINK_SECTION)
                .and_downcast::<gio::MenuModel>()
                .unwrap();
            assert_eq!(actions(&last), ["win.files-tree", "win.files-piece-bars"]);
        }
    }
}
