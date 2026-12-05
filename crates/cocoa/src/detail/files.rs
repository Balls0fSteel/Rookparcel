//! The Files tab: the torrent's files (`FILE_COLUMNS`) under a strip with the View pull-down at
//! its left (the tab's display options, `super::view_button`) and the D50 filter field at its
//! right, with "N of M files" beside it while it hides some (the field's own button clears it).
//! By default they show in their folders (D62): an outline over `Detail::file_tree`'s nodes, as
//! the Add dialog's tree (an item's id is its node + 1; AppKit keeps which folders are open, by
//! item, over reloads). Tree View, under View and in the menu, switches to 2.2.1's plain list of
//! paths and back; the choice is kept (`ui.files_tree`). (A Tree View check box beside the
//! field did the same until View took its place.)
//!
//! Its menu, as µTorrent 2.2.1's (but for Scan for Viruses): Open and Open Containing Folder
//! when the files are on this Mac; Prioritize by File Order and Priority ▸; Don't Download;
//! Relocate (one file, on this Mac); Tree View; Show Piece Bars (D84, off by default: a last
//! column, "Pieces", drawing each file's pieces as the General tab's Downloaded bar; folders
//! draw none; off, the column is not there and nothing is asked for it). In the tree a folder
//! stands for its (shown) files, and Open and Open Containing Folder take the folder itself. A
//! double click opens a file (in the tree, it opens or closes a folder); Return opens a file in
//! the plain list; ⌘A selects the files the filter shows (the table's own Select All); ⌘F in the
//! tab goes to the field.
//!
//! A click on a column's header sorts by it (D78, `Core::toggle_file_sort`): in the column's
//! natural direction first (descending for Done, % and Priority), reversed by a second click,
//! back to the torrent's order (no indicator) by a third; the tree sorts each folder's
//! entries, folders first. The sort is kept (`ui.files_sort`) and the header's indicator is
//! always the model's. The selection stays on the same files when the rows move (a header
//! click, or progress, priorities or a new file list while sorted): the tree's items are its
//! nodes, which a sort keeps; the plain list's rows are found again from `Detail::file_marks`
//! taken at each selection change.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::{
    NSColor, NSFont, NSOutlineView, NSScrollView, NSSearchField, NSStackView, NSTableView, NSTextField,
    NSView, NSWorkspace,
};
use objc2_foundation::{NSArray, NSNotFound, NSNumber, NSString, NSURL};
use rookparcel_core::TorrentId;
use rookparcel_frontend::detail::{
    Detail, FILE_PIECE_BAR_COLUMN, FILES_ORDER_KEY, FILES_SORT_KEY, FILES_TREE_KEY, FileMarks, FileSort,
    PRIORITIES, Tab, column_order, column_order_pref, file_columns, file_piece_range, file_sort_pref,
    priority_text,
};
use rookparcel_frontend::tr;

use super::general::PieceBar;
use super::tables::{self, Table};
use crate::app::{apply, peek, with_core};
use crate::canvas::Kind;
use crate::commands::Command;
use crate::menu::{self, Item, Role};
use crate::table::{self, CellKind, CellValue, ColumnSpec, Hooks, Key, RPTableSource, TableKind};
use crate::ui::{self, layout};

/// The tab's views.
pub struct Files {
    pub view: Retained<NSView>,
    pub filter: Retained<NSSearchField>,
    count: Retained<NSTextField>,
    /// The strip with View and the filter, above the list.
    bar: Retained<NSStackView>,
    /// The list or the tree; another one replaces it when Tree View changes.
    list: RefCell<List>,
}

/// What the tab shows its files in.
enum List {
    /// 2.2.1's plain list of paths, by row.
    Flat(Flat),
    /// The folder tree, by node.
    Tree(Tree),
}

/// The plain list, and what puts its selection back on the same files when the rows move.
struct Flat {
    table: Table,
    moves: Rc<Moves>,
}

/// The plain list's selection by the files it shows, and the order the list was last drawn in.
#[derive(Default)]
struct Moves {
    /// The selection as of its last change (`Detail::file_marks`, taken while the rows on screen
    /// were the model's).
    marks: RefCell<FileMarks>,
    /// The torrent and `Detail::file_order` at the last refresh.
    torrent: Cell<Option<TorrentId>>,
    order: Cell<u64>,
}

impl Moves {
    fn new() -> Moves {
        let m = Moves::default();
        if let Some((id, order)) = peek(|c| (c.detail().id, c.detail().file_order())) {
            m.torrent.set(id);
            m.order.set(order);
        }
        m
    }
}

/// The folder tree: an outline over `Detail::file_tree`'s nodes.
struct Tree {
    scroll: Retained<NSScrollView>,
    outline: Retained<NSOutlineView>,
    source: Retained<RPTableSource>,
    /// What it showed at the last refresh.
    shown: RefCell<Shape>,
}

/// What decides how much of the tree a refresh redraws.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Shape {
    torrent: Option<TorrentId>,
    /// The file list's identity: the engine's list again (after a priority change or Relocate)
    /// reloads the rows, keeping the open folders.
    files: usize,
    tree: bool,
    filter: String,
    /// `Detail::file_order`: the rows were sorted again (a header click, or progress or
    /// priorities moving the rows of a sorted tree).
    order: u64,
}

/// What a command acts on.
enum Targets {
    /// Rows of the plain list.
    Rows(Vec<usize>),
    /// Tree nodes.
    Nodes(Vec<usize>),
}

/// One file or folder of the tab, for Open, Open Containing Folder and Relocate.
#[derive(Clone, Copy)]
enum At {
    Row(usize),
    Node(usize),
}

impl At {
    /// The torrent's save path and the file's or folder's path; `None` in a remote window.
    fn path(self) -> Option<(PathBuf, PathBuf)> {
        peek(|c| match self {
            At::Row(r) => c.file_path(r),
            At::Node(n) => c.file_node_path(n),
        })
        .flatten()
    }
}

/// The Files tab's menu (`local`: the files are on this Mac, not a remote server's).
pub fn menu_items(local: bool) -> Vec<Item> {
    let c = |cmd: Command, title: &str| Item::Cmd { cmd, title: ui::text(title), key: None };
    let mut items = Vec::new();
    if local {
        items.push(c(Command::FileOpen, tr!(MenuOpenFile)));
        items.push(c(Command::FileOpenFolder, tr!(MenuOpenFolder)));
        items.push(Item::Sep);
    }
    items.push(c(Command::FileByOrder, tr!(MenuPrioritizeByOrder)));
    let last = PRIORITIES.len() - 1;
    let levels = PRIORITIES[..last]
        .iter()
        .enumerate()
        .map(|(i, &(_, prio))| c(Command::FilePriority(i as u16), priority_text(prio)))
        .collect();
    items.push(Item::Sub { title: ui::text(tr!(ColPriority)), items: levels, role: Role::Plain });
    items.push(Item::Sep);
    items.push(c(Command::FilePriority(last as u16), priority_text(PRIORITIES[last].1)));
    if local {
        items.push(Item::Sep);
        items.push(c(Command::FileRelocate, tr!(MenuRelocate)));
    }
    items.push(Item::Sep);
    // Tree View and Show Piece Bars, as under the View pull-down
    items.extend(menu::files_view_items());
    items
}

fn local() -> bool {
    peek(|c| !c.is_remote()).unwrap_or(false)
}

/// The Files tab's columns, each sortable by a click on its header; while the piece bars are
/// on (D84), the drawn bar column last, which neither sorts nor hides (the menu turns it off).
fn specs() -> Vec<ColumnSpec> {
    let bars = peek(|c| c.detail().piece_bars()).unwrap_or(false);
    let mut specs = tables::specs(file_columns(bars));
    for (i, s) in specs.iter_mut().enumerate() {
        if i == FILE_PIECE_BAR_COLUMN {
            s.kind = CellKind::Drawn(Kind::PieceBar);
            s.hideable = false;
        } else {
            s.sortable = true;
        }
    }
    specs
}

/// The piece bar cell of torrent file `file` (D84): its pieces from its first to its last (a
/// piece shared with the next file counts in both), each 1 when we have it, drawn as the
/// General tab's Downloaded bar; an empty bar while the pieces are not known. A folder row
/// (`None`) draws nothing.
fn bar_cell(d: &Detail, file: Option<usize>) -> CellValue {
    let Some(f) = file.and_then(|i| d.files.as_ref()?.get(i)) else {
        return CellValue::Drawn(Box::new(()), String::new());
    };
    let pieces: Vec<f32> = match d.have.as_ref().and_then(|h| Some((h, file_piece_range(f, h.len())?))) {
        Some((have, range)) => range.map(|i| if have.get(i) { 1.0 } else { 0.0 }).collect(),
        None => Vec::new(),
    };
    let text = if pieces.is_empty() {
        String::new()
    } else {
        format!("{} / {}", pieces.iter().filter(|&&v| v > 0.0).count(), pieces.len())
    };
    CellValue::Drawn(Box::new(PieceBar { pieces, green: false }), text)
}

thread_local! {
    /// The columns' display order since [`List::new`] put them in the saved one; `None` while a
    /// list is being built (its columns resize before they are put in order, which is no drag).
    static SHOWN_ORDER: RefCell<Option<Vec<usize>>> = const { RefCell::new(None) };
}

/// Keeps the order the columns were dragged into (`FILES_ORDER_KEY`, either view); the piece
/// bars' column keeps its place in it while it is off. A resize, which leaves the order, and
/// the list's own building change nothing.
fn keep_order(layout: Vec<table::ColumnState>) {
    let shown: Vec<usize> = layout.iter().map(|&(i, _, _)| i).collect();
    let moved = SHOWN_ORDER.with(|o| {
        let mut o = o.borrow_mut();
        let moved = o.as_ref().is_some_and(|o| *o != shown);
        if moved {
            *o = Some(shown.clone());
        }
        moved
    });
    if !moved {
        return;
    }
    with_core(|c| match column_order_pref(&shown, c.prefs().get(FILES_ORDER_KEY)) {
        Some(v) => c.prefs_mut().set(FILES_ORDER_KEY, v),
        None => c.prefs_mut().remove(FILES_ORDER_KEY),
    });
}

/// A click on the header of column `col` (either view): the next sort of its cycle.
fn sort_clicked(col: usize) {
    if let Some(t) = super::tabs() {
        t.files.sort_clicked(col);
    }
}

/// A Name cell with ⚠ before a file the fake download check's reasons name (D93; `mark`
/// looks it up, only for the Name column).
fn marked<M>(cell: CellValue, col: usize, mark: impl FnOnce() -> Option<M>) -> CellValue {
    match cell {
        CellValue::Text(name) if col == 0 && mark().is_some() => {
            CellValue::Text(format!("{}{name}", rookparcel_frontend::fake_hold::FILE_MARK))
        }
        other => other,
    }
}

/// The plain list: `Detail`'s rows and cells.
fn flat_list(mtm: MainThreadMarker) -> Flat {
    let moves = Rc::new(Moves::new());
    let mut hooks = tables::hooks(Tab::Files);
    let text = std::mem::replace(&mut hooks.cell, Box::new(|_, _, _| CellValue::Empty));
    hooks.cell = Box::new(move |row, col, dark| {
        let file = |d: &Detail| d.file_index(row as usize).map(|f| f as usize);
        if col == FILE_PIECE_BAR_COLUMN {
            peek(|c| bar_cell(c.detail(), file(c.detail()))).unwrap_or(CellValue::Empty)
        } else {
            marked(text(row, col, dark), col, || {
                peek(|c| file(c.detail()).and_then(|f| c.file_mark(f))).flatten()
            })
        }
    });
    hooks.sort_click = Some(Box::new(sort_clicked));
    hooks.layout = Some(Box::new(keep_order));
    let m = moves.clone();
    hooks.selection = Some(Box::new(move |ids| {
        let rows: Vec<usize> = ids.iter().map(|&r| r as usize).collect();
        *m.marks.borrow_mut() = peek(|c| c.detail().file_marks(&rows)).unwrap_or_default();
    }));
    hooks.activate = Some(Box::new(|row| open(At::Row(row as usize), false)));
    hooks.key = Some(Box::new(|k, rows| match (k, rows.first()) {
        (Key::Return, Some(&row)) => {
            open(At::Row(row as usize), false);
            true
        }
        _ => false,
    }));
    hooks.menu =
        Some(Box::new(|_rows| Some(menu::build("", &menu_items(local()), MainThreadMarker::new()?))));
    Flat { table: Table::new(Tab::Files, specs(), hooks, mtm), moves }
}

impl Flat {
    /// `Table::refresh`; when the rows were sorted again since (same torrent), every row is
    /// reloaded and the selection put back on the files it was on, without scrolling.
    fn refresh(&self) {
        let Some((id, order)) = peek(|c| (c.detail().id, c.detail().file_order())) else { return };
        let same = self.moves.torrent.replace(id) == id;
        let moved = self.moves.order.replace(order) != order && same;
        let marks = moved.then(|| self.moves.marks.borrow().clone());
        self.table.refresh();
        if let Some(marks) = marks {
            let rows = peek(|c| c.detail().file_rows_of(&marks)).unwrap_or_default();
            let ids: Vec<u64> = rows.into_iter().map(|r| r as u64).collect();
            self.table.source.reload_select(&ids);
            // what the rows on screen show now (`Table::refresh` may have had the selection
            // hook read the moved rows; a selection that stayed the same tells it nothing)
            let rows = table::rows_of_set(&self.table.view.selectedRowIndexes());
            *self.moves.marks.borrow_mut() = peek(|c| c.detail().file_marks(&rows)).unwrap_or_default();
        }
    }
}

/// The node of a tree item's id.
fn node_of(item: u64) -> Option<usize> {
    item.checked_sub(1).map(|n| n as usize)
}

/// The node in outline row `row`.
fn node_at(outline: &NSOutlineView, row: isize) -> Option<usize> {
    let item = outline.itemAtRow(row)?;
    node_of(item.downcast_ref::<NSNumber>()?.as_u64())
}

/// Drops the outline's selection.
fn deselect(outline: &NSOutlineView) {
    outline.selectRowIndexes_byExtendingSelection(&table::index_set(Vec::new()), false);
}

/// Whether tree node `n` is a folder (`None`: no such node).
fn is_folder(n: usize) -> Option<bool> {
    peek(|c| c.detail().file_tree()?.node(n).map(|r| r.folder.is_some())).flatten()
}

impl Tree {
    fn new(mtm: MainThreadMarker) -> Tree {
        let mut hooks = Hooks::flat(
            || 0,
            |item, col, _dark| {
                let Some(n) = node_of(item) else { return CellValue::Empty };
                peek(|c| {
                    let d = c.detail();
                    if col == FILE_PIECE_BAR_COLUMN {
                        bar_cell(d, d.file_tree().and_then(|t| t.node(n)?.file))
                    } else {
                        let file = d.file_tree().and_then(|t| t.node(n)?.file);
                        marked(CellValue::Text(d.file_node_cell(n, col)), col, || c.file_mark(file?))
                    }
                })
                .unwrap_or(CellValue::Empty)
            },
        );
        hooks.sort_click = Some(Box::new(sort_clicked));
        hooks.layout = Some(Box::new(keep_order));
        hooks.children = Some(Box::new(|parent| {
            let parent = match parent {
                None => None,
                Some(p) => match node_of(p) {
                    Some(n) => Some(n),
                    None => return Vec::new(),
                },
            };
            peek(|c| {
                let t = c.detail().file_tree()?;
                Some(t.children(parent).into_iter().map(|n| n as u64 + 1).collect())
            })
            .flatten()
            .unwrap_or_default()
        }));
        hooks.type_select = Some(Box::new(|item| {
            let n = node_of(item)?;
            peek(|c| c.detail().file_tree()?.node(n).map(|r| r.name.to_owned())).flatten()
        }));
        // a file opens; a folder opens or closes (the outline's own triangle does too)
        hooks.activate = Some(Box::new(|item| {
            let Some(n) = node_of(item) else { return };
            match is_folder(n) {
                Some(true) => {
                    if let Some(t) = super::tabs() {
                        t.files.toggle_clicked_folder();
                    }
                }
                Some(false) => open(At::Node(n), false),
                None => {}
            }
        }));
        let (scroll, outline, source) = table::tree_table(TableKind("files-tree"), specs(), hooks, mtm);
        // the outline has no menu hook: its menu is set once (it acts on the clicked or the
        // selected rows, `Tree::targets`)
        // SAFETY: the outline keeps its menu; the items' target is the shared RPTarget.
        unsafe { outline.setMenu(Some(&menu::build("", &menu_items(local()), mtm))) };
        let shown = RefCell::new(shape());
        Tree { scroll, outline, source, shown }
    }

    /// What the menu acts on: the selected rows' nodes, or the clicked row's when it is not one
    /// of them (a right click on another row).
    fn targets(&self) -> Vec<usize> {
        let clicked = self.outline.clickedRow();
        let selected = table::rows_of_set(&self.outline.selectedRowIndexes());
        let rows = match usize::try_from(clicked) {
            Ok(c) if !selected.contains(&c) => vec![c],
            _ => selected,
        };
        rows.into_iter().filter_map(|r| node_at(&self.outline, r as isize)).collect()
    }

    fn expand_all(&self) {
        // SAFETY: nil expands every top-level item and, with true, everything below.
        unsafe { self.outline.expandItem_expandChildren(None, true) };
    }

    /// Another torrent, its first file list or another filter: the tree again with every
    /// folder open (another torrent: at the top, nothing selected). The engine's list again
    /// (new priorities, a relocated file): the rows reload, the open folders stay open.
    /// Rows sorted again reload too, keeping the selection (by node) and the open folders,
    /// without scrolling. Otherwise the rows on screen are redrawn (the progress).
    fn refresh(&self) {
        let now = shape();
        let before = self.shown.replace(now.clone());
        if before.torrent != now.torrent {
            deselect(&self.outline);
            self.source.reload_keep_selection();
            self.expand_all();
            if self.outline.numberOfRows() > 0 {
                self.outline.scrollRowToVisible(0);
            }
        } else if before.tree != now.tree || before.filter != now.filter {
            self.source.reload_keep_selection();
            self.expand_all();
        } else if before.files != now.files || before.order != now.order {
            self.source.reload_keep_selection();
        } else {
            self.source.reload_visible();
        }
    }
}

/// The tree's [`Shape`] now.
fn shape() -> Shape {
    peek(|c| {
        let d = c.detail();
        Shape {
            torrent: d.id,
            files: d.files.as_ref().map_or(0, |f| Arc::as_ptr(f).cast::<u8>() as usize),
            tree: d.file_tree().is_some(),
            filter: d.file_filter.text().to_owned(),
            order: d.file_order(),
        }
    })
    .unwrap_or_default()
}

impl List {
    /// The list or the tree, its header showing the model's sort and its columns in the order
    /// they were dragged into (`FILES_ORDER_KEY`).
    fn new(tree: bool, mtm: MainThreadMarker) -> List {
        SHOWN_ORDER.with(|o| *o.borrow_mut() = None);
        let list = if tree { List::Tree(Tree::new(mtm)) } else { List::Flat(flat_list(mtm)) };
        list.show_sort(peek(|c| c.detail().file_sort()).flatten());
        let n = specs().len();
        let order = peek(|c| column_order(c.prefs().get(FILES_ORDER_KEY), n)).unwrap_or_default();
        list.source().set_column_order(&order);
        SHOWN_ORDER.with(|o| *o.borrow_mut() = Some(order));
        list
    }

    fn scroll(&self) -> &NSScrollView {
        match self {
            List::Flat(f) => &f.table.scroll,
            List::Tree(t) => &t.scroll,
        }
    }

    /// The table or outline view.
    fn view(&self) -> &NSTableView {
        match self {
            List::Flat(f) => &f.table.view,
            List::Tree(t) => &t.outline,
        }
    }

    fn source(&self) -> &RPTableSource {
        match self {
            List::Flat(f) => &f.table.source,
            List::Tree(t) => &t.source,
        }
    }

    fn refresh(&self) {
        match self {
            List::Flat(f) => f.refresh(),
            List::Tree(t) => t.refresh(),
        }
    }

    /// The header's sort indicator for `sort` (`None`: none, the torrent's order).
    fn show_sort(&self, sort: Option<FileSort>) {
        self.source().set_sort(sort.map(|(col, desc)| (col, !desc)));
    }

    fn deselect(&self) {
        match self {
            List::Flat(f) => f.table.deselect(),
            List::Tree(t) => deselect(&t.outline),
        }
    }

    fn targets(&self) -> Targets {
        match self {
            List::Flat(f) => Targets::Rows(f.table.selected()),
            List::Tree(t) => Targets::Nodes(t.targets()),
        }
    }

    /// Lets go of the view (another one replaces it).
    fn detach(&self) {
        self.scroll().removeFromSuperview();
        table::detach(self.view());
    }
}

impl Files {
    pub fn new(mtm: MainThreadMarker) -> Files {
        let tree = peek(|c| c.detail().files_tree()).unwrap_or(true);
        let list = List::new(tree, mtm);

        let filter = ui::search_field(&ui::text(tr!(FilesFilterCue)), Command::FileFilter, mtm);
        // every keystroke filters, as the torrent filter does
        filter.setSendsSearchStringImmediately(true);
        layout::width(&filter, 200.0);
        let count = ui::label("", mtm);
        count.setTextColor(Some(&NSColor::secondaryLabelColor()));
        count.setFont(Some(&NSFont::systemFontOfSize(NSFont::smallSystemFontSize())));
        count.setHidden(true);
        // View ▾ at the left: Tree View and Show Piece Bars
        let view_button = super::view_button(&menu::files_view_items(), mtm);
        let spacer = layout::spacer(mtm);
        let bar = layout::hstack(&[&view_button, &spacer, &count, &filter], mtm);
        layout::insets(&bar, 4.0, 8.0, 4.0, 6.0);

        let view = NSView::new(mtm);
        view.addSubview(&bar);
        layout::activate(&[
            bar.topAnchor().constraintEqualToAnchor(&view.topAnchor()),
            bar.leadingAnchor().constraintEqualToAnchor(&view.leadingAnchor()),
            bar.trailingAnchor().constraintEqualToAnchor(&view.trailingAnchor()),
        ]);
        let files = Files { view, filter, count, bar, list: RefCell::new(list) };
        files.place();
        files
    }

    /// Puts the list or tree under the filter's row.
    fn place(&self) {
        let list = self.list.borrow();
        let scroll = list.scroll();
        self.view.addSubview(scroll);
        layout::activate(&[
            scroll.topAnchor().constraintEqualToAnchor(&self.bar.bottomAnchor()),
            scroll.leadingAnchor().constraintEqualToAnchor(&self.view.leadingAnchor()),
            scroll.trailingAnchor().constraintEqualToAnchor(&self.view.trailingAnchor()),
            scroll.bottomAnchor().constraintEqualToAnchor(&self.view.bottomAnchor()),
        ]);
    }

    /// The list and the count beside the filter.
    pub fn refresh(&self) {
        let count = peek(|c| c.detail().file_filter_count()).unwrap_or_default();
        if self.count.stringValue().to_string() != count {
            self.count.setStringValue(&NSString::from_str(&count));
        }
        self.count.setHidden(count.is_empty());
        self.list.borrow().refresh();
    }

    /// The filter field's text changed: the rows it lets through (the selection, by row, starts
    /// over).
    pub fn filter_changed(&self) {
        let text = self.filter.stringValue().to_string();
        if with_core(|c| c.set_file_filter(&text)) == Some(true) {
            self.list.borrow().deselect();
            apply(with_core(|c| c.events()));
        }
    }

    /// Tree View (under View or in the menu): the folder tree or the plain list, in a new view
    /// (the tree with every folder open); the choice is kept.
    fn toggle_tree(&self) {
        let Some(mtm) = MainThreadMarker::new() else { return };
        let on = !peek(|c| c.detail().files_tree()).unwrap_or(true);
        let changed = with_core(|c| {
            c.prefs_mut().set_bool(FILES_TREE_KEY, on);
            c.set_files_tree(on)
        });
        if changed == Some(true) {
            self.replace_list(on, mtm);
        }
    }

    /// Show Piece Bars (the menu, D84): the list or tree again with or without the bar column;
    /// the choice is kept (`Core::set_piece_bars`, which asks for the pieces when on).
    fn toggle_piece_bars(&self) {
        let Some(mtm) = MainThreadMarker::new() else { return };
        let on = !peek(|c| c.detail().piece_bars()).unwrap_or(false);
        if with_core(|c| c.set_piece_bars(on)) == Some(true) {
            let tree = peek(|c| c.detail().files_tree()).unwrap_or(true);
            self.replace_list(tree, mtm);
        }
    }

    /// A new list or tree (`tree`) in place of the one shown, with the columns of now (the
    /// tree with every folder open), keeping the focus; then the model's events.
    fn replace_list(&self, tree: bool, mtm: MainThreadMarker) {
        let window = self.view.window();
        let had_focus = window.as_deref().is_some_and(|w| super::focus_in(w, self.list.borrow().scroll()));
        let old = self.list.replace(List::new(tree, mtm));
        old.detach();
        drop(old);
        self.place();
        if let (true, Some(w)) = (had_focus, &window) {
            w.makeFirstResponder(Some(self.list.borrow().view()));
        }
        apply(with_core(|c| c.events()));
    }

    /// A click on the header of column `col`: the next sort of the column's cycle, kept in the
    /// preferences and shown by the header's indicator; the rows reload (`refresh`) with the
    /// selection on the same files, its first row scrolled into view.
    fn sort_clicked(&self, col: usize) {
        let sort = with_core(|c| {
            let sort = c.toggle_file_sort(col);
            match file_sort_pref(sort) {
                Some(v) => c.prefs_mut().set(FILES_SORT_KEY, v),
                None => c.prefs_mut().remove(FILES_SORT_KEY),
            }
            sort
        });
        let Some(sort) = sort else { return };
        // AppKit's own change of the descriptors (the clicked column reversed, or put first)
        // gives way to the model's
        self.list.borrow().show_sort(sort);
        apply(with_core(|c| c.events()));
        let list = self.list.borrow();
        let first = list.view().selectedRowIndexes().firstIndex();
        if first != NSNotFound as usize {
            list.view().scrollRowToVisible(first as isize);
        }
    }

    /// A double click on a folder of the tree: it opens, or closes when open.
    fn toggle_clicked_folder(&self) {
        let list = self.list.borrow();
        let List::Tree(t) = &*list else { return };
        let Some(item) = t.outline.itemAtRow(t.outline.clickedRow()) else { return };
        let item: &AnyObject = &item;
        // SAFETY: the item is one of the outline's own (from `itemAtRow:`).
        unsafe {
            if t.outline.isItemExpanded(Some(item)) {
                t.outline.collapseItem(Some(item));
            } else {
                t.outline.expandItem(Some(item));
            }
        }
    }

    /// Whether the command applies now (the menu's validation).
    pub fn state(&self, cmd: Command) -> bool {
        let local = local();
        let (n, one_file) = match self.list.borrow().targets() {
            Targets::Rows(rows) => (rows.len(), rows.len() == 1),
            Targets::Nodes(nodes) => (nodes.len(), nodes.len() == 1 && is_folder(nodes[0]) == Some(false)),
        };
        match cmd {
            Command::FileFilter | Command::FilesTree | Command::FilesPieceBars => true,
            Command::FileOpen | Command::FileOpenFolder => local && n > 0,
            // Relocate takes one file, as in µTorrent
            Command::FileRelocate => local && one_file,
            _ => n > 0,
        }
    }

    /// Runs one of the tab's commands.
    pub fn run(&self, cmd: Command) {
        match cmd {
            Command::FileFilter => return self.filter_changed(),
            Command::FilesTree => return self.toggle_tree(),
            Command::FilesPieceBars => return self.toggle_piece_bars(),
            _ => {}
        }
        // no borrow of the list while the command runs: it redraws the list
        let targets = self.list.borrow().targets();
        let first = match &targets {
            Targets::Rows(rows) => rows.first().map(|&r| At::Row(r)),
            Targets::Nodes(nodes) => nodes.first().map(|&n| At::Node(n)),
        };
        let prio = match cmd {
            Command::FileOpen => return first.into_iter().for_each(|at| open(at, false)),
            Command::FileOpenFolder => return first.into_iter().for_each(|at| open(at, true)),
            Command::FileRelocate => return first.into_iter().for_each(relocate),
            Command::FileByOrder => None,
            Command::FilePriority(i) => match PRIORITIES.get(i as usize) {
                Some(&(_, prio)) => Some(prio),
                None => return,
            },
            _ => return,
        };
        apply(with_core(|c| {
            match &targets {
                Targets::Rows(rows) => c.set_file_priority(rows, prio),
                Targets::Nodes(nodes) => {
                    let files =
                        c.detail().file_tree().map(|t| t.files_under_nodes(nodes)).unwrap_or_default();
                    c.set_file_priority_files(&files, prio);
                }
            }
            c.events()
        }));
    }
}

fn file_url(p: &Path) -> Retained<NSURL> {
    NSURL::fileURLWithPath(&NSString::from_str(&p.to_string_lossy()))
}

/// Open (a double click, Return, the menu) and Open Containing Folder for a file (or, in the
/// tree, a folder). Open hands a file to its default application and shows a folder in
/// Finder; what is not on disk yet does nothing. Open Containing Folder shows it selected in
/// Finder once it exists, else the nearest folder inside the save path that does.
fn open(at: At, folder: bool) {
    let Some((save, path)) = at.path() else { return };
    // an unfinished file may be `name.!ut` (or a qBittorrent `.!qB`) on disk (D77)
    let path = rookparcel_frontend::detail::on_disk_path(&path);
    let ws = NSWorkspace::sharedWorkspace();
    if folder && path.exists() {
        ws.activateFileViewerSelectingURLs(&NSArray::from_retained_slice(&[file_url(&path)]));
    } else if folder {
        let shown = path.ancestors().skip(1).take_while(|p| p.starts_with(&save)).find(|p| p.is_dir());
        ws.openURL(&file_url(shown.unwrap_or(&save)));
    } else if path.exists() {
        ws.openURL(&file_url(&path));
    }
}

/// Relocate for a file: it moves where the user picks, or, when it is not on disk, the torrent
/// looks for it there (a Force Re-check counts what is there).
fn relocate(at: At) {
    let Some((_, path)) = at.path() else { return };
    let Some(mtm) = MainThreadMarker::new() else { return };
    let window = crate::app::ui().map(|u| u.window.clone());
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let start: Option<PathBuf> = path.parent().filter(|d| d.is_dir()).map(Path::to_path_buf);
    // the save panel asks before "replacing" a file; the engine never overwrites one
    ui::save_panel(
        window.as_deref(),
        &name,
        start,
        move |to| {
            let Some(to) = to.filter(|to| *to != path) else { return };
            apply(with_core(|c| {
                match at {
                    At::Row(r) => c.relocate_file(r, &to),
                    At::Node(n) => c.relocate_file_node(n, &to),
                }
                c.events()
            }));
        },
        mtm,
    );
}
